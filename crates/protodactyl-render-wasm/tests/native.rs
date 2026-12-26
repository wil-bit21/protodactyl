mod support;

use protodactyl_layout::{inspect_json, layout_screen};
use protodactyl_model::{DiskAssets, ErrorCode, Project, ScreenRef, resolve_screen};
use protodactyl_render::decode_png;
use protodactyl_render_wasm::Engine;
use protodactyl_text::FontSet;
use serde_json::{Value, json};

fn engine() -> Engine {
    Engine::new(&support::files_json()).unwrap()
}

fn basic_root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/basic")
}

#[test]
fn render_matches_native() {
    let mut session = engine();
    let image = session
        .render("login", None, Some("light"), None, 1.0, false)
        .unwrap();
    let golden = decode_png(support::GOLDEN_LOGIN).unwrap();
    assert_eq!((image.width, image.height), (golden.width, golden.height));
    assert!(image.rgba == golden.rgba);
}

#[test]
fn render_is_repeatable_with_one_font_set() {
    let mut session = engine();
    let first = session
        .render("login", None, Some("light"), None, 1.0, false)
        .unwrap();
    let second = session
        .render("login", None, Some("light"), None, 1.0, false)
        .unwrap();
    assert!(first.rgba == second.rgba);
}

#[test]
fn render_state_scale_and_frame() {
    let mut session = engine();
    let plain = session
        .render("login", Some("error"), Some("light"), None, 1.0, false)
        .unwrap();
    let scaled = session
        .render("login", Some("error"), Some("light"), None, 2.0, false)
        .unwrap();
    let framed = session
        .render("login", Some("error"), Some("light"), None, 1.0, true)
        .unwrap();
    assert_eq!(scaled.width, plain.width * 2);
    assert!(framed.width > plain.width);
}

#[test]
fn layout_matches_inspect() {
    let mut session = engine();
    let actual = session.layout("login", None, Some("light"), None).unwrap();
    let project = Project::load(&basic_root()).unwrap();
    let resolved = resolve_screen(
        &project,
        &ScreenRef::parse("login").unwrap(),
        Some("light"),
        None,
    )
    .unwrap();
    let assets = DiskAssets::new(project.design_dir());
    let mut fonts = FontSet::from_project(&project.manifest, &assets).unwrap();
    let tree = layout_screen(&resolved, &mut fonts).unwrap();
    let expected = inspect_json(&resolved, &tree, None).unwrap();
    assert_eq!(actual, expected);
    assert_eq!(actual["screen"], "login");
    assert!(actual["root"]["children"].is_array());
}

#[test]
fn layout_carries_token_names() {
    let mut session = engine();
    let value = session.layout("login", None, Some("light"), None).unwrap();
    let text = value.to_string();
    assert!(text.contains("color.primary"));
}

#[test]
fn unknown_screen_is_a_structured_error() {
    let mut session = engine();
    let error = session.layout("nope", None, None, None).unwrap_err();
    assert_eq!(error.code, ErrorCode::ScreenNotFound);
    let value = protodactyl_render_wasm::error_value(&error);
    assert_eq!(value["code"], "SCREEN_NOT_FOUND");
    assert!(value["message"].is_string());
    assert!(value.get("hint").is_some());
}

#[test]
fn unknown_state_is_an_error() {
    let mut session = engine();
    let error = session
        .layout("login", Some("nope"), None, None)
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::StateNotFound);
}

#[test]
fn invalid_scale_is_an_error() {
    let mut session = engine();
    assert!(
        session
            .render("login", None, None, None, 0.0, false)
            .is_err()
    );
}

#[test]
fn bad_json_is_a_parse_error() {
    let error = Engine::new("{").err().unwrap();
    assert_eq!(error.code, ErrorCode::ParseError);
    let error = Engine::new("[]").err().unwrap();
    assert_eq!(error.code, ErrorCode::ParseError);
    let error = Engine::new(
        r#"{"protodactyl.json":{"schema":"protodactyl/1"},"screens/login.json":{"x":1}}"#,
    )
    .err()
    .unwrap();
    assert_eq!(error.code, ErrorCode::ParseError);
}

#[test]
fn missing_manifest_is_no_project() {
    let error = Engine::new("{}").err().unwrap();
    assert_eq!(error.code, ErrorCode::NoProject);
}

#[test]
fn update_replaces_the_project() {
    let mut session = engine();
    let mut files: Value = serde_json::from_str(&support::files_json()).unwrap();
    files.as_object_mut().unwrap().remove("screens/home.json");
    session.update(&files.to_string()).unwrap();
    assert!(session.layout("home", None, None, None).is_err());
    assert!(session.layout("login", None, None, None).is_ok());
}

#[test]
fn failed_update_keeps_the_previous_project() {
    let mut session = engine();
    assert!(session.update("{").is_err());
    assert!(session.layout("login", None, None, None).is_ok());
}

#[test]
fn missing_assets_lists_fonts_and_images() {
    let mut files: Value = serde_json::from_str(&support::files_json()).unwrap();
    files["protodactyl.json"]["fonts"] =
        json!([{"family": "Brand", "files": ["assets/fonts/brand.ttf"]}]);
    let mut session = Engine::new(&files.to_string()).unwrap();
    assert_eq!(
        session.missing_assets(),
        vec!["assets/fonts/brand.ttf".to_string()]
    );
    session.add_asset("assets/fonts/brand.ttf", b"not a font");
    assert!(session.missing_assets().is_empty());
}

