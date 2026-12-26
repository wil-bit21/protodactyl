mod common;

use std::path::Path;

use common::{copy_dir, copy_fixture, fixture_path, json_out, protodactyl, read_tree};
use protodactyl_model::{DiskAssets, Project, ScreenRef};
use protodactyl_render::{Image, RenderOptions, decode_png, encode_png, render_screen};
use serde_json::{Value, json};

const DENSITY: f64 = 2.625;
const NOW: &str = "2026-12-11T10:20:30.987+02:00";
const STAMP: &str = "20261211T082030Z";
const STRIPE_A: [u8; 4] = [0xE1, 0x1D, 0x48, 0xFF];
const STRIPE_B: [u8; 4] = [0x0E, 0xA5, 0xE9, 0xFF];
const HERO_PX: [u32; 4] = [63, 609, 420, 210];

fn element(id: &str, native: &str, role: &str, bounds: [f64; 4], style: Value) -> Value {
    json!({
        "id": id,
        "nativeType": native,
        "role": role,
        "bounds": bounds,
        "text": null,
        "style": style,
        "styleSource": "exact",
        "children": []
    })
}

fn with_text(mut value: Value, text: &str) -> Value {
    value["text"] = json!(text);
    value
}

fn text_style(size: f64, weight: u16, line: f64) -> Value {
    json!({
        "color": "#0F172A", "fontSize": size, "fontWeight": weight,
        "fontFamily": "Inter", "lineHeight": line
    })
}

fn synthetic_capture(image: bool) -> Value {
    let mut root = element(
        "root",
        "div",
        "none",
        [0.0, 0.0, 412.0, 915.0],
        json!({"background": "#FFFFFF", "padding": [24, 24, 24, 24], "gap": 16}),
    );
    root["children"] = json!([
        with_text(
            element(
                "title",
                "h1",
                "heading",
                [24.0, 24.0, 172.578125, 32.0],
                text_style(24.0, 700, 32.0)
            ),
            "Welcome back"
        ),
        with_text(
            element(
                "subtitle",
                "p",
                "none",
                [24.0, 72.0, 345.046875, 48.0],
                text_style(16.0, 400, 24.0)
            ),
            "Sign in to continue and pick up where you left off"
        ),
        element(
            "card",
            "div",
            "none",
            [24.0, 136.0, 300.0, 80.0],
            json!({"background": "#2563EB"})
        ),
        element(
            "hero",
            "img",
            "image",
            [24.0, 232.0, 160.0, 80.0],
            json!({})
        ),
        element(
            "banner",
            "div",
            "none",
            [24.0, 328.0, 364.0, 24.0],
            json!({"background": "#FACC15"})
        ),
        with_text(
            element(
                "submit",
                "button",
                "button",
                [24.0, 368.0, 364.0, 48.0],
                json!({
                    "background": "#2563EB", "color": "#FFFFFF", "radius": 12,
                    "fontSize": 16, "fontWeight": 600, "fontFamily": "Inter",
                    "lineHeight": 24, "padding": [12, 16, 12, 16]
                })
            ),
            "Sign in"
        )
    ]);
    let mut capture = json!({
        "schema": "protodactyl.capture/1",
        "source": "web",
        "adapter": {"name": "protodactyl-web", "version": "0.1.0"},
        "screen": "welcome",
        "state": "default",
        "device": "pixel-8",
        "viewport": {"width": 412.0, "height": 915.0, "density": DENSITY},
        "systemUi": "excluded",
        "elements": [root]
    });
    if image {
        capture["image"] = json!("capture.png");
    }
    capture
}

fn write_capture(dir: &Path, capture: &Value, png: Option<&[u8]>) {
    std::fs::create_dir_all(dir).unwrap();
    let typed: protodactyl_model::Capture = serde_json::from_value(capture.clone()).unwrap();
    typed.write(&dir.join("capture.json")).unwrap();
    if let Some(png) = png {
        std::fs::write(dir.join("capture.png"), png).unwrap();
    }
}

fn paint_stripes(image: &mut Image) {
    let [x0, y0, w, h] = HERO_PX;
    for y in 0..h {
        let colour = if (y / 10) % 2 == 0 {
            STRIPE_A
        } else {
            STRIPE_B
        };
        for x in 0..w {
            let at = (((y0 + y) * image.width + x0 + x) * 4) as usize;
            image.rgba[at..at + 4].copy_from_slice(&colour);
        }
    }
}

fn render_at(root: &Path, screen: &str) -> protodactyl_render::Rendered {
    let project = Project::load(root).unwrap();
    let assets = DiskAssets::new(root.join("design"));
    let opts = RenderOptions {
        scale: DENSITY,
        frame: false,
        ..RenderOptions::default()
    };
    render_screen(
        &project,
        &ScreenRef::parse(screen).unwrap(),
        None,
        None,
        &assets,
        &opts,
    )
    .unwrap()
}

