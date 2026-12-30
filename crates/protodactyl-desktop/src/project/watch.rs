use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

const QUIET: Duration = Duration::from_millis(150);
const LONGEST: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Change {
    /// A JSON file of the project.
    Files,
    /// An image, icon or font, by its key.
    Asset(String),
    Report,
}

fn is_temporary(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.ends_with(".tmp")
        || name.ends_with(".protodactyl-tmp")
        || name.starts_with(".protodactyl-tmp-")
}

pub fn classify(design: &Path, path: &Path) -> Option<Change> {
    let relative = path.strip_prefix(design).ok()?;
    let names: Vec<&str> = relative
        .components()
        .map(|part| part.as_os_str().to_str())
        .collect::<Option<_>>()?;
    if names.iter().any(|name| is_temporary(name)) {
        return None;
    }
    match names.as_slice() {
        [".protodactyl", "reports" | "imports", _, ..] => Some(Change::Report),
        [".protodactyl", "history.json"] => Some(Change::Files),
        ["tokens.json" | "flows.json" | "protodactyl.json"] => Some(Change::Files),
        ["screens" | "components", name] if name.ends_with(".json") => Some(Change::Files),
        ["assets", _, ..] if !path.is_dir() => Some(Change::Asset(names.join("/"))),
        _ => None,
    }
}

type Signal = notify::Result<Event>;

fn changes(roots: &[PathBuf], signal: Signal) -> Vec<Change> {
    match signal {
        Ok(event) if matches!(event.kind, EventKind::Access(_)) => Vec::new(),
        Ok(event) if !event.paths.is_empty() => event
            .paths
            .iter()
            .filter_map(|path| roots.iter().find_map(|root| classify(root, path)))
            .collect(),
        _ => vec![Change::Files, Change::Report],
    }
}

/// Watches a design folder until it is dropped.
pub struct Watch {
    _watcher: RecommendedWatcher,
}

/// Collects changes until the folder is quiet, so one save arrives as one batch.
pub struct Batches {
    receiver: Receiver<Signal>,
    roots: Vec<PathBuf>,
}

pub fn watch(design: &Path) -> notify::Result<(Watch, Batches)> {
    let (sender, receiver) = channel();
    let mut watcher = notify::recommended_watcher(move |event| {
        let _ = sender.send(event);
    })?;
    watcher.watch(design, RecursiveMode::Recursive)?;
    let real = design.canonicalize().unwrap_or_else(|_| design.into());
    let batches = Batches {
        receiver,
        roots: vec![design.into(), real],
    };
    Ok((Watch { _watcher: watcher }, batches))
}

impl Batches {
    /// Blocks for the next batch; none once the watch is dropped.
    pub fn next(&self) -> Option<Vec<Change>> {
        let mut batch = Vec::new();
        while batch.is_empty() {
            batch = changes(&self.roots, self.receiver.recv().ok()?);
        }
        let started = Instant::now();
        while started.elapsed() < LONGEST {
            match self.receiver.recv_timeout(QUIET) {
                Ok(signal) => batch.extend(changes(&self.roots, signal)),
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return None,
            }
        }
        batch.sort();
        batch.dedup();
        Some(batch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_project_files_count() {
        let design = Path::new("/p/design");
        let of = |path: &str| classify(design, &design.join(path));
        assert_eq!(of("screens/home.json"), Some(Change::Files));
        assert_eq!(of("screens/home.json.tmp"), None);
        assert_eq!(of("screens/deep/home.json"), None);
        assert_eq!(of(".protodactyl/lock"), None);
        assert_eq!(
            of(".protodactyl/reports/20260101T000000Z-home/report.json"),
            Some(Change::Report)
        );
        assert_eq!(
            of("assets/images/a.png"),
            Some(Change::Asset("assets/images/a.png".into()))
        );
    }

    #[test]
    fn a_save_arrives_as_one_batch() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::create_dir(folder.path().join("screens")).unwrap();
        let (_watch, batches) = watch(folder.path()).unwrap();
        std::fs::write(folder.path().join("screens/a.json"), "{}").unwrap();
        std::fs::write(folder.path().join("tokens.json"), "{}").unwrap();
        assert_eq!(batches.next(), Some(vec![Change::Files]));
    }
}
