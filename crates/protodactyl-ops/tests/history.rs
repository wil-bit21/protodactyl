#[allow(dead_code)]
mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use common::ops;
use protodactyl_model::validate::{Severity, validate};
use protodactyl_model::{ErrorCode, Project};
use protodactyl_ops::history::{self, HISTORY_CAP, HISTORY_FILE};
use protodactyl_ops::run::{HistorySource, Record, WriteOpts, run_ops};
use protodactyl_ops::store::read_disk;
use serde_json::{Value, json};

fn project_dir() -> tempfile::TempDir {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/basic");
    let dir = tempfile::tempdir().unwrap();
    copy_dir(&source, dir.path());
    dir
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn opts(label: &str) -> WriteOpts {
    WriteOpts {
        dry_run: false,
        expect_rev: None,
        replace_assets_prefixes: Vec::new(),
        restore: false,
        record: Some(Record {
            label: label.to_string(),
            source: HistorySource::Cli,
        }),
    }
}

fn design(root: &Path) -> PathBuf {
    root.join("design")
}

fn set_title(root: &Path, text: &str) {
    run_ops(
        root,
        ops(json!([{"op": "node.set", "screen": "login", "id": "title", "set": {"text": text}}])),
        &opts("node set login/title"),
        &BTreeMap::new(),
    )
    .unwrap();
}

#[test]
fn undo_restores_previous_bytes_and_redo_reapplies() {
    let dir = project_dir();
    let root = dir.path();
    let before = read_disk(&design(root)).unwrap();
    set_title(root, "Hi");
    let after = read_disk(&design(root)).unwrap();
    assert_ne!(before, after);
    let undone = history::undo(root, 1, false).unwrap();
    assert_eq!(undone.labels, ["node set login/title"]);
    assert_eq!(read_disk(&design(root)).unwrap(), before);
    let redone = history::redo(root, 1, false).unwrap();
    assert_eq!(redone.labels, ["node set login/title"]);
    assert_eq!(read_disk(&design(root)).unwrap(), after);
}

#[test]
fn undo_refuses_when_file_changed_since() {
    let dir = project_dir();
    let root = dir.path();
    set_title(root, "Hi");
    let file = design(root).join("screens/login.json");
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, text.replace("\"Hi\"", "\"Yo\"")).unwrap();
    let err = history::undo(root, 1, false).unwrap_err();
    assert_eq!(err.code, ErrorCode::RevConflict);
    assert!(
        err.message.contains("screens/login.json"),
        "{}",
        err.message
    );
    assert!(
        err.message.contains("node set login/title"),
        "{}",
        err.message
    );
    assert!(err.hint.unwrap().contains("protodactyl history"));
    assert_eq!(history::load(&design(root)).unwrap().undo.len(), 1);
    assert!(std::fs::read_to_string(&file).unwrap().contains("\"Yo\""));
}

#[test]
fn undo_refuses_when_a_created_file_was_removed_by_hand() {
    let dir = project_dir();
    let root = dir.path();
    run_ops(
        root,
        ops(json!([{"op": "screen.add", "id": "promo"}])),
        &opts("screen add promo"),
        &BTreeMap::new(),
    )
    .unwrap();
    std::fs::remove_file(design(root).join("screens/promo.json")).unwrap();
    let err = history::undo(root, 1, false).unwrap_err();
    assert_eq!(err.code, ErrorCode::RevConflict);
    assert!(err.message.contains("screens/promo.json"));
}

#[test]
fn empty_stacks_are_usage_errors_with_a_hint() {
    let dir = project_dir();
    for result in [
        history::undo(dir.path(), 1, false),
        history::redo(dir.path(), 1, false),
    ] {
        let err = result.unwrap_err();
        assert_eq!(err.code, ErrorCode::Usage);
        assert!(err.message.starts_with("nothing to"), "{}", err.message);
        assert!(err.hint.unwrap().contains("protodactyl history"));
    }
}

#[test]
fn asking_for_more_steps_than_exist_changes_nothing() {
    let dir = project_dir();
    let root = dir.path();
    set_title(root, "Hi");
    let after = read_disk(&design(root)).unwrap();
    let err = history::undo(root, 3, false).unwrap_err();
    assert_eq!(err.code, ErrorCode::Usage);
    assert!(err.message.contains("only 1"), "{}", err.message);
    assert_eq!(read_disk(&design(root)).unwrap(), after);
}

