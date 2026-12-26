use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Barrier};
use std::time::{Duration, Instant};

use protodactyl_model::ErrorCode;
use protodactyl_ops::history;
use protodactyl_ops::lock::{acquire, acquire_within, lock_path};
use protodactyl_ops::run::{HistorySource, Record, WriteOpts, run_ops};
use protodactyl_ops::{Op, store::read_disk};
use serde_json::{Value, json};

struct KillOnDrop(std::process::Child);

impl Drop for KillOnDrop {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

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

fn design(root: &Path) -> PathBuf {
    root.join("design")
}

fn opts(label: &str, dry_run: bool) -> WriteOpts {
    WriteOpts {
        dry_run,
        expect_rev: None,
        replace_assets_prefixes: Vec::new(),
        restore: false,
        record: Some(Record {
            label: label.to_string(),
            source: HistorySource::Cli,
        }),
    }
}

fn add_node(id: &str) -> Vec<Op> {
    serde_json::from_value(json!([
        {"op": "node.add", "screen": "login", "parent": "root",
         "node": {"id": id, "type": "frame"}}
    ]))
    .unwrap()
}

#[test]
fn concurrent_writers_lose_no_edit_and_no_history_entry() {
    const THREADS: usize = 8;
    const EACH: usize = 5;
    let dir = project_dir();
    let root = dir.path().to_path_buf();
    let barrier = Arc::new(Barrier::new(THREADS));
    let handles: Vec<_> = (0..THREADS)
        .map(|thread| {
            let root = root.clone();
            let barrier = barrier.clone();
            std::thread::spawn(move || {
                barrier.wait();
                for step in 0..EACH {
                    let id = format!("n-{thread}-{step}");
                    run_ops(
                        &root,
                        add_node(&id),
                        &opts(&format!("add {id}"), false),
                        &BTreeMap::new(),
                    )
                    .unwrap();
                }
            })
        })
        .collect();
    for handle in handles {
        handle.join().unwrap();
    }
    let login: Value =
        serde_json::from_slice(&std::fs::read(design(&root).join("screens/login.json")).unwrap())
            .unwrap();
    let children = login["root"]["children"].as_array().unwrap();
    let added = children
        .iter()
        .filter(|child| child["id"].as_str().is_some_and(|id| id.starts_with("n-")))
        .count();
    assert_eq!(added, THREADS * EACH);
    let loaded = history::load(&design(&root)).unwrap();
    assert_eq!(loaded.undo.len(), THREADS * EACH);
}

#[test]
fn a_waiting_writer_gives_up_with_the_busy_error_and_writes_nothing() {
    let dir = project_dir();
    let root = dir.path();
    let held = acquire(&design(root)).unwrap();
    let started = Instant::now();
    let error = acquire_within(&design(root), Duration::from_millis(250))
        .err()
        .expect("lock must be busy");
    assert!(started.elapsed() >= Duration::from_millis(250));
    assert_eq!(error.code, ErrorCode::Io);
    assert!(
        error.message.contains("another process is writing"),
        "{}",
        error.message
    );
    assert!(
        error
            .hint
            .as_deref()
            .unwrap_or("")
            .contains("run the command again")
    );
    drop(held);
    acquire_within(&design(root), Duration::from_millis(250)).unwrap();
}

#[test]
fn a_lock_file_that_exists_but_is_not_held_does_not_block() {
    let dir = project_dir();
    let root = dir.path();
    let path = lock_path(&design(root));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, b"left behind by a crashed process").unwrap();
    let started = Instant::now();
    run_ops(
        root,
        add_node("after-crash"),
        &opts("add after-crash", false),
        &BTreeMap::new(),
    )
    .unwrap();
    assert!(started.elapsed() < Duration::from_secs(2));
}

