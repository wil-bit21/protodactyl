mod common;

use std::path::{Path, PathBuf};

use protodactyl_model::validate::{DiagCode, Diagnostic, Severity, validate};
use protodactyl_model::{
    Component, Flows, PlatformForm, Project, ResolveOptions, ResolvedNode, ResolvedPaint,
    ResolvedScreen, Screen, ScreenRef, SizeSpec, from_json_bytes, resolve_screen,
    resolve_screen_with, to_canonical_bytes,
};
use serde_json::{Value, json};

const IPHONE: &str = "iphone-15";
const PIXEL: &str = "pixel-8";

fn shop_children() -> Vec<Value> {
    vec![
        json!({ "id": "title", "type": "text", "text": "Shop" }),
        json!({
            "id": "divider", "type": "rect", "platform": "ios",
            "size": { "w": "fill", "h": 1 }
        }),
        json!({
            "id": "pill", "type": "frame", "platform": "android",
            "size": { "w": 80, "h": 24 }
        }),
        json!({
            "id": "row", "type": "frame",
            "size": { "w": "fill", "h": 40 },
            "fill": "{color.primary}",
            "platformSet": { "android": { "size.h": 80, "fill": "{color.surface}" } }
        }),
    ]
}

fn shop(children: Vec<Value>, states: Value) -> Value {
    json!({
        "schema": "protodactyl/1",
        "id": "shop",
        "device": IPHONE,
        "root": {
            "id": "root", "type": "frame",
            "layout": { "mode": "column", "gap": 8 },
            "size": { "w": "fill", "h": "fill" },
            "children": children
        },
        "states": states
    })
}

fn project_with(screen: Value, components: Vec<Value>) -> Project {
    let dir = common::copy_fixture("basic");
    let mut project = Project::load(dir.path()).unwrap();
    let screen: Screen = serde_json::from_value(screen).unwrap();
    project.screens.insert("shop".to_string(), screen);
    for component in components {
        let component: Component = serde_json::from_value(component).unwrap();
        project
            .components
            .insert(component.id.as_str().to_string(), component);
    }
    project
}

fn standard() -> Project {
    project_with(shop(shop_children(), json!({})), vec![])
}

fn resolve_on(project: &Project, address: &str, device: &str) -> ResolvedScreen {
    resolve_screen(
        project,
        &ScreenRef::parse(address).unwrap(),
        None,
        Some(device),
    )
    .unwrap()
}

fn find<'a>(node: &'a ResolvedNode, id: &str) -> Option<&'a ResolvedNode> {
    if node.id == id {
        return Some(node);
    }
    node.children.iter().find_map(|c| find(c, id))
}

fn need<'a>(node: &'a ResolvedNode, id: &str) -> &'a ResolvedNode {
    find(node, id).unwrap_or_else(|| panic!("node {id} not found"))
}

fn errors(project: &Project) -> Vec<Diagnostic> {
    validate(project)
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .collect()
}

fn height(node: &ResolvedNode) -> f64 {
    match node.size.h {
        SizeSpec::Px(px) => px,
        ref other => panic!("not a pixel height: {other:?}"),
    }
}

#[test]
fn ios_device_drops_android_nodes() {
    let project = standard();
    let resolved = resolve_on(&project, "shop", IPHONE);
    assert!(find(&resolved.root, "pill").is_none());
    assert!(find(&resolved.root, "divider").is_some());
    let row = need(&resolved.root, "row");
    assert_eq!(height(row), 40.0);
    assert!(row.platform_set.is_empty());
    assert_eq!(
        need(&resolved.root, "divider").platform,
        Some(PlatformForm::Ios)
    );
}

#[test]
fn android_device_applies_platform_set() {
    let project = standard();
    let resolved = resolve_on(&project, "shop", PIXEL);
    assert!(find(&resolved.root, "divider").is_none());
    assert_eq!(
        need(&resolved.root, "pill").platform,
        Some(PlatformForm::Android)
    );
    let row = need(&resolved.root, "row");
    assert_eq!(height(row), 80.0);
    assert_eq!(
        row.tokens.get("fill").map(String::as_str),
        Some("color.surface")
    );
    assert_eq!(
        row.platform_set,
        vec!["fill".to_string(), "size.h".to_string()]
    );
}

