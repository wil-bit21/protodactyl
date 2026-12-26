use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use protodactyl_model::validate::{DiagCode, Diagnostic, Severity};
use protodactyl_model::{ErrorCode, ProtodactylError, Result, rev};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::lock;
use crate::op::Op;
use crate::run::{HistorySource, Record, WriteOpts, run_ops_locked};
use crate::store::{CommitResult, ExpectRev};

pub const HISTORY_FILE: &str = ".protodactyl/history.json";
pub const HISTORY_CAP: usize = 50;
const SCHEMA: &str = "protodactyl.history/1";
const ASSETS_NOTE: &str =
    "assets written by this change are kept; undo and redo do not remove them";

#[derive(Debug, Clone, Default, PartialEq)]
pub struct History {
    pub undo: Vec<Entry>,
    pub redo: Vec<Entry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub seq: u64,
    pub label: String,
    pub source: HistorySource,
    pub at_ms: u64,
    pub after: BTreeMap<String, Option<String>>,
    pub inverse: Vec<Op>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub assets: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Serialize, Deserialize)]
struct Raw {
    schema: String,
    undo: Vec<Entry>,
    redo: Vec<Entry>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EntryId {
    pub seq: u64,
    pub label: String,
    pub after: BTreeMap<String, Option<String>>,
}

#[derive(Debug)]
pub struct StepOutcome {
    pub labels: Vec<String>,
    pub changed: Vec<String>,
    pub created: Vec<String>,
    pub removed: Vec<String>,
    pub project_rev: String,
    pub diff: Option<String>,
    pub notes: Vec<String>,
    pub warnings: Vec<Diagnostic>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    Undo,
    Redo,
}

impl Way {
    fn list_hint(self) -> &'static str {
        match self {
            Way::Undo => "protodactyl history lists what can be undone",
            Way::Redo => "protodactyl history lists what can be redone",
        }
    }

    fn verb(self) -> &'static str {
        match self {
            Way::Undo => "undo",
            Way::Redo => "redo",
        }
    }
}

fn history_path(design: &Path) -> PathBuf {
    HISTORY_FILE
        .split('/')
        .fold(design.to_path_buf(), |path, segment| path.join(segment))
}

fn io(action: &str, path: &Path, error: std::io::Error) -> ProtodactylError {
    ProtodactylError::new(
        ErrorCode::Io,
        format!("cannot {action} {}: {error}", path.display()),
    )
}

enum Loaded {
    Ready(History),
    Corrupt(String),
    Future(String),
}

const FIX_HINT: &str = "history is a cache; delete design/.protodactyl/history.json to start it again (design files are not affected)";

fn read_history(design: &Path) -> Result<Loaded> {
    let path = history_path(design);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Loaded::Ready(History::default()));
        }
        Err(error) => return Err(io("read", &path, error).with_hint(FIX_HINT)),
    };
    let raw: Raw = match serde_json::from_slice(&bytes) {
        Ok(raw) => raw,
        Err(error) => return Ok(Loaded::Corrupt(error.to_string())),
    };
    if raw.schema != SCHEMA {
        return Ok(Loaded::Future(raw.schema));
    }
    Ok(Loaded::Ready(History {
        undo: raw.undo,
        redo: raw.redo,
    }))
}

pub fn load(design: &Path) -> Result<History> {
    let path = history_path(design);
    match read_history(design)? {
        Loaded::Ready(history) => Ok(history),
        Loaded::Corrupt(reason) => Err(ProtodactylError::new(
            ErrorCode::Io,
            format!("{} is not a valid history file: {reason}", path.display()),
        )
        .with_hint(FIX_HINT)),
        Loaded::Future(schema) => Err(ProtodactylError::new(
            ErrorCode::Io,
            format!(
                "{} has schema {schema:?}, but this protodactyl reads {SCHEMA:?}",
                path.display()
            ),
        )
        .with_hint(format!(
            "it was written by a newer protodactyl: upgrade protodactyl, or {}",
            FIX_HINT.replace("history is a cache; ", "")
        ))),
    }
}

fn replace_file(temp: &Path, target: &Path) -> Result<()> {
    let mut last = None;
    for attempt in 0..5 {
        match std::fs::rename(temp, target) {
            Ok(()) => return Ok(()),
            Err(error) => last = Some(error),
        }
        if attempt < 4 {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
    let _ = std::fs::remove_file(temp);
    Err(io("replace", target, last.expect("one attempt")))
}

pub fn save(design: &Path, history: &History) -> Result<()> {
    let path = history_path(design);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| io("create folder", parent, error))?;
    }
    let raw = Raw {
        schema: SCHEMA.to_string(),
        undo: history.undo.clone(),
        redo: history.redo.clone(),
    };
    let bytes = serde_json::to_vec(&raw).map_err(|error| {
        ProtodactylError::new(
            ErrorCode::Internal,
            format!("cannot encode history: {error}"),
        )
    })?;
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{}.tmp", std::process::id()));
    let temp = path.with_file_name(name);
    std::fs::write(&temp, bytes).map_err(|error| io("write", &temp, error))?;
    replace_file(&temp, &path)
}

