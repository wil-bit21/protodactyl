use std::path::{Component, Path, PathBuf};

use protodactyl_context::{ExportTarget, export_tokens, first_mode_only_tokens, target_label};

use protodactyl_model::path::parse_cli_value;
use protodactyl_model::validate::{DiagCode, Diagnostic, Severity};
use protodactyl_model::{
    DiskAssets, ErrorCode, Project, ProtodactylError, Result, TokenType, Tokens,
};
use protodactyl_ops::Op;
use protodactyl_ops::refs::references_to_token;
use protodactyl_text::{FontFile, font_files};
use serde_json::{Value, json};

use crate::cli::{TokenCommand, WriteFlags};
use crate::commands::common::{Reply, finish, load, submit, usage};
use crate::commands::context::resolve_target;
use crate::output::table;

fn stored_value(doc: &Value, path: &str) -> Value {
    path.split('.')
        .try_fold(doc, |node, segment| node.get(segment))
        .and_then(|leaf| leaf.get("$value"))
        .cloned()
        .unwrap_or(Value::Null)
}

fn check_mode(tokens: &Tokens, mode: &str) -> Result<()> {
    if tokens.modes.iter().any(|m| m == mode) {
        return Ok(());
    }
    Err(
        ProtodactylError::new(ErrorCode::InvalidValue, format!("unknown mode {mode:?}"))
            .with_hint(format!("modes: {}", tokens.modes.join(", "))),
    )
}

fn list(project: Option<PathBuf>, mode: Option<String>) -> Result<Reply> {
    let (_, loaded) = load(project)?;
    if let Some(mode) = &mode {
        check_mode(&loaded.tokens, mode)?;
    }
    let doc = loaded.tokens.to_json();
    let mut data = Vec::new();
    let mut rows = vec![vec![
        "PATH".to_string(),
        "TYPE".into(),
        "VALUE".into(),
        "RESOLVED".into(),
    ]];
    for (path, token) in loaded.tokens.entries() {
        let value = stored_value(&doc, path);
        let resolved = loaded
            .tokens
            .resolve(path, mode.as_deref())
            .unwrap_or(Value::Null);
        rows.push(vec![
            path.clone(),
            token.kind.as_str().to_string(),
            value.to_string(),
            resolved.to_string(),
        ]);
        data.push(json!({
            "path": path,
            "type": token.kind.as_str(),
            "value": value,
            "resolved": resolved,
        }));
    }
    Ok(Reply::new(Value::Array(data), table(&rows)))
}

fn io_error(action: &str, path: &Path, error: std::io::Error) -> ProtodactylError {
    ProtodactylError::new(
        ErrorCode::Io,
        format!("cannot {action} {}: {error}", path.display()),
    )
}

fn resolved_path(path: &Path) -> Result<PathBuf> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|error| io_error("read working directory for", path, error))?
            .join(path)
    };
    let components: Vec<Component> = absolute.components().collect();
    let mut existing = PathBuf::new();
    let mut covered = 0;
    for component in &components {
        let mut next = existing.clone();
        next.push(component);
        if !next.exists() {
            break;
        }
        existing = next;
        covered += 1;
    }
    let mut resolved = existing
        .canonicalize()
        .map_err(|error| io_error("resolve", &existing, error))?;
    for component in &components[covered..] {
        match component {
            Component::ParentDir => {
                return Err(usage(
                    format!(
                        "cannot resolve {}: it goes up with \"..\" through a folder that does not exist",
                        path.display()
                    ),
                    "write the --out path without \"..\" after a missing folder",
                ));
            }
            Component::CurDir => {}
            other => resolved.push(other),
        }
    }
    Ok(resolved)
}

fn fold_component(component: Component) -> String {
    let text = component.as_os_str().to_string_lossy().into_owned();
    if cfg!(any(windows, target_os = "macos")) {
        text.to_lowercase()
    } else {
        text
    }
}

