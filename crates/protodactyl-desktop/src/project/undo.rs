//! Undo for the edits of this window only. Other programs share the project's history, and
//! their changes stay unless they touched the same part of the design.

use crate::logic::target::cut_label;
use protodactyl_model::{ErrorCode, Project, ProtodactylError};
use protodactyl_ops::history::{self, EntryId, History, Way};
use protodactyl_ops::invert::narrow_inverse;
use protodactyl_ops::run::{HistorySource, Record, RunOutcome, WriteOpts, run_ops};
use protodactyl_ops::store::{ExpectRev, project_rev_on_disk};
use protodactyl_ops::{Op, apply_ops};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub const LIMIT: usize = 200;
type Revs = BTreeMap<String, Option<String>>;

/// One edit of this window, with what it takes to go back and forth.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub label: String,
    seq: u64,
    forward: Vec<Op>,
    inverse: Vec<Op>,
    after: Revs,
}

#[derive(Debug, Default)]
pub struct Steps {
    pub undo: Vec<Step>,
    pub redo: Vec<Step>,
}

fn verb(way: Way) -> &'static str {
    match way {
        Way::Undo => "undo",
        Way::Redo => "redo",
    }
}

pub fn write(
    root: &Path,
    ops: Vec<Op>,
    expect: ExpectRev,
    label: &str,
) -> Result<RunOutcome, ProtodactylError> {
    let options = WriteOpts {
        dry_run: false,
        expect_rev: Some(expect),
        replace_assets_prefixes: Vec::new(),
        restore: false,
        record: Some(Record {
            label: cut_label(label),
            source: HistorySource::Editor,
        }),
    };
    run_ops(root, ops, &options, &BTreeMap::new())
}

impl Step {
    /// The step that takes a write back, unless nothing was written.
    pub fn of(label: &str, forward: Vec<Op>, done: &RunOutcome) -> Option<Step> {
        let after = history::after_of(done.commit.as_ref()?);
        Some(Step {
            label: label.into(),
            seq: done.history_seq?,
            forward,
            inverse: done.inverse.clone(),
            after,
        })
        .filter(|step| !step.after.is_empty())
    }

    /// Whether this is what the shared history would step over next.
    fn is_next(&self, shared: &History, way: Way) -> bool {
        let top = match way {
            Way::Undo => shared.undo.last(),
            Way::Redo => shared.redo.last(),
        };
        top.is_some_and(|entry| {
            entry.seq == self.seq
                && entry.label == cut_label(&self.label)
                && entry.source == HistorySource::Editor
                && entry.after == self.after
        })
    }

    fn untouched(&self, design: &Path) -> bool {
        self.after.iter().all(|(path, rev)| {
            let bytes = std::fs::read(design.join(path)).ok();
            bytes.map(|bytes| protodactyl_model::rev(&bytes)) == *rev
        })
    }
}

fn applied(project: &Project, ops: &[Op]) -> Option<Project> {
    let mut next = project.clone();
    apply_ops(&mut next, ops).ok()?;
    Some(next)
}

fn differing(left: &Project, right: &Project) -> BTreeSet<String> {
    let (old, new) = (left.files(), right.files());
    let paths = old.keys().chain(new.keys());
    paths
        .filter(|path| old.get(*path) != new.get(*path))
        .cloned()
        .collect()
}

/// The files that ops replace whole; `None` when some op changes only part of a file.
fn replaced(ops: &[Op]) -> Option<BTreeSet<String>> {
    ops.iter()
        .map(|op| {
            Some(match op {
                Op::ScreenPut { screen } => format!("screens/{}.json", screen.id.as_str()),
                Op::ScreenRm { id, .. } => format!("screens/{id}.json"),
                Op::ComponentPut { component } => {
                    format!("components/{}.json", component.id.as_str())
                }
                Op::ComponentRm { id } => format!("components/{id}.json"),
                Op::TokensPut { .. } => "tokens.json".into(),
                Op::FlowsPut { .. } => "flows.json".into(),
                Op::ManifestPut { .. } => "protodactyl.json".into(),
                _ => return None,
            })
        })
        .collect()
}

