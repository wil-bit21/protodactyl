mod common;

use common::{copy_fixture, json_out, protodactyl};

fn read(d: &tempfile::TempDir, rel: &str) -> Vec<u8> {
    std::fs::read(d.path().join("design").join(rel)).unwrap()
}

#[test]
fn node_set_with_a_wrong_type_token_exits_2_with_message_hint_and_details() {
    let d = copy_fixture("basic");
    let before = read(&d, "screens/login.json");
    let o = protodactyl(d.path())
        .args(["node", "set", "login/title", "fill={space.md}", "--json"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2));
    let v = json_out(&o);
    assert_eq!(v["error"]["code"], "VALIDATION_FAILED");
    let found = &v["error"]["details"]["diagnostics"][0];
    assert_eq!(found["code"], "INVALID_VALUE");
    assert_eq!(found["at"], "title.fill");
    assert_eq!(
        found["message"],
        "fill of login/title is bound to {space.md}, a dimension token; fill takes a color token"
    );
    assert!(
        found["hint"]
            .as_str()
            .unwrap()
            .contains("protodactyl token list")
    );
    assert_eq!(
        found["details"],
        serde_json::json!({
            "node": "login/title", "field": "fill", "token": "space.md",
            "tokenType": "dimension", "expected": ["color"]
        })
    );
    assert!(
        v["error"]["hint"]
            .as_str()
            .unwrap()
            .contains("fill of login/title is bound to {space.md}")
    );
    assert_eq!(read(&d, "screens/login.json"), before);
}

#[test]
fn text_mode_prints_the_message_and_hint() {
    let d = copy_fixture("basic");
    let o = protodactyl(d.path())
        .args(["node", "set", "login/root", "layout.gap={color.primary}"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&o.stderr);
    assert!(
        stderr.contains("gap of login/root is bound to {color.primary}, a color token"),
        "{stderr}"
    );
    assert!(stderr.contains("protodactyl token list"), "{stderr}");
}

#[test]
fn every_wrong_type_from_the_defect_report_is_refused_and_the_right_ones_pass() {
    let wrong = [
        ("login/title", "fill={space.md}"),
        ("login/root", "layout.gap={color.primary}"),
        ("login/title", "style={color.primary}"),
        ("login/spacer", "radius={type.body}"),
    ];
    for (node, assignment) in wrong {
        let d = copy_fixture("basic");
        let o = protodactyl(d.path())
            .args(["node", "set", node, assignment, "--json"])
            .output()
            .unwrap();
        assert_eq!(o.status.code(), Some(2), "{assignment}");
    }
    let right = [
        ("login/title", "fill={color.primary}"),
        ("login/root", "layout.gap={space.lg}"),
        ("login/title", "style={type.body}"),
        ("login/spacer", "radius={radius.md}"),
    ];
    for (node, assignment) in right {
        let d = copy_fixture("basic");
        protodactyl(d.path())
            .args(["node", "set", node, assignment, "--json"])
            .assert()
            .code(0);
        protodactyl(d.path())
            .args(["render", "login", "--scale", "1"])
            .assert()
            .code(0);
    }
}

#[test]
fn a_number_token_binds_to_a_dimension_field_and_renders() {
    let d = copy_fixture("basic");
    protodactyl(d.path())
        .args(["token", "set", "num.half", "4", "--type", "number"])
        .assert()
        .code(0);
    protodactyl(d.path())
        .args(["node", "set", "login/root", "layout.gap={num.half}"])
        .assert()
        .code(0);
    protodactyl(d.path()).args(["validate"]).assert().code(0);
    protodactyl(d.path())
        .args(["render", "login", "--scale", "1"])
        .assert()
        .code(0);
}
