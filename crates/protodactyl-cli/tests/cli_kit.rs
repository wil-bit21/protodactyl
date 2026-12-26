mod common;

use std::collections::BTreeMap;

use common::{json_out, protodactyl};
use protodactyl_layout::layout_screen;
use protodactyl_model::{Component, Project, resolve_component, to_canonical_bytes};
use protodactyl_text::FontSet;
use serde_json::{Value, json};

const IOS_COMPONENTS: [&str; 8] = [
    "button",
    "nav-bar",
    "tab-bar",
    "list-cell",
    "text-field",
    "switch",
    "segmented",
    "sheet",
];

const COMPONENTS: [&str; 8] = [
    "button",
    "text-field",
    "app-bar",
    "list-item",
    "card",
    "nav-bar",
    "switch",
    "checkbox",
];

fn all_variant_combinations(component: &Component) -> Vec<BTreeMap<String, Value>> {
    let mut combos: Vec<BTreeMap<String, Value>> = vec![BTreeMap::new()];
    for (axis, values) in &component.variants {
        let mut next = Vec::new();
        for combo in &combos {
            for value in values {
                let mut extended = combo.clone();
                extended.insert(axis.clone(), value.clone());
                next.push(extended);
            }
        }
        combos = next;
    }
    combos
}

#[test]
fn kit_init_validates_clean() {
    let d = tempfile::tempdir().unwrap();
    protodactyl(d.path())
        .args(["init", "--kit", "material3", "--json"])
        .assert()
        .code(0);
    for c in COMPONENTS {
        assert!(
            d.path()
                .join(format!("design/components/{c}.json"))
                .exists(),
            "{c}"
        );
    }
    let v = json_out(
        &protodactyl(d.path())
            .args(["validate", "--json"])
            .output()
            .unwrap(),
    );
    assert_eq!(v["data"]["diagnostics"], json!([]));
}

#[test]
fn every_kit_variant_renders() {
    let d = tempfile::tempdir().unwrap();
    protodactyl(d.path())
        .args(["init", "--kit", "material3", "--json"])
        .assert()
        .code(0);
    let p = Project::load(d.path()).unwrap();
    assert_eq!(p.components.len(), COMPONENTS.len());
    for c in p.components.values() {
        for combo in all_variant_combinations(c) {
            for mode in [None, Some("dark")] {
                let r =
                    resolve_component(&p, c.id.as_str(), &combo, &BTreeMap::new(), mode).unwrap();
                let mut fonts = FontSet::new();
                layout_screen(&r, &mut fonts).unwrap();
            }
        }
    }
}

#[test]
fn unknown_kit_is_usage_in_an_empty_folder_and_in_an_existing_project() {
    let empty = tempfile::tempdir().unwrap();
    let o = protodactyl(empty.path())
        .args(["init", "--kit", "x", "--json"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1));
    let v = json_out(&o);
    assert_eq!(v["error"]["code"], "USAGE");
    let hint = v["error"]["hint"].as_str().unwrap();
    assert!(hint.contains("material3") && hint.contains("ios"), "{hint}");
    assert!(!v["error"]["message"].as_str().unwrap().contains('\n'));
    assert!(!empty.path().join("design").exists());

    let existing = tempfile::tempdir().unwrap();
    protodactyl(existing.path())
        .args(["init", "--json"])
        .assert()
        .code(0);
    let o = protodactyl(existing.path())
        .args(["init", "--kit", "x", "--json"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1));
    let v = json_out(&o);
    assert_eq!(v["error"]["code"], "USAGE");
    let hint = v["error"]["hint"].as_str().unwrap();
    assert!(hint.contains("material3") && hint.contains("ios"), "{hint}");
}

#[test]
fn unknown_kit_in_text_mode_lists_the_possible_values() {
    let d = tempfile::tempdir().unwrap();
    let o = protodactyl(d.path())
        .args(["init", "--kit", "cupertino"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1));
    let err = String::from_utf8(o.stderr).unwrap();
    assert!(err.contains("possible values"), "{err}");
    assert!(err.contains("ios") && err.contains("material3"), "{err}");
}

