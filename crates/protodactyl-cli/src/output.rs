use std::io::Write;

use protodactyl_model::ProtodactylError;
use protodactyl_model::validate::Diagnostic;
use serde_json::{Value, json};

fn out(text: &str) {
    let _ = writeln!(std::io::stdout().lock(), "{text}");
}

fn err_line(text: &str) {
    let _ = writeln!(std::io::stderr().lock(), "{text}");
}

pub fn emit_ok(
    json: bool,
    data: Value,
    warnings: Vec<Diagnostic>,
    human: impl FnOnce() -> String,
) -> i32 {
    emit_ok_with_exit(json, data, warnings, human, 0)
}

pub fn emit_ok_with_exit(
    json: bool,
    data: Value,
    warnings: Vec<Diagnostic>,
    human: impl FnOnce() -> String,
    exit: i32,
) -> i32 {
    if json {
        let envelope = json!({"ok": true, "data": data, "warnings": warnings});
        out(&envelope.to_string());
    } else {
        out(&human());
        warning_lines(&warnings);
    }
    exit
}

const WARNING_LIMIT: usize = 10;

fn warning_lines(warnings: &[Diagnostic]) {
    for warning in warnings.iter().take(WARNING_LIMIT) {
        let code = serde_json::to_value(warning.code)
            .ok()
            .and_then(|value| value.as_str().map(str::to_string))
            .unwrap_or_default();
        err_line(&format!("warning: {code}: {}", warning.message));
        if let Some(at) = &warning.at {
            err_line(&format!("  at: {} {at}", warning.file));
        }
        if let Some(hint) = &warning.hint {
            err_line(&format!("  hint: {hint}"));
        }
    }
    let rest = warnings.len().saturating_sub(WARNING_LIMIT);
    if rest > 0 {
        let noun = if rest == 1 { "warning" } else { "warnings" };
        err_line(&format!("{rest} more {noun}; run with --json to see all"));
    }
}

pub fn emit_err(json: bool, err: &ProtodactylError) -> i32 {
    if json {
        let envelope = json!({"ok": false, "error": err});
        out(&envelope.to_string());
    } else {
        err_line(&format!("error: {}", err.message));
        if let Some(hint) = &err.hint {
            err_line(&format!("hint: {hint}"));
        }
    }
    err.code.exit_code()
}

pub fn table(rows: &[Vec<String>]) -> String {
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    let widths: Vec<usize> = (0..columns)
        .map(|c| {
            rows.iter()
                .filter_map(|row| row.get(c))
                .map(|cell| cell.chars().count())
                .max()
                .unwrap_or(0)
        })
        .collect();
    rows.iter()
        .map(|row| {
            let cells: Vec<String> = row
                .iter()
                .enumerate()
                .map(|(i, cell)| format!("{cell:<width$}", width = widths[i]))
                .collect();
            cells.join("  ").trim_end().to_string()
        })
        .collect::<Vec<_>>()
        .join(
            "
",
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emit_ok_returns_zero_and_variant_returns_given_exit() {
        assert_eq!(emit_ok(true, json!({}), Vec::new(), String::new), 0);
        assert_eq!(
            emit_ok_with_exit(true, json!({}), Vec::new(), String::new, 3),
            3
        );
    }
}
