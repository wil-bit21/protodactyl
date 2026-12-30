use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::str::FromStr;
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Path as UrlPath, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use protodactyl_context::{ExportTarget, build_context, name_collisions};
use protodactyl_model::error::{ErrorCode, ProtodactylError, Result};
use protodactyl_model::id::ScreenRef;
use protodactyl_model::project::Project;
use protodactyl_model::validate::{
    DiagCode, Diagnostic, Severity, validate as validate_diagnostics,
};
use protodactyl_model::{DiskAssets, builtin_devices, project_rev, rev};
use protodactyl_ops::history::{self, Way};
use protodactyl_ops::invert::narrow_inverse;
use protodactyl_ops::lock;
use protodactyl_ops::run::{HistorySource, Record, WriteOpts, run_ops};
use protodactyl_ops::store::{ExpectRev, project_rev_on_disk, read_disk};
use protodactyl_ops::{Op, apply_ops, snippets};
use serde_json::{Map, Value, json};

use crate::assets::bytes_response;
use crate::state::{AppState, Listing, Snapshot};

const ICON_LIMIT_DEFAULT: usize = 50;
const ICON_LIMIT_MAX: usize = 200;
const HISTORY_LIMIT_DEFAULT: usize = 50;
const LABEL_MAX: usize = 80;

pub fn is_report_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    let stamp_ok = bytes.len() > 17
        && bytes[..8].iter().all(u8::is_ascii_digit)
        && bytes[8] == b'T'
        && bytes[9..15].iter().all(u8::is_ascii_digit)
        && bytes[15] == b'Z'
        && bytes[16] == b'-';
    stamp_ok
        && bytes[17..]
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'@'))
}

const SNAPSHOT_ATTEMPTS: usize = 8;

pub fn is_summary_name(name: &str) -> bool {
    match name.get(17..) {
        Some(rest) => (rest == "all" || rest.starts_with("all-")) && !rest.contains('@'),
        None => false,
    }
}

pub fn build_listing(design: &Path) -> Listing {
    let (reports, skipped_reports) = list_folders(
        design,
        "reports",
        &["screen", "state", "target", "created", "summary"],
        true,
    );
    let (imports, skipped_imports) = list_folders(design, "imports", &["screen", "created"], false);
    Listing {
        reports,
        imports,
        skipped_reports,
        skipped_imports,
    }
}

pub fn load_snapshot(root: &Path) -> Result<Snapshot> {
    load_snapshot_with(root, &mut |_| {})
}

pub fn load_snapshot_keeping(root: &Path, listing: Option<Arc<Listing>>) -> Result<Snapshot> {
    load_snapshot_inner(root, &mut |_| {}, listing)
}

pub fn load_snapshot_with(root: &Path, between: &mut dyn FnMut(usize)) -> Result<Snapshot> {
    load_snapshot_inner(root, between, None)
}

fn load_snapshot_inner(
    root: &Path,
    between: &mut dyn FnMut(usize),
    keep: Option<Arc<Listing>>,
) -> Result<Snapshot> {
    let design = root.join("design");
    for attempt in 0..SNAPSHOT_ATTEMPTS {
        let files = read_disk(&design)?;
        between(attempt);
        let project = Project::load(root)?;
        let agrees = project
            .original
            .iter()
            .all(|(key, bytes)| files.get(key) == Some(bytes));
        if agrees {
            let listing = keep
                .clone()
                .unwrap_or_else(|| Arc::new(build_listing(&root.join("design"))));
            return Ok(Snapshot {
                project,
                rev: project_rev(&files),
                listing,
                body: std::sync::OnceLock::new(),
            });
        }
    }
    Err(ProtodactylError::new(
        ErrorCode::Io,
        "the design folder kept changing while it was being read",
    ))
}

const FRESH_LOCK_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

fn load_fresh(state: &AppState, cached: &Snapshot) -> Result<Snapshot> {
    let design = state.design_dir();
    let _hold = lock::acquire_within(&design, FRESH_LOCK_WAIT)?;
    load_snapshot_keeping(&state.root, Some(cached.listing.clone()))
}

fn up_to_date(state: &AppState, cached: Arc<Snapshot>) -> Arc<Snapshot> {
    match project_rev_on_disk(&state.design_dir()) {
        Ok(rev) if rev == cached.rev => cached,
        _ => match load_fresh(state, &cached) {
            Ok(snapshot) => {
                if snapshot.rev != cached.rev {
                    state.note_seen_ahead();
                }
                Arc::new(snapshot)
            }
            Err(_) => cached,
        },
    }
}

pub fn current(state: &AppState) -> Result<Arc<Snapshot>> {
    use std::sync::atomic::Ordering;
    if state.watching.load(Ordering::SeqCst)
        && let Some(snapshot) = state.cached()
    {
        return Ok(up_to_date(state, snapshot));
    }
    match load_snapshot(&state.root) {
        Ok(snapshot) => {
            let snapshot = Arc::new(snapshot);
            state.store(snapshot.clone());
            Ok(snapshot)
        }
        Err(error) => state.cached().ok_or(error),
    }
}

fn status_of(code: ErrorCode) -> StatusCode {
    match code {
        ErrorCode::RevConflict => StatusCode::CONFLICT,
        ErrorCode::ScreenNotFound
        | ErrorCode::StateNotFound
        | ErrorCode::NodeNotFound
        | ErrorCode::TokenNotFound
        | ErrorCode::ComponentNotFound
        | ErrorCode::DeviceNotFound => StatusCode::NOT_FOUND,
        ErrorCode::Io | ErrorCode::Internal | ErrorCode::NoProject => {
            StatusCode::INTERNAL_SERVER_ERROR
        }
        _ => StatusCode::BAD_REQUEST,
    }
}

