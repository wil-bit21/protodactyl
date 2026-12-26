use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use protodactyl_model::error::{ErrorCode, ProtodactylError, Result};
use protodactyl_model::id::ScreenRef;
use protodactyl_model::resolve::{ResolvedNode, resolve_screen};
use protodactyl_ops::history;
use serde_json::{Value, json};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio::task::JoinHandle;

use crate::api::{file_rev, load_snapshot, load_snapshot_keeping, project_body};
use crate::state::{AppState, HistoryMark, InvalidFile, Snapshot};

pub const DEBOUNCE: Duration = Duration::from_millis(150);
pub const MAX_WAIT: Duration = Duration::from_millis(500);
pub const EDITOR_WINDOW: Duration = Duration::from_millis(500);
pub const NODE_CAP: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Screen,
    Component,
    Tokens,
    Flows,
    Manifest,
    Asset,
    Report,
    Import,
}

impl FileKind {
    pub fn label(self) -> &'static str {
        match self {
            FileKind::Screen => "screen",
            FileKind::Component => "component",
            FileKind::Tokens => "tokens",
            FileKind::Flows => "flows",
            FileKind::Manifest => "manifest",
            FileKind::Asset => "asset",
            FileKind::Report => "report",
            FileKind::Import => "import",
        }
    }

    fn is_json_file(self) -> bool {
        !matches!(self, FileKind::Asset | FileKind::Report | FileKind::Import)
    }
}

fn is_temp(segment: &str) -> bool {
    let lower = segment.to_ascii_lowercase();
    lower.ends_with(".tmp")
        || lower.ends_with(".protodactyl-tmp")
        || lower.starts_with(".protodactyl-tmp-")
}

pub fn classify(design: &Path, path: &Path) -> Option<(String, FileKind)> {
    let relative = path.strip_prefix(design).ok()?;
    let segments: Vec<String> = relative
        .components()
        .map(|part| part.as_os_str().to_str().map(str::to_owned))
        .collect::<Option<_>>()?;
    if segments.is_empty() || segments.iter().any(|segment| is_temp(segment)) {
        return None;
    }
    let names: Vec<&str> = segments.iter().map(String::as_str).collect();
    match names.as_slice() {
        [".protodactyl", "reports", dir, ..] => {
            Some((format!(".protodactyl/reports/{dir}"), FileKind::Report))
        }
        [".protodactyl", "imports", dir, ..] => {
            Some((format!(".protodactyl/imports/{dir}"), FileKind::Import))
        }
        [".protodactyl", ..] => None,
        ["tokens.json"] => Some(("tokens.json".to_string(), FileKind::Tokens)),
        ["flows.json"] => Some(("flows.json".to_string(), FileKind::Flows)),
        ["protodactyl.json"] => Some(("protodactyl.json".to_string(), FileKind::Manifest)),
        ["screens", name] if name.ends_with(".json") => Some((names.join("/"), FileKind::Screen)),
        ["components", name] if name.ends_with(".json") => {
            Some((names.join("/"), FileKind::Component))
        }
        ["assets", _, ..] if !path.is_dir() => Some((names.join("/"), FileKind::Asset)),
        _ => None,
    }
}

pub struct WatchGuard {
    _watcher: RecommendedWatcher,
    task: JoinHandle<()>,
    state: AppState,
}