fn import_args<'a>(extra: &[&'a str]) -> Vec<&'a str> {
    let mut args = vec![
        "import",
        "web",
        "welcome",
        "--capture",
        "captures/welcome",
        "--json",
    ];
    args.extend_from_slice(extra);
    args
}

fn run(dir: &Path, args: &[&str]) -> (std::process::Output, Value) {
    let output = protodactyl(dir)
        .env("PROTODACTYL_NOW", NOW)
        .args(args)
        .output()
        .unwrap();
    let value = json_out(&output);
    (output, value)
}

fn import_project() -> tempfile::TempDir {
    let dir = copy_fixture("import");
    std::fs::remove_file(dir.path().join("design/tokens.json")).unwrap();
    dir
}

fn blessed_png(capture_dir: &Path) -> Vec<u8> {
    let dir = import_project();
    copy_dir(capture_dir, &dir.path().join("captures/welcome"));
    let (output, value) = run(dir.path(), &import_args(&["--tokens", "infer"]));
    assert_eq!(output.status.code(), Some(0), "{value}");
    let mut image = render_at(dir.path(), "welcome").image;
    paint_stripes(&mut image);
    encode_png(&image)
}

fn blank_png() -> Vec<u8> {
    let dir = copy_fixture("import");
    let home = render_at(dir.path(), "home").image;
    let white = Image {
        width: home.width,
        height: home.height,
        rgba: vec![255; home.rgba.len()],
    };
    encode_png(&white)
}

#[test]
fn bless_fixtures() {
    if std::env::var("BLESS").as_deref() != Ok("1") {
        return;
    }
    let scratch = tempfile::tempdir().unwrap();
    write_capture(scratch.path(), &synthetic_capture(true), Some(&blank_png()));
    let png = blessed_png(scratch.path());
    let target = fixture_path("import/captures/welcome");
    write_capture(&target, &synthetic_capture(true), Some(&png));
}

#[test]
fn fixtures_match_a_fresh_render() {
    let target = fixture_path("import/captures/welcome");
    let fresh = blessed_png(&target);
    let on_disk = decode_png(&std::fs::read(target.join("capture.png")).unwrap()).unwrap();
    let fresh = decode_png(&fresh).unwrap();
    assert!(
        (on_disk.width, on_disk.height) == (fresh.width, fresh.height)
            && on_disk.rgba == fresh.rgba,
        "capture.png is stale: run BLESS=1 cargo test -p protodactyl-cli --locked --test cli_import bless_fixtures"
    );
    let typed: protodactyl_model::Capture =
        serde_json::from_value(synthetic_capture(true)).unwrap();
    let stored = protodactyl_model::Capture::load(&target.join("capture.json")).unwrap();
    assert_eq!(typed, stored, "capture.json is stale: run the bless helper");
}

fn design_tree(dir: &Path) -> Vec<(String, Vec<u8>)> {
    read_tree(dir)
        .into_iter()
        .filter(|(path, _)| {
            !path.starts_with("design/.protodactyl/captures")
                && path != "design/.protodactyl/write.lock"
        })
        .collect()
}

