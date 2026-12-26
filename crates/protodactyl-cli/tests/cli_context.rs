mod common;

use common::{copy_fixture, json_out, protodactyl};
use std::path::Path;

fn set_targets(dir: &Path, targets: &[&str]) {
    let path = dir.join("design/protodactyl.json");
    let mut doc: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    doc["targets"] = serde_json::json!(targets);
    std::fs::write(&path, serde_json::to_vec_pretty(&doc).unwrap()).unwrap();
}

#[test]
fn context_md_and_json() {
    let d = copy_fixture("basic");
    let o = protodactyl(d.path())
        .args(["context", "login", "--target", "flutter"])
        .output()
        .unwrap();
    assert!(
        String::from_utf8(o.stdout)
            .unwrap()
            .starts_with("# Log in (login)")
    );
    let v = json_out(
        &protodactyl(d.path())
            .args([
                "context", "login", "--target", "rn", "--format", "json", "--json",
            ])
            .output()
            .unwrap(),
    );
    assert_eq!(v["data"]["tagging"]["pattern"], "testID=\"<id>\"");
    assert_eq!(
        v["data"]["header"]["render"],
        ".protodactyl/renders/login.png"
    );
    assert!(
        d.path()
            .join("design/.protodactyl/renders/login.png")
            .exists()
    );
}

#[test]
fn target_defaults_and_errors() {
    let d = copy_fixture("basic");
    set_targets(d.path(), &[]);
    let none = json_out(
        &protodactyl(d.path())
            .args(["context", "login", "--json"])
            .output()
            .unwrap(),
    );
    assert_eq!(none["error"]["code"], "USAGE");
    set_targets(d.path(), &["flutter"]);
    let v = json_out(
        &protodactyl(d.path())
            .args(["context", "login", "--json"])
            .output()
            .unwrap(),
    );
    assert!(
        v["data"]["markdown"]
            .as_str()
            .unwrap()
            .contains("ValueKey('<id>')")
    );
    let bad = json_out(
        &protodactyl(d.path())
            .args(["context", "login", "--target", "swift", "--json"])
            .output()
            .unwrap(),
    );
    assert_eq!(bad["error"]["code"], "USAGE");
}

#[test]
fn token_export_writes_outside_design_only() {
    let d = copy_fixture("basic");
    protodactyl(d.path())
        .args([
            "token",
            "export",
            "--target",
            "web",
            "--out",
            "src/tokens.css",
            "--json",
        ])
        .assert()
        .code(0);
    assert!(
        std::fs::read_to_string(d.path().join("src/tokens.css"))
            .unwrap()
            .contains("--color-primary: #2563EB;")
    );
    let v = json_out(
        &protodactyl(d.path())
            .args([
                "token",
                "export",
                "--target",
                "web",
                "--out",
                "design/x.css",
                "--json",
            ])
            .output()
            .unwrap(),
    );
    assert_eq!(v["error"]["code"], "USAGE");
    assert!(!d.path().join("design/x.css").exists());
}

#[test]
fn token_export_dry_run_and_all_and_component() {
    let d = copy_fixture("basic");
    let v = json_out(
        &protodactyl(d.path())
            .args([
                "token",
                "export",
                "--target",
                "web",
                "--out",
                "t.css",
                "--dry-run",
                "--json",
            ])
            .output()
            .unwrap(),
    );
    assert!(
        v["data"]["content"]
            .as_str()
            .unwrap()
            .contains("--color-primary")
    );
    assert!(!d.path().join("t.css").exists());
    let all = json_out(
        &protodactyl(d.path())
            .args([
                "context", "--all", "--target", "web", "--format", "json", "--json",
            ])
            .output()
            .unwrap(),
    );
    assert!(!all["data"].as_array().unwrap().is_empty());
    let comp_list = json_out(
        &protodactyl(d.path())
            .args(["component", "list", "--json"])
            .output()
            .unwrap(),
    );
    if let Some(id) = comp_list["data"]
        .as_array()
        .and_then(|a| a.first())
        .and_then(|c| c["id"].as_str())
    {
        let c = json_out(
            &protodactyl(d.path())
                .args([
                    "context",
                    "--component",
                    id,
                    "--target",
                    "web",
                    "--format",
                    "json",
                    "--json",
                ])
                .output()
                .unwrap(),
        );
        assert!(c["data"]["header"]["render"].is_null());
    }
}

