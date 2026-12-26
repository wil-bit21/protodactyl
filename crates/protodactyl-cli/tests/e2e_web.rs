mod common;

use std::path::Path;

use common::{copy_dir, json_out, protodactyl};
use serde_json::Value;

fn example() -> tempfile::TempDir {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/web");
    let dir = tempfile::tempdir().unwrap();
    copy_dir(&source, dir.path());
    dir
}

fn padding_finding<'a>(findings: &'a [Value], side: &str) -> &'a Value {
    findings
        .iter()
        .find(|f| {
            f["hint"]
                .as_str()
                .is_some_and(|h| h.contains(&format!("{side} padding of `root`")))
        })
        .unwrap_or_else(|| panic!("no {side} padding finding in {findings:#?}"))
}

#[test]
#[ignore]
fn web_example_round_trip() {
    let dir = example();

    let clean = protodactyl(dir.path())
        .args(["compare", "--all", "--target", "web", "--json"])
        .output()
        .unwrap();
    assert_eq!(
        clean.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&clean.stdout)
    );
    let clean = json_out(&clean);
    let reports = clean["data"]["reports"].as_array().unwrap();
    assert_eq!(reports.len(), 4);
    for report in reports {
        assert_eq!(report["status"], "ok", "{report}");
        assert_eq!(report["summary"]["pass"], true, "{report}");
        assert_eq!(report["summary"]["errors"], 0, "{report}");
        assert_eq!(report["summary"]["warnings"], 0, "{report}");
        assert_eq!(report["summary"]["missing"], 0, "{report}");
    }
    assert_eq!(clean["data"]["summary"]["errored"], 0);

    let styles = dir.path().join("styles.css");
    let css = std::fs::read_to_string(&styles).unwrap();
    assert_eq!(css.matches("padding: var(--space-lg);").count(), 1);
    std::fs::write(
        &styles,
        css.replace("padding: var(--space-lg);", "padding: 32px;"),
    )
    .unwrap();

    let bug = protodactyl(dir.path())
        .args(["compare", "login", "--target", "web", "--json"])
        .output()
        .unwrap();
    assert_eq!(
        bug.status.code(),
        Some(3),
        "{}",
        String::from_utf8_lossy(&bug.stdout)
    );
    let bug = json_out(&bug);
    let findings = bug["data"]["findings"].as_array().unwrap();

    assert_eq!(findings.len(), 4, "unexpected findings: {findings:#?}");

    for side in ["left", "right", "top", "bottom"] {
        let finding = padding_finding(findings, side);
        assert_eq!(finding["kind"], "spacing", "{finding}");
        assert_eq!(finding["node"], "root", "{finding}");
        assert_eq!(finding["severity"], "error", "{finding}");
        assert_eq!(finding["delta"], 8, "{finding}");
        assert_eq!(finding["expected"], 24, "{finding}");
        assert_eq!(finding["actual"], 32, "{finding}");
        assert_eq!(finding["tokenExpected"], "space.lg", "{finding}");
        assert!(finding["tokenActual"].is_null(), "{finding}");
        let hint = finding["hint"].as_str().unwrap();
        assert!(hint.contains("space.lg"), "{hint}");
        assert!(hint.contains("often a hard-coded value"), "{hint}");
    }
    assert!(
        findings.iter().all(|f| f["kind"] != "position"),
        "child position findings must be absorbed into the padding cause: {findings:#?}"
    );
}

#[test]
fn web_example_tokens_css_is_current() {
    let dir = example();
    let out = dir.path().join("regenerated.css");
    protodactyl(dir.path())
        .args(["token", "export", "--target", "web", "--out"])
        .arg(&out)
        .assert()
        .code(0);
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/web/tokens.css");
    assert_eq!(
        std::fs::read_to_string(out).unwrap(),
        std::fs::read_to_string(source).unwrap()
    );
}

#[test]
#[ignore]
fn bless_budget_fixture() {
    if std::env::var("BLESS").as_deref() != Ok("1") {
        return;
    }
    let dir = example();
    protodactyl(dir.path())
        .args(["capture", "web", "login"])
        .assert()
        .code(0);
    let from = dir
        .path()
        .join("design/.protodactyl/captures/web/login@default");
    let to = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/budget/web-login");
    std::fs::create_dir_all(&to).unwrap();
    for name in ["capture.json", "capture.png"] {
        std::fs::copy(from.join(name), to.join(name)).unwrap();
    }
}