#[test]
fn import_from_capture_dir_writes_screen_tokens_assets() {
    let dir = import_project();
    let (output, v) = run(dir.path(), &import_args(&["--tokens", "infer"]));
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_eq!(v["ok"], true);
    let data = &v["data"];
    assert_eq!(data["screen"], "welcome");
    assert!(data["nodes"].as_u64().unwrap() >= 7, "{data}");
    assert!(data["tokens"]["inferred"].as_u64().unwrap() > 0, "{data}");
    assert_eq!(data["tokens"]["matched"], 0);
    assert_eq!(
        data["assets"],
        json!(["assets/images/imported/welcome/hero.png"])
    );
    assert_eq!(
        data["report"],
        format!("design/.protodactyl/imports/{STAMP}-welcome")
    );
    assert!(data["lowConfidence"].is_array());
    assert!(data["generatedIds"].is_u64());

    let screen: Value = serde_json::from_slice(
        &std::fs::read(dir.path().join("design/screens/welcome.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(screen["root"]["id"], "root");
    let children = screen["root"]["children"].as_array().unwrap();
    let ids: Vec<&str> = children.iter().map(|c| c["id"].as_str().unwrap()).collect();
    for id in ["title", "subtitle", "card", "hero", "banner", "submit"] {
        assert!(ids.contains(&id), "{id} missing from {ids:?}");
    }
    let hero = children.iter().find(|c| c["id"] == "hero").unwrap();
    assert_eq!(hero["type"], "image");
    assert_eq!(hero["src"], "images/imported/welcome/hero.png");

    let tokens = std::fs::read_to_string(dir.path().join("design/tokens.json")).unwrap();
    assert!(tokens.contains("\"color\""), "{tokens}");

    let asset = std::fs::read(
        dir.path()
            .join("design/assets/images/imported/welcome/hero.png"),
    )
    .unwrap();
    let crop = decode_png(&asset).unwrap();
    assert_eq!((crop.width, crop.height), (420, 210));
    assert_eq!(crop.rgba[0..4], STRIPE_A);
    let second_band = (10 * crop.width * 4) as usize;
    assert_eq!(crop.rgba[second_band..second_band + 4], STRIPE_B);

    let report = dir.path().join(data["report"].as_str().unwrap());
    let report_json: Value =
        serde_json::from_slice(&std::fs::read(report.join("report.json")).unwrap()).unwrap();
    assert_eq!(report_json["screen"], "welcome");
    assert_eq!(report_json["created"], "2026-12-11T08:20:30Z");
    let report_md = std::fs::read_to_string(report.join("report.md")).unwrap();
    assert!(
        report_md.starts_with("# Import report: welcome"),
        "{report_md}"
    );

    let (validate, vv) = run(dir.path(), &["validate", "--json"]);
    assert_eq!(validate.status.code(), Some(0), "{vv}");
}

#[test]
fn import_then_compare_same_capture_is_clean() {
    let dir = import_project();
    let (output, v) = run(dir.path(), &import_args(&["--tokens", "infer"]));
    assert_eq!(output.status.code(), Some(0), "{v}");
    let compare_args = |capture: &'static str| {
        [
            "compare",
            "welcome",
            "--target",
            "web",
            "--json",
            "--capture",
            capture,
        ]
    };
    let (output, v) = run(dir.path(), &compare_args("captures/welcome"));
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_eq!(v["data"]["summary"]["errors"], 0, "{v}");
    assert_eq!(v["data"]["summary"]["pass"], true);
    let findings = v["data"]["findings"].as_array().unwrap();
    assert!(
        findings.iter().all(|f| f["severity"] != "error"),
        "{findings:?}"
    );

    let mut perturbed = synthetic_capture(true);
    let submit = &mut perturbed["elements"][0]["children"][5];
    assert_eq!(submit["id"], "submit");
    submit["bounds"][3] = json!(52.0);
    let png = std::fs::read(dir.path().join("captures/welcome/capture.png")).unwrap();
    write_capture(
        &dir.path().join("captures/perturbed"),
        &perturbed,
        Some(&png),
    );
    let (output, v) = run(dir.path(), &compare_args("captures/perturbed"));
    assert_eq!(output.status.code(), Some(3), "{v}");
    let findings = v["data"]["findings"].as_array().unwrap();
    assert!(
        findings
            .iter()
            .any(|f| f["severity"] == "error" && f["node"] == "submit"),
        "{findings:?}"
    );
}

#[test]
fn existing_screen_needs_replace() {
    let dir = import_project();
    let before = design_tree(dir.path());
    let (output, v) = run(
        dir.path(),
        &[
            "import",
            "web",
            "home",
            "--capture",
            "captures/welcome",
            "--json",
        ],
    );
    assert_eq!(output.status.code(), Some(2), "{v}");
    assert_eq!(v["error"]["code"], "DUPLICATE_ID");
    assert_eq!(
        v["error"]["hint"],
        "pass --replace or choose another screen id"
    );
    assert_eq!(design_tree(dir.path()), before);

    let (output, v) = run(
        dir.path(),
        &[
            "import",
            "web",
            "home",
            "--capture",
            "captures/welcome",
            "--replace",
            "--json",
        ],
    );
    assert_eq!(output.status.code(), Some(0), "{v}");
    let screen: Value = serde_json::from_slice(
        &std::fs::read(dir.path().join("design/screens/home.json")).unwrap(),
    )
    .unwrap();
    assert!(
        screen["root"]["children"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["id"] == "submit")
    );
}

#[test]
fn replace_refuses_a_referenced_screen_unless_cascade() {
    let dir = import_project();
    std::fs::write(
        dir.path().join("design/flows.json"),
        "{\n  \"schema\": \"protodactyl/1\",\n  \"start\": \"home\",\n  \"links\": []\n}\n",
    )
    .unwrap();
    let before = design_tree(dir.path());
    let replace = [
        "import",
        "web",
        "home",
        "--capture",
        "captures/welcome",
        "--replace",
        "--json",
    ];
    let (output, v) = run(dir.path(), &replace);
    assert_eq!(output.status.code(), Some(2), "{v}");
    assert_eq!(v["error"]["code"], "REFERENCED");
    assert_eq!(
        v["error"]["hint"],
        "remove the links first, or pass --cascade with --replace"
    );
    assert_eq!(design_tree(dir.path()), before);

    let mut cascade = replace.to_vec();
    cascade.push("--cascade");
    let (output, v) = run(dir.path(), &cascade);
    assert_eq!(output.status.code(), Some(0), "{v}");
    let flows = std::fs::read_to_string(dir.path().join("design/flows.json")).unwrap();
    assert!(!flows.contains("\"start\""), "{flows}");
}

#[test]
fn cascade_needs_replace() {
    let dir = import_project();
    let (output, v) = run(dir.path(), &import_args(&["--cascade"]));
    assert_eq!(output.status.code(), Some(1), "{v}");
    assert_eq!(v["error"]["code"], "USAGE");
    assert!(
        v["error"]["message"]
            .as_str()
            .unwrap()
            .contains("required arguments"),
        "{v}"
    );
}

#[test]
fn reimport_replaces_the_cropped_asset_but_only_under_its_screen() {
    let dir = import_project();
    let (output, v) = run(dir.path(), &import_args(&[]));
    assert_eq!(output.status.code(), Some(0), "{v}");
    let asset = dir
        .path()
        .join("design/assets/images/imported/welcome/hero.png");
    let first = std::fs::read(&asset).unwrap();

    let mut image =
        decode_png(&std::fs::read(dir.path().join("captures/welcome/capture.png")).unwrap())
            .unwrap();
    let [x0, y0, w, h] = HERO_PX;
    for y in 0..h {
        for x in 0..w {
            let at = (((y0 + y) * image.width + x0 + x) * 4) as usize;
            image.rgba[at..at + 4].copy_from_slice(&[0, 128, 0, 255]);
        }
    }
    std::fs::write(
        dir.path().join("captures/welcome/capture.png"),
        encode_png(&image),
    )
    .unwrap();

    let (output, v) = run(dir.path(), &import_args(&[]));
    assert_eq!(output.status.code(), Some(2), "{v}");
    assert_eq!(v["error"]["code"], "DUPLICATE_ID");
    assert_eq!(std::fs::read(&asset).unwrap(), first);

    let (output, v) = run(dir.path(), &import_args(&["--replace"]));
    assert_eq!(output.status.code(), Some(0), "{v}");
    let second = std::fs::read(&asset).unwrap();
    assert_ne!(second, first);
    assert_eq!(decode_png(&second).unwrap().rgba[0..4], [0, 128, 0, 255]);

    let sibling = dir
        .path()
        .join("design/assets/images/imported/other/hero.png");
    std::fs::create_dir_all(sibling.parent().unwrap()).unwrap();
    std::fs::write(&sibling, b"keep").unwrap();
    let mut other = import_args(&[]);
    other[2] = "other";
    let (output, v) = run(dir.path(), &other);
    assert_eq!(output.status.code(), Some(2), "{v}");
    assert_eq!(
        v["error"]["hint"],
        "pass --replace to replace this screen's imported images"
    );
    assert_eq!(std::fs::read(&sibling).unwrap(), b"keep");
}

fn refused(mutate: impl Fn(&mut Value), message: &str) {
    let dir = import_project();
    let mut capture = synthetic_capture(true);
    mutate(&mut capture);
    let png = std::fs::read(dir.path().join("captures/welcome/capture.png")).unwrap();
    let target = dir.path().join("captures/odd");
    std::fs::create_dir_all(&target).unwrap();
    std::fs::write(target.join("capture.png"), png).unwrap();
    std::fs::write(
        target.join("capture.json"),
        serde_json::to_vec(&capture).unwrap(),
    )
    .unwrap();
    let before = design_tree(dir.path());
    let (output, v) = run(
        dir.path(),
        &[
            "import",
            "web",
            "odd",
            "--capture",
            "captures/odd",
            "--json",
        ],
    );
    assert_eq!(output.status.code(), Some(1), "{v}");
    assert_eq!(v["error"]["code"], "USAGE");
    assert_eq!(v["error"]["message"], message);
    assert_eq!(design_tree(dir.path()), before);
}

#[test]
fn structural_capture_is_refused() {
    refused(
        |c| {
            c["source"] = json!("rn-structural");
            c.as_object_mut().unwrap().remove("image");
        },
        "import needs a pixel capture; structural captures have no bounds",
    );
}

#[test]
fn capture_without_image_or_with_system_ui_is_refused() {
    refused(
        |c| {
            c.as_object_mut().unwrap().remove("image");
        },
        "import needs a pixel capture; the capture has no image",
    );
    refused(
        |c| c["systemUi"] = json!("included"),
        "import needs a capture without system UI",
    );
}

#[test]
fn dry_run_writes_nothing() {
    let dir = import_project();
    let before = design_tree(dir.path());
    let (output, v) = run(
        dir.path(),
        &import_args(&["--dry-run", "--tokens", "infer"]),
    );
    assert_eq!(output.status.code(), Some(0), "{v}");
    let diff = v["data"]["diff"].as_str().unwrap();
    assert!(diff.contains("screens/welcome.json"), "{diff}");
    assert!(
        diff.contains("binary assets/images/imported/welcome/hero.png"),
        "{diff}"
    );
    assert_eq!(design_tree(dir.path()), before);
    assert!(!dir.path().join("design/.protodactyl/imports").exists());

    let (output, v) = run(dir.path(), &import_args(&["--tokens", "infer"]));
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_ne!(design_tree(dir.path()), before);
}

#[test]
fn expect_rev_mismatch_writes_nothing() {
    let dir = import_project();
    let before = design_tree(dir.path());
    let (output, v) = run(dir.path(), &import_args(&["--expect-rev", "deadbeef"]));
    assert_eq!(output.status.code(), Some(5), "{v}");
    assert_eq!(v["error"]["code"], "REV_CONFLICT");
    assert_eq!(design_tree(dir.path()), before);
}

#[test]
fn match_mode_warns_for_unmatched_values_and_low_confidence_containers() {
    let dir = copy_fixture("import");
    let mut capture = synthetic_capture(true);
    capture["elements"][0]["children"][4]["bounds"] = json!([24.0, 200.0, 364.0, 24.0]);
    let png = std::fs::read(dir.path().join("captures/welcome/capture.png")).unwrap();
    write_capture(&dir.path().join("captures/overlap"), &capture, Some(&png));
    let (output, v) = run(
        dir.path(),
        &[
            "import",
            "web",
            "welcome",
            "--capture",
            "captures/overlap",
            "--tokens",
            "match",
            "--json",
        ],
    );
    assert_eq!(output.status.code(), Some(0), "{v}");
    let warnings = v["warnings"].as_array().unwrap();
    let of =
        |code: &str| -> Vec<&Value> { warnings.iter().filter(|w| w["code"] == code).collect() };
    let unmatched = of("IMPORT_UNMATCHED_VALUE");
    assert!(!unmatched.is_empty(), "{warnings:?}");
    assert!(unmatched.iter().all(|w| w["severity"] == "warning"));
    assert!(
        unmatched
            .iter()
            .any(|w| w["message"].as_str().unwrap().contains("#FACC15")),
        "{unmatched:?}"
    );
    let low = of("IMPORT_LOW_CONFIDENCE");
    assert_eq!(
        low.len(),
        v["data"]["lowConfidence"].as_array().unwrap().len()
    );
    assert!(!low.is_empty(), "{warnings:?}");
    assert!(low.iter().all(|w| w["severity"] == "warning"));
    assert!(v["data"]["tokens"]["unmatched"].as_u64().unwrap() > 0);
    assert!(v["data"]["tokens"]["matched"].as_u64().unwrap() > 0);

    let none = run(
        dir.path(),
        &[
            "import",
            "web",
            "plain",
            "--capture",
            "captures/welcome",
            "--tokens",
            "none",
            "--json",
        ],
    );
    assert_eq!(none.0.status.code(), Some(0), "{}", none.1);
    let codes: Vec<&Value> = none.1["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|w| w["code"] == "IMPORT_UNMATCHED_VALUE")
        .collect();
    assert!(codes.is_empty(), "{codes:?}");
}

#[test]
fn unknown_device_and_mismatched_viewport_are_refused() {
    let dir = import_project();
    let (output, v) = run(dir.path(), &import_args(&["--device", "nope"]));
    assert_eq!(output.status.code(), Some(2), "{v}");
    assert_eq!(v["error"]["code"], "DEVICE_NOT_FOUND");
    let (output, v) = run(dir.path(), &import_args(&["--device", "acme-tablet"]));
    assert_eq!(output.status.code(), Some(1), "{v}");
    assert_eq!(v["error"]["code"], "USAGE");
}

#[test]
fn state_with_a_capture_imports_as_the_base_screen() {
    let dir = import_project();
    let mut capture = synthetic_capture(true);
    capture["state"] = json!("error");
    let png = std::fs::read(dir.path().join("captures/welcome/capture.png")).unwrap();
    write_capture(&dir.path().join("captures/err"), &capture, Some(&png));
    let (output, v) = run(
        dir.path(),
        &[
            "import",
            "web",
            "welcome",
            "--capture",
            "captures/err",
            "--state",
            "error",
            "--json",
        ],
    );
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert!(dir.path().join("design/screens/welcome.json").is_file());
    assert!(
        !dir.path()
            .join("design/screens/welcome@error.json")
            .exists()
    );
    let manifest = std::fs::read_to_string(dir.path().join("design/protodactyl.json")).unwrap();
    assert!(!manifest.contains("\"capture\""), "{manifest}");
    let (output, v) = run(
        dir.path(),
        &[
            "compare",
            "welcome",
            "--target",
            "web",
            "--capture",
            "captures/welcome",
            "--json",
        ],
    );
    assert_eq!(output.status.code(), Some(0), "{v}");
}

#[test]
fn state_that_differs_from_the_capture_state_is_refused() {
    let dir = import_project();
    let before = design_tree(dir.path());
    let (output, v) = run(
        dir.path(),
        &[
            "import",
            "web",
            "welcome",
            "--capture",
            "captures/welcome",
            "--state",
            "error",
            "--json",
        ],
    );
    assert_eq!(output.status.code(), Some(1), "{v}");
    assert_eq!(v["error"]["code"], "USAGE");
    assert_eq!(
        v["error"]["message"],
        "--state error does not match the capture's state default"
    );
    assert_eq!(design_tree(dir.path()), before);
}

#[test]
fn dry_run_has_no_report_and_a_failed_report_write_is_a_warning() {
    let dir = import_project();
    let (output, v) = run(dir.path(), &import_args(&["--dry-run"]));
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert!(v["data"]["report"].is_null(), "{v}");
    let plain = protodactyl(dir.path())
        .env("PROTODACTYL_NOW", NOW)
        .args(
            import_args(&["--dry-run"])
                .iter()
                .filter(|a| **a != "--json"),
        )
        .output()
        .unwrap();
    assert!(!String::from_utf8_lossy(&plain.stdout).contains("report:"));

    std::fs::create_dir_all(dir.path().join("design/.protodactyl")).unwrap();
    std::fs::write(dir.path().join("design/.protodactyl/imports"), "block").unwrap();
    let (output, v) = run(dir.path(), &import_args(&[]));
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert!(v["data"]["report"].is_null(), "{v}");
    assert!(dir.path().join("design/screens/welcome.json").is_file());
    let warning = v["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["code"] == "IMPORT_REPORT_FAILED")
        .unwrap_or_else(|| panic!("{v}"));
    assert_eq!(warning["severity"], "warning");
}

#[test]
fn reimporting_one_screen_leaves_a_prefix_sibling_alone() {
    let dir = import_project();
    for id in ["a", "a-b"] {
        let mut args = import_args(&[]);
        args[2] = id;
        let (output, v) = run(dir.path(), &args);
        assert_eq!(output.status.code(), Some(0), "{v}");
    }
    let sibling = dir
        .path()
        .join("design/assets/images/imported/a-b/hero.png");
    let sibling_before = std::fs::read(&sibling).unwrap();
    let mine = dir.path().join("design/assets/images/imported/a/hero.png");
    let mine_before = std::fs::read(&mine).unwrap();

    let mut image =
        decode_png(&std::fs::read(dir.path().join("captures/welcome/capture.png")).unwrap())
            .unwrap();
    let [x0, y0, w, h] = HERO_PX;
    for y in 0..h {
        for x in 0..w {
            let at = (((y0 + y) * image.width + x0 + x) * 4) as usize;
            image.rgba[at..at + 4].copy_from_slice(&[0, 128, 0, 255]);
        }
    }
    std::fs::write(
        dir.path().join("captures/welcome/capture.png"),
        encode_png(&image),
    )
    .unwrap();
    let mut args = import_args(&["--replace"]);
    args[2] = "a";
    let (output, v) = run(dir.path(), &args);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_ne!(std::fs::read(&mine).unwrap(), mine_before);
    assert_eq!(std::fs::read(&sibling).unwrap(), sibling_before);
}

#[test]
fn bad_capture_dirs_exit_4() {
    let dir = import_project();
    std::fs::create_dir_all(dir.path().join("captures/empty")).unwrap();
    for target in ["captures/missing", "captures/empty"] {
        let before = design_tree(dir.path());
        let (output, v) = run(
            dir.path(),
            &["import", "web", "welcome", "--capture", target, "--json"],
        );
        assert_eq!(output.status.code(), Some(4), "{target} {v}");
        assert_eq!(v["error"]["code"], "CAPTURE_FAILED");
        assert_eq!(design_tree(dir.path()), before);
    }
}

#[test]
fn web_without_a_url_is_usage() {
    let dir = import_project();
    let (output, v) = run(dir.path(), &["import", "web", "welcome", "--json"]);
    assert_eq!(output.status.code(), Some(1), "{v}");
    assert_eq!(v["error"]["code"], "USAGE");
    assert!(
        v["error"]["message"]
            .as_str()
            .unwrap()
            .contains("no page URL"),
        "{v}"
    );
}

#[test]
#[ignore]
fn import_web_from_url() {
    let dir = import_project();
    let page = "pages/welcome.html";
    let (output, v) = run(
        dir.path(),
        &[
            "import", "web", "welcome", "--url", page, "--tokens", "infer", "--json",
        ],
    );
    assert_eq!(output.status.code(), Some(0), "{v}");
    let manifest: Value =
        serde_json::from_slice(&std::fs::read(dir.path().join("design/protodactyl.json")).unwrap())
            .unwrap();
    assert_eq!(manifest["capture"]["web"]["welcome"], page);
    assert!(dir.path().join("design/screens/welcome.json").is_file());
    let (output, v) = run(
        dir.path(),
        &["compare", "welcome", "--target", "web", "--json"],
    );
    assert_ne!(output.status.code(), Some(4), "{v}");
}

fn plain_box(id: &str, bounds: [f64; 4], background: &str) -> Value {
    element(id, "div", "none", bounds, json!({"background": background}))
}

fn round_trip(elements: Vec<Value>) -> (Value, Value, tempfile::TempDir) {
    let dir = import_project();
    let mut capture = synthetic_capture(true);
    capture["elements"] = json!(elements);
    write_capture(
        &dir.path().join("captures/rt"),
        &capture,
        Some(&blank_png()),
    );
    let args = [
        "import",
        "web",
        "welcome",
        "--capture",
        "captures/rt",
        "--json",
    ];
    let (output, imported) = run(dir.path(), &args);
    assert_eq!(output.status.code(), Some(0), "{imported}");
    let png = encode_png(&render_at(dir.path(), "welcome").image);
    std::fs::write(dir.path().join("captures/rt/capture.png"), png).unwrap();
    let (output, compared) = run(
        dir.path(),
        &[
            "compare",
            "welcome",
            "--target",
            "web",
            "--json",
            "--capture",
            "captures/rt",
        ],
    );
    assert_eq!(output.status.code(), Some(0), "{compared}");
    (imported, compared, dir)
}

#[test]
fn a_tagged_page_plus_a_tagged_overlay_round_trips_clean() {
    let mut page = plain_box("page", [0.0, 0.0, 412.0, 915.0], "#FFFFFF");
    page["children"] = json!([with_text(
        element(
            "title",
            "h1",
            "heading",
            [24.0, 24.0, 172.578125, 32.0],
            text_style(24.0, 700, 32.0)
        ),
        "Welcome back"
    )]);
    let mut overlay = plain_box("overlay", [0.0, 0.0, 412.0, 915.0], "#E2E8F0");
    overlay["children"] = json!([plain_box("modal", [40.0, 300.0, 332.0, 200.0], "#2563EB")]);
    let (imported, compared, _dir) = round_trip(vec![page, overlay]);
    assert_eq!(compared["data"]["summary"]["errors"], 0, "{compared}");
    let _ = imported;
}

#[test]
fn a_small_element_tagged_root_becomes_root_2_and_round_trips_clean() {
    let header = plain_box("header", [0.0, 0.0, 412.0, 100.0], "#2563EB");
    let small = plain_box("root", [0.0, 200.0, 200.0, 100.0], "#FACC15");
    let (_, compared, dir) = round_trip(vec![header, small]);
    assert_eq!(compared["data"]["summary"]["errors"], 0, "{compared}");
    let screen: Value = serde_json::from_slice(
        &std::fs::read(dir.path().join("design/screens/welcome.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(screen["root"]["id"], "root");
    let ids: Vec<&str> = screen["root"]["children"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["id"].as_str().unwrap())
        .collect();
    assert!(ids.contains(&"root-2"), "{ids:?}");
}

fn dark_first_project() -> tempfile::TempDir {
    let dir = copy_fixture("import");
    let path = dir.path().join("design/tokens.json");
    let mut tokens: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    tokens["$modes"] = json!(["dark", "light"]);
    std::fs::write(&path, serde_json::to_vec_pretty(&tokens).unwrap()).unwrap();
    dir
}

fn compare_welcome(dir: &Path) -> (std::process::Output, Value) {
    run(
        dir,
        &[
            "compare",
            "welcome",
            "--target",
            "web",
            "--json",
            "--capture",
            "captures/welcome",
        ],
    )
}

fn screen_json(dir: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(dir.join("design/screens/welcome.json")).unwrap())
        .unwrap()
}

#[test]
fn import_default_token_mode_is_the_mode_render_uses() {
    let dir = dark_first_project();
    let (output, v) = run(dir.path(), &import_args(&[]));
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert!(screen_json(dir.path()).get("mode").is_none());
    let (output, v) = compare_welcome(dir.path());
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_eq!(v["data"]["summary"]["errors"], 0, "{v}");
}

#[test]
fn an_explicit_mode_is_written_to_the_screen_and_round_trips_clean() {
    let dir = dark_first_project();
    let (output, v) = run(dir.path(), &import_args(&["--mode", "light"]));
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert!(v["data"]["tokens"]["matched"].as_u64().unwrap() > 0);
    assert_eq!(screen_json(dir.path())["mode"], "light");
    let (output, v) = compare_welcome(dir.path());
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_eq!(v["data"]["summary"]["errors"], 0, "{v}");
}

#[test]
fn an_unknown_mode_is_refused() {
    let dir = dark_first_project();
    let before = design_tree(dir.path());
    let (output, v) = run(dir.path(), &import_args(&["--mode", "sepia"]));
    assert_eq!(output.status.code(), Some(2), "{v}");
    assert_eq!(v["error"]["code"], "INVALID_VALUE");
    assert_eq!(design_tree(dir.path()), before);
}

#[test]
fn reimporting_after_screen_rm_points_at_replace() {
    let dir = import_project();
    let (output, v) = run(dir.path(), &import_args(&[]));
    assert_eq!(output.status.code(), Some(0), "{v}");
    let (output, v) = run(dir.path(), &["screen", "rm", "welcome", "--json"]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    let asset = dir
        .path()
        .join("design/assets/images/imported/welcome/hero.png");
    let first = std::fs::read(&asset).unwrap();

    let mut image =
        decode_png(&std::fs::read(dir.path().join("captures/welcome/capture.png")).unwrap())
            .unwrap();
    let [x0, y0, w, h] = HERO_PX;
    for y in 0..h {
        for x in 0..w {
            let at = (((y0 + y) * image.width + x0 + x) * 4) as usize;
            image.rgba[at..at + 4].copy_from_slice(&[0, 128, 0, 255]);
        }
    }
    std::fs::write(
        dir.path().join("captures/welcome/capture.png"),
        encode_png(&image),
    )
    .unwrap();

    let before = design_tree(dir.path());
    let (output, v) = run(dir.path(), &import_args(&[]));
    assert_eq!(output.status.code(), Some(2), "{v}");
    assert_eq!(v["error"]["code"], "INVALID_VALUE");
    assert_eq!(
        v["error"]["hint"],
        "pass --replace to replace this screen's imported images"
    );
    assert_eq!(design_tree(dir.path()), before);

    let (output, v) = run(dir.path(), &import_args(&["--replace"]));
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_ne!(std::fs::read(&asset).unwrap(), first);
    assert!(dir.path().join("design/screens/welcome.json").is_file());
}

#[test]
fn import_expect_rev_is_always_the_project_rev() {
    let dir = import_project();
    let (_, shown) = run(dir.path(), &["screen", "show", "home", "--json"]);
    let screen_rev = shown["data"]["rev"].as_str().unwrap().to_string();
    let (_, validated) = run(dir.path(), &["validate", "--json"]);
    let project_rev = validated["data"]["projectRev"]
        .as_str()
        .unwrap()
        .to_string();
    assert_ne!(screen_rev, project_rev);
    let before = design_tree(dir.path());
    let base = |rev: &str| {
        vec![
            "import".to_string(),
            "web".into(),
            "home".into(),
            "--capture".into(),
            "captures/welcome".into(),
            "--replace".into(),
            "--expect-rev".into(),
            rev.to_string(),
            "--json".into(),
        ]
    };
    let stale = base(&screen_rev);
    let (output, v) = run(
        dir.path(),
        &stale.iter().map(String::as_str).collect::<Vec<_>>(),
    );
    assert_eq!(output.status.code(), Some(5), "{v}");
    assert_eq!(v["error"]["code"], "REV_CONFLICT");
    assert_eq!(design_tree(dir.path()), before);
    let fresh = base(&project_rev);
    let (output, v) = run(
        dir.path(),
        &fresh.iter().map(String::as_str).collect::<Vec<_>>(),
    );
    assert_eq!(output.status.code(), Some(0), "{v}");
}

#[test]
fn inferred_token_collisions_reach_the_report_files() {
    let dir = copy_fixture("import");
    let (output, v) = run(dir.path(), &import_args(&["--tokens", "infer"]));
    assert_eq!(output.status.code(), Some(0), "{v}");
    let report = dir.path().join(v["data"]["report"].as_str().unwrap());
    let json: Value =
        serde_json::from_slice(&std::fs::read(report.join("report.json")).unwrap()).unwrap();
    let collisions = json["tokens"]["collisions"].as_array().unwrap();
    assert!(!collisions.is_empty(), "{json}");
    for c in collisions {
        let wanted = c["wanted"].as_str().unwrap();
        assert_eq!(c["assigned"], format!("{wanted}-2"), "{c}");
    }
    let md = std::fs::read_to_string(report.join("report.md")).unwrap();
    assert!(md.contains("Collisions"), "{md}");
    assert!(md.contains(" became "), "{md}");
    assert_eq!(
        v["data"]["tokens"]["collisions"].as_u64().unwrap() as usize,
        collisions.len()
    );
}
