mod common;

use std::path::Path;

use common::{copy_fixture, json_out, protodactyl};

#[test]
fn init_creates_a_valid_project() {
    let d = tempfile::tempdir().unwrap();
    let o = protodactyl(d.path())
        .args(["init", "--json", "--target", "rn"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0));
    assert_eq!(json_out(&o)["ok"], true);
    assert!(d.path().join("design/tokens.json").exists());
    assert_eq!(
        std::fs::read_to_string(d.path().join("design/.gitignore")).unwrap(),
        ".protodactyl/\n"
    );
    protodactyl(d.path())
        .args(["validate", "--json"])
        .assert()
        .code(0);
    let again = protodactyl(d.path())
        .args(["init", "--json"])
        .output()
        .unwrap();
    assert_eq!(again.status.code(), Some(1));
    assert_eq!(json_out(&again)["error"]["code"], "PROJECT_EXISTS");
}

#[test]
fn init_writes_the_documented_layout() {
    let d = tempfile::tempdir().unwrap();
    protodactyl(d.path())
        .args([
            "init",
            "--target",
            "rn,web",
            "--target",
            "flutter",
            "--device",
            "iphone-15",
            "--name",
            "Demo",
        ])
        .assert()
        .code(0);
    let manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(d.path().join("design/protodactyl.json")).unwrap())
            .unwrap();
    assert_eq!(manifest["name"], "Demo");
    assert_eq!(manifest["defaultDevice"], "iphone-15");
    assert_eq!(
        manifest["targets"],
        serde_json::json!(["rn", "web", "flutter"])
    );
    for dir in [
        "screens",
        "components",
        "assets/fonts",
        "assets/icons",
        "assets/images",
    ] {
        let keep = d.path().join("design").join(dir).join(".gitkeep");
        assert_eq!(std::fs::read(keep).unwrap().len(), 0);
    }
    let flows = std::fs::read_to_string(d.path().join("design/flows.json")).unwrap();
    assert!(flows.ends_with("}\n"));
    assert!(flows.contains("\"links\": []"));
}

#[test]
fn init_name_defaults_to_folder_and_project_flag_targets_that_folder() {
    let parent = tempfile::tempdir().unwrap();
    let target = parent.path().join("acme-app");
    std::fs::create_dir_all(&target).unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    protodactyl(elsewhere.path())
        .args(["init", "--json", "--project"])
        .arg(&target)
        .assert()
        .code(0);
    let manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(target.join("design/protodactyl.json")).unwrap())
            .unwrap();
    assert_eq!(manifest["name"], "acme-app");
    assert_eq!(manifest["defaultDevice"], "pixel-8");
    assert!(!elsewhere.path().join("design").exists());
}

#[test]
fn init_does_not_search_upward() {
    let d = copy_fixture("basic");
    let sub = d.path().join("nested");
    std::fs::create_dir_all(&sub).unwrap();
    protodactyl(&sub).args(["init", "--json"]).assert().code(0);
    assert!(sub.join("design/protodactyl.json").exists());
}

