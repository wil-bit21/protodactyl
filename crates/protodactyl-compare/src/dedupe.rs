use std::collections::{BTreeMap, BTreeSet, HashMap};

use protodactyl_model::{LayoutMode, Tolerances};
use serde_json::Value;

use crate::matching::Matching;
use crate::measure::{Finding, FindingKind, Severity, Side, SpacingSlot, effective_tolerances};
use crate::normalize::Normalized;

fn field(value: &Option<Value>, key: &str) -> Option<f64> {
    value.as_ref()?.get(key)?.as_f64()
}

struct Lookup {
    position: HashMap<usize, usize>,
    size: HashMap<usize, usize>,
    gap: HashMap<usize, usize>,
    lead: HashMap<usize, usize>,
    trail: HashMap<usize, usize>,
}

fn rank(severity: Severity) -> u8 {
    match severity {
        Severity::Error => 2,
        Severity::Warn => 1,
        Severity::Info => 0,
    }
}

fn on_main_axis(n: &Normalized, node: usize, side: Side) -> bool {
    match n.nodes[node].layout.as_ref().map(|l| l.mode) {
        Some(LayoutMode::Column) => side.is_vertical(),
        Some(LayoutMode::Row) => !side.is_vertical(),
        _ => false,
    }
}

fn lookup(findings: &[Finding], n: &Normalized, index_of: &HashMap<&str, usize>) -> Lookup {
    let mut l = Lookup {
        position: HashMap::new(),
        size: HashMap::new(),
        gap: HashMap::new(),
        lead: HashMap::new(),
        trail: HashMap::new(),
    };
    for (i, finding) in findings.iter().enumerate() {
        let Some(&node) = finding.node.as_deref().and_then(|id| index_of.get(id)) else {
            continue;
        };
        match finding.kind {
            FindingKind::Position => {
                l.position.entry(node).or_insert(i);
            }
            FindingKind::Size => {
                l.size.entry(node).or_insert(i);
            }
            FindingKind::Spacing => match finding.slot {
                Some(SpacingSlot::Gap) => {
                    l.gap.entry(node).or_insert(i);
                }
                Some(SpacingSlot::Padding(side)) if on_main_axis(n, node, side) => {
                    if side.is_lead() {
                        l.lead.entry(node).or_insert(i);
                    } else {
                        l.trail.entry(node).or_insert(i);
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }
    l
}

pub(crate) fn dedupe(
    findings: Vec<Finding>,
    n: &Normalized,
    m: &Matching,
    tol: &Tolerances,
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
    let mut children = vec![Vec::new(); n.nodes.len()];
    for (i, node) in n.nodes.iter().enumerate() {
        if let Some(p) = node.parent {
            children[p].push(i);
        }
    }
    let l = lookup(&findings, n, &index_of);
    let position_tol = |i: usize| effective_tolerances(n.nodes[i].compare.as_ref(), tol).position;
    let delta_xy = |i: usize| -> Option<(f64, f64)> {
        let d = &findings[i].delta;
        Some((field(d, "x")?, field(d, "y")?))
    };
    let delta_wh = |i: usize| -> Option<(f64, f64)> {
        let d = &findings[i].delta;
        Some((field(d, "w")?, field(d, "h")?))
    };

    let mut dropped: BTreeSet<usize> = BTreeSet::new();
    let mut credit: BTreeMap<usize, (usize, &'static str)> = BTreeMap::new();

    let mut severity_of: Vec<Severity> = findings.iter().map(|f| f.severity).collect();

    for (p, kids) in children.iter().enumerate() {
        let Some(layout) = n.nodes[p].layout.as_ref() else {
            continue;
        };
        let (axis, word) = match layout.mode {
            LayoutMode::Column => (1usize, "below"),
            LayoutMode::Row => (0usize, "to the right"),
            _ => continue,
        };
        let padding_delta = |slot: Option<&usize>| -> f64 {
            slot.and_then(|&i| findings[i].delta.as_ref())
                .and_then(Value::as_f64)
                .unwrap_or(0.0)
        };
        let lead_delta = padding_delta(l.lead.get(&p));
        let trail_delta = padding_delta(l.trail.get(&p));
        let parent_change = element_of[p]
            .and_then(|e| n.elements[e].bounds)
            .map(|b| b[2 + axis] - n.nodes[p].bounds[2 + axis]);
        let fill_count = kids
            .iter()
            .filter(|&&k| n.nodes[k].fill[axis])
            .count()
            .max(1) as f64;
        let main_delta = |finding: usize| -> f64 {
            delta_wh(finding)
                .map(|(dw, dh)| if axis == 1 { dh } else { dw })
                .unwrap_or(0.0)
        };
        let mut gap_causes: Vec<usize> = Vec::new();
        let mut sibling_causes: Vec<usize> = Vec::new();
        let mut other_main = 0.0;
        for (k, &child) in kids.iter().enumerate() {
            if k > 0
                && let Some(&g) = l.gap.get(&child)
                && let Some(Value::Number(d)) = findings[g].delta.as_ref()
                && let Some(d) = d.as_f64()
            {
                other_main += d;
                gap_causes.push(g);
            }
            if !n.nodes[child].fill[axis]
                && let Some(&size) = l.size.get(&child)
            {
                let main = main_delta(size);
                if main != 0.0 {
                    other_main += main;
                    sibling_causes.push(size);
                }
            }
        }
        let mut acc = 0.0;
        let mut by_padding = 0.0;
        let mut cause: Option<usize> = None;
        let mut causes: Vec<usize> = Vec::new();
        for (k, &child) in kids.iter().enumerate() {
            let spacing = if k == 0 {
                l.lead.get(&p)
            } else {
                l.gap.get(&child)
            };
            if let Some(&s) = spacing
                && let Some(Value::Number(d)) = findings[s].delta.as_ref()
                && let Some(d) = d.as_f64()
            {
                acc += d;
                cause = Some(s);
                causes.push(s);
            }
            if let Some(&pos) = l.position.get(&child)
                && let Some((dx, dy)) = delta_xy(pos)
            {
                let (main, cross) = if axis == 1 { (dy, dx) } else { (dx, dy) };
                let cross = if findings[pos].explained[1 - axis] {
                    0.0
                } else {
                    cross
                };
                let t = position_tol(child);
                if acc.abs() > t && (main - acc).abs() <= t && cross.abs() <= t {
                    dropped.insert(pos);
                    let absorbed = severity_of[pos];
                    for &c in &causes {
                        if rank(absorbed) > rank(severity_of[c]) {
                            severity_of[c] = absorbed;
                        }
                    }
                    if let Some(c) = cause {
                        let entry = credit.entry(c).or_insert((0, word));
                        entry.0 += 1;
                    }
                }
            }
            if let Some(&size) = l.size.get(&child)
                && let Some((dw, dh)) = delta_wh(size)
            {
                let (main, cross) = if axis == 1 { (dh, dw) } else { (dw, dh) };
                if main != 0.0 {
                    acc += main;
                    let t = position_tol(child);
                    let cross_ok = findings[size].explained[1 - axis] || cross.abs() <= t;
                    let explained_by_flex = n.nodes[child].fill[axis]
                        && cross_ok
                        && (l.lead.contains_key(&p)
                            || l.trail.contains_key(&p)
                            || !gap_causes.is_empty()
                            || !sibling_causes.is_empty())
                        && parent_change.is_some_and(|pc| {
                            (main - (pc - lead_delta - trail_delta - other_main) / fill_count).abs()
                                <= t
                        });
                    if explained_by_flex {
                        dropped.insert(size);
                        by_padding += main;
                        let padding = [l.lead.get(&p), l.trail.get(&p)].into_iter().flatten();
                        for cause_index in padding.chain(&gap_causes).chain(&sibling_causes) {
                            if rank(severity_of[size]) > rank(severity_of[*cause_index]) {
                                severity_of[*cause_index] = severity_of[size];
                            }
                            if !causes.contains(cause_index) {
                                causes.push(*cause_index);
                            }
                        }
                    } else {
                        cause = Some(size);
                        causes.push(size);
                    }
                }
            }
        }
        if let (Some(&trail), Some(parent_element)) = (l.trail.get(&p), element_of[p])
            && let Some(Value::Number(d)) = findings[trail].delta.as_ref()
            && let Some(d) = d.as_f64()
            && let Some(actual) = n.elements[parent_element].bounds
        {
            let parent_change = actual[2 + axis] - n.nodes[p].bounds[2 + axis];
            let t = position_tol(p);
            let acc = acc - by_padding;
            if acc.abs() > t
                && (d - (parent_change - acc)).abs() <= t
                && rank(severity_of[trail]) <= rank(findings[trail].severity)
            {
                dropped.insert(trail);
                let absorbed = severity_of[trail];
                for &c in &causes {
                    if rank(absorbed) > rank(severity_of[c]) {
                        severity_of[c] = absorbed;
                    }
                }
            }
        }
    }

    let mut out = Vec::with_capacity(findings.len());
    for (i, mut finding) in findings.into_iter().enumerate() {
        if dropped.contains(&i) {
            continue;
        }
        if rank(severity_of[i]) > rank(finding.severity) {
            finding.severity = severity_of[i];
        }
        if let Some(&(count, word)) = credit.get(&i) {
            let live = if count == 1 { "node" } else { "nodes" };
            finding.hint = format!("{} (moves {count} {live} {word})", finding.hint);
        }
        out.push(finding);
    }
    out
}
