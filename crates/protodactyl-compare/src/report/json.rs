use protodactyl_model::to_canonical_bytes;
use serde_json::{Value, json};

use super::{SUMMARY_SCHEMA, SummaryFailure, target_name};
use crate::measure::num;
use crate::summary::Report;

pub(super) fn canonical(value: &Value) -> Vec<u8> {
    to_canonical_bytes(value)
}

pub(super) fn report_json(report: &Report) -> Vec<u8> {
    to_canonical_bytes(report)
}

pub(super) fn summary_json(
    created: &str,
    rows: &[(&Report, String)],
    failures: &[SummaryFailure],
) -> Vec<u8> {
    let mut entries: Vec<(String, String, Value)> = rows
        .iter()
        .map(|(report, folder)| {
            (
                report.screen.clone(),
                report.state.clone(),
                json!({
                    "screen": report.screen,
                    "state": report.state,
                    "status": "ok",
                    "pass": report.summary.pass,
                    "errors": report.summary.errors,
                    "warnings": report.summary.warnings,
                    "infos": report.summary.infos,
                    "matchRate": num(report.summary.match_rate),
                    "report": format!("../{folder}/report.json"),
                }),
            )
        })
        .collect();
    entries.extend(failures.iter().map(|f| {
        (
            f.screen.clone(),
            f.state.clone(),
            json!({
                "screen": f.screen,
                "state": f.state,
                "status": "error",
                "pass": false,
                "code": f.code,
                "message": f.message,
            }),
        )
    }));
    entries.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
    let entries: Vec<Value> = entries.into_iter().map(|e| e.2).collect();
    let target = rows
        .first()
        .map(|(r, _)| target_name(r))
        .unwrap_or_default();
    let failed = rows.iter().filter(|(r, _)| !r.summary.pass).count() + failures.len();
    let value = json!({
        "schema": SUMMARY_SCHEMA,
        "created": created,
        "target": target,
        "pass": failed == 0,
        "total": rows.len() + failures.len(),
        "failed": failed,
        "reports": entries,
    });
    to_canonical_bytes(&value)
}
