use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};
use std::thread::sleep;
use std::time::Duration;

use protodactyl_model::{ErrorCode, ProtodactylError, Result, project_rev, rev};
use serde::Serialize;
use serde_json::json;
use similar::TextDiff;

const TEMP_SUFFIX: &str = ".protodactyl-tmp";
const RENAME_ATTEMPTS: usize = 5;
const RENAME_DELAY: Duration = Duration::from_millis(20);

#[derive(Debug, Clone, Default, PartialEq)]
pub struct WritePlan {
    pub writes: BTreeMap<String, Vec<u8>>,
    pub removes: Vec<String>,
}

impl WritePlan {
    pub fn between(
        before: &BTreeMap<String, Vec<u8>>,
        after: &BTreeMap<String, Vec<u8>>,
    ) -> WritePlan {
        let writes = after
            .iter()
            .filter(|(path, bytes)| before.get(*path) != Some(*bytes))
            .map(|(path, bytes)| (path.clone(), bytes.clone()))
            .collect();
        let removes = before
            .keys()
            .filter(|path| !after.contains_key(*path))
            .cloned()
            .collect();
        WritePlan { writes, removes }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExpectRev {
    File { path: String, rev: String },
    Project(String),
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitResult {
    pub created: Vec<String>,
    pub changed: Vec<String>,
    pub removed: Vec<String>,
    pub revs: BTreeMap<String, String>,
    pub project_rev: String,
}

fn is_reserved_name(segment: &str) -> bool {
    let stem = segment.split('.').next().unwrap_or_default().to_lowercase();
    matches!(stem.as_str(), "con" | "prn" | "aux" | "nul")
        || ["com", "lpt"].iter().any(|prefix| {
            stem.strip_prefix(prefix)
                .is_some_and(|digit| matches!(digit.as_bytes(), [b'1'..=b'9']))
        })
}

pub(crate) fn check_key(key: &str) -> Result<()> {
    check_key_with(key, false)
}

pub fn check_design_path(key: &str) -> Result<()> {
    check_key_with(key, false)
}

fn check_removal_key(key: &str) -> Result<()> {
    check_key_with(key, true)
}

fn check_key_with(key: &str, allow_reserved: bool) -> Result<()> {
    let valid = key.split('/').all(|segment| {
        !segment.is_empty()
            && segment != "."
            && segment != ".."
            && !segment.contains(['\\', ':'])
            && !segment.ends_with(['.', ' '])
            && (allow_reserved || !is_reserved_name(segment))
            && matches!(
                Path::new(segment)
                    .components()
                    .collect::<Vec<_>>()
                    .as_slice(),
                [Component::Normal(_)]
            )
    });
    if valid {
        return Ok(());
    }
    Err(ProtodactylError::new(
        ErrorCode::InvalidValue,
        format!("invalid design path '{key}'"),
    )
    .with_hint(
        "use design-relative paths with '/' separators and no '.', '..' or empty segments, no segment ending in '.' or a space, and no reserved names such as con, prn, aux, nul, com1-9 or lpt1-9",
    )
    .with_details(json!({"path": key})))
}

pub fn write_order(plan: &WritePlan) -> Vec<String> {
    let (assets, rest): (Vec<&String>, Vec<&String>) = plan
        .writes
        .keys()
        .partition(|key| key.starts_with("assets/"));
    assets.into_iter().chain(rest).cloned().collect()
}

pub(crate) fn check_asset_key(key: &str) -> Result<()> {
    check_key(key)?;
    if key.to_ascii_lowercase().ends_with(".json") {
        return Err(ProtodactylError::new(
            ErrorCode::InvalidValue,
            format!("asset path '{key}' must not end in .json"),
        )
        .with_hint("assets are binary files; JSON files belong to the project data")
        .with_details(json!({"path": key})));
    }
    Ok(())
}

pub fn check_plan(plan: &WritePlan) -> Result<()> {
    plan.writes.keys().try_for_each(|key| check_key(key))?;
    plan.removes
        .iter()
        .try_for_each(|key| check_removal_key(key))
}

fn io_error(action: &str, path: &Path, error: std::io::Error) -> ProtodactylError {
    ProtodactylError::new(
        ErrorCode::Io,
        format!("cannot {action} {}: {error}", path.display()),
    )
}

fn resolve(design_dir: &Path, key: &str) -> PathBuf {
    key.split('/')
        .filter(|segment| !segment.is_empty())
        .fold(design_dir.to_path_buf(), |path, segment| path.join(segment))
}

fn temp_path(target: &Path) -> PathBuf {
    let mut name = target.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{}{TEMP_SUFFIX}", std::process::id()));
    target.with_file_name(name)
}

fn collect_json(dir: &Path, prefix: &str, out: &mut BTreeMap<String, Vec<u8>>) -> Result<()> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(io_error("read folder", dir, error)),
    };
    for entry in entries {
        let entry = entry.map_err(|error| io_error("read folder", dir, error))?;
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let path = entry.path();
        let file_type = entry
            .file_type()
            .map_err(|error| io_error("inspect", &path, error))?;
        if file_type.is_dir() {
            if prefix.is_empty() && name == ".protodactyl" {
                continue;
            }
            collect_json(&path, &format!("{prefix}{name}/"), out)?;
        } else if name.ends_with(".json") {
            let bytes = std::fs::read(&path).map_err(|error| io_error("read", &path, error))?;
            out.insert(format!("{prefix}{name}"), bytes);
        }
    }
    Ok(())
}

pub fn read_disk(design_dir: &Path) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut files = BTreeMap::new();
    collect_json(design_dir, "", &mut files)?;
    Ok(files)
}

