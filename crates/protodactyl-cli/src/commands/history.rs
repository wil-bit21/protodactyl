use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use protodactyl_model::Result;
use protodactyl_ops::history::{self, Entry, StepOutcome};
use serde_json::{Value, json};

use crate::cli::{HistoryArgs, StepArgs};
use crate::commands::common::{Reply, finish};
use crate::context::project_root;

fn step_reply(outcome: StepOutcome, key: &str, past: &str, dry_run: bool) -> Reply {
    let quoted: Vec<String> = outcome.labels.iter().map(|l| format!("\"{l}\"")).collect();
    let mut lines = Vec::new();
    if dry_run {
        lines.push(format!("dry run: would {past} {}", quoted.join(", ")));
        if let Some(diff) = &outcome.diff {
            lines.push(diff.trim_end().to_string());
        }
    } else {
        lines.push(format!("{past} {}", quoted.join(", ")));
        lines.extend(outcome.created.iter().map(|path| format!("created {path}")));
        lines.extend(
            outcome
                .changed
                .iter()
                .filter(|path| !outcome.created.contains(path))
                .map(|path| format!("changed {path}")),
        );
        lines.extend(outcome.removed.iter().map(|path| format!("removed {path}")));
    }
    lines.extend(outcome.notes.iter().map(|note| format!("note: {note}")));
    let mut data = json!({
        key: outcome.labels,
        "changed": outcome.changed,
        "created": outcome.created,
        "removed": outcome.removed,
        "projectRev": outcome.project_rev,
        "notes": outcome.notes,
    });
    if let Some(diff) = outcome.diff {
        data["diff"] = Value::String(diff);
    }
    Reply {
        warnings: outcome.warnings,
        ..Reply::new(data, lines.join("\n"))
    }
}

fn undo(project: Option<PathBuf>, args: StepArgs) -> Result<Reply> {
    let root = project_root(project)?;
    let outcome = history::undo(&root, args.steps, args.dry_run)?;
    Ok(step_reply(outcome, "undone", "undid", args.dry_run))
}

fn redo(project: Option<PathBuf>, args: StepArgs) -> Result<Reply> {
    let root = project_root(project)?;
    let outcome = history::redo(&root, args.steps, args.dry_run)?;
    Ok(step_reply(outcome, "redone", "redid", args.dry_run))
}

pub fn run_undo(json: bool, project: Option<PathBuf>, args: StepArgs) -> i32 {
    finish(json, undo(project, args))
}

pub fn run_redo(json: bool, project: Option<PathBuf>, args: StepArgs) -> i32 {
    finish(json, redo(project, args))
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn ago(at_ms: u64, now: u64) -> String {
    let secs = now.saturating_sub(at_ms) / 1000;
    match secs {
        0..=59 => format!("{secs}s ago"),
        60..=3599 => format!("{}m ago", secs / 60),
        3600..=86_399 => format!("{}h ago", secs / 3600),
        _ => format!("{}d ago", secs / 86_400),
    }
}

fn entry_json(entry: &Entry) -> Value {
    json!({
        "seq": entry.seq,
        "label": entry.label,
        "source": entry.source,
        "atMs": entry.at_ms,
        "files": entry.after.keys().collect::<Vec<_>>(),
    })
}

fn entry_line(entry: &Entry, now: u64) -> String {
    let source = serde_json::to_value(entry.source)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default();
    format!(
        "  #{} {}  ({source}, {}, {})",
        entry.seq,
        entry.label,
        ago(entry.at_ms, now),
        entry.after.keys().cloned().collect::<Vec<_>>().join(", ")
    )
}

fn list(project: Option<PathBuf>, args: HistoryArgs) -> Result<Reply> {
    let root = project_root(project)?;
    let loaded = history::load(&root.join("design"))?;
    let newest_first =
        |stack: &[Entry]| -> Vec<Entry> { stack.iter().rev().take(args.limit).cloned().collect() };
    let undo = newest_first(&loaded.undo);
    let redo = newest_first(&loaded.redo);
    let now = now_ms();
    let mut lines = Vec::new();
    if undo.is_empty() && redo.is_empty() {
        lines.push(
            "no history yet: every write from the CLI or the editor is recorded here".to_string(),
        );
    }
    if !undo.is_empty() {
        lines.push("undo (newest first, `protodactyl undo` takes the first):".to_string());
        lines.extend(undo.iter().map(|e| entry_line(e, now)));
    }
    if !redo.is_empty() {
        lines.push("redo (`protodactyl redo` takes the first):".to_string());
        lines.extend(redo.iter().map(|e| entry_line(e, now)));
    }
    let data = json!({
        "undo": undo.iter().map(entry_json).collect::<Vec<_>>(),
        "redo": redo.iter().map(entry_json).collect::<Vec<_>>(),
        "undoTotal": loaded.undo.len(),
        "redoTotal": loaded.redo.len(),
    });
    Ok(Reply::new(data, lines.join("\n")))
}

pub fn run_history(json: bool, project: Option<PathBuf>, args: HistoryArgs) -> i32 {
    finish(json, list(project, args))
}
