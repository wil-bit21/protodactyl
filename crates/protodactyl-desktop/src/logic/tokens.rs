use super::target::{CHANGED_BY_ANOTHER, Edit, Outcome, View, refuse};
use super::value::{num, shown};
use serde_json::{Map, Value, json};

pub const TOKEN_KINDS: &[&str] = &[
    "color",
    "dimension",
    "number",
    "typography",
    "fontFamily",
    "fontWeight",
    "duration",
    "shadow",
];

#[derive(Debug, Clone, PartialEq)]
pub struct TokenRow {
    pub path: String,
    pub group: String,
    pub name: String,
    pub kind: String,
    /// One value for every mode of the file, or a single unnamed one.
    pub values: Vec<(String, Value)>,
    pub shared: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct TokenTable {
    pub modes: Vec<String>,
    pub rows: Vec<TokenRow>,
}

pub fn modes_of(file: &Value) -> Vec<String> {
    file.get("$modes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|mode| Some(mode.as_str()?.to_owned()))
        .collect()
}

fn per_mode<'a>(value: &'a Value, modes: &[String]) -> Option<&'a Map<String, Value>> {
    value.as_object().filter(|map| {
        !modes.is_empty() && !map.is_empty() && map.keys().all(|key| modes.contains(key))
    })
}

pub fn read(file: &Value) -> TokenTable {
    fn walk(node: &Value, path: &str, inherited: &str, table: &mut TokenTable) {
        let own = node
            .get("$type")
            .and_then(Value::as_str)
            .unwrap_or(inherited);
        for (key, child) in node.as_object().into_iter().flatten() {
            if key.starts_with('$') || !child.is_object() {
                continue;
            }
            let path = if path.is_empty() {
                key.clone()
            } else {
                format!("{path}.{key}")
            };
            let Some(raw) = child.get("$value") else {
                walk(child, &path, own, table);
                continue;
            };
            let by_mode = per_mode(raw, &table.modes);
            let values = if table.modes.is_empty() {
                vec![(String::new(), raw.clone())]
            } else {
                table
                    .modes
                    .iter()
                    .map(|mode| {
                        let value =
                            by_mode.map_or(raw, |map| map.get(mode).unwrap_or(&Value::Null));
                        (mode.clone(), value.clone())
                    })
                    .collect()
            };
            table.rows.push(TokenRow {
                group: path
                    .rsplit_once('.')
                    .map_or(String::new(), |(group, _)| group.into()),
                name: key.clone(),
                kind: child
                    .get("$type")
                    .and_then(Value::as_str)
                    .unwrap_or(own)
                    .into(),
                shared: !table.modes.is_empty() && by_mode.is_none(),
                values,
                path,
            });
        }
    }
    let mut table = TokenTable {
        modes: modes_of(file),
        rows: Vec::new(),
    };
    walk(file, "", "", &mut table);
    table
}

/// A name that others are under, like `color` in `color.text`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub path: String,
    pub name: String,
    pub depth: usize,
    pub count: usize,
}

pub fn groups(table: &TokenTable) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for row in &table.rows {
        let parts: Vec<&str> = row
            .group
            .split('.')
            .filter(|part| !part.is_empty())
            .collect();
        for (depth, name) in parts.iter().enumerate() {
            let path = parts[..=depth].join(".");
            match groups.iter_mut().find(|group| group.path == path) {
                Some(group) => group.count += 1,
                None => groups.push(Group {
                    path,
                    name: (*name).into(),
                    depth,
                    count: 1,
                }),
            }
        }
    }
    groups
}

pub fn layer_count(value: &Value) -> usize {
    match value {
        Value::Array(layers) => layers.len(),
        Value::Object(_) => 1,
        _ => 0,
    }
}

pub fn alias_of(text: &str) -> Option<&str> {
    let path = text.strip_prefix('{')?.strip_suffix('}')?;
    let named = |part: &str| super::ids::is_valid_id(part);
    path.split('.').all(named).then_some(path)
}

pub fn edit_text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::Object(_) | Value::Array(_) => {
            serde_json::to_string_pretty(value).unwrap_or_default()
        }
        other => shown(other),
    }
}