#[test]
fn missing_assets_lists_image_sources() {
    let mut files: Value = serde_json::from_str(&support::files_json()).unwrap();
    files["screens/login.json"]["root"]["children"]
        .as_array_mut()
        .unwrap()
        .push(
            json!({"id": "hero", "type": "image", "src": "hero.png", "size": {"w": 10, "h": 10}}),
        );
    let mut session = Engine::new(&files.to_string()).unwrap();
    assert_eq!(
        session.missing_assets(),
        vec!["assets/hero.png".to_string()]
    );
    session.add_asset("assets/hero.png", b"x");
    assert!(session.missing_assets().is_empty());
}

#[test]
fn declared_font_missing_is_a_render_error_until_added() {
    let mut files: Value = serde_json::from_str(&support::files_json()).unwrap();
    files["protodactyl.json"]["fonts"] =
        json!([{"family": "Brand", "files": ["assets/fonts/brand.ttf"]}]);
    let mut session = Engine::new(&files.to_string()).unwrap();
    let error = session.layout("login", None, None, None).unwrap_err();
    assert_eq!(error.code, ErrorCode::Io);
    session.add_asset("assets/fonts/brand.ttf", b"not a font");
    let error = session.layout("login", None, None, None).unwrap_err();
    assert_eq!(error.code, ErrorCode::ParseError);
}

#[test]
fn update_keeps_cached_fonts_when_fonts_unchanged() {
    let mut session = engine();
    session.layout("login", None, None, None).unwrap();
    assert!(session.fonts_cached());
    session.update(&support::files_json()).unwrap();
    assert!(session.fonts_cached());
}

#[test]
fn update_drops_cached_fonts_when_declared_fonts_change() {
    let mut session = engine();
    session.layout("login", None, None, None).unwrap();
    let mut files: Value = serde_json::from_str(&support::files_json()).unwrap();
    files["protodactyl.json"]["fonts"] =
        json!([{"family": "Brand", "files": ["assets/fonts/brand.ttf"]}]);
    session.update(&files.to_string()).unwrap();
    assert!(!session.fonts_cached());
}

fn assert_golden(golden: &[u8], state: Option<&str>, mode: &str, scale: f64, frame: bool) {
    let mut session = engine();
    let image = session
        .render("login", state, Some(mode), None, scale, frame)
        .unwrap();
    let expected = decode_png(golden).unwrap();
    assert_eq!(
        (image.width, image.height),
        (expected.width, expected.height)
    );
    assert!(image.rgba == expected.rgba);
}

#[test]
fn render_matches_native_frame() {
    assert_golden(support::GOLDEN_LOGIN_FRAME, None, "light", 1.0, true);
}

#[test]
fn render_matches_native_3x() {
    assert_golden(support::GOLDEN_LOGIN_3X, None, "light", 3.0, false);
}

#[test]
fn render_matches_native_dark() {
    assert_golden(support::GOLDEN_LOGIN_DARK, None, "dark", 1.0, false);
}

#[test]
fn missing_assets_resolves_component_props() {
    let mut session = Engine::new(&support::files_with_tile_json()).unwrap();
    assert_eq!(
        session.missing_assets(),
        vec!["assets/icons/star.svg".to_string()]
    );
    assert!(
        session
            .render("login", None, Some("light"), None, 1.0, false)
            .is_err()
    );
    session.add_asset("assets/icons/star.svg", support::STAR_SVG);
    assert!(session.missing_assets().is_empty());
    assert!(
        session
            .render("login", None, Some("light"), None, 1.0, false)
            .is_ok()
    );
}

#[test]
fn missing_assets_in_looks_only_at_the_named_screens() {
    let session = Engine::new(&support::files_with_tile_json()).unwrap();
    let star = vec!["assets/icons/star.svg".to_string()];
    assert_eq!(session.missing_assets_in(&["login".to_string()]), star);
    assert!(session.missing_assets_in(&["home".to_string()]).is_empty());
    assert!(session.missing_assets_in(&[]).is_empty());
    assert!(session.missing_assets_in(&["nope".to_string()]).is_empty());
    assert_eq!(session.missing_assets(), star);
}

#[test]
fn remove_asset_makes_it_missing_again_and_render_fails() {
    let mut session = Engine::new(&support::files_with_tile_json()).unwrap();
    session.add_asset("assets/icons/star.svg", support::STAR_SVG);
    assert!(
        session
            .render("login", None, Some("light"), None, 1.0, false)
            .is_ok()
    );
    session.remove_asset("assets/icons/star.svg");
    assert_eq!(
        session.missing_assets(),
        vec!["assets/icons/star.svg".to_string()]
    );
    assert!(
        session
            .render("login", None, Some("light"), None, 1.0, false)
            .is_err()
    );
    session.remove_asset("assets/never-added.png");
    session.add_asset("assets/icons/star.svg", support::STAR_SVG);
    assert!(session.missing_assets().is_empty());
}

#[test]
fn removing_a_declared_font_drops_the_cached_fonts() {
    let mut session = Engine::new(&support::files_json()).unwrap();
    session.layout("login", None, None, None).unwrap();
    assert!(session.fonts_cached());
    let mut files: Value = serde_json::from_str(&support::files_json()).unwrap();
    files["protodactyl.json"]["fonts"] =
        json!([{"family": "Brand", "files": ["assets/fonts/brand.ttf"]}]);
    session.update(&files.to_string()).unwrap();
    session.add_asset("assets/fonts/brand.ttf", b"not a font");
    assert!(!session.fonts_cached());
    session.remove_asset("assets/fonts/brand.ttf");
    assert!(!session.fonts_cached());
    assert_eq!(
        session.missing_assets(),
        vec!["assets/fonts/brand.ttf".to_string()]
    );
}

#[test]
fn missing_assets_never_lists_template_strings() {
    let mut files: Value = serde_json::from_str(&support::files_with_tile_json()).unwrap();
    files["screens/login.json"]["root"]["children"]
        .as_array_mut()
        .unwrap()
        .pop();
    let session = Engine::new(&files.to_string()).unwrap();
    assert!(session.missing_assets().is_empty());
}

