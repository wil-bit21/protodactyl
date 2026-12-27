mod common;

use std::collections::BTreeMap;
use std::path::Path;

use common::{copy_fixture, json_out, protodactyl};
use protodactyl_layout::{LayoutTree, layout_screen};
use protodactyl_model::{DiskAssets, Project, ScreenRef, resolve_screen};
use protodactyl_ops::snippets;
use protodactyl_render::{RenderOptions, render_image};
use protodactyl_text::FontSet;
use serde_json::{Value, json};

const FOUR: [&str; 4] = ["app-bar", "search-bar", "chip-row", "tab-bar"];

fn run(dir: &Path, args: &[&str]) -> (i32, Value) {
    let output = protodactyl(dir).args(args).output().unwrap();
    (output.status.code().unwrap(), json_out(&output))
}

fn ok(dir: &Path, args: &[&str]) -> Value {
    let (code, v) = run(dir, args);
    assert_eq!(code, 0, "{args:?}: {v}");
    v["data"].clone()
}

fn adaptive_names() -> Vec<&'static str> {
    snippets::names()
        .into_iter()
        .filter(|name| {
            snippets::get(name)
                .unwrap()
                .params
                .get("platform")
                .is_some_and(|def| def.choices.iter().any(|c| c == "adaptive"))
        })
        .collect()
}

fn draw(name: &str, platform: &str, device: &str) -> (LayoutTree, Vec<u8>) {
    let dir = copy_fixture("basic");
    let mut project = Project::load(dir.path()).unwrap();
    let snippet = snippets::get(name).unwrap();
    let mut params = BTreeMap::from([("platform".to_string(), json!(platform))]);
    if snippet.params.contains_key("category") {
        params.insert("category".to_string(), json!("none"));
    }
    let node = snippets::expand(&snippet, "it", &params).unwrap();
    for (path, token) in snippets::missing_tokens(&project.tokens, &snippet) {
        project.tokens.set(&path, token).unwrap();
    }
    let screen = project.screens.get_mut("login").unwrap();
    screen.states.clear();
    screen.root.children = vec![node];
    let sref = ScreenRef::parse("login").unwrap();
    let resolved = resolve_screen(&project, &sref, None, Some(device))
        .unwrap_or_else(|e| panic!("{name} {platform} {device}: {}", e.message));
    let assets = DiskAssets::new(project.design_dir());
    let mut fonts = FontSet::from_project(&project.manifest, &assets).unwrap();
    let layout = layout_screen(&resolved, &mut fonts).unwrap();
    let options = RenderOptions::default();
    let image = render_image(&resolved, &layout, &mut fonts, &assets, &options).unwrap();
    (layout, image.rgba)
}

fn same_as(form: &str, device: &str) {
    let names = adaptive_names();
    for name in FOUR {
        assert!(names.contains(&name), "{name} is not adaptive");
    }
    for name in names {
        let adaptive = draw(name, "adaptive", device);
        let plain = draw(name, form, device);
        assert_eq!(adaptive.0, plain.0, "{name}: layout on {device}");
        assert!(adaptive.1 == plain.1, "{name}: pixels on {device}");
    }
}

#[test]
fn adaptive_ios_equals_m10_expansion() {
    same_as("ios", "iphone-15");
}

#[test]
fn adaptive_android_equals_android_expansion() {
    same_as("android", "pixel-8");
}

fn project(names: &[&str]) -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    ok(d.path(), &["init", "--json"]);
    ok(
        d.path(),
        &["screen", "add", "s", "--device", "iphone-15", "--json"],
    );
    for name in names {
        ok(
            d.path(),
            &["snippet", "insert", "s", name, "--parent", "root", "--json"],
        );
    }
    d
}

fn inspect(dir: &Path, screen: &str, device: &str) -> Value {
    ok(
        dir,
        &[
            "inspect", screen, "--device", device, "--format", "json", "--json",
        ],
    )
}

fn find<'a>(node: &'a Value, id: &str) -> Option<&'a Value> {
    if node["id"] == id {
        return Some(node);
    }
    node["children"]
        .as_array()?
        .iter()
        .find_map(|child| find(child, id))
}

fn need<'a>(data: &'a Value, id: &str) -> &'a Value {
    find(&data["root"], id).unwrap_or_else(|| panic!("no {id} in {data:#}"))
}

fn rect(data: &Value, id: &str) -> [f64; 4] {
    let found = need(data, id)["box"].as_array().unwrap();
    std::array::from_fn(|i| found[i].as_f64().unwrap())
}

