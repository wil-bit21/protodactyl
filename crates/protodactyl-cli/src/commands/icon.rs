use std::path::Path;

use protodactyl_icons::Match;
use protodactyl_model::{ErrorCode, ProtodactylError, Result};
use serde_json::{Value, json};

use crate::cli::IconCommand;
use crate::output::{emit_err, emit_ok};

fn via(kind: Match) -> Option<&'static str> {
    match kind {
        Match::Synonym => Some("synonym"),
        Match::Alias => Some("alias"),
        _ => None,
    }
}

fn license_name() -> &'static str {
    "ISC"
}

fn unknown_icon(name: &str) -> ProtodactylError {
    let word = name.strip_prefix("lucide:").unwrap_or(name).to_lowercase();
    let hint = match protodactyl_icons::closest(name) {
        Some(found) => format!("did you mean \"{found}\"? run protodactyl icon search {word}"),
        None => format!("run protodactyl icon search {word}"),
    };
    ProtodactylError::new(ErrorCode::InvalidValue, format!("unknown icon {name:?}")).with_hint(hint)
}

fn list(json: bool) -> i32 {
    let names = protodactyl_icons::names();
    let data = json!({
        "set": protodactyl_icons::SET,
        "version": protodactyl_icons::version(),
        "license": license_name(),
        "sourceSha256": protodactyl_icons::source_sha256(),
        "count": names.len(),
        "names": names,
    });
    emit_ok(json, data, Vec::new(), || names.join("\n"))
}

fn search(json: bool, query: &[String], limit: usize) -> i32 {
    let joined = query.join(" ");
    let found = protodactyl_icons::search_matches(&joined, limit);
    let results: Vec<Value> = found
        .iter()
        .map(|(name, kind)| {
            let tags = protodactyl_icons::resolve(name)
                .map(|entry| entry.tags.clone())
                .unwrap_or_default();
            let mut item = json!({"name": name, "tags": tags});
            if let Some(via) = via(*kind) {
                item["via"] = json!(via);
            }
            item
        })
        .collect();
    let data = json!({"query": joined.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" "), "results": results});
    emit_ok(json, data, Vec::new(), || {
        if found.is_empty() {
            return format!(
                "no icons match {joined:?}; try a shorter or more general word, or run protodactyl icon list"
            );
        }
        found
            .iter()
            .map(|(name, kind)| {
                let tags = protodactyl_icons::resolve(name)
                    .map(|entry| entry.tags.join(", "))
                    .unwrap_or_default();
                let marker = via(*kind).map_or(String::new(), |via| format!(" ({via})"));
                format!("{name}{marker}  {tags}").trim_end().to_string()
            })
            .collect::<Vec<_>>()
            .join("\n")
    })
}

fn show(json: bool, name: &str, out: Option<&Path>) -> Result<i32> {
    let entry = protodactyl_icons::resolve(name).ok_or_else(|| unknown_icon(name))?;
    let svg = entry.svg();
    match out {
        Some(path) => {
            if let Some(parent) = path
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
            {
                std::fs::create_dir_all(parent).map_err(|error| {
                    ProtodactylError::new(
                        ErrorCode::Io,
                        format!("cannot create {}: {error}", parent.display()),
                    )
                })?;
            }
            std::fs::write(path, &svg).map_err(|error| {
                ProtodactylError::new(
                    ErrorCode::Io,
                    format!("cannot write {}: {error}", path.display()),
                )
            })?;
            let shown = path.to_string_lossy().replace('\\', "/");
            let data = json!({"name": entry.name, "path": shown});
            Ok(emit_ok(json, data, Vec::new(), || {
                format!("wrote {} to {shown}", entry.name)
            }))
        }
        None => {
            let data = json!({"name": entry.name, "svg": svg});
            Ok(emit_ok(json, data, Vec::new(), || svg.clone()))
        }
    }
}

fn license(json: bool) -> i32 {
    let text = protodactyl_icons::license_text();
    let data = json!({"set": protodactyl_icons::SET, "license": text});
    emit_ok(json, data, Vec::new(), || text.trim_end().to_string())
}

pub fn run(json: bool, command: IconCommand) -> i32 {
    match command {
        IconCommand::List => list(json),
        IconCommand::Search { query, limit } => search(json, &query, limit),
        IconCommand::Show { name, out } => match show(json, &name, out.as_deref()) {
            Ok(code) => code,
            Err(error) => emit_err(json, &error),
        },
        IconCommand::License => license(json),
    }
}
