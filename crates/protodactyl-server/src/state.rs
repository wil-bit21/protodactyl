use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::Instant;

use axum::body::Bytes;
use protodactyl_model::project::Project;
use serde_json::Value;
use tokio::sync::{broadcast, watch};

pub type RecentOps = Vec<(Instant, BTreeSet<String>, String)>;

pub type HistoryMark = (bool, u64, u64);

#[derive(Debug, Clone, Default)]
pub struct Listing {
    pub reports: Vec<Value>,
    pub imports: Vec<Value>,
    pub skipped_reports: usize,
    pub skipped_imports: usize,
}

pub struct Snapshot {
    pub project: Project,
    pub rev: String,
    pub listing: Arc<Listing>,
    pub body: OnceLock<std::result::Result<Bytes, String>>,
}

pub fn absolute_in(base: &Path, root: &Path) -> PathBuf {
    let mut joined = if root.is_absolute() {
        root.to_path_buf()
    } else {
        base.join(root)
    };
    if !joined.is_absolute() {
        joined = std::path::absolute(&joined).unwrap_or(joined);
    }
    let mut clean = PathBuf::new();
    for part in joined.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                if !clean.pop() {
                    clean.push(part);
                }
            }
            other => clean.push(other),
        }
    }
    clean
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidFile {
    pub file: String,
    pub message: String,
}

#[derive(Clone)]
pub struct AppState {
    pub root: Arc<PathBuf>,
    pub token: Arc<str>,
    pub port: u16,
    pub events: broadcast::Sender<Arc<str>>,
    pub snapshot: Arc<RwLock<Option<Arc<Snapshot>>>>,
    pub watching: Arc<AtomicBool>,
    pub recent_ops: Arc<Mutex<RecentOps>>,
    pub seen_ahead: Arc<AtomicBool>,
    pub shutdown: Arc<watch::Sender<bool>>,
    pub invalid: Arc<Mutex<Vec<InvalidFile>>>,
    pub commands: Arc<Value>,
    pub write_lock: Arc<Mutex<()>>,
    pub history_seen: Arc<Mutex<Option<BTreeSet<HistoryMark>>>>,
    pub lock_wait: Option<std::time::Duration>,
}

impl AppState {
    pub fn new(root: PathBuf, token: impl Into<Arc<str>>, port: u16) -> Self {
        let base = std::env::current_dir().unwrap_or_default();
        Self::new_in(&base, root, token, port)
    }

    pub fn new_in(base: &Path, root: PathBuf, token: impl Into<Arc<str>>, port: u16) -> Self {
        let (events, _) = broadcast::channel(64);
        Self {
            root: Arc::new(absolute_in(base, &root)),
            token: token.into(),
            port,
            events,
            snapshot: Arc::new(RwLock::new(None)),
            watching: Arc::new(AtomicBool::new(false)),
            recent_ops: Arc::new(Mutex::new(Vec::new())),
            seen_ahead: Arc::new(AtomicBool::new(false)),
            shutdown: Arc::new(watch::channel(false).0),
            invalid: Arc::new(Mutex::new(Vec::new())),
            commands: Arc::new(Value::Array(Vec::new())),
            write_lock: Arc::new(Mutex::new(())),
            history_seen: Arc::new(Mutex::new(None)),
            lock_wait: None,
        }
    }

    pub fn with_commands(mut self, commands: Value) -> Self {
        if commands.is_array() {
            self.commands = Arc::new(commands);
        }
        self
    }

    pub fn with_lock_wait(mut self, wait: std::time::Duration) -> Self {
        self.lock_wait = Some(wait);
        self
    }

    pub fn write_guard(&self) -> std::sync::MutexGuard<'_, ()> {
        self.write_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn signal_shutdown(&self) {
        self.shutdown.send_replace(true);
    }

    pub fn design_dir(&self) -> PathBuf {
        self.root.join("design")
    }

    pub fn cached(&self) -> Option<Arc<Snapshot>> {
        self.snapshot
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    pub fn store(&self, snapshot: Arc<Snapshot>) {
        *self
            .snapshot
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(snapshot);
    }

    pub fn set_invalid(&self, files: Vec<InvalidFile>) {
        *self
            .invalid
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = files;
    }

    pub fn invalid_files(&self) -> Vec<InvalidFile> {
        self.invalid
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    pub fn note_seen_ahead(&self) {
        self.seen_ahead.store(true, Ordering::SeqCst);
    }

    pub fn take_seen_ahead(&self) -> bool {
        self.seen_ahead.swap(false, Ordering::SeqCst)
    }

    pub fn note_ops(&self, changed: BTreeSet<String>, label: impl Into<String>) {
        self.note_seen_ahead();
        let mut recent = self
            .recent_ops
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let now = Instant::now();
        recent.retain(|(at, _, _)| now.duration_since(*at) < std::time::Duration::from_secs(10));
        recent.push((now, changed, label.into()));
    }
}
