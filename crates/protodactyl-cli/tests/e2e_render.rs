mod common;

use std::collections::BTreeSet;

use common::{fixture_path, json_out, protodactyl};

const PIXEL_8_WIDTH: f64 = 412.0;
const PIXEL_8_HEIGHT: f64 = 915.0;
const PIXEL_8_DENSITY: f64 = 2.625;
const BEZEL: f64 = 16.0;

fn png_size(bytes: &[u8]) -> (u32, u32) {
    assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
    let width = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
    let height = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
    (width, height)
}

fn collect_ids(value: &serde_json::Value, out: &mut BTreeSet<String>) {
    match value {
        serde_json::Value::Object(map) => {
            if let Some(serde_json::Value::String(id)) = map.get("id") {
                out.insert(id.clone());
            }
            map.values().for_each(|v| collect_ids(v, out));
        }
        serde_json::Value::Array(items) => items.iter().for_each(|v| collect_ids(v, out)),
        _ => {}
    }
}

#[test]
fn agent_renders_what_it_authored() {
    let d = tempfile::tempdir().unwrap();
    protodactyl(d.path())
        .args(["init", "--name", "Acme Mobile", "--json"])
        .assert()
        .code(0);
    let ops = std::fs::read_to_string(fixture_path("login-e2e/ops.json")).unwrap();
    protodactyl(d.path())
        .args(["apply", "-", "--json"])
        .write_stdin(ops)
        .assert()
        .code(0);

    let rendered = protodactyl(d.path())
        .args([
            "render",
            "login@error",
            "--mode",
            "dark",
            "--frame",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(rendered.status.code(), Some(0));

    let scale = PIXEL_8_DENSITY;
    let inner_w = (PIXEL_8_WIDTH * scale).round() as u32;
    let inner_h = (PIXEL_8_HEIGHT * scale).round() as u32;
    let bezel = (BEZEL * scale).round() as u32;
    let expected = (inner_w + bezel * 2, inner_h + bezel * 2);

    let png = std::fs::read(
        d.path()
            .join("design/.protodactyl/renders/login@error.dark.png"),
    )
    .unwrap();
    assert_eq!(png_size(&png), expected);

    let inspect = protodactyl(d.path())
        .args(["inspect", "login", "--json"])
        .output()
        .unwrap();
    assert_eq!(inspect.status.code(), Some(0));
    let inspected = json_out(&inspect);
    let mut ids = BTreeSet::new();
    collect_ids(&inspected, &mut ids);
    for id in ["title", "email", "password", "spacer", "submit"] {
        assert!(ids.contains(id), "inspect output is missing node id {id}");
    }
}