fn failure(status: StatusCode, error: &ProtodactylError) -> Response {
    (status, axum::Json(json!({"ok": false, "error": error}))).into_response()
}

fn is_write_locked(error: &ProtodactylError) -> bool {
    error.code == ErrorCode::Io
        && error
            .details
            .as_ref()
            .and_then(|details| details.get("reason"))
            .and_then(Value::as_str)
            == Some("write_locked")
}

fn error_response(error: &ProtodactylError) -> Response {
    if is_write_locked(error) {
        return failure(StatusCode::SERVICE_UNAVAILABLE, error);
    }
    failure(status_of(error.code), error)
}

fn internal(message: impl std::fmt::Display) -> ProtodactylError {
    ProtodactylError::new(ErrorCode::Internal, message.to_string())
}

fn invalid(message: impl Into<String>) -> ProtodactylError {
    ProtodactylError::new(ErrorCode::InvalidValue, message)
}

fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

fn list_folders(
    design: &Path,
    folder: &str,
    pick: &[&str],
    skip_summaries: bool,
) -> (Vec<Value>, usize) {
    let dir = design.join(".protodactyl").join(folder);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return (Vec::new(), 0);
    };
    let mut names: Vec<String> = entries
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| {
            is_report_name(name)
                && !name.ends_with(".tmp")
                && !(skip_summaries && is_summary_name(name))
        })
        .collect();
    names.sort();
    names.reverse();
    let mut found = Vec::new();
    let mut skipped = 0;
    for name in names {
        let file = dir.join(&name).join("report.json");
        if !file.is_file() {
            continue;
        }
        match read_json(&file) {
            Some(Value::Object(report)) => {
                let mut entry = Map::new();
                entry.insert("dir".to_string(), json!(name));
                for key in pick {
                    entry.insert(
                        (*key).to_string(),
                        report.get(*key).cloned().unwrap_or(Value::Null),
                    );
                }
                found.push(Value::Object(entry));
            }
            _ => skipped += 1,
        }
    }
    (found, skipped)
}

fn to_value<T: serde::Serialize>(value: &T) -> Result<Value> {
    serde_json::to_value(value).map_err(internal)
}

