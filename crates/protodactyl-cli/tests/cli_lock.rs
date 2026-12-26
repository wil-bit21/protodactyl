mod common;

use std::path::Path;
use std::process::Stdio;

use common::{copy_fixture, json_out, protodactyl, read_tree};
use serde_json::Value;

fn spawn_set(dir: &Path, node: &str, assignment: &str) -> std::process::Child {
    let mut command = std::process::Command::new(assert_cmd::cargo::cargo_bin("protodactyl"));
    command
        .current_dir(dir)
        .args(["node", "set", node, assignment, "--json"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command.spawn().unwrap()
}

fn hold_lock(dir: &Path) -> std::fs::File {
    let path = dir.join("design/.protodactyl/write.lock");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let file = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(path)
        .unwrap();
    file.lock().unwrap();
    file
}

fn design(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    for sub in ["screens", "components"] {
        let folder = dir.join("design").join(sub);
        if folder.is_dir() {
            out.extend(
                read_tree(folder)
                    .into_iter()
                    .map(|(k, v)| (format!("{sub}/{k}"), v)),
            );
        }
    }
    for name in ["tokens.json", "project.json"] {
        if let Ok(bytes) = std::fs::read(dir.join("design").join(name)) {
            out.push((name.to_string(), bytes));
        }
    }
    out
}

#[test]
fn concurrent_node_sets_from_separate_processes_all_land() {
    let d = copy_fixture("basic");
    let edits = [
        ("login/title", "text=One"),
        ("login/spacer", "size.h=11"),
        ("login/root", "layout.gap=7"),
        ("login/title", "role=none"),
        ("login/spacer", "size.w=12"),
        ("login/root", "notes=x"),
    ];
    let children: Vec<_> = edits
        .iter()
        .map(|(node, assignment)| spawn_set(d.path(), node, assignment))
        .collect();
    for child in children {
        let output = child.wait_with_output().unwrap();
        let body = String::from_utf8_lossy(&output.stdout).to_string();
        assert_eq!(output.status.code(), Some(0), "{body}");
    }
    let history: Value = serde_json::from_slice(
        &std::fs::read(d.path().join("design/.protodactyl/history.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(history["undo"].as_array().unwrap().len(), edits.len());
    let login: Value =
        serde_json::from_slice(&std::fs::read(d.path().join("design/screens/login.json")).unwrap())
            .unwrap();
    assert_eq!(login["root"]["children"][0]["text"], "One");
    assert_eq!(login["root"]["children"][0]["role"], "none");
    assert_eq!(login["root"]["children"][3]["size"]["h"], 11);
    assert_eq!(login["root"]["children"][3]["size"]["w"], 12);
    assert_eq!(login["root"]["layout"]["gap"], 7);
    assert_eq!(login["root"]["notes"], "x");
}

#[test]
fn a_write_behind_a_held_lock_fails_with_the_busy_error_and_writes_nothing() {
    let d = copy_fixture("basic");
    let before = design(d.path());
    let held = hold_lock(d.path());
    let output = protodactyl(d.path())
        .env("PROTODACTYL_WRITE_LOCK_WAIT_MS", "300")
        .args(["node", "set", "login/title", "text=Nope", "--json"])
        .output()
        .unwrap();
    let body = json_out(&output);
    assert_eq!(output.status.code(), Some(10), "{body}");
    assert_eq!(body["error"]["code"], "IO", "{body}");
    assert_eq!(body["error"]["details"]["reason"], "write_locked", "{body}");
    assert_eq!(body["error"]["details"]["waitedMs"], 300, "{body}");
    assert!(
        body["error"]["message"]
            .as_str()
            .unwrap()
            .contains("another process is writing"),
        "{body}"
    );
    assert_eq!(design(d.path()), before);
    drop(held);
    let output = protodactyl(d.path())
        .args(["node", "set", "login/title", "text=Yes", "--json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
}

#[test]
fn a_leftover_unheld_lock_file_does_not_block() {
    let d = copy_fixture("basic");
    let path = d.path().join("design/.protodactyl/write.lock");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, b"crashed").unwrap();
    let output = protodactyl(d.path())
        .args(["node", "set", "login/title", "text=Ok", "--json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
}

#[test]
fn dry_run_and_reads_succeed_while_the_lock_is_held() {
    let d = copy_fixture("basic");
    let before = design(d.path());
    let _held = hold_lock(d.path());
    let wait = "100";
    let dry = protodactyl(d.path())
        .env("PROTODACTYL_WRITE_LOCK_WAIT_MS", wait)
        .args([
            "node",
            "set",
            "login/title",
            "text=Dry",
            "--dry-run",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(dry.status.code(), Some(0), "{}", json_out(&dry));
    let read = protodactyl(d.path())
        .env("PROTODACTYL_WRITE_LOCK_WAIT_MS", wait)
        .args(["screen", "show", "login", "--json"])
        .output()
        .unwrap();
    assert_eq!(read.status.code(), Some(0), "{}", json_out(&read));
    assert_eq!(design(d.path()), before);
}

#[test]
fn a_refused_write_on_a_fresh_init_adds_only_the_lock_file() {
    let d = tempfile::tempdir().unwrap();
    let init = protodactyl(d.path())
        .args(["init", "--json"])
        .output()
        .unwrap();
    assert_eq!(init.status.code(), Some(0), "{}", json_out(&init));
    let names = |dir: &Path| -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        fn walk(dir: &Path, prefix: &str, out: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let entry = entry.unwrap();
                let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
                if entry.file_type().unwrap().is_dir() {
                    walk(&entry.path(), &format!("{name}/"), out);
                } else {
                    out.push(name);
                }
            }
        }
        walk(dir, "", &mut out);
        out.sort();
        out
    };
    let before = names(d.path());
    let output = protodactyl(d.path())
        .args(["node", "set", "nothing/here", "text=x", "--json"])
        .output()
        .unwrap();
    assert_ne!(output.status.code(), Some(0));
    let after = names(d.path());
    let added: Vec<&String> = after.iter().filter(|n| !before.contains(n)).collect();
    assert_eq!(added, vec!["design/.protodactyl/write.lock"]);
    assert_eq!(
        std::fs::metadata(d.path().join("design/.protodactyl/write.lock"))
            .unwrap()
            .len(),
        0
    );
}