impl Drop for WatchGuard {
    fn drop(&mut self) {
        self.task.abort();
        self.state.watching.store(false, Ordering::SeqCst);
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Signal {
    Path(PathBuf),
    Rescan,
}

pub fn signals(event: notify::Result<Event>) -> Vec<Signal> {
    match event {
        Err(_) => vec![Signal::Rescan],
        Ok(event) if matches!(event.kind, EventKind::Access(_)) => Vec::new(),
        Ok(event) if event.paths.is_empty() => vec![Signal::Rescan],
        Ok(event) => event.paths.into_iter().map(Signal::Path).collect(),
    }
}

fn marks_of(history: &history::History) -> Vec<(HistoryMark, &history::Entry)> {
    history
        .undo
        .iter()
        .map(|entry| ((false, entry.seq, entry.at_ms), entry))
        .chain(
            history
                .redo
                .iter()
                .map(|entry| ((true, entry.seq, entry.at_ms), entry)),
        )
        .collect()
}

fn remember_history(state: &AppState) {
    let marks = history::load(&state.design_dir()).ok().map(|loaded| {
        marks_of(&loaded)
            .into_iter()
            .map(|(mark, _)| mark)
            .collect()
    });
    *state
        .history_seen
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = marks;
}

fn kind_of(
    old: &std::collections::BTreeSet<HistoryMark>,
    mark: &HistoryMark,
    entry: &history::Entry,
) -> &'static str {
    if old.iter().any(|seen| seen.1 == mark.1) {
        return if mark.0 { "undo" } else { "redo" };
    }
    if entry.source == protodactyl_ops::run::HistorySource::Editor {
        if entry.label.starts_with("undo ") {
            return "undo";
        }
        if entry.label.starts_with("redo ") {
            return "redo";
        }
    }
    "write"
}

fn take_new_marks(state: &AppState, loaded: Option<history::History>) -> Vec<(u64, &'static str)> {
    let Some(loaded) = loaded else {
        return Vec::new();
    };
    let mut seen = state
        .history_seen
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let all = marks_of(&loaded);
    let Some(old) = seen.clone() else {
        *seen = Some(all.into_iter().map(|(mark, _)| mark).collect());
        return Vec::new();
    };
    let mut kept = std::collections::BTreeSet::new();
    let mut fresh: Vec<(u64, u64, &'static str)> = Vec::new();
    for (mark, entry) in &all {
        if old.contains(mark) {
            kept.insert(*mark);
            continue;
        }
        kept.insert(*mark);
        fresh.push((mark.2, mark.1, kind_of(&old, mark, entry)));
    }
    *seen = Some(kept);
    fresh.sort();
    fresh
        .into_iter()
        .map(|(_, seq, kind)| (seq, kind))
        .collect()
}

pub fn spawn(state: AppState) -> Result<WatchGuard> {
    let design = state.design_dir();
    remember_history(&state);
    let (sender, receiver) = unbounded_channel::<Signal>();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<Event>| {
        for signal in signals(event) {
            let _ = sender.send(signal);
        }
    })
    .map_err(watch_error)?;
    watcher
        .watch(&design, RecursiveMode::Recursive)
        .map_err(watch_error)?;
    if state.cached().is_none()
        && let Ok(snapshot) = load_snapshot(&state.root)
    {
        state.store(Arc::new(snapshot));
    }
    state.watching.store(true, Ordering::SeqCst);
    let roots = vec![design.clone(), design.canonicalize().unwrap_or(design)];
    let task = tokio::spawn(run_loop(state.clone(), roots, receiver));
    Ok(WatchGuard {
        _watcher: watcher,
        task,
        state,
    })
}

fn watch_error(error: notify::Error) -> ProtodactylError {
    ProtodactylError::new(
        ErrorCode::Io,
        format!("cannot watch the design folder: {error}"),
    )
}

fn classify_any(roots: &[PathBuf], path: &Path) -> Option<(String, FileKind)> {
    roots.iter().find_map(|root| classify(root, path))
}

struct Batch {
    entries: BTreeMap<String, FileKind>,
    started: Instant,
}

fn absorb(roots: &[PathBuf], signal: Signal, entries: &mut BTreeMap<String, FileKind>) -> bool {
    match signal {
        Signal::Rescan => true,
        Signal::Path(path) => match classify_any(roots, &path) {
            Some((key, kind)) => {
                entries.insert(key, kind);
                true
            }
            None => false,
        },
    }
}

async fn next_batch(roots: &[PathBuf], receiver: &mut UnboundedReceiver<Signal>) -> Option<Batch> {
    let mut entries = BTreeMap::new();
    let started = loop {
        let signal = receiver.recv().await?;
        if absorb(roots, signal, &mut entries) {
            break Instant::now();
        }
    };
    loop {
        let used = started.elapsed();
        if used >= MAX_WAIT {
            break;
        }
        let wait = DEBOUNCE.min(MAX_WAIT - used);
        match tokio::time::timeout(wait, receiver.recv()).await {
            Ok(Some(signal)) => {
                absorb(roots, signal, &mut entries);
            }
            Ok(None) => break,
            Err(_) => break,
        }
    }
    Some(Batch { entries, started })
}

async fn run_loop(state: AppState, roots: Vec<PathBuf>, mut receiver: UnboundedReceiver<Signal>) {
    let mut pending: BTreeMap<String, FileKind> = BTreeMap::new();
    let mut was_invalid = false;
    let mut first_event: Option<Instant> = None;
    while let Some(batch) = next_batch(&roots, &mut receiver).await {
        first_event.get_or_insert(batch.started);
        pending.extend(batch.entries);
        let work_state = state.clone();
        let work_pending = pending.clone();
        let work_first = first_event.unwrap_or(batch.started);
        let outcome = tokio::task::spawn_blocking(move || {
            reload(&work_state, &work_pending, work_first, was_invalid)
        })
        .await;
        match outcome {
            Ok(Outcome::Message(message)) => {
                let _ = state.events.send(Arc::from(message.to_string()));
                was_invalid = message["type"] == "invalid";
                if !was_invalid {
                    pending.clear();
                    first_event = None;
                }
            }
            Ok(Outcome::Quiet) => {
                was_invalid = false;
                pending.clear();
                first_event = None;
            }
            Err(_) => {}
        }
    }
}

enum Outcome {
    Message(Value),
    Quiet,
}

fn entry_rev(design: &Path, key: &str, kind: FileKind) -> Value {
    let target = key
        .split('/')
        .fold(design.to_path_buf(), |path, part| path.join(part));
    let file = match kind {
        FileKind::Report | FileKind::Import => target.join("report.json"),
        _ => target,
    };
    file_rev(&file).map_or(Value::Null, Value::String)
}

fn scan_json(design: &Path) -> BTreeMap<String, FileKind> {
    let mut found = BTreeMap::new();
    for folder in ["screens", "components"] {
        let Ok(entries) = std::fs::read_dir(design.join(folder)) else {
            continue;
        };
        for entry in entries.filter_map(|entry| entry.ok()) {
            if let Some(name) = entry.file_name().to_str()
                && name.ends_with(".json")
            {
                let kind = if folder == "screens" {
                    FileKind::Screen
                } else {
                    FileKind::Component
                };
                found.insert(format!("{folder}/{name}"), kind);
            }
        }
    }
    found.insert("protodactyl.json".to_string(), FileKind::Manifest);
    found.insert("tokens.json".to_string(), FileKind::Tokens);
    found.insert("flows.json".to_string(), FileKind::Flows);
    found
}

fn invalid_file(design: &Path, pending: &BTreeMap<String, FileKind>, message: &str) -> String {
    let scanned: BTreeMap<String, FileKind> = if pending.is_empty() {
        scan_json(design)
    } else {
        pending.clone()
    };
    let pending = &scanned;
    for (key, kind) in pending {
        if !kind.is_json_file() {
            continue;
        }
        let path = key
            .split('/')
            .fold(design.to_path_buf(), |path, part| path.join(part));
        match std::fs::read(&path) {
            Ok(bytes) if bytes.is_empty() || serde_json::from_slice::<Value>(&bytes).is_err() => {
                return key.clone();
            }
            _ => {}
        }
    }
    pending
        .keys()
        .find(|key| message.contains(key.as_str()))
        .or_else(|| pending.keys().next())
        .cloned()
        .unwrap_or_else(|| "protodactyl.json".to_string())
}

fn reload(
    state: &AppState,
    pending: &BTreeMap<String, FileKind>,
    first_event: Instant,
    was_invalid: bool,
) -> Outcome {
    let design = state.design_dir();
    let history_before = history::load(&design).ok();
    let old = state.cached();
    let seen_ahead = state.take_seen_ahead();
    let side_files = pending.values().any(|kind| !kind.is_json_file());
    let lists_unchanged = !pending.is_empty()
        && !pending
            .values()
            .any(|kind| matches!(kind, FileKind::Report | FileKind::Import));
    let keep = old
        .as_ref()
        .filter(|_| lists_unchanged)
        .map(|old| old.listing.clone());
    let loaded = load_snapshot_keeping(&state.root, keep);
    let new = match loaded {
        Ok(snapshot) => Arc::new(snapshot),
        Err(error) => {
            let file = invalid_file(&design, pending, &error.message);
            state.set_invalid(vec![InvalidFile {
                file: file.clone(),
                message: error.message.clone(),
            }]);
            return Outcome::Message(json!({
                "type": "invalid",
                "file": file,
                "message": error.message,
            }));
        }
    };
    state.set_invalid(Vec::new());
    let _ = project_body(&new);
    state.store(new.clone());
    let same = old.as_ref().is_some_and(|old| old.rev == new.rev);
    if same && !was_invalid && !side_files && !seen_ahead {
        return Outcome::Quiet;
    }
    let nodes = old
        .as_ref()
        .map(|old| node_diff(old, &new))
        .unwrap_or_default();
    let (source, label) = source_of(state, pending, first_event);
    let files: Vec<Value> = pending
        .iter()
        .map(|(key, kind)| {
            json!({
                "path": key,
                "rev": entry_rev(&design, key, *kind),
                "kind": kind.label(),
            })
        })
        .collect();
    let mut message = json!({
        "type": "changed",
        "projectRev": new.rev,
        "files": files,
        "nodes": nodes,
        "source": source,
    });
    if let Some(label) = label {
        message["label"] = Value::String(label);
    }
    let marks = take_new_marks(state, history_before);
    if let [(seq, kind)] = marks.as_slice() {
        message["seq"] = json!(seq);
        message["kind"] = json!(kind);
    }
    if !marks.is_empty() {
        message["seqs"] = json!(marks.iter().map(|(seq, _)| *seq).collect::<Vec<_>>());
        message["kinds"] = json!(marks.iter().map(|(_, kind)| *kind).collect::<Vec<_>>());
    }
    Outcome::Message(message)
}

fn source_of(
    state: &AppState,
    pending: &BTreeMap<String, FileKind>,
    first_event: Instant,
) -> (&'static str, Option<String>) {
    let mut recent = state
        .recent_ops
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let earliest = first_event.checked_sub(EDITOR_WINDOW);
    let in_window = |at: &Instant| earliest.is_none_or(|limit| *at >= limit);
    let covered: std::collections::BTreeSet<String> = recent
        .iter()
        .filter(|(at, _, _)| in_window(at))
        .flat_map(|(_, files, _)| files.iter().cloned())
        .collect();
    let keys: Vec<&String> = pending
        .iter()
        .filter(|(_, kind)| kind.is_json_file() || **kind == FileKind::Asset)
        .map(|(key, _)| key)
        .collect();
    if !keys.is_empty() && keys.iter().all(|key| covered.contains(*key)) {
        let labels: std::collections::BTreeSet<&String> = recent
            .iter()
            .filter(|(at, files, _)| in_window(at) && keys.iter().any(|key| files.contains(*key)))
            .map(|(_, _, label)| label)
            .collect();
        let label = match labels.len() {
            1 => labels.into_iter().next().cloned(),
            _ => None,
        };
        recent.retain(|(at, _, _)| !in_window(at));
        ("editor", label)
    } else {
        ("disk", None)
    }
}

fn shallow(node: &ResolvedNode) -> Value {
    let mut value = serde_json::to_value(node).unwrap_or(Value::Null);
    if let Some(object) = value.as_object_mut() {
        object.remove("children");
    }
    value
}

fn walk<'a>(node: &'a ResolvedNode, out: &mut Vec<&'a ResolvedNode>) {
    out.push(node);
    for child in &node.children {
        walk(child, out);
    }
}

