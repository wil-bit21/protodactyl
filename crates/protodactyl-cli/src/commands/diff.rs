use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use protodactyl_model::{ErrorCode, Project, ProtodactylError, Result, ScreenRef};
use serde_json::json;

use crate::cli::{DiffArgs, RenderFormat};
use crate::commands::common::{Reply, finish, internal, load};
use crate::commands::outline::read_screens;
use crate::commands::render::render_one;
use crate::commands::sheet::{self, Shot};
use crate::commands::sketch::render_args;

const LONGEST: usize = 4_000;

pub fn run(json: bool, project: Option<PathBuf>, args: DiffArgs) -> i32 {
    finish(json, execute(project, args))
}

fn git(root: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .map_err(|error| {
            ProtodactylError::new(ErrorCode::Io, format!("cannot run git: {error}"))
                .with_hint("diff reads older versions of design/ from git; install git first")
        })?;
    if output.status.success() {
        return Ok(output.stdout);
    }
    Err(ProtodactylError::new(
        ErrorCode::InvalidValue,
        format!(
            "git could not read that version: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ),
    )
    .with_hint("name a commit, branch or tag that has a design/ folder, such as HEAD or main"))
}

fn check_out(root: &Path, rev: &str, into: &Path) -> Result<()> {
    if rev.starts_with('-') {
        return Err(ProtodactylError::new(
            ErrorCode::InvalidValue,
            format!("{rev:?} is not a version"),
        ));
    }
    let names = git(
        root,
        &["ls-tree", "-r", "-z", "--name-only", rev, "--", "design/"],
    )?;
    let names = String::from_utf8_lossy(&names).into_owned();
    let mut found = false;
    for name in names.split('\0').filter(|name| !name.is_empty()) {
        if name.starts_with("design/.protodactyl/") || name.split('/').any(|part| part == "..") {
            continue;
        }
        let bytes = git(root, &["show", &format!("{rev}:./{name}")])?;
        let file = into.join(name);
        std::fs::create_dir_all(file.parent().unwrap_or(into)).map_err(internal)?;
        std::fs::write(file, bytes).map_err(internal)?;
        found = true;
    }
    if found {
        return Ok(());
    }
    Err(ProtodactylError::new(
        ErrorCode::NoProject,
        format!("there is no design/ folder in {rev}"),
    )
    .with_hint("commit design/ first, or name a version that has it"))
}

fn line_changes(before: &str, after: &str) -> Vec<String> {
    let (old, new): (Vec<&str>, Vec<&str>) = (before.lines().collect(), after.lines().collect());
    if old.len() * new.len() > LONGEST * LONGEST {
        return vec!["  too large to list".to_string()];
    }
    let mut same = vec![vec![0_u32; new.len() + 1]; old.len() + 1];
    for (i, a) in old.iter().enumerate().rev() {
        for (j, b) in new.iter().enumerate().rev() {
            same[i][j] = if a == b {
                same[i + 1][j + 1] + 1
            } else {
                same[i + 1][j].max(same[i][j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut out = Vec::new();
    while i < old.len() || j < new.len() {
        if i < old.len() && j < new.len() && old[i] == new[j] {
            (i, j) = (i + 1, j + 1);
        } else if j == new.len() || (i < old.len() && same[i + 1][j] >= same[i][j + 1]) {
            out.push(format!("  - {}", old[i].trim_start()));
            i += 1;
        } else {
            out.push(format!("  + {}", new[j].trim_start()));
            j += 1;
        }
    }
    out
}

fn views(project: &Project) -> Vec<String> {
    project
        .screens
        .iter()
        .flat_map(|(id, screen)| {
            std::iter::once(id.clone()).chain(
                screen
                    .states
                    .keys()
                    .map(move |state| format!("{id}@{state}")),
            )
        })
        .collect()
}

fn draw(root: &Path, project: &Project, label: &str) -> Result<Option<Shot>> {
    if !views(project).iter().any(|view| view == label) {
        return Ok(None);
    }
    let screen = ScreenRef::parse(label)?;
    let output = render_one(root, project, &render_args(), RenderFormat::Png, &screen)?;
    Ok(output.image.map(|image| Shot {
        screen,
        label: label.to_string(),
        image,
    }))
}

fn execute(project: Option<PathBuf>, args: DiffArgs) -> Result<Reply> {
    let (root, now) = load(project)?;
    let folder = std::env::temp_dir().join(format!("protodactyl-diff-{}", std::process::id()));
    let result = compare(&root, &now, &folder, &args);
    let _ = std::fs::remove_dir_all(&folder);
    result
}

fn compare(root: &Path, now: &Project, folder: &Path, args: &DiffArgs) -> Result<Reply> {
    std::fs::create_dir_all(folder).map_err(internal)?;
    check_out(root, &args.rev, folder)?;
    let (old_root, old) = load(Some(folder.to_path_buf()))?;
    let ids: BTreeSet<&String> = old.screens.keys().chain(now.screens.keys()).collect();
    let labels: BTreeSet<String> = views(&old).into_iter().chain(views(now)).collect();
    let mut lines = Vec::new();
    let mut found = Vec::new();
    for id in ids {
        let state_of = format!("{id}@");
        let mut seen = false;
        for label in labels
            .iter()
            .filter(|label| *label == id || label.starts_with(&state_of))
        {
            if args
                .screen
                .as_ref()
                .is_some_and(|wanted| wanted != id && wanted != label)
            {
                continue;
            }
            let before = draw(&old_root, &old, label)?;
            let after = draw(root, now, label)?;
            let kind = match (&before, &after) {
                (None, Some(_)) => "added",
                (Some(_), None) => "removed",
                (Some(a), Some(b)) if a.image.rgba != b.image.rgba => "changed",
                _ => continue,
            };
            let shots: Vec<Shot> = before.into_iter().chain(after).collect();
            let picture = sheet::write_pair(root, label, &shots)?;
            let sides = if kind == "changed" {
                format!(" (left {}, right now)", args.rev)
            } else {
                String::new()
            };
            lines.push(format!("{label}: {kind}, picture {picture}{sides}"));
            found.push(json!({"screen": label, "change": kind, "picture": picture}));
            seen = true;
        }
        let asked = args
            .screen
            .as_ref()
            .is_none_or(|wanted| wanted == id || wanted.starts_with(&state_of));
        let both = old.screens.contains_key(id) && now.screens.contains_key(id);
        if !asked || !both {
            continue;
        }
        let read = |project: &Project| read_screens(project, std::slice::from_ref(id));
        let text = line_changes(&read(&old)?, &read(now)?);
        if text.is_empty() {
            continue;
        }
        if !seen {
            lines.push(format!("{id}: looks the same"));
            found.push(json!({"screen": id, "change": "same", "picture": null}));
        }
        if let Some(entry) = found.last_mut() {
            entry["lines"] = json!(text);
        }
        lines.extend(text);
    }
    if found.is_empty() {
        lines.push(format!("no screen differs from {}", args.rev));
    }
    Ok(Reply::new(
        json!({"rev": args.rev, "screens": found}),
        lines.join("\n"),
    ))
}

#[cfg(test)]
mod tests {
    use super::line_changes;

    #[test]
    fn only_the_lines_that_differ_are_listed() {
        assert_eq!(
            line_changes(
                "screen a\n  title \"A\"\n  bar",
                "screen a\n  title \"B\"\n  bar\n  btn"
            ),
            ["  - title \"A\"", "  + title \"B\"", "  + btn"]
        );
        assert!(line_changes("same", "same").is_empty());
    }
}
