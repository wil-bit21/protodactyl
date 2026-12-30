use serde::Deserialize;
use serde_json::Value;
use std::path::{Path, PathBuf};
use time::format_description::well_known::Rfc3339;
use time::{OffsetDateTime, UtcOffset};

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub errors: usize,
    pub warnings: usize,
    #[serde(default)]
    pub infos: usize,
    #[serde(default)]
    pub matched_by_id: usize,
    #[serde(default)]
    pub matched_by_heuristic: usize,
    #[serde(default)]
    pub missing: usize,
    #[serde(default)]
    pub match_rate: f64,
    pub pass: bool,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    pub severity: String,
    pub kind: String,
    pub node: Option<String>,
    #[serde(default)]
    pub expected: Value,
    #[serde(default)]
    pub actual: Value,
    pub token_expected: Option<String>,
    pub token_actual: Option<String>,
    #[serde(default)]
    pub hint: String,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Report {
    #[serde(skip)]
    pub dir: PathBuf,
    pub screen: String,
    #[serde(default)]
    pub state: String,
    pub target: Option<Value>,
    pub mode: Option<String>,
    pub device: String,
    pub created: Option<String>,
    pub summary: Summary,
    pub findings: Vec<Finding>,
    #[serde(default)]
    pub notes: Vec<String>,
}

fn plural(count: usize, word: &str) -> String {
    format!("{count} {word}{}", if count == 1 { "" } else { "s" })
}

impl Report {
    fn read(dir: &Path, name: &str) -> Result<Report, String> {
        let bytes = std::fs::read(dir.join("report.json"))
            .map_err(|error| format!("Cannot read compare report \"{name}\": {error}"))?;
        let report: Report = serde_json::from_slice(&bytes)
            .map_err(|_| format!("Compare report \"{name}\" has an unexpected format."))?;
        Ok(Report {
            dir: dir.into(),
            ..report
        })
    }

    pub fn state(&self) -> Option<&str> {
        Some(self.state.as_str()).filter(|state| !matches!(*state, "" | "default"))
    }

    pub fn title(&self) -> String {
        match self.state() {
            Some(state) => format!("{} @{state}", self.screen),
            None => self.screen.clone(),
        }
    }

    /// The screen and when it was compared.
    pub fn name(&self) -> String {
        match &self.created {
            Some(created) => format!("{}  {}", self.title(), date_text(created)),
            None => self.title(),
        }
    }

    pub fn summary_line(&self) -> String {
        let summary = &self.summary;
        format!(
            "{} \u{b7} {} \u{b7} {} \u{b7} match {:.0}% ({} by id, {} heuristic, {} missing)",
            if summary.pass { "PASS" } else { "FAIL" },
            plural(summary.errors, "error"),
            plural(summary.warnings, "warning"),
            summary.match_rate * 100.0,
            summary.matched_by_id,
            summary.matched_by_heuristic,
            summary.missing
        )
    }

    /// The outcome in a few words, for the status bar.
    pub fn brief(&self) -> String {
        let errors = plural(self.summary.errors, "error");
        format!("{errors}, {} warn", self.summary.warnings)
    }

    /// Physical pixels per layout unit in the captured picture.
    pub fn capture_density(&self) -> Option<f64> {
        let bytes = std::fs::read(self.dir.join("capture.json")).ok()?;
        let capture: Value = serde_json::from_slice(&bytes).ok()?;
        crate::logic::value::number_at(&capture, "viewport.density")
    }

    pub fn picture(&self, name: &str) -> Option<PathBuf> {
        Some(self.dir.join(name)).filter(|path| path.is_file())
    }
}

/// `2026-01-01T10:00:00Z` as a person writes it, in the time of this computer.
pub fn date_text(created: &str) -> String {
    let Ok(date) = OffsetDateTime::parse(created, &Rfc3339) else {
        return created.to_owned();
    };
    // Some systems do not tell the local time; the zone is named then.
    let (date, zone) = match UtcOffset::local_offset_at(date) {
        Ok(offset) => (date.to_offset(offset), ""),
        Err(_) => (date.to_offset(UtcOffset::UTC), " UTC"),
    };
    let (month, day) = (u8::from(date.month()), date.day());
    let (hour, minute) = (date.hour(), date.minute());
    format!(
        "{}-{month:02}-{day:02} {hour:02}:{minute:02}{zone}",
        date.year()
    )
}

