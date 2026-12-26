use std::collections::HashMap;

use protodactyl_model::{CapturedStyle, Color, NodeKind, StyleSource, Target, Tolerances};
use serde_json::{Map, Value, json};
use unicode_normalization::UnicodeNormalization;

use crate::colors::{WHITE_BACKDROP, ciede2000, over, over_white};
use crate::matching::Matching;
use crate::measure::{
    Finding, FindingKind, Severity, amount, bounds_value, effective_tolerances, num,
};
use crate::normalize::{NormElement, NormNode, Normalized, collapse};

const RADIUS_TOLERANCE: f64 = 1.0;
const OPACITY_TOLERANCE: f64 = 0.05;
const EPSILON: f64 = 1e-9;

fn canonical_text(text: &str) -> String {
    collapse(text).unwrap_or_default().nfc().collect()
}

fn display_family(family: &str) -> String {
    family
        .split(',')
        .next()
        .unwrap_or("")
        .trim()
        .trim_matches(|c| c == '"' || c == '\'')
        .trim()
        .to_string()
}

fn first_family(family: &str) -> String {
    display_family(family).to_lowercase()
}

fn finding(node: &NormNode, kind: FindingKind, severity: Severity, element: usize) -> Finding {
    Finding {
        severity,
        kind,
        node: Some(node.id.clone()),
        expected: Value::Null,
        actual: Value::Null,
        delta: None,
        token_expected: None,
        token_actual: None,
        hint: String::new(),
        element_index: Some(element),
        slot: None,
        explained: [false; 2],
    }
}

fn text_finding(node: &NormNode, element: &NormElement, index: usize) -> Option<Finding> {
    let expected = canonical_text(node.text.as_deref()?);
    let actual = element.text.as_deref().map(canonical_text);
    if actual.as_deref() == Some(expected.as_str()) {
        return None;
    }
    let mut f = finding(node, FindingKind::Text, Severity::Error, index);
    f.expected = json!(expected);
    f.actual = actual.map_or(Value::Null, |a| json!(a));
    f.hint = format!("change text of `{}` to \"{}\"", node.id, expected);
    Some(f)
}

fn font_finding(
    node: &NormNode,
    element: &NormElement,
    index: usize,
    tol: &Tolerances,
) -> Option<Finding> {
    let typography = node.typography.as_ref()?;
    let style = &element.style;
    let mut expected = Map::new();
    let mut actual = Map::new();
    let mut delta = Map::new();
    let mut hints = Vec::new();

    if let Some(size) = style.font_size
        && (size - typography.font_size).abs() > tol.font_size + EPSILON
    {
        expected.insert("size".into(), num(typography.font_size));
        actual.insert("size".into(), num(size));
        delta.insert("size".into(), num(size - typography.font_size));
        hints.push(format!(
            "set font size of `{}` to {}",
            node.id,
            amount(typography.font_size)
        ));
    }
    if let Some(weight) = style.font_weight
        && weight != typography.font_weight
    {
        expected.insert("weight".into(), json!(typography.font_weight));
        actual.insert("weight".into(), json!(weight));
        hints.push(format!(
            "set font weight of `{}` to {}",
            node.id, typography.font_weight
        ));
    }
    if let Some(family) = style.font_family.as_deref()
        && first_family(family) != first_family(&typography.font_family)
    {
        let want = display_family(&typography.font_family);
        expected.insert("family".into(), json!(want));
        actual.insert("family".into(), json!(display_family(family)));
        hints.push(format!("set font family of `{}` to {}", node.id, want));
    }
    if expected.is_empty() {
        return None;
    }
    let mut f = finding(node, FindingKind::Font, Severity::Error, index);
    f.expected = Value::Object(expected);
    f.actual = Value::Object(actual);
    f.delta = (!delta.is_empty()).then_some(Value::Object(delta));
    f.token_expected = node.tokens.get("textStyle").cloned();
    f.hint = hints.join("; ");
    Some(f)
}

fn effective_background(n: &Normalized, element: usize) -> Color {
    let mut layers = Vec::new();
    let mut current = Some(element);
    while let Some(i) = current {
        if let Some(bg) = n.elements[i].style.background.filter(|c| c.a > 0) {
            layers.push(bg);
            if bg.a == 255 {
                break;
            }
        }
        current = n.elements[i].parent;
    }
    layers
        .iter()
        .rev()
        .fold(WHITE_BACKDROP, |base, layer| over(*layer, base))
}

fn holds_a_fill(kind: NodeKind) -> bool {
    matches!(
        kind,
        NodeKind::Frame | NodeKind::Rect | NodeKind::Ellipse | NodeKind::Instance
    )
}