pub fn after_of(result: &CommitResult) -> BTreeMap<String, Option<String>> {
    let mut after = BTreeMap::new();
    for (path, rev) in &result.revs {
        if !path.starts_with("assets/") {
            after.insert(path.clone(), Some(rev.clone()));
        }
    }
    for path in &result.removed {
        after.insert(path.clone(), None);
    }
    after
}

pub(crate) fn not_recorded(detail: &str) -> Diagnostic {
    Diagnostic {
        severity: Severity::Warning,
        details: None,
        code: DiagCode::HistoryNotRecorded,
        file: HISTORY_FILE.to_string(),
        at: None,
        message: format!("history was not recorded, {detail}"),
        hint: Some(
            "the change itself succeeded; fix or delete design/.protodactyl/history.json"
                .to_string(),
        ),
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn next_seq(history: &History) -> u64 {
    history
        .undo
        .iter()
        .chain(&history.redo)
        .map(|entry| entry.seq)
        .max()
        .unwrap_or(0)
        + 1
}

fn push_capped(stack: &mut Vec<Entry>, entry: Entry) {
    stack.push(entry);
    if stack.len() > HISTORY_CAP {
        let extra = stack.len() - HISTORY_CAP;
        stack.drain(..extra);
    }
}

pub(crate) fn record(
    design: &Path,
    record: &Record,
    after: BTreeMap<String, Option<String>>,
    inverse: Vec<Op>,
    assets: bool,
) -> std::result::Result<u64, String> {
    let mut history = match read_history(design).map_err(|e| e.message)? {
        Loaded::Ready(history) => history,
        Loaded::Corrupt(_) => History::default(),
        Loaded::Future(schema) => {
            return Err(format!(
                "design/.protodactyl/history.json was written by a newer protodactyl (schema {schema:?}); it was left untouched"
            ));
        }
    };
    let seq = next_seq(&history);
    history.redo.clear();
    push_capped(
        &mut history.undo,
        Entry {
            seq,
            label: record.label.clone(),
            source: record.source,
            at_ms: now_ms(),
            after,
            inverse,
            assets,
        },
    );
    save(design, &history).map_err(|e| e.message)?;
    Ok(seq)
}

fn current_rev(design: &Path, path: &str) -> Option<String> {
    let target = path
        .split('/')
        .fold(design.to_path_buf(), |p, segment| p.join(segment));
    std::fs::read(target).ok().map(|bytes| rev(&bytes))
}

fn check_entry(design: &Path, entry: &Entry, way: Way) -> Result<()> {
    for (path, expected) in &entry.after {
        let actual = current_rev(design, path);
        if &actual != expected {
            return Err(ProtodactylError::new(
                ErrorCode::RevConflict,
                format!("{path} changed after \"{}\"", entry.label),
            )
            .with_hint(format!(
                "{} would overwrite that change; `protodactyl history` shows what this entry touched; to go back anyway, make the opposite change with a normal write, or edit the file by hand",
                way.verb()
            ))
            .with_details(json!({"path": path, "expected": expected, "actual": actual})));
        }
    }
    Ok(())
}

fn restore_opts(dry_run: bool, expect_rev: Option<ExpectRev>) -> WriteOpts {
    WriteOpts {
        dry_run,
        expect_rev,
        replace_assets_prefixes: Vec::new(),
        restore: true,
        record: None,
    }
}

fn diff_paths(diff: &str, removed: bool) -> Vec<String> {
    let mut out = Vec::new();
    let mut current: Option<String> = None;
    let mut gone = false;
    let flush = |path: Option<String>, gone: bool, out: &mut Vec<String>| {
        if let Some(path) = path
            && gone == removed
        {
            out.push(path);
        }
    };
    for line in diff.lines() {
        if let Some(path) = line.strip_prefix("--- a/") {
            flush(current.take(), gone, &mut out);
            current = Some(path.to_string());
            gone = false;
        } else if line.starts_with("@@ ") && line.contains(" +0,0 @@") {
            gone = true;
        }
    }
    flush(current.take(), gone, &mut out);
    out
}

fn stack_of(history: &mut History, way: Way) -> &mut Vec<Entry> {
    match way {
        Way::Undo => &mut history.undo,
        Way::Redo => &mut history.redo,
    }
}

fn step(
    root: &Path,
    steps: usize,
    dry_run: bool,
    way: Way,
    expect: Option<(&ExpectRev, &EntryId)>,
) -> Result<StepOutcome> {
    let design = root.join("design");
    let _lock = if dry_run || !design.is_dir() {
        None
    } else {
        Some(lock::acquire(&design)?)
    };
    let mut history = load(&design)?;
    let available = stack_of(&mut history, way).len();
    if available == 0 {
        return Err(
            ProtodactylError::new(ErrorCode::Usage, format!("nothing to {}", way.verb()))
                .with_hint(way.list_hint()),
        );
    }
    if steps == 0 || steps > available {
        return Err(ProtodactylError::new(
            ErrorCode::Usage,
            if steps == 0 {
                "--steps must be at least 1".to_string()
            } else {
                format!(
                    "cannot {} {steps} steps: only {available} in history",
                    way.verb()
                )
            },
        )
        .with_hint(way.list_hint()));
    }
    if dry_run {
        return preview(root, &design, stack_of(&mut history, way), steps, way);
    }
    let mut labels = Vec::new();
    let mut changed = Vec::new();
    let mut created = Vec::new();
    let mut removed = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    let mut warnings = Vec::new();
    let mut project_rev = String::new();
    for done in 0..steps {
        let entry = stack_of(&mut history, way).last().cloned().expect("entry");
        if done == 0
            && let Some((_, id)) = expect
            && (entry.seq != id.seq || entry.label != id.label || entry.after != id.after)
        {
            return Err(ProtodactylError::new(
                ErrorCode::RevConflict,
                format!(
                    "the newest entry to {} is no longer \"{}\"",
                    way.verb(),
                    id.label
                ),
            )
            .with_hint(way.list_hint()));
        }
        let outcome = check_entry(&design, &entry, way)
            .and_then(|()| {
                run_ops_locked(
                    root,
                    entry.inverse.clone(),
                    &restore_opts(
                        false,
                        if done == 0 {
                            expect.map(|(rev, _)| rev.clone())
                        } else {
                            None
                        },
                    ),
                    &BTreeMap::new(),
                )
            })
            .map_err(|mut error| {
                if done > 0 {
                    let note = format!("{done} earlier step(s) were already applied");
                    error.hint = Some(match error.hint.take() {
                        Some(hint) => format!("{hint}; {note}"),
                        None => note,
                    });
                }
                error
            })?;
        let result = outcome.commit.expect("committed");
        changed.extend(result.created.iter().chain(&result.changed).cloned());
        created.extend(result.created.iter().cloned());
        removed.extend(result.removed.iter().cloned());
        project_rev = result.project_rev.clone();
        let counter = Entry {
            seq: entry.seq,
            label: entry.label.clone(),
            source: entry.source,
            at_ms: now_ms(),
            after: after_of(&result),
            inverse: outcome.inverse,
            assets: entry.assets,
        };
        stack_of(&mut history, way).pop();
        let other = match way {
            Way::Undo => &mut history.redo,
            Way::Redo => &mut history.undo,
        };
        push_capped(other, counter);
        let saved = save(&design, &history);
        if entry.assets && !notes.iter().any(|n| n == ASSETS_NOTE) {
            notes.push(ASSETS_NOTE.to_string());
        }
        labels.push(entry.label);
        warnings = outcome.warnings;
        if let Err(error) = saved {
            warnings.push(not_recorded(&format!(
                "so the history still lists this entry and the next undo or redo will refuse: {}",
                error.message
            )));
            break;
        }
    }
    changed.sort();
    changed.dedup();
    removed.sort();
    removed.dedup();
    changed.retain(|path| !removed.contains(path));
    created.sort();
    created.dedup();
    created.retain(|path| !removed.contains(path));
    Ok(StepOutcome {
        labels,
        changed,
        created,
        removed,
        project_rev,
        diff: None,
        notes,
        warnings,
    })
}

fn preview(
    root: &Path,
    design: &Path,
    stack: &mut [Entry],
    steps: usize,
    way: Way,
) -> Result<StepOutcome> {
    let picked: Vec<Entry> = stack.iter().rev().take(steps).cloned().collect();
    check_entry(design, &picked[0], way)?;
    let ops: Vec<Op> = picked
        .iter()
        .flat_map(|entry| entry.inverse.clone())
        .collect();
    let outcome = run_ops_locked(root, ops, &restore_opts(true, None), &BTreeMap::new())?;
    let diff = outcome.diff.unwrap_or_default();
    let mut notes = Vec::new();
    if picked.iter().any(|entry| entry.assets) {
        notes.push(ASSETS_NOTE.to_string());
    }
    Ok(StepOutcome {
        labels: picked.iter().map(|entry| entry.label.clone()).collect(),
        changed: diff_paths(&diff, false),
        created: Vec::new(),
        removed: diff_paths(&diff, true),
        project_rev: crate::store::project_rev_on_disk(design)?,
        diff: Some(diff),
        notes,
        warnings: outcome.warnings,
    })
}

pub fn top_seq(design: &Path, way: Way) -> Result<Option<u64>> {
    let mut history = load(design)?;
    Ok(stack_of(&mut history, way).last().map(|entry| entry.seq))
}

pub fn undo(root: &Path, steps: usize, dry_run: bool) -> Result<StepOutcome> {
    step(root, steps, dry_run, Way::Undo, None)
}

pub fn redo(root: &Path, steps: usize, dry_run: bool) -> Result<StepOutcome> {
    step(root, steps, dry_run, Way::Redo, None)
}

pub fn undo_expecting(root: &Path, expect: &ExpectRev, entry: &EntryId) -> Result<StepOutcome> {
    step(root, 1, false, Way::Undo, Some((expect, entry)))
}

pub fn redo_expecting(root: &Path, expect: &ExpectRev, entry: &EntryId) -> Result<StepOutcome> {
    step(root, 1, false, Way::Redo, Some((expect, entry)))
}