fn is_within(path: &Path, base: &Path) -> bool {
    let base: Vec<String> = base.components().map(fold_component).collect();
    let path: Vec<String> = path.components().map(fold_component).collect();
    path.len() >= base.len() && path[..base.len()] == base[..]
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty());
    if let Some(parent) = parent {
        std::fs::create_dir_all(parent).map_err(|error| io_error("create", parent, error))?;
    }
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let temp = path.with_file_name(format!(".{name}.protodactyl-tmp"));
    std::fs::write(&temp, bytes).map_err(|error| io_error("write", &temp, error))?;
    std::fs::rename(&temp, path).map_err(|error| {
        let _ = std::fs::remove_file(&temp);
        io_error("write", path, error)
    })
}

fn first_mode_warnings(target: ExportTarget, tokens: &Tokens) -> Vec<Diagnostic> {
    let first = tokens.modes.first().cloned().unwrap_or_default();
    first_mode_only_tokens(target, tokens)
        .into_iter()
        .map(|path| Diagnostic {
            severity: Severity::Warning,
            details: None,
            code: DiagCode::ModeValueIgnored,
            file: "tokens.json".to_string(),
            message: format!(
                "token {path:?} differs between modes, but the {} export uses only the first mode ({first:?})",
                target_label(target)
            ),
            hint: Some(
                "keep mode-specific values in color tokens, or give the token the same value in every mode"
                    .to_string(),
            ),
            at: Some(path),
        })
        .collect()
}

fn used_families(tokens: &Tokens) -> Vec<String> {
    let modes: Vec<Option<&str>> = match tokens.modes.as_slice() {
        [] => vec![None],
        modes => modes.iter().map(|mode| Some(mode.as_str())).collect(),
    };
    let mut families = Vec::new();
    for (path, token) in tokens.entries() {
        for mode in &modes {
            let family = match (token.kind, tokens.resolve(path, *mode)) {
                (TokenType::Typography, Ok(value)) => {
                    value["fontFamily"].as_str().map(String::from)
                }
                (TokenType::FontFamily, Ok(value)) => value.as_str().map(String::from),
                _ => None,
            };
            if let Some(family) = family.filter(|family| !families.contains(family)) {
                families.push(family);
            }
        }
    }
    families
}

fn web_fonts(loaded: &Project) -> (String, Vec<FontFile>) {
    let assets = DiskAssets::new(loaded.design_dir());
    let used = used_families(&loaded.tokens);
    let files: Vec<FontFile> = font_files(&loaded.manifest, &assets)
        .into_iter()
        .filter(|file| used.contains(&file.family))
        .collect();
    let rules: String = files
        .iter()
        .map(|file| {
            let family = file.family.replace('\\', "\\\\").replace('"', "\\\"");
            let style = if file.italic { "italic" } else { "normal" };
            format!(
                "@font-face {{ font-family: \"{family}\"; font-weight: {}; font-style: {style}; src: url(\"fonts/{}\"); }}\n",
                file.weight,
                file.name.replace(' ', "%20")
            )
        })
        .collect();
    let rules = if rules.is_empty() {
        rules
    } else {
        format!("{rules}\n")
    };
    (rules, files)
}

fn export(
    project: Option<PathBuf>,
    target: Option<String>,
    out: PathBuf,
    dry_run: bool,
    no_fonts: bool,
) -> Result<Reply> {
    let (_, loaded) = load(project)?;
    let target = resolve_target(&loaded, target.as_deref())?;
    let design = loaded
        .design_dir()
        .canonicalize()
        .map_err(|error| io_error("resolve", &loaded.design_dir(), error))?;
    if is_within(&resolved_path(&out)?, &design) {
        return Err(usage(
            "theme files belong in your app's source tree, not in design/",
            "choose an --out path outside the design folder",
        ));
    }
    let mut content = export_tokens(target, &loaded.tokens)?;
    let fonts = if target == ExportTarget::Web && !no_fonts {
        let (rules, files) = web_fonts(&loaded);
        content.insert_str(0, &rules);
        files
    } else {
        Vec::new()
    };
    let warnings = first_mode_warnings(target, &loaded.tokens);
    if dry_run {
        let mut reply = Reply::new(json!({"content": content}), content);
        reply.warnings = warnings;
        return Ok(reply);
    }
    write_atomic(&out, content.as_bytes())?;
    let folder = out.parent().unwrap_or(Path::new("")).join("fonts");
    for font in &fonts {
        let path = folder.join(&font.name);
        if std::fs::read(&path).ok().as_deref() != Some(font.bytes.as_slice()) {
            write_atomic(&path, &font.bytes)?;
        }
    }
    let file = out.to_string_lossy().replace('\\', "/");
    let mut text = format!("wrote {file} ({} bytes)", content.len());
    let names: Vec<String> = fonts.iter().map(|font| font.name.clone()).collect();
    if !fonts.is_empty() {
        text.push_str(&format!(
            "\nwrote {} font files to {} and their @font-face rules to {file}: link that file and the page uses the mockup's font",
            fonts.len(),
            folder.to_string_lossy().replace('\\', "/")
        ));
    }
    let mut reply = Reply::new(
        json!({"file": file, "bytes": content.len(), "fonts": names}),
        text,
    );
    reply.warnings = warnings;
    Ok(reply)
}

