use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;

use protodactyl_model::validate::{DiagCode, Diagnostic, Severity, validate};
use protodactyl_model::{ErrorCode, Project, ProtodactylError, Result};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::apply::apply_ops;
use crate::history;
use crate::invert::invert;
use crate::lock;
use crate::op::Op;
use crate::store::{
    CommitResult, ExpectRev, WritePlan, check_asset_key, check_expect, check_plan, commit, diff,
};

const ASSETS_PREFIX: &str = "assets/";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HistorySource {
    Cli,
    Editor,
}

#[derive(Debug, Clone)]
pub struct Record {
    pub label: String,
    pub source: HistorySource,
}

pub struct WriteOpts {
    pub dry_run: bool,
    pub expect_rev: Option<ExpectRev>,
    pub replace_assets_prefixes: Vec<String>,
    pub restore: bool,
    pub record: Option<Record>,
}

#[derive(Debug)]
pub struct RunOutcome {
    pub commit: Option<CommitResult>,
    pub diff: Option<String>,
    pub warnings: Vec<Diagnostic>,
    pub inverse: Vec<Op>,
    pub history_seq: Option<u64>,
}

type DiagnosticKey = (DiagCode, String, Option<String>, String);

fn diagnostic_key(d: &Diagnostic) -> DiagnosticKey {
    (d.code, d.file.clone(), d.at.clone(), d.message.clone())
}

fn errors_of(diagnostics: &[Diagnostic]) -> Vec<&Diagnostic> {
    diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect()
}