#[test]
fn web_counts_as_ios() {
    let project = standard();
    for device in ["web-mobile", "web-desktop"] {
        let resolved = resolve_on(&project, "shop", device);
        assert!(find(&resolved.root, "pill").is_none(), "{device}");
        assert!(find(&resolved.root, "divider").is_some(), "{device}");
        assert_eq!(height(need(&resolved.root, "row")), 40.0, "{device}");
    }
}

#[test]
fn override_on_other_platform_node_is_skipped() {
    let states = json!({
        "busy": { "overrides": [
            { "target": "pill", "set": { "size.h": 30 } },
            { "target": "divider", "set": { "visible": false } }
        ] }
    });
    let project = project_with(shop(shop_children(), states), vec![]);
    assert!(errors(&project).is_empty(), "{:?}", errors(&project));
    let on_ios = resolve_on(&project, "shop@busy", IPHONE);
    assert!(find(&on_ios.root, "pill").is_none());
    assert!(!need(&on_ios.root, "divider").visible);
    let on_android = resolve_on(&project, "shop@busy", PIXEL);
    assert!(find(&on_android.root, "divider").is_none());
    assert_eq!(height(need(&on_android.root, "pill")), 30.0);
}

#[test]
fn override_on_node_absent_everywhere_is_invalid() {
    let states = json!({
        "busy": { "overrides": [ { "target": "ghost", "set": { "visible": false } } ] }
    });
    let project = project_with(shop(shop_children(), states), vec![]);
    let found = errors(&project);
    assert!(
        found.iter().any(|d| d.code == DiagCode::UnknownStateTarget),
        "{found:?}"
    );
}

#[test]
fn platform_on_root_is_invalid() {
    let mut screen = shop(shop_children(), json!({}));
    screen["root"]["platform"] = json!("android");
    let project = project_with(screen, vec![]);
    let found: Vec<_> = errors(&project)
        .into_iter()
        .filter(|d| d.at.as_deref() == Some("root.platform"))
        .collect();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].code, DiagCode::InvalidValue);
    assert_eq!(
        found[0].hint.as_deref(),
        Some("the screen root exists on every platform; put platform on a child")
    );
    assert_eq!(found[0].details.as_ref().unwrap()["node"], "shop/root");
}

#[test]
fn unknown_platform_set_key_is_invalid() {
    let mut children = shop_children();
    children[3]["platformSet"]["web"] = json!({ "size.h": 50 });
    let project = project_with(shop(children, json!({})), vec![]);
    let found: Vec<_> = errors(&project)
        .into_iter()
        .filter(|d| d.at.as_deref() == Some("row.platformSet.web"))
        .collect();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].code, DiagCode::InvalidValue);
    assert_eq!(
        found[0].hint.as_deref(),
        Some("platformSet keys are ios and android")
    );
    assert_eq!(found[0].details.as_ref().unwrap()["node"], "shop/row");
}

fn chip() -> Value {
    json!({
        "schema": "protodactyl/1",
        "id": "chip",
        "variants": { "kind": ["a", "b"] },
        "variantRules": [
            { "when": { "kind": "b" }, "target": "dot", "set": { "size.h": 20 } }
        ],
        "base": {
            "id": "chip", "type": "frame",
            "size": { "w": 100, "h": 40 },
            "children": [
                {
                    "id": "dot", "type": "frame",
                    "size": { "w": 10, "h": 10 },
                    "platformSet": { "android": { "size.h": 30 } }
                },
                {
                    "id": "ripple", "type": "frame", "platform": "android",
                    "size": { "w": 5, "h": 5 }
                },
                {
                    "id": "sheen", "type": "frame", "platform": "ios",
                    "size": { "w": 5, "h": 5 }
                }
            ]
        }
    })
}