#[test]
fn new_write_clears_redo() {
    let dir = project_dir();
    let root = dir.path();
    set_title(root, "Hi");
    history::undo(root, 1, false).unwrap();
    assert_eq!(history::load(&design(root)).unwrap().redo.len(), 1);
    set_title(root, "Yo");
    assert!(history::load(&design(root)).unwrap().redo.is_empty());
}

#[test]
fn history_is_capped_at_50() {
    let dir = project_dir();
    let root = dir.path();
    for i in 0..55 {
        set_title(root, &format!("t{i}"));
    }
    let loaded = history::load(&design(root)).unwrap();
    assert_eq!(loaded.undo.len(), HISTORY_CAP);
    assert_eq!(loaded.undo[0].seq, 6);
}

#[test]
fn dry_run_records_nothing() {
    let dir = project_dir();
    let root = dir.path();
    let mut dry = opts("node set login/title");
    dry.dry_run = true;
    let outcome = run_ops(
        root,
        ops(json!([{"op": "node.set", "screen": "login", "id": "title", "set": {"text": "Hi"}}])),
        &dry,
        &BTreeMap::new(),
    )
    .unwrap();
    assert!(outcome.inverse.is_empty());
    assert!(outcome.history_seq.is_none());
    assert!(!design(root).join(HISTORY_FILE).exists());
}

#[test]
fn a_write_that_changes_nothing_records_nothing() {
    let dir = project_dir();
    let root = dir.path();
    let project = Project::load(root).unwrap();
    let text = project
        .screen("login")
        .unwrap()
        .root
        .find("title")
        .unwrap()
        .text
        .clone()
        .unwrap();
    let outcome = run_ops(
        root,
        ops(json!([{"op": "node.set", "screen": "login", "id": "title", "set": {"text": text}}])),
        &opts("noop"),
        &BTreeMap::new(),
    )
    .unwrap();
    assert!(outcome.history_seq.is_none());
    assert!(!design(root).join(HISTORY_FILE).exists());
}

#[test]
fn undo_dry_run_changes_nothing_and_shows_a_diff() {
    let dir = project_dir();
    let root = dir.path();
    set_title(root, "Hi");
    let after = read_disk(&design(root)).unwrap();
    let preview = history::undo(root, 1, true).unwrap();
    assert!(preview.diff.unwrap().contains("Hi"));
    assert_eq!(read_disk(&design(root)).unwrap(), after);
    assert_eq!(history::load(&design(root)).unwrap().undo.len(), 1);
}

#[test]
fn undo_restores_a_state_that_has_validation_errors_and_warns() {
    let dir = project_dir();
    let root = dir.path();
    let mut plain = opts("");
    plain.record = None;
    run_ops(
        root,
        ops(json!([{"op": "node.set", "screen": "login", "id": "title", "set": {"fill": "{color.nope}"}}])),
        &WriteOpts { restore: true, ..plain },
        &BTreeMap::new(),
    )
    .unwrap();
    assert!(
        validate(&Project::load(root).unwrap())
            .iter()
            .any(|d| d.severity == Severity::Error)
    );
    run_ops(
        root,
        ops(json!([{"op": "node.set", "screen": "login", "id": "title", "set": {"fill": "{color.primary}"}}])),
        &opts("fix title"),
        &BTreeMap::new(),
    )
    .unwrap();
    assert!(
        !validate(&Project::load(root).unwrap())
            .iter()
            .any(|d| d.severity == Severity::Error)
    );
    let undone = history::undo(root, 1, false).unwrap();
    assert!(
        undone
            .warnings
            .iter()
            .any(|d| d.severity == Severity::Error)
    );
    assert!(
        validate(&Project::load(root).unwrap())
            .iter()
            .any(|d| d.severity == Severity::Error)
    );
}