#[test]
fn missing_assets_covers_state_overrides() {
    let mut files: Value = serde_json::from_str(&support::files_json()).unwrap();
    files["screens/login.json"]["root"]["children"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id": "pic", "type": "image", "size": {"w": 10, "h": 10}}));
    files["screens/login.json"]["states"]["error"]["overrides"] =
        json!([{"target": "pic", "set": {"src": "images/bg.png"}}]);
    let session = Engine::new(&files.to_string()).unwrap();
    assert_eq!(
        session.missing_assets(),
        vec!["assets/images/bg.png".to_string()]
    );
}

#[test]
fn encode_never_yields_null_for_errors() {
    let value = protodactyl_render_wasm::internal_error_value("boom");
    assert_eq!(value["code"], "INTERNAL");
    assert_eq!(value["message"], "boom");
    assert!(value.get("hint").is_some());
}

#[test]
fn missing_assets_unions_every_mode_and_device() {
    let mut files: Value = serde_json::from_str(&support::files_json()).unwrap();
    files["tokens.json"]["color"]["dark-only"] =
        json!({"$type": "color", "$value": {"dark": "#101010"}});
    files["protodactyl.json"]["devices"] = json!([{
        "id": "tiny", "platform": "ios", "width": 200, "height": 300,
        "density": 1, "safeArea": [0, 0, 0, 0]
    }]);
    files["screens/login.json"]["root"]["children"]
        .as_array_mut()
        .unwrap()
        .push(json!({
            "id": "pic", "type": "image", "src": "images/dark.png",
            "size": {"w": 10, "h": 10}, "fill": "{color.dark-only}"
        }));
    let mut session = Engine::new(&files.to_string()).unwrap();
    assert!(
        session
            .missing_assets()
            .contains(&"assets/images/dark.png".to_string())
    );
    assert!(session.layout("login", None, Some("light"), None).is_err());
    session.add_asset("assets/images/dark.png", b"x");
    assert!(session.missing_assets().is_empty());
}

#[test]
fn update_invalidates_cached_layouts() {
    let mut session = engine();
    assert!(session.layout("home", None, None, None).is_ok());
    let before = session
        .render("login", None, Some("light"), None, 1.0, false)
        .unwrap();
    let mut files: Value = serde_json::from_str(&support::files_json()).unwrap();
    files.as_object_mut().unwrap().remove("screens/home.json");
    session.update(&files.to_string()).unwrap();
    assert!(session.layout("home", None, None, None).is_err());
    let after = session
        .render("login", None, Some("light"), None, 1.0, false)
        .unwrap();
    assert!(before.rgba == after.rgba);
}

#[test]
fn layout_then_render_reuses_one_layout() {
    let mut session = engine();
    let first = session.layout("login", None, None, None).unwrap();
    let image = session
        .render("login", None, Some("light"), None, 1.0, false)
        .unwrap();
    let again = session.layout("login", None, None, None).unwrap();
    assert_eq!(first, again);
    assert!(image.width > 0);
}

#[test]
fn missing_assets_skips_icon_names() {
    let mut files: Value = serde_json::from_str(&support::files_json()).unwrap();
    let children = files["screens/login.json"]["root"]["children"]
        .as_array_mut()
        .unwrap();
    children.push(
        json!({"id": "bundled", "type": "icon", "src": "search", "size": {"w": 24, "h": 24}}),
    );
    children.push(
        json!({"id": "prefixed", "type": "icon", "src": "lucide:bell", "size": {"w": 24, "h": 24}}),
    );
    children.push(
        json!({"id": "asset", "type": "icon", "src": "icons/x.svg", "size": {"w": 24, "h": 24}}),
    );
    children.push(json!({"id": "path", "type": "vector", "src": "M 0 0 L 10 0 L 0 10 Z", "size": {"w": 24, "h": 24}}));
    let mut session = Engine::new(&files.to_string()).unwrap();
    assert_eq!(
        session.missing_assets(),
        vec!["assets/icons/x.svg".to_string()]
    );
    session.add_asset("assets/icons/x.svg", support::STAR_SVG);
    assert!(session.missing_assets().is_empty());
    let image = session
        .render("login", None, Some("light"), None, 1.0, false)
        .unwrap();
    assert!(image.width > 0);
}

#[test]
fn missing_assets_skips_placeholders() {
    let mut files: Value = serde_json::from_str(&support::files_json()).unwrap();
    let children = files["screens/login.json"]["root"]["children"]
        .as_array_mut()
        .unwrap();
    children.push(json!({"id": "hero", "type": "image", "src": "placeholder:hero", "fit": "contain", "size": {"w": 120, "h": 80}}));
    children.push(json!({"id": "tile", "type": "frame", "size": {"w": 120, "h": 80}, "fill": {"type": "placeholder", "seed": "burger", "label": "Burger"}}));
    children.push(json!({"id": "tile2", "type": "frame", "size": {"w": 120, "h": 80}, "fill": {"type": "image", "src": "placeholder:pizza"}}));
    children.push(json!({"id": "photo", "type": "image", "src": "images/photo.png", "fit": "fill", "size": {"w": 120, "h": 80}}));
    children.push(
        json!({"id": "price", "type": "text", "text": "$12", "textDecoration": "line-through"}),
    );
    let mut session = Engine::new(&files.to_string()).unwrap();
    assert_eq!(
        session.missing_assets(),
        vec!["assets/images/photo.png".to_string()]
    );
    session.add_asset("assets/images/photo.png", support::GOLDEN_LOGIN);
    let image = session
        .render("login", None, Some("light"), None, 1.0, false)
        .unwrap();
    assert!(image.width > 0);
}

fn render_engine() -> Engine {
    let mut session = Engine::new(&support::render_project_files_json()).unwrap();
    for (path, bytes) in support::render_project_assets() {
        session.add_asset(&path, &bytes);
    }
    session
}

const M10_GOLDENS: &[&str] = &[
    "m10-layout@1x",
    "m10-scroll@1x",
    "m10-scroll@scrolled@1x",
    "m10-icons@2x",
    "m10-images@2x",
    "frame-ios.frame@1x",
    "frame-android.frame@1x",
    "frame-buttons.frame@1x",
];

fn parse_golden_name(name: &str) -> (String, Option<String>, bool, f64) {
    let (head, scale) = name.rsplit_once('@').unwrap();
    let scale: f64 = scale.strip_suffix('x').unwrap().parse().unwrap();
    let (head, frame) = match head.strip_suffix(".frame") {
        Some(head) => (head, true),
        None => (head, false),
    };
    match head.split_once('@') {
        Some((screen, state)) => (screen.to_string(), Some(state.to_string()), frame, scale),
        None => (head.to_string(), None, frame, scale),
    }
}

fn differing_pixels(actual: &[u8], expected: &[u8]) -> Vec<usize> {
    actual
        .chunks(4)
        .zip(expected.chunks(4))
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(index, _)| index)
        .collect()
}