fn affected_screens(old: &Snapshot, new: &Snapshot) -> Vec<String> {
    let before = &old.project.original;
    let after = &new.project.original;
    let differs = |key: &String| before.get(key) != after.get(key);
    let keys: Vec<&String> = before.keys().chain(after.keys()).collect();
    let shared_changed = keys.iter().any(|key| {
        (key.as_str() == "tokens.json"
            || key.as_str() == "protodactyl.json"
            || key.starts_with("components/"))
            && differs(key)
    });
    new.project
        .screens
        .keys()
        .filter(|id| shared_changed || differs(&format!("screens/{id}.json")))
        .cloned()
        .collect()
}

fn screen_nodes(snapshot: &Snapshot, id: &str) -> Option<ResolvedNode> {
    let reference = ScreenRef::parse(id).ok()?;
    resolve_screen(&snapshot.project, &reference, None, None)
        .ok()
        .map(|resolved| resolved.root)
}

pub fn node_diff(old: &Snapshot, new: &Snapshot) -> Vec<Value> {
    let mut out = Vec::new();
    for id in affected_screens(old, new) {
        let Some(after) = screen_nodes(new, &id) else {
            continue;
        };
        let before = screen_nodes(old, &id);
        let mut earlier_nodes = Vec::new();
        if let Some(before) = &before {
            walk(before, &mut earlier_nodes);
        }
        let earlier: HashMap<&str, Value> = earlier_nodes
            .iter()
            .map(|node| (node.id.as_str(), shallow(node)))
            .collect();
        let mut later_nodes = Vec::new();
        walk(&after, &mut later_nodes);
        let mut ids: Vec<String> = later_nodes
            .iter()
            .filter(|node| earlier.get(node.id.as_str()) != Some(&shallow(node)))
            .map(|node| node.id.clone())
            .collect();
        if ids.is_empty() {
            continue;
        }
        let truncated = ids.len() > NODE_CAP;
        ids.truncate(NODE_CAP);
        out.push(json!({"screen": id, "ids": ids, "truncated": truncated}));
    }
    out
}