fn chip_screen(variant: Value) -> Value {
    shop(
        vec![json!({
            "id": "c", "type": "instance", "component": "chip", "variant": variant
        })],
        json!({}),
    )
}

#[test]
fn component_base_may_use_platform_fields() {
    let project = project_with(chip_screen(json!({})), vec![chip()]);
    assert!(errors(&project).is_empty(), "{:?}", errors(&project));
    let on_ios = resolve_on(&project, "shop", IPHONE);
    assert!(find(&on_ios.root, "c.ripple").is_none());
    assert!(find(&on_ios.root, "c.sheen").is_some());
    assert_eq!(height(need(&on_ios.root, "c.dot")), 10.0);
    let on_android = resolve_on(&project, "shop", PIXEL);
    assert!(find(&on_android.root, "c.ripple").is_some());
    assert!(find(&on_android.root, "c.sheen").is_none());
    assert_eq!(height(need(&on_android.root, "c.dot")), 30.0);
}

#[test]
fn variant_rule_then_platform_set() {
    let project = project_with(chip_screen(json!({ "kind": "b" })), vec![chip()]);
    assert_eq!(
        height(need(&resolve_on(&project, "shop", IPHONE).root, "c.dot")),
        20.0
    );
    assert_eq!(
        height(need(&resolve_on(&project, "shop", PIXEL).root, "c.dot")),
        30.0
    );
}

#[test]
fn state_set_beats_platform_set() {
    let states = json!({
        "tall": { "overrides": [ { "target": "row", "set": { "size.h": 120 } } ] }
    });
    let project = project_with(shop(shop_children(), states), vec![]);
    assert_eq!(
        height(need(&resolve_on(&project, "shop@tall", PIXEL).root, "row")),
        120.0
    );
    assert_eq!(
        height(need(&resolve_on(&project, "shop@tall", IPHONE).root, "row")),
        120.0
    );
    assert_eq!(
        height(need(&resolve_on(&project, "shop", PIXEL).root, "row")),
        80.0
    );
}

#[test]
fn state_added_node_gets_its_platform_set() {
    let states = json!({
        "badge": { "overrides": [ {
            "op": "add", "target": "root",
            "node": {
                "id": "badge", "type": "frame",
                "size": { "w": 10, "h": 10 },
                "platformSet": { "android": { "size.h": 50 } }
            }
        } ] }
    });
    let project = project_with(shop(shop_children(), states), vec![]);
    assert!(errors(&project).is_empty(), "{:?}", errors(&project));
    assert_eq!(
        height(need(
            &resolve_on(&project, "shop@badge", PIXEL).root,
            "badge"
        )),
        50.0
    );
    assert_eq!(
        height(need(
            &resolve_on(&project, "shop@badge", IPHONE).root,
            "badge"
        )),
        10.0
    );
}

#[test]
fn flow_from_android_only_node_validates() {
    let mut project = standard();
    project.flows = serde_json::from_value::<Flows>(json!({
        "schema": "protodactyl/1",
        "start": "login",
        "links": [ { "from": "shop/pill", "on": "tap", "action": "navigate", "to": "home" } ]
    }))
    .unwrap();
    assert!(errors(&project).is_empty(), "{:?}", errors(&project));
}