/// The ops that change only what the step itself changed.
fn narrowed(current: &Project, step: &Step, way: Way) -> Option<Vec<Op>> {
    let whole = replaced(&step.inverse).filter(|files| !files.is_empty())?;
    let before = applied(current, &step.inverse)?;
    let after = applied(&before, &step.forward)?;
    let touched = differing(&before, &after);
    if touched.is_empty() || !touched.is_subset(&whole) {
        return None;
    }
    match way {
        Way::Undo => narrow_inverse(&before, &after, current),
        Way::Redo => narrow_inverse(&after, &before, current),
    }
}

/// Whether going one way and back again leaves the project as it is.
fn comes_back(current: &Project, there: &[Op], back: &[Op], after: &Revs) -> bool {
    let Some(middle) = applied(current, there) else {
        return false;
    };
    let touched = differing(current, &middle);
    if !touched.iter().all(|path| after.contains_key(path)) {
        return false;
    }
    let Some(last) = applied(&middle, back) else {
        return false;
    };
    differing(current, &last).is_disjoint(&touched)
}

fn cannot(design: &Path, current: &Project, step: &Step, way: Way) -> ProtodactylError {
    let mut files: Vec<String> = step
        .after
        .iter()
        .filter(|(path, rev)| {
            let bytes = std::fs::read(design.join(path)).ok();
            bytes.map(|bytes| protodactyl_model::rev(&bytes)) != **rev
        })
        .map(|(path, _)| path.clone())
        .collect();
    let ops = match way {
        Way::Undo => &step.inverse,
        Way::Redo => &step.forward,
    };
    if files.is_empty()
        && let Some(next) = applied(current, ops)
    {
        files = differing(current, &next).into_iter().collect();
    }
    let named = if files.is_empty() {
        "the project".into()
    } else {
        files.join(", ")
    };
    let what = match way {
        Way::Undo => "make the opposite change by hand",
        Way::Redo => "make the change again by hand",
    };
    ProtodactylError::new(
        ErrorCode::InvalidValue,
        format!(
            "can't {}: {named} changed since \"{}\"",
            verb(way),
            step.label
        ),
    )
    .with_hint(format!(
        "Another writer changed the same part of the design; {what}"
    ))
}

/// Takes one step, and returns the step that goes the other way.
pub fn take(root: &Path, step: &Step, way: Way) -> Result<Option<Step>, ProtodactylError> {
    let design = root.join("design");
    let expect = ExpectRev::Project(project_rev_on_disk(&design)?);
    let shared = history::load(&design).unwrap_or_default();
    if step.is_next(&shared, way) && step.untouched(&design) {
        let id = EntryId {
            seq: step.seq,
            label: cut_label(&step.label),
            after: step.after.clone(),
        };
        match way {
            Way::Undo => history::undo_expecting(root, &expect, &id)?,
            Way::Redo => history::redo_expecting(root, &expect, &id)?,
        };
        let shared = history::load(&design)?;
        let other = match way {
            Way::Undo => shared.redo.last(),
            Way::Redo => shared.undo.last(),
        };
        return Ok(other
            .filter(|entry| entry.seq == step.seq)
            .map(|entry| Step {
                inverse: match way {
                    Way::Undo => step.inverse.clone(),
                    Way::Redo => entry.inverse.clone(),
                },
                after: entry.after.clone(),
                ..step.clone()
            }));
    }
    let current = Project::load(root)?;
    let (there, back) = match way {
        Way::Undo => (&step.inverse, &step.forward),
        Way::Redo => (&step.forward, &step.inverse),
    };
    let ops = if step.untouched(&design) && comes_back(&current, there, back, &step.after) {
        there.clone()
    } else {
        narrowed(&current, step, way).ok_or_else(|| cannot(&design, &current, step, way))?
    };
    if ops.is_empty() {
        // Someone else already took it back; it can still be done again.
        let after: Revs = applied(&current, back)
            .map(|next| differing(&current, &next))
            .unwrap_or_default()
            .into_iter()
            .map(|path| {
                let bytes = std::fs::read(design.join(&path)).ok();
                (path, bytes.map(|bytes| protodactyl_model::rev(&bytes)))
            })
            .collect();
        let step = Step {
            after,
            ..step.clone()
        };
        return Ok(Some(step).filter(|step| !step.after.is_empty()));
    }
    let label = format!("{} {}", verb(way), step.label);
    let done = write(root, ops, expect, &label)?;
    let next = Step::of(&step.label, step.forward.clone(), &done);
    Ok(next.map(|next| Step {
        inverse: match way {
            Way::Undo => step.inverse.clone(),
            Way::Redo => next.inverse,
        },
        ..next
    }))
}
