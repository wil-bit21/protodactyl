use std::collections::BTreeMap;

use protodactyl_model::path::{apply_set, parse_cli_value, set_path, unset_path};
use protodactyl_model::schema::FileKind;
use protodactyl_model::{ErrorCode, Node, SizeValue};
use serde_json::json;

fn frame() -> Node {
    serde_json::from_value(json!({"id":"a","type":"frame","layout":{"mode":"column"}})).unwrap()
}

#[test]
fn cli_values() {
    assert_eq!(parse_cli_value("48"), json!(48));
    assert_eq!(parse_cli_value("true"), json!(true));
    assert_eq!(parse_cli_value("{color.primary}"), json!("{color.primary}"));
    assert_eq!(parse_cli_value("Sign in"), json!("Sign in"));
    assert_eq!(parse_cli_value("\"48\""), json!("48"));
}

#[test]
fn set_path_creates_nested_and_indexes_arrays() {
    let mut v = json!({"padding": [1, 2, 3, 4]});
    set_path(&mut v, "layout.gap", json!(8)).unwrap();
    set_path(&mut v, "padding.0", json!(16)).unwrap();
    assert_eq!(v, json!({"padding": [16, 2, 3, 4], "layout": {"gap": 8}}));
}

#[test]
fn set_path_errors() {
    let mut v = json!({"a": {"b": 1}, "p": [1]});
    for path in ["a.0", "p.5", "a.b.c", "p.x"] {
        let e = set_path(&mut v, path, json!(1)).unwrap_err();
        assert_eq!(e.code, ErrorCode::InvalidProperty, "{path}");
        assert!(e.message.contains(path), "{path}");
    }
}

#[test]
fn unset_path_removes_and_ignores_missing() {
    let mut v = json!({"a": {"b": 1, "c": 2}});
    unset_path(&mut v, "a.b").unwrap();
    unset_path(&mut v, "a.zzz").unwrap();
    unset_path(&mut v, "x.y.z").unwrap();
    assert_eq!(v, json!({"a": {"c": 2}}));
}

#[test]
fn apply_set_on_node() {
    let set = BTreeMap::from([
        ("layout.gap".to_string(), json!("{space.md}")),
        ("size.w".to_string(), json!("fill")),
    ]);
    let n = apply_set(&frame(), FileKind::Screen, &["root"], &set).unwrap();
    assert_eq!(n.size.unwrap().w, Some(SizeValue::Fill));
}

#[test]
fn typo_gets_suggestion() {
    let set = BTreeMap::from([("layot.gap".to_string(), json!(8))]);
    let e = apply_set(&frame(), FileKind::Screen, &["root"], &set).unwrap_err();
    assert_eq!(e.code, ErrorCode::InvalidProperty);
    assert!(e.message.contains("layot.gap"));
    assert!(e.hint.unwrap().contains("did you mean \"layout\""));
}

#[test]
fn nested_typo_gets_suggestion() {
    let set = BTreeMap::from([("layout.paddng".to_string(), json!(8))]);
    let e = apply_set(&frame(), FileKind::Screen, &["root"], &set).unwrap_err();
    assert_eq!(e.code, ErrorCode::InvalidProperty);
    assert!(e.message.contains("layout.paddng"));
    assert!(e.hint.unwrap().contains("\"padding\""));
}

#[test]
fn far_typo_lists_valid_properties() {
    let set = BTreeMap::from([("qqqqqq".to_string(), json!(8))]);
    let e = apply_set(&frame(), FileKind::Screen, &["root"], &set).unwrap_err();
    assert_eq!(e.code, ErrorCode::InvalidProperty);
    let hint = e.hint.unwrap();
    assert!(hint.starts_with("valid properties here: "));
    assert!(hint.contains("layout"));
}

#[test]
fn bad_value_names_the_path() {
    let set = BTreeMap::from([("opacity".to_string(), json!("high"))]);
    let e = apply_set(&frame(), FileKind::Screen, &["root"], &set).unwrap_err();
    assert_eq!(e.code, ErrorCode::InvalidValue);
    assert!(e.message.starts_with("invalid value for \"opacity\": "));
}

fn plain() -> Node {
    serde_json::from_value(json!({"id":"a","type":"frame"})).unwrap()
}

#[test]
fn batch_sets_required_fields_together() {
    let set = BTreeMap::from([
        ("layout.gap".to_string(), json!(8)),
        ("layout.mode".to_string(), json!("column")),
    ]);
    assert!(apply_set(&plain(), FileKind::Screen, &["root"], &set).is_ok());
    let set = BTreeMap::from([
        ("position.x".to_string(), json!(1)),
        ("position.y".to_string(), json!(2)),
    ]);
    assert!(apply_set(&plain(), FileKind::Screen, &["root"], &set).is_ok());
}

#[test]
fn missing_required_field_is_invalid_value() {
    let set = BTreeMap::from([("layout.gap".to_string(), json!(8))]);
    let e = apply_set(&plain(), FileKind::Screen, &["root"], &set).unwrap_err();
    assert_eq!(e.code, ErrorCode::InvalidValue);
    assert!(e.message.contains("mode"));
    assert!(e.message.contains("layout.gap"));
}

#[test]
fn empty_segments_are_rejected() {
    for path in ["", "a..b", "a.", ".a", "props."] {
        let mut v = json!({});
        let e = set_path(&mut v, path, json!(1)).unwrap_err();
        assert_eq!(e.code, ErrorCode::InvalidProperty, "{path}");
        assert_eq!(
            e.message,
            format!("empty segment in property path \"{path}\"")
        );
        let e = unset_path(&mut v, path).unwrap_err();
        assert_eq!(e.code, ErrorCode::InvalidProperty, "{path}");
        assert_eq!(v, json!({}));
    }
}
