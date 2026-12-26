use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use protodactyl_model::{
    ErrorCode, Project, ResolvedNode, ResolvedPaint, ScreenRef, photo_key, resolve_screen,
};
use protodactyl_render::{decode_png, photo};
use protodactyl_render_wasm::Engine;
use serde_json::{Value, json};

const SCREENS: [&str; 2] = ["m11-photos", "m11-photo-feed"];

fn photo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/photos")
}

fn photo_bytes(key: &str) -> Vec<u8> {
    let name = key.strip_prefix(".protodactyl/photos/").unwrap();
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../protodactyl-photos/data/photos")
        .join(name);
    std::fs::read(path).unwrap()
}

fn design_json(relative: &str) -> Value {
    let text = std::fs::read_to_string(photo_root().join("design").join(relative)).unwrap();
    serde_json::from_str(&text).unwrap()
}

fn photo_files() -> Value {
    let mut files = json!({
        "protodactyl.json": design_json("protodactyl.json"),
        "tokens.json": design_json("tokens.json"),
    });
    for screen in SCREENS {
        let path = format!("screens/{screen}.json");
        files[path.as_str()] = design_json(&path);
    }
    files
}

fn walk(node: &ResolvedNode, keys: &mut BTreeSet<String>) {
    if let Some(ResolvedPaint::Photo { id, .. }) = &node.fill {
        keys.insert(photo_key(id));
    }
    for child in &node.children {
        walk(child, keys);
    }
}

fn allocated_keys(screen: &str) -> BTreeSet<String> {
    let project = Project::load(&photo_root()).unwrap();
    let resolved =
        resolve_screen(&project, &ScreenRef::parse(screen).unwrap(), None, None).unwrap();
    let mut keys = BTreeSet::new();
    walk(&resolved.root, &mut keys);
    keys
}

fn one_screen(src: &str) -> Value {
    json!({
        "protodactyl.json": design_json("protodactyl.json"),
        "tokens.json": design_json("tokens.json"),
        "screens/one.json": {
            "schema": "protodactyl/1",
            "id": "one",
            "name": "One",
            "device": "iphone-15",
            "root": {
                "id": "root",
                "type": "frame",
                "size": {"w": "fill", "h": "fill"},
                "children": [
                    {"id": "shot", "type": "image", "src": src, "size": {"w": 80, "h": 60}}
                ]
            }
        }
    })
}

#[test]
fn missing_assets_lists_photo_keys() {
    let engine = Engine::new(&photo_files().to_string()).unwrap();
    let mut wanted = BTreeSet::new();
    for screen in SCREENS {
        wanted.extend(allocated_keys(screen));
    }
    assert!(wanted.contains(&photo_key("food-01")));
    let listed: BTreeSet<String> = engine.missing_assets().into_iter().collect();
    assert_eq!(listed, wanted);
    let only: BTreeSet<String> = engine
        .missing_assets_in(&["m11-photo-feed".to_string()])
        .into_iter()
        .collect();
    assert_eq!(only, allocated_keys("m11-photo-feed"));
}

#[test]
fn an_added_photo_is_no_longer_missing() {
    let mut engine = Engine::new(&one_screen("photo:food-01").to_string()).unwrap();
    assert_eq!(engine.missing_assets(), [photo_key("food-01")]);
    let key = photo_key("food-01");
    engine.add_asset(&key, &photo_bytes(&key));
    assert!(engine.missing_assets().is_empty());
}

