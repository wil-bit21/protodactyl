use std::fs;
use std::path::{Path, PathBuf};

use protodactyl_model::{DiskAssets, Project, ScreenRef};
use protodactyl_render::{RenderOptions, decode_png, encode_png, render_screen};

const CASES: &[(&str, &str)] = &[
    ("basic", "login@1x"),
    ("basic", "login.dark@1x"),
    ("basic", "login@error@1x"),
    ("basic", "login@loading@1x"),
    ("basic", "home@1x"),
    ("basic", "login.frame@1x"),
    ("basic", "login@3x"),
    ("render", "visual-cases@2x"),
    ("render", "effects-cases@2x"),
    ("render", "grid-cases@1x"),
    ("render", "absolute-cases@1x"),
    ("render", "row-cases@1x"),
    ("render", "m10-layout@1x"),
    ("render", "m10-scroll@1x"),
    ("render", "m10-scroll@scrolled@1x"),
    ("render", "m10-icons@2x"),
    ("render", "m10-images@2x"),
    ("render", "frame-ios.frame@1x"),
    ("render", "frame-android.frame@1x"),
    ("render", "frame-buttons.frame@1x"),
];

struct Case {
    screen: ScreenRef,
    mode: String,
    frame: bool,
    scale: f64,
}

fn parse_case(name: &str) -> Case {
    let (head, scale) = name.rsplit_once('@').unwrap();
    let scale: f64 = scale.strip_suffix('x').unwrap().parse().unwrap();
    let mut parts = head.split('.');
    let screen = ScreenRef::parse(parts.next().unwrap()).unwrap();
    let mut mode = "light".to_string();
    let mut frame = false;
    for part in parts {
        if part == "frame" {
            frame = true;
        } else {
            mode = part.to_string();
        }
    }
    Case {
        screen,
        mode,
        frame,
        scale,
    }
}

fn render_case(project: &str, name: &str) -> Vec<u8> {
    let case = parse_case(name);
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(project);
    let loaded = Project::load(&root).unwrap();
    let assets = DiskAssets::new(root.join("design"));
    let opts = RenderOptions {
        scale: case.scale,
        frame: case.frame,
        system_ui: case.frame,
        ..RenderOptions::default()
    };
    let rendered = render_screen(
        &loaded,
        &case.screen,
        Some(&case.mode),
        None,
        &assets,
        &opts,
    )
    .unwrap();
    encode_png(&rendered.image)
}

fn failures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/golden-failures")
}

#[test]
fn golden_images_match() {
    let golden_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    let bless = std::env::var("PROTODACTYL_BLESS").is_ok_and(|v| v == "1");
    let mut failed = Vec::new();
    for (project, name) in CASES {
        let actual = render_case(project, name);
        let golden = golden_dir.join(format!("{name}.png"));
        if bless {
            fs::create_dir_all(&golden_dir).unwrap();
            fs::write(&golden, &actual).unwrap();
            continue;
        }
        let matches = fs::read(&golden)
            .ok()
            .and_then(|bytes| decode_png(&bytes).ok())
            .zip(decode_png(&actual).ok())
            .is_some_and(|(expected, actual)| {
                expected.width == actual.width
                    && expected.height == actual.height
                    && expected.rgba == actual.rgba
            });
        if !matches {
            let dir = failures_dir();
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join(format!("{name}.actual.png")), &actual).unwrap();
            failed.push(format!("{name}.actual.png"));
        }
    }
    assert!(failed.is_empty(), "golden mismatch: {}", failed.join(", "));
}
