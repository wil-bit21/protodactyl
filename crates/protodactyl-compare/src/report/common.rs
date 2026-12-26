use serde_json::Value;

use crate::measure::{Finding, Severity};
use crate::summary::Report;

pub(super) fn plural(count: usize, word: &str) -> String {
    if count == 1 {
        format!("{count} {word}")
    } else {
        format!("{count} {word}s")
    }
}

pub(super) fn summary_line(report: &Report) -> String {
    let s = &report.summary;
    format!(
        "{} · {} · {} · match {}% ({} by id, {} heuristic, {} missing)",
        if s.pass { "PASS" } else { "FAIL" },
        plural(s.errors, "error"),
        plural(s.warnings, "warning"),
        (s.match_rate * 100.0).round() as i64,
        s.matched_by_id,
        s.matched_by_heuristic,
        s.missing
    )
}

pub(super) fn value_text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

pub(super) fn with_token(value: &Value, token: Option<&str>) -> String {
    let text = value_text(value);
    match token {
        Some(token) => format!("{text} ({token})"),
        None => text,
    }
}

pub(super) const GROUPS: [(Severity, &str, &str); 3] = [
    (Severity::Error, "error", "Errors"),
    (Severity::Warn, "warn", "Warnings"),
    (Severity::Info, "info", "Info"),
];

pub(super) fn in_group(report: &Report, severity: Severity) -> Vec<&Finding> {
    report
        .findings
        .iter()
        .filter(|f| f.severity == severity)
        .collect()
}

pub(super) fn kind_name(finding: &Finding) -> String {
    serde_json::to_value(finding.kind)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

pub(super) fn state_name(report: &Report) -> &str {
    if report.state.is_empty() {
        "default"
    } else {
        report.state.as_str()
    }
}