fn read_existing(path: &Path) -> Result<Option<Vec<u8>>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(io_error("read", path, error)),
    }
}

pub fn project_rev_on_disk(design_dir: &Path) -> Result<String> {
    Ok(project_rev(&read_disk(design_dir)?))
}

fn conflict_hint(expect: &ExpectRev) -> &'static str {
    match expect {
        ExpectRev::Project(_) => {
            "read the current projectRev from `protodactyl validate --json` (or screen show) and retry"
        }
        ExpectRev::File { .. } => "re-read the file and retry",
    }
}

pub fn check_expect(design_dir: &Path, expect: &ExpectRev) -> Result<()> {
    if let ExpectRev::File { path, .. } = expect {
        check_removal_key(path)?;
    }
    let (label, expected, actual) = match expect {
        ExpectRev::Project(expected) => (
            "project".to_string(),
            expected.clone(),
            project_rev_on_disk(design_dir)?,
        ),
        ExpectRev::File {
            path,
            rev: expected,
        } => {
            let actual = read_existing(&resolve(design_dir, path))?
                .map(|bytes| rev(&bytes))
                .unwrap_or_default();
            (path.clone(), expected.clone(), actual)
        }
    };
    if expected == actual {
        return Ok(());
    }
    Err(ProtodactylError::new(
        ErrorCode::RevConflict,
        format!("{label} changed on disk since it was read"),
    )
    .with_hint(conflict_hint(expect))
    .with_details(json!({"path": label, "expected": expected, "actual": actual})))
}

fn ensure_parent(path: &Path, created_dirs: &mut Vec<PathBuf>) -> Result<()> {
    let Some(parent) = path.parent() else {
        return Ok(());
    };
    let mut missing = Vec::new();
    let mut cursor = Some(parent);
    while let Some(dir) = cursor {
        if dir.exists() {
            break;
        }
        missing.push(dir.to_path_buf());
        cursor = dir.parent();
    }
    for dir in missing.into_iter().rev() {
        std::fs::create_dir(&dir).map_err(|error| io_error("create folder", &dir, error))?;
        created_dirs.push(dir);
    }
    Ok(())
}

fn cleanup(temps: &[PathBuf], created_dirs: &[PathBuf]) {
    for temp in temps {
        let _ = std::fs::remove_file(temp);
    }
    for dir in created_dirs.iter().rev() {
        let _ = std::fs::remove_dir(dir);
    }
}

