mod common;

use common::copy_fixture;
use protodactyl_model::Project;
use protodactyl_model::validate::{DiagCode, Severity, validate};
use serde_json::json;

fn project() -> (tempfile::TempDir, Project) {
    let dir = copy_fixture("basic");
    let project = Project::load(dir.path()).unwrap();
    (dir, project)
}

#[test]
fn undeclared_mode_key_on_a_screen_names_the_declared_modes() {
    let (_dir, mut p) = project();
    p.screens.get_mut("login").unwrap().status_bar =
        Some(serde_json::from_value(json!({ "night": "light-content" })).unwrap());
    let found: Vec<_> = validate(&p)
        .into_iter()
        .filter(|d| d.code == DiagCode::UnknownMode)
        .collect();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].severity, Severity::Error);
    assert_eq!(found[0].at.as_deref(), Some("statusBar.night"));
    assert!(found[0].message.contains("night"), "{}", found[0].message);
    let hint = found[0].hint.clone().unwrap();
    assert!(hint.contains("light") && hint.contains("dark"), "{hint}");
}

#[test]
fn undeclared_mode_key_on_a_state_is_reported_with_the_state_path() {
    let (_dir, mut p) = project();
    let state = serde_json::from_value(json!({
        "statusBar": { "dim": "dark-content" },
        "overrides": []
    }))
    .unwrap();
    p.screens
        .get_mut("login")
        .unwrap()
        .states
        .insert("sheet".into(), state);
    let found: Vec<_> = validate(&p)
        .into_iter()
        .filter(|d| d.code == DiagCode::UnknownMode)
        .collect();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].at.as_deref(), Some("states.sheet.statusBar.dim"));
}

#[test]
fn declared_modes_and_plain_styles_validate_clean() {
    let (_dir, mut p) = project();
    p.screens.get_mut("login").unwrap().status_bar = Some(
        serde_json::from_value(json!({ "light": "dark-content", "dark": "light-content" }))
            .unwrap(),
    );
    p.screens.get_mut("home").unwrap().status_bar =
        Some(serde_json::from_value(json!("light-content")).unwrap());
    assert!(validate(&p).is_empty());
}

#[test]
fn status_bar_on_a_node_says_it_belongs_on_the_screen() {
    let bytes = br#"{"id": "a", "type": "frame", "statusBar": "light-content"}"#;
    let error =
        protodactyl_model::from_json_bytes::<protodactyl_model::Node>(bytes, "screens/a.json")
            .unwrap_err();
    let hint = error.hint.unwrap();
    assert!(hint.contains("top level of the screen file"), "{hint}");
}
