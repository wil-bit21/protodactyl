use std::collections::HashMap;

use protodactyl_model::{Align, CompareOpts, Justify, LayoutMode, ScrollAxis, Tolerances};
use serde::Serialize;
use serde_json::{Value, json};

use crate::matching::{INTERACTIVE, Matching};
use crate::normalize::{NormElement, NormNode, Normalized};

const EPSILON: f64 = 1e-9;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warn,
    Info,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FindingKind {
    Missing,
    Extra,
    Position,
    Size,
    Spacing,
    Text,
    Font,
    Color,
    Radius,
    Visual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Top,
    Right,
    Bottom,
    Left,
}

impl Side {
    pub fn padding_index(self) -> usize {
        match self {
            Side::Top => 0,
            Side::Right => 1,
            Side::Bottom => 2,
            Side::Left => 3,
        }
    }

    pub fn is_vertical(self) -> bool {
        matches!(self, Side::Top | Side::Bottom)
    }

    pub fn is_lead(self) -> bool {
        matches!(self, Side::Top | Side::Left)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpacingSlot {
    Gap,
    Padding(Side),
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    pub severity: Severity,
    pub kind: FindingKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node: Option<String>,
    pub expected: Value,
    pub actual: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delta: Option<Value>,
    pub token_expected: Option<String>,
    pub token_actual: Option<String>,
    pub hint: String,
    #[serde(skip)]
    pub element_index: Option<usize>,
    #[serde(skip)]
    pub slot: Option<SpacingSlot>,
    #[serde(skip)]
    pub explained: [bool; 2],
}

pub fn effective_tolerances(compare: Option<&CompareOpts>, base: &Tolerances) -> Tolerances {
    let mut effective = base.clone();
    if let Some(opts) = compare {
        effective.position = opts.position.unwrap_or(base.position);
        effective.size = opts.size.unwrap_or(base.size);
        effective.color_delta_e = opts.color_delta_e.unwrap_or(base.color_delta_e);
        effective.font_size = opts.font_size.unwrap_or(base.font_size);
    }
    effective
}

fn round(value: f64) -> f64 {
    let rounded = (value * 1000.0).round() / 1000.0;
    if rounded == 0.0 { 0.0 } else { rounded }
}

pub(crate) fn num(value: f64) -> Value {
    let value = round(value);
    if value.fract() == 0.0 && value.abs() < 9_007_199_254_740_992.0 {
        json!(value as i64)
    } else {
        json!(value)
    }
}

pub(crate) fn amount(value: f64) -> String {
    format!("{}", round(value.abs()))
}

fn pair(a: (&str, f64), b: (&str, f64)) -> Value {
    let mut map = serde_json::Map::new();
    map.insert(a.0.to_string(), num(a.1));
    map.insert(b.0.to_string(), num(b.1));
    Value::Object(map)
}

struct Strictness {
    tolerance: f64,
    lenient: bool,
    tagged: bool,
}

impl Strictness {
    fn grade(&self, delta: f64) -> Option<Severity> {
        let magnitude = delta.abs();
        if magnitude <= self.tolerance + EPSILON {
            None
        } else if self.tagged {
            Some(Severity::Error)
        } else if self.lenient && magnitude <= 2.0 * self.tolerance + EPSILON {
            Some(Severity::Warn)
        } else {
            Some(Severity::Error)
        }
    }
}

fn position_strictness(node: &NormNode, base: &Tolerances) -> Strictness {
    let effective = effective_tolerances(node.compare.as_ref(), base);
    let overridden = node.compare.as_ref().is_some_and(|c| c.position.is_some());
    Strictness {
        tolerance: effective.position,
        lenient: !overridden && base.position == Tolerances::default().position,
        tagged: node.tagged,
    }
}

fn size_strictness(node: &NormNode, base: &Tolerances) -> Strictness {
    let effective = effective_tolerances(node.compare.as_ref(), base);
    let overridden = node.compare.as_ref().is_some_and(|c| c.size.is_some());
    Strictness {
        tolerance: effective.size,
        lenient: !overridden && base.size == Tolerances::default().size,
        tagged: node.tagged,
    }
}

fn worse(a: Option<Severity>, b: Option<Severity>) -> Option<Severity> {
    match (a, b) {
        (Some(Severity::Error), _) | (_, Some(Severity::Error)) => Some(Severity::Error),
        (Some(s), _) | (_, Some(s)) => Some(s),
        _ => None,
    }
}

fn is_interactive_role(role: &str) -> bool {
    INTERACTIVE.contains(&role.to_lowercase().as_str())
}

struct Ctx<'a> {
    n: &'a Normalized,
    tol: &'a Tolerances,
    element_of: Vec<Option<usize>>,
    children: Vec<Vec<usize>>,
    predicted: Vec<[f64; 2]>,
    explained: Vec<[bool; 2]>,
    extra: Vec<[f64; 2]>,
}

fn main_axis(node: &NormNode) -> Option<usize> {
    match node.layout.as_ref()?.mode {
        LayoutMode::Column => Some(1),
        LayoutMode::Row => Some(0),
        _ => None,
    }
}

fn fills(n: &Normalized, children: &[Vec<usize>], i: usize, a: usize) -> bool {
    n.nodes[i].fill[a]
        || (n.nodes[i].hug[a] && children[i].iter().any(|&k| fills(n, children, k, a)))
}

fn predict_node(
    n: &Normalized,
    children: &[Vec<usize>],
    extra: &[[f64; 2]],
    memo: &mut [[Option<f64>; 2]],
    i: usize,
    a: usize,
) -> f64 {
    if let Some(value) = memo[i][a] {
        return value;
    }
    let node = &n.nodes[i];
    let value = if i == 0 {
        match n.viewport_mismatch {
            Some((w, h)) if node.fill[a] => (if a == 0 { w } else { h }) - node.bounds[2 + a],
            _ => 0.0,
        }
    } else if fills(n, children, i, a) {
        match node.parent {
            Some(p) => {
                let parent_change = predict_node(n, children, extra, memo, p, a);
                if main_axis(&n.nodes[p]) == Some(a) {
                    let mut fill_count = 0.0;
                    let mut fixed = 0.0;
                    for &k in &children[p] {
                        if fills(n, children, k, a) {
                            fill_count += 1.0;
                        } else {
                            fixed += predict_node(n, children, extra, memo, k, a);
                        }
                    }
                    (parent_change - fixed) / fill_count
                } else {
                    parent_change + extra[i][a]
                }
            }
            None => 0.0,
        }
    } else if node.hug[a] {
        let values: Vec<f64> = children[i]
            .iter()
            .map(|&k| {
                if fills(n, children, k, a) {
                    0.0
                } else {
                    predict_node(n, children, extra, memo, k, a)
                }
            })
            .collect();
        if values.is_empty() {
            0.0
        } else if main_axis(node) == Some(a) {
            values.iter().sum()
        } else {
            values.iter().copied().fold(f64::MIN, f64::max)
        }
    } else {
        0.0
    };
    memo[i][a] = Some(value);
    value
}

fn predict(n: &Normalized, children: &[Vec<usize>], extra: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut memo = vec![[None; 2]; n.nodes.len()];
    (0..n.nodes.len())
        .map(|i| {
            [
                predict_node(n, children, extra, &mut memo, i, 0),
                predict_node(n, children, extra, &mut memo, i, 1),
            ]
        })
        .collect()
}

impl Ctx<'_> {
    fn child_shifts(&self, parent: usize, axis: usize) -> Vec<f64> {
        let kids = &self.children[parent];
        let node = &self.n.nodes[parent];
        let zeros = vec![0.0; kids.len()];
        let (Some(layout), Some(main)) = (node.layout.as_ref(), main_axis(node)) else {
            return zeros;
        };
        let parent_change = self.predicted[parent][axis];
        if axis != main {
            return kids
                .iter()
                .map(|&k| match layout.align {
                    Align::Center => (parent_change - self.predicted[k][axis]) / 2.0,
                    Align::End => parent_change - self.predicted[k][axis],
                    _ => 0.0,
                })
                .collect();
        }
        let free = parent_change - kids.iter().map(|&k| self.predicted[k][axis]).sum::<f64>();
        let count = kids.len() as f64;
        let (lead, gap) = match layout.justify {
            Justify::Start => (0.0, 0.0),
            Justify::Center => (free / 2.0, 0.0),
            Justify::End => (free, 0.0),
            Justify::SpaceBetween => (
                0.0,
                if kids.len() > 1 {
                    free / (count - 1.0)
                } else {
                    0.0
                },
            ),
            Justify::SpaceAround => (free / (2.0 * count), free / count),
        };
        let mut used = 0.0;
        kids.iter()
            .enumerate()
            .map(|(k, &child)| {
                let shift = lead + gap * k as f64 + used;
                used += self.predicted[child][axis];
                shift
            })
            .collect()
    }

