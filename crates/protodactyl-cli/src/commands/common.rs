use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use clap::CommandFactory;
use protodactyl_model::path::parse_cli_value;
use protodactyl_model::validate::{DiagCode, Diagnostic, Severity};
use protodactyl_model::{ErrorCode, NodeAddress, Project, ProtodactylError, Result};
use protodactyl_ops::Op;
use serde::de::DeserializeOwned;
use serde_json::Value;

pub use protodactyl_layout::{json_number, normalize_json_numbers};

use crate::cli::{Cli, WriteFlags};
use crate::context::project_root;
use crate::output::{emit_err, emit_ok_with_exit};
use crate::run::{HistorySource, Record, RunOutcome, WriteOpts, run_ops};

#[derive(Debug)]
pub struct Reply {
    pub data: Value,
    pub warnings: Vec<Diagnostic>,
    pub text: String,
    pub exit: i32,
}

impl Reply {
    pub fn new(data: Value, text: String) -> Reply {
        Reply {
            data,
            warnings: Vec::new(),
            text,
            exit: 0,
        }
    }

    pub fn with_exit(mut self, exit: i32) -> Reply {
        self.exit = exit;
        self
    }
}

pub fn finish(json: bool, result: Result<Reply>) -> i32 {
    match result {
        Ok(reply) => emit_ok_with_exit(json, reply.data, reply.warnings, || reply.text, reply.exit),
        Err(error) => emit_err(json, &error),
    }
}

pub fn usage(message: impl Into<String>, hint: &str) -> ProtodactylError {
    ProtodactylError::new(ErrorCode::Usage, message).with_hint(hint)
}

pub fn open_command(target: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
    let mut command = if cfg!(windows) {
        std::process::Command::new("explorer.exe")
    } else if cfg!(target_os = "macos") {
        std::process::Command::new("open")
    } else {
        std::process::Command::new("xdg-open")
    };
    command.arg(target);
    command
}

pub fn system_open(path: &Path) -> Result<()> {
    let mut command = open_command(path);
    command
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| {
            ProtodactylError::new(
                ErrorCode::Io,
                format!("cannot open {}: {e}", path.display()),
            )
            .with_hint("open the printed path in a browser, or use --no-open")
        })
}

pub fn internal(error: impl std::fmt::Display) -> ProtodactylError {
    ProtodactylError::new(ErrorCode::Internal, error.to_string())
}

pub fn font_fallback_warnings(screen: Option<&str>, warnings: Vec<String>) -> Vec<Diagnostic> {
    warnings
        .into_iter()
        .map(|message| match screen {
            Some(screen) if protodactyl_layout::is_anchor_offset_warning(&message) => {
                let node = message.split(':').next().unwrap_or_default();
                Diagnostic {
                    severity: Severity::Warning,
                    details: None,
                    code: DiagCode::AnchorOffsetLarge,
                    file: format!("screens/{screen}.json"),
                    at: Some(format!("{screen}/{node}")),
                    message,
                    hint: Some(
                        "position is measured from the anchored edge; use the suggested value or change the constraint"
                            .to_string(),
                    ),
                }
            }
            _ => Diagnostic {
                severity: Severity::Warning,
                details: None,
                code: DiagCode::FontFallback,
                file: "protodactyl.json".to_string(),
                at: None,
                message,
                hint: Some("declare the font in protodactyl.json fonts".to_string()),
            },
        })
        .collect()
}

pub fn dedup_diagnostics(diagnostics: Vec<Diagnostic>) -> Vec<Diagnostic> {
    let mut seen = std::collections::BTreeSet::new();
    diagnostics
        .into_iter()
        .filter(|item| seen.insert(format!("{:?}|{:?}|{}", item.code, item.at, item.message)))
        .collect()
}

pub fn load(project: Option<PathBuf>) -> Result<(PathBuf, Project)> {
    let root = project_root(project)?;
    let loaded = Project::load(&root)?;
    Ok((root, loaded))
}