#[test]
fn batch_that_adds_a_screen_and_links_a_flow_undoes_and_redoes_byte_exact() {
    let dir = project_dir();
    let root = dir.path();
    let before = read_disk(&design(root)).unwrap();
    run_ops(
        root,
        ops(json!([
            {"op": "screen.add", "id": "promo"},
            {"op": "flow.link", "from": "login/title", "on": "tap", "action": "navigate", "to": "promo"}
        ])),
        &opts("apply ops.json"),
        &BTreeMap::new(),
    )
    .unwrap();
    let after = read_disk(&design(root)).unwrap();
    history::undo(root, 1, false).unwrap();
    assert_eq!(read_disk(&design(root)).unwrap(), before);
    history::redo(root, 1, false).unwrap();
    assert_eq!(read_disk(&design(root)).unwrap(), after);
    history::undo(root, 1, false).unwrap();
    assert_eq!(read_disk(&design(root)).unwrap(), before);
}

#[test]
fn undo_after_assets_notes_they_are_kept() {
    let dir = project_dir();
    let root = dir.path();
    let mut extra = BTreeMap::new();
    extra.insert(
        "assets/images/imported/x.png".to_string(),
        vec![0x89, b'P', b'N', b'G'],
    );
    run_ops(
        root,
        ops(
            json!([{"op": "node.add", "screen": "login", "parent": "root",
            "node": {"id": "hero", "type": "image", "src": "images/imported/x.png"}}]),
        ),
        &opts("import login"),
        &extra,
    )
    .unwrap();
    let undone = history::undo(root, 1, false).unwrap();
    assert!(
        undone.notes.iter().any(|n| n.contains("assets")),
        "{:?}",
        undone.notes
    );
    assert!(design(root).join("assets/images/imported/x.png").exists());
}

#[test]
fn history_file_has_the_spec_format() {
    let dir = project_dir();
    let root = dir.path();
    set_title(root, "Hi");
    let raw: Value =
        serde_json::from_slice(&std::fs::read(design(root).join(HISTORY_FILE)).unwrap()).unwrap();
    assert_eq!(raw["schema"], "protodactyl.history/1");
    let entry = &raw["undo"][0];
    assert_eq!(entry["seq"], 1);
    assert_eq!(entry["label"], "node set login/title");
    assert_eq!(entry["source"], "cli");
    assert!(entry["atMs"].is_u64());
    assert!(entry["after"]["screens/login.json"].is_string());
    assert_eq!(entry["inverse"][0]["op"], "screen.put");
    assert_eq!(raw["redo"], json!([]));
}

#[test]
fn component_put_keeps_instances_valid() {
    let dir = project_dir();
    let root = dir.path();
    let project = Project::load(root).unwrap();
    let mut component = serde_json::to_value(project.component("button").unwrap()).unwrap();
    component["base"]["radius"] = json!(999);
    run_ops(
        root,
        ops(json!([{"op": "component.put", "component": component}])),
        &opts("component put -"),
        &BTreeMap::new(),
    )
    .unwrap();
    assert!(
        !validate(&Project::load(root).unwrap())
            .iter()
            .any(|d| d.severity == Severity::Error)
    );
}

fn warning_codes(outcome: &protodactyl_ops::run::RunOutcome) -> Vec<String> {
    outcome
        .warnings
        .iter()
        .map(|d| {
            serde_json::to_value(d.code)
                .unwrap()
                .as_str()
                .unwrap()
                .to_string()
        })
        .collect()
}

fn write_title(root: &Path, text: &str) -> protodactyl_ops::run::RunOutcome {
    run_ops(
        root,
        ops(json!([{"op": "node.set", "screen": "login", "id": "title", "set": {"text": text}}])),
        &opts("node set login/title"),
        &BTreeMap::new(),
    )
    .unwrap()
}

#[test]
fn undo_of_a_hand_formatted_file_restores_the_canonical_form_of_the_old_content() {
    let dir = project_dir();
    let root = dir.path();
    let file = design(root).join("screens/login.json");
    let original = Project::load(root).unwrap().files()["screens/login.json"].clone();
    let parsed: Value = serde_json::from_slice(&original).unwrap();
    std::fs::write(
        &file,
        serde_json::to_string_pretty(&parsed)
            .unwrap()
            .replace("  ", "    "),
    )
    .unwrap();
    set_title(root, "Hi");
    history::undo(root, 1, false).unwrap();
    let restored = std::fs::read(&file).unwrap();
    assert_eq!(serde_json::from_slice::<Value>(&restored).unwrap(), parsed);
    assert_eq!(restored, original);
}