#[test]
fn render_matches_native_for_m10_goldens() {
    let mut session = render_engine();
    let mut failures = Vec::new();
    for name in M10_GOLDENS {
        let (screen, state, frame, scale) = parse_golden_name(name);
        let image = session
            .render(&screen, state.as_deref(), Some("light"), None, scale, frame)
            .unwrap();
        let golden = decode_png(&support::read_golden(name)).unwrap();
        if (image.width, image.height) != (golden.width, golden.height) {
            failures.push(format!(
                "{name}: size {}x{} vs golden {}x{}",
                image.width, image.height, golden.width, golden.height
            ));
            continue;
        }
        let differing = differing_pixels(&image.rgba, &golden.rgba);
        if !differing.is_empty() {
            let first = differing[0];
            failures.push(format!(
                "{name}: {} pixels differ, first at x={} y={}",
                differing.len(),
                first % golden.width as usize,
                first / golden.width as usize
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("; "));
}

#[test]
fn render_matches_native_for_the_changed_login_frame_golden() {
    let mut session = engine();
    let image = session
        .render("login", None, Some("light"), None, 1.0, true)
        .unwrap();
    let golden = decode_png(support::GOLDEN_LOGIN_FRAME).unwrap();
    assert_eq!((image.width, image.height), (golden.width, golden.height));
    assert!(differing_pixels(&image.rgba, &golden.rgba).is_empty());
}

fn ops_json(value: Value) -> String {
    value.to_string()
}

fn annotate(screen: &str, text: &str) -> Value {
    json!([{"op": "annotation.add", "screen": screen, "target": "root", "text": text}])
}

fn copy_dir(from: &std::path::Path, to: &std::path::Path) {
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

fn read_design(
    root: &std::path::Path,
    dir: &std::path::Path,
    out: &mut std::collections::BTreeMap<String, Vec<u8>>,
) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries {
        let path = entry.unwrap().path();
        if path.is_dir() {
            read_design(root, &path, out);
        } else {
            let relative = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if relative.ends_with(".json") {
                out.insert(relative, std::fs::read(&path).unwrap());
            }
        }
    }
}

struct TempProject(std::path::PathBuf);

impl TempProject {
    fn new(tag: usize) -> TempProject {
        let path =
            std::env::temp_dir().join(format!("protodactyl-parity-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        copy_dir(&basic_root(), &path);
        TempProject(path)
    }
}

impl Drop for TempProject {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn server_write(
    tag: usize,
    batch: &Value,
) -> Result<std::collections::BTreeMap<String, Vec<u8>>, protodactyl_model::ProtodactylError> {
    let project = TempProject::new(tag);
    let ops: Vec<protodactyl_ops::Op> = serde_json::from_value(batch.clone()).unwrap();
    let opts = protodactyl_ops::run::WriteOpts {
        dry_run: false,
        expect_rev: None,
        replace_assets_prefixes: Vec::new(),
        restore: false,
        record: None,
    };
    protodactyl_ops::run::run_ops(&project.0, ops, &opts, &std::collections::BTreeMap::new())?;
    let design = project.0.join("design");
    let mut files = std::collections::BTreeMap::new();
    read_design(&design, &design, &mut files);
    Ok(files)
}

#[test]
fn apply_matches_server_apply() {
    let mut batches: Vec<Value> = include_str!("../../protodactyl-ops/tests/data/all-ops.jsonl")
        .lines()
        .map(|line| json!([serde_json::from_str::<Value>(line).unwrap()]))
        .collect();
    batches.push(json!([
        {"op": "node.set", "screen": "login", "id": "title", "set": {"text": "One"}},
        {"op": "annotation.add", "screen": "login", "target": "title", "text": "two"},
        {"op": "node.dup", "screen": "login", "id": "email", "newId": "email-copy"},
        {"op": "node.mv", "screen": "login", "id": "email-copy", "parent": "root", "index": 0}
    ]));
    batches.push(json!([
        {"op": "snippet.insert", "screen": "login", "parent": "root", "snippet": "card"},
        {"op": "snippet.insert", "screen": "login", "parent": "root", "snippet": "card"}
    ]));
    let mut differences = Vec::new();
    let mut refusals = 0;
    for (index, batch) in batches.iter().enumerate() {
        let mut session = engine();
        let expected = match server_write(index, batch) {
            Ok(files) => files,
            Err(error) => {
                let refused = session.apply(&ops_json(batch.clone())).unwrap_err();
                if refused.code != error.code {
                    differences.push(format!(
                        "{batch}: server {:?}, wasm {:?}",
                        error.code, refused.code
                    ));
                }
                refusals += 1;
                continue;
            }
        };
        let changed = session.apply(&ops_json(batch.clone())).unwrap();
        let actual = session.files();
        if expected != actual {
            let mut paths: Vec<&String> = expected.keys().chain(actual.keys()).collect();
            paths.sort();
            paths.dedup();
            for path in paths {
                if expected.get(path) != actual.get(path) {
                    differences.push(format!("{batch}: {path} differs"));
                }
            }
        }
        let before = engine().files();
        for (path, bytes) in &actual {
            let reported = changed.get(path.as_str());
            if before.get(path) == Some(bytes) {
                assert!(reported.is_none(), "{batch}: {path} reported but unchanged");
            } else {
                assert_eq!(
                    reported.and_then(Value::as_str).map(str::as_bytes),
                    Some(bytes.as_slice()),
                    "{batch}: {path}"
                );
            }
        }
        for path in before.keys().filter(|path| !actual.contains_key(*path)) {
            assert_eq!(changed[path.as_str()], Value::Null, "{batch}: {path}");
        }
    }
    assert!(differences.is_empty(), "{differences:#?}");
    assert!(refusals <= 3, "{refusals} batches refused by the server");
}

#[test]
fn apply_reports_a_removed_file_as_null() {
    let mut session = engine();
    let changed = session
        .apply(&ops_json(
            json!([{"op": "screen.rm", "id": "home", "cascade": true}]),
        ))
        .unwrap();
    assert_eq!(changed["screens/home.json"], Value::Null);
    assert!(session.layout("home", None, None, None).is_err());
    assert!(session.layout("login", None, None, None).is_ok());
}

#[test]
fn failed_apply_changes_nothing() {
    let mut session = engine();
    let before = session.files();
    let error = session
        .apply(&ops_json(json!([
            {"op": "node.set", "screen": "login", "id": "title", "set": {"text": "Changed"}},
            {"op": "node.set", "screen": "nope", "id": "title", "set": {"text": "x"}}
        ])))
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::ScreenNotFound);
    assert_eq!(session.files(), before);
}

#[test]
fn malformed_ops_are_a_structured_error() {
    let mut session = engine();
    let error = session.apply("[{").unwrap_err();
    assert_eq!(error.code, ErrorCode::ParseError);
    let error = session
        .apply(&ops_json(json!([{"op": "node.explode"}])))
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidValue);
}

#[test]
fn apply_keeps_layouts_of_untouched_screens() {
    let mut session = engine();
    session.layout("login", None, Some("light"), None).unwrap();
    session.layout("home", None, Some("light"), None).unwrap();
    assert_eq!(session.cached_layouts("login"), 1);
    assert_eq!(session.cached_layouts("home"), 1);
    session.apply(&ops_json(annotate("home", "note"))).unwrap();
    assert_eq!(session.cached_layouts("login"), 1);
    assert_eq!(session.cached_layouts("home"), 0);
}

#[test]
fn apply_to_tokens_or_components_clears_every_layout() {
    let mut session = engine();
    session.layout("login", None, Some("light"), None).unwrap();
    session.layout("home", None, Some("light"), None).unwrap();
    session
        .apply(&ops_json(
            json!([{"op": "token.set", "path": "space.md", "value": 20}]),
        ))
        .unwrap();
    assert_eq!(session.cached_layouts("login"), 0);
    assert_eq!(session.cached_layouts("home"), 0);
    session.layout("login", None, Some("light"), None).unwrap();
    session
        .apply(&ops_json(
            json!([{"op": "component.set", "id": "button", "set": {"base.radius": 12}}]),
        ))
        .unwrap();
    assert_eq!(session.cached_layouts("login"), 0);
}

#[test]
fn render_after_apply_matches_a_fresh_session() {
    let mut session = engine();
    session
        .render("login", None, Some("light"), None, 1.0, false)
        .unwrap();
    session
        .apply(&ops_json(json!([{"op": "node.set", "screen": "login", "id": "title", "set": {"text": "Different"}}])))
        .unwrap();
    let live = session
        .render("login", None, Some("light"), None, 1.0, false)
        .unwrap();
    let mut files = Project::load(&basic_root()).unwrap();
    let ops: Vec<protodactyl_ops::Op> = serde_json::from_value(
        json!([{"op": "node.set", "screen": "login", "id": "title", "set": {"text": "Different"}}]),
    )
    .unwrap();
    protodactyl_ops::apply_ops(&mut files, &ops).unwrap();
    let mut map = serde_json::Map::new();
    for (path, bytes) in files.files() {
        map.insert(path, serde_json::from_slice(&bytes).unwrap());
    }
    let mut fresh = Engine::new(&Value::Object(map).to_string()).unwrap();
    let expected = fresh
        .render("login", None, Some("light"), None, 1.0, false)
        .unwrap();
    assert!(live.rgba == expected.rgba);
    let original = engine()
        .render("login", None, Some("light"), None, 1.0, false)
        .unwrap();
    assert!(live.rgba != original.rgba);
}

#[test]
fn apply_drops_cached_fonts_when_declared_fonts_change() {
    let mut session = engine();
    session.layout("login", None, None, None).unwrap();
    assert!(session.fonts_cached());
    session
        .apply(&ops_json(json!([{"op": "manifest.set", "set": {"fonts": [{"family": "Brand", "files": ["assets/fonts/brand.ttf"]}]}}])))
        .unwrap();
    assert!(!session.fonts_cached());
}

#[test]
fn update_files_replaces_only_the_given_files() {
    let mut session = engine();
    session.layout("login", None, Some("light"), None).unwrap();
    session.layout("home", None, Some("light"), None).unwrap();
    let mut login: Value = serde_json::from_str(support::LOGIN).unwrap();
    login["root"]["children"][0]["text"] = json!("Edited elsewhere");
    session
        .update_files(&json!({"screens/login.json": login}).to_string())
        .unwrap();
    assert_eq!(session.cached_layouts("home"), 1);
    assert_eq!(session.cached_layouts("login"), 0);
    let layout = session.layout("login", None, Some("light"), None).unwrap();
    assert!(layout.to_string().contains("Edited elsewhere"));
    assert!(session.layout("home", None, Some("light"), None).is_ok());
}

#[test]
fn update_files_removes_a_file_given_as_null() {
    let mut session = engine();
    session
        .update_files(&json!({"screens/home.json": null}).to_string())
        .unwrap();
    assert!(session.layout("home", None, None, None).is_err());
    assert!(session.layout("login", None, None, None).is_ok());
}

#[test]
fn update_files_of_tokens_clears_every_layout() {
    let mut session = engine();
    session.layout("login", None, Some("light"), None).unwrap();
    session.layout("home", None, Some("light"), None).unwrap();
    let tokens: Value = serde_json::from_str(support::TOKENS).unwrap();
    session
        .update_files(&json!({"tokens.json": tokens}).to_string())
        .unwrap();
    assert_eq!(session.cached_layouts("login"), 0);
    assert_eq!(session.cached_layouts("home"), 0);
}

#[test]
fn failed_update_files_keeps_the_previous_project() {
    let mut session = engine();
    let before = session.files();
    assert!(session.update_files("{").is_err());
    assert!(
        session
            .update_files(&json!({"screens/login.json": {"schema": "nope"}}).to_string())
            .is_err()
    );
    assert_eq!(session.files(), before);
    assert!(session.layout("login", None, None, None).is_ok());
}

#[test]
fn update_files_after_apply_rolls_back_to_confirmed_files() {
    let mut session = engine();
    let login: Value = serde_json::from_str(support::LOGIN).unwrap();
    session
        .apply(&ops_json(annotate("login", "optimistic")))
        .unwrap();
    session
        .update_files(&json!({"screens/login.json": login}).to_string())
        .unwrap();
    assert_eq!(session.files(), engine().files());
}

fn pretty_one_space(value: &Value) -> String {
    serde_json::to_string_pretty(value)
        .unwrap()
        .lines()
        .map(|line| {
            let indent = line.len() - line.trim_start().len();
            format!("{}{}", " ".repeat(indent / 2), line.trim_start())
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn editor_inspect_fixtures_match() {
    let mut session = render_engine();
    let dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../editor/tests/unit/fixtures");
    let cases = [
        ("m10-icons", None, "inspect-icons"),
        ("m10-images", None, "inspect-images"),
        ("m10-scroll", Some("scrolled"), "inspect-scroll-scrolled"),
    ];
    let bless = std::env::var("PROTODACTYL_BLESS").as_deref() == Ok("1");
    let mut failures = Vec::new();
    for (screen, state, name) in cases {
        let path = dir.join(format!("{name}.json"));
        let current: Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let device = current["device"].as_str().unwrap().to_string();
        let mode = current["mode"].as_str().unwrap().to_string();
        let actual = session
            .layout(screen, state, Some(&mode), Some(&device))
            .unwrap();
        if bless {
            std::fs::write(&path, pretty_one_space(&actual) + "\n").unwrap();
        } else if actual != current {
            failures.push(format!(
                "{name}.json differs from Engine::layout of {screen}: run PROTODACTYL_BLESS=1 cargo test -p protodactyl-render-wasm --test native editor_inspect_fixtures_match"
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("; "));
}

fn cli_render_of(screen: &Value, mode: &str) -> protodactyl_render::Image {
    let dir = std::env::temp_dir().join(format!(
        "protodactyl-render-component-{}-{}",
        std::process::id(),
        screen["id"].as_str().unwrap()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    copy_dir(&basic_root(), &dir);
    let screen: protodactyl_model::Screen = serde_json::from_value(screen.clone()).unwrap();
    protodactyl_ops::run::run_ops(
        &dir,
        vec![protodactyl_ops::Op::ScreenPut { screen }],
        &protodactyl_ops::run::WriteOpts {
            dry_run: false,
            expect_rev: None,
            replace_assets_prefixes: Vec::new(),
            restore: false,
            record: None,
        },
        &std::collections::BTreeMap::new(),
    )
    .unwrap();
    let project = Project::load(&dir).unwrap();
    let assets = DiskAssets::new(project.design_dir());
    let id = project
        .screens
        .keys()
        .find(|key| key.contains("preview"))
        .unwrap()
        .clone();
    let options = protodactyl_render::RenderOptions {
        system_ui: false,
        ..protodactyl_render::RenderOptions::default()
    };
    let rendered = protodactyl_render::render_screen(
        &project,
        &ScreenRef::parse(&id).unwrap(),
        Some(mode),
        None,
        &assets,
        &options,
    )
    .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    rendered.image
}

#[test]
fn render_component_matches_cli_render() {
    let mut session = engine();
    for (all, mode) in [(true, "light"), (true, "dark"), (false, "light")] {
        let screen = session.component_screen("button", all).unwrap();
        let expected = cli_render_of(&screen, mode);
        let image = session
            .render_component("button", Some(mode), 1.0, all)
            .unwrap();
        assert_eq!(
            (image.width, image.height),
            (expected.width, expected.height)
        );
        assert!(image.rgba == expected.rgba, "all={all} mode={mode}");
    }
}

#[test]
fn render_component_leaves_the_project_alone() {
    let mut session = engine();
    let before = session.files();
    session
        .render_component("button", Some("light"), 1.0, true)
        .unwrap();
    assert_eq!(session.files(), before);
    assert_eq!(session.cached_layouts("component-preview"), 0);
    assert!(
        session
            .layout("component-preview", None, None, None)
            .is_err()
    );
}

#[test]
fn component_variants_are_the_default_then_every_combination_a_rule_touches() {
    let session = engine();
    let combos = session.component_variants("button").unwrap();
    assert_eq!(
        combos[0],
        serde_json::from_value::<std::collections::BTreeMap<String, Value>>(
            json!({"disabled": false, "kind": "primary", "loading": false})
        )
        .unwrap()
    );
    let kinds: Vec<(String, bool)> = combos
        .iter()
        .map(|combo| {
            (
                combo["kind"].as_str().unwrap().to_string(),
                combo["disabled"].as_bool().unwrap(),
            )
        })
        .collect();
    assert_eq!(combos.len(), 9);
    assert!(!kinds.contains(&("ghost".to_string(), false)));
    assert!(kinds.contains(&("secondary".to_string(), false)));
    assert!(kinds.contains(&("ghost".to_string(), true)));
    assert_eq!(
        kinds
            .iter()
            .filter(|entry| **entry == ("primary".to_string(), false))
            .count(),
        1
    );
}

fn many_variants_files() -> String {
    let mut files: Value = serde_json::from_str(&support::files_json()).unwrap();
    let values = |prefix: &str| -> Vec<String> { (0..5).map(|n| format!("{prefix}{n}")).collect() };
    files["components/many.json"] = json!({
        "schema": "protodactyl/1",
        "id": "many",
        "variants": {"a": values("a"), "b": values("b"), "c": values("c")},
        "variantRules": [
            {"when": {"a": "a0"}, "target": "many", "set": {"opacity": 0.9}},
            {"when": {"a": "a1"}, "target": "many", "set": {"opacity": 0.8}},
            {"when": {"a": "a2"}, "target": "many", "set": {"opacity": 0.7}}
        ],
        "base": {"id": "many", "type": "frame", "size": {"w": 40, "h": 40}}
    });
    files.to_string()
}

#[test]
fn component_layout_reports_the_total_when_the_list_is_cut() {
    let mut session = Engine::new(&many_variants_files()).unwrap();
    let value = session
        .component_layout("many", Some("light"), true)
        .unwrap();
    assert_eq!(value["variants"].as_array().unwrap().len(), 64);
    assert_eq!(value["total"], 75);
    let one = session
        .component_layout("many", Some("light"), false)
        .unwrap();
    assert_eq!(one["variants"].as_array().unwrap().len(), 1);
    assert_eq!(one["total"], 1);
}

#[test]
fn component_layout_total_equals_the_list_when_nothing_is_cut() {
    let mut session = engine();
    let value = session
        .component_layout("button", Some("light"), true)
        .unwrap();
    assert_eq!(value["total"], 9);
}

#[test]
fn component_preview_is_drawn_on_the_surface_colour_of_the_mode() {
    let mut session = engine();
    for (mode, expected) in [
        ("light", [255u8, 255, 255, 255]),
        ("dark", [11, 18, 32, 255]),
    ] {
        let image = session
            .render_component("button", Some(mode), 1.0, true)
            .unwrap();
        assert_eq!(&image.rgba[0..4], &expected, "mode {mode}");
        let last = image.rgba.len() - 4;
        assert_eq!(&image.rgba[last..], &expected, "mode {mode}");
    }
}

#[test]
fn component_preview_has_no_backdrop_when_the_project_has_no_surface_token() {
    let mut files: Value = serde_json::from_str(&many_variants_files()).unwrap();
    files["tokens.json"]["color"]
        .as_object_mut()
        .unwrap()
        .remove("surface");
    let mut session = Engine::new(&files.to_string()).unwrap();
    let image = session
        .render_component("many", Some("light"), 1.0, false)
        .unwrap();
    assert_eq!(&image.rgba[0..4], &[0, 0, 0, 0]);
}

#[test]
fn a_component_no_rule_touches_has_one_variant() {
    let session = engine();
    let combos = session.component_variants("text-field").unwrap();
    assert_eq!(combos.len(), 1);
    let mut files: Value = serde_json::from_str(&support::files_json()).unwrap();
    files["components/plain.json"] = json!({
        "schema": "protodactyl/1",
        "id": "plain",
        "base": {"id": "plain", "type": "frame", "size": {"w": 40, "h": 40}}
    });
    let session = Engine::new(&files.to_string()).unwrap();
    let combos = session.component_variants("plain").unwrap();
    assert_eq!(combos.len(), 1);
    assert!(combos[0].is_empty());
}

#[test]
fn component_layout_names_each_variant_and_its_instance() {
    let mut session = engine();
    let value = session
        .component_layout("button", Some("light"), true)
        .unwrap();
    let variants = value["variants"].as_array().unwrap();
    assert_eq!(variants.len(), 9);
    let ids: Vec<&str> = value["layout"]["root"]["children"]
        .as_array()
        .unwrap()
        .iter()
        .map(|node| node["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids[0], "v0");
    assert_eq!(ids.len(), 9);
    assert_eq!(value["layout"]["screen"], "component-preview");
}

fn probe_files() -> String {
    let mut files: Value = serde_json::from_str(&support::files_json()).unwrap();
    files["components/probe.json"] = json!({
        "schema": "protodactyl/1",
        "id": "probe",
        "base": {
            "id": "probe", "type": "frame", "name": "Probe", "role": "button", "notes": "n",
            "layout": {"mode": "column", "gap": 8, "padding": [1, 2, 3, 4], "align": "center", "justify": "center", "columns": 2, "rows": 2},
            "clip": true,
            "size": {"w": 100, "h": 50, "minW": 10, "maxW": 200, "minH": 10, "maxH": 100},
            "position": {"x": 1, "y": 2, "absolute": true},
            "constraints": {"h": "left", "v": "top"},
            "fill": "#112233",
            "radius": [1, 2, 3, 4],
            "stroke": {"color": "#000000", "width": 1, "align": "center", "dash": [2, 2]},
            "effects": [{"type": "drop-shadow", "x": 0, "y": 1, "blur": 2, "spread": 0, "color": "#00000033"}],
            "opacity": 0.5,
            "visible": false,
            "scroll": {"axis": "y", "y": 10},
            "safeArea": ["top"],
            "compare": {"ignore": true, "position": 2},
            "imported": "sampled",
            "children": [
                {"id": "t", "type": "text", "text": "Hi", "style": {"fontSize": 14, "fontFamily": "Inter", "fontWeight": 400, "lineHeight": 20, "letterSpacing": 1}, "align": "center", "maxLines": 2, "overflow": "ellipsis", "textDecoration": "underline"},
                {"id": "pic", "type": "image", "src": "placeholder:a", "fit": "cover", "size": {"w": 10, "h": 10}},
                {"id": "ph", "type": "rect", "fill": {"type": "placeholder", "seed": "a", "label": "b", "style": "avatar"}, "size": {"w": 10, "h": 10}},
                {"id": "inst", "type": "instance", "component": "button", "variant": {"kind": "secondary"}, "props": {"label": "x"}}
            ]
        }
    });
    files.to_string()
}

fn value_at<'a>(root: &'a Value, path: &str) -> Option<&'a Value> {
    let mut current = root;
    for part in path.split('.') {
        current = match part.parse::<usize>() {
            Ok(index) => current.get(index)?,
            Err(_) => current.get(part)?,
        };
    }
    Some(current)
}

fn apply_probe(set: Value) -> Option<Value> {
    let mut session = Engine::new(&probe_files()).unwrap();
    let ops = json!([{"op": "component.set", "id": "probe", "set": set}]);
    let changed = session.apply(&ops.to_string()).ok()?;
    let text = changed["components/probe.json"].as_str()?;
    Some(serde_json::from_str(text).unwrap())
}

#[test]
fn component_set_null_unsets_these_field_kinds() {
    let keys = [
        "base.name",
        "base.role",
        "base.notes",
        "base.layout",
        "base.layout.gap",
        "base.layout.padding",
        "base.layout.align",
        "base.layout.justify",
        "base.layout.columns",
        "base.layout.rows",
        "base.clip",
        "base.size.w",
        "base.size.h",
        "base.size.minW",
        "base.size.maxW",
        "base.size.minH",
        "base.size.maxH",
        "base.size",
        "base.position",
        "base.constraints",
        "base.fill",
        "base.radius",
        "base.stroke",
        "base.opacity",
        "base.visible",
        "base.scroll",
        "base.compare",
        "base.compare.position",
        "base.imported",
        "base.children.0.style",
        "base.children.0.style.fontFamily",
        "base.children.0.style.fontSize",
        "base.children.0.style.fontWeight",
        "base.children.0.style.lineHeight",
        "base.children.0.style.letterSpacing",
        "base.children.0.align",
        "base.children.0.maxLines",
        "base.children.0.overflow",
        "base.children.0.textDecoration",
        "base.children.1.fit",
        "base.children.2.fill.label",
    ];
    let refused: Vec<&str> = keys
        .into_iter()
        .filter(|key| match apply_probe(json!({*key: null})) {
            Some(file) => value_at(&file, key).is_some(),
            None => true,
        })
        .collect();
    assert_eq!(refused, Vec::<&str>::new());
}

#[test]
fn component_set_refuses_null_for_these_field_kinds() {
    let keys = [
        "base.position.absolute",
        "base.stroke.align",
        "base.stroke.dash",
        "base.effects",
        "base.scroll.y",
        "base.safeArea",
        "base.compare.ignore",
        "base.children.2.fill.style",
        "base.children.3.variant",
        "base.children.3.props",
        "base.children.3.variant.kind",
        "base.children.3.props.label",
    ];
    for key in keys {
        let result = apply_probe(json!({key: null}));
        assert!(
            result.is_none() || value_at(result.as_ref().unwrap(), key).is_some(),
            "{key} accepted null"
        );
    }
}

#[test]
fn component_set_default_value_unsets_the_kinds_that_refuse_null() {
    let cases = [
        ("base.position.absolute", json!(false)),
        ("base.stroke.align", json!("inside")),
        ("base.stroke.dash", json!([])),
        ("base.effects", json!([])),
        ("base.scroll.y", json!(0)),
        ("base.safeArea", json!([])),
        ("base.compare.ignore", json!(false)),
        ("base.children.3.variant", json!({})),
        ("base.children.3.props", json!({})),
    ];
    for (key, value) in cases {
        let file = apply_probe(json!({key: value})).unwrap_or_else(|| panic!("{key} refused"));
        assert!(value_at(&file, key).is_none(), "{key} still written");
    }
    let file = apply_probe(json!({"base.children.2.fill.style": "photo"})).unwrap();
    assert_eq!(
        value_at(&file, "base.children.2.fill.style"),
        Some(&json!("photo"))
    );
}

#[test]
fn unknown_component_is_a_structured_error() {
    let mut session = engine();
    let error = session
        .render_component("nope", None, 1.0, true)
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::ComponentNotFound);
}