#[test]
fn kit_name_is_case_exact_and_the_hint_names_the_right_one() {
    let d = tempfile::tempdir().unwrap();
    let o = protodactyl(d.path())
        .args(["init", "--kit", "iOS", "--json"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1));
    let v = json_out(&o);
    assert_eq!(v["error"]["code"], "USAGE");
    assert!(v["error"]["hint"].as_str().unwrap().contains("ios"));
    assert!(!d.path().join("design").exists());
}

#[test]
fn init_help_lists_the_kit_values() {
    let d = tempfile::tempdir().unwrap();
    let o = protodactyl(d.path())
        .args(["init", "--help"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0));
    let out = String::from_utf8(o.stdout).unwrap();
    assert!(out.contains("material3") && out.contains("ios"), "{out}");
}

#[test]
fn a_kit_inside_an_existing_project_says_what_to_do_instead() {
    let d = tempfile::tempdir().unwrap();
    protodactyl(d.path())
        .args(["init", "--json"])
        .assert()
        .code(0);
    let o = protodactyl(d.path())
        .args(["init", "--kit", "ios", "--json"])
        .output()
        .unwrap();
    let v = json_out(&o);
    assert_eq!(v["error"]["code"], "PROJECT_EXISTS");
    let hint = v["error"]["hint"].as_str().unwrap();
    assert!(hint.contains("component put"), "{hint}");
    assert!(hint.contains("another folder"), "{hint}");
}