fn edit_tokens(dir: &Path, edit: impl FnOnce(&mut serde_json::Value)) {
    let path = dir.join("design/tokens.json");
    let mut doc: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    edit(&mut doc);
    std::fs::write(&path, serde_json::to_vec_pretty(&doc).unwrap()).unwrap();
}

fn export_attempt(dir: &Path, out: &str) -> serde_json::Value {
    json_out(
        &protodactyl(dir)
            .args(["token", "export", "--target", "web", "--out", out, "--json"])
            .output()
            .unwrap(),
    )
}

#[test]
fn token_export_guard_rejects_parent_hops_through_missing_directories() {
    let d = copy_fixture("basic");
    let v = export_attempt(d.path(), "missing/../ok.css");
    assert_eq!(v["error"]["code"], "USAGE");
    assert!(!d.path().join("ok.css").exists());
}

#[test]
fn token_export_guard_rejects_design_reached_from_a_subdirectory() {
    let d = copy_fixture("basic");
    std::fs::create_dir_all(d.path().join("sub")).unwrap();
    let v = export_attempt(&d.path().join("sub"), "../design/x.css");
    assert_eq!(v["error"]["code"], "USAGE");
    assert!(!d.path().join("design/x.css").exists());
    #[cfg(windows)]
    {
        let v = export_attempt(&d.path().join("sub"), "../DESIGN/x.css");
        assert_eq!(v["error"]["code"], "USAGE");
    }
    let ok = export_attempt(&d.path().join("sub"), "../out/x.css");
    assert_eq!(ok["ok"], true, "{ok}");
    assert!(d.path().join("out/x.css").exists());
}

#[test]
fn token_export_warns_when_first_mode_targets_lose_mode_values() {
    let d = copy_fixture("basic");
    edit_tokens(d.path(), |doc| {
        doc["space"]["lg"]["$value"] = serde_json::json!({"light": 24, "dark": 32});
    });
    for (target, expected) in [("flutter", 1), ("compose", 1), ("rn", 1), ("web", 0)] {
        let v = json_out(
            &protodactyl(d.path())
                .args([
                    "token",
                    "export",
                    "--target",
                    target,
                    "--out",
                    "t.out",
                    "--dry-run",
                    "--json",
                ])
                .output()
                .unwrap(),
        );
        let warnings = v["warnings"].as_array().unwrap();
        assert_eq!(warnings.len(), expected, "{target}: {v}");
        if expected == 1 {
            assert_eq!(warnings[0]["severity"], "warning");
            assert_eq!(warnings[0]["at"], "space.lg");
            assert!(
                warnings[0]["message"]
                    .as_str()
                    .unwrap()
                    .contains("first mode")
            );
        }
    }
}

#[test]
fn validate_reports_identifier_collisions_and_export_fails() {
    let d = copy_fixture("basic");
    edit_tokens(d.path(), |doc| {
        let value = serde_json::json!({"light": "#111111", "dark": "#222222"});
        doc["color"]["brand"] = serde_json::json!({"primary": {"$type": "color", "$value": value}});
        doc["color"]["brand-primary"] = serde_json::json!({"$type": "color", "$value": value});
    });
    let v = json_out(
        &protodactyl(d.path())
            .args(["validate", "--json"])
            .output()
            .unwrap(),
    );
    assert_eq!(v["error"]["code"], "VALIDATION_FAILED", "{v}");
    let diagnostics = v["error"]["details"]["diagnostics"].as_array().unwrap();
    let hit = diagnostics
        .iter()
        .find(|d| d["code"] == "TOKEN_NAME_COLLISION")
        .unwrap_or_else(|| panic!("{v}"));
    assert_eq!(hit["severity"], "error");
    let message = hit["message"].as_str().unwrap();
    assert!(message.contains("color.brand.primary"), "{message}");
    assert!(message.contains("color.brand-primary"), "{message}");
    assert!(message.contains("brandPrimary"), "{message}");
    let e = export_attempt(d.path(), "t.css");
    assert_eq!(e["error"]["code"], "INVALID_VALUE");
    assert!(!d.path().join("t.css").exists());
}