#[test]
fn a_lock_held_by_a_killed_process_is_released() {
    if std::env::var("PROTODACTYL_LOCK_HOLDER").is_ok() {
        return;
    }
    let dir = project_dir();
    let root = dir.path();
    let mut child = KillOnDrop(
        Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "hold_the_lock_until_killed", "--nocapture"])
            .env("PROTODACTYL_LOCK_HOLDER", design(root))
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap(),
    );
    let stdout = child.0.stdout.take().unwrap();
    let (ready, ready_rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if line.trim() == "HOLDING" {
                let _ = ready.send(());
                return;
            }
        }
    });
    ready_rx
        .recv_timeout(Duration::from_secs(30))
        .expect("the holder never reported that it holds the lock");
    let error = acquire_within(&design(root), Duration::from_millis(200))
        .err()
        .expect("held by the child");
    assert_eq!(error.code, ErrorCode::Io);
    child.0.kill().unwrap();
    child.0.wait().unwrap();
    acquire_within(&design(root), Duration::from_secs(3)).unwrap();
}

#[test]
fn hold_the_lock_until_killed() {
    let Ok(design) = std::env::var("PROTODACTYL_LOCK_HOLDER") else {
        return;
    };
    let _held = acquire(Path::new(&design)).unwrap();
    println!("HOLDING");
    std::thread::sleep(Duration::from_secs(120));
}

#[test]
fn dry_runs_and_reads_do_not_take_the_lock() {
    let dir = project_dir();
    let root = dir.path();
    run_ops(
        root,
        add_node("first"),
        &opts("add first", false),
        &BTreeMap::new(),
    )
    .unwrap();
    let _held = acquire(&design(root)).unwrap();
    let started = Instant::now();
    let outcome = run_ops(
        root,
        add_node("second"),
        &opts("add second", true),
        &BTreeMap::new(),
    )
    .unwrap();
    assert!(outcome.diff.is_some());
    history::undo(root, 1, true).unwrap();
    assert!(!read_disk(&design(root)).unwrap().is_empty());
    assert!(started.elapsed() < Duration::from_secs(2));
}

#[test]
fn undo_waits_for_the_lock_too() {
    let dir = project_dir();
    let root = dir.path();
    run_ops(
        root,
        add_node("first"),
        &opts("add first", false),
        &BTreeMap::new(),
    )
    .unwrap();
    let before = read_disk(&design(root)).unwrap();
    let history_before = history::load(&design(root)).unwrap();
    let held = acquire(&design(root)).unwrap();
    let barrier = Arc::new(Barrier::new(2));
    let waiter = {
        let root = root.to_path_buf();
        let barrier = barrier.clone();
        std::thread::spawn(move || {
            barrier.wait();
            history::undo(&root, 1, false)
        })
    };
    barrier.wait();
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(read_disk(&design(root)).unwrap(), before);
    assert_eq!(history::load(&design(root)).unwrap(), history_before);
    drop(held);
    waiter.join().unwrap().unwrap();
    assert_ne!(read_disk(&design(root)).unwrap(), before);
}

#[test]
fn the_wait_setting_falls_back_to_the_default_and_is_capped() {
    use protodactyl_ops::lock::{DEFAULT_WAIT, MAX_WAIT, parse_wait};
    assert_eq!(parse_wait(None), DEFAULT_WAIT);
    assert_eq!(parse_wait(Some("")), DEFAULT_WAIT);
    assert_eq!(parse_wait(Some("abc")), DEFAULT_WAIT);
    assert_eq!(parse_wait(Some("-5")), DEFAULT_WAIT);
    assert_eq!(parse_wait(Some("0")), DEFAULT_WAIT);
    assert_eq!(parse_wait(Some("250")), Duration::from_millis(250));
    assert_eq!(parse_wait(Some("99999999999")), MAX_WAIT);
    assert_eq!(MAX_WAIT, Duration::from_secs(60));
}

#[test]
fn the_busy_error_names_its_reason_and_the_wait() {
    let dir = project_dir();
    let _held = acquire(&design(dir.path())).unwrap();
    let error = acquire_within(&design(dir.path()), Duration::from_millis(120))
        .err()
        .unwrap();
    let details = error.details.unwrap();
    assert_eq!(details["reason"], "write_locked");
    assert_eq!(details["waitedMs"], 120);
}