fn rejected(new_errors: Vec<Diagnostic>) -> ProtodactylError {
    let hint = new_errors
        .iter()
        .take(5)
        .map(|d| {
            let line = match &d.at {
                Some(at) => format!("{} {at}: {}", d.file, d.message),
                None => format!("{}: {}", d.file, d.message),
            };
            match &d.hint {
                Some(hint) => format!("{line} ({hint})"),
                None => line,
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    let code = if new_errors
        .iter()
        .all(|d| d.code == DiagCode::InvalidOverride)
    {
        ErrorCode::InvalidOverride
    } else {
        ErrorCode::ValidationFailed
    };
    ProtodactylError::new(
        code,
        format!(
            "change rejected: it would add {} validation error(s)",
            new_errors.len()
        ),
    )
    .with_hint(hint)
    .with_details(json!({"diagnostics": new_errors}))
}

fn asset_exists_error(key: &str) -> ProtodactylError {
    ProtodactylError::new(
        ErrorCode::InvalidValue,
        format!("asset {key:?} already exists with different content"),
    )
    .with_hint("asset exists; choose another name")
    .with_details(json!({"path": key}))
}

fn outside_assets_error(key: &str) -> ProtodactylError {
    ProtodactylError::new(
        ErrorCode::InvalidValue,
        format!("extra file {key:?} is not under assets/"),
    )
    .with_hint("extra files must be design-relative paths that start with \"assets/\"")
    .with_details(json!({"path": key}))
}

fn replace_prefixes(raw: &[String]) -> Result<Vec<String>> {
    let mut out = Vec::new();
    for item in raw {
        let mut prefix = item.clone();
        if !prefix.ends_with('/') {
            prefix.push('/');
        }
        if prefix.len() <= ASSETS_PREFIX.len() || !prefix.starts_with(ASSETS_PREFIX) {
            return Err(outside_assets_error(item));
        }
        out.push(prefix);
    }
    Ok(out)
}

fn new_asset_writes(
    design: &Path,
    extra_files: &BTreeMap<String, Vec<u8>>,
    replace: &[String],
) -> Result<BTreeMap<String, Vec<u8>>> {
    let replace = replace_prefixes(replace)?;
    let mut writes = BTreeMap::new();
    for (key, bytes) in extra_files {
        if key.len() <= ASSETS_PREFIX.len() || !key.starts_with(ASSETS_PREFIX) {
            return Err(outside_assets_error(key));
        }
        check_asset_key(key)?;
        let target = key
            .split('/')
            .fold(design.to_path_buf(), |path, segment| path.join(segment));
        match std::fs::read(&target) {
            Ok(existing) if &existing == bytes => {}
            Ok(_) if replace.iter().any(|p| key.starts_with(p.as_str())) => {
                writes.insert(key.clone(), bytes.clone());
            }
            Ok(_) => return Err(asset_exists_error(key)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                writes.insert(key.clone(), bytes.clone());
            }
            Err(error) => {
                return Err(ProtodactylError::new(
                    ErrorCode::Io,
                    format!("cannot read {}: {error}", target.display()),
                ));
            }
        }
    }
    Ok(writes)
}

fn binary_lines(writes: &BTreeMap<String, Vec<u8>>) -> String {
    writes
        .iter()
        .map(|(key, bytes)| {
            format!(
                "binary {key} ({} bytes)
",
                bytes.len()
            )
        })
        .collect()
}

fn inferred_type_warnings(project: &Project, ops: &[Op]) -> Vec<Diagnostic> {
    let mut created: HashSet<&str> = HashSet::new();
    let mut out = Vec::new();
    for op in ops {
        let Op::TokenSet {
            path, value, kind, ..
        } = op
        else {
            continue;
        };
        let new = project.tokens.get(path).is_none() && created.insert(path.as_str());
        if new && kind.is_none() && value.is_number() {
            out.push(Diagnostic {
                severity: Severity::Warning,
                details: None,
                code: DiagCode::TokenTypeInferred,
                file: "tokens.json".into(),
                at: Some(path.clone()),
                message: format!("token {path:?} was created as a dimension from a bare number"),
                hint: Some(
                    "pass type (dimension, number or fontWeight) to choose; protodactyl token set <path> <value> --type <type>"
                        .into(),
                ),
            });
        }
    }
    out
}

pub fn run_ops(
    root: &Path,
    ops: Vec<Op>,
    opts: &WriteOpts,
    extra_files: &BTreeMap<String, Vec<u8>>,
) -> Result<RunOutcome> {
    let design = root.join("design");
    let _lock = if opts.dry_run || !design.is_dir() {
        None
    } else {
        Some(lock::acquire(&design)?)
    };
    run_ops_locked(root, ops, opts, extra_files)
}

pub(crate) fn run_ops_locked(
    root: &Path,
    ops: Vec<Op>,
    opts: &WriteOpts,
    extra_files: &BTreeMap<String, Vec<u8>>,
) -> Result<RunOutcome> {
    let mut project = Project::load(root)?;
    let design = project.design_dir();
    if let Some(expect) = &opts.expect_rev {
        check_expect(&design, expect)?;
    }
    let asset_writes = new_asset_writes(&design, extra_files, &opts.replace_assets_prefixes)?;
    let before = project.files();
    let original = project.clone();
    let known: HashSet<DiagnosticKey> = errors_of(&validate(&project))
        .into_iter()
        .map(diagnostic_key)
        .collect();
    let inferred = inferred_type_warnings(&project, &ops);
    apply_ops(&mut project, &ops)?;
    project.pending_assets = extra_files
        .keys()
        .filter_map(|key| key.strip_prefix(ASSETS_PREFIX))
        .map(str::to_string)
        .collect::<BTreeSet<_>>();
    let mut diagnostics = validate(&project);
    diagnostics.extend(inferred);
    project.pending_assets.clear();
    let new_errors: Vec<Diagnostic> = errors_of(&diagnostics)
        .into_iter()
        .filter(|d| !known.contains(&diagnostic_key(d)))
        .cloned()
        .collect();
    if !new_errors.is_empty() && !opts.restore {
        return Err(rejected(new_errors));
    }
    let mut plan = WritePlan::between(&before, &project.files());
    check_plan(&plan)?;
    if opts.dry_run {
        let text = format!("{}{}", diff(&design, &plan), binary_lines(&asset_writes));
        return Ok(RunOutcome {
            commit: None,
            diff: Some(text),
            warnings: diagnostics,
            inverse: Vec::new(),
            history_seq: None,
        });
    }
    plan.writes.extend(asset_writes);
    let result = commit(&design, &plan, opts.expect_rev.as_ref())?;
    let mut warnings = diagnostics;
    let inverse = invert(&original, &project);
    let after = history::after_of(&result);
    let history_seq = match &opts.record {
        Some(record) if !after.is_empty() => {
            let assets = !extra_files.is_empty() || !opts.replace_assets_prefixes.is_empty();
            match history::record(&design, record, after, inverse.clone(), assets) {
                Ok(seq) => Some(seq),
                Err(reason) => {
                    warnings.push(history::not_recorded(&format!(
                        "so this write cannot be undone: {reason}"
                    )));
                    None
                }
            }
        }
        _ => None,
    };
    Ok(RunOutcome {
        commit: Some(result),
        diff: None,
        warnings,
        inverse,
        history_seq,
    })
}