#[test]
fn a_component_preview_lists_the_photos_it_draws() {
    let mut files = one_screen("photo:food-01");
    files["components/dish.json"] = json!({
        "schema": "protodactyl/1",
        "id": "dish",
        "variants": {"size": ["small", "large"]},
        "variantRules": [
            {"when": {"size": "large"}, "target": "dish", "set": {"size.w": 90}}
        ],
        "base": {
            "id": "dish",
            "type": "frame",
            "size": {"w": 80, "h": 60},
            "children": [
                {"id": "pic", "type": "image", "src": "photo:food", "size": {"w": 60, "h": 40}}
            ]
        }
    });
    let mut engine = Engine::new(&files.to_string()).unwrap();
    for key in engine.missing_assets() {
        engine.add_asset(&key, &photo_bytes(&key));
    }
    for all in [false, true] {
        engine.render_component("dish", None, 1.0, all).unwrap();
    }
    assert!(engine.missing_assets_in(&["one".to_string()]).is_empty());
}

#[test]
fn missing_assets_covers_both_platforms() {
    let mut files = one_screen("photo:food-01");
    files["screens/one.json"]["root"]["children"][0]["platformSet"] =
        json!({"android": {"src": "photo:nature-04"}});
    let engine = Engine::new(&files.to_string()).unwrap();
    let listed = engine.missing_assets();
    assert!(listed.contains(&photo_key("food-01")), "{listed:?}");
    assert!(listed.contains(&photo_key("nature-04")), "{listed:?}");
}

#[test]
fn a_photo_only_android_shows_is_listed_for_an_ios_project() {
    let mut files = one_screen("assets-none.png");
    files["screens/one.json"]["root"]["children"][0] = json!({
        "id": "shot",
        "type": "image",
        "size": {"w": 80, "h": 60},
        "platformSet": {"android": {"src": "photo:nature-04"}}
    });
    let engine = Engine::new(&files.to_string()).unwrap();
    let listed = engine.missing_assets();
    assert!(listed.contains(&photo_key("nature-04")), "{listed:?}");
}

#[test]
fn a_missing_photo_is_the_io_error_that_names_the_key() {
    let mut engine = Engine::new(&one_screen("photo:food-01").to_string()).unwrap();
    let error = engine
        .render("one", None, None, None, 1.0, false)
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::Io);
    assert_eq!(
        error.message,
        "cannot read .protodactyl/photos/food-01.webp"
    );
    assert!(error.hint.unwrap().contains("/api/files/"));
}

#[test]
fn engine_renders_photo_screen_like_native() {
    photo::clear_photo_caches();
    let mut engine = Engine::new(&photo_files().to_string()).unwrap();
    for key in engine.missing_assets() {
        engine.add_asset(&key, &photo_bytes(&key));
    }
    let image = engine
        .render("m11-photos", None, None, None, 2.0, false)
        .unwrap();
    let golden = decode_png(
        &std::fs::read(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../protodactyl-render/tests/golden/m11-photos@2x.png"),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!((image.width, image.height), (golden.width, golden.height));
    assert!(image.rgba == golden.rgba);
}

#[test]
fn engine_reports_an_unresolved_photo_request() {
    let mut engine = Engine::new(&one_screen("photo:food-999").to_string()).unwrap();
    engine.render("one", None, None, None, 1.0, false).unwrap();
    let project = one_screen("photo:food-999");
    let loaded = Project::from_files(
        project
            .as_object()
            .unwrap()
            .iter()
            .map(|(path, content)| (path.clone(), serde_json::to_vec(content).unwrap()))
            .collect(),
        PathBuf::new(),
    )
    .unwrap();
    let resolved = resolve_screen(&loaded, &ScreenRef::parse("one").unwrap(), None, None).unwrap();
    let wanted = photo::photo_warning_strings(&resolved);
    assert_eq!(wanted.len(), 1);
    assert!(wanted[0].starts_with("UNKNOWN_PHOTO at one/shot: "));
    assert_eq!(engine.warnings(), wanted);
    engine
        .update(&one_screen("photo:food-01").to_string())
        .unwrap();
    let key = photo_key("food-01");
    engine.add_asset(&key, &photo_bytes(&key));
    engine.render("one", None, None, None, 1.0, false).unwrap();
    assert!(engine.warnings().is_empty());
}
