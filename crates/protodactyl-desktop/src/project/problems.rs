use protodactyl_model::Project;
use protodactyl_model::validate::{Diagnostic, Severity, validate};

/// Everything `protodactyl validate` finds in the design files, errors first.
pub fn collect(project: &Project) -> Vec<Diagnostic> {
    let mut found = validate(project);
    found.extend(protodactyl_context::status_bar_diagnostics(project));
    found.extend(protodactyl_context::certain_fit_diagnostics(project));
    found.sort_by(|a, b| (is_warning(a), &a.file, &a.at).cmp(&(is_warning(b), &b.file, &b.at)));
    found
}

fn is_warning(found: &Diagnostic) -> bool {
    found.severity == Severity::Warning
}

pub fn summary(found: &[Diagnostic]) -> String {
    let warnings = found.iter().filter(|found| is_warning(found)).count();
    let errors = found.len() - warnings;
    let part = |count: usize, one: &str| match count {
        0 => None,
        1 => Some(format!("1 {one}")),
        many => Some(format!("{many} {one}s")),
    };
    let parts: Vec<String> = [part(errors, "error"), part(warnings, "warning")]
        .into_iter()
        .flatten()
        .collect();
    if parts.is_empty() {
        "No problems".into()
    } else {
        parts.join(", ")
    }
}