    fn position_shift(&self, node: usize) -> [f64; 2] {
        let Some(parent) = self.n.nodes[node].parent else {
            return [0.0; 2];
        };
        if self.element_of[parent].is_none() {
            return [0.0; 2];
        }
        let Some(k) = self.children[parent].iter().position(|&c| c == node) else {
            return [0.0; 2];
        };
        [
            self.child_shifts(parent, 0)[k],
            self.child_shifts(parent, 1)[k],
        ]
    }

    fn element(&self, node: usize) -> Option<&NormElement> {
        self.element_of[node].map(|e| &self.n.elements[e])
    }

    fn matched_ancestor(&self, node: usize) -> Option<usize> {
        let mut current = self.n.nodes[node].parent;
        while let Some(p) = current {
            if self.element_of[p].is_some() {
                return Some(p);
            }
            current = self.n.nodes[p].parent;
        }
        None
    }

    fn relative(&self, node: usize) -> Option<([f64; 2], [f64; 2])> {
        let element = self.element(node)?;
        let expected = &self.n.nodes[node].bounds;
        let actual = &element.bounds?;
        match self.matched_ancestor(node) {
            Some(parent) => {
                let parent_expected = &self.n.nodes[parent].bounds;
                let parent_actual = &self.element(parent)?.bounds?;
                Some((
                    [
                        expected[0] - parent_expected[0],
                        expected[1] - parent_expected[1],
                    ],
                    [actual[0] - parent_actual[0], actual[1] - parent_actual[1]],
                ))
            }
            None if self.n.viewport_mismatch.is_some() => None,
            None => Some(([expected[0], expected[1]], [actual[0], actual[1]])),
        }
    }
}

