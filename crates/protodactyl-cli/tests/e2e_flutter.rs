mod common;

use std::path::Path;

use common::{copy_dir, protodactyl};

fn example() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/flutter")
}

#[test]
fn flutter_example_tokens_dart_is_current() {
    let dir = tempfile::tempdir().unwrap();
    copy_dir(&example().join("design"), &dir.path().join("design"));
    let out = dir.path().join("regenerated.dart");
    protodactyl(dir.path())
        .args(["token", "export", "--target", "flutter", "--out"])
        .arg(&out)
        .assert()
        .code(0);
    assert_eq!(
        std::fs::read_to_string(out).unwrap(),
        std::fs::read_to_string(example().join("lib/theme/protodactyl_tokens.dart")).unwrap()
    );
}

#[test]
fn flutter_example_pins_the_sdk_and_declares_inter() {
    let pubspec = std::fs::read_to_string(example().join("pubspec.yaml")).unwrap();
    let adapter =
        std::fs::read_to_string(example().join("../../adapters/flutter/pubspec.yaml")).unwrap();
    for text in [&pubspec, &adapter] {
        assert!(text.contains("sdk: ^3.14.3"), "{text}");
        assert!(text.contains("flutter: 3.50.3"), "{text}");
    }
    assert!(pubspec.contains("family: Inter"));
    assert!(pubspec.contains("uses-material-design: true"));
    assert!(pubspec.contains("material_ui"));
    for weight in ["Regular", "Medium", "SemiBold", "Bold"] {
        let font = format!("assets/fonts/Inter-{weight}.ttf");
        assert!(pubspec.contains(&font), "{font}");
        assert!(example().join(&font).is_file(), "{font}");
    }
}

fn run_check(mode: &str, json: &str) -> Option<bool> {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("report.json");
    std::fs::write(&file, json).unwrap();
    let status = std::process::Command::new("node")
        .arg(example().join("e2e/check.mjs"))
        .arg(mode)
        .arg(&file)
        .stderr(std::process::Stdio::null())
        .status()
        .ok()?;
    Some(status.success())
}

#[test]
fn flutter_bug_check_pins_a_single_submit_size_error() {
    let finding = |node: &str, delta: i32, expected: i32, actual: i32, verb: &str| {
        format!(
            r#"{{"kind":"size","node":"{node}","severity":"error","delta":{{"h":{delta},"w":0}},"expected":{{"h":{expected},"w":364}},"actual":{{"h":{actual},"w":364}},"hint":"{verb} height of `{node}` by 4"}}"#
        )
    };
    let submit = finding("submit", -4, 48, 44, "increase");
    let spacer = finding("spacer", 4, 499, 503, "decrease");
    let one = format!(r#"{{"data":{{"findings":[{submit}],"summary":{{"errors":1}}}}}}"#);
    let two = format!(r#"{{"data":{{"findings":[{spacer},{submit}],"summary":{{"errors":2}}}}}}"#);
    let wrong = format!(
        r#"{{"data":{{"findings":[{}],"summary":{{"errors":1}}}}}}"#,
        finding("submit", -4, 48, 44, "increase").replace("\"submit\"", "\"title\"")
    );
    let Some(accepted) = run_check("bug", &one) else {
        assert!(
            std::env::var_os("CI").is_none(),
            "node is required to run examples/flutter/e2e/check.mjs in CI"
        );
        eprintln!(
            "SKIPPED flutter_bug_check_pins_a_single_submit_size_error: node is not installed"
        );
        return;
    };
    assert!(accepted);
    assert_eq!(run_check("bug", &two), Some(false));
    assert_eq!(run_check("bug", &wrong), Some(false));
}

#[test]
fn flutter_clean_check_rejects_a_failing_report() {
    let report = |errors: u32| {
        format!(
            r#"{{"data":{{"reports":[{{"status":"ok","summary":{{"pass":{},"errors":{errors},"warnings":0,"missing":0}}}},{{"status":"ok","summary":{{"pass":true,"errors":0,"warnings":0,"missing":0}}}},{{"status":"ok","summary":{{"pass":true,"errors":0,"warnings":0,"missing":0}}}},{{"status":"ok","summary":{{"pass":true,"errors":0,"warnings":0,"missing":0}}}},{{"status":"ok","summary":{{"pass":true,"errors":0,"warnings":0,"missing":0}}}}],"summary":{{"errored":0}}}}}}"#,
            errors == 0
        )
    };
    let Some(accepted) = run_check("clean", &report(0)) else {
        assert!(std::env::var_os("CI").is_none(), "node is required in CI");
        return;
    };
    assert!(accepted);
    assert_eq!(run_check("clean", &report(1)), Some(false));
}

#[test]
fn flutter_import_check_pins_the_imported_screen() {
    let good =
        r#"{"ok":true,"data":{"screen":"promo-banner","report":"design/.protodactyl/imports/x"}}"#;
    let other = r#"{"ok":true,"data":{"screen":"other","report":"design/.protodactyl/imports/x"}}"#;
    let failed = r#"{"ok":false,"error":{"code":"CAPTURE_FAILED"}}"#;
    let Some(accepted) = run_check("import", good) else {
        assert!(std::env::var_os("CI").is_none(), "node is required in CI");
        return;
    };
    assert!(accepted);
    assert_eq!(run_check("import", other), Some(false));
    assert_eq!(run_check("import", failed), Some(false));
}
