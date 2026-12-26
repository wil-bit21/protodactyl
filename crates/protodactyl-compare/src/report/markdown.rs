use super::common::{GROUPS, in_group, kind_name, plural, state_name, summary_line, with_token};
use super::{Present, SummaryFailure};
use crate::summary::Report;

pub(super) fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' | '`' | '*' | '_' | '[' | ']' | '|' => {
                out.push('\\');
                out.push(c);
            }
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\n' | '\r' => out.push(' '),
            other => out.push(other),
        }
    }
    out
}

fn note_text(text: &str) -> String {
    escape(text).replace("\\`", "`")
}

fn cell(text: &str) -> String {
    let escaped = escape(text);
    if escaped.is_empty() {
        "-".to_string()
    } else {
        escaped
    }
}

pub(super) fn render(report: &Report, present: Present, files: &[String]) -> String {
    let mut out = String::new();
    out.push_str(&summary_line(report));
    out.push_str("\n\n");
    let state = state_name(report);
    out.push_str(&format!(
        "{}@{} · {} · {} · mode {} · {}\n\n",
        escape(&report.screen),
        escape(state),
        super::target_name(report),
        escape(&report.device),
        escape(report.mode.as_deref().unwrap_or("none")),
        escape(&report.created)
    ));
    if report.findings.is_empty() {
        out.push_str("No findings.\n\n");
    }
    for (severity, _, title) in GROUPS {
        let group = in_group(report, severity);
        if group.is_empty() {
            continue;
        }
        out.push_str(&format!("## {title} ({})\n\n", group.len()));
        out.push_str("| Severity | Kind | Node | Expected | Actual | Hint |\n");
        out.push_str("| --- | --- | --- | --- | --- | --- |\n");
        for f in group {
            let severity_name = GROUPS
                .iter()
                .find(|g| g.0 == f.severity)
                .map(|g| g.1)
                .unwrap_or("");
            out.push_str(&format!(
                "| {} | {} | {} | {} | {} | {} |\n",
                severity_name,
                kind_name(f),
                cell(f.node.as_deref().unwrap_or("")),
                cell(&with_token(&f.expected, f.token_expected.as_deref())),
                cell(&with_token(&f.actual, f.token_actual.as_deref())),
                cell(&f.hint)
            ));
        }
        out.push('\n');
    }
    if !report.notes.is_empty() {
        out.push_str("## Notes\n\n");
        for note in &report.notes {
            out.push_str(&format!("- {}\n", note_text(note)));
        }
        out.push('\n');
    }
    out.push_str("## Images\n\n");
    let images = [
        ("side-by-side", "side-by-side.png", present.comparisons),
        ("overlay", "overlay.png", present.comparisons),
        ("heatmap", "heatmap.png", present.comparisons),
        ("mockup", "mockup.png", true),
        ("capture", "capture.png", present.capture),
    ];
    for (label, file, shown) in images {
        if shown {
            out.push_str(&format!("![{label}]({file})\n\n"));
        }
    }
    out.push_str("## Files\n\n");
    for file in files {
        out.push_str(&format!("- [{file}]({file})\n"));
    }
    out
}

pub(super) fn render_summary(
    created: &str,
    rows: &[(&Report, String)],
    failures: &[SummaryFailure],
) -> String {
    let failed = rows.iter().filter(|(r, _)| !r.summary.pass).count() + failures.len();
    let mut out = format!(
        "{} · {} · {} failed · {}

",
        if failed == 0 { "PASS" } else { "FAIL" },
        plural(rows.len() + failures.len(), "report"),
        failed,
        escape(created)
    );
    out.push_str(
        "| Screen | State | Result | Errors | Warnings | Match | Report |
",
    );
    out.push_str(
        "| --- | --- | --- | --- | --- | --- | --- |
",
    );
    let mut lines: Vec<(String, String, String)> = rows
        .iter()
        .map(|(report, folder)| {
            let s = &report.summary;
            (
                report.screen.clone(),
                report.state.clone(),
                format!(
                    "| {} | {} | {} | {} | {} | {}% | [report](../{}/report.md) |
",
                    cell(&report.screen),
                    cell(&report.state),
                    if s.pass { "PASS" } else { "FAIL" },
                    s.errors,
                    s.warnings,
                    (s.match_rate * 100.0).round() as i64,
                    url_escape(folder)
                ),
            )
        })
        .collect();
    lines.extend(failures.iter().map(|f| {
        (
            f.screen.clone(),
            f.state.clone(),
            format!(
                "| {} | {} | ERROR | - | - | - | {}: {} |
",
                cell(&f.screen),
                cell(&f.state),
                cell(&f.code),
                cell(&f.message)
            ),
        )
    }));
    lines.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
    for (_, _, line) in lines {
        out.push_str(&line);
    }
    out
}

fn url_escape(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~' | b'@') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}