pub fn parse(kind: &str, text: &str) -> Result<Value, &'static str> {
    let text = text.trim();
    if text.is_empty() {
        return Err("Enter a value.");
    }
    if alias_of(text).is_some() {
        return Ok(json!(text));
    }
    let number = text.parse::<f64>().ok().filter(|number| number.is_finite());
    match kind {
        "dimension" | "number" | "duration" => number
            .map(num)
            .ok_or("Enter a number or a reference like {space.md}."),
        "fontWeight" => Ok(number.map_or_else(|| json!(text), num)),
        "typography" | "shadow" => {
            serde_json::from_str(text).map_err(|_| "This is not valid JSON.")
        }
        _ => Ok(json!(text)),
    }
}

fn leaf<'a>(file: Option<&'a Value>, path: &str) -> Option<&'a Value> {
    let mut node = file?;
    for part in path.split('.') {
        node = node.get(part).filter(|_| !part.starts_with('$'))?;
    }
    node.get("$value").map(|_| node)
}

pub fn has(view: &dyn View, path: &str) -> bool {
    leaf(view.file("tokens.json"), path).is_some()
}

pub fn plan_set(view: &dyn View, path: &str, mode: Option<&str>, value: Value) -> Outcome {
    if !has(view, path) {
        return refuse(CHANGED_BY_ANOTHER);
    }
    let mut op = json!({"op": "token.set", "path": path, "value": value});
    let mut label = format!("change {path}");
    if let Some(mode) = mode.filter(|mode| !mode.is_empty()) {
        op["mode"] = json!(mode);
        label = format!("{label} in {mode}");
    }
    Ok(Edit {
        batch: vec![op],
        label,
    })
}

/// Puts one more shadow under the ones a token already has.
pub fn plan_add_layer(view: &dyn View, path: &str, mode: Option<&str>) -> Outcome {
    let Some(raw) = leaf(view.file("tokens.json"), path).and_then(|leaf| leaf.get("$value")) else {
        return refuse(CHANGED_BY_ANOTHER);
    };
    let modes = view.file("tokens.json").map(modes_of).unwrap_or_default();
    let by_mode = mode.zip(per_mode(raw, &modes));
    let current = by_mode.map_or(Some(raw), |(mode, map)| map.get(mode));
    let mut layers = match current {
        Some(Value::Array(layers)) => layers.clone(),
        Some(Value::Object(_)) => current.cloned().into_iter().collect(),
        _ => {
            return refuse("This shadow points at another token. Change that token instead.");
        }
    };
    layers.push(json!({
        "color": "#00000033", "offsetX": 0, "offsetY": 4, "blur": 8, "spread": 0
    }));
    let edit = plan_set(view, path, mode, Value::Array(layers))?;
    Ok(Edit {
        label: format!("add shadow layer to {path}"),
        ..edit
    })
}

pub fn plan_add(view: &dyn View, path: &str, kind: &str, value: Value) -> Outcome {
    if has(view, path) {
        return refuse(format!("A token named {path} already exists."));
    }
    if alias_of(&format!("{{{path}}}")).is_none() {
        return refuse("Use lowercase words joined by dots, like color.primary.");
    }
    Ok(Edit {
        batch: vec![json!({"op": "token.set", "path": path, "value": value, "type": kind})],
        label: format!("add token {path}"),
    })
}

pub fn plan_rename(view: &dyn View, from: &str, to: &str) -> Outcome {
    if has(view, to) {
        return refuse(format!("A token named {to} already exists."));
    }
    Ok(Edit {
        batch: vec![json!({"op": "token.rename", "from": from, "to": to})],
        label: format!("rename token {from} to {to}"),
    })
}

pub fn plan_remove(path: &str) -> Edit {
    Edit {
        batch: vec![json!({"op": "token.rm", "path": path})],
        label: format!("remove token {path}"),
    }
}

/// The paths a field of this kind can point at.
pub fn paths_of_kind(table: &TokenTable, kinds: &[&str]) -> Vec<String> {
    table
        .rows
        .iter()
        .filter(|row| kinds.contains(&row.kind.as_str()))
        .map(|row| row.path.clone())
        .collect()
}

