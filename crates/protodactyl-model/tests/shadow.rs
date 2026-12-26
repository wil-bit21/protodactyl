mod common;

use common::copy_fixture;
use protodactyl_model::validate::{DiagCode, Diagnostic, validate};
use protodactyl_model::{
    EffectEntry, Node, Project, Screen, Token, TokenType, TokenValue, from_json_bytes,
    to_canonical_bytes,
};
use serde_json::json;

fn project_with_card(effects: serde_json::Value, fill: Option<&str>) -> Project {
    let dir = copy_fixture("basic");
    let mut p = Project::load(dir.path()).unwrap();
    p.tokens
        .set(
            "elevation.md",
            Token {
                kind: TokenType::Shadow,
                value: TokenValue::Single(json!({
                    "color": "#0000001F", "offsetX": 0, "offsetY": 2, "blur": 8, "spread": 0
                })),
            },
        )
        .unwrap();
    let mut card = json!({
        "id": "card", "type": "frame", "size": { "w": 10, "h": 10 }, "effects": effects
    });
    if let Some(fill) = fill {
        card["fill"] = json!(fill);
    }
    let node: Node = serde_json::from_value(card).unwrap();
    p.screens.get_mut("home").unwrap().root.children.push(node);
    p
}

fn first(d: &[Diagnostic], code: DiagCode) -> &Diagnostic {
    d.iter().find(|x| x.code == code).unwrap()
}

#[test]
fn token_entries_and_effect_objects_round_trip_byte_for_byte() {
    let text = r##"{"id":"card","type":"frame","effects":["{elevation.md}",{"type":"drop-shadow","x":0,"y":2,"blur":4,"spread":0,"color":"#00000033"},{"type":"layer-blur","radius":2}]}"##;
    let node: Node = serde_json::from_str(text).unwrap();
    assert!(matches!(node.effects[0], EffectEntry::Token(_)));
    assert!(matches!(node.effects[1], EffectEntry::Effect(_)));
    assert_eq!(serde_json::to_string(&node).unwrap(), text);
}

#[test]
fn effect_without_braces_says_what_to_write() {
    let error =
        serde_json::from_str::<Node>(r#"{"id":"card","type":"frame","effects":["elevation.md"]}"#)
            .unwrap_err()
            .to_string();
    assert!(error.contains("\"elevation.md\""));
    assert!(error.contains("{elevation.md}"));
    assert!(error.contains("effect object"));
}

#[test]
fn effects_that_are_not_a_list_say_so() {
    let error =
        serde_json::from_str::<Node>(r#"{"id":"card","type":"frame","effects":"{elevation.md}"}"#)
            .unwrap_err()
            .to_string();
    assert!(error.contains("must be a list"));
    assert!(error.contains("[\"{elevation.md}\"]"));
}

#[test]
fn effect_objects_keep_their_own_error_messages() {
    let unknown_type = serde_json::from_str::<Node>(
        r#"{"id":"card","type":"frame","effects":[{"type":"glow","radius":2}]}"#,
    )
    .unwrap_err()
    .to_string();
    assert!(unknown_type.contains("glow"));
    assert!(!unknown_type.contains("did not match any variant"));
    let unknown_field = serde_json::from_str::<Node>(
        r##"{"id":"card","type":"frame","effects":[{"type":"drop-shadow","x":0,"y":2,"blur":4,"spread":0,"color":"#000000","offset":3}]}"##,
    )
    .unwrap_err()
    .to_string();
    assert!(unknown_field.contains("offset"));
    let missing = serde_json::from_str::<Node>(
        r##"{"id":"card","type":"frame","effects":[{"type":"drop-shadow","x":0,"y":2,"spread":0,"color":"#000000"}]}"##,
    )
    .unwrap_err()
    .to_string();
    assert!(missing.contains("blur"));
}

#[test]
fn screen_files_with_token_effects_load_and_save_identically() {
    let text = r##"{
  "schema": "protodactyl/1",
  "id": "card-screen",
  "device": "iphone-15",
  "root": {
    "id": "root",
    "type": "frame",
    "children": [
      {
        "id": "card",
        "type": "frame",
        "effects": [
          "{elevation.md}"
        ]
      }
    ]
  }
}"##;
    let screen: Screen = from_json_bytes(text.as_bytes(), "screens/card-screen.json").unwrap();
    let bytes = to_canonical_bytes(&screen);
    let again: Screen = from_json_bytes(&bytes, "screens/card-screen.json").unwrap();
    assert_eq!(screen, again);
    assert!(
        String::from_utf8(bytes)
            .unwrap()
            .contains("\"{elevation.md}\"")
    );
}

#[test]
fn validation_accepts_a_shadow_token_entry() {
    let p = project_with_card(json!(["{elevation.md}"]), None);
    assert!(validate(&p).is_empty());
}

#[test]
fn validation_reports_an_unknown_shadow_token_with_a_closest_name() {
    let p = project_with_card(json!(["{elevation.mdd}"]), None);
    let d = validate(&p);
    let unknown = first(&d, DiagCode::UnknownToken);
    assert_eq!(unknown.at.as_deref(), Some("card.effects[0]"));
    assert!(unknown.hint.as_deref().unwrap().contains("{elevation.md}"));
}

#[test]
fn validation_reports_a_color_token_in_effects_with_both_types() {
    let p = project_with_card(json!(["{color.primary}"]), None);
    let d = validate(&p);
    let bad = first(&d, DiagCode::InvalidValue);
    assert!(bad.message.contains("card"));
    assert!(bad.message.contains("color.primary"));
    assert!(bad.message.contains("color token, not a shadow"));
}

#[test]
fn validation_reports_a_shadow_token_used_as_a_fill() {
    let p = project_with_card(json!([]), Some("{elevation.md}"));
    let d = validate(&p);
    let bad = first(&d, DiagCode::InvalidValue);
    assert_eq!(bad.at.as_deref(), Some("card.fill"));
    assert!(bad.message.contains("shadow token"));
    assert!(bad.hint.as_deref().unwrap().contains("effects"));
}

#[test]
fn validation_reports_bad_shadow_token_values() {
    let mut p = project_with_card(json!([]), None);
    p.tokens
        .set(
            "elevation.bad",
            Token {
                kind: TokenType::Shadow,
                value: TokenValue::Single(json!({
                    "color": "#000000", "x": 0, "y": 2, "blur": 4, "spread": 0
                })),
            },
        )
        .unwrap();
    p.tokens
        .set(
            "elevation.px",
            Token {
                kind: TokenType::Shadow,
                value: TokenValue::Single(json!({
                    "color": "#000000", "offsetX": "2px", "offsetY": 2, "blur": 4, "spread": 0
                })),
            },
        )
        .unwrap();
    let d = validate(&p);
    let bad: Vec<_> = d
        .iter()
        .filter(|x| x.code == DiagCode::InvalidValue)
        .collect();
    assert_eq!(bad.len(), 2);
    assert!(
        bad.iter()
            .any(|x| x.at.as_deref() == Some("elevation.bad") && x.message.contains("offsetX"))
    );
    assert!(
        bad.iter()
            .all(|x| x.hint.as_deref().unwrap().contains("numbers"))
    );
}

#[test]
fn validation_reports_unknown_and_wrong_typed_shadow_colors() {
    let mut p = project_with_card(json!([]), None);
    p.tokens
        .set(
            "elevation.ghost",
            Token {
                kind: TokenType::Shadow,
                value: TokenValue::Single(json!({
                    "color": "{color.nope}", "offsetX": 0, "offsetY": 2, "blur": 4
                })),
            },
        )
        .unwrap();
    p.tokens
        .set(
            "elevation.loop",
            Token {
                kind: TokenType::Shadow,
                value: TokenValue::Single(json!({
                    "color": "{elevation.md}", "offsetX": 0, "offsetY": 2, "blur": 4
                })),
            },
        )
        .unwrap();
    let d = validate(&p);
    assert!(d.iter().any(|x| x.code == DiagCode::UnknownToken
        && x.at.as_deref() == Some("elevation.ghost")));
    assert!(d.iter().any(|x| x.code == DiagCode::InvalidValue
        && x.at.as_deref() == Some("elevation.loop")
        && x.message.contains("not a color")));
}

fn collect_json(dir: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_json(&path, found);
        } else if path.extension().is_some_and(|ext| ext == "json") {
            found.push(path);
        }
    }
}