pub fn parse_pairs(items: &[String]) -> Result<BTreeMap<String, Value>> {
    let mut pairs = BTreeMap::new();
    for item in items {
        let Some((key, raw)) = item.split_once('=') else {
            return Err(usage(
                format!("expected key=value, got {item:?}"),
                "write each pair as key=value, for example text=Hello",
            ));
        };
        if key.is_empty() {
            return Err(usage(
                format!("missing key in {item:?}"),
                "write each pair as key=value, for example text=Hello",
            ));
        }
        pairs.insert(key.to_string(), parse_cli_value(raw));
    }
    Ok(pairs)
}

pub fn parse_node(raw: &str) -> Result<(NodeAddress, String)> {
    let address = NodeAddress::parse(raw).map_err(|_| {
        usage(
            format!("invalid node address {raw:?}"),
            "node addresses look like \"screen/node\", e.g. \"home/card-burger\"; for flow link, FROM is screen/node and --on is a trigger",
        )
    })?;
    match address.path.as_slice() {
        [id] => {
            let id = id.as_str().to_string();
            Ok((address, id))
        }
        _ => Err(usage(
            format!("invalid node address {raw:?}"),
            "node ids are unique per screen: use <screen>/<id>",
        )),
    }
}

pub fn parse_screen_node(raw: &str) -> Result<(String, String)> {
    let (address, id) = parse_node(raw)?;
    Ok((address.screen.to_string(), id))
}

pub fn parse_choice<T: DeserializeOwned>(raw: &str, what: &str, choices: &[&str]) -> Result<T> {
    serde_json::from_value(Value::String(raw.to_string())).map_err(|_| {
        ProtodactylError::new(ErrorCode::InvalidValue, format!("unknown {what} {raw:?}"))
            .with_hint(format!("use one of: {}", choices.join(", ")))
    })
}

pub fn read_input(source: &str) -> Result<(Vec<u8>, String)> {
    if source == "-" {
        let mut bytes = Vec::new();
        std::io::stdin()
            .lock()
            .read_to_end(&mut bytes)
            .map_err(|e| ProtodactylError::new(ErrorCode::Io, format!("cannot read stdin: {e}")))?;
        return Ok((bytes, "<stdin>".to_string()));
    }
    let bytes = std::fs::read(source).map_err(|e| {
        let code = if e.kind() == std::io::ErrorKind::NotFound {
            ErrorCode::Usage
        } else {
            ErrorCode::Io
        };
        ProtodactylError::new(code, format!("cannot read {source}: {e}"))
            .with_hint("pass the path of an existing JSON file, or - to read stdin")
    })?;
    Ok((bytes, source.to_string()))
}

fn write_text(outcome: &RunOutcome) -> String {
    if let Some(diff) = &outcome.diff {
        return if diff.is_empty() {
            "dry run: no changes".to_string()
        } else {
            diff.trim_end().to_string()
        };
    }
    let Some(result) = &outcome.commit else {
        return String::new();
    };
    let mut lines: Vec<String> = result
        .created
        .iter()
        .chain(result.changed.iter())
        .map(|path| match result.revs.get(path) {
            Some(rev) => format!("wrote {path} (rev {rev})"),
            None => format!("wrote {path}"),
        })
        .collect();
    lines.extend(result.removed.iter().map(|path| format!("removed {path}")));
    if lines.is_empty() {
        "no changes".to_string()
    } else {
        lines.join("\n")
    }
}

static LABEL: OnceLock<String> = OnceLock::new();

const LABEL_LIMIT: usize = 80;

pub fn label_from_args(args: &[String]) -> String {
    let Ok(matches) = Cli::command().try_get_matches_from(args) else {
        return String::new();
    };
    let mut command = Cli::command();
    let mut current = &matches;
    let mut words: Vec<String> = Vec::new();
    while let Some((name, sub)) = current.subcommand() {
        let Some(next) = command.find_subcommand(name).cloned() else {
            break;
        };
        words.push(name.to_string());
        command = next;
        current = sub;
    }
    let first = command
        .get_positionals()
        .filter_map(|arg| {
            let id = arg.get_id().as_str();
            let index = current.indices_of(id)?.min()?;
            let raw = current.get_raw(id)?.next()?;
            Some((index, raw.to_string_lossy().into_owned()))
        })
        .min_by_key(|(index, _)| *index);
    words.extend(first.map(|(_, raw)| raw));
    words.join(" ").chars().take(LABEL_LIMIT).collect()
}

