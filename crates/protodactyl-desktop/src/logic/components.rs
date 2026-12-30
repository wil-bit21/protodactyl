//! The variants and props of a component, and how its cells are told apart.

use super::target::{CHANGED_BY_ANOTHER, Edit, Outcome, View, component_path, refuse};
use super::value::{num, shown};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub const PROP_TYPES: [&str; 5] = ["text", "boolean", "number", "icon", "color"];
pub const NAME_HINT: &str = "Use letters, digits, - or _, starting with a letter.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Noun {
    Variant,
    Prop,
}

impl Noun {
    pub fn one(self) -> &'static str {
        match self {
            Noun::Variant => "variant",
            Noun::Prop => "prop",
        }
    }

    pub fn many(self) -> &'static str {
        match self {
            Noun::Variant => "variants",
            Noun::Prop => "props",
        }
    }
}

pub fn is_name(name: &str) -> bool {
    let is_part = |letter: char| letter.is_ascii_alphanumeric() || letter == '-' || letter == '_';
    name.starts_with(|letter: char| letter.is_ascii_alphabetic()) && name.chars().all(is_part)
}

/// Values parted by commas; numbers and yes or no are kept as such.
pub fn parse_values(text: &str) -> Vec<Value> {
    let parts = text
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty());
    let value = |part: &str| match part {
        "true" => json!(true),
        "false" => json!(false),
        _ => number(part).unwrap_or_else(|| json!(part)),
    };
    parts.map(value).collect()
}

fn number(text: &str) -> Option<Value> {
    let number = text.parse::<f64>().ok()?;
    number.is_finite().then(|| num(number))
}

pub fn parse_default(kind: &str, text: &str) -> Result<Value, &'static str> {
    let trimmed = text.trim();
    Ok(match (kind, trimmed) {
        ("boolean", _) => json!(trimmed == "true"),
        ("number", "") => json!(0),
        ("number", _) => return number(trimmed).ok_or("Enter a number for the default."),
        ("icon", "") => Value::Null,
        ("color", "") => json!("{color.primary}"),
        ("icon" | "color", _) => json!(trimmed),
        _ => json!(text),
    })
}

fn entries(view: &dyn View, id: &str, noun: Noun) -> Option<Map<String, Value>> {
    let file = view.file(&component_path(id))?;
    let map = file.get(noun.many()).and_then(Value::as_object);
    Some(map.cloned().unwrap_or_default())
}

fn set(id: &str, key: String, value: Value, label: String) -> Edit {
    let change = Map::from_iter([(key, value)]);
    Edit {
        batch: vec![json!({"op": "component.set", "id": id, "set": change})],
        label,
    }
}

pub fn plan_add(view: &dyn View, id: &str, noun: Noun, name: &str, value: Value) -> Outcome {
    let Some(known) = entries(view, id, noun) else {
        return refuse(CHANGED_BY_ANOTHER);
    };
    let one = noun.one();
    if known.contains_key(name) {
        return refuse(format!("A {one} named {name} already exists."));
    }
    let label = format!("add {one} {name} to {id}");
    Ok(set(id, format!("{}.{name}", noun.many()), value, label))
}

pub fn plan_remove(view: &dyn View, id: &str, noun: Noun, name: &str) -> Outcome {
    let known = entries(view, id, noun).filter(|known| known.contains_key(name));
    let Some(mut rest) = known else {
        return refuse(CHANGED_BY_ANOTHER);
    };
    rest.remove(name);
    let label = format!("remove {} {name} from {id}", noun.one());
    Ok(set(id, noun.many().into(), Value::Object(rest), label))
}

type Variant = BTreeMap<String, Value>;

/// What sets each cell apart, line by line, and what is the same in all of them.
pub fn cell_labels(variants: &[Variant]) -> (Vec<Vec<String>>, String) {
    let keys: BTreeSet<&String> = variants.iter().flat_map(BTreeMap::keys).collect();
    let same = |key: &&String| {
        let mut values = variants.iter().map(|variant| variant.get(*key));
        let first = values.next().flatten();
        variants.len() > 1 && first.is_some() && values.all(|value| value == first)
    };
    let same: Vec<&String> = keys.into_iter().filter(same).collect();
    let lines = |variant: &Variant| {
        let own = variant.iter().filter(|(key, _)| !same.contains(key));
        let lines: Vec<String> = own
            .map(|(key, value)| format!("{key}={}", shown(value)))
            .collect();
        if lines.is_empty() {
            vec!["default".into()]
        } else {
            lines
        }
    };
    let constant = |key: &&String| format!("{key}: {}", shown(&variants[0][*key]));
    let constants: Vec<String> = same.iter().map(constant).collect();
    (variants.iter().map(lines).collect(), constants.join(", "))
}

