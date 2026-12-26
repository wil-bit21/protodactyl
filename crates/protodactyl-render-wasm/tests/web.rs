#![cfg(target_arch = "wasm32")]

#[allow(dead_code)]
mod support;

use protodactyl_render_wasm::Session;
use wasm_bindgen::JsValue;
use wasm_bindgen_test::*;

fn decode_golden() -> (u32, u32, Vec<u8>) {
    let image = protodactyl_render::decode_png(support::GOLDEN_LOGIN).unwrap();
    (image.width, image.height, image.rgba)
}

#[wasm_bindgen_test]
fn render_matches_native() {
    let mut session = Session::new(&support::files_json()).unwrap();
    let result = session
        .render("login", None, Some("light".to_string()), None, 1.0, false)
        .unwrap();
    let (width, height, rgba) = decode_golden();
    assert_eq!(result.width(), width);
    assert_eq!(result.height(), height);
    assert!(result.rgba().0 == rgba);
}

#[wasm_bindgen_test]
fn layout_matches_inspect() {
    let mut session = Session::new(&support::files_json()).unwrap();
    let value = session
        .layout("login", None, Some("light".to_string()), None)
        .unwrap();
    let text = js_sys::JSON::stringify(&value)
        .unwrap()
        .as_string()
        .unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(parsed["screen"], "login");
    assert!(parsed["root"]["children"].is_array());
}

#[wasm_bindgen_test]
fn errors_are_code_message_hint_objects() {
    let mut session = Session::new(&support::files_json()).unwrap();
    let error: JsValue = session.layout("nope", None, None, None).unwrap_err();
    let text = js_sys::JSON::stringify(&error)
        .unwrap()
        .as_string()
        .unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(parsed["code"], "SCREEN_NOT_FOUND");
    assert!(parsed["message"].is_string());
}

#[wasm_bindgen_test]
fn missing_assets_is_empty_for_basic() {
    let session = Session::new(&support::files_json()).unwrap();
    assert!(session.missing_assets().is_empty());
}

fn assert_golden(golden: &[u8], mode: &str, scale: f64, frame: bool) {
    let mut session = Session::new(&support::files_json()).unwrap();
    let result = session
        .render("login", None, Some(mode.to_string()), None, scale, frame)
        .unwrap();
    let expected = protodactyl_render::decode_png(golden).unwrap();
    assert_eq!(result.width(), expected.width);
    assert_eq!(result.height(), expected.height);
    assert!(result.rgba().0 == expected.rgba);
}

#[wasm_bindgen_test]
fn render_matches_native_frame() {
    assert_golden(support::GOLDEN_LOGIN_FRAME, "light", 1.0, true);
}

#[wasm_bindgen_test]
fn render_matches_native_3x() {
    assert_golden(support::GOLDEN_LOGIN_3X, "light", 3.0, false);
}

#[wasm_bindgen_test]
fn render_matches_native_dark() {
    assert_golden(support::GOLDEN_LOGIN_DARK, "dark", 1.0, false);
}

#[wasm_bindgen_test]
fn encode_failure_is_an_error_object_not_null() {
    let value = protodactyl_render_wasm::encode_json("{not json");
    assert!(value.is_object());
    let text = js_sys::JSON::stringify(&value)
        .unwrap()
        .as_string()
        .unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(parsed["code"], "INTERNAL");
    assert!(parsed["message"].is_string());
}

#[wasm_bindgen_test]
fn missing_assets_resolves_component_props() {
    let mut session = Session::new(&support::files_with_tile_json()).unwrap();
    assert_eq!(
        session.missing_assets(),
        vec!["assets/icons/star.svg".to_string()]
    );
    session.add_asset("assets/icons/star.svg", support::STAR_SVG);
    assert!(session.missing_assets().is_empty());
}

fn parse(value: &JsValue) -> serde_json::Value {
    let text = js_sys::JSON::stringify(value).unwrap().as_string().unwrap();
    serde_json::from_str(&text).unwrap()
}

#[wasm_bindgen_test]
fn apply_returns_the_changed_files_and_renders_the_change() {
    let mut session = Session::new(&support::files_json()).unwrap();
    let before = session
        .render("login", None, Some("light".to_string()), None, 1.0, false)
        .unwrap()
        .rgba()
        .0;
    let ops = r#"[{"op":"node.set","screen":"login","id":"title","set":{"text":"Hello again"}}]"#;
    let changed = parse(&session.apply(ops).unwrap());
    let keys: Vec<&String> = changed.as_object().unwrap().keys().collect();
    assert_eq!(keys, vec!["screens/login.json"]);
    let after = session
        .render("login", None, Some("light".to_string()), None, 1.0, false)
        .unwrap()
        .rgba()
        .0;
    assert!(before != after);
}

#[wasm_bindgen_test]
fn apply_error_is_a_code_message_hint_object_and_changes_nothing() {
    let mut session = Session::new(&support::files_json()).unwrap();
    let ops = r#"[{"op":"node.set","screen":"nope","id":"title","set":{"text":"x"}}]"#;
    let error = parse(&session.apply(ops).unwrap_err());
    assert_eq!(error["code"], "SCREEN_NOT_FOUND");
    assert!(session.layout("login", None, None, None).is_ok());
}

#[wasm_bindgen_test]
fn update_files_rolls_back_an_applied_change() {
    let mut session = Session::new(&support::files_json()).unwrap();
    let render = |session: &mut Session| {
        session
            .render("login", None, Some("light".to_string()), None, 1.0, false)
            .unwrap()
            .rgba()
            .0
    };
    let original = render(&mut session);
    let ops = r#"[{"op":"node.set","screen":"login","id":"title","set":{"text":"Hello again"}}]"#;
    session.apply(ops).unwrap();
    assert!(render(&mut session) != original);
    let files = format!(r#"{{"screens/login.json":{}}}"#, support::LOGIN);
    session.update_files(&files).unwrap();
    assert!(render(&mut session) == original);
}

#[wasm_bindgen_test]
fn render_component_and_its_layout_go_through_the_session() {
    let mut session = Session::new(&support::files_json()).unwrap();
    let layout = parse(
        &session
            .component_layout("button", Some("light".to_string()), true)
            .unwrap(),
    );
    assert_eq!(layout["variants"].as_array().unwrap().len(), 9);
    assert_eq!(layout["layout"]["screen"], "component-preview");
    let all = session
        .render_component("button", Some("light".to_string()), 1.0, true)
        .unwrap();
    let one = session
        .render_component("button", Some("light".to_string()), 1.0, false)
        .unwrap();
    assert!(all.height() > one.height());
    assert_eq!(all.width(), one.width());
    let error = parse(
        &session
            .render_component("nope", None, 1.0, true)
            .err()
            .unwrap(),
    );
    assert_eq!(error["code"], "COMPONENT_NOT_FOUND");
}