fn direction(delta: f64, negative: &'static str, positive: &'static str) -> &'static str {
    if delta > 0.0 { negative } else { positive }
}

fn position_finding(ctx: &Ctx, index: usize) -> Option<Finding> {
    let node = &ctx.n.nodes[index];
    let (expected, actual) = ctx.relative(index)?;
    let strictness = position_strictness(node, ctx.tol);
    let dx = actual[0] - expected[0];
    let dy = actual[1] - expected[1];
    let [sx, sy] = ctx.position_shift(index);
    let rx = dx - sx;
    let ry = dy - sy;
    let gx = strictness.grade(rx).filter(|_| !ctx.explained[index][0]);
    let gy = strictness.grade(ry).filter(|_| !ctx.explained[index][1]);
    let severity = worse(gx, gy)?;

    let mut moves = Vec::new();
    if gx.is_some() {
        moves.push(format!(
            "{} by {}",
            direction(rx, "left", "right"),
            amount(rx)
        ));
    }
    if gy.is_some() {
        moves.push(format!("{} by {}", direction(ry, "up", "down"), amount(ry)));
    }
    let movement = moves.join(" and ");

    let hint = ctx
        .n
        .nodes
        .get(node.parent.unwrap_or(usize::MAX))
        .filter(|_| node.parent.is_some_and(|p| ctx.element_of[p].is_some()))
        .and_then(|parent| {
            let layout = parent.layout.as_ref()?;
            let cross_only = match layout.mode {
                LayoutMode::Column => gx.is_some() && gy.is_none(),
                LayoutMode::Row => gy.is_some() && gx.is_none(),
                _ => false,
            };
            cross_only.then(|| {
                format!(
                    "check align of `{}` (`{}`): move `{}` {}",
                    parent.id,
                    align_name(layout.align),
                    node.id,
                    movement
                )
            })
        })
        .unwrap_or_else(|| format!("move `{}` {}", node.id, movement));

    Some(Finding {
        severity,
        kind: FindingKind::Position,
        node: Some(node.id.clone()),
        expected: pair(("x", expected[0]), ("y", expected[1])),
        actual: pair(("x", actual[0]), ("y", actual[1])),
        delta: Some(pair(("x", dx), ("y", dy))),
        token_expected: None,
        token_actual: None,
        hint,
        element_index: ctx.element_of[index],
        slot: None,
        explained: ctx.explained[index],
    })
}