#[test]
fn refused_platform_set_paths_are_invalid() {
    let cases = [
        ("id", json!("zz")),
        ("type", json!("text")),
        ("children", json!([])),
        ("component", json!("button")),
        ("slot", json!("body")),
        ("platform", json!("ios")),
        ("platformSet", json!({})),
    ];
    for (path, value) in cases {
        let mut children = shop_children();
        children[3]["platformSet"] = json!({ "android": { path: value } });
        let project = project_with(shop(children, json!({})), vec![]);
        let at = format!("row.platformSet.android.{path}");
        let found: Vec<_> = errors(&project)
            .into_iter()
            .filter(|d| d.at.as_deref() == Some(at.as_str()))
            .collect();
        assert_eq!(found.len(), 1, "{path}: {found:?}");
        assert_eq!(found[0].code, DiagCode::InvalidValue, "{path}");
        assert!(
            found[0].message.starts_with("platformSet.android: "),
            "{path}: {}",
            found[0].message
        );
        let expected = match path {
            "platformSet" => {
                "platformSet cannot contain platformSet; write the paths directly under platformSet.android"
            }
            "platform" => {
                "platform is a field of the node itself; write \"platform\": \"android\" on the node, outside platformSet"
            }
            "children" => {
                "platformSet changes properties of this node; to differ per platform, put platform on the child nodes (\"platform\": \"android\")"
            }
            _ => {
                "platformSet changes properties; to keep a node on one platform only, use \"platform\": \"android\""
            }
        };
        assert_eq!(found[0].hint.as_deref(), Some(expected), "{path}");
    }
    let mut children = shop_children();
    children[3]["platformSet"] = json!({ "ios": { "bogus": 1 } });
    let project = project_with(shop(children, json!({})), vec![]);
    let found: Vec<_> = errors(&project)
        .into_iter()
        .filter(|d| d.at.as_deref() == Some("row.platformSet.ios.bogus"))
        .collect();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].code, DiagCode::InvalidValue);
    assert!(
        found[0].message.starts_with("platformSet.ios: "),
        "{}",
        found[0].message
    );
    assert!(
        found[0].message.contains("unknown property \"bogus\""),
        "{}",
        found[0].message
    );
}

#[test]
fn platform_set_values_are_checked() {
    let mut children = shop_children();
    children[3]["platformSet"] = json!({ "android": { "fill": "{color.nope}" } });
    let project = project_with(shop(children, json!({})), vec![]);
    assert!(
        errors(&project)
            .iter()
            .any(|d| d.code == DiagCode::UnknownToken),
        "{:?}",
        errors(&project)
    );
}

#[test]
fn platform_on_component_root_is_invalid() {
    let mut component = chip();
    component["base"]["platform"] = json!("android");
    let project = project_with(chip_screen(json!({})), vec![component]);
    let found: Vec<_> = errors(&project)
        .into_iter()
        .filter(|d| d.at.as_deref() == Some("chip.platform"))
        .collect();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].code, DiagCode::InvalidValue);
    assert_eq!(
        found[0].hint.as_deref(),
        Some(
            "a component's root exists wherever its instance does; put platform on the instance or on a child"
        )
    );
    assert_eq!(found[0].details.as_ref().unwrap()["node"], "chip/chip");
}

fn photo_screen() -> Value {
    shop(
        vec![
            json!({
                "id": "droid", "type": "image", "src": "photo:food", "platform": "android",
                "size": { "w": 100, "h": 75 }
            }),
            json!({
                "id": "shared", "type": "image", "src": "photo:food",
                "size": { "w": 100, "h": 75 }
            }),
        ],
        json!({}),
    )
}

fn photo_id(node: &ResolvedNode, id: &str) -> String {
    match &need(node, id).fill {
        Some(ResolvedPaint::Photo { id, .. }) => id.clone(),
        other => panic!("{id}: expected a photo, got {other:?}"),
    }
}

#[test]
fn photo_picks_are_platform_neutral() {
    let project = project_with(photo_screen(), vec![]);
    let on_ios = resolve_on(&project, "shop", IPHONE);
    let on_android = resolve_on(&project, "shop", PIXEL);
    let shared_ios = photo_id(&on_ios.root, "shared");
    let shared_android = photo_id(&on_android.root, "shared");
    assert_eq!(shared_ios, shared_android);
    assert_ne!(photo_id(&on_android.root, "droid"), shared_android);
}

