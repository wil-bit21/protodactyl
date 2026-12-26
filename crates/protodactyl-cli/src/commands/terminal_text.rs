use std::path::Path;

use crate::cli::CompareFormat;

fn unescape(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, chars.peek()) {
            ('\\', Some(next)) if matches!(next, '`' | '*' | '_' | '[' | ']' | '\\') => {
                out.push(*next);
                chars.next();
            }
            _ => out.push(c),
        }
    }
    out
}

fn qualify(line: &str, folder: &str, prefix: &str) -> String {
    let mut out = String::with_capacity(line.len() + folder.len());
    let mut rest = line;
    while let Some(at) = rest.find("](") {
        let (head, tail) = rest.split_at(at + 2);
        out.push_str(head);
        let target = tail.split(')').next().unwrap_or("");
        if target.is_empty() || target.contains("://") || target.starts_with(folder) {
            rest = tail;
            continue;
        }
        match target.strip_prefix(prefix) {
            Some(stripped) if !prefix.is_empty() => {
                let parent = folder.rsplit_once('/').map_or("", |(parent, _)| parent);
                if !parent.is_empty() {
                    out.push_str(parent);
                    out.push('/');
                }
                out.push_str(stripped);
                rest = &tail[target.len()..];
            }
            _ => {
                out.push_str(folder);
                out.push('/');
                rest = tail;
            }
        }
    }
    out.push_str(rest);
    out
}

pub(crate) fn from_working_directory(root: &Path, dir: &Path) -> String {
    let slashed = |path: &Path| path.to_string_lossy().replace('\\', "/");
    let Ok(cwd) = std::env::current_dir() else {
        return slashed(dir);
    };
    if let Ok(rest) = dir.strip_prefix(&cwd) {
        return slashed(rest);
    }
    match (cwd.strip_prefix(root), dir.strip_prefix(root)) {
        (Ok(inside), Ok(rest)) => {
            format!(
                "{}{}",
                "../".repeat(inside.components().count()),
                slashed(rest)
            )
        }
        _ => slashed(dir),
    }
}

pub(crate) fn compare_report(
    format: CompareFormat,
    markdown: String,
    folder: &str,
    summary: bool,
) -> String {
    if format != CompareFormat::Md {
        return markdown;
    }
    let prefix = if summary { "../" } else { "" };
    let body: Vec<String> = markdown
        .trim_end()
        .lines()
        .map(|line| qualify(&unescape(line), folder, prefix))
        .collect();
    format!("{}\nreport: {folder}\n", body.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPORTS: &str = "design/.protodactyl/reports";

    #[test]
    fn the_summary_of_all_screens_links_each_report_from_the_working_directory() {
        let folder = format!("{REPORTS}/20261211T082030Z-all-web");
        let markdown = "FAIL · 2 reports · 1 failed\n\n| login | default | FAIL | 1 | 0 | 97% | [report](../20261211T082030Z-login@default-web/report.md) |\n| home | default | ERROR | - | - | - | CAPTURE\\_FAILED: no page for \\`home\\` |\n".to_string();
        let out = compare_report(CompareFormat::Md, markdown, &folder, true);
        assert!(
            out.contains(&format!(
                "[report]({REPORTS}/20261211T082030Z-login@default-web/report.md)"
            )),
            "{out}"
        );
        assert!(out.contains("CAPTURE_FAILED: no page for `home`"), "{out}");
        assert!(!out.contains("../"), "{out}");
        assert!(out.ends_with(&format!("\nreport: {folder}\n")), "{out}");
    }

    #[test]
    fn json_and_html_output_is_left_byte_for_byte() {
        let raw = "{\"hint\":\"set \\\\`title\\\\`\",\"report\":\"../a/report.json\"}".to_string();
        for format in [CompareFormat::Json, CompareFormat::Html] {
            assert_eq!(compare_report(format, raw.clone(), "x/y", true), raw);
        }
    }
}
