use std::collections::BTreeMap;
use std::path::Path;

use protodactyl_model::{ErrorCode, Project};
use protodactyl_ops::Op;
use protodactyl_ops::run::{WriteOpts, run_ops};
use serde_json::{Value, json};

fn copy_fixture(name: &str) -> tempfile::TempDir {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(name);
    let dir = tempfile::tempdir().unwrap();
    copy_dir(&source, dir.path());
    dir
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn ops(value: Value) -> Vec<Op> {
    serde_json::from_value(value).unwrap()
}

fn write() -> WriteOpts {
    WriteOpts {
        dry_run: false,
        restore: false,
        record: None,
        expect_rev: None,
        replace_assets_prefixes: Vec::new(),
    }
}

fn snapshot(root: &Path) -> Vec<(String, Vec<u8>)> {
    fn walk(dir: &Path, prefix: &str, out: &mut Vec<(String, Vec<u8>)>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
            if name == ".protodactyl" {
                continue;
            }
            if entry.file_type().unwrap().is_dir() {
                walk(&entry.path(), &format!("{name}/"), out);
            } else {
                out.push((name, std::fs::read(entry.path()).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    walk(&root.join("design"), "", &mut out);
    out.sort();
    out
}

fn refuse(root: &Path, op: Value) -> Value {
    let before = snapshot(root);
    let error = run_ops(root, ops(json!([op])), &write(), &BTreeMap::new()).unwrap_err();
    assert_eq!(error.code, ErrorCode::ValidationFailed, "{error:?}");
    assert_eq!(
        snapshot(root),
        before,
        "a refused write must change nothing"
    );
    let diagnostics = error.details.unwrap()["diagnostics"].clone();
    let list = diagnostics.as_array().unwrap();
    assert_eq!(list.len(), 1, "{diagnostics}");
    list[0].clone()
}

fn accepted(root: &Path, op: Value) {
    run_ops(root, ops(json!([op])), &write(), &BTreeMap::new()).unwrap();
}

#[test]
fn node_set_with_a_wrong_type_is_refused_and_nothing_is_written() {
    let dir = copy_fixture("basic");
    let diagnostic = refuse(
        dir.path(),
        json!({"op": "node.set", "screen": "login", "id": "title", "set": {"fill": "{space.md}"}}),
    );
    assert_eq!(diagnostic["code"], "INVALID_VALUE");
    assert_eq!(diagnostic["file"], "screens/login.json");
    assert_eq!(diagnostic["at"], "title.fill");
    assert_eq!(
        diagnostic["message"],
        "fill of login/title is bound to {space.md}, a dimension token; fill takes a color token"
    );
    assert_eq!(
        diagnostic["details"],
        json!({
            "node": "login/title", "field": "fill", "token": "space.md",
            "tokenType": "dimension", "expected": ["color"]
        })
    );
    assert!(
        diagnostic["hint"]
            .as_str()
            .unwrap()
            .contains("protodactyl token list")
    );
    accepted(
        dir.path(),
        json!({"op": "node.set", "screen": "login", "id": "title", "set": {"fill": "{color.primary}"}}),
    );
}

#[test]
fn node_add_with_a_wrong_type_is_refused() {
    let dir = copy_fixture("basic");
    let diagnostic = refuse(
        dir.path(),
        json!({"op": "node.add", "screen": "login", "parent": "root",
            "node": {"id": "chip", "type": "frame", "layout": {"mode": "row", "gap": "{color.primary}"}}}),
    );
    assert_eq!(diagnostic["details"]["field"], "layout.gap");
    assert_eq!(diagnostic["details"]["node"], "login/chip");
    assert_eq!(diagnostic["details"]["tokenType"], "color");
    accepted(
        dir.path(),
        json!({"op": "node.add", "screen": "login", "parent": "root",
            "node": {"id": "chip", "type": "frame", "layout": {"mode": "row", "gap": "{space.sm}"}}}),
    );
}

#[test]
fn screen_put_with_a_wrong_type_is_refused() {
    let dir = copy_fixture("basic");
    let diagnostic = refuse(
        dir.path(),
        json!({"op": "screen.put", "screen": {"schema": "protodactyl/1", "id": "promo",
            "root": {"id": "root", "type": "text", "text": "Hi", "style": "{color.primary}"}}}),
    );
    assert_eq!(diagnostic["file"], "screens/promo.json");
    assert_eq!(diagnostic["details"]["node"], "promo/root");
    assert_eq!(diagnostic["details"]["expected"], json!(["typography"]));
    accepted(
        dir.path(),
        json!({"op": "screen.put", "screen": {"schema": "protodactyl/1", "id": "promo",
            "root": {"id": "root", "type": "text", "text": "Hi", "style": "{type.body}"}}}),
    );
}

#[test]
fn component_put_and_set_with_a_wrong_type_are_refused() {
    let dir = copy_fixture("basic");
    let project = Project::load(dir.path()).unwrap();
    let mut component = serde_json::to_value(project.component("button").unwrap()).unwrap();
    component["base"]["radius"] = json!("{color.primary}");
    let diagnostic = refuse(
        dir.path(),
        json!({"op": "component.put", "component": component}),
    );
    assert_eq!(diagnostic["file"], "components/button.json");
    assert_eq!(diagnostic["details"]["node"], "button/button");
    assert_eq!(diagnostic["details"]["field"], "radius");

    let diagnostic = refuse(
        dir.path(),
        json!({"op": "component.set", "id": "button", "set": {"base.fill": "{space.md}"}}),
    );
    assert_eq!(diagnostic["details"]["field"], "fill");
    assert_eq!(diagnostic["details"]["tokenType"], "dimension");
    accepted(
        dir.path(),
        json!({"op": "component.set", "id": "button", "set": {"base.fill": "{color.surface}"}}),
    );
}

#[test]
fn state_override_with_a_wrong_type_is_refused() {
    let dir = copy_fixture("basic");
    let diagnostic = refuse(
        dir.path(),
        json!({"op": "state.override", "screen": "login", "state": "promo",
            "override": {"op": "set", "target": "title", "set": {"fill": "{space.md}"}}}),
    );
    assert_eq!(diagnostic["at"], "states.promo.overrides[0]");
    assert_eq!(diagnostic["details"]["token"], "space.md");
    accepted(
        dir.path(),
        json!({"op": "state.override", "screen": "login", "state": "promo",
            "override": {"op": "set", "target": "title", "set": {"fill": "{color.primary}"}}}),
    );
}

#[test]
fn snippet_insert_bound_to_a_token_of_the_wrong_type_is_refused() {
    let dir = copy_fixture("basic");
    let tokens_path = dir.path().join("design/tokens.json");
    let mut tokens: Value = serde_json::from_slice(&std::fs::read(&tokens_path).unwrap()).unwrap();
    tokens["radius"]["lg"] =
        json!({"$type": "color", "$value": {"light": "#FF0000", "dark": "#00FF00"}});
    std::fs::write(&tokens_path, serde_json::to_vec_pretty(&tokens).unwrap()).unwrap();
    let before = snapshot(dir.path());
    let error = run_ops(
        dir.path(),
        ops(json!([{
            "op": "snippet.insert", "screen": "login", "parent": "root",
            "snippet": "card", "id": "promo", "params": {"title": "Pad Thai"}
        }])),
        &write(),
        &BTreeMap::new(),
    )
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::ValidationFailed);
    assert_eq!(snapshot(dir.path()), before);
    let diagnostics = error.details.unwrap()["diagnostics"].clone();
    let found = diagnostics
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["details"]["token"] == "radius.lg")
        .unwrap_or_else(|| panic!("{diagnostics}"));
    assert_eq!(found["details"]["field"], "radius");
    assert_eq!(found["details"]["tokenType"], "color");
}

#[test]
fn a_wrong_type_already_in_the_project_does_not_block_unrelated_writes() {
    let dir = copy_fixture("basic");
    let screen_path = dir.path().join("design/screens/login.json");
    let text = std::fs::read_to_string(&screen_path).unwrap().replacen(
        "{color.on-surface}",
        "{space.md}",
        1,
    );
    std::fs::write(&screen_path, text).unwrap();
    accepted(
        dir.path(),
        json!({"op": "node.set", "screen": "home", "id": "greeting", "set": {"text": "Hello"}}),
    );
}
