use std::collections::HashMap;

use protodactyl_model::{Result, Target, Tolerances};
use serde::{Serialize, Serializer};
use serde_json::Value;

use crate::CompareInput;
use crate::dedupe::dedupe;
use crate::matching::{MatchHow, Matching, match_nodes};
use crate::measure::{Finding, FindingKind, Severity, measure_geometry, num};
use crate::normalize::{Normalized, normalize};
use crate::pixel::{VisualOutcome, measure_visual};
use crate::style::measure_style;
use crate::tokens::{Catalog, apply};

pub const REPORT_SCHEMA: &str = "protodactyl.report/1";

fn serialize_rate<S: Serializer>(
    value: &f64,
    serializer: S,
) -> std::result::Result<S::Ok, S::Error> {
    num(*value).serialize(serializer)
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub errors: usize,
    pub warnings: usize,
    pub infos: usize,
    pub matched_by_id: usize,
    pub matched_by_heuristic: usize,
    pub missing: usize,
    #[serde(serialize_with = "serialize_rate")]
    pub match_rate: f64,
    pub pass: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub schema: String,
    pub screen: String,
    pub state: String,
    pub target: Target,
    pub mode: Option<String>,
    pub device: String,
    pub created: String,
    pub summary: Summary,
    pub findings: Vec<Finding>,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Comparison {
    pub report: Report,
    pub normalized: Normalized,
    pub matching: Matching,
    pub visual: VisualOutcome,
}

pub fn summarize(findings: &[Finding], m: &Matching, strict: bool) -> Summary {
    let count = |severity: Severity| findings.iter().filter(|f| f.severity == severity).count();
    let errors = count(Severity::Error);
    let warnings = count(Severity::Warn);
    let matched_by_id = m.pairs.iter().filter(|p| p.how == MatchHow::Id).count();
    let matched_by_heuristic = m.pairs.len() - matched_by_id;
    let missing = m.missing.len();
    let considered = m.pairs.len() + missing;
    let match_rate = if considered == 0 {
        1.0
    } else {
        m.pairs.len() as f64 / considered as f64
    };
    Summary {
        errors,
        warnings,
        infos: count(Severity::Info),
        matched_by_id,
        matched_by_heuristic,
        missing,
        match_rate,
        pass: errors == 0 && (!strict || warnings == 0),
    }
}

fn untagged_infos(n: &Normalized, m: &Matching, pattern: &str) -> Vec<Finding> {
    let nodes: HashMap<&str, usize> = n
        .nodes
        .iter()
        .enumerate()
        .map(|(i, node)| (node.id.as_str(), i))
        .collect();
    let mut out = Vec::new();
    for pair in m.pairs.iter().filter(|p| p.how == MatchHow::Heuristic) {
        let Some(&index) = nodes.get(pair.node.as_str()) else {
            continue;
        };
        let node = &n.nodes[index];
        if !node.tagged {
            continue;
        }
        out.push(Finding {
            severity: Severity::Info,
            kind: FindingKind::Missing,
            node: Some(node.id.clone()),
            expected: Value::String(pattern.replace("<id>", &node.id)),
            actual: Value::Null,
            delta: None,
            token_expected: None,
            token_actual: None,
            hint: format!(
                "tag `{}` in code (`{}`)",
                node.id,
                pattern.replace("<id>", &node.id)
            ),
            element_index: Some(pair.element),
            slot: None,
            explained: [false; 2],
        });
    }
    out
}

fn severity_rank(severity: Severity) -> u8 {
    match severity {
        Severity::Error => 0,
        Severity::Warn => 1,
        Severity::Info => 2,
    }
}

fn sort_findings(findings: &mut [Finding], n: &Normalized) {
    let order: HashMap<&str, usize> = n
        .nodes
        .iter()
        .enumerate()
        .map(|(i, node)| (node.id.as_str(), i))
        .collect();
    findings.sort_by(|a, b| {
        let key = |f: &Finding| {
            (
                severity_rank(f.severity),
                f.node
                    .as_deref()
                    .and_then(|id| order.get(id).copied())
                    .unwrap_or(usize::MAX),
                f.kind as u8,
                f.element_index.unwrap_or(usize::MAX),
            )
        };
        key(a)
            .cmp(&key(b))
            .then_with(|| a.node.cmp(&b.node))
            .then_with(|| a.hint.cmp(&b.hint))
    });
}

pub fn compare_full(
    input: &CompareInput,
    tol: &Tolerances,
    strict: bool,
    created: &str,
) -> Result<Comparison> {
    let sampled = crate::sampling::sample_none_colours(input.capture, input.capture_image);
    let input = &CompareInput {
        project: input.project,
        rendered: input.rendered,
        capture: &sampled.capture,
        capture_image: input.capture_image,
        target: input.target,
        tagging: input.tagging,
    };
    let mut normalized = normalize(input)?;
    for mark in &sampled.marks {
        let text = mark.text.as_deref().and_then(crate::normalize::collapse);
        if let Some(element) = normalized.elements.iter_mut().find(|e| {
            !e.fill_sampled
                && e.native_type == mark.native_type
                && e.bounds == mark.bounds
                && e.text == text
                && e.style.background == Some(mark.fill)
        }) {
            element.fill_sampled = true;
        }
    }
    let matching = match_nodes(&normalized);
    let mut findings = measure_geometry(&normalized, &matching, tol);
    findings.extend(measure_style(&normalized, &matching, tol, input.target));
    let visual = measure_visual(
        &normalized,
        &matching,
        &input.rendered.image,
        input.capture_image,
        &findings,
        tol,
    );
    findings.extend(visual.findings.iter().cloned());

    let mode = input.rendered.resolved.mode.clone();
    let catalog = Catalog::new(input.project, input.target, mode.as_deref());
    apply(&mut findings, &normalized, &catalog, tol);
    let mut findings = dedupe(findings, &normalized, &matching, tol);
    findings.extend(untagged_infos(
        &normalized,
        &matching,
        &input.tagging.pattern,
    ));
    sort_findings(&mut findings, &normalized);

    let mut notes = normalized.notes.clone();
    notes.extend(crate::style::unreadable_notes(&normalized, &matching));
    notes.extend(visual.notes.iter().cloned());
    if sampled.fills + sampled.texts > 0 {
        notes.push(crate::sampling::sampling_note(sampled.fills, sampled.texts));
    }
    let mut expected = matching.clone();
    expected
        .missing
        .retain(|id| !normalized.nodes.iter().any(|n| n.offscreen && n.id == *id));
    let summary = summarize(&findings, &expected, strict);
    let report = Report {
        schema: REPORT_SCHEMA.to_string(),
        screen: input.rendered.resolved.screen.clone(),
        state: input.capture.state.clone(),
        target: input.target,
        mode,
        device: input.rendered.resolved.device.id.clone(),
        created: created.to_string(),
        summary,
        findings,
        notes,
    };
    Ok(Comparison {
        report,
        normalized,
        matching,
        visual,
    })
}

pub fn compare(
    input: &CompareInput,
    tol: &Tolerances,
    strict: bool,
    created: &str,
) -> Result<Report> {
    compare_full(input, tol, strict, created).map(|c| c.report)
}