#[test]
fn init_rejects_unknown_device_and_target() {
    let d = tempfile::tempdir().unwrap();
    let o = protodactyl(d.path())
        .args(["init", "--json", "--device", "nokia"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2));
    assert_eq!(json_out(&o)["error"]["code"], "DEVICE_NOT_FOUND");
    assert!(!d.path().join("design").exists());
    let o = protodactyl(d.path())
        .args(["init", "--json", "--target", "swift"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(json_out(&o)["error"]["code"], "USAGE");
}

#[test]
fn init_dry_run_writes_nothing() {
    let d = tempfile::tempdir().unwrap();
    let o = protodactyl(d.path())
        .args(["init", "--json", "--dry-run"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0));
    let data = &json_out(&o)["data"];
    assert!(data["diff"].as_str().unwrap().contains("protodactyl.json"));
    assert!(data.get("dryRun").is_none());
    assert!(!d.path().join("design").exists());
}

#[test]
fn success_envelope_always_has_warnings() {
    let d = copy_fixture("basic");
    let o = protodactyl(d.path())
        .args(["validate", "--json"])
        .output()
        .unwrap();
    let v = json_out(&o);
    assert_eq!(v["ok"], true);
    assert!(v["warnings"].is_array());
    assert!(v["data"]["diagnostics"].is_array());
    let text = String::from_utf8(o.stdout).unwrap();
    assert_eq!(text.lines().count(), 1);
    assert!(text.ends_with('\n'));
}

#[test]
fn outside_a_project() {
    let d = tempfile::tempdir().unwrap();
    let o = protodactyl(d.path())
        .args(["validate", "--json"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1));
    let v = json_out(&o);
    assert_eq!(v["error"]["code"], "NO_PROJECT");
    assert!(
        v["error"]["hint"]
            .as_str()
            .unwrap()
            .contains("protodactyl init")
    );
    assert!(v["error"].get("details").is_none());
}

#[test]
fn outside_a_project_human_mode_writes_stderr() {
    let d = tempfile::tempdir().unwrap();
    let o = protodactyl(d.path()).arg("validate").output().unwrap();
    assert_eq!(o.status.code(), Some(1));
    assert!(o.stdout.is_empty());
    let err = String::from_utf8(o.stderr).unwrap();
    assert!(err.starts_with("error: "));
    assert!(err.contains("hint: "));
}

#[test]
fn validate_from_subdirectory_and_with_project_flag() {
    let d = copy_fixture("basic");
    let sub = d.path().join("lib/screens");
    std::fs::create_dir_all(&sub).unwrap();
    protodactyl(&sub)
        .args(["validate", "--json"])
        .assert()
        .code(0);
    let elsewhere = tempfile::tempdir().unwrap();
    protodactyl(elsewhere.path())
        .args(["validate", "--json", "--project"])
        .arg(d.path())
        .assert()
        .code(0);
}

fn break_flows(d: &Path) {
    let f = d.join("design/flows.json");
    let s = std::fs::read_to_string(&f)
        .unwrap()
        .replace("\"to\": \"home\"", "\"to\": \"nowhere\"");
    std::fs::write(&f, s).unwrap();
}

#[test]
fn validate_reports_errors_with_exit_2() {
    let d = copy_fixture("basic");
    break_flows(d.path());
    let o = protodactyl(d.path())
        .args(["validate", "--json"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2));
    assert_eq!(
        json_out(&o)["error"]["details"]["diagnostics"][0]["code"],
        "UNKNOWN_FLOW_TARGET"
    );
    assert_eq!(json_out(&o)["error"]["code"], "VALIDATION_FAILED");
}

#[test]
fn validate_human_mode_prints_lines_and_summary() {
    let d = copy_fixture("basic");
    break_flows(d.path());
    let o = protodactyl(d.path()).arg("validate").output().unwrap();
    assert_eq!(o.status.code(), Some(2));
    let out = String::from_utf8(o.stdout).unwrap();
    let first = out.lines().next().unwrap();
    assert!(first.starts_with("error UNKNOWN_FLOW_TARGET flows.json "));
    assert!(first.contains(": "));
    assert!(out.lines().last().unwrap().contains("1 error(s)"));
}

#[test]
fn schema_prints_json() {
    let d = tempfile::tempdir().unwrap();
    let o = protodactyl(d.path())
        .args(["schema", "screen"])
        .output()
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert!(v["properties"]["root"].is_object());
}

#[test]
fn schema_json_wraps_in_envelope_and_all_kinds_is_keyed() {
    let d = tempfile::tempdir().unwrap();
    let o = protodactyl(d.path())
        .args(["schema", "--json"])
        .output()
        .unwrap();
    let v = json_out(&o);
    assert_eq!(v["ok"], true);
    for kind in ["manifest", "tokens", "screen", "component", "flows"] {
        assert!(v["data"][kind].is_object());
    }
    let o = protodactyl(d.path())
        .args(["schema", "bogus", "--json"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(json_out(&o)["error"]["code"], "USAGE");
}

#[test]
fn usage_error_is_exit_1_with_json_envelope() {
    let d = tempfile::tempdir().unwrap();
    let o = protodactyl(d.path())
        .args(["frobnicate", "--json"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(json_out(&o)["error"]["code"], "USAGE");
    let o = protodactyl(d.path()).arg("frobnicate").output().unwrap();
    assert_eq!(o.status.code(), Some(1));
    assert!(o.stdout.is_empty());
    assert!(!o.stderr.is_empty());
}

#[test]
fn help_and_version_exit_0_on_stdout() {
    let d = tempfile::tempdir().unwrap();
    for flag in ["--help", "--version"] {
        let o = protodactyl(d.path()).arg(flag).output().unwrap();
        assert_eq!(o.status.code(), Some(0));
        assert!(!o.stdout.is_empty());
    }
}

#[test]
fn json_flag_after_double_dash_is_not_scanned() {
    let d = tempfile::tempdir().unwrap();
    let o = protodactyl(d.path())
        .args(["frobnicate", "--", "--json"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1));
    assert!(o.stdout.is_empty());
    assert!(!o.stderr.is_empty());
    let o = protodactyl(d.path())
        .args(["init", "--json", "--", "extra"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(json_out(&o)["error"]["code"], "USAGE");
}

#[test]
fn json_inside_a_value_is_not_the_flag() {
    let d = tempfile::tempdir().unwrap();
    let o = protodactyl(d.path())
        .args(["init", "--name=--json", "--target", "swift"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1));
    assert!(o.stdout.is_empty());
}

#[test]
fn human_usage_error_exit_code_is_usage() {
    let d = tempfile::tempdir().unwrap();
    let o = protodactyl(d.path())
        .args(["init", "--target", "swift"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1));
    assert!(String::from_utf8(o.stderr).unwrap().contains("swift"));
}

#[test]
fn failed_init_leaves_no_design_dir() {
    let d = tempfile::tempdir().unwrap();
    let o = protodactyl(d.path())
        .args(["init", "--json", "--expect-rev", "bogus"])
        .output()
        .unwrap();
    assert_ne!(o.status.code(), Some(0));
    assert!(!d.path().join("design").exists());
}