pub fn finding_value(value: &Value, token: Option<&str>) -> String {
    let text = match value {
        Value::Null => String::new(),
        Value::Object(_) | Value::Array(_) => value.to_string(),
        other => crate::logic::value::shown(other),
    };
    match token {
        Some(token) => format!("{text} ({token})"),
        None => text,
    }
}

/// Folders are named by time, so the newest comes first.
fn is_report_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    bytes.len() > 17
        && bytes[..8].iter().all(u8::is_ascii_digit)
        && bytes[8] == b'T'
        && bytes[9..15].iter().all(u8::is_ascii_digit)
        && &bytes[15..17] == b"Z-"
        && !name.ends_with(".tmp")
        && !is_summary(&name[17..])
}

fn is_summary(rest: &str) -> bool {
    (rest == "all" || rest.starts_with("all-")) && !rest.contains('@')
}

/// One folder of results, or why it cannot be shown.
#[derive(Debug, Clone, PartialEq)]
pub struct Listed<T> {
    pub name: String,
    pub read: Result<T, String>,
}

/// Every folder of one kind, newest first.
pub fn listed<T>(
    design: &Path,
    kind: &str,
    read: impl Fn(&Path, &str) -> Result<T, String>,
) -> Vec<Listed<T>> {
    let entries = std::fs::read_dir(design.join(".protodactyl").join(kind));
    let mut found: Vec<Listed<T>> = entries
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let read = is_report_name(&name).then(|| read(&entry.path(), &name))?;
            Some(Listed { name, read })
        })
        .collect();
    found.sort_by(|a, b| b.name.cmp(&a.name));
    found
}

pub fn list(design: &Path) -> Vec<Listed<Report>> {
    listed(design, "reports", Report::read)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reports_list_newest_first_and_say_what_they_cannot_read() {
        let folder = tempfile::tempdir().unwrap();
        let reports = folder.path().join(".protodactyl/reports");
        let write = |name: &str, body: Value| {
            let dir = reports.join(name);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("report.json"), body.to_string()).unwrap();
        };
        let body = |screen: &str| {
            json!({"screen": screen, "state": "default", "device": "pixel-8", "mode": null,
                "summary": {"errors": 1, "warnings": 2, "matchRate": 0.5, "missing": 3, "pass": false},
                "findings": [{"severity": "error", "kind": "color", "node": "a", "expected": "#fff",
                    "actual": "#000", "tokenExpected": "color.ink", "tokenActual": null, "hint": "h"}]})
        };
        write("20260101T000000Z-home", body("home"));
        write("20260102T000000Z-cart", body("cart"));
        write("20260103T000000Z-all", body("all"));
        write("20260104T000000Z-bad", json!({"screen": 1}));
        let found = list(folder.path());
        assert_eq!(
            found[0].read,
            Err("Compare report \"20260104T000000Z-bad\" has an unexpected format.".into())
        );
        let reports: Vec<&Report> = found
            .iter()
            .filter_map(|one| one.read.as_ref().ok())
            .collect();
        let titles: Vec<String> = reports.iter().map(|report| report.title()).collect();
        assert_eq!(titles, ["cart", "home"]);
        assert_eq!(
            reports[0].summary_line(),
            "FAIL \u{b7} 1 error \u{b7} 2 warnings \u{b7} match 50% (0 by id, 0 heuristic, 3 missing)"
        );
        let finding = &reports[0].findings[0];
        assert_eq!(
            finding_value(&finding.expected, finding.token_expected.as_deref()),
            "#fff (color.ink)"
        );
    }

    #[test]
    fn a_date_is_written_plainly_and_anything_else_as_it_stands() {
        assert_eq!(date_text("yesterday"), "yesterday");
        let written = date_text("2026-01-15T10:00:00Z");
        assert!(written.starts_with("2026-01-1"), "{written}");
        assert_eq!(written.trim_end_matches(" UTC").len(), 16);
    }
}
