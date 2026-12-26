mod common;

use std::path::Path;

use common::{copy_fixture, json_out, protodactyl};
use serde_json::{Value, json};

const NOW: &str = "2026-12-22T10:20:30.987+02:00";

fn element(id: &str, bounds: [f64; 4], text: Option<&str>) -> Value {
    json!({
        "id": id,
        "nativeType": "div",
        "role": "none",
        "bounds": bounds,
        "text": text,
        "styleSource": "none",
        "children": []
    })
}

fn capture_laid_out_at(top: f64, bottom: f64, safe_area: Option<Value>) -> Value {
    let header_h = top + 44.0;
    let tabs_h = bottom + 65.0;
    let feed_y = header_h;
    let feed_h = 852.0 - header_h - tabs_h;
    let tabs_y = 852.0 - tabs_h;
    let mut elements = vec![
        element("root", [0.0, 0.0, 393.0, 852.0], None),
        element("header", [0.0, 0.0, 393.0, header_h], None),
        element(
            "title",
            [16.0, top + 8.0, 361.0, 28.0],
            Some("Popular near you"),
        ),
        element("feed", [0.0, feed_y, 393.0, feed_h], None),
    ];
    for n in 0..8 {
        let y = feed_y + 16.0 + 132.0 * f64::from(n);
        if y < feed_y + feed_h {
            elements.push(element(
                &format!("card-{}", n + 1),
                [16.0, y, 361.0, 120.0],
                None,
            ));
        }
    }
    elements.push(element("tabs", [0.0, tabs_y, 393.0, tabs_h], None));
    elements.push(element("tab-row", [0.0, tabs_y + 8.0, 393.0, 49.0], None));
    let mut viewport = json!({"width": 393.0, "height": 852.0, "density": 1.0});
    if let Some(value) = safe_area {
        viewport["safeArea"] = value;
    }
    json!({
        "schema": "protodactyl.capture/1",
        "source": "web",
        "screen": "m10-scroll",
        "state": "default",
        "device": "iphone-15",
        "viewport": viewport,
        "systemUi": "excluded",
        "elements": elements
    })
}

fn compare_capture(dir: &Path, name: &str, capture: &Value) -> (std::process::Output, Value) {
    let folder = dir.join("captures").join(name);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        folder.join("capture.json"),
        serde_json::to_vec(capture).unwrap(),
    )
    .unwrap();
    let output = protodactyl(dir)
        .env("PROTODACTYL_NOW", NOW)
        .args([
            "compare",
            "--json",
            "m10-scroll",
            "--target",
            "web",
            "--capture",
            &format!("captures/{name}"),
        ])
        .output()
        .unwrap();
    let value = json_out(&output);
    (output, value)
}

#[test]
fn capture_safe_area_reaches_the_layout_and_is_noted() {
    let d = copy_fixture("render");
    let at_47 = capture_laid_out_at(47.0, 34.0, Some(json!([47, 0, 34, 0])));
    let (output, v) = compare_capture(d.path(), "s47", &at_47);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_eq!(v["data"]["summary"]["errors"], 0, "{v}");
    assert_eq!(v["data"]["summary"]["warnings"], 0, "{v}");
    let notes = v["data"]["notes"].to_string();
    assert!(
        notes
            .contains("insets taken from the capture: [47,0,34,0]; device profile has [59,0,34,0]"),
        "{notes}"
    );

    let mut at_59 = at_47.clone();
    at_59["viewport"]["safeArea"] = json!([59, 0, 34, 0]);
    let (output, v) = compare_capture(d.path(), "s59", &at_59);
    assert_eq!(output.status.code(), Some(3), "{v}");
    assert!(v["data"]["summary"]["errors"].as_u64().unwrap() > 0, "{v}");
}

#[test]
fn capture_without_safe_area_resolves_the_mockup_at_zero_insets() {
    let d = copy_fixture("render");
    let zero = capture_laid_out_at(0.0, 0.0, None);
    let (output, v) = compare_capture(d.path(), "zero", &zero);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_eq!(v["data"]["summary"]["errors"], 0, "{v}");
    let notes = v["data"]["notes"].to_string();
    assert!(!notes.contains("insets taken"), "{v}");
    assert!(
        notes.contains(
            "mockup was resolved with zero insets because the capture carries no `safeArea`"
        ),
        "{notes}"
    );
}

#[test]
fn the_zero_inset_note_needs_a_safe_area_screen_and_a_capture_without_the_field() {
    let d = common::copy_fixture("compare");
    let output = protodactyl(d.path())
        .env("PROTODACTYL_NOW", NOW)
        .args([
            "compare",
            "--json",
            "login",
            "--target",
            "web",
            "--capture",
            "captures/clean",
        ])
        .output()
        .unwrap();
    let v = json_out(&output);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert!(
        !v["data"]["notes"].to_string().contains("zero insets"),
        "{v}"
    );

    let d = copy_fixture("render");
    let with_field = capture_laid_out_at(47.0, 34.0, Some(json!([47, 0, 34, 0])));
    let (_, v) = compare_capture(d.path(), "with", &with_field);
    assert!(
        !v["data"]["notes"].to_string().contains("zero insets"),
        "{v}"
    );
}

#[test]
fn invalid_capture_safe_area_is_rejected_naming_the_field_and_value() {
    let d = copy_fixture("render");
    for (name, value, shown) in [
        ("neg", json!([-20, 0, 0, 0]), "-20"),
        ("big", json!([900, 0, 0, 0]), "900"),
        ("wide", json!([0, 0, 0, 400]), "400"),
        ("sum", json!([500, 0, 500, 0]), "1000"),
        ("across", json!([0, 200, 0, 200]), "400"),
    ] {
        let capture = capture_laid_out_at(0.0, 0.0, Some(value));
        let (output, v) = compare_capture(d.path(), name, &capture);
        assert_eq!(output.status.code(), Some(4), "{name}: {v}");
        let message = v["error"]["message"].as_str().unwrap();
        assert!(
            message.contains("safeArea") && message.contains(shown),
            "{message}"
        );
    }
}