fn shown(data: &Value, id: &str) -> bool {
    find(&data["root"], id).is_some_and(|node| node["hidden"] != json!(true))
}

fn resolved<'a>(data: &'a Value, id: &str, field: &str) -> &'a Value {
    &need(data, id)["resolved"][field]
}

#[test]
fn tab_bar_material_geometry() {
    let d = project(&["tab-bar"]);
    ok(
        d.path(),
        &["screen", "add", "two", "--device", "pixel-8", "--json"],
    );
    ok(
        d.path(),
        &[
            "snippet",
            "insert",
            "two",
            "tab-bar",
            "--parent",
            "root",
            "--set",
            "selected=2",
            "--json",
        ],
    );
    let data = inspect(d.path(), "two", "pixel-8");
    let inset = data["insets"][2].as_f64().unwrap();
    assert!(inset > 0.0);
    let bar = rect(&data, "tab-bar");
    assert_eq!(bar[3], 80.0 + inset);
    let item = rect(&data, "tab-bar-item-2");
    let pill = rect(&data, "tab-bar-item-2-indicator");
    assert_eq!([pill[2], pill[3]], [64.0, 32.0]);
    assert_eq!(pill[1] - item[1], 12.0);
    assert_eq!(pill[0] + 32.0, item[0] + item[2] / 2.0);
    let icon = rect(&data, "tab-bar-item-2-icon");
    assert_eq!([icon[1] - item[1], icon[3]], [16.0, 24.0]);
    let label = rect(&data, "tab-bar-item-2-label");
    assert_eq!([label[1] - item[1], label[3]], [48.0, 16.0]);
    for i in [1, 3, 4] {
        assert!(!shown(&data, &format!("tab-bar-item-{i}-indicator")), "{i}");
    }
    assert!(find(&data["root"], "tab-bar-divider").is_none());
    let screen = std::fs::read_to_string(d.path().join("design/screens/two.json")).unwrap();
    let file: Value = serde_json::from_str(&screen).unwrap();
    let android = |id: &str| find(&file["root"], id).unwrap()["platformSet"]["android"].clone();
    assert_eq!(android("tab-bar-item-1-label")["style.fontSize"], 12);
    assert_eq!(
        android("tab-bar-item-1-label")["style.fontWeight"],
        Value::Null
    );
    assert_eq!(android("tab-bar-item-2-label")["style.fontWeight"], 700);
    let indicator = find(&file["root"], "tab-bar-item-2-indicator").unwrap();
    assert_eq!(indicator["radius"], 16);
    assert_eq!(indicator["opacity"], 0.16);
}

#[test]
fn search_bar_material_geometry() {
    let d = project(&["search-bar"]);
    let data = inspect(d.path(), "s", "pixel-8");
    let pill = rect(&data, "search-bar-pill");
    assert_eq!(pill[3], 56.0);
    let icon = rect(&data, "search-bar-icon");
    assert_eq!([icon[0] - pill[0], icon[2], icon[3]], [16.0, 24.0, 24.0]);
    assert_eq!(rect(&data, "search-bar-placeholder")[0] - pill[0], 52.0);
    let node = snippets::expand(
        &snippets::get("search-bar").unwrap(),
        "it",
        &BTreeMap::from([("platform".to_string(), json!("android"))]),
    )
    .unwrap();
    let pill = serde_json::to_value(node.find("it-pill").unwrap()).unwrap();
    assert_eq!(pill["radius"], 28);
    assert!(pill.get("stroke").is_none() && pill.get("effects").is_none());
}

#[test]
fn chip_material_geometry() {
    let d = project(&["chip-row"]);
    let data = inspect(d.path(), "s", "pixel-8");
    let on = rect(&data, "chip-row-chip-1");
    let off = rect(&data, "chip-row-chip-2");
    assert_eq!([on[3], off[3]], [32.0, 32.0]);
    let check = rect(&data, "chip-row-chip-1-check");
    assert_eq!([check[0] - on[0], check[2], check[3]], [8.0, 18.0, 18.0]);
    assert_eq!(rect(&data, "chip-row-chip-1-label")[0] - on[0], 34.0);
    assert_eq!(rect(&data, "chip-row-chip-2-label")[0] - off[0], 16.0);
    assert_eq!(off[0] - on[0] - on[2], 8.0);
    assert_eq!(rect(&data, "chip-row-chip-1-tint"), on);
    assert!(!shown(&data, "chip-row-chip-2-check"));
    assert!(!shown(&data, "chip-row-chip-2-tint"));
    let node = snippets::expand(
        &snippets::get("chip-row").unwrap(),
        "it",
        &BTreeMap::from([("platform".to_string(), json!("android"))]),
    )
    .unwrap();
    let chip = |id: &str| serde_json::to_value(node.find(id).unwrap()).unwrap();
    assert_eq!(chip("it-chip-1")["radius"], 8);
    assert!(chip("it-chip-1").get("stroke").is_none());
    assert_eq!(
        chip("it-chip-2")["stroke"],
        json!({ "color": "{color.outline-variant}", "width": 1 })
    );
}

