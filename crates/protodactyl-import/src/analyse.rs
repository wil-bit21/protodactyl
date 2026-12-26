use std::collections::BTreeMap;

use protodactyl_model::{Capture, Color, ColorValue, Dim, Padding, SizeValue, Tolerances};
use protodactyl_render::Image;

use crate::assets::croppable;
use crate::clean::{CleanNode, CleanTree, clean};
use crate::fit::{
    FitEnv, FitLog, GaveUp, TEXT_EPS, fit_sizes, one_line_control, text_heights, text_widths,
};
use crate::layout::{Confidence, InferredContainer, infer_layout};
use crate::styles::{NodeStyle, node_style};

pub const FONT_NOTE: &str = "low confidence: font not available";

#[derive(Debug, Clone)]
pub struct AnalyseCtx {
    pub tolerances: Tolerances,
    pub known_families: Vec<String>,
    pub device: String,
    pub density: f64,
}

#[derive(Debug, Clone)]
pub struct Analysis {
    pub tree: CleanTree,
    pub containers: Vec<InferredContainer>,
    pub styles: BTreeMap<Vec<usize>, NodeStyle>,
    pub viewport: [f64; 2],
    pub density: f64,
    pub fit: FitLog,
}

pub fn analyse(capture: &Capture, image: Option<&Image>, ctx: &AnalyseCtx) -> Analysis {
    analyse_with(capture, image, ctx, &FitEnv::none())
}

pub fn analyse_with(
    capture: &Capture,
    image: Option<&Image>,
    ctx: &AnalyseCtx,
    env: &FitEnv,
) -> Analysis {
    let mut analysis = analyse_inferred(capture, image, ctx, env);
    fit_sizes(&mut analysis, ctx, env);
    analysis
}

pub fn analyse_inferred(
    capture: &Capture,
    image: Option<&Image>,
    ctx: &AnalyseCtx,
    env: &FitEnv,
) -> Analysis {
    let mut tree = clean(capture, &ctx.tolerances);
    if let Some(image) = image {
        prune_cropped(&mut tree.root, image, ctx.density);
    }
    let containers = infer_layout(&tree, &ctx.tolerances);
    let mut styles = BTreeMap::new();
    collect(&tree.root, image, ctx.density, false, None, &mut styles);
    let mut analysis = Analysis {
        tree,
        containers,
        styles,
        viewport: [capture.viewport.width, capture.viewport.height],
        density: ctx.density,
        fit: FitLog::default(),
    };
    size_text(&mut analysis, ctx, env);
    analysis
}

fn prune_cropped(node: &mut CleanNode, image: &Image, density: f64) {
    if croppable(node, Some(image), density).is_some() {
        node.children.clear();
        return;
    }
    for child in &mut node.children {
        prune_cropped(child, image, density);
    }
}

fn collect(
    node: &CleanNode,
    image: Option<&Image>,
    density: f64,
    parent_interactive: bool,
    backdrop: Option<Color>,
    out: &mut BTreeMap<Vec<usize>, NodeStyle>,
) {
    let text_boxes: Vec<[f64; 4]> = node
        .children
        .iter()
        .filter(|c| c.element.text.is_some())
        .filter_map(|c| c.element.bounds)
        .collect();
    let style = node_style(
        &node.element,
        image,
        density,
        &text_boxes,
        parent_interactive,
        backdrop,
    );
    let interactive = style.in_interactive;
    let next_backdrop = match &style.fill {
        Some(ColorValue::Hex(c)) => Some(*c),
        _ => backdrop,
    };
    out.insert(node.path.clone(), style);
    for child in &node.children {
        collect(child, image, density, interactive, next_backdrop, out);
    }
}

pub(crate) fn node_at<'a>(tree: &'a CleanTree, path: &[usize]) -> Option<&'a CleanNode> {
    let mut node = &tree.root;
    for i in path {
        node = node.children.get(*i)?;
    }
    Some(node)
}

const GENERIC_FAMILIES: [&str; 7] = [
    "serif",
    "sans-serif",
    "system-ui",
    "ui-sans-serif",
    "monospace",
    "-apple-system",
    "blinkmacsystemfont",
];

pub fn family_known(family: Option<&str>, known: &[String]) -> bool {
    let Some(raw) = family else {
        return false;
    };
    for entry in raw.split(',') {
        let name = entry.trim().trim_matches(|c| c == '"' || c == '\'').trim();
        if known.iter().any(|k| k.eq_ignore_ascii_case(name)) {
            return true;
        }
        if GENERIC_FAMILIES
            .iter()
            .any(|g| g.eq_ignore_ascii_case(name))
        {
            return false;
        }
    }
    false
}