pub fn export_web(project: Option<PathBuf>, out: PathBuf) -> Result<Reply> {
    export(project, Some("web".to_string()), out, false, false)
}

fn rename(project: Option<PathBuf>, from: String, to: String, write: &WriteFlags) -> Result<Reply> {
    let (_, loaded) = load(project.clone())?;
    let references = references_to_token(&loaded, &from).len();
    let op = Op::TokenRename {
        from: from.clone(),
        to: to.clone(),
    };
    let mut reply = submit(project, vec![op], write, None)?;
    if let Value::Object(map) = &mut reply.data {
        map.insert("from".into(), json!(from));
        map.insert("to".into(), json!(to));
        map.insert("references".into(), json!(references));
    }
    Ok(reply)
}

pub fn run(json: bool, project: Option<PathBuf>, command: TokenCommand) -> i32 {
    finish(json, execute(project, command))
}

fn execute(project: Option<PathBuf>, command: TokenCommand) -> Result<Reply> {
    match command {
        TokenCommand::List { mode } => list(project, mode),
        TokenCommand::Set {
            path,
            value,
            mode,
            kind,
            write,
        } => {
            let kind = kind.as_deref().map(TokenType::parse).transpose()?;
            let value = parse_cli_value(&value);
            let per_mode = match (&mode, &value) {
                (None, Value::Object(map)) => {
                    let (_, loaded) = load(project.clone())?;
                    let modes = &loaded.tokens.modes;
                    let exact = !modes.is_empty()
                        && map.len() == modes.len()
                        && modes.iter().all(|m| map.contains_key(m));
                    exact.then(|| modes.clone())
                }
                _ => None,
            };
            let ops = match per_mode {
                Some(modes) => modes
                    .into_iter()
                    .map(|name| Op::TokenSet {
                        path: path.clone(),
                        value: value[&name].clone(),
                        mode: Some(name),
                        kind,
                    })
                    .collect(),
                None => vec![Op::TokenSet {
                    path,
                    value,
                    mode,
                    kind,
                }],
            };
            submit(project, ops, &write, None)
        }
        TokenCommand::Export {
            target,
            out,
            dry_run,
            no_fonts,
        } => export(project, target, out, dry_run, no_fonts),
        TokenCommand::Rm { path, write } => {
            submit(project, vec![Op::TokenRm { path }], &write, None)
        }
        TokenCommand::Rename { from, to, write } => rename(project, from, to, &write),
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::is_within;

    #[test]
    fn within_compares_whole_components() {
        assert!(is_within(
            Path::new("/a/design/x.css"),
            Path::new("/a/design")
        ));
        assert!(!is_within(
            Path::new("/a/design2/x.css"),
            Path::new("/a/design")
        ));
        assert!(!is_within(Path::new("/a"), Path::new("/a/design")));
    }

    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn within_ignores_case_on_case_insensitive_platforms() {
        assert!(is_within(
            Path::new("/a/DESIGN/x.css"),
            Path::new("/a/design")
        ));
    }

    #[cfg(not(any(windows, target_os = "macos")))]
    #[test]
    fn within_respects_case_elsewhere() {
        assert!(!is_within(
            Path::new("/a/DESIGN/x.css"),
            Path::new("/a/design")
        ));
    }
}
