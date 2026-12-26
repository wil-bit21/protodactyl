use std::fs;
use std::path::Path;

use protodactyl_model::{DiskAssets, Project, ScreenRef};
use protodactyl_render::{RenderOptions, decode_png, encode_png, render_screen};

fn check(device: &str, name: &str) {
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let project = Project::load(&crate_dir.join("../../fixtures/adaptive")).unwrap();
    let assets = DiskAssets::new(project.design_dir());
    let actual = render_screen(
        &project,
        &ScreenRef::parse("m11-adaptive").unwrap(),
        Some("light"),
        Some(device),
        &assets,
        &RenderOptions::default(),
    )
    .unwrap()
    .image;
    let golden = crate_dir.join(format!("tests/golden/{name}.png"));
    if std::env::var("PROTODACTYL_BLESS").is_ok_and(|v| v == "1") {
        fs::write(&golden, encode_png(&actual)).unwrap();
        return;
    }
    let same = fs::read(&golden).is_ok_and(|bytes| {
        let expected = decode_png(&bytes).unwrap();
        (expected.width, expected.height) == (actual.width, actual.height)
            && expected.rgba == actual.rgba
    });
    if !same {
        let dir = crate_dir.join("../../target/golden-failures");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(format!("{name}.actual.png")), encode_png(&actual)).unwrap();
        panic!("golden mismatch: {name}.actual.png");
    }
}

#[test]
fn m11_adaptive_ios_golden() {
    check("iphone-15", "m11-adaptive-ios@1x");
}

#[test]
fn m11_adaptive_android_golden() {
    check("pixel-8", "m11-adaptive-android@1x");
}
