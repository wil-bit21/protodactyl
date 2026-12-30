//! What the layout made of a layer, and the notes on it.

use super::geometry::LayoutNode;
use super::target::Edit;
use super::value::{at, num, shown, text_at};
use serde_json::{Value, json};
use std::collections::BTreeSet;

fn n(value: f64) -> String {
    num(value).to_string()
}

fn scroll(node: &LayoutNode) -> Option<String> {
    let scroll = node.scroll.as_ref()?;
    let (w, h) = (node.rect[2], node.rect[3]);
    let content_w = scroll.content_w.unwrap_or(w);
    let content_h = scroll.content_h.unwrap_or(h);
    let (most_x, most_y) = ((content_w - w).max(0.0), (content_h - h).max(0.0));
    let (x, y) = (scroll.x, scroll.y);
    let axis = &scroll.axis;
    Some(match axis.as_str() {
        "x" => format!(
            "axis x \u{b7} offset {} of {} \u{b7} content {}",
            n(x),
            n(most_x),
            n(content_w)
        ),
        "y" => format!(
            "axis y \u{b7} offset {} of {} \u{b7} content {}",
            n(y),
            n(most_y),
            n(content_h)
        ),
        _ => format!(
            "axis {axis} \u{b7} offset {},{} of {},{} \u{b7} content {}\u{d7}{}",
            n(x),
            n(y),
            n(most_x),
            n(most_y),
            n(content_w),
            n(content_h)
        ),
    })
}

fn safe_area(node: &LayoutNode, insets: &[f64]) -> Option<String> {
    let order = ["top", "right", "bottom", "left"];
    let edges = node.safe_area.iter().map(|edge| {
        let at = order.iter().position(|known| known == edge);
        let inset = at.and_then(|at| insets.get(at)).copied().unwrap_or(0.0);
        format!("{edge} +{}", n(inset))
    });
    let text = edges.collect::<Vec<_>>().join(", ");
    Some(text).filter(|text| !text.is_empty())
}

fn icon(node: &LayoutNode) -> Option<String> {
    let src = node.src.as_deref().filter(|_| node.kind == "icon")?;
    Some(if src.contains([':', '/', '.']) {
        src.into()
    } else {
        format!("lucide:{src}")
    })
}

fn image(node: &LayoutNode) -> Option<String> {
    if node.kind != "image" && node.placeholder.is_none() {
        return None;
    }
    let fit = if node.kind == "image" {
        format!(" \u{b7} {}", node.fit.as_deref().unwrap_or("cover"))
    } else {
        String::new()
    };
    let src = node.src.as_deref().unwrap_or_default();
    Some(match &node.placeholder {
        _ if src.starts_with(protodactyl_model::PHOTO_PREFIX) => {
            format!("bundled photo {src}{fit}")
        }
        Some(drawn) => format!(
            "placeholder {} \u{b7} {}{fit}",
            text_at(drawn, "seed").unwrap_or_default(),
            text_at(drawn, "style").unwrap_or("photo")
        ),
        None => format!("asset {src}{fit}"),
    })
}

fn color(value: &Value) -> String {
    if let Some(drawn) = value.get("placeholder") {
        let style = text_at(drawn, "style").unwrap_or("photo");
        return format!("placeholder \u{b7} {style}");
    }
    value.get("color").map_or_else(|| shown(value), shown)
}

fn kebab(name: &str) -> String {
    name.chars()
        .flat_map(|letter| {
            let dash = letter.is_ascii_uppercase().then_some('-');
            dash.into_iter().chain([letter.to_ascii_lowercase()])
        })
        .collect()
}

fn effects(node: &LayoutNode) -> Option<String> {
    let list = at(&node.resolved, "effects")?.as_array()?;
    let mut counts: Vec<(String, usize)> = Vec::new();
    for effect in list {
        let kind = effect.as_object().and_then(|effect| effect.keys().next());
        let kind = kebab(kind.map_or("effect", String::as_str));
        match counts.iter_mut().find(|(known, _)| *known == kind) {
            Some((_, count)) => *count += 1,
            None => counts.push((kind, 1)),
        }
    }
    let kinds: Vec<String> = counts
        .iter()
        .map(|(kind, count)| format!("{kind} \u{d7}{count}"))
        .collect();
    let named: BTreeSet<&str> = node
        .tokens
        .iter()
        .filter(|(key, _)| key.starts_with("effects["))
        .map(|(_, name)| name.as_str())
        .collect();
    let named: Vec<&str> = named.into_iter().collect();
    match (kinds.is_empty(), named.is_empty()) {
        (true, _) => None,
        (_, true) => Some(kinds.join(", ")),
        _ => Some(format!("{} \u{b7} {}", kinds.join(", "), named.join(", "))),
    }
}