#[test]
fn android_only_photo_request_is_validated_on_an_ios_screen() {
    let pic = json!({
        "schema": "protodactyl/1",
        "id": "pic",
        "props": { "src": { "type": "text", "default": "photo:food" } },
        "base": {
            "id": "pic", "type": "frame",
            "size": { "w": 100, "h": 75 },
            "children": [ {
                "id": "img", "type": "image", "src": "{props.src}",
                "size": { "w": 100, "h": 75 }
            } ]
        }
    });
    let screen = shop(
        vec![json!({
            "id": "dpic", "type": "instance", "component": "pic", "platform": "android",
            "props": { "src": "photo:food-99" }
        })],
        json!({}),
    );
    let project = project_with(screen, vec![pic]);
    let found: Vec<_> = errors(&project)
        .into_iter()
        .filter(|d| d.at.as_deref() == Some("dpic.props.src"))
        .collect();
    assert_eq!(found.len(), 1, "{:?}", errors(&project));
    assert_eq!(found[0].file, "screens/shop.json");
}

fn collect_files(dir: &Path, into: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == "node_modules" || name == "target" || name == ".git" {
            continue;
        }
        if path.is_dir() {
            collect_files(&path, into);
        } else {
            into.push(path);
        }
    }
}

fn workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn screen_files() -> Vec<PathBuf> {
    let mut all = Vec::new();
    collect_files(&workspace().join("fixtures"), &mut all);
    let examples = workspace().join("examples");
    if let Ok(entries) = std::fs::read_dir(&examples) {
        for entry in entries.flatten() {
            collect_files(&entry.path().join("design"), &mut all);
        }
    }
    all.retain(|path| {
        path.extension().is_some_and(|e| e == "json")
            && path
                .parent()
                .and_then(Path::file_name)
                .is_some_and(|n| n == "screens")
    });
    all.sort();
    all
}

#[test]
fn files_without_platform_fields_round_trip_bytes() {
    let files = screen_files();
    assert!(files.len() >= 10, "{}", files.len());
    let mut checked = 0;
    for path in files {
        let bytes = std::fs::read(&path).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        if text.contains("\"platform\"") || text.contains("\"platformSet\"") {
            continue;
        }
        let Ok(screen) = from_json_bytes::<Screen>(&bytes, "screen.json") else {
            continue;
        };
        let once = to_canonical_bytes(&screen);
        let again: Screen = from_json_bytes(&once, "screen.json").unwrap();
        assert_eq!(to_canonical_bytes(&again), once, "{}", path.display());
        let written = String::from_utf8(once).unwrap();
        assert!(
            !written.contains("platform"),
            "{} gained platform fields",
            path.display()
        );
        checked += 1;
    }
    assert!(checked >= 10, "{checked}");
}

fn project_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(entries) = std::fs::read_dir(workspace().join("fixtures")) {
        dirs.extend(entries.flatten().map(|e| e.path()));
    }
    if let Ok(entries) = std::fs::read_dir(workspace().join("examples")) {
        dirs.extend(entries.flatten().map(|e| e.path()));
    }
    dirs.sort();
    dirs
}

fn has_photo(node: &ResolvedNode) -> bool {
    matches!(node.fill, Some(ResolvedPaint::Photo { .. })) || node.children.iter().any(has_photo)
}

#[test]
fn neutral_resolve_equals_normal_resolve_without_platform_fields() {
    let mut compared = 0;
    for dir in project_dirs() {
        let Ok(project) = Project::load(&dir) else {
            continue;
        };
        for (stem, screen) in &project.screens {
            if protodactyl_model::uses_platform_fields(&project, screen) {
                continue;
            }
            let mut addresses = vec![stem.clone()];
            addresses.extend(screen.states.keys().map(|state| format!("{stem}@{state}")));
            for address in addresses {
                let sref = ScreenRef::parse(&address).unwrap();
                let Ok(normal) =
                    resolve_screen_with(&project, &sref, None, None, &ResolveOptions::default())
                else {
                    continue;
                };
                if has_photo(&normal.root) {
                    continue;
                }
                let neutral = protodactyl_model::platform::resolve_neutral(
                    &project,
                    &sref,
                    None,
                    None,
                    &ResolveOptions::default(),
                )
                .unwrap();
                assert_eq!(normal, neutral, "{} {address}", dir.display());
                compared += 1;
            }
        }
    }
    assert!(compared >= 20, "{compared}");
}