/// The value of a token in one mode, with its references followed.
pub fn resolve(table: &TokenTable, path: &str, mode: &str) -> Option<Value> {
    let mut path = path.to_owned();
    for _ in 0..16 {
        let row = table.rows.iter().find(|row| row.path == path)?;
        let (_, value) = row
            .values
            .iter()
            .find(|(name, _)| name == mode)
            .or(row.values.first())?;
        match value.as_str().and_then(alias_of) {
            Some(next) => path = next.to_owned(),
            None => return Some(value.clone()),
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::super::target::testing::Files;
    use super::*;

    fn file() -> Value {
        json!({"$modes": ["light", "dark"],
            "color": {"$type": "color", "ink": {"$value": {"light": "#000", "dark": "#fff"}},
                "text": {"$value": "{color.ink}"}},
            "space": {"md": {"$type": "dimension", "$value": 16}}})
    }

    #[test]
    fn every_token_has_a_value_for_each_mode() {
        let table = read(&file());
        assert_eq!(table.modes, ["light", "dark"]);
        let ink = &table.rows[0];
        assert_eq!(
            (ink.path.as_str(), ink.kind.as_str()),
            ("color.ink", "color")
        );
        assert_eq!(ink.values[1], ("dark".into(), json!("#fff")));
        assert!(!ink.shared && table.rows[1].shared);
        assert_eq!(resolve(&table, "color.text", "dark"), Some(json!("#fff")));
        assert_eq!(paths_of_kind(&table, &["dimension"]), ["space.md"]);
    }

    #[test]
    fn groups_count_what_is_under_them() {
        let table = read(&json!({"color": {"$type": "color",
            "ink": {"$value": "#000"}, "state": {"on": {"$value": "#0f0"}}}}));
        let found: Vec<_> = groups(&table)
            .into_iter()
            .map(|group| (group.path, group.depth, group.count))
            .collect();
        assert_eq!(
            found,
            [("color".into(), 0, 2), ("color.state".into(), 1, 1)]
        );
    }

    #[test]
    fn values_are_read_by_kind() {
        assert_eq!(parse("dimension", "12"), Ok(json!(12)));
        assert!(parse("dimension", "wide").is_err());
        assert_eq!(parse("dimension", "{space.md}"), Ok(json!("{space.md}")));
        assert!(parse("shadow", "{").is_err());
        assert_eq!(parse("color", " #fff "), Ok(json!("#fff")));
        assert!(parse("color", " ").is_err());
    }

    #[test]
    fn a_token_is_set_in_one_mode_and_added_once() {
        let files = Files::default().with("tokens.json", file());
        let edit = plan_set(&files, "color.ink", Some("dark"), json!("#eee")).unwrap();
        assert_eq!(edit.label, "change color.ink in dark");
        assert_eq!(edit.batch[0]["mode"], "dark");
        assert!(plan_set(&files, "color.gone", None, json!("#eee")).is_err());
        assert!(plan_add(&files, "color.ink", "color", json!("#eee")).is_err());
        assert!(plan_add(&files, "Color Ink", "color", json!("#eee")).is_err());
        assert!(plan_add(&files, "color.new", "color", json!("#eee")).is_ok());
    }

    #[test]
    fn a_shadow_gains_a_layer_in_the_mode_it_is_shown_in() {
        let file = json!({
            "$modes": ["light", "dark"],
            "shadow": {"$type": "shadow",
                "one": {"$value": {"color": "#000", "offsetX": 0, "offsetY": 1, "blur": 2, "spread": 0}},
                "own": {"$value": {"light": [{"blur": 1}], "dark": "{shadow.one}"}}
            }
        });
        let view = crate::logic::target::testing::Files::default().with("tokens.json", file);
        let one = plan_add_layer(&view, "shadow.one", None).unwrap();
        assert_eq!(one.batch[0]["value"].as_array().unwrap().len(), 2);
        assert_eq!(one.label, "add shadow layer to shadow.one");
        let own = plan_add_layer(&view, "shadow.own", Some("light")).unwrap();
        assert_eq!(own.batch[0]["mode"], "light");
        assert_eq!(own.batch[0]["value"][1]["blur"], 8);
        assert!(plan_add_layer(&view, "shadow.own", Some("dark")).is_err());
    }
}