fn horizontal_padding(container: &InferredContainer) -> f64 {
    let px = |d: &Dim| match d {
        Dim::Px(v) => *v,
        Dim::Token(_) => 0.0,
    };
    match &container.layout.padding {
        None => 0.0,
        Some(Padding::All(d)) => 2.0 * px(d),
        Some(Padding::Sides(s)) => px(&s[1]) + px(&s[3]),
    }
}

pub(crate) fn paints_box(styles: &BTreeMap<Vec<usize>, NodeStyle>, path: &[usize]) -> bool {
    let visible = |c: &ColorValue| !matches!(c, ColorValue::Hex(hex) if hex.a == 0);
    styles.get(path).is_some_and(|s| {
        s.fill.as_ref().is_some_and(visible)
            || s.stroke
                .as_ref()
                .is_some_and(|k| k.width > 0.0 && visible(&k.color))
            || !s.effects.is_empty()
            || s.shadow_unknown
    })
}

fn size_text(analysis: &mut Analysis, ctx: &AnalyseCtx, env: &FitEnv) {
    let tol = ctx.tolerances.position;
    let mut hugging: Vec<(usize, usize, f64, Vec<usize>)> = Vec::new();
    let mut growing: Vec<(usize, usize, [f64; 4], Vec<usize>)> = Vec::new();
    let tree = &analysis.tree;
    for (at, container) in analysis.containers.iter_mut().enumerate() {
        let Some(parent) = node_at(tree, &container.path) else {
            continue;
        };
        for (i, (child, size)) in parent
            .children
            .iter()
            .zip(&mut container.child_sizes)
            .enumerate()
        {
            if child.element.text.is_none()
                || !child.children.is_empty()
                || family_known(
                    child.element.style.font_family.as_deref(),
                    &ctx.known_families,
                )
            {
                continue;
            }
            let Some(cb) = child.element.bounds else {
                continue;
            };
            if one_line_control(&analysis.styles, child) {
                size.h = Some(SizeValue::Px(cb[3]));
            } else if paints_box(&analysis.styles, &child.path) {
                size.h = Some(SizeValue::Hug);
                growing.push((at, i, cb, child.path.clone()));
            } else if matches!(size.h, Some(SizeValue::Px(_))) {
                size.h = Some(SizeValue::Hug);
            }
        }
        if container.layout.mode == protodactyl_model::LayoutMode::None {
            continue;
        }
        let Some(pb) = parent.element.bounds else {
            continue;
        };
        let content = pb[2] - horizontal_padding(container);
        let mut unknown = false;
        for (i, child) in parent.children.iter().enumerate() {
            if child.element.text.is_none() || !child.children.is_empty() {
                continue;
            }
            let Some(cb) = child.element.bounds else {
                continue;
            };
            let Some(size) = container.child_sizes.get_mut(i) else {
                continue;
            };
            let known = family_known(
                child.element.style.font_family.as_deref(),
                &ctx.known_families,
            );
            if (cb[2] - content).abs() <= tol {
                size.w = Some(SizeValue::Fill);
            } else if known && cb[2] < content {
                size.w = Some(SizeValue::Hug);
                hugging.push((at, i, cb[2], child.path.clone()));
            } else if !known {
                size.w = Some(SizeValue::Px(cb[2]));
                unknown = true;
            }
        }
        if unknown {
            container.confidence = Confidence::Low;
            container.note = Some(match container.note.take() {
                Some(existing) if existing != FONT_NOTE => format!("{existing}; {FONT_NOTE}"),
                _ => FONT_NOTE.to_string(),
            });
        }
    }
    let boxes: Vec<(Vec<usize>, f64)> = growing.iter().map(|g| (g.3.clone(), g.2[2])).collect();
    let heights = text_heights(analysis, &boxes, env).unwrap_or_default();
    for (at, i, captured, path) in growing {
        if heights.get(&path).is_some_and(|h| *h <= captured[3]) {
            analysis.containers[at].child_sizes[i].min_h = Some(Dim::Px(captured[3]));
        }
    }
    let paths: Vec<Vec<usize>> = hugging.iter().map(|h| h.3.clone()).collect();
    let measured = text_widths(analysis, &paths, env).unwrap_or_else(|e| {
        analysis.fit.gave_up.push(GaveUp {
            path: None,
            reason: format!(
                "text widths were not measured, so {} texts were taken as hugging: {e}",
                paths.len()
            ),
        });
        BTreeMap::new()
    });
    for (at, i, captured, path) in hugging {
        if let Some(width) = measured.get(&path)
            && (width - captured).abs() > TEXT_EPS
        {
            analysis.containers[at].child_sizes[i].w = Some(SizeValue::Px(captured));
            analysis.fit.text_fixed.insert(path);
        }
    }
}
