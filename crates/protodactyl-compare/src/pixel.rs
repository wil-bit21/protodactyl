use std::collections::{BTreeMap, BTreeSet, HashMap};

use protodactyl_model::{NodeKind, Tolerances};
use protodactyl_render::Image;
use serde_json::json;

use crate::matching::Matching;
use crate::measure::{Finding, FindingKind, Severity, num};
use crate::normalize::{NormNode, Normalized};

pub const PIXELMATCH_THRESHOLD: f64 = 0.1;
pub const TEXT_WEIGHT: f64 = 0.25;
pub const MIN_CHANGED_DEVICE_PIXELS: usize = 12;
pub const REFERENCE_DENSITY: f64 = 2.625;

const MAX_YIQ_DELTA: f64 = 35215.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PixelDiff {
    pub mask: Vec<bool>,
    pub count: usize,
    pub width: usize,
    pub height: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RegionScore {
    pub node: String,
    pub text: bool,
    pub box_pixels: usize,
    pub changed: usize,
    pub non_text_changed: usize,
    pub ratio: f64,
    pub score: f64,
    pub flagged: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct VisualOutcome {
    pub diff: Option<PixelDiff>,
    pub findings: Vec<Finding>,
    pub notes: Vec<String>,
    pub scores: Vec<RegionScore>,
}

fn pixel_at(image: &Image, index: usize) -> [u8; 4] {
    let i = index * 4;
    [
        image.rgba[i],
        image.rgba[i + 1],
        image.rgba[i + 2],
        image.rgba[i + 3],
    ]
}

fn blend(channel: u8, alpha: f64) -> f64 {
    255.0 + (f64::from(channel) - 255.0) * alpha
}

fn rgb2y(r: f64, g: f64, b: f64) -> f64 {
    r * 0.298_895_31 + g * 0.586_622_47 + b * 0.114_482_23
}

fn rgb2i(r: f64, g: f64, b: f64) -> f64 {
    r * 0.595_977_99 - g * 0.274_176_10 - b * 0.321_801_89
}

fn rgb2q(r: f64, g: f64, b: f64) -> f64 {
    r * 0.211_470_17 - g * 0.522_617_11 + b * 0.311_146_94
}

fn flattened(p: [u8; 4]) -> (f64, f64, f64) {
    if p[3] == 255 {
        (f64::from(p[0]), f64::from(p[1]), f64::from(p[2]))
    } else {
        let alpha = f64::from(p[3]) / 255.0;
        (blend(p[0], alpha), blend(p[1], alpha), blend(p[2], alpha))
    }
}

fn color_delta(a: [u8; 4], b: [u8; 4], y_only: bool) -> f64 {
    if a == b {
        return 0.0;
    }
    let (r1, g1, b1) = flattened(a);
    let (r2, g2, b2) = flattened(b);
    let y = rgb2y(r1, g1, b1) - rgb2y(r2, g2, b2);
    if y_only {
        return y;
    }
    let i = rgb2i(r1, g1, b1) - rgb2i(r2, g2, b2);
    let q = rgb2q(r1, g1, b1) - rgb2q(r2, g2, b2);
    let delta = 0.5053 * y * y + 0.299 * i * i + 0.1957 * q * q;
    if y > 0.0 { -delta } else { delta }
}

fn has_many_siblings(image: &Image, x: usize, y: usize, width: usize, height: usize) -> bool {
    let x0 = x.saturating_sub(1);
    let y0 = y.saturating_sub(1);
    let x2 = (x + 1).min(width - 1);
    let y2 = (y + 1).min(height - 1);
    let mut zeroes = usize::from(x == x0 || x == x2 || y == y0 || y == y2);
    let centre = pixel_at(image, y * width + x);
    for ny in y0..=y2 {
        for nx in x0..=x2 {
            if nx == x && ny == y {
                continue;
            }
            if pixel_at(image, ny * width + nx) == centre {
                zeroes += 1;
            }
            if zeroes > 2 {
                return true;
            }
        }
    }
    false
}

fn antialiased(a: &Image, b: &Image, x: usize, y: usize, width: usize, height: usize) -> bool {
    let x0 = x.saturating_sub(1);
    let y0 = y.saturating_sub(1);
    let x2 = (x + 1).min(width - 1);
    let y2 = (y + 1).min(height - 1);
    let centre = pixel_at(a, y * width + x);
    let mut zeroes = usize::from(x == x0 || x == x2 || y == y0 || y == y2);
    let mut min = 0.0;
    let mut max = 0.0;
    let mut min_at = (0, 0);
    let mut max_at = (0, 0);
    for ny in y0..=y2 {
        for nx in x0..=x2 {
            if nx == x && ny == y {
                continue;
            }
            let delta = color_delta(centre, pixel_at(a, ny * width + nx), true);
            if delta == 0.0 {
                zeroes += 1;
                if zeroes > 2 {
                    return false;
                }
            } else if delta < min {
                min = delta;
                min_at = (nx, ny);
            } else if delta > max {
                max = delta;
                max_at = (nx, ny);
            }
        }
    }
    if min == 0.0 || max == 0.0 {
        return false;
    }
    (has_many_siblings(a, min_at.0, min_at.1, width, height)
        && has_many_siblings(b, min_at.0, min_at.1, width, height))
        || (has_many_siblings(a, max_at.0, max_at.1, width, height)
            && has_many_siblings(b, max_at.0, max_at.1, width, height))
}

pub fn pixel_diff(a: &Image, b: &Image, threshold: f64) -> Option<PixelDiff> {
    if a.width != b.width || a.height != b.height {
        return None;
    }
    let width = a.width as usize;
    let height = a.height as usize;
    let max_delta = MAX_YIQ_DELTA * threshold * threshold;
    let mut mask = vec![false; width * height];
    let mut count = 0;
    for y in 0..height {
        for x in 0..width {
            let index = y * width + x;
            let delta = color_delta(pixel_at(a, index), pixel_at(b, index), false);
            if delta.abs() > max_delta
                && !antialiased(a, b, x, y, width, height)
                && !antialiased(b, a, x, y, width, height)
            {
                mask[index] = true;
                count += 1;
            }
        }
    }
    Some(PixelDiff {
        mask,
        count,
        width,
        height,
    })
}

#[derive(Clone, Copy)]
struct DeviceBox {
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
}

impl DeviceBox {
    fn new(bounds: &[f64; 4], density: f64, width: usize, height: usize) -> DeviceBox {
        let clamp = |v: f64, max: usize| (v.max(0.0) as usize).min(max);
        let x0 = clamp((bounds[0] * density + 1e-6).floor(), width);
        let y0 = clamp((bounds[1] * density + 1e-6).floor(), height);
        DeviceBox {
            x0,
            y0,
            x1: clamp(((bounds[0] + bounds[2]) * density - 1e-6).ceil(), width).max(x0),
            y1: clamp(((bounds[1] + bounds[3]) * density - 1e-6).ceil(), height).max(y0),
        }
    }

    fn area(&self) -> usize {
        self.x1.saturating_sub(self.x0) * self.y1.saturating_sub(self.y0)
    }
}

fn background(image: &Image, b: DeviceBox) -> [u8; 4] {
    let mut counts: HashMap<[u8; 4], usize> = HashMap::new();
    for y in b.y0..b.y1 {
        for x in b.x0..b.x1 {
            *counts
                .entry(pixel_at(image, y * image.width as usize + x))
                .or_default() += 1;
        }
    }
    counts
        .into_iter()
        .max_by(|l, r| l.1.cmp(&r.1).then(r.0.cmp(&l.0)))
        .map(|(color, _)| color)
        .unwrap_or([255, 255, 255, 255])
}

pub fn min_changed_pixels(density: f64) -> usize {
    let logical = MIN_CHANGED_DEVICE_PIXELS as f64 / (REFERENCE_DENSITY * REFERENCE_DENSITY);
    (logical * density * density - 1e-9).ceil().max(1.0) as usize
}

fn is_text(node: &NormNode) -> bool {
    node.kind == NodeKind::Text || node.text.is_some()
}

fn ancestors_have(nodes: &[NormNode], index: usize, set: &BTreeSet<&str>) -> bool {
    let mut current = Some(index);
    while let Some(i) = current {
        if set.contains(nodes[i].id.as_str()) {
            return true;
        }
        current = nodes[i].parent;
    }
    false
}

fn is_ancestor(nodes: &[NormNode], ancestor: usize, of: usize) -> bool {
    let mut current = nodes[of].parent;
    while let Some(i) = current {
        if i == ancestor {
            return true;
        }
        current = nodes[i].parent;
    }
    false
}

fn skip(note: String) -> VisualOutcome {
    VisualOutcome {
        notes: vec![note],
        ..VisualOutcome::default()
    }
}

pub fn measure_visual(
    normalized: &Normalized,
    matching: &Matching,
    mockup: &Image,
    capture: Option<&Image>,
    existing: &[Finding],
    tolerances: &Tolerances,
) -> VisualOutcome {
    if normalized.structural {
        return VisualOutcome::default();
    }
    let Some(capture) = capture else {
        return skip("no capture image was provided, so the pixel diff was skipped".to_string());
    };
    if let Some((w, h)) = normalized.viewport_mismatch {
        return skip(format!(
            "capture viewport {w}x{h} differs from the device, so the pixel diff was skipped"
        ));
    }
    let Some(mut diff) = pixel_diff(mockup, capture, PIXELMATCH_THRESHOLD) else {
        return skip(format!(
            "capture image size {}x{} differs from the mockup {}x{}, so the pixel diff was skipped",
            capture.width, capture.height, mockup.width, mockup.height
        ));
    };
    let width = diff.width;
    let height = diff.height;
    let density = normalized.density;

    for region in &normalized.ignored_regions {
        let b = DeviceBox::new(region, density, width, height);
        for y in b.y0..b.y1 {
            for x in b.x0..b.x1 {
                if diff.mask[y * width + x] {
                    diff.mask[y * width + x] = false;
                    diff.count -= 1;
                }
            }
        }
    }

    let mut text_mask = vec![false; width * height];
    for node in normalized.nodes.iter().filter(|n| is_text(n)) {
        let b = DeviceBox::new(&node.bounds, density, width, height);
        for y in b.y0..b.y1 {
            text_mask[y * width + b.x0..y * width + b.x1].fill(true);
        }
    }
    let stride = width + 1;
    let mut prefix = vec![0u32; stride * (height + 1)];
    for y in 0..height {
        let mut row = 0u32;
        for x in 0..width {
            let i = y * width + x;
            row += u32::from(diff.mask[i] && !text_mask[i]);
            prefix[(y + 1) * stride + x + 1] = prefix[y * stride + x + 1] + row;
        }
    }
    let outside_text = |b: DeviceBox| -> usize {
        (prefix[b.y1 * stride + b.x1] + prefix[b.y0 * stride + b.x0]
            - prefix[b.y0 * stride + b.x1]
            - prefix[b.y1 * stride + b.x0]) as usize
    };
    let gate = min_changed_pixels(density);
    let ink_limit = MAX_YIQ_DELTA * PIXELMATCH_THRESHOLD * PIXELMATCH_THRESHOLD / 4.0;
    let threshold = tolerances.pixel_threshold;

    let index_of: BTreeMap<&str, usize> = normalized
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.id.as_str(), i))
        .collect();
    let structural: BTreeSet<&str> = existing
        .iter()
        .filter(|f| f.kind != FindingKind::Visual)
        .filter_map(|f| f.node.as_deref())
        .collect();

    let mut scored: Vec<(usize, RegionScore)> = Vec::new();
    for pair in &matching.pairs {
        let Some(&index) = index_of.get(pair.node.as_str()) else {
            continue;
        };
        let node = &normalized.nodes[index];
        if node.offscreen {
            continue;
        }
        let b = DeviceBox::new(&node.bounds, density, width, height);
        let area = b.area();
        if area == 0 {
            continue;
        }
        let text = is_text(node);
        let mut changed = 0;
        let mut non_text = 0;
        if text {
            let bg_a = background(mockup, b);
            let bg_b = background(capture, b);
            for y in b.y0..b.y1 {
                for x in b.x0..b.x1 {
                    let i = y * width + x;
                    if !diff.mask[i] {
                        continue;
                    }
                    changed += 1;
                    if color_delta(pixel_at(mockup, i), bg_a, false).abs() <= ink_limit
                        && color_delta(pixel_at(capture, i), bg_b, false).abs() <= ink_limit
                    {
                        non_text += 1;
                    }
                }
            }
        } else {
            changed = outside_text(b);
            non_text = changed;
        }
        let ratio = changed as f64 / area as f64;
        let weight = if text { TEXT_WEIGHT } else { 1.0 };
        let score = ratio * weight;
        let flagged = score > threshold
            && non_text >= gate
            && !ancestors_have(&normalized.nodes, index, &structural);
        scored.push((
            index,
            RegionScore {
                node: node.id.clone(),
                text,
                box_pixels: area,
                changed,
                non_text_changed: non_text,
                ratio,
                score,
                flagged,
            },
        ));
    }

    let flagged_indexes: Vec<usize> = scored
        .iter()
        .filter(|(_, s)| s.flagged)
        .map(|(i, _)| *i)
        .collect();
    for (index, score) in scored.iter_mut() {
        if score.flagged
            && flagged_indexes
                .iter()
                .any(|other| is_ancestor(&normalized.nodes, *index, *other))
        {
            score.flagged = false;
        }
    }
    scored.sort_by_key(|(i, _)| *i);

    let mut findings = Vec::new();
    for (_, score) in scored.iter().filter(|(_, s)| s.flagged) {
        let shadow_token = normalized
            .nodes
            .iter()
            .find(|node| node.id == score.node)
            .and_then(|node| {
                node.tokens
                    .iter()
                    .filter(|(key, _)| key.starts_with("effects[") && key.ends_with(']'))
                    .min_by_key(|(key, _)| {
                        key["effects[".len()..key.len() - 1]
                            .parse::<usize>()
                            .unwrap_or(usize::MAX)
                    })
                    .map(|(_, path)| path.clone())
            });
        let shadow_hint = shadow_token
            .as_ref()
            .map(|path| format!(" (its shadow comes from the token `{path}`)"))
            .unwrap_or_default();
        findings.push(Finding {
            severity: Severity::Warn,
            kind: FindingKind::Visual,
            node: Some(score.node.clone()),
            expected: json!({"score": 0}),
            actual: json!({
                "score": num(score.score),
                "changedPixels": score.changed,
                "boxPixels": score.box_pixels,
            }),
            delta: None,
            token_expected: shadow_token,
            token_actual: None,
            hint: format!(
                "`{}` differs from the mockup in {}% of its area with no geometry, text or style finding to explain it; compare fills, borders, shadows and images{shadow_hint}",
                score.node,
                (score.ratio * 100.0).round()
            ),
            element_index: None,
            slot: None,
            explained: [false; 2],
        });
    }

    VisualOutcome {
        diff: Some(diff),
        findings,
        notes: Vec::new(),
        scores: scored.into_iter().map(|(_, s)| s).collect(),
    }
}
