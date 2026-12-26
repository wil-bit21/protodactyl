use std::collections::HashMap;

use protodactyl_context::{ExportTarget, export_name};
use protodactyl_model::{Color, Project, Target, TokenType, Tolerances};
use serde_json::Value;

use crate::colors::{ciede2000, over_white};
use crate::measure::{Finding, FindingKind, SpacingSlot, amount, effective_tolerances};
use crate::normalize::Normalized;

const NUMBER_TOLERANCE: f64 = 0.5;

pub(crate) struct Catalog<'a> {
    project: &'a Project,
    target: ExportTarget,
    colors: Vec<(String, Color)>,
    numbers: Vec<(String, f64)>,
}

impl<'a> Catalog<'a> {
    pub(crate) fn new(project: &'a Project, target: Target, mode: Option<&str>) -> Catalog<'a> {
        let mut colors = Vec::new();
        let mut numbers = Vec::new();
        for (path, token) in project.tokens.entries() {
            let Ok(value) = project.tokens.resolve(path, mode) else {
                continue;
            };
            match token.kind {
                TokenType::Color => {
                    if let Some(color) = value.as_str().and_then(|s| Color::parse_hex(s).ok()) {
                        colors.push((path.clone(), color));
                    }
                }
                TokenType::Dimension | TokenType::Number => {
                    if let Some(number) = value.as_f64() {
                        numbers.push((path.clone(), number));
                    }
                }
                _ => {}
            }
        }
        Catalog {
            project,
            target: ExportTarget::from(target),
            colors,
            numbers,
        }
    }

    fn named(&self, path: &str) -> String {
        match self.project.tokens.get(path) {
            Some(token) => format!(
                "`{path}` (`{}`)",
                export_name(self.target, path, token.kind)
            ),
            None => format!("`{path}`"),
        }
    }

    fn color_match(&self, actual: Color, tolerance: f64, skip: Option<&str>) -> Option<&str> {
        let actual = over_white(actual);
        let mut best: Option<(&str, f64)> = None;
        for (path, color) in &self.colors {
            if Some(path.as_str()) == skip || color.a == 0 {
                continue;
            }
            let distance = ciede2000(over_white(*color), actual);
            if distance <= tolerance && best.is_none_or(|(_, d)| distance < d) {
                best = Some((path.as_str(), distance));
            }
        }
        best.map(|(path, _)| path)
    }

    fn number_match(&self, family: &str, actual: f64, skip: Option<&str>) -> Option<&str> {
        let mut best: Option<(&str, f64)> = None;
        for (path, value) in &self.numbers {
            if Some(path.as_str()) == skip || path.split('.').next() != Some(family) {
                continue;
            }
            let distance = (value - actual).abs();
            if distance <= NUMBER_TOLERANCE && best.is_none_or(|(_, d)| distance < d) {
                best = Some((path.as_str(), distance));
            }
        }
        best.map(|(path, _)| path)
    }
}

fn actual_color(finding: &Finding) -> Option<Color> {
    let text = match &finding.actual {
        Value::String(s) => s.as_str(),
        Value::Object(map) => map.get("color")?.as_str()?,
        _ => return None,
    };
    Color::parse_hex(text).ok()
}

fn spacing_expected(
    finding: &Finding,
    n: &Normalized,
    index_of: &HashMap<&str, usize>,
) -> Option<String> {
    let slot = finding.slot?;
    let index = *index_of.get(finding.node.as_deref()?)?;
    match slot {
        SpacingSlot::Gap => {
            let parent = n.nodes[index].parent?;
            n.nodes[parent].tokens.get("layout.gap").cloned()
        }
        SpacingSlot::Padding(side) => {
            let tokens = &n.nodes[index].tokens;
            tokens
                .get(&format!("layout.padding[{}]", side.padding_index()))
                .or_else(|| tokens.get("layout.padding"))
                .cloned()
        }
    }
}

fn describe(finding: &mut Finding, catalog: &Catalog, value: &str) {
    if let Some(path) = finding.token_expected.clone() {
        finding.hint = format!("{} (use {})", finding.hint, catalog.named(&path));
    }
    match finding.token_actual.clone() {
        Some(path) => {
            finding.hint = format!("{} (currently {})", finding.hint, catalog.named(&path));
        }
        None => {
            finding.hint = format!(
                "{} (no token matches {value}; often a hard-coded value)",
                finding.hint
            );
        }
    }
}

pub(crate) fn apply(findings: &mut [Finding], n: &Normalized, catalog: &Catalog, tol: &Tolerances) {
    let index_of: HashMap<&str, usize> = n
        .nodes
        .iter()
        .enumerate()
        .map(|(i, node)| (node.id.as_str(), i))
        .collect();
    for finding in findings.iter_mut() {
        match finding.kind {
            FindingKind::Color => {
                let Some(actual) = actual_color(finding) else {
                    continue;
                };
                let node = finding
                    .node
                    .as_deref()
                    .and_then(|id| index_of.get(id))
                    .map(|&i| &n.nodes[i]);
                let tolerance =
                    effective_tolerances(node.and_then(|node| node.compare.as_ref()), tol)
                        .color_delta_e;
                finding.token_actual = catalog
                    .color_match(actual, tolerance, finding.token_expected.as_deref())
                    .map(str::to_string);
                describe(finding, catalog, &actual.to_hex());
            }
            FindingKind::Radius => {
                let Some(actual) = finding.actual.as_f64() else {
                    continue;
                };
                finding.token_actual = catalog
                    .number_match("radius", actual, finding.token_expected.as_deref())
                    .map(str::to_string);
                describe(finding, catalog, &amount(actual));
            }
            FindingKind::Spacing => {
                let Some(actual) = finding.actual.as_f64() else {
                    continue;
                };
                finding.token_expected = spacing_expected(finding, n, &index_of);
                finding.token_actual = catalog
                    .number_match("space", actual, finding.token_expected.as_deref())
                    .map(str::to_string);
                describe(finding, catalog, &amount(actual));
            }
            FindingKind::Font => {
                if let Some(path) = finding.token_expected.clone() {
                    finding.hint = format!("{} (use {})", finding.hint, catalog.named(&path));
                }
            }
            _ => {}
        }
    }
}
