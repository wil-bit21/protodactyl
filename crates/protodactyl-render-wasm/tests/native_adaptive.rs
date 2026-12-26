#[allow(dead_code)]
mod support;

use std::path::Path;

use protodactyl_model::{DiskAssets, Project, ScreenRef};
use protodactyl_render::{RenderOptions, render_screen};
use protodactyl_render_wasm::Engine;
use serde_json::{Map, Value};

#[test]
fn engine_renders_adaptive_screen_like_native() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/adaptive");
    let project = Project::load(&root).unwrap();
    let assets = DiskAssets::new(project.design_dir());
    let files: Map<String, Value> = [
        "protodactyl.json",
        "tokens.json",
        "screens/m11-adaptive.json",
    ]
    .into_iter()
    .map(|name| {
        let text = std::fs::read_to_string(project.design_dir().join(name)).unwrap();
        (name.to_string(), serde_json::from_str(&text).unwrap())
    })
    .collect();
    let mut engine = Engine::new(&Value::Object(files).to_string()).unwrap();
    let mut widths = Vec::new();
    for device in ["iphone-15", "pixel-8"] {
        let ours = engine
            .render(
                "m11-adaptive",
                None,
                Some("light"),
                Some(device),
                1.0,
                false,
            )
            .unwrap();
        let native = render_screen(
            &project,
            &ScreenRef::parse("m11-adaptive").unwrap(),
            Some("light"),
            Some(device),
            &assets,
            &RenderOptions::default(),
        )
        .unwrap()
        .image;
        assert_eq!((ours.width, ours.height), (native.width, native.height));
        assert!(ours.rgba == native.rgba, "{device}");
        widths.push(ours.width);
    }
    assert_eq!(widths, [393, 412]);
}
