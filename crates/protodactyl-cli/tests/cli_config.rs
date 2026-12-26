mod common;

use common::{copy_fixture, json_out, protodactyl};

fn manifest(d: &tempfile::TempDir) -> serde_json::Value {
    let bytes = std::fs::read(d.path().join("design/protodactyl.json")).unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[test]
fn config_set_writes_capture_urls() {
    let d = copy_fixture("basic");
    protodactyl(d.path())
        .args([
            "config",
            "set",
            "capture.web.login=examples/web/index.html",
            "capture.rn.routes.login=/login",
            "--json",
        ])
        .assert()
        .code(0);
    let m = manifest(&d);
    assert_eq!(m["capture"]["web"]["login"], "examples/web/index.html");
    assert_eq!(m["capture"]["rn"]["routes"]["login"], "/login");
}

#[test]
fn config_set_dry_run_writes_nothing() {
    let d = copy_fixture("basic");
    let before = std::fs::read(d.path().join("design/protodactyl.json")).unwrap();
    let out = protodactyl(d.path())
        .args([
            "config",
            "set",
            "capture.web.login=a.html",
            "--dry-run",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert!(
        json_out(&out)["data"]["diff"]
            .as_str()
            .unwrap()
            .contains("capture")
    );
    assert_eq!(
        std::fs::read(d.path().join("design/protodactyl.json")).unwrap(),
        before
    );
}

#[test]
fn config_set_rejects_schema_and_stale_rev() {
    let d = copy_fixture("basic");
    let out = protodactyl(d.path())
        .args(["config", "set", "schema=protodactyl/2", "--json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(json_out(&out)["error"]["code"], "INVALID_VALUE");
    let out = protodactyl(d.path())
        .args([
            "config",
            "set",
            "capture.web.a=b",
            "--expect-rev",
            "deadbeef",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(5));
}

#[test]
fn schema_capture_prints_the_contract() {
    let d = copy_fixture("basic");
    let out = protodactyl(d.path())
        .args(["schema", "capture", "--json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let schema = json_out(&out)["data"].clone();
    assert!(schema["properties"]["elements"].is_object());
    let all = json_out(
        &protodactyl(d.path())
            .args(["schema", "--json"])
            .output()
            .unwrap(),
    );
    assert!(all["data"]["capture"].is_object());
}

#[test]
fn schema_capture_matches_react_native_adapter_fixture() {
    let d = copy_fixture("basic");
    let out = protodactyl(d.path())
        .args(["schema", "capture", "--json"])
        .output()
        .unwrap();
    let live = json_out(&out)["data"].clone();
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../adapters/react-native/tests/fixtures/capture.schema.json");
    let fixture: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(
        live, fixture,
        "adapter fixture is stale: run `cargo run -q -p protodactyl-cli --locked -- schema capture > adapters/react-native/tests/fixtures/capture.schema.json`"
    );
}