fn stage(
    design_dir: &Path,
    plan: &WritePlan,
    temps: &mut Vec<(PathBuf, PathBuf)>,
    created_dirs: &mut Vec<PathBuf>,
    existed: &mut BTreeSet<String>,
) -> Result<()> {
    for key in write_order(plan) {
        let bytes = &plan.writes[&key];
        let target = resolve(design_dir, &key);
        if target.exists() {
            existed.insert(key);
        }
        ensure_parent(&target, created_dirs)?;
        let temp = temp_path(&target);
        temps.push((temp.clone(), target));
        std::fs::write(&temp, bytes).map_err(|error| io_error("write", &temp, error))?;
    }
    Ok(())
}

fn rename_with_retry(temp: &Path, target: &Path) -> Result<()> {
    let mut last = None;
    for attempt in 0..RENAME_ATTEMPTS {
        match std::fs::rename(temp, target) {
            Ok(()) => return Ok(()),
            Err(error) => last = Some(error),
        }
        if attempt + 1 < RENAME_ATTEMPTS {
            sleep(RENAME_DELAY);
        }
    }
    Err(io_error(
        "replace",
        target,
        last.expect("at least one attempt"),
    ))
}

fn lists_exact_name(target: &Path) -> bool {
    let (Some(parent), Some(name)) = (target.parent(), target.file_name()) else {
        return false;
    };
    std::fs::read_dir(parent)
        .map(|entries| {
            entries
                .filter_map(|entry| entry.ok())
                .any(|entry| entry.file_name() == name)
        })
        .unwrap_or(false)
}

pub fn commit(
    design_dir: &Path,
    plan: &WritePlan,
    expect: Option<&ExpectRev>,
) -> Result<CommitResult> {
    check_plan(plan)?;
    if let Some(expect) = expect {
        check_expect(design_dir, expect)?;
    }

    let mut temps = Vec::new();
    let mut created_dirs = Vec::new();
    let mut existed = BTreeSet::new();
    if let Err(error) = stage(
        design_dir,
        plan,
        &mut temps,
        &mut created_dirs,
        &mut existed,
    ) {
        let paths: Vec<PathBuf> = temps.into_iter().map(|(temp, _)| temp).collect();
        cleanup(&paths, &created_dirs);
        return Err(error);
    }

    for index in 0..temps.len() {
        let (temp, target) = &temps[index];
        if let Err(error) = rename_with_retry(temp, target) {
            let remaining: Vec<PathBuf> = temps[index..].iter().map(|(t, _)| t.clone()).collect();
            cleanup(&remaining, &created_dirs);
            return Err(error);
        }
    }

    let mut result = CommitResult::default();
    for (key, bytes) in &plan.writes {
        if existed.contains(key) {
            result.changed.push(key.clone());
        } else {
            result.created.push(key.clone());
        }
        result.revs.insert(key.clone(), rev(bytes));
    }
    for key in &plan.removes {
        let target = resolve(design_dir, key);
        if plan.writes.contains_key(key) {
            continue;
        }
        if plan.writes.keys().any(|w| w.eq_ignore_ascii_case(key)) && !lists_exact_name(&target) {
            continue;
        }
        match std::fs::remove_file(&target) {
            Ok(()) => result.removed.push(key.clone()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(io_error("remove", &target, error)),
        }
    }
    result.project_rev = project_rev_on_disk(design_dir)?;
    Ok(result)
}

pub fn diff(design_dir: &Path, plan: &WritePlan) -> String {
    let mut entries: BTreeMap<&str, Option<&[u8]>> = BTreeMap::new();
    for key in plan
        .removes
        .iter()
        .filter(|key| check_removal_key(key).is_ok())
    {
        entries.insert(key, None);
    }
    for (key, bytes) in plan.writes.iter().filter(|(key, _)| check_key(key).is_ok()) {
        entries.insert(key, Some(bytes));
    }
    let mut out = String::new();
    for (key, new) in entries {
        let old = std::fs::read(resolve(design_dir, key)).unwrap_or_default();
        let old = String::from_utf8_lossy(&old);
        let new = new.map(String::from_utf8_lossy).unwrap_or_default();
        let text = TextDiff::from_lines(old.as_ref(), new.as_ref());
        out.push_str(
            &text
                .unified_diff()
                .context_radius(3)
                .header(&format!("a/{key}"), &format!("b/{key}"))
                .to_string(),
        );
    }
    out
}