fn align_name(align: protodactyl_model::Align) -> &'static str {
    match align {
        protodactyl_model::Align::Start => "start",
        protodactyl_model::Align::Center => "center",
        protodactyl_model::Align::End => "end",
        protodactyl_model::Align::Stretch => "stretch",
    }
}

fn size_finding(ctx: &Ctx, index: usize) -> Option<Finding> {
    let node = &ctx.n.nodes[index];
    let element = ctx.element(index)?;
    let strictness = size_strictness(node, ctx.tol);
    let actual_bounds = element.bounds?;
    let dw = actual_bounds[2] - node.bounds[2];
    let dh = actual_bounds[3] - node.bounds[3];
    let rw = dw - ctx.predicted[index][0];
    let rh = dh - ctx.predicted[index][1];
    let gw = strictness.grade(rw).filter(|_| !ctx.explained[index][0]);
    let gh = strictness.grade(rh).filter(|_| !ctx.explained[index][1]);
    let severity = worse(gw, gh)?;

    let mut changes = Vec::new();
    if gw.is_some() {
        changes.push(format!(
            "{} width of `{}` by {}",
            direction(rw, "decrease", "increase"),
            node.id,
            amount(rw)
        ));
    }
    if gh.is_some() {
        changes.push(format!(
            "{} height of `{}` by {}",
            direction(rh, "decrease", "increase"),
            node.id,
            amount(rh)
        ));
    }

    Some(Finding {
        severity,
        kind: FindingKind::Size,
        node: Some(node.id.clone()),
        expected: pair(("w", node.bounds[2]), ("h", node.bounds[3])),
        actual: pair(("w", actual_bounds[2]), ("h", actual_bounds[3])),
        delta: Some(pair(("w", dw), ("h", dh))),
        token_expected: None,
        token_actual: None,
        hint: changes.join(" and "),
        element_index: ctx.element_of[index],
        slot: None,
        explained: ctx.explained[index],
    })
}

fn viewport_finding(ctx: &Ctx) -> Option<Finding> {
    let (width, height) = ctx.n.viewport_mismatch?;
    let root = ctx.n.nodes.first()?;
    let (ew, eh) = (root.bounds[2], root.bounds[3]);
    Some(Finding {
        severity: Severity::Error,
        kind: FindingKind::Size,
        node: Some(root.id.clone()),
        expected: pair(("w", ew), ("h", eh)),
        actual: pair(("w", width), ("h", height)),
        delta: Some(pair(("w", width - ew), ("h", height - eh))),
        token_expected: None,
        token_actual: None,
        hint: match (&ctx.n.device_capture, &ctx.n.device_match) {
            (Some(device), Some(found)) => format!(
                "the phone is {}x{} dp but the mockup device {} is {}x{}; the device profile {} matches this capture: compare with --device {}",
                amount(width),
                amount(height),
                device,
                amount(ew),
                amount(eh),
                found,
                found
            ),
            (Some(device), None) => format!(
                "the phone is {}x{} dp but the mockup device {} is {}x{}; run protodactyl device add --from-adb and compare with --device <new id>",
                amount(width),
                amount(height),
                device,
                amount(ew),
                amount(eh)
            ),
            (None, _) => format!(
                "the capture viewport was {}x{} but the mockup device is {}x{}; check the viewport meta tag or the metrics override so the capture runs at the device size",
                amount(width),
                amount(height),
                amount(ew),
                amount(eh)
            ),
        },
        element_index: ctx.element_of[0],
        slot: None,
        explained: [false; 2],
    })
}

fn spacing_finding(
    node: &str,
    (expected, actual): (f64, f64),
    tolerance: f64,
    predicted: f64,
    label: String,
    element_index: Option<usize>,
    slot: SpacingSlot,
) -> Option<Finding> {
    let delta = actual - expected;
    let residual = delta - predicted;
    if residual.abs() <= tolerance + EPSILON {
        return None;
    }
    Some(Finding {
        severity: Severity::Warn,
        kind: FindingKind::Spacing,
        node: Some(node.to_string()),
        expected: num(expected),
        actual: num(actual),
        delta: Some(num(delta)),
        token_expected: None,
        token_actual: None,
        hint: format!(
            "{} {label} by {}",
            direction(residual, "decrease", "increase"),
            amount(residual)
        ),
        element_index,
        slot: Some(slot),
        explained: [false; 2],
    })
}