#[test]
fn corrupt_history_is_an_io_error_with_a_delete_hint_and_the_next_write_replaces_it() {
    let dir = project_dir();
    let root = dir.path();
    let path = design(root).join(HISTORY_FILE);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "{ not json").unwrap();
    let err = history::undo(root, 1, false).unwrap_err();
    assert_eq!(err.code, ErrorCode::Io);
    assert!(err.hint.unwrap().contains("delete"));
    let err = history::load(&design(root)).unwrap_err();
    assert_eq!(err.code, ErrorCode::Io);
    let outcome = write_title(root, "Hi");
    assert!(outcome.history_seq.is_some());
    assert_eq!(history::load(&design(root)).unwrap().undo.len(), 1);
}

#[test]
fn future_history_is_left_untouched_and_the_write_warns() {
    let dir = project_dir();
    let root = dir.path();
    let path = design(root).join(HISTORY_FILE);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let future = r#"{"schema":"protodactyl.history/2","undo":[],"redo":[]}"#;
    std::fs::write(&path, future).unwrap();
    let outcome = write_title(root, "Hi");
    assert!(outcome.history_seq.is_none());
    assert!(
        warning_codes(&outcome).contains(&"HISTORY_NOT_RECORDED".to_string()),
        "{:?}",
        outcome.warnings
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), future);
    let err = history::undo(root, 1, false).unwrap_err();
    assert_eq!(err.code, ErrorCode::Io);
    assert!(
        err.message.contains("protodactyl.history/2"),
        "{}",
        err.message
    );
    assert!(err.hint.unwrap().contains("delete"));
}

#[test]
fn a_blocked_history_path_warns_but_the_write_succeeds() {
    let dir = project_dir();
    let root = dir.path();
    std::fs::create_dir_all(design(root).join(HISTORY_FILE)).unwrap();
    let outcome = write_title(root, "Hi");
    assert!(outcome.commit.is_some());
    assert!(outcome.history_seq.is_none());
    assert!(
        warning_codes(&outcome).contains(&"HISTORY_NOT_RECORDED".to_string()),
        "{:?}",
        outcome.warnings
    );
}

#[test]
fn the_conflict_hint_says_what_to_do_next() {
    let dir = project_dir();
    let root = dir.path();
    set_title(root, "Hi");
    let file = design(root).join("screens/login.json");
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, text.replace("\"Hi\"", "\"Yo\"")).unwrap();
    let hint = history::undo(root, 1, false).unwrap_err().hint.unwrap();
    assert!(hint.contains("protodactyl history"), "{hint}");
    assert!(hint.contains("normal write"), "{hint}");
}

#[test]
fn a_history_save_failure_after_an_undo_commits_is_a_warning_not_an_error() {
    let dir = project_dir();
    let root = dir.path();
    let before = read_disk(&design(root)).unwrap();
    set_title(root, "Hi");
    let blocker = design(root).join(format!(
        ".protodactyl/history.json.{}.tmp",
        std::process::id()
    ));
    std::fs::create_dir_all(&blocker).unwrap();
    let outcome = history::undo(root, 1, false).unwrap();
    assert_eq!(read_disk(&design(root)).unwrap(), before);
    assert!(
        outcome
            .warnings
            .iter()
            .any(|d| serde_json::to_value(d.code).unwrap() == "HISTORY_NOT_RECORDED"),
        "{:?}",
        outcome.warnings
    );
}

#[test]
fn top_seq_reports_the_top_of_each_stack() {
    use protodactyl_ops::history::Way;
    let dir = project_dir();
    let root = dir.path();
    assert_eq!(history::top_seq(&design(root), Way::Undo).unwrap(), None);
    assert_eq!(history::top_seq(&design(root), Way::Redo).unwrap(), None);
    set_title(root, "One");
    set_title(root, "Two");
    assert_eq!(history::top_seq(&design(root), Way::Undo).unwrap(), Some(2));
    assert_eq!(history::top_seq(&design(root), Way::Redo).unwrap(), None);
    history::undo(root, 1, false).unwrap();
    assert_eq!(history::top_seq(&design(root), Way::Undo).unwrap(), Some(1));
    assert_eq!(history::top_seq(&design(root), Way::Redo).unwrap(), Some(2));
}

