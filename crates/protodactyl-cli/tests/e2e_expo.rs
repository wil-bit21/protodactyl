mod common;

use std::path::Path;

use common::{copy_dir, protodactyl};

#[test]
fn expo_example_tokens_ts_is_current() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/expo");
    let dir = tempfile::tempdir().unwrap();
    copy_dir(&source.join("design"), &dir.path().join("design"));
    let out = dir.path().join("regenerated.ts");
    protodactyl(dir.path())
        .args(["token", "export", "--target", "rn", "--out"])
        .arg(&out)
        .assert()
        .code(0);
    assert_eq!(
        std::fs::read_to_string(out).unwrap(),
        std::fs::read_to_string(source.join("src/tokens.ts")).unwrap()
    );
}

fn run_check(mode: &str, json: &str) -> Option<bool> {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("report.json");
    std::fs::write(&file, json).unwrap();
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/expo/e2e/check.mjs");
    let status = std::process::Command::new("node")
        .arg(script)
        .arg(mode)
        .arg(&file)
        .stderr(std::process::Stdio::null())
        .status()
        .ok()?;
    Some(status.success())
}

#[test]
fn expo_bug_check_pins_a_single_submit_size_error() {
    let finding = |node: &str, delta: i32, expected: i32, actual: i32, verb: &str| {
        format!(
            r#"{{"kind":"size","node":"{node}","severity":"error","delta":{{"h":{delta},"w":0}},"expected":{{"h":{expected},"w":364}},"actual":{{"h":{actual},"w":364}},"hint":"{verb} height of `{node}` by 4"}}"#
        )
    };
    let submit = finding("submit", -4, 48, 44, "increase");
    let spacer = finding("spacer", 4, 499, 503, "decrease");
    let one = format!(r#"{{"data":{{"findings":[{submit}],"summary":{{"errors":1}}}}}}"#);
    let two = format!(r#"{{"data":{{"findings":[{spacer},{submit}],"summary":{{"errors":2}}}}}}"#);
    let Some(accepted) = run_check("bug", &one) else {
        assert!(
            std::env::var_os("CI").is_none(),
            "node is required to run examples/expo/e2e/check.mjs in CI"
        );
        eprintln!("SKIPPED expo_bug_check_pins_a_single_submit_size_error: node is not installed");
        return;
    };
    assert!(accepted);
    assert_eq!(run_check("bug", &two), Some(false));
}