fn spacing_findings(ctx: &Ctx, parent: usize, out: &mut Vec<Finding>) {
    let node = &ctx.n.nodes[parent];
    let Some(layout) = node.layout.as_ref() else {
        return;
    };
    let vertical = match layout.mode {
        LayoutMode::Column => true,
        LayoutMode::Row => false,
        _ => return,
    };
    let Some(parent_bounds) = ctx.element(parent).and_then(|e| e.bounds) else {
        return;
    };
    let (start, size) = if vertical { (1, 3) } else { (0, 2) };
    let (lead, trail, lead_side, trail_side) = if vertical {
        ("top", "bottom", Side::Top, Side::Bottom)
    } else {
        ("left", "right", Side::Left, Side::Right)
    };
    let children = &ctx.children[parent];
    let axis = size - 2;
    let shifts = ctx.child_shifts(parent, axis);
    let parent_change = ctx.predicted[parent][axis];
    let parent_tol = effective_tolerances(node.compare.as_ref(), ctx.tol).position;

    if let Some(&first) = children.first()
        && let Some(first_bounds) = ctx.element(first).and_then(|e| e.bounds)
    {
        let expected = ctx.n.nodes[first].bounds[start] - node.bounds[start];
        let actual = first_bounds[start] - parent_bounds[start];
        let before = out.len();
        out.extend(spacing_finding(
            &node.id,
            (expected, actual),
            parent_tol,
            shifts[0],
            format!("{lead} padding of `{}`", node.id),
            ctx.element_of[first],
            SpacingSlot::Padding(lead_side),
        ));
        if let (Some(scroll), Some(added)) = (node.scroll.as_ref(), out.get_mut(before)) {
            let along = match scroll.axis {
                ScrollAxis::Both => true,
                ScrollAxis::Y => vertical,
                ScrollAxis::X => !vertical,
            };
            let offset = if vertical { scroll.y } else { scroll.x };
            let delta = actual - expected;
            let uniform = children
                .iter()
                .filter_map(|&c| {
                    ctx.element(c)
                        .and_then(|e| e.bounds)
                        .map(|bounds| bounds[start] - ctx.n.nodes[c].bounds[start])
                })
                .collect::<Vec<f64>>();
            let shared = uniform.len() >= 2
                && uniform
                    .iter()
                    .all(|shift| (shift - delta).abs() <= parent_tol)
                && offset - delta >= -parent_tol;
            if along && shared {
                added.hint = format!(
                    "{} (`{}` scrolls: if the capture was taken at a different scroll offset than the mockup's {}, every row moves by the difference)",
                    added.hint,
                    node.id,
                    amount(offset)
                );
            }
        }
    }

    for (k, window) in children.windows(2).enumerate() {
        let (a, b) = (window[0], window[1]);
        let (Some(ea), Some(eb)) = (
            ctx.element(a).and_then(|e| e.bounds),
            ctx.element(b).and_then(|e| e.bounds),
        ) else {
            continue;
        };
        let (na, nb) = (&ctx.n.nodes[a], &ctx.n.nodes[b]);
        let expected = nb.bounds[start] - (na.bounds[start] + na.bounds[size]);
        let actual = eb[start] - (ea[start] + ea[size]);
        let tolerance = effective_tolerances(nb.compare.as_ref(), ctx.tol).position;
        out.extend(spacing_finding(
            &nb.id,
            (expected, actual),
            tolerance,
            shifts[k + 1] - shifts[k] - ctx.predicted[a][axis],
            format!("gap between `{}` and `{}`", na.id, nb.id),
            ctx.element_of[b],
            SpacingSlot::Gap,
        ));
    }

    if let Some(&last) = children.last()
        && let Some(last_bounds) = ctx.element(last).and_then(|e| e.bounds)
    {
        let expected = (node.bounds[start] + node.bounds[size])
            - (ctx.n.nodes[last].bounds[start] + ctx.n.nodes[last].bounds[size]);
        let actual =
            (parent_bounds[start] + parent_bounds[size]) - (last_bounds[start] + last_bounds[size]);
        out.extend(spacing_finding(
            &node.id,
            (expected, actual),
            parent_tol,
            parent_change - (shifts[shifts.len() - 1] + ctx.predicted[last][axis]),
            format!("{trail} padding of `{}`", node.id),
            ctx.element_of[last],
            SpacingSlot::Padding(trail_side),
        ));
    }
}

