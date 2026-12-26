use protodactyl_model::{
    Align, Dim, Justify, Layout, LayoutMode, Padding, Scroll, ScrollAxis, Size, SizeValue,
    Tolerances,
};

use crate::clean::{CleanNode, CleanTree};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confidence {
    High,
    Low,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Spacer {
    pub before: usize,
    pub size: Size,
}

#[derive(Debug, Clone, PartialEq)]
pub struct InferredContainer {
    pub path: Vec<usize>,
    pub layout: Layout,
    pub order: Vec<usize>,
    pub child_sizes: Vec<Size>,
    pub spacers: Vec<Spacer>,
    pub scroll: Option<Scroll>,
    pub confidence: Confidence,
    pub note: Option<String>,
}

const LEFTOVER_GAP: f64 = 48.0;

pub fn infer_layout(tree: &CleanTree, tol: &Tolerances) -> Vec<InferredContainer> {
    let mut out = Vec::new();
    walk(&tree.root, tol, None, &mut out);
    out
}

fn walk(node: &CleanNode, tol: &Tolerances, own: Option<&Size>, out: &mut Vec<InferredContainer>) {
    if node.children.is_empty() {
        return;
    }
    let container = infer(node, tol, own);
    let sizes = container.child_sizes.clone();
    out.push(container);
    for (i, child) in node.children.iter().enumerate() {
        walk(child, tol, sizes.get(i), out);
    }
}

fn b(n: &CleanNode) -> [f64; 4] {
    n.element.bounds.unwrap_or([0.0; 4])
}

fn is_text_leaf(n: &CleanNode) -> bool {
    n.element.text.is_some() && n.children.is_empty()
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Dir {
    Column,
    Row,
}

impl Dir {
    pub(crate) fn main(self, r: [f64; 4]) -> (f64, f64) {
        match self {
            Dir::Column => (r[1], r[3]),
            Dir::Row => (r[0], r[2]),
        }
    }

    pub(crate) fn cross(self, r: [f64; 4]) -> (f64, f64) {
        match self {
            Dir::Column => (r[0], r[2]),
            Dir::Row => (r[1], r[3]),
        }
    }
}

fn overflows(node: &CleanNode, tol: f64) -> bool {
    let [px, py, pw, ph] = b(node);
    node.children.iter().any(|c| {
        let [x, y, w, h] = b(c);
        x < px - tol || y < py - tol || x + w > px + pw + tol || y + h > py + ph + tol
    })
}

fn bbox_pads(node: &CleanNode) -> [f64; 4] {
    let [px, py, pw, ph] = b(node);
    let mut min_x = f64::MAX;
    let mut min_y = f64::MAX;
    let mut max_x = f64::MIN;
    let mut max_y = f64::MIN;
    for c in &node.children {
        let [x, y, w, h] = b(c);
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x + w);
        max_y = max_y.max(y + h);
    }
    [
        (min_y - py).max(0.0).round(),
        (px + pw - max_x).max(0.0).round(),
        (py + ph - max_y).max(0.0).round(),
        (min_x - px).max(0.0).round(),
    ]
}

fn hugs(node: &CleanNode, dir: Dir, main_axis: bool, tol: f64) -> bool {
    if node.children.is_empty() {
        return false;
    }
    let Some(captured) = node.element.style.padding else {
        return false;
    };
    let pads = bbox_pads(node);
    let vertical = (dir == Dir::Column) == main_axis;
    let (i, j) = if vertical { (0, 2) } else { (3, 1) };
    (captured[i] - pads[i]).abs() <= tol && (captured[j] - pads[j]).abs() <= tol
}

fn fixed_size(node: &CleanNode) -> Size {
    let [_, _, w, h] = b(node);
    Size {
        w: Some(SizeValue::Px(w)),
        h: Some(SizeValue::Px(h)),
        ..Size::default()
    }
}

fn none_layout() -> Layout {
    Layout {
        mode: LayoutMode::None,
        gap: None,
        padding: None,
        align: None,
        justify: None,
        columns: None,
        rows: None,
    }
}

fn absolute(node: &CleanNode, note: &str) -> InferredContainer {
    InferredContainer {
        path: node.path.clone(),
        layout: none_layout(),
        order: (0..node.children.len()).collect(),
        child_sizes: node.children.iter().map(fixed_size).collect(),
        spacers: Vec::new(),
        scroll: None,
        confidence: Confidence::Low,
        note: Some(note.to_string()),
    }
}

fn sorted_order(bounds: &[[f64; 4]], dir: Dir) -> Vec<usize> {
    let mut order: Vec<usize> = (0..bounds.len()).collect();
    order.sort_by(|&i, &j| {
        let a = bounds[i];
        let c = bounds[j];
        dir.main(a)
            .0
            .total_cmp(&dir.main(c).0)
            .then(dir.cross(a).0.total_cmp(&dir.cross(c).0))
    });
    order
}

fn no_overlap(bounds: &[[f64; 4]], order: &[usize], dir: Dir, tol: f64) -> bool {
    order.windows(2).all(|w| {
        let (s0, l0) = dir.main(bounds[w[0]]);
        let (s1, _) = dir.main(bounds[w[1]]);
        s1 >= s0 + l0 - tol
    })
}

pub(crate) fn direction(bounds: &[[f64; 4]], tol: f64) -> Option<(Dir, Vec<usize>)> {
    for dir in [Dir::Column, Dir::Row] {
        let order = sorted_order(bounds, dir);
        if no_overlap(bounds, &order, dir, tol) {
            return Some((dir, order));
        }
    }
    None
}

fn padding_value(pads: [f64; 4]) -> Option<Padding> {
    if pads.iter().all(|p| *p == 0.0) {
        None
    } else if pads.iter().all(|p| *p == pads[0]) {
        Some(Padding::All(Dim::Px(pads[0])))
    } else {
        Some(Padding::Sides([
            Dim::Px(pads[0]),
            Dim::Px(pads[1]),
            Dim::Px(pads[2]),
            Dim::Px(pads[3]),
        ]))
    }
}

fn mode_of(values: &[f64]) -> f64 {
    let mut best = values[0];
    let mut best_count = 0;
    for &v in values {
        let count = values.iter().filter(|x| **x == v).count();
        if count > best_count || (count == best_count && v < best) {
            best = v;
            best_count = count;
        }
    }
    best
}

fn infer(node: &CleanNode, tol: &Tolerances, own: Option<&Size>) -> InferredContainer {
    let t = tol.position;
    let bounds: Vec<[f64; 4]> = node.children.iter().map(b).collect();
    let Some((dir, order)) = direction(&bounds, t) else {
        return absolute(node, "overlapping children");
    };
    let n = node.children.len();
    let parent = b(node);
    let overflow = overflows(node, t);
    let captured = node.element.style.padding;
    let (main_start, main_len) = dir.main(parent);
    let first_start = dir.main(bounds[order[0]]).0;
    let first_offset = first_start - main_start;
    let last_end = bounds
        .iter()
        .map(|r| {
            let (start, len) = dir.main(*r);
            start + len
        })
        .fold(f64::MIN, f64::max);
    let scrolls = first_offset < -t || last_end > main_start + main_len + t;
    let (m_lead, m_trail, c_start, c_end) = match captured {
        Some(p) => {
            let (trail, cs, ce) = match dir {
                Dir::Column => (p[2], p[3], p[1]),
                Dir::Row => (p[1], p[0], p[2]),
            };
            let lead = if scrolls {
                match dir {
                    Dir::Column => p[0],
                    Dir::Row => p[3],
                }
            } else {
                first_offset
            };
            (
                lead.max(0.0).round(),
                trail.max(0.0).round(),
                cs.max(0.0).round(),
                ce.max(0.0).round(),
            )
        }
        None => {
            let p = bbox_pads(node);
            match dir {
                Dir::Column => (p[0], p[2], p[3], p[1]),
                Dir::Row => (p[3], p[1], p[0], p[2]),
            }
        }
    };
    let pads = match dir {
        Dir::Column => [m_lead, c_end, m_trail, c_start],
        Dir::Row => [c_start, m_trail, c_end, m_lead],
    };
    let mut confidence = Confidence::High;
    let mut note: Option<String> = None;

    let mut gap = 0.0;
    let mut spacers: Vec<Spacer> = Vec::new();
    if n >= 2 {
        let gaps: Vec<f64> = order
            .windows(2)
            .map(|w| {
                let (s0, l0) = dir.main(bounds[w[0]]);
                let (s1, _) = dir.main(bounds[w[1]]);
                (s1 - s0 - l0).max(0.0)
            })
            .collect();
        let min = gaps.iter().copied().fold(f64::MAX, f64::min);
        let max = gaps.iter().copied().fold(f64::MIN, f64::max);
        if max - min <= t {
            gap = (gaps.iter().sum::<f64>() / gaps.len() as f64).round();
        } else {
            let rounded: Vec<f64> = gaps.iter().map(|g| g.round()).collect();
            let common = mode_of(&rounded);
            let smallest = rounded.iter().copied().fold(f64::MAX, f64::min);
            gap = if smallest < common - t {
                smallest
            } else {
                common
            };
            if gaps
                .iter()
                .any(|g| *g - gap > t && (*g - 2.0 * gap).round() < 1.0)
            {
                gap = 0.0;
            }
            let mut found: Vec<(usize, f64)> = Vec::new();
            for (i, g) in gaps.iter().enumerate() {
                if g - gap > t {
                    let size = (g - 2.0 * gap).round();
                    if size >= 1.0 {
                        found.push((i, size));
                    } else {
                        confidence = Confidence::Low;
                        note = Some("irregular spacing".to_string());
                    }
                }
            }
            let content_end = main_start + main_len - m_trail;
            let (last_start, last_len) = dir.main(bounds[order[n - 1]]);
            let fill = found.len() == 1
                && found[0].0 == n - 2
                && !overflow
                && (last_start + last_len - content_end).abs() <= t;
            for (i, size) in found {
                let main = if fill {
                    SizeValue::Fill
                } else {
                    SizeValue::Px(size)
                };
                let (w, h) = match dir {
                    Dir::Column => (SizeValue::Fill, main),
                    Dir::Row => (main, SizeValue::Fill),
                };
                spacers.push(Spacer {
                    before: order[i + 1],
                    size: Size {
                        w: Some(w),
                        h: Some(h),
                        ..Size::default()
                    },
                });
            }
        }
    }
    let fill_spacer = spacers.iter().any(|s| match dir {
        Dir::Column => s.size.h == Some(SizeValue::Fill),
        Dir::Row => s.size.w == Some(SizeValue::Fill),
    });

    let (cp, cl) = dir.cross(parent);
    let cs = cp + c_start;
    let cl_inner = cl - c_start - c_end;
    let ce = cs + cl_inner;
    let cc = cs + cl_inner / 2.0;
    let spans: Vec<(f64, f64)> = bounds.iter().map(|r| dir.cross(*r)).collect();
    let full: Vec<bool> = spans
        .iter()
        .map(|(_, w)| (w - cl_inner).abs() <= t)
        .collect();
    let fill_ok = captured.is_some() || (c_start - c_end).abs() <= t;
    let align = if full.iter().all(|f| *f) && fill_ok {
        Align::Stretch
    } else if spans.iter().all(|(s, _)| (s - cs).abs() <= t) {
        Align::Start
    } else if spans.iter().all(|(s, w)| (s + w - ce).abs() <= t) {
        Align::End
    } else if spans.iter().all(|(s, w)| (s + w / 2.0 - cc).abs() <= t) {
        Align::Center
    } else {
        confidence = Confidence::Low;
        note = Some("mixed alignment".to_string());
        Align::Start
    };

    let main_content_end = main_start + main_len - m_trail;
    let last = order[n - 1];
    let hugs_own = |value: &Option<SizeValue>| matches!(value, Some(SizeValue::Hug));
    let (own_main_hug, own_cross_hug) = match (own, dir) {
        (Some(s), Dir::Row) => (hugs_own(&s.w), hugs_own(&s.h)),
        (Some(s), Dir::Column) => (hugs_own(&s.h), hugs_own(&s.w)),
        (None, _) => (false, false),
    };
    let cross_support = node
        .children
        .iter()
        .enumerate()
        .any(|(j, c)| full[j] && is_text_leaf(c));
    let max_other = order
        .iter()
        .filter(|&&i| i != last)
        .map(|&i| dir.main(bounds[i]).1)
        .fold(0.0, f64::max);

    let child_sizes: Vec<Size> = if overflow {
        node.children.iter().map(fixed_size).collect()
    } else {
        node.children
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let (ms, ml) = dir.main(bounds[i]);
                let (_, cw) = dir.cross(bounds[i]);
                let text = is_text_leaf(c);
                let main = if text {
                    SizeValue::Hug
                } else if captured.is_some()
                    && !own_main_hug
                    && n >= 2
                    && !fill_spacer
                    && i == last
                    && !c.children.is_empty()
                    && ml > max_other
                    && (ms + ml - main_content_end).abs() <= t
                {
                    SizeValue::Fill
                } else if hugs(c, dir, true, t) {
                    SizeValue::Hug
                } else {
                    SizeValue::Px(ml)
                };
                let cross = if full[i] && fill_ok && (!own_cross_hug || text || cross_support) {
                    SizeValue::Fill
                } else if text || hugs(c, dir, false, t) {
                    SizeValue::Hug
                } else {
                    SizeValue::Px(cw)
                };
                let (w, h) = match dir {
                    Dir::Column => (cross, main),
                    Dir::Row => (main, cross),
                };
                Size {
                    w: Some(w),
                    h: Some(h),
                    ..Size::default()
                }
            })
            .collect()
    };

    let styled_gap = node.element.style.gap.unwrap_or(0.0);
    let spread = dir == Dir::Row
        && n >= 2
        && captured.is_some()
        && !overflow
        && !scrolls
        && !own_main_hug
        && spacers.is_empty()
        && gap - styled_gap >= LEFTOVER_GAP
        && (last_end - main_content_end).abs() <= t
        && child_sizes
            .iter()
            .all(|size| size.w != Some(SizeValue::Fill));
    if spread {
        gap = styled_gap;
    }

    if node.element.text.is_some() {
        confidence = Confidence::Low;
        note = Some("text with children".to_string());
    }
    if overflow {
        confidence = Confidence::Low;
        note = Some("overflowing children".to_string());
    }

    let scroll = scrolls.then(|| {
        let offset = (main_start + m_lead - first_start).round().max(0.0);
        match dir {
            Dir::Column => Scroll {
                axis: ScrollAxis::Y,
                x: 0.0,
                y: offset,
            },
            Dir::Row => Scroll {
                axis: ScrollAxis::X,
                x: offset,
                y: 0.0,
            },
        }
    });

    InferredContainer {
        path: node.path.clone(),
        layout: Layout {
            mode: match dir {
                Dir::Column => LayoutMode::Column,
                Dir::Row => LayoutMode::Row,
            },
            gap: if n >= 2 { Some(Dim::Px(gap)) } else { None },
            padding: padding_value(pads),
            align: Some(align),
            justify: spread.then_some(Justify::SpaceBetween),
            columns: None,
            rows: None,
        },
        order,
        child_sizes,
        spacers,
        scroll,
        confidence,
        note,
    }
}