#[test]
fn app_bar_material_geometry() {
    let d = project(&["app-bar"]);
    let data = inspect(d.path(), "s", "pixel-8");
    let inset = data["insets"][0].as_f64().unwrap();
    assert!(inset > 0.0);
    assert_eq!(rect(&data, "app-bar")[3], 64.0 + inset);
    assert_eq!(rect(&data, "app-bar-title")[0], 52.0);
    let leading = rect(&data, "app-bar-leading-icon");
    assert_eq!([leading[0], leading[2]], [16.0, 24.0]);
    let action = rect(&data, "app-bar-action-icon");
    let width = data["width"].as_f64().unwrap();
    assert_eq!(action[0] + action[2], width - 16.0);
    let src = resolved(&data, "app-bar-leading-icon", "src").to_string()
        + &need(&data, "app-bar-leading-icon").to_string();
    assert!(src.contains("arrow-left"), "{src}");
}

#[test]
fn shared_nodes_keep_one_id() {
    let d = project(&["tab-bar"]);
    let ios = inspect(d.path(), "s", "iphone-15");
    let android = inspect(d.path(), "s", "pixel-8");
    need(&ios, "tab-bar-item-2-label");
    need(&android, "tab-bar-item-2-label");
    need(&ios, "tab-bar-divider");
    assert!(find(&android["root"], "tab-bar-divider").is_none());
    assert!(find(&ios["root"], "tab-bar-item-1-indicator").is_none());
}

#[test]
fn edits_after_adaptive_insert_follow_both_platforms() {
    let d = project(&["tab-bar"]);
    let dir = d.path();
    ok(
        dir,
        &[
            "node",
            "set",
            "s/tab-bar-item-2-label",
            "text=Find",
            "--json",
        ],
    );
    for device in ["iphone-15", "pixel-8"] {
        let data = inspect(dir, "s", device);
        let label = need(&data, "tab-bar-item-2-label").to_string();
        assert!(label.contains("Find"), "{device}: {label}");
    }
    let data = ok(dir, &["node", "set", "s/tab-bar", "fill=#ffffff", "--json"]);
    assert_eq!(
        data["notes"],
        json!([
            "\"fill\" is also set for android in platformSet; set platformSet.android.fill too, or unset it"
        ])
    );
    ok(dir, &["state", "add", "s", "second", "--json"]);
    ok(
        dir,
        &[
            "state",
            "override",
            "s",
            "second",
            "tab-bar-item-2-indicator",
            "visible=true",
            "--json",
        ],
    );
    let ios = inspect(dir, "s@second", "iphone-15");
    assert!(find(&ios["root"], "tab-bar-item-2-indicator").is_none());
    let android = inspect(dir, "s@second", "pixel-8");
    assert!(shown(&android, "tab-bar-item-2-indicator"));
    let before = inspect(dir, "s", "pixel-8");
    ok(dir, &["node", "rm", "s/tab-bar-divider", "--json"]);
    assert_eq!(inspect(dir, "s", "pixel-8"), before);
}

#[test]
fn adaptive_snippets_add_no_warnings() {
    for kit in [None, Some("material3"), Some("ios")] {
        for device in ["iphone-15", "pixel-8"] {
            let d = tempfile::tempdir().unwrap();
            let mut init = vec!["init", "--json"];
            init.extend(kit.iter().flat_map(|kit| ["--kit", kit]));
            ok(d.path(), &init);
            ok(
                d.path(),
                &["screen", "add", "s", "--device", device, "--json"],
            );
            for name in snippets::names() {
                ok(
                    d.path(),
                    &["snippet", "insert", "s", name, "--parent", "root", "--json"],
                );
            }
            let data = ok(d.path(), &["validate", "--json"]);
            let own: Vec<&Value> = data["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|item| item["code"] != "OFF_SCREEN" && item["code"] != "TEXT_OVERLAP")
                .collect();
            assert!(own.is_empty(), "{kit:?} {device}: {own:?}");
        }
    }
}