#[test]
fn undo_and_redo_expecting_refuse_when_the_project_moved() {
    use protodactyl_ops::store::{ExpectRev, project_rev_on_disk};
    let dir = project_dir();
    let root = dir.path();
    set_title(root, "One");
    let stale = ExpectRev::Project(project_rev_on_disk(&design(root)).unwrap());
    run_ops(
        root,
        ops(json!([{"op": "annotation.add", "screen": "home", "target": "root", "text": "n"}])),
        &opts("annotate"),
        &BTreeMap::new(),
    )
    .unwrap();
    let before = read_disk(&design(root)).unwrap();
    let error = history::undo_expecting(root, &stale, &any_id(root)).unwrap_err();
    assert_eq!(error.code, ErrorCode::RevConflict);
    assert_eq!(read_disk(&design(root)).unwrap(), before);
    let fresh = ExpectRev::Project(project_rev_on_disk(&design(root)).unwrap());
    history::undo_expecting(root, &fresh, &any_id(root)).unwrap();
    let wrong = ExpectRev::Project("000000000000".to_string());
    let error = history::redo_expecting(root, &wrong, &any_redo_id(root)).unwrap_err();
    assert_eq!(error.code, ErrorCode::RevConflict);
    let fresh = ExpectRev::Project(project_rev_on_disk(&design(root)).unwrap());
    history::redo_expecting(root, &fresh, &any_redo_id(root)).unwrap();
}

#[test]
fn undo_and_redo_expecting_refuse_an_entry_other_than_the_one_named() {
    use protodactyl_ops::history::EntryId;
    use protodactyl_ops::store::{ExpectRev, project_rev_on_disk};
    let dir = project_dir();
    let root = dir.path();
    set_title(root, "One");
    let loaded = history::load(&design(root)).unwrap();
    let mine = loaded.undo.last().unwrap();
    let id = EntryId {
        seq: mine.seq,
        label: mine.label.clone(),
        after: mine.after.clone(),
    };
    run_ops(
        root,
        ops(json!([{"op": "annotation.add", "screen": "home", "target": "root", "text": "agent"}])),
        &opts("agent note"),
        &BTreeMap::new(),
    )
    .unwrap();
    let before = read_disk(&design(root)).unwrap();
    let history_before = history::load(&design(root)).unwrap();
    let expect = ExpectRev::Project(project_rev_on_disk(&design(root)).unwrap());
    let error = history::undo_expecting(root, &expect, &id).unwrap_err();
    assert_eq!(error.code, ErrorCode::RevConflict);
    assert_eq!(read_disk(&design(root)).unwrap(), before);
    assert_eq!(history::load(&design(root)).unwrap(), history_before);
    history::undo(root, 1, false).unwrap();
    let top = history::load(&design(root))
        .unwrap()
        .redo
        .last()
        .unwrap()
        .clone();
    let theirs = EntryId {
        seq: top.seq,
        label: top.label.clone(),
        after: top.after.clone(),
    };
    let wrong = EntryId {
        seq: theirs.seq + 5,
        ..theirs.clone()
    };
    let expect = ExpectRev::Project(project_rev_on_disk(&design(root)).unwrap());
    let error = history::redo_expecting(root, &expect, &wrong).unwrap_err();
    assert_eq!(error.code, ErrorCode::RevConflict);
    history::redo_expecting(root, &expect, &theirs).unwrap();
}

fn any_id(root: &Path) -> protodactyl_ops::history::EntryId {
    let loaded = history::load(&design(root)).unwrap();
    let entry = loaded.undo.last().or(loaded.redo.last()).unwrap();
    protodactyl_ops::history::EntryId {
        seq: entry.seq,
        label: entry.label.clone(),
        after: entry.after.clone(),
    }
}

fn any_redo_id(root: &Path) -> protodactyl_ops::history::EntryId {
    let loaded = history::load(&design(root)).unwrap();
    let entry = loaded.redo.last().unwrap();
    protodactyl_ops::history::EntryId {
        seq: entry.seq,
        label: entry.label.clone(),
        after: entry.after.clone(),
    }
}