type PaddingRow = (usize, (f64, f64, f64), (f64, f64, f64));

fn cross_padding_findings(ctx: &mut Ctx, parent: usize, out: &mut Vec<Finding>) {
    let node = &ctx.n.nodes[parent];
    let Some(layout) = node.layout.as_ref() else {
        return;
    };
    let (axis, lead_side, trail_side, lead_name, trail_name) = match layout.mode {
        LayoutMode::Column => (0usize, Side::Left, Side::Right, "left", "right"),
        LayoutMode::Row => (1usize, Side::Top, Side::Bottom, "top", "bottom"),
        _ => return,
    };
    let Some(parent_bounds) = ctx.element(parent).and_then(|e| e.bounds) else {
        return;
    };
    let shifts = ctx.child_shifts(parent, axis);
    let parent_change = ctx.predicted[parent][axis];
    let tolerance = effective_tolerances(node.compare.as_ref(), ctx.tol).position;

    let mut rows = Vec::new();
    for (k, &child) in ctx.children[parent].iter().enumerate() {
        if !ctx.n.nodes[child].fill[axis] {
            continue;
        }
        let Some(bounds) = ctx.element(child).and_then(|e| e.bounds) else {
            continue;
        };
        let expected = &ctx.n.nodes[child].bounds;
        let start_expected = expected[axis] - node.bounds[axis];
        let start_actual = bounds[axis] - parent_bounds[axis];
        let end_expected =
            (node.bounds[axis] + node.bounds[2 + axis]) - (expected[axis] + expected[2 + axis]);
        let end_actual =
            (parent_bounds[axis] + parent_bounds[2 + axis]) - (bounds[axis] + bounds[2 + axis]);
        let end_shift = parent_change - shifts[k] - ctx.predicted[child][axis];
        rows.push((
            child,
            (start_expected, start_actual, shifts[k]),
            (end_expected, end_actual, end_shift),
        ));
    }
    let Some(first) = rows.first() else {
        return;
    };
    let start_residual = |r: &PaddingRow| r.1.1 - r.1.0 - r.1.2;
    let end_residual = |r: &PaddingRow| r.2.1 - r.2.0 - r.2.2;
    let agree = |value: &dyn Fn(&PaddingRow) -> f64| {
        let base = value(first);
        rows.iter()
            .all(|r| (value(r) - base).abs() <= tolerance + EPSILON)
    };
    if !agree(&start_residual) || !agree(&end_residual) {
        return;
    }
    let lead_off = start_residual(first).abs() > tolerance + EPSILON;
    let trail_off = end_residual(first).abs() > tolerance + EPSILON;
    if !lead_off && !trail_off {
        return;
    }
    let element_index = ctx.element_of[first.0];
    let side_severity = |residual: &dyn Fn(&PaddingRow) -> f64| {
        let mut severity = Severity::Warn;
        for row in &rows {
            let strictness = position_strictness(&ctx.n.nodes[row.0], ctx.tol);
            if strictness.grade(residual(row)) == Some(Severity::Error) {
                severity = Severity::Error;
            }
        }
        severity
    };
    let lead_severity = side_severity(&start_residual);
    let trail_severity = side_severity(&end_residual);
    if lead_off {
        out.extend(
            spacing_finding(
                &node.id,
                (first.1.0, first.1.1),
                tolerance,
                first.1.2,
                format!("{lead_name} padding of `{}`", node.id),
                element_index,
                SpacingSlot::Padding(lead_side),
            )
            .map(|f| Finding {
                severity: lead_severity,
                ..f
            }),
        );
    }
    if trail_off {
        out.extend(
            spacing_finding(
                &node.id,
                (first.2.0, first.2.1),
                tolerance,
                first.2.2,
                format!("{trail_name} padding of `{}`", node.id),
                element_index,
                SpacingSlot::Padding(trail_side),
            )
            .map(|f| Finding {
                severity: trail_severity,
                ..f
            }),
        );
    }
    for row in &rows {
        let lead = if lead_off { start_residual(row) } else { 0.0 };
        let trail = if trail_off { end_residual(row) } else { 0.0 };
        ctx.extra[row.0][axis] = -(lead + trail);
    }
    let children: Vec<usize> = rows.iter().map(|r| r.0).collect();
    for child in children {
        ctx.explained[child][axis] = true;
    }
    ctx.predicted = predict(ctx.n, &ctx.children, &ctx.extra);
}

