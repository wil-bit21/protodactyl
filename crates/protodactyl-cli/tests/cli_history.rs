mod common;

use std::path::Path;

use common::{copy_fixture, json_out, protodactyl, read_tree};
use serde_json::{Value, json};

fn run(dir: &Path, args: &[&str]) -> (i32, Value) {
    let output = protodactyl(dir).args(args).output().unwrap();
    (output.status.code().unwrap(), json_out(&output))
}

fn set_title(dir: &Path, text: &str) {
    let (code, v) = run(
        dir,
        &[
            "node",
            "set",
            "login/title",
            &format!("text={text}"),
            "--json",
        ],
    );
    assert_eq!(code, 0, "{v}");
}

fn design(dir: &Path) -> Vec<(String, Vec<u8>)> {
    read_tree(dir.join("design"))
        .into_iter()
        .filter(|(path, _)| !path.starts_with(".protodactyl"))
        .collect()
}

#[test]
fn undo_after_apply_restores_files() {
    let d = copy_fixture("basic");
    let before = design(d.path());
    std::fs::write(
        d.path().join("ops.json"),
        json!([{"op": "node.set", "screen": "login", "id": "title", "set": {"text": "Hi"}}])
            .to_string(),
    )
    .unwrap();
    let (code, v) = run(d.path(), &["apply", "ops.json", "--json"]);
    assert_eq!(code, 0, "{v}");
    assert_ne!(design(d.path()), before);
    let (code, v) = run(d.path(), &["undo", "--json"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["undone"], json!(["apply ops.json"]));
    assert_eq!(design(d.path()), before);
}

#[test]
fn undo_with_empty_history_is_usage() {
    let d = copy_fixture("basic");
    let (code, v) = run(d.path(), &["undo", "--json"]);
    assert_eq!(code, 1);
    assert!(
        v["error"]["hint"]
            .as_str()
            .unwrap()
            .contains("protodactyl history")
    );
    let (code, v) = run(d.path(), &["redo", "--json"]);
    assert_eq!(code, 1);
    assert!(
        v["error"]["message"]
            .as_str()
            .unwrap()
            .contains("nothing to redo")
    );
}

#[test]
fn history_lists_labels_newest_first() {
    let d = copy_fixture("basic");
    set_title(d.path(), "One");
    let (code, _) = run(d.path(), &["screen", "add", "promo", "--json"]);
    assert_eq!(code, 0);
    let (code, v) = run(d.path(), &["history", "--json"]);
    assert_eq!(code, 0, "{v}");
    let labels: Vec<&str> = v["data"]["undo"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["label"].as_str().unwrap())
        .collect();
    assert_eq!(labels, ["screen add promo", "node set login/title"]);
    assert_eq!(v["data"]["undo"][0]["source"], "cli");
    assert_eq!(v["data"]["redo"], json!([]));
}

#[test]
fn history_limit_caps_the_list() {
    let d = copy_fixture("basic");
    set_title(d.path(), "One");
    set_title(d.path(), "Two");
    set_title(d.path(), "Three");
    let (_, v) = run(d.path(), &["history", "--limit", "2", "--json"]);
    assert_eq!(v["data"]["undo"].as_array().unwrap().len(), 2);
}

#[test]
fn three_changes_undo_two_redo_one_then_a_new_change_drops_the_redo_tail() {
    let d = copy_fixture("basic");
    set_title(d.path(), "One");
    let after_one = design(d.path());
    set_title(d.path(), "Two");
    let after_two = design(d.path());
    set_title(d.path(), "Three");
    let (code, v) = run(d.path(), &["undo", "--steps", "2", "--json"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["undone"].as_array().unwrap().len(), 2);
    let (code, v) = run(d.path(), &["redo", "--json"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["redone"], json!(["node set login/title"]));
    assert_eq!(design(d.path()), after_two);
    let (_, h) = run(d.path(), &["history", "--json"]);
    assert_eq!(h["data"]["redo"].as_array().unwrap().len(), 1);
    set_title(d.path(), "Four");
    let (_, h) = run(d.path(), &["history", "--json"]);
    assert_eq!(h["data"]["redo"], json!([]));
    assert_eq!(h["data"]["undo"].as_array().unwrap().len(), 3);
    let (code, _) = run(d.path(), &["undo", "--steps", "2", "--json"]);
    assert_eq!(code, 0);
    assert_eq!(design(d.path()), after_one);
}

#[test]
fn undo_after_a_hand_edit_is_exit_5_with_a_hint() {
    let d = copy_fixture("basic");
    set_title(d.path(), "Hi");
    let file = d.path().join("design/screens/login.json");
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, text.replace("\"Hi\"", "\"Yo\"")).unwrap();
    let (code, v) = run(d.path(), &["undo", "--json"]);
    assert_eq!(code, 5, "{v}");
    assert!(
        v["error"]["message"]
            .as_str()
            .unwrap()
            .contains("screens/login.json")
    );
    assert!(
        v["error"]["hint"]
            .as_str()
            .unwrap()
            .contains("protodactyl history")
    );
    assert!(std::fs::read_to_string(&file).unwrap().contains("\"Yo\""));
}

#[test]
fn undo_dry_run_prints_a_diff_and_writes_nothing() {
    let d = copy_fixture("basic");
    set_title(d.path(), "Hi");
    let after = design(d.path());
    let (code, v) = run(d.path(), &["undo", "--dry-run", "--json"]);
    assert_eq!(code, 0, "{v}");
    assert!(v["data"]["diff"].as_str().unwrap().contains("Hi"));
    assert_eq!(design(d.path()), after);
    let (_, h) = run(d.path(), &["history", "--json"]);
    assert_eq!(h["data"]["undo"].as_array().unwrap().len(), 1);
}

fn set_fill(node: &mut Value, id: &str, fill: &str) -> bool {
    if node["id"] == id {
        node["fill"] = json!(fill);
        return true;
    }
    node["children"]
        .as_array_mut()
        .is_some_and(|children| children.iter_mut().any(|c| set_fill(c, id, fill)))
}

#[test]
fn undo_that_brings_back_a_validation_error_exits_0_with_warnings() {
    let d = copy_fixture("basic");
    let file = d.path().join("design/screens/login.json");
    let mut screen: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert!(set_fill(&mut screen["root"], "title", "{color.nope}"));
    std::fs::write(&file, serde_json::to_vec_pretty(&screen).unwrap()).unwrap();
    let (code, _) = run(d.path(), &["validate", "--json"]);
    assert_eq!(code, 2);
    let (code, v) = run(
        d.path(),
        &[
            "node",
            "set",
            "login/title",
            "fill={color.primary}",
            "--json",
        ],
    );
    assert_eq!(code, 0, "{v}");
    let (code, _) = run(d.path(), &["validate", "--json"]);
    assert_eq!(code, 0);
    let (code, v) = run(d.path(), &["undo", "--json"]);
    assert_eq!(code, 0, "{v}");
    assert!(
        v["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w["severity"] == "error"),
        "{v}"
    );
    let (code, _) = run(d.path(), &["validate", "--json"]);
    assert_eq!(code, 2);
}

#[test]
fn undo_after_import_keeps_assets_and_says_so() {
    let d = copy_fixture("import");
    let before = design(d.path());
    let (code, v) = run(
        d.path(),
        &[
            "import",
            "web",
            "welcome",
            "--capture",
            "captures/welcome",
            "--tokens",
            "infer",
            "--json",
        ],
    );
    assert_eq!(code, 0, "{v}");
    let (code, v) = run(d.path(), &["undo", "--json"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["undone"], json!(["import welcome"]));
    assert!(
        v["data"]["notes"][0].as_str().unwrap().contains("assets"),
        "{v}"
    );
    assert!(
        d.path()
            .join("design/assets/images/imported/welcome/hero.png")
            .exists()
    );
    let after: Vec<(String, Vec<u8>)> = design(d.path())
        .into_iter()
        .filter(|(path, _)| !path.starts_with("assets/images/imported/"))
        .collect();
    assert_eq!(after, before);
}

#[test]
fn history_text_output_shows_order_source_and_stack() {
    let d = copy_fixture("basic");
    set_title(d.path(), "One");
    let (code, _) = run(d.path(), &["screen", "add", "promo", "--json"]);
    assert_eq!(code, 0);
    set_title(d.path(), "Two");
    let (code, _) = run(d.path(), &["undo", "--json"]);
    assert_eq!(code, 0);
    let output = protodactyl(d.path()).args(["history"]).output().unwrap();
    let text = String::from_utf8_lossy(&output.stdout).to_string();
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines[0].starts_with("undo"), "{text}");
    assert!(
        lines[1].contains("screen add promo") && lines[1].contains("cli"),
        "{text}"
    );
    assert!(lines[2].contains("node set login/title"), "{text}");
    assert!(lines[3].starts_with("redo"), "{text}");
    assert!(
        lines[4].contains("node set login/title") && lines[4].contains("cli"),
        "{text}"
    );
    assert_eq!(lines.len(), 5, "{text}");
}

#[test]
fn multi_step_undo_that_conflicts_at_step_three_keeps_the_first_two() {
    let d = copy_fixture("basic");
    set_title(d.path(), "Hi");
    let (code, _) = run(d.path(), &["screen", "add", "promo", "--json"]);
    assert_eq!(code, 0);
    let (code, _) = run(
        d.path(),
        &["token", "set", "color.accent", "#F97316", "--json"],
    );
    assert_eq!(code, 0);
    let file = d.path().join("design/screens/login.json");
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, text.replace("\"Hi\"", "\"Yo\"")).unwrap();
    let (code, v) = run(d.path(), &["undo", "--steps", "3", "--json"]);
    assert_eq!(code, 5, "{v}");
    assert!(
        v["error"]["message"]
            .as_str()
            .unwrap()
            .contains("screens/login.json")
    );
    let hint = v["error"]["hint"].as_str().unwrap();
    assert!(hint.contains("2 earlier step(s)"), "{hint}");
    assert!(!d.path().join("design/screens/promo.json").exists());
    let (_, h) = run(d.path(), &["history", "--json"]);
    assert_eq!(h["data"]["undo"].as_array().unwrap().len(), 1);
    assert_eq!(h["data"]["redo"].as_array().unwrap().len(), 2);
}

#[test]
fn redo_after_a_hand_edit_is_exit_5() {
    let d = copy_fixture("basic");
    set_title(d.path(), "Hi");
    let (code, _) = run(d.path(), &["undo", "--json"]);
    assert_eq!(code, 0);
    let file = d.path().join("design/screens/login.json");
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, text.replace("Sign in", "Sign on")).unwrap();
    let (code, v) = run(d.path(), &["redo", "--json"]);
    assert_eq!(code, 5, "{v}");
    assert!(
        v["error"]["message"]
            .as_str()
            .unwrap()
            .contains("screens/login.json")
    );
    assert!(std::fs::read_to_string(&file).unwrap().contains("Sign on"));
}

#[test]
fn undo_steps_beyond_the_history_is_usage_and_changes_nothing() {
    let d = copy_fixture("basic");
    set_title(d.path(), "Hi");
    let after = design(d.path());
    let (code, v) = run(d.path(), &["undo", "--steps", "9", "--json"]);
    assert_eq!(code, 1, "{v}");
    assert!(v["error"]["message"].as_str().unwrap().contains("only 1"));
    assert!(
        v["error"]["hint"]
            .as_str()
            .unwrap()
            .contains("protodactyl history")
    );
    assert_eq!(design(d.path()), after);
}

#[test]
fn undoing_a_created_screen_reports_removed_not_changed() {
    let d = copy_fixture("basic");
    let (code, _) = run(d.path(), &["screen", "add", "promo", "--json"]);
    assert_eq!(code, 0);
    let (code, v) = run(d.path(), &["undo", "--json"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["removed"], json!(["screens/promo.json"]));
    assert!(!v["data"]["changed"].to_string().contains("promo"), "{v}");
    let (code, v) = run(d.path(), &["redo", "--json"]);
    assert_eq!(code, 0);
    assert_eq!(v["data"]["changed"], json!(["screens/promo.json"]));
    assert_eq!(v["data"]["removed"], json!([]));
    let output = protodactyl(d.path()).args(["undo"]).output().unwrap();
    let text = String::from_utf8_lossy(&output.stdout).to_string();
    assert!(text.contains("removed screens/promo.json"), "{text}");
    assert!(!text.contains("changed screens/promo.json"), "{text}");
}

fn future_history(d: &Path) {
    let path = d.join("design/.protodactyl/history.json");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        r#"{"schema":"protodactyl.history/2","undo":[],"redo":[]}"#,
    )
    .unwrap();
}

#[test]
fn text_mode_prints_the_history_warning_on_stderr_and_keeps_stdout() {
    let d = copy_fixture("basic");
    future_history(d.path());
    let output = protodactyl(d.path())
        .args(["node", "set", "login/title", "text=Hi"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    assert!(stdout.starts_with("wrote screens/login.json"), "{stdout}");
    assert!(!stdout.contains("HISTORY_NOT_RECORDED"), "{stdout}");
    assert!(
        stderr.contains("warning: HISTORY_NOT_RECORDED: "),
        "{stderr}"
    );
    assert_eq!(stderr.lines().count(), 2, "{stderr}");
    assert!(
        stderr.lines().nth(1).unwrap().starts_with("  hint: "),
        "{stderr}"
    );
}

#[test]
fn text_mode_without_warnings_prints_nothing_on_stderr() {
    let d = copy_fixture("basic");
    let output = protodactyl(d.path())
        .args(["node", "set", "login/title", "text=Hi"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    assert!(
        output.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn undo_and_redo_a_structural_state_override() {
    let d = copy_fixture("basic");
    let before = design(d.path());
    let (code, v) = run(
        d.path(),
        &[
            "state",
            "add-node",
            "login",
            "promo",
            "--parent",
            "root",
            r#"{"id":"banner","type":"rect"}"#,
            "--json",
        ],
    );
    assert_eq!(code, 0, "{v}");
    let after = design(d.path());
    assert_ne!(after, before);
    let (code, v) = run(d.path(), &["undo", "--json"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(design(d.path()), before);
    let (code, v) = run(d.path(), &["redo", "--json"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(design(d.path()), after);
}