fn color_finding(
    n: &Normalized,
    node: &NormNode,
    element: &NormElement,
    index: usize,
    tol: &Tolerances,
) -> Option<Finding> {
    if node.kind == NodeKind::Text {
        let actual = element.style.color.filter(|c| c.a > 0)?;
        return color_against(
            node,
            element,
            index,
            tol,
            actual,
            over_white(actual),
            "text color",
            !behind_later_root(n, index),
        );
    }
    let own = element.style.background.filter(|c| c.a > 0);
    let lost = own.is_none();
    let undeclared = n.structural && element.style.background.is_none();
    if lost && (!holds_a_fill(node.kind) || element.style == CapturedStyle::default() || undeclared)
    {
        return None;
    }
    let effective = effective_background(n, index);
    let shown = own.unwrap_or(effective);
    let trusted = !mostly_covered(n, element, index) && !behind_later_root(n, index);
    let mut f = color_against(
        node,
        element,
        index,
        tol,
        shown,
        effective,
        "fill color",
        trusted,
    )?;
    if lost {
        f.hint = format!("{} (no background was captured on `{}`)", f.hint, node.id);
    }
    Some(f)
}

fn mostly_covered(n: &Normalized, element: &NormElement, index: usize) -> bool {
    let Some(own) = element.bounds else {
        return false;
    };
    let area = own[2] * own[3];
    if area <= 0.0 {
        return false;
    }
    let covered: f64 = n
        .elements
        .iter()
        .filter(|child| child.parent == Some(index))
        .filter_map(|child| child.bounds)
        .map(|b| {
            let w = (own[0] + own[2]).min(b[0] + b[2]) - own[0].max(b[0]);
            let h = (own[1] + own[3]).min(b[1] + b[3]) - own[1].max(b[1]);
            w.max(0.0) * h.max(0.0)
        })
        .sum();
    covered > area * SAMPLE_COVERAGE
}

fn behind_later_root(n: &Normalized, index: usize) -> bool {
    let window = n.elements[index].window;
    n.elements.iter().any(|e| e.window > window)
}

const SAMPLE_COVERAGE: f64 = 0.5;
const SAMPLED_ERROR_FACTOR: f64 = 4.0;

#[allow(clippy::too_many_arguments)]
fn color_against(
    node: &NormNode,
    element: &NormElement,
    index: usize,
    tol: &Tolerances,
    actual: Color,
    effective: Color,
    role: &str,
    trusted: bool,
) -> Option<Finding> {
    let sampled = element.style_source == StyleSource::Sampled
        || (role == "fill color" && element.fill_sampled);
    let expected = node.paint?;
    if expected.a == 0 {
        return None;
    }
    let trusted = trusted && expected.a == 255;
    let distance = ciede2000(over_white(expected), effective);
    if distance <= tol.color_delta_e + EPSILON {
        return None;
    }
    let mut f = finding(
        node,
        FindingKind::Color,
        if sampled && !(trusted && distance > tol.color_delta_e * SAMPLED_ERROR_FACTOR) {
            Severity::Warn
        } else {
            Severity::Error
        },
        index,
    );
    f.expected = json!(expected.to_hex());
    f.actual = if sampled {
        json!({"color": actual.to_hex(), "sampled": true})
    } else {
        json!(actual.to_hex())
    };
    f.delta = Some(json!({"deltaE": num(distance)}));
    f.token_expected = node.tokens.get("fill").cloned();
    f.hint = format!("set {role} of `{}` to {}", node.id, expected.to_hex());
    Some(f)
}

fn radius_finding(node: &NormNode, element: &NormElement, index: usize) -> Option<Finding> {
    let actual = element.style.radius?;
    let expected = node.radius[0];
    if node.radius.iter().any(|r| (r - expected).abs() > EPSILON) {
        return None;
    }
    if (actual - expected).abs() <= RADIUS_TOLERANCE + EPSILON {
        return None;
    }
    let mut f = finding(node, FindingKind::Radius, Severity::Warn, index);
    f.expected = num(expected);
    f.actual = num(actual);
    f.delta = Some(num(actual - expected));
    f.token_expected = node
        .tokens
        .get("radius")
        .or_else(|| node.tokens.get("radius[0]"))
        .cloned();
    f.hint = format!("set corner radius of `{}` to {}", node.id, amount(expected));
    Some(f)
}

fn opacity_finding(node: &NormNode, element: &NormElement, index: usize) -> Option<Finding> {
    let actual = element.style.opacity?;
    if (actual - node.opacity).abs() <= OPACITY_TOLERANCE + EPSILON {
        return None;
    }
    let mut f = finding(node, FindingKind::Color, Severity::Warn, index);
    f.expected = num(node.opacity);
    f.actual = num(actual);
    f.delta = Some(num(actual - node.opacity));
    f.hint = format!("set opacity of `{}` to {}", node.id, amount(node.opacity));
    Some(f)
}

