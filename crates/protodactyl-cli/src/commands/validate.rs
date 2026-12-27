use std::path::PathBuf;

use protodactyl_context::{ExportTarget, name_collisions};
use protodactyl_model::validate::{DiagCode, Diagnostic, Severity, validate};
use protodactyl_model::{ErrorCode, Project, ProtodactylError, Result};
use protodactyl_ops::store::project_rev_on_disk;
use serde_json::{Value, json};

use crate::context::project_root;
use crate::output::{emit_err, emit_ok};

pub(crate) fn name_of<T: serde::Serialize>(value: &T) -> String {
    match serde_json::to_value(value) {
        Ok(Value::String(text)) => text,
        _ => String::new(),
    }
}

fn line(diagnostic: &Diagnostic) -> String {
    let location = match &diagnostic.at {
        Some(at) => format!("{} {at}", diagnostic.file),
        None => diagnostic.file.clone(),
    };
    let head = format!(
        "{} {} {location}: {}",
        name_of(&diagnostic.severity),
        name_of(&diagnostic.code),
        diagnostic.message
    );
    match &diagnostic.hint {
        Some(hint) => format!("{head}\n  hint: {hint}"),
        None => head,
    }
}

fn report(diagnostics: &[Diagnostic]) -> String {
    let errors = diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .count();
    let warnings = diagnostics.len() - errors;
    let mut lines: Vec<String> = diagnostics.iter().map(line).collect();
    lines.push(format!("{errors} error(s), {warnings} warning(s)"));
    lines.join("\n")
}

fn print_report(diagnostics: &[Diagnostic]) {
    use std::io::Write;
    let _ = writeln!(std::io::stdout().lock(), "{}", report(diagnostics));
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

fn load(project: Option<PathBuf>) -> Result<(Vec<Diagnostic>, String)> {
    let root = project_root(project)?;
    let loaded = Project::load(&root)?;
    let project_rev = project_rev_on_disk(&loaded.design_dir())?;
    let mut diagnostics = validate(&loaded);
    diagnostics.extend(collision_diagnostics(&loaded));
    diagnostics.extend(protodactyl_context::status_bar_diagnostics(&loaded));
    diagnostics.extend(protodactyl_context::certain_fit_diagnostics(&loaded));
    diagnostics.sort_by(|a, b| (&a.file, &a.at).cmp(&(&b.file, &b.at)));
    Ok((diagnostics, project_rev))
}

pub fn run(json: bool, project: Option<PathBuf>) -> i32 {
    let (diagnostics, project_rev) = match load(project) {
        Ok(loaded) => loaded,
        Err(error) => return emit_err(json, &error),
    };
    let has_errors = diagnostics.iter().any(|d| d.severity == Severity::Error);
    if has_errors {
        if !json {
            print_report(&diagnostics);
            return ErrorCode::ValidationFailed.exit_code();
        }
        let error =
            ProtodactylError::new(ErrorCode::ValidationFailed, "project has validation errors")
                .with_hint("fix the listed diagnostics and run \"protodactyl validate\" again")
                .with_details(json!({"diagnostics": diagnostics, "projectRev": project_rev}));
        return emit_err(true, &error);
    }
    let data = json!({"diagnostics": diagnostics, "projectRev": project_rev});
    let text = report(&diagnostics);
    emit_ok(json, data, diagnostics, || text)
}