const LARGEST: f64 = 11.0;
const SMALLEST: f64 = 6.0;
/// How wide a letter of the monospaced font is, for its size.
const ADVANCE: f64 = 0.62;

/// Size and line height of the labels, so that they fit in the room above the cells.
pub fn label_size(labels: &[Vec<String>], width: f64, room: f64) -> (f64, f64) {
    let lines = labels.iter().map(Vec::len).max().unwrap_or(1).max(1);
    let letters = labels.iter().flatten().map(|line| line.chars().count());
    let letters = letters.max().unwrap_or(1).max(1);
    let line = (room / lines as f64).floor().max(SMALLEST);
    let wide = (width / (letters as f64 * ADVANCE)).floor();
    let size = LARGEST.min(wide).min((line / 1.15).floor()).max(SMALLEST);
    (size, line)
}

#[cfg(test)]
mod tests {
    use super::super::target::testing::Files;
    use super::*;

    fn view() -> Files {
        Files::default().with(
            "components/chip.json",
            json!({"id": "chip", "base": {"id": "chip", "type": "frame"},
                "variants": {"kind": ["on", "off"], "size": ["s"]}}),
        )
    }

    #[test]
    fn values_and_defaults_are_read_by_kind() {
        assert_eq!(
            parse_values("primary, 2, true,, x"),
            [json!("primary"), json!(2), json!(true), json!("x")]
        );
        assert_eq!(parse_default("boolean", "yes"), Ok(json!(false)));
        assert_eq!(parse_default("number", ""), Ok(json!(0)));
        assert!(parse_default("number", "wide").is_err());
        assert_eq!(parse_default("icon", " "), Ok(Value::Null));
        assert_eq!(parse_default("color", ""), Ok(json!("{color.primary}")));
        assert_eq!(parse_default("text", " a "), Ok(json!(" a ")));
        assert!(is_name("kind-2") && !is_name("2kind") && !is_name("a b") && !is_name(""));
    }

    #[test]
    fn a_variant_is_added_once_and_removed_alone() {
        let view = view();
        let add = plan_add(&view, "chip", Noun::Variant, "tone", json!(["a"])).unwrap();
        assert_eq!(add.batch[0]["set"], json!({"variants.tone": ["a"]}));
        assert_eq!(add.label, "add variant tone to chip");
        let twice = plan_add(&view, "chip", Noun::Variant, "kind", json!(["a"])).unwrap_err();
        assert_eq!(twice.0, "A variant named kind already exists.");
        let removed = plan_remove(&view, "chip", Noun::Variant, "size").unwrap();
        assert_eq!(
            removed.batch[0]["set"],
            json!({"variants": {"kind": ["on", "off"]}})
        );
        assert!(plan_remove(&view, "chip", Noun::Prop, "label").is_err());
        assert!(plan_add(&view, "gone", Noun::Prop, "label", json!({})).is_err());
    }

    #[test]
    fn cells_only_say_what_sets_them_apart() {
        let cell =
            |kind: &str| Variant::from([("kind".into(), json!(kind)), ("size".into(), json!("s"))]);
        let (labels, same) = cell_labels(&[cell("on"), cell("off")]);
        assert_eq!(labels, [["kind=on"], ["kind=off"]]);
        assert_eq!(same, "size: s");
        assert_eq!(cell_labels(&[cell("on")]).0[0], ["kind=on", "size=s"]);
        assert_eq!(cell_labels(&[Variant::new()]).0[0], ["default"]);
        let (size, line) = label_size(&labels, 200.0, 30.0);
        assert_eq!((size, line), (11.0, 30.0));
        assert_eq!(label_size(&labels, 10.0, 30.0).0, 6.0);
    }
}