pub(crate) fn text_carriers(n: &Normalized, m: &Matching) -> Vec<(usize, usize)> {
    let index_of: HashMap<&str, usize> = n
        .nodes
        .iter()
        .enumerate()
        .map(|(i, node)| (node.id.as_str(), i))
        .collect();
    let mut element_of: Vec<Option<usize>> = vec![None; n.nodes.len()];
    for pair in &m.pairs {
        if let Some(&i) = index_of.get(pair.node.as_str()) {
            element_of[i] = Some(pair.element);
        }
    }
    let mut taken = vec![false; n.nodes.len()];
    let mut out = Vec::new();
    for (i, node) in n.nodes.iter().enumerate() {
        let Some(e) = element_of[i] else {
            continue;
        };
        if node.kind == NodeKind::Text {
            continue;
        }
        let element = &n.elements[e];
        if element.style_source == StyleSource::None {
            continue;
        }
        let Some(wanted) = element.text.as_deref().map(canonical_text) else {
            continue;
        };
        let found = (i + 1..n.nodes.len()).find(|&t| {
            let candidate = &n.nodes[t];
            !taken[t]
                && element_of[t].is_none()
                && candidate.kind == NodeKind::Text
                && candidate.text.as_deref().map(canonical_text).as_deref() == Some(&wanted)
                && descends_from(n, t, i)
        });
        if let Some(t) = found {
            taken[t] = true;
            out.push((t, e));
        }
    }
    out
}

fn descends_from(n: &Normalized, node: usize, ancestor: usize) -> bool {
    let mut current = n.nodes[node].parent;
    while let Some(p) = current {
        if p == ancestor {
            return true;
        }
        current = n.nodes[p].parent;
    }
    false
}

pub fn measure_style(
    n: &Normalized,
    m: &Matching,
    tol: &Tolerances,
    target: Target,
) -> Vec<Finding> {
    let index_of: HashMap<&str, usize> = n
        .nodes
        .iter()
        .enumerate()
        .map(|(i, node)| (node.id.as_str(), i))
        .collect();
    let mut element_of: Vec<Option<usize>> = vec![None; n.nodes.len()];
    for pair in &m.pairs {
        if let Some(&i) = index_of.get(pair.node.as_str()) {
            element_of[i] = Some(pair.element);
        }
    }

    let mut findings = Vec::new();
    for (i, node) in n.nodes.iter().enumerate() {
        let Some(e) = element_of[i] else {
            continue;
        };
        let element = &n.elements[e];
        let effective = effective_tolerances(node.compare.as_ref(), tol);
        let exact = element.style_source == StyleSource::Exact;

        findings.extend(text_finding(node, element, e));
        if element.style_source != StyleSource::None {
            findings.extend(font_finding(node, element, e, &effective));
            findings.extend(color_finding(n, node, element, e, &effective));
        }
        if !n.structural {
            if exact && target != Target::Compose {
                findings.extend(radius_finding(node, element, e));
            }
            if element.style_source != StyleSource::None {
                findings.extend(opacity_finding(node, element, e));
            }
        }
    }

    for (t, e) in text_carriers(n, m) {
        let node = &n.nodes[t];
        let element = &n.elements[e];
        let Some(actual) = element.style.color.filter(|c| c.a > 0) else {
            continue;
        };
        let effective = effective_tolerances(node.compare.as_ref(), tol);
        findings.extend(color_against(
            node,
            element,
            e,
            &effective,
            actual,
            over_white(actual),
            "text color",
            !behind_later_root(n, e),
        ));
    }

    for id in &m.missing {
        if !n.hidden_tops.contains(id) {
            continue;
        }
        let Some(&i) = index_of.get(id.as_str()) else {
            continue;
        };
        let node = &n.nodes[i];
        findings.push(Finding {
            severity: Severity::Error,
            kind: FindingKind::Missing,
            node: Some(node.id.clone()),
            expected: bounds_value(&node.bounds),
            actual: json!({"visible": false}),
            delta: None,
            token_expected: None,
            token_actual: None,
            hint: format!("`{}` is hidden in code", node.id),
            element_index: None,
            slot: None,
            explained: [false; 2],
        });
    }
    findings
}

pub(crate) fn unreadable_notes(n: &Normalized, m: &Matching) -> Vec<String> {
    if n.structural {
        return Vec::new();
    }
    let mut notes = Vec::new();
    for pair in &m.pairs {
        let Some(node) = n.nodes.iter().find(|node| node.id == pair.node) else {
            continue;
        };
        let element = &n.elements[pair.element];
        if node.kind == NodeKind::Text
            && element.style_source == StyleSource::Exact
            && element.style != CapturedStyle::default()
            && element.style.color.is_none_or(|c| c.a == 0)
        {
            notes.push(format!(
                "text color of `{}` was transparent or unreadable in the capture, so it was not compared",
                node.id
            ));
        }
    }
    notes
}