#[test]
fn kit_list_lists_both() {
    let d = tempfile::tempdir().unwrap();
    let o = protodactyl(d.path())
        .args(["kit", "list", "--json"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0));
    let v = json_out(&o);
    let rows = v["data"].as_array().unwrap();
    let names: Vec<&str> = rows.iter().map(|r| r["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["ios", "material3"]);
    assert!(
        rows[0]["description"]
            .as_str()
            .unwrap()
            .starts_with("iOS look")
    );
    assert!(
        rows[1]["description"]
            .as_str()
            .unwrap()
            .starts_with("Material 3 look")
    );
    let text = protodactyl(d.path())
        .args(["kit", "list"])
        .output()
        .unwrap();
    let text = String::from_utf8(text.stdout).unwrap();
    assert!(text.contains("ios") && text.contains("material3"), "{text}");
}

#[test]
fn kit_show_is_unknown_and_points_at_kit_list() {
    let d = tempfile::tempdir().unwrap();
    let o = protodactyl(d.path())
        .args(["kit", "show", "ios", "--json"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1));
    let v = json_out(&o);
    assert_eq!(v["error"]["code"], "USAGE");
    let hint = v["error"]["hint"].as_str().unwrap();
    assert!(hint.contains("protodactyl kit list"), "{hint}");
}

#[test]
fn clap_errors_carry_possible_values_in_the_hint() {
    let d = tempfile::tempdir().unwrap();
    let o = protodactyl(d.path())
        .args(["render", "home", "--format", "bmp", "--json"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1));
    let v = json_out(&o);
    assert_eq!(v["error"]["code"], "USAGE");
    let message = v["error"]["message"].as_str().unwrap();
    assert!(
        message.contains("bmp") && !message.contains('\n'),
        "{message}"
    );
    let hint = v["error"]["hint"].as_str().unwrap();
    assert!(hint.contains("png") && hint.contains("svg"), "{hint}");
}

#[test]
fn clap_tips_go_into_the_hint() {
    let d = tempfile::tempdir().unwrap();
    let o = protodactyl(d.path())
        .args(["snippet", "lst", "--json"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1));
    let v = json_out(&o);
    let hint = v["error"]["hint"].as_str().unwrap();
    assert!(hint.contains("tip") && hint.contains("list"), "{hint}");
}

fn component_instances(project: &Project) -> Vec<Value> {
    let mut nodes = Vec::new();
    for c in project.components.values() {
        let defaults: BTreeMap<String, Value> = c
            .variants
            .iter()
            .map(|(axis, values)| (axis.clone(), values[0].clone()))
            .collect();
        let mut combos = vec![defaults.clone()];
        for (axis, values) in &c.variants {
            for value in values.iter().skip(1) {
                let mut combo = defaults.clone();
                combo.insert(axis.clone(), value.clone());
                combos.push(combo);
            }
        }
        for (n, combo) in combos.into_iter().enumerate() {
            nodes.push(json!({
                "id": format!("{}-{}", c.id.as_str(), n + 1),
                "type": "instance",
                "component": c.id.as_str(),
                "variant": combo,
            }));
        }
    }
    nodes
}

fn kit_project(kit: &str) -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    protodactyl(d.path())
        .args(["init", "--kit", kit, "--json"])
        .assert()
        .code(0);
    d
}

#[test]
fn ios_kit_validates_and_renders_components() {
    let d = kit_project("ios");
    for c in IOS_COMPONENTS {
        assert!(
            d.path()
                .join(format!("design/components/{c}.json"))
                .exists(),
            "{c}"
        );
    }
    let v = json_out(
        &protodactyl(d.path())
            .args(["validate", "--json"])
            .output()
            .unwrap(),
    );
    assert_eq!(v["data"]["diagnostics"], json!([]));
    let p = Project::load(d.path()).unwrap();
    assert_eq!(p.components.len(), IOS_COMPONENTS.len());
    protodactyl(d.path())
        .args(["screen", "add", "s", "--device", "iphone-15", "--json"])
        .assert()
        .code(0);
    let mut ops = vec![json!({
        "op": "node.set",
        "screen": "s",
        "id": "root",
        "set": {"layout": {"mode": "column", "gap": 8, "padding": [8, 8, 8, 8]}, "safeArea": ["top"], "scroll": {"axis": "y"}},
    })];
    for node in component_instances(&p) {
        ops.push(json!({"op": "node.add", "screen": "s", "parent": "root", "node": node}));
    }
    let applied = protodactyl(d.path())
        .args(["apply", "-", "--json"])
        .write_stdin(serde_json::to_string(&ops).unwrap())
        .output()
        .unwrap();
    assert_eq!(applied.status.code(), Some(0), "{}", json_out(&applied));
    let v = json_out(
        &protodactyl(d.path())
            .args(["validate", "--json"])
            .output()
            .unwrap(),
    );
    assert_eq!(v["data"]["diagnostics"], json!([]), "{v}");
    for mode in ["light", "dark"] {
        let out = d.path().join(format!("{mode}.png"));
        protodactyl(d.path())
            .args(["render", "s", "--mode", mode, "--out"])
            .arg(&out)
            .assert()
            .code(0);
        assert!(std::fs::metadata(&out).unwrap().len() > 1000);
    }
}

#[test]
fn ios_sheet_fill_differs_from_the_screen_backgrounds_in_both_modes() {
    let d = kit_project("ios");
    let p = Project::load(d.path()).unwrap();
    let sheet = serde_json::to_value(&p.components["sheet"].base).unwrap();
    let fill = sheet["fill"]
        .as_str()
        .unwrap()
        .trim_matches(|c| c == '{' || c == '}');
    for mode in ["light", "dark"] {
        let fill = p.tokens.resolve(fill, Some(mode)).unwrap();
        let background = p.tokens.resolve("color.background", Some(mode)).unwrap();
        assert_ne!(fill, background, "{mode} sheet fill equals {background}");
        if mode == "dark" {
            let surface = p.tokens.resolve("color.surface", Some(mode)).unwrap();
            assert_ne!(fill, surface, "{mode} sheet fill equals {surface}");
        }
    }
}

#[test]
fn every_ios_variant_lays_out_in_both_modes() {
    let d = kit_project("ios");
    let p = Project::load(d.path()).unwrap();
    for c in p.components.values() {
        for combo in all_variant_combinations(c) {
            for mode in [None, Some("dark")] {
                let r =
                    resolve_component(&p, c.id.as_str(), &combo, &BTreeMap::new(), mode).unwrap();
                let mut fonts = FontSet::new();
                layout_screen(&r, &mut fonts).unwrap();
            }
        }
    }
}

#[test]
fn ios_kit_uses_icon_names_and_only_the_bundled_font() {
    let d = kit_project("ios");
    let icons: Vec<_> = std::fs::read_dir(d.path().join("design/assets/icons"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(icons, [".gitkeep"]);
    let p = Project::load(d.path()).unwrap();
    let tokens = p.tokens.to_json().to_string();
    assert!(!tokens.contains("SF Pro"));
    assert_eq!(
        tokens.matches("\"fontFamily\"").count(),
        tokens.matches("\"fontFamily\":\"Inter\"").count()
    );
    for c in p.components.values() {
        let text = serde_json::to_string(c).unwrap();
        assert!(!text.contains(".svg"), "{}", c.id.as_str());
    }
}

#[test]
fn ios_tokens_carry_the_snippet_contract_and_ios_sizes() {
    let d = kit_project("ios");
    let p = Project::load(d.path()).unwrap();
    for path in [
        "color.surface",
        "color.on-surface",
        "color.on-surface-variant",
        "color.primary",
        "color.on-primary",
        "color.outline-variant",
        "color.surface-container",
        "space.xs",
        "space.sm",
        "space.md",
        "space.lg",
        "radius.sm",
        "radius.md",
        "radius.lg",
        "radius.full",
        "type.title",
        "type.body",
        "type.label",
        "type.caption",
        "elevation.sm",
        "elevation.md",
        "elevation.lg",
    ] {
        assert!(p.tokens.get(path).is_some(), "{path}");
    }
    assert_eq!(
        p.tokens.resolve("color.primary", Some("light")).unwrap(),
        json!("#007AFF")
    );
    assert_eq!(
        p.tokens.resolve("color.primary", Some("dark")).unwrap(),
        json!("#0A84FF")
    );
    let title = p.tokens.resolve("type.title", None).unwrap();
    assert_eq!(title["fontSize"], 34);
    let body = p.tokens.resolve("type.body", None).unwrap();
    assert_eq!(body["fontSize"], 17);
    assert_eq!(body["fontFamily"], "Inter");
}

#[test]
fn starter_tokens_carry_the_contract_with_the_snippet_values() {
    let d = tempfile::tempdir().unwrap();
    protodactyl(d.path())
        .args(["init", "--json"])
        .assert()
        .code(0);
    let p = Project::load(d.path()).unwrap();
    let snippet_tokens: Value = serde_json::from_slice(
        &std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../protodactyl-ops/snippets/tokens.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let snippet_tokens = protodactyl_model::Tokens::from_json(&snippet_tokens).unwrap();
    let mut checked = 0;
    for (path, token) in snippet_tokens.entries() {
        let starter = p
            .tokens
            .get(path)
            .unwrap_or_else(|| panic!("starter lacks {path}"));
        assert_eq!(starter, token, "{path}");
        checked += 1;
    }
    assert_eq!(checked, 22);
}

#[test]
fn material3_tokens_carry_the_whole_contract() {
    let d = kit_project("material3");
    let p = Project::load(d.path()).unwrap();
    for path in [
        "color.surface",
        "color.on-surface",
        "color.on-surface-variant",
        "color.primary",
        "color.on-primary",
        "color.outline-variant",
        "color.surface-container",
        "space.xs",
        "space.sm",
        "space.md",
        "space.lg",
        "radius.sm",
        "radius.md",
        "radius.lg",
        "radius.full",
        "type.title",
        "type.body",
        "type.label",
        "type.caption",
        "elevation.sm",
        "elevation.md",
        "elevation.lg",
    ] {
        assert!(p.tokens.get(path).is_some(), "{path}");
    }
}

#[test]
fn kit_tokens_override_starter_and_include_kit_set() {
    let d = tempfile::tempdir().unwrap();
    protodactyl(d.path())
        .args(["init", "--kit", "material3", "--json"])
        .assert()
        .code(0);
    let p = Project::load(d.path()).unwrap();
    for path in [
        "color.primary",
        "color.error",
        "color.surface-container-highest",
        "space.xl",
        "radius.full",
        "radius.xl",
        "type.caption",
        "elevation.sm",
        "elevation.md",
        "elevation.lg",
    ] {
        assert!(p.tokens.get(path).is_some(), "{path}");
    }
    assert_eq!(
        p.tokens.resolve("color.primary", Some("light")).unwrap(),
        json!("#6750A4")
    );
    assert_eq!(p.tokens.resolve("radius.full", None).unwrap(), json!(999));
}

#[test]
fn kit_files_are_canonical() {
    let kits = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("kits");
    let mut files = Vec::new();
    for (kit, components) in [("material3", COMPONENTS), ("ios", IOS_COMPONENTS)] {
        let root = kits.join(kit);
        files.push(root.join("tokens.json"));
        for c in components {
            files.push(root.join(format!("components/{c}.json")));
        }
    }
    for f in files {
        let bytes = std::fs::read(&f).unwrap();
        let v: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(to_canonical_bytes(&v), bytes, "{}", f.display());
    }
}