fn effects_of(value: &serde_json::Value) -> Vec<(String, serde_json::Value)> {
    fn walk(value: &serde_json::Value, out: &mut Vec<(String, serde_json::Value)>) {
        match value {
            serde_json::Value::Object(map) => {
                if let (Some(id), Some(effects)) = (map.get("id"), map.get("effects")) {
                    out.push((id.to_string(), normalise_colors(effects)));
                }
                map.values().for_each(|child| walk(child, out));
            }
            serde_json::Value::Array(items) => items.iter().for_each(|child| walk(child, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(value, &mut out);
    out
}

fn normalise_colors(value: &serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::String(text) if text.starts_with('#') => {
            match protodactyl_model::Color::parse_hex(text) {
                Ok(color) => json!(color.to_hex()),
                Err(_) => value.clone(),
            }
        }
        serde_json::Value::Array(items) => {
            serde_json::Value::Array(items.iter().map(normalise_colors).collect())
        }
        serde_json::Value::Object(map) => serde_json::Value::Object(
            map.iter()
                .map(|(key, item)| (key.clone(), normalise_colors(item)))
                .collect(),
        ),
        other => other.clone(),
    }
}

#[test]
fn every_fixture_and_example_screen_and_component_keeps_its_effects_on_reserialising() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    collect_json(&root.join("fixtures"), &mut files);
    if let Ok(entries) = std::fs::read_dir(root.join("examples")) {
        for entry in entries.flatten() {
            collect_json(&entry.path().join("design"), &mut files);
        }
    }
    let mut checked = 0;
    let mut with_effects = 0;
    for path in files {
        let text = path.to_string_lossy().replace('\\', "/");
        let screen = text.contains("/design/screens/") && !text.contains("/expected/");
        let component = text.contains("/design/components/") && !text.contains("/expected/");
        if !screen && !component {
            continue;
        }
        let bytes = std::fs::read(&path).unwrap();
        let raw: serde_json::Value = from_json_bytes(&bytes, &text).unwrap();
        let typed = if screen {
            let value: Screen = from_json_bytes(&bytes, &text).unwrap();
            let saved = to_canonical_bytes(&value);
            let reloaded: Screen = from_json_bytes(&saved, &text).unwrap();
            assert_eq!(value, reloaded, "{text} does not reload equal");
            serde_json::to_value(&value).unwrap()
        } else {
            let value: protodactyl_model::Component = from_json_bytes(&bytes, &text).unwrap();
            let saved = to_canonical_bytes(&value);
            let reloaded: protodactyl_model::Component = from_json_bytes(&saved, &text).unwrap();
            assert_eq!(value, reloaded, "{text} does not reload equal");
            serde_json::to_value(&value).unwrap()
        };
        let before = effects_of(&raw);
        assert_eq!(before, effects_of(&typed), "{text} changed its effects");
        with_effects += before.len();
        checked += 1;
    }
    assert!(checked > 20, "only {checked} files checked");
    assert!(with_effects > 0);
}