/// Windows marks long paths with a prefix that means nothing to a reader.
fn shown_path(path: &Path) -> String {
    let text = path.display().to_string();
    match text.strip_prefix(r"\\?\UNC\") {
        Some(share) => format!(r"\\{share}"),
        None => text.strip_prefix(r"\\?\").unwrap_or(&text).to_string(),
    }
}

fn project_json(snapshot: &Snapshot) -> Result<Value> {
    let project = &snapshot.project;
    let mut screens = Map::new();
    for (id, screen) in &project.screens {
        screens.insert(id.clone(), to_value(screen)?);
    }
    let mut components = Map::new();
    for (id, component) in &project.components {
        components.insert(id.clone(), to_value(component)?);
    }
    let mut files = Map::new();
    for (path, bytes) in &project.original {
        if let Ok(value) = serde_json::from_slice::<Value>(bytes) {
            files.insert(path.clone(), value);
        }
    }
    let mut file_revs = Map::new();
    for key in files.keys() {
        if let Some(bytes) = project.original.get(key) {
            file_revs.insert(key.clone(), json!(rev(bytes)));
        }
    }
    let listing = &snapshot.listing;
    Ok(json!({
        "projectRev": snapshot.rev,
        "folder": shown_path(&project.root),
        "manifest": to_value(&project.manifest)?,
        "tokens": project.tokens.to_json(),
        "screens": screens,
        "components": components,
        "flows": to_value(&project.flows)?,
        "files": files,
        "fileRevs": file_revs,
        "reports": listing.reports,
        "imports": listing.imports,
        "skipped": {"reports": listing.skipped_reports, "imports": listing.skipped_imports},
    }))
}

pub fn project_body(snapshot: &Snapshot) -> Result<Bytes> {
    snapshot
        .body
        .get_or_init(|| {
            project_json(snapshot)
                .and_then(|value| serde_json::to_vec(&value).map_err(internal))
                .map(Bytes::from)
                .map_err(|error| error.message)
        })
        .clone()
        .map_err(|message| ProtodactylError::new(ErrorCode::Internal, message))
}

pub async fn project(State(state): State<AppState>) -> Response {
    let result = tokio::task::spawn_blocking(move || {
        let snapshot = current(&state)?;
        project_body(&snapshot)
    })
    .await;
    match result {
        Ok(Ok(bytes)) => bytes_response("application/json", bytes.to_vec()),
        Ok(Err(error)) => error_response(&error),
        Err(error) => error_response(&internal(error)),
    }
}

fn context_for(state: &AppState, screen: &str, query: &HashMap<String, String>) -> Result<Value> {
    let snapshot = current(state)?;
    let project = &snapshot.project;
    let target = match query.get("target").filter(|raw| !raw.is_empty()) {
        Some(raw) => ExportTarget::from_str(raw)?,
        None => project
            .manifest
            .targets
            .first()
            .copied()
            .map(ExportTarget::from)
            .ok_or_else(|| {
                ProtodactylError::new(
                    ErrorCode::Usage,
                    "no target: pass ?target=flutter|compose|rn|web",
                )
            })?,
    };
    let reference = match query.get("state").filter(|raw| !raw.is_empty()) {
        Some(name) => ScreenRef::parse(&format!("{screen}@{name}"))?,
        None => ScreenRef::parse(screen)?,
    };
    let mode = query.get("mode").filter(|raw| !raw.is_empty());
    let assets = DiskAssets::new(project.design_dir());
    let bundle = build_context(
        project,
        &reference,
        target,
        mode.map(String::as_str),
        &assets,
    )?;
    to_value(&bundle)
}

pub async fn context(
    State(state): State<AppState>,
    UrlPath(screen): UrlPath<String>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let result = tokio::task::spawn_blocking(move || context_for(&state, &screen, &query)).await;
    match result {
        Ok(Ok(value)) => axum::Json(value).into_response(),
        Ok(Err(error)) => error_response(&error),
        Err(error) => error_response(&internal(error)),
    }
}

fn parse_expect(value: Option<&Value>) -> Result<Option<ExpectRev>> {
    let Some(value) = value.filter(|value| !value.is_null()) else {
        return Ok(None);
    };
    let text = |key: &str| value.get(key).and_then(Value::as_str).map(str::to_string);
    if let Some(project) = text("project") {
        return Ok(Some(ExpectRev::Project(project)));
    }
    match (text("file"), text("path")) {
        (Some(rev), Some(path)) => Ok(Some(ExpectRev::File { path, rev })),
        _ => Err(invalid(
            "expectRev must be {\"project\": rev} or {\"file\": rev, \"path\": file}",
        )),
    }
}

fn ops_field(body: &Value, field: &str) -> Result<Vec<Op>> {
    let list = body
        .get(field)
        .and_then(Value::as_array)
        .ok_or_else(|| invalid(format!("body needs {field:?} as a list of ops")))?;
    list.iter()
        .map(|op| {
            serde_json::from_value::<Op>(op.clone()).map_err(|error| invalid(error.to_string()))
        })
        .collect()
}

fn parse_ops(body: &Value) -> Result<Vec<Op>> {
    if !body.get("ops").is_some_and(Value::is_array) {
        return Err(invalid("body must be {\"ops\": [...], \"expectRev\": ...}"));
    }
    ops_field(body, "ops")
}

fn label_of(body: &Value) -> String {
    body.get("label")
        .and_then(Value::as_str)
        .map(|label| label.chars().take(LABEL_MAX).collect::<String>())
        .filter(|label| !label.trim().is_empty())
        .unwrap_or_else(|| "editor edit".to_string())
}

fn prefixed(verb: &str, label: &str) -> String {
    format!("{verb} {label}").chars().take(LABEL_MAX).collect()
}

fn with_current_rev(state: &AppState, mut error: ProtodactylError) -> ProtodactylError {
    if error.code != ErrorCode::RevConflict {
        return error;
    }
    let current = project_rev_on_disk(&state.design_dir()).unwrap_or_default();
    let mut details = match error.details.take() {
        Some(Value::Object(map)) => map,
        _ => Map::new(),
    };
    details.insert("current".to_string(), json!({"projectRev": current}));
    error.details = Some(Value::Object(details));
    error
}

struct Reply {
    data: Value,
    warnings: Vec<Diagnostic>,
}

struct Parts<'a> {
    via: &'a str,
    label: &'a str,
    revs: BTreeMap<String, String>,
    changed: BTreeSet<String>,
    project_rev: String,
    opposite: Option<(&'static str, Value)>,
    warnings: Vec<Diagnostic>,
}

struct Follow {
    key: &'static str,
    seq: Option<u64>,
    label: String,
    forward: Vec<Op>,
    inverse: Option<Vec<Op>>,
}

fn body_of(
    seq: u64,
    label: &str,
    forward: &[Op],
    inverse: &[Op],
    after: &BTreeMap<String, Option<String>>,
) -> Value {
    json!({
        "seq": seq,
        "label": label,
        "forward": forward,
        "inverse": inverse,
        "after": after,
    })
}

fn follow_body(
    follow: &Follow,
    history_seq: Option<u64>,
    inverse: &[Op],
    after: &BTreeMap<String, Option<String>>,
) -> Value {
    match history_seq.or(follow.seq) {
        Some(seq) if !after.is_empty() => body_of(
            seq,
            &follow.label,
            &follow.forward,
            follow.inverse.as_deref().unwrap_or(inverse),
            after,
        ),
        _ => Value::Null,
    }
}

fn reply_for(state: &AppState, parts: Parts) -> Result<Reply> {
    let file_revs: BTreeMap<String, String> = parts
        .revs
        .into_iter()
        .filter(|(path, _)| parts.changed.contains(path))
        .collect();
    if !parts.changed.is_empty() {
        state.note_ops(parts.changed.clone(), parts.label);
    }
    let mut data = json!({
        "projectRev": parts.project_rev,
        "changed": parts.changed,
        "fileRevs": file_revs,
        "via": parts.via,
    });
    if let Some((key, body)) = parts.opposite {
        data[key] = body;
    }
    Ok(Reply {
        data,
        warnings: parts.warnings,
    })
}

fn write_ops(
    state: &AppState,
    ops: Vec<Op>,
    expect_rev: Option<ExpectRev>,
    label: String,
    via: &str,
    follow: Follow,
) -> Result<Reply> {
    let options = WriteOpts {
        dry_run: false,
        expect_rev,
        replace_assets_prefixes: Vec::new(),
        restore: false,
        record: Some(Record {
            label: label.clone(),
            source: HistorySource::Editor,
        }),
    };
    let outcome = lock::with_wait(state.lock_wait, || {
        run_ops(&state.root, ops, &options, &BTreeMap::new())
    })
    .map_err(|error| with_current_rev(state, error))?;
    match outcome.commit {
        Some(commit) => {
            let changed: BTreeSet<String> = commit
                .created
                .iter()
                .chain(&commit.changed)
                .chain(&commit.removed)
                .cloned()
                .collect();
            let after = history::after_of(&commit);
            let opposite = Some((
                follow.key,
                follow_body(&follow, outcome.history_seq, &outcome.inverse, &after),
            ));
            reply_for(
                state,
                Parts {
                    via,
                    label: &label,
                    revs: commit.revs.clone(),
                    changed,
                    project_rev: commit.project_rev,
                    opposite,
                    warnings: outcome.warnings,
                },
            )
        }
        None => reply_for(
            state,
            Parts {
                via,
                label: &label,
                revs: BTreeMap::new(),
                changed: BTreeSet::new(),
                project_rev: project_rev_on_disk(&state.design_dir())?,
                opposite: Some((follow.key, Value::Null)),
                warnings: outcome.warnings,
            },
        ),
    }
}

fn apply(state: &AppState, body: Value) -> Result<Reply> {
    let ops = parse_ops(&body)?;
    let expect_rev = parse_expect(body.get("expectRev"))?;
    let _guard = state.write_guard();
    let label = label_of(&body);
    let follow = Follow {
        key: "undo",
        seq: None,
        label: label.clone(),
        forward: ops.clone(),
        inverse: None,
    };
    write_ops(state, ops, expect_rev, label, "ops", follow)
}

fn seq_of(body: &Value) -> Result<u64> {
    body.get("seq")
        .and_then(Value::as_u64)
        .ok_or_else(|| invalid("body needs \"seq\" as the history number of the entry"))
}

fn check_design_file(path: &str) -> Result<()> {
    let name_ok = |name: &str| {
        !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
    };
    let known = matches!(path, "protodactyl.json" | "tokens.json" | "flows.json")
        || ["screens/", "components/"].iter().any(|prefix| {
            path.strip_prefix(prefix)
                .and_then(|rest| rest.strip_suffix(".json"))
                .is_some_and(name_ok)
        });
    if known {
        Ok(())
    } else {
        Err(invalid(format!("{path:?} is not a design file")))
    }
}

fn after_field(body: &Value) -> Result<BTreeMap<String, Option<String>>> {
    let map = body
        .get("after")
        .and_then(Value::as_object)
        .ok_or_else(|| invalid("body needs \"after\" as {file: rev or null}"))?;
    let mut out = BTreeMap::new();
    for (path, value) in map {
        check_design_file(path)?;
        let rev = match value {
            Value::Null => None,
            Value::String(text) => Some(text.clone()),
            _ => return Err(invalid("\"after\" values must be a rev string or null")),
        };
        out.insert(path.clone(), rev);
    }
    Ok(out)
}

fn disk_rev(design: &Path, path: &str) -> Option<String> {
    file_rev(&design.join(path))
}

fn shared_reply(
    state: &AppState,
    outcome: history::StepOutcome,
    way: Way,
    seq: u64,
    label: &str,
    follow: Follow,
) -> Result<Reply> {
    let design = state.design_dir();
    let loaded = history::load(&design)?;
    let entry = match way {
        Way::Undo => loaded.redo.iter(),
        Way::Redo => loaded.undo.iter(),
    }
    .rev()
    .find(|entry| entry.seq == seq && entry.label == label)
    .cloned();
    let (after, inverse) = entry
        .map(|entry| (entry.after, entry.inverse))
        .unwrap_or_default();
    let revs: BTreeMap<String, String> = after
        .iter()
        .filter_map(|(path, rev)| rev.clone().map(|rev| (path.clone(), rev)))
        .collect();
    let changed: BTreeSet<String> = outcome
        .changed
        .iter()
        .chain(&outcome.created)
        .chain(&outcome.removed)
        .cloned()
        .collect();
    let verb = match way {
        Way::Undo => "undo",
        Way::Redo => "redo",
    };
    let shown = prefixed(verb, label);
    let opposite = Some((
        follow.key,
        follow_body(&follow, Some(seq), &inverse, &after),
    ));
    reply_for(
        state,
        Parts {
            via: "history",
            label: &shown,
            revs,
            changed,
            project_rev: outcome.project_rev,
            opposite,
            warnings: outcome.warnings,
        },
    )
}

fn whole_file_ops(ops: &[Op]) -> bool {
    !ops.is_empty()
        && ops.iter().all(|op| {
            matches!(
                op,
                Op::ScreenPut { .. }
                    | Op::ComponentPut { .. }
                    | Op::TokensPut { .. }
                    | Op::FlowsPut { .. }
                    | Op::ManifestPut { .. }
                    | Op::ScreenRm { .. }
                    | Op::ComponentRm { .. }
            )
        })
}

fn whole_file_paths(ops: &[Op]) -> BTreeSet<String> {
    ops.iter()
        .filter_map(|op| match op {
            Op::ScreenPut { screen } => Some(format!("screens/{}.json", screen.id.as_str())),
            Op::ScreenRm { id, .. } => Some(format!("screens/{id}.json")),
            Op::ComponentPut { component } => {
                Some(format!("components/{}.json", component.id.as_str()))
            }
            Op::ComponentRm { id } => Some(format!("components/{id}.json")),
            Op::TokensPut { .. } => Some("tokens.json".to_string()),
            Op::FlowsPut { .. } => Some("flows.json".to_string()),
            Op::ManifestPut { .. } => Some("protodactyl.json".to_string()),
            _ => None,
        })
        .collect()
}

fn differing_files(left: &Project, right: &Project) -> BTreeSet<String> {
    let (old, new) = (left.files(), right.files());
    old.keys()
        .chain(new.keys())
        .filter(|path| old.get(*path) != new.get(*path))
        .cloned()
        .collect()
}

fn applied(current: &Project, ops: &[Op]) -> Option<Project> {
    let mut next = current.clone();
    apply_ops(&mut next, ops).ok()?;
    Some(next)
}

fn files_changed_by(current: &Project, ops: &[Op]) -> Vec<String> {
    applied(current, ops)
        .map(|next| differing_files(current, &next).into_iter().collect())
        .unwrap_or_default()
}

fn replays(
    current: &Project,
    first: &[Op],
    second: &[Op],
    after: &BTreeMap<String, Option<String>>,
) -> bool {
    let Some(middle) = applied(current, first) else {
        return false;
    };
    let touched = differing_files(current, &middle);
    if !touched.iter().all(|path| after.contains_key(path)) {
        return false;
    }
    let Some(last) = applied(&middle, second) else {
        return false;
    };
    let (start, end) = (current.files(), last.files());
    touched.iter().all(|path| start.get(path) == end.get(path))
}

fn narrowed_redo(current: &Project, inverse: &[Op], forward: &[Op]) -> Option<Vec<Op>> {
    if !whole_file_ops(inverse) {
        return None;
    }
    let undone = applied(current, inverse)?;
    let redone = applied(&undone, forward)?;
    let touched = differing_files(&undone, &redone);
    if touched.is_empty() || !touched.is_subset(&whole_file_paths(inverse)) {
        return None;
    }
    narrow_inverse(&redone, &undone, current)
}

fn narrowed(current: &Project, inverse: &[Op], forward: &[Op]) -> Option<Vec<Op>> {
    if !whole_file_ops(inverse) {
        return None;
    }
    let before = applied(current, inverse)?;
    let after = applied(&before, forward)?;
    let touched = differing_files(&before, &after);
    if touched.is_empty() || !touched.is_subset(&whole_file_paths(inverse)) {
        return None;
    }
    narrow_inverse(&before, &after, current)
}

fn cannot_undo(state: &AppState, files: &[String], label: &str) -> ProtodactylError {
    with_current_rev(
        state,
        ProtodactylError::new(
            ErrorCode::RevConflict,
            format!("can't undo: {} changed since \"{label}\"", files.join(", ")),
        )
        .with_hint(
            "another writer changed the same part of the design; make the opposite change by hand",
        )
        .with_details(json!({"files": files})),
    )
}

enum Failure {
    Raced(ProtodactylError),
    Error(ProtodactylError),
}

impl From<ProtodactylError> for Failure {
    fn from(error: ProtodactylError) -> Self {
        Failure::Error(error)
    }
}

type Step = std::result::Result<Reply, Failure>;

fn conditional(error: ProtodactylError) -> Failure {
    if error.code == ErrorCode::RevConflict {
        Failure::Raced(error)
    } else {
        Failure::Error(error)
    }
}

fn twice(mut attempt: impl FnMut(usize) -> Step) -> Result<Reply> {
    match attempt(0) {
        Ok(reply) => Ok(reply),
        Err(Failure::Error(error)) => Err(error),
        Err(Failure::Raced(_)) => match attempt(1) {
            Ok(reply) => Ok(reply),
            Err(Failure::Error(error) | Failure::Raced(error)) => Err(error),
        },
    }
}

struct UndoRequest {
    seq: u64,
    label: String,
    forward: Vec<Op>,
    inverse: Vec<Op>,
    after: BTreeMap<String, Option<String>>,
}

struct RedoRequest {
    seq: u64,
    label: String,
    forward: Vec<Op>,
    inverse: Option<Vec<Op>>,
    after: Option<BTreeMap<String, Option<String>>>,
}

fn nonempty(ops: Vec<Op>, field: &str) -> Result<Vec<Op>> {
    if ops.is_empty() {
        Err(invalid(format!("{field:?} must hold at least one op")))
    } else {
        Ok(ops)
    }
}

fn undo_request(body: &Value) -> Result<UndoRequest> {
    let after = after_field(body)?;
    if after.is_empty() {
        return Err(invalid("\"after\" must name at least one file"));
    }
    Ok(UndoRequest {
        seq: seq_of(body)?,
        label: label_of(body),
        forward: nonempty(ops_field(body, "forward")?, "forward")?,
        inverse: nonempty(ops_field(body, "inverse")?, "inverse")?,
        after,
    })
}

fn redo_request(body: &Value) -> Result<RedoRequest> {
    let after = match body.get("after") {
        None | Some(Value::Null) => None,
        Some(_) => Some(after_field(body)?),
    };
    let inverse = match body.get("inverse") {
        None | Some(Value::Null) => None,
        Some(_) => Some(ops_field(body, "inverse")?).filter(|ops| !ops.is_empty()),
    };
    Ok(RedoRequest {
        seq: seq_of(body)?,
        label: label_of(body),
        forward: nonempty(ops_field(body, "forward")?, "forward")?,
        inverse,
        after,
    })
}

fn shared_top_is(
    design: &Path,
    way: Way,
    seq: u64,
    label: &str,
    after: &BTreeMap<String, Option<String>>,
) -> bool {
    let Ok(loaded) = history::load(design) else {
        return false;
    };
    let top = match way {
        Way::Undo => loaded.undo.last(),
        Way::Redo => loaded.redo.last(),
    };
    top.is_some_and(|entry| {
        entry.seq == seq
            && entry.label == label
            && entry.source == HistorySource::Editor
            && &entry.after == after
            && entry
                .after
                .iter()
                .all(|(path, rev)| &disk_rev(design, path) == rev)
    })
}

fn entry_id(seq: u64, label: &str, after: &BTreeMap<String, Option<String>>) -> history::EntryId {
    history::EntryId {
        seq,
        label: label.to_string(),
        after: after.clone(),
    }
}

fn undo_attempt(
    state: &AppState,
    request: &UndoRequest,
    attempt: usize,
    hook: &mut dyn FnMut(usize),
) -> Step {
    let design = state.design_dir();
    let expect = ExpectRev::Project(project_rev_on_disk(&design)?);
    let follow = || Follow {
        key: "redo",
        seq: Some(request.seq),
        label: request.label.clone(),
        forward: request.forward.clone(),
        inverse: Some(request.inverse.clone()),
    };
    if shared_top_is(
        &design,
        Way::Undo,
        request.seq,
        &request.label,
        &request.after,
    ) {
        hook(attempt);
        return match lock::with_wait(state.lock_wait, || {
            history::undo_expecting(
                &state.root,
                &expect,
                &entry_id(request.seq, &request.label, &request.after),
            )
        }) {
            Ok(outcome) => Ok(shared_reply(
                state,
                outcome,
                Way::Undo,
                request.seq,
                &request.label,
                follow(),
            )?),
            Err(error) => Err(conditional(with_current_rev(state, error))),
        };
    }
    let current = Project::load(&state.root)?;
    let record = prefixed("undo", &request.label);
    let proven = matches_disk(&design, &request.after)
        && replays(&current, &request.inverse, &request.forward, &request.after);
    if proven {
        hook(attempt);
        return write_ops(
            state,
            request.inverse.clone(),
            Some(expect),
            record,
            "inverse",
            follow(),
        )
        .map_err(conditional);
    }
    match narrowed(&current, &request.inverse, &request.forward) {
        Some(ops) if ops.is_empty() => {
            let body = nothing_to_do(
                &design,
                &current,
                &request.forward,
                request.seq,
                &request.label,
                &request.forward,
                &request.inverse,
            );
            Ok(reply_for(
                state,
                Parts {
                    via: "narrowed",
                    label: &record,
                    revs: BTreeMap::new(),
                    changed: BTreeSet::new(),
                    project_rev: project_rev_on_disk(&design)?,
                    opposite: Some(("redo", body)),
                    warnings: Vec::new(),
                },
            )?)
        }
        Some(ops) => {
            hook(attempt);
            write_ops(state, ops, Some(expect), record, "narrowed", follow()).map_err(conditional)
        }
        None => {
            if !whole_file_ops(&request.inverse) {
                dry_run(state, request.inverse.clone())?;
            }
            let mut files = stale_files(&design, &request.after);
            if files.is_empty() {
                files = files_changed_by(&current, &request.inverse);
            }
            Err(Failure::Error(cannot_undo(state, &files, &request.label)))
        }
    }
}

fn dry_run(state: &AppState, ops: Vec<Op>) -> Result<()> {
    let probe = WriteOpts {
        dry_run: true,
        expect_rev: None,
        replace_assets_prefixes: Vec::new(),
        restore: false,
        record: None,
    };
    run_ops(&state.root, ops, &probe, &BTreeMap::new()).map(|_| ())
}

fn nothing_to_do(
    design: &Path,
    current: &Project,
    probe: &[Op],
    seq: u64,
    label: &str,
    forward: &[Op],
    inverse: &[Op],
) -> Value {
    let files = files_changed_by(current, probe);
    if files.is_empty() {
        return Value::Null;
    }
    let after: BTreeMap<String, Option<String>> = files
        .into_iter()
        .map(|path| {
            let rev = disk_rev(design, &path);
            (path, rev)
        })
        .collect();
    body_of(seq, label, forward, inverse, &after)
}

fn matches_disk(design: &Path, after: &BTreeMap<String, Option<String>>) -> bool {
    !after.is_empty()
        && after
            .iter()
            .all(|(path, rev)| &disk_rev(design, path) == rev)
}

fn stale_files(design: &Path, after: &BTreeMap<String, Option<String>>) -> Vec<String> {
    after
        .iter()
        .filter(|(path, rev)| &disk_rev(design, path) != *rev)
        .map(|(path, _)| path.clone())
        .collect()
}

fn cannot_redo(state: &AppState, files: &[String], label: &str) -> ProtodactylError {
    let named = if files.is_empty() {
        "the project".to_string()
    } else {
        files.join(", ")
    };
    with_current_rev(
        state,
        ProtodactylError::new(
            ErrorCode::RevConflict,
            format!("can't redo: {named} changed since \"{label}\""),
        )
        .with_hint(
            "another writer changed the same part of the design; make the change again by hand",
        )
        .with_details(json!({"files": files})),
    )
}

fn redo_attempt(
    state: &AppState,
    request: &RedoRequest,
    attempt: usize,
    hook: &mut dyn FnMut(usize),
) -> Step {
    let design = state.design_dir();
    let expect = ExpectRev::Project(project_rev_on_disk(&design)?);
    let follow = || Follow {
        key: "undo",
        seq: Some(request.seq),
        label: request.label.clone(),
        forward: request.forward.clone(),
        inverse: None,
    };
    if let Some(after) = &request.after
        && shared_top_is(&design, Way::Redo, request.seq, &request.label, after)
    {
        hook(attempt);
        return match lock::with_wait(state.lock_wait, || {
            history::redo_expecting(
                &state.root,
                &expect,
                &entry_id(request.seq, &request.label, after),
            )
        }) {
            Ok(outcome) => Ok(shared_reply(
                state,
                outcome,
                Way::Redo,
                request.seq,
                &request.label,
                follow(),
            )?),
            Err(error) => Err(conditional(with_current_rev(state, error))),
        };
    }
    let current = Project::load(&state.root)?;
    let record = prefixed("redo", &request.label);
    let proven = request.after.as_ref().is_some_and(|after| {
        matches_disk(&design, after)
            && request
                .inverse
                .as_ref()
                .is_some_and(|inverse| replays(&current, &request.forward, inverse, after))
    });
    if proven {
        hook(attempt);
        return write_ops(
            state,
            request.forward.clone(),
            Some(expect),
            record,
            "forward",
            follow(),
        )
        .map_err(conditional);
    }
    let narrowed = request
        .inverse
        .as_ref()
        .and_then(|inverse| narrowed_redo(&current, inverse, &request.forward));
    match narrowed {
        Some(ops) if ops.is_empty() => {
            let body = match &request.inverse {
                Some(inverse) => nothing_to_do(
                    &design,
                    &current,
                    inverse,
                    request.seq,
                    &request.label,
                    &request.forward,
                    inverse,
                ),
                None => Value::Null,
            };
            Ok(reply_for(
                state,
                Parts {
                    via: "narrowed",
                    label: &record,
                    revs: BTreeMap::new(),
                    changed: BTreeSet::new(),
                    project_rev: project_rev_on_disk(&design)?,
                    opposite: Some(("undo", body)),
                    warnings: Vec::new(),
                },
            )?)
        }
        Some(ops) => {
            hook(attempt);
            write_ops(state, ops, Some(expect), record, "narrowed", follow()).map_err(conditional)
        }
        None => {
            dry_run(state, request.forward.clone())?;
            let mut files = request
                .after
                .as_ref()
                .map(|after| stale_files(&design, after))
                .unwrap_or_default();
            if files.is_empty() {
                files = files_changed_by(&current, &request.forward);
            }
            Err(Failure::Error(cannot_redo(state, &files, &request.label)))
        }
    }
}

fn undo_step(state: &AppState, body: Value) -> Result<Reply> {
    undo_reply(state, body, &mut |_| {})
}

pub fn undo_with(state: &AppState, body: Value, hook: &mut dyn FnMut(usize)) -> Result<Value> {
    undo_reply(state, body, hook).map(|reply| reply.data)
}

pub fn redo_with(state: &AppState, body: Value, hook: &mut dyn FnMut(usize)) -> Result<Value> {
    redo_reply(state, body, hook).map(|reply| reply.data)
}

fn undo_reply(state: &AppState, body: Value, hook: &mut dyn FnMut(usize)) -> Result<Reply> {
    let request = undo_request(&body)?;
    let _guard = state.write_guard();
    twice(|attempt| undo_attempt(state, &request, attempt, hook))
}

fn redo_step(state: &AppState, body: Value) -> Result<Reply> {
    redo_reply(state, body, &mut |_| {})
}

fn redo_reply(state: &AppState, body: Value, hook: &mut dyn FnMut(usize)) -> Result<Reply> {
    let request = redo_request(&body)?;
    let _guard = state.write_guard();
    twice(|attempt| redo_attempt(state, &request, attempt, hook))
}

async fn respond(
    state: AppState,
    body: Bytes,
    job: fn(&AppState, Value) -> Result<Reply>,
) -> Response {
    let parsed: Value = match serde_json::from_slice(&body) {
        Ok(value) => value,
        Err(error) => return error_response(&invalid(format!("body is not JSON: {error}"))),
    };
    match tokio::task::spawn_blocking(move || job(&state, parsed)).await {
        Ok(Ok(reply)) => {
            axum::Json(json!({"ok": true, "data": reply.data, "warnings": reply.warnings}))
                .into_response()
        }
        Ok(Err(error)) => error_response(&error),
        Err(error) => error_response(&internal(error)),
    }
}

pub async fn ops(State(state): State<AppState>, body: Bytes) -> Response {
    respond(state, body, apply).await
}

pub async fn undo(State(state): State<AppState>, body: Bytes) -> Response {
    respond(state, body, undo_step).await
}

pub async fn redo(State(state): State<AppState>, body: Bytes) -> Response {
    respond(state, body, redo_step).await
}

async fn read_json_response(job: impl FnOnce() -> Result<Value> + Send + 'static) -> Response {
    match tokio::task::spawn_blocking(job).await {
        Ok(Ok(value)) => axum::Json(value).into_response(),
        Ok(Err(error)) => error_response(&error),
        Err(error) => error_response(&internal(error)),
    }
}

fn limit_of(query: &HashMap<String, String>, default: usize, max: usize) -> usize {
    query
        .get("limit")
        .and_then(|raw| raw.parse::<usize>().ok())
        .unwrap_or(default)
        .clamp(1, max)
}

fn icon_json(name: &str) -> Value {
    match protodactyl_icons::resolve(name) {
        Some(entry) => {
            json!({"name": name, "tags": entry.tags, "svg": entry.svg().replace("#000000", "currentColor")})
        }
        None => json!({"name": name, "tags": []}),
    }
}

/// Icons found by a search (`q`), or exactly the ones listed in `names`.
pub async fn icons(Query(query): Query<HashMap<String, String>>) -> Response {
    let text = query.get("q").cloned().unwrap_or_default();
    let named = query.get("names").cloned();
    let limit = limit_of(&query, ICON_LIMIT_DEFAULT, ICON_LIMIT_MAX);
    read_json_response(move || {
        if let Some(named) = named {
            let results: Vec<Value> = named
                .split(',')
                .map(str::trim)
                .filter(|name| protodactyl_icons::resolve(name).is_some())
                .take(ICON_LIMIT_MAX)
                .map(icon_json)
                .collect();
            return Ok(json!({"query": "", "results": results}));
        }
        let found = protodactyl_icons::search_matches(&text, limit);
        let results: Vec<Value> = found
            .iter()
            .map(|(name, kind)| {
                let mut item = icon_json(name);
                match kind {
                    protodactyl_icons::Match::Synonym => item["via"] = json!("synonym"),
                    protodactyl_icons::Match::Alias => item["via"] = json!("alias"),
                    _ => {}
                }
                item
            })
            .collect();
        let query = text
            .to_lowercase()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        Ok(json!({"query": query, "results": results}))
    })
    .await
}

pub async fn snippets() -> Response {
    read_json_response(|| {
        let mut data = Vec::new();
        for name in snippets::names() {
            let snippet = snippets::get(name)?;
            let params: Vec<&str> = snippet.params.keys().map(String::as_str).collect();
            data.push(json!({
                "name": name,
                "description": snippet.description,
                "params": params,
                "paramDefs": to_value(&snippet.params)?,
            }));
        }
        Ok(Value::Array(data))
    })
    .await
}

pub async fn devices(State(state): State<AppState>) -> Response {
    read_json_response(move || {
        let snapshot = current(&state)?;
        let sources = [
            ("builtin", builtin_devices()),
            ("project", snapshot.project.manifest.devices.clone()),
        ];
        let mut data = Vec::new();
        for (source, devices) in sources {
            for device in devices {
                let mut value = to_value(&device)?;
                if let Value::Object(map) = &mut value {
                    map.insert("source".to_string(), json!(source));
                    map.insert(
                        "effectiveCutout".to_string(),
                        to_value(&device.effective_cutout())?,
                    );
                    map.insert(
                        "effectiveNavStyle".to_string(),
                        to_value(&device.effective_nav_style())?,
                    );
                }
                data.push(value);
            }
        }
        Ok(Value::Array(data))
    })
    .await
}

fn collision_diagnostics(project: &Project) -> Vec<Diagnostic> {
    [
        ExportTarget::Flutter,
        ExportTarget::Compose,
        ExportTarget::Rn,
        ExportTarget::Web,
    ]
    .into_iter()
    .flat_map(|target| name_collisions(target, &project.tokens))
    .map(|collision| Diagnostic {
        severity: Severity::Error,
        details: None,
        code: DiagCode::TokenNameCollision,
        file: "tokens.json".to_string(),
        message: collision.message(),
        hint: Some(format!(
            "rename {:?} or {:?} so their exported names differ",
            collision.first, collision.second
        )),
        at: Some(collision.second),
    })
    .collect()
}

pub async fn validate(State(state): State<AppState>) -> Response {
    read_json_response(move || {
        let snapshot = current(&state)?;
        let mut diagnostics = validate_diagnostics(&snapshot.project);
        diagnostics.extend(collision_diagnostics(&snapshot.project));
        diagnostics.extend(protodactyl_context::status_bar_diagnostics(
            &snapshot.project,
        ));
        diagnostics.extend(protodactyl_context::certain_fit_diagnostics(
            &snapshot.project,
        ));
        diagnostics.sort_by(|a, b| (&a.file, &a.at).cmp(&(&b.file, &b.at)));
        Ok(json!({"diagnostics": diagnostics, "projectRev": snapshot.rev}))
    })
    .await
}

pub async fn history(
    State(state): State<AppState>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let limit = limit_of(&query, HISTORY_LIMIT_DEFAULT, history::HISTORY_CAP);
    read_json_response(move || {
        let loaded = history::load(&state.design_dir())?;
        let newest_first = |stack: &[history::Entry]| -> Vec<Value> {
            stack
                .iter()
                .rev()
                .take(limit)
                .map(|entry| {
                    json!({
                        "seq": entry.seq,
                        "label": entry.label,
                        "source": entry.source,
                        "atMs": entry.at_ms,
                        "files": entry.after.keys().collect::<Vec<_>>(),
                    })
                })
                .collect()
        };
        Ok(json!({
            "undo": newest_first(&loaded.undo),
            "redo": newest_first(&loaded.redo),
            "undoTotal": loaded.undo.len(),
            "redoTotal": loaded.redo.len(),
        }))
    })
    .await
}

pub async fn commands(State(state): State<AppState>) -> Response {
    axum::Json((*state.commands).clone()).into_response()
}

pub fn file_rev(path: &Path) -> Option<String> {
    std::fs::read(path).ok().map(|bytes| rev(&bytes))
}
