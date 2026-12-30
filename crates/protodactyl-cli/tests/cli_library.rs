mod common;

use common::{json_out, protodactyl};

fn sketch(dir: &tempfile::TempDir, text: &str) {
    let output = protodactyl(dir.path())
        .args(["sketch", "-", "--no-render", "--kit", "ios"])
        .write_stdin(text.to_string())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn pull(to: &tempfile::TempDir, from: &tempfile::TempDir, args: &[&str]) -> std::process::Output {
    protodactyl(to.path())
        .args(["component", "pull", "--json"])
        .arg(from.path())
        .args(args)
        .output()
        .unwrap()
}

fn token(dir: &tempfile::TempDir, path: &str) -> String {
    let output = protodactyl(dir.path())
        .args(["token", "list", "--json"])
        .output()
        .unwrap();
    let mut left = vec![json_out(&output)["data"].clone()];
    while let Some(value) = left.pop() {
        match value {
            serde_json::Value::Object(map) if map.values().any(|value| value == path) => {
                return serde_json::Value::Object(map).to_string();
            }
            serde_json::Value::Object(map) => left.extend(map.into_iter().map(|(_, value)| value)),
            serde_json::Value::Array(items) => left.extend(items),
            _ => {}
        }
    }
    String::new()
}

const LIBRARY: &str = "color.brand #B4235A\ncomponent tag\n  row pad=8 bg=brand\n    label $name\ncomponent dish\n  col bg=surface\n    headline $title\n    tag \"New\"\ncomponent other\n  row\n    body $name\n";

#[test]
fn a_pulled_component_brings_what_it_uses_and_nothing_else() {
    let (library, app) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    sketch(&library, LIBRARY);
    sketch(&app, "screen a web-mobile\n  title \"App\"\n");
    let output = pull(&app, &library, &["dish"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    let has = |id: &str| {
        app.path()
            .join(format!("design/components/{id}.json"))
            .is_file()
    };
    assert!(has("dish") && has("tag") && !has("other"));
    assert!(token(&app, "color.brand").contains("#B4235A"));
    sketch(&app, "edit a\n  + into root\n    dish \"Ramen\"\n");
}

#[test]
fn pulling_again_updates_components_and_keeps_own_token_values() {
    let (library, app) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    sketch(&library, LIBRARY);
    sketch(
        &app,
        "color.brand #0F766E\nscreen a web-mobile\n  title \"App\"\n",
    );
    assert!(pull(&app, &library, &[]).status.success());
    sketch(&library, "edit tag\n  ~ root pad=20\n");
    assert!(pull(&app, &library, &["tag"]).status.success());
    let tag = std::fs::read_to_string(app.path().join("design/components/tag.json")).unwrap();
    assert!(tag.contains("20"));
    assert!(token(&app, "color.brand").contains("#0F766E"));
    assert!(pull(&app, &library, &["tag", "--tokens"]).status.success());
    assert!(token(&app, "color.brand").contains("#B4235A"));
}

#[test]
fn an_unknown_component_or_folder_changes_nothing() {
    let (library, app) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    sketch(&library, LIBRARY);
    sketch(&app, "screen a web-mobile\n  title \"App\"\n");
    assert!(!pull(&app, &library, &["tag", "nosuch"]).status.success());
    let empty = tempfile::tempdir().unwrap();
    assert!(!pull(&app, &empty, &[]).status.success());
    assert!(!app.path().join("design/components/tag.json").exists());
}