pub fn record_label(args: &[String]) {
    let _ = LABEL.set(label_from_args(args));
}

pub fn current_label() -> String {
    LABEL
        .get()
        .filter(|label| !label.is_empty())
        .cloned()
        .unwrap_or_else(|| "cli write".to_string())
}

pub fn cli_record(label: String) -> Option<Record> {
    Some(Record {
        label,
        source: HistorySource::Cli,
    })
}

pub fn submit(
    project: Option<PathBuf>,
    ops: Vec<Op>,
    flags: &WriteFlags,
    screen: Option<&str>,
) -> Result<Reply> {
    submit_ops(project, ops, flags, screen, &BTreeMap::new())
}

pub fn submit_with_files(
    project: Option<PathBuf>,
    ops: Vec<Op>,
    flags: &WriteFlags,
    files: &BTreeMap<String, Vec<u8>>,
) -> Result<Reply> {
    submit_ops(project, ops, flags, None, files)
}

fn submit_ops(
    project: Option<PathBuf>,
    ops: Vec<Op>,
    flags: &WriteFlags,
    screen: Option<&str>,
    files: &BTreeMap<String, Vec<u8>>,
) -> Result<Reply> {
    let root = project_root(project)?;
    let opts = WriteOpts {
        dry_run: flags.dry_run,
        expect_rev: flags.scoped(screen),
        replace_assets_prefixes: Vec::new(),
        restore: false,
        record: cli_record(current_label()),
    };
    let outcome = run_ops(&root, ops, &opts, files)?;
    let text = write_text(&outcome);
    let data = match (&outcome.diff, &outcome.commit) {
        (Some(diff), _) => serde_json::json!({"diff": diff}),
        (None, Some(result)) => serde_json::to_value(result).map_err(internal)?,
        (None, None) => Value::Null,
    };
    Ok(Reply {
        warnings: outcome.warnings,
        ..Reply::new(data, text)
    })
}

pub fn submit_on_screen(
    project: Option<PathBuf>,
    screen: &str,
    ops: Vec<Op>,
    flags: &WriteFlags,
) -> Result<Reply> {
    submit(project, ops, flags, Some(screen))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn label(line: &str) -> String {
        let args: Vec<String> = std::iter::once("protodactyl")
            .chain(line.split_whitespace())
            .map(str::to_string)
            .collect();
        label_from_args(&args)
    }

    #[test]
    fn labels_keep_subcommand_words_and_the_first_positional() {
        assert_eq!(label("apply ops.json"), "apply ops.json");
        assert_eq!(
            label("node set login/title text=Hi"),
            "node set login/title"
        );
        assert_eq!(
            label("screen add promo --device pixel-8"),
            "screen add promo"
        );
        assert_eq!(label("screen put -"), "screen put -");
        assert_eq!(
            label("token rename color.a color.b"),
            "token rename color.a"
        );
    }

    #[test]
    fn labels_drop_global_and_write_flags() {
        assert_eq!(
            label("--json --project some/dir apply ops.json --dry-run --expect-rev abc123"),
            "apply ops.json"
        );
        assert_eq!(
            label("apply --expect-rev abc ops.json --json"),
            "apply ops.json"
        );
    }

    #[test]
    fn labels_are_capped_at_80_characters() {
        let long = "x".repeat(200);
        assert_eq!(label(&format!("apply {long}")).chars().count(), 80);
        let wide = "\u{e9}".repeat(200);
        assert_eq!(label(&format!("apply {wide}")).chars().count(), 80);
    }

    #[test]
    fn a_valued_option_before_the_positional_does_not_enter_the_label() {
        assert_eq!(
            label("screen add --device pixel-8 promo"),
            "screen add promo"
        );
        assert_eq!(
            label("--project some/dir node set login/title text=secret"),
            "node set login/title"
        );
        assert!(!label("node set login/title text=secret").contains("secret"));
    }

    #[test]
    fn finish_passes_reply_exit_through() {
        for json in [true, false] {
            let reply = Reply::new(serde_json::json!({}), "done".to_string()).with_exit(3);
            assert_eq!(finish(json, Ok(reply)), 3);
            let reply = Reply::new(serde_json::json!({}), "done".to_string());
            assert_eq!(finish(json, Ok(reply)), 0);
        }
    }
}