pub(crate) fn bounds_value(bounds: &[f64; 4]) -> Value {
    json!({"x": num(bounds[0]), "y": num(bounds[1]), "w": num(bounds[2]), "h": num(bounds[3])})
}

fn extra_actual(element: &NormElement) -> Value {
    let mut map = serde_json::Map::new();
    map.insert("role".into(), json!(element.role));
    map.insert("text".into(), json!(element.text));
    if let Some(b) = element.bounds {
        map.insert("x".into(), num(b[0]));
        map.insert("y".into(), num(b[1]));
        map.insert("w".into(), num(b[2]));
        map.insert("h".into(), num(b[3]));
    }
    Value::Object(map)
}

pub fn measure_geometry(n: &Normalized, m: &Matching, tol: &Tolerances) -> Vec<Finding> {
    let index_of: HashMap<&str, usize> = n
        .nodes
        .iter()
        .enumerate()
        .map(|(i, node)| (node.id.as_str(), i))
        .collect();
    let mut element_of = vec![None; n.nodes.len()];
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
    let extra = vec![[0.0; 2]; n.nodes.len()];
    let predicted = predict(n, &children, &extra);
    let mut ctx = Ctx {
        n,
        tol,
        element_of,
        children,
        predicted,
        explained: vec![[false; 2]; n.nodes.len()],
        extra,
    };
    let mut cross_padding = Vec::new();
    for index in 0..n.nodes.len() {
        cross_padding_findings(&mut ctx, index, &mut cross_padding);
    }

    let mut findings = Vec::new();
    findings.extend(viewport_finding(&ctx));
    findings.extend(cross_padding);
    for index in 0..n.nodes.len() {
        if ctx.element_of[index].is_none() {
            continue;
        }
        findings.extend(position_finding(&ctx, index));
        findings.extend(size_finding(&ctx, index));
        spacing_findings(&ctx, index, &mut findings);
    }

    let carried: Vec<usize> = crate::style::text_carriers(n, m)
        .into_iter()
        .map(|(t, _)| t)
        .collect();
    for id in &m.missing {
        if n.hidden.contains(id) {
            continue;
        }
        let Some(&i) = index_of.get(id.as_str()) else {
            continue;
        };
        if carried.contains(&i) {
            continue;
        }
        let node = &n.nodes[i];
        if node.offscreen {
            continue;
        }
        findings.push(Finding {
            severity: if node.tagged {
                Severity::Error
            } else {
                Severity::Warn
            },
            kind: FindingKind::Missing,
            node: Some(node.id.clone()),
            expected: bounds_value(&node.bounds),
            actual: Value::Null,
            delta: None,
            token_expected: None,
            token_actual: None,
            hint: format!("add `{}` to the built screen", node.id),
            element_index: None,
            slot: None,
            explained: [false; 2],
        });
    }

    for &e in &m.extra {
        let element = &n.elements[e];
        let interactive = is_interactive_role(&element.role);
        let label = element
            .text
            .clone()
            .or_else(|| element.id.clone())
            .unwrap_or_else(|| element.role.clone());
        findings.push(Finding {
            severity: if interactive {
                Severity::Error
            } else {
                Severity::Warn
            },
            kind: FindingKind::Extra,
            node: element.id.clone(),
            expected: Value::Null,
            actual: extra_actual(element),
            delta: None,
            token_expected: None,
            token_actual: None,
            hint: format!("remove `{label}` from the built screen, or add it to the mockup"),
            element_index: Some(e),
            slot: None,
            explained: [false; 2],
        });
    }

    findings
}