fn plain(value: &Value) -> String {
    match value {
        Value::Array(parts) => parts.iter().map(shown).collect::<Vec<_>>().join(" "),
        other => shown(other),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Fact {
    pub label: &'static str,
    pub text: String,
    pub color: Option<String>,
}

fn fact(label: &'static str, text: Option<String>) -> Option<Fact> {
    Some(Fact {
        label,
        text: text?,
        color: None,
    })
}

fn named(node: &LayoutNode, text: String, keys: &[&str]) -> String {
    match keys.iter().find_map(|key| node.tokens.get(*key)) {
        Some(token) => format!("{text} {token}"),
        None => text,
    }
}

/// The values the layer is drawn with, for layers whose file does not say them.
fn resolved(node: &LayoutNode) -> Vec<Option<Fact>> {
    let own = |key: &str| at(&node.resolved, key).filter(|value| !value.is_null());
    let drawn = |label, value: &Value, text: String| Fact {
        label,
        text,
        color: Some(color(value)).filter(|color| color.starts_with('#')),
    };
    let text = match (own("textStyle").and_then(Value::as_object), &node.text) {
        (None, None) => None,
        (style, text) => {
            let mut parts: Vec<String> = text.iter().map(|text| format!("\"{text}\"")).collect();
            for (key, value) in style.into_iter().flatten() {
                parts.push(format!("{key} {}", plain(value)));
            }
            parts.extend(node.text_decoration.clone());
            Some(named(node, parts.join("\n"), &["textStyle"]))
        }
    };
    vec![
        own("fill").map(|fill| drawn("Fill", fill, named(node, color(fill), &["fill"]))),
        own("stroke").map(|stroke| {
            let width = stroke.get("width").map(shown).unwrap_or_default();
            let text = format!("{} {width}", color(stroke));
            drawn(
                "Stroke",
                stroke,
                named(node, text, &["stroke", "stroke.color"]),
            )
        }),
        fact(
            "Radius",
            own("radius").map(|radius| named(node, plain(radius), &["radius"])),
        ),
        fact("Opacity", own("opacity").map(shown)),
        fact("Effects", effects(node)),
        fact("Text", text),
    ]
}

pub fn details(node: &LayoutNode, insets: &[f64], all: bool) -> Vec<Fact> {
    let [x, y, w, h] = node.rect.map(n);
    let mut facts = vec![
        fact("Box", Some(format!("{x},{y} {w}\u{d7}{h}"))),
        fact("Scroll", scroll(node)),
        fact("Safe area", safe_area(node, insets)),
        fact("Icon", icon(node)),
        fact("Image", image(node)),
    ];
    if all {
        facts.extend(resolved(node));
    }
    facts.into_iter().flatten().collect()
}

/// The facts of a layer inside an instance, which has nothing of its own to edit here.
pub fn inner_facts(node: &LayoutNode, insets: &[f64], owner: &str) -> Vec<Fact> {
    let side = |key: &str| node.size.get(key).map(plain).unwrap_or_default();
    let size = format!("w {} \u{b7} h {}", side("w"), side("h"));
    let layout = at(&node.resolved, "layout").and_then(Value::as_object);
    let layout = layout.map(|layout| {
        let parts = layout.iter().map(|(key, value)| {
            let text = format!("{key} {}", plain(value));
            named(node, text, &[&format!("layout.{key}")])
        });
        parts.collect::<Vec<_>>().join("\n")
    });
    let mut facts = vec![Fact {
        label: "Size",
        text: size,
        color: None,
    }];
    let mut rest = details(node, insets, true);
    facts.push(rest.remove(0));
    facts.extend(fact("Layout", layout));
    facts.extend(rest);
    facts.push(Fact {
        label: "Inside",
        text: owner.into(),
        color: None,
    });
    facts
}

/// The notes on a layer, or every note of the screen when none is given.
pub fn notes(screen: &Value, node: Option<&str>) -> Vec<(String, String)> {
    let list = screen.get("annotations").and_then(Value::as_array);
    list.into_iter()
        .flatten()
        .filter_map(|note| {
            Some((
                text_at(note, "target")?.to_owned(),
                text_at(note, "text")?.to_owned(),
            ))
        })
        .filter(|(target, _)| node.is_none_or(|node| node == target))
        .collect()
}

pub fn plan_note(screen: &str, node: &str, text: &str) -> Edit {
    Edit {
        batch: vec![
            json!({"op": "annotation.add", "screen": screen, "target": node, "text": text}),
        ],
        label: format!("add note on {node}"),
    }
}

pub fn plan_remove_notes(screen: &str, node: &str) -> Edit {
    Edit {
        batch: vec![json!({"op": "annotation.rm", "screen": screen, "target": node})],
        label: format!("remove notes on {node}"),
    }
}

pub fn remove_notes_label(count: usize) -> String {
    if count == 1 {
        "Remove note (1)".into()
    } else {
        format!("Remove notes ({count})")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(value: Value) -> LayoutNode {
        serde_json::from_value(value).unwrap()
    }

    fn text(facts: &[Fact], label: &str) -> String {
        let found = facts.iter().find(|fact| fact.label == label);
        found.map(|fact| fact.text.clone()).unwrap_or_default()
    }

    #[test]
    fn details_say_what_the_layout_made_of_a_layer() {
        let list = node(
            json!({"id": "a", "type": "frame", "box": [0, 10, 100, 200.5],
            "safeArea": ["top", "bottom"],
            "scroll": {"axis": "y", "x": 0, "y": 20, "contentW": 100, "contentH": 500.5}}),
        );
        let facts = details(&list, &[47.0, 0.0, 34.0, 0.0], false);
        assert_eq!(text(&facts, "Box"), "0,10 100\u{d7}200.5");
        assert_eq!(
            text(&facts, "Scroll"),
            "axis y \u{b7} offset 20 of 300 \u{b7} content 500.5"
        );
        assert_eq!(text(&facts, "Safe area"), "top +47, bottom +34");
        let star = node(json!({"id": "i", "type": "icon", "src": "star"}));
        assert_eq!(text(&details(&star, &[], false), "Icon"), "lucide:star");
        let photo =
            node(json!({"id": "p", "type": "image", "src": "x", "placeholder": {"seed": "s"}}));
        assert_eq!(
            text(&details(&photo, &[], false), "Image"),
            "placeholder s \u{b7} photo \u{b7} cover"
        );
    }

    #[test]
    fn an_instance_shows_the_values_it_is_drawn_with() {
        let card = node(
            json!({"id": "a", "type": "frame", "tokens": {"fill": "color.card", "effects[0]": "shadow.one"},
            "resolved": {"fill": {"color": "#FFFFFF"}, "radius": [8, 8, 8, 8],
                "effects": [{"dropShadow": {}}, {"dropShadow": {}}]}}),
        );
        let facts = details(&card, &[], true);
        assert_eq!(text(&facts, "Fill"), "#FFFFFF color.card");
        assert_eq!(text(&facts, "Radius"), "8 8 8 8");
        assert_eq!(
            text(&facts, "Effects"),
            "drop-shadow \u{d7}2 \u{b7} shadow.one"
        );
        let inner = inner_facts(&card, &[], "a \u{b7} card");
        assert_eq!(inner.last().unwrap().text, "a \u{b7} card");
        assert_eq!((inner[0].label, inner[1].label), ("Size", "Box"));
    }

    #[test]
    fn notes_are_listed_for_the_layer_or_the_whole_screen() {
        let screen = json!({"annotations": [{"target": "a", "text": "one"}, {"target": "b", "text": "two"}]});
        assert_eq!(notes(&screen, None).len(), 2);
        assert_eq!(notes(&screen, Some("b")), [("b".into(), "two".into())]);
        assert_eq!(remove_notes_label(1), "Remove note (1)");
        assert_eq!(remove_notes_label(3), "Remove notes (3)");
    }
}
