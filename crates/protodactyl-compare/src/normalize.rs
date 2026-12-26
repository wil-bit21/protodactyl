use std::collections::{BTreeMap, BTreeSet, HashMap};

use protodactyl_layout::LayoutBox;
use protodactyl_model::{
    Align, Capture, CaptureSource, CapturedStyle, Color, CompareOpts, DeviceProfile, Element,
    ErrorCode, LayoutMode, NodeKind, Project, ProtodactylError, ResolvedLayout, ResolvedNode,
    ResolvedPaint, ResolvedTypography, Result, Role, Scroll, SizeSpec, StyleSource, SystemUi,
    builtin_devices,
};

use crate::CompareInput;

#[derive(Debug, Clone, PartialEq)]
pub struct NormNode {
    pub id: String,
    pub kind: NodeKind,
    pub role: Option<Role>,
    pub text: Option<String>,
    pub bounds: [f64; 4],
    pub parent: Option<usize>,
    pub depth: usize,
    pub tagged: bool,
    pub offscreen: bool,
    pub scroll: Option<Scroll>,
    pub compare: Option<CompareOpts>,
    pub layout: Option<ResolvedLayout>,
    pub fill: [bool; 2],
    pub hug: [bool; 2],
    pub paint: Option<Color>,
    pub radius: [f64; 4],
    pub opacity: f64,
    pub typography: Option<ResolvedTypography>,
    pub tokens: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NormElement {
    pub id: Option<String>,
    pub native_type: String,
    pub role: String,
    pub bounds: Option<[f64; 4]>,
    pub text: Option<String>,
    pub style: CapturedStyle,
    pub style_source: StyleSource,
    pub fill_sampled: bool,
    pub window: u32,
    pub parent: Option<usize>,
    pub depth: usize,
    pub has_children: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Normalized {
    pub nodes: Vec<NormNode>,
    pub elements: Vec<NormElement>,
    pub density: f64,
    pub viewport_mismatch: Option<(f64, f64)>,
    pub ignored_regions: Vec<[f64; 4]>,
    pub device_capture: Option<String>,
    pub device_match: Option<String>,
    pub hidden: Vec<String>,
    pub hidden_tops: Vec<String>,
    pub structural: bool,
    pub notes: Vec<String>,
}

pub(crate) fn collapse(text: &str) -> Option<String> {
    let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if joined.is_empty() {
        None
    } else {
        Some(joined)
    }
}

#[derive(Default)]
struct Hidden {
    all: Vec<String>,
    tops: Vec<String>,
}

fn strip_prefix(id: &str, prefix: &str) -> String {
    if prefix.is_empty() {
        id.to_string()
    } else {
        id.strip_prefix(prefix).unwrap_or(id).to_string()
    }
}

fn collect_hidden(
    element: &Element,
    prefix: &str,
    known: &BTreeSet<&str>,
    covered: bool,
    hidden: &mut Hidden,
) {
    let id = element
        .id
        .as_deref()
        .map(|id| strip_prefix(id, prefix))
        .filter(|id| known.contains(id.as_str()));
    let covers = covered || id.is_some();
    if let Some(id) = id {
        if !covered {
            hidden.tops.push(id.clone());
        }
        hidden.all.push(id);
    }
    for child in &element.children {
        collect_hidden(child, prefix, known, covers, hidden);
    }
}

struct RawElement<'a> {
    element: &'a Element,
    id: Option<String>,
    parent: Option<usize>,
    depth: usize,
    window: u32,
    has_children: bool,
}

fn flatten_raw<'a>(
    element: &'a Element,
    parent: Option<usize>,
    depth: usize,
    prefix: &str,
    known: &BTreeSet<&str>,
    out: &mut Vec<RawElement<'a>>,
    hidden: &mut Hidden,
) {
    let inherited = parent.map_or(0, |p| out[p].window);
    let window = element.window.unwrap_or(inherited);
    let id = element.id.as_deref().map(|id| strip_prefix(id, prefix));
    if !element.visible {
        collect_hidden(element, prefix, known, false, hidden);
        return;
    }
    let index = out.len();
    out.push(RawElement {
        element,
        id,
        parent,
        depth,
        window,
        has_children: element.children.iter().any(|c| c.visible),
    });
    for child in &element.children {
        flatten_raw(child, Some(index), depth + 1, prefix, known, out, hidden);
    }
}

fn covers(bounds: Option<[f64; 4]>, capture: &Capture, tolerance: f64) -> bool {
    let viewport = &capture.viewport;
    bounds.is_some_and(|b| {
        b[0].abs() <= tolerance
            && b[1].abs() <= tolerance
            && (b[2] - viewport.width).abs() <= tolerance
            && (b[3] - viewport.height).abs() <= tolerance
    })
}

fn covering_roots(capture: &Capture, tolerance: f64) -> usize {
    capture
        .elements
        .iter()
        .filter(|element| element.visible && covers(element.bounds, capture, tolerance))
        .count()
}

fn viewport_root(capture: &Capture, id: &str) -> Element {
    Element {
        id: Some(id.to_string()),
        native_type: "viewport".to_string(),
        role: "none".to_string(),
        bounds: Some([0.0, 0.0, capture.viewport.width, capture.viewport.height]),
        text: None,
        style: CapturedStyle::default(),
        style_source: StyleSource::None,
        visible: true,
        window: None,
        children: capture.elements.clone(),
    }
}

struct NodeWalk<'a> {
    boxes: HashMap<&'a str, &'a LayoutBox>,
    tagged: BTreeSet<&'a str>,
    nodes: Vec<NormNode>,
    ignored_ids: BTreeSet<String>,
    ignored_boxes: Vec<[f64; 4]>,
    placeholder_boxes: Vec<[f64; 4]>,
    order: usize,
    photo_boxes: Vec<(usize, [f64; 4])>,
    painters: Vec<(usize, [f64; 4])>,
}

impl<'a> NodeWalk<'a> {
    fn size_axes(&self, node: &ResolvedNode, parent: Option<usize>) -> ([bool; 2], [bool; 2]) {
        let stretch = parent
            .and_then(|p| self.nodes[p].layout.as_ref())
            .map(|layout| (layout.mode, layout.align == Align::Stretch));
        let (cross_w, cross_h) = match stretch {
            Some((LayoutMode::Column, true)) => (true, false),
            Some((LayoutMode::Row, true)) => (false, true),
            _ => (false, false),
        };
        let fill = |spec: &SizeSpec, cross: bool| match spec {
            SizeSpec::Fill => true,
            SizeSpec::Hug => cross,
            SizeSpec::Px(_) => false,
        };
        let hug = |spec: &SizeSpec, cross: bool| matches!(spec, SizeSpec::Hug) && !cross;
        (
            [fill(&node.size.w, cross_w), fill(&node.size.h, cross_h)],
            [hug(&node.size.w, cross_w), hug(&node.size.h, cross_h)],
        )
    }

    fn walk(&mut self, node: &ResolvedNode, parent: Option<usize>, depth: usize, ignoring: bool) {
        if !node.visible {
            return;
        }
        let Some(layout) = self.boxes.get(node.id.as_str()).copied() else {
            return;
        };
        let bounds = [layout.x, layout.y, layout.w, layout.h];
        let ignore_here = node.compare.as_ref().is_some_and(|c| c.ignore);
        if ignoring || ignore_here {
            if !ignoring && !layout.offscreen {
                self.ignored_boxes.push(bounds);
            }
            self.ignored_ids.insert(node.id.clone());
            for child in &node.children {
                self.walk(child, None, depth + 1, true);
            }
            return;
        }
        self.order += 1;
        let order = self.order;
        if !layout.offscreen {
            match node.fill {
                Some(ResolvedPaint::Placeholder { .. }) => self.placeholder_boxes.push(bounds),
                Some(ResolvedPaint::Photo { .. }) => self.photo_boxes.push((order, bounds)),
                _ => {
                    if paints(node) {
                        self.painters.push((order, bounds));
                    }
                }
            }
        }
        let index = self.nodes.len();
        self.nodes.push(NormNode {
            id: node.id.clone(),
            kind: node.kind,
            role: node.role,
            text: node.text.as_deref().and_then(collapse),
            bounds,
            parent,
            depth,
            tagged: self.tagged.contains(node.id.as_str()),
            offscreen: layout.offscreen,
            scroll: node.scroll.as_ref().map(|requested| Scroll {
                axis: requested.axis,
                x: layout.scroll.as_ref().map_or(requested.x, |e| e.x),
                y: layout.scroll.as_ref().map_or(requested.y, |e| e.y),
            }),
            compare: node.compare.clone(),
            layout: node.layout.clone(),
            fill: self.size_axes(node, parent).0,
            hug: self.size_axes(node, parent).1,
            paint: match &node.fill {
                Some(ResolvedPaint::Color(c)) => Some(*c),
                _ => None,
            },
            radius: node.radius,
            opacity: node.opacity,
            typography: node.text_style.clone(),
            tokens: node.tokens.clone(),
        });
        for child in &node.children {
            self.walk(child, Some(index), depth + 1, false);
        }
    }
}

fn paints(node: &ResolvedNode) -> bool {
    node.text.is_some()
        || node.src.is_some()
        || node.stroke.is_some()
        || !node.effects.is_empty()
        || node.fill.is_some()
}

fn subtract(rect: [f64; 4], hole: [f64; 4]) -> Vec<[f64; 4]> {
    let (x0, y0, x1, y1) = (rect[0], rect[1], rect[0] + rect[2], rect[1] + rect[3]);
    let hx0 = hole[0].max(x0);
    let hy0 = hole[1].max(y0);
    let hx1 = (hole[0] + hole[2]).min(x1);
    let hy1 = (hole[1] + hole[3]).min(y1);
    if hx0 >= hx1 || hy0 >= hy1 {
        return vec![rect];
    }
    let mut out = Vec::new();
    if hy0 > y0 {
        out.push([x0, y0, x1 - x0, hy0 - y0]);
    }
    if hy1 < y1 {
        out.push([x0, hy1, x1 - x0, y1 - hy1]);
    }
    if hx0 > x0 {
        out.push([x0, hy0, hx0 - x0, hy1 - hy0]);
    }
    if hx1 < x1 {
        out.push([hx1, hy0, x1 - hx1, hy1 - hy0]);
    }
    out
}

fn photo_regions(photos: &[(usize, [f64; 4])], painters: &[(usize, [f64; 4])]) -> Vec<[f64; 4]> {
    let mut regions = Vec::new();
    for (order, bounds) in photos {
        let mut pieces = vec![*bounds];
        for (_, hole) in painters.iter().filter(|(later, _)| later > order) {
            pieces = pieces
                .into_iter()
                .flat_map(|piece| subtract(piece, *hole))
                .collect();
        }
        regions.extend(pieces);
    }
    regions
}

fn centre_inside(bounds: &[f64; 4], region: &[f64; 4]) -> bool {
    let cx = bounds[0] + bounds[2] / 2.0;
    let cy = bounds[1] + bounds[3] / 2.0;
    cx >= region[0] && cx <= region[0] + region[2] && cy >= region[1] && cy <= region[1] + region[3]
}

fn strip_insets(capture: &Capture) -> Option<[f64; 4]> {
    if capture.system_ui == SystemUi::Cropped {
        capture.viewport.safe_area
    } else {
        None
    }
}

fn wholly_inside(bounds: &[f64; 4], region: &[f64; 4]) -> bool {
    const SLACK: f64 = 1e-6;
    bounds[2] > 0.0
        && bounds[3] > 0.0
        && bounds[0] >= region[0] - SLACK
        && bounds[1] >= region[1] - SLACK
        && bounds[0] + bounds[2] <= region[0] + region[2] + SLACK
        && bounds[1] + bounds[3] <= region[1] + region[3] + SLACK
}

fn bar_strips([top, right, bottom, left]: [f64; 4], width: f64, height: f64) -> Vec<[f64; 4]> {
    let mut strips = Vec::new();
    if top > 0.0 {
        strips.push([0.0, 0.0, width, top]);
    }
    if bottom > 0.0 {
        strips.push([0.0, height - bottom, width, bottom]);
    }
    if left > 0.0 {
        strips.push([0.0, 0.0, left, height]);
    }
    if right > 0.0 {
        strips.push([width - right, 0.0, right, height]);
    }
    strips
}

fn device_notes(capture: &Capture) -> Vec<String> {
    let mut notes = Vec::new();
    if let Some(info) = &capture.device_info {
        if (info.font_scale - 1.0).abs() > 1e-6 {
            notes.push(format!(
                "font scale is {}; text sizes will differ",
                info.font_scale
            ));
        }
        if info.clipped_elements > 0 {
            notes.push(if info.clipped_elements == 1 {
                "1 element is cut by a scroll container on the device; its size is the visible part"
                    .to_string()
            } else {
                format!(
                    "{} elements are cut by a scroll container on the device; their size is the visible part",
                    info.clipped_elements
                )
            });
        }
    }
    notes.push("font sizes are not checked on device captures".to_string());
    notes
}

fn matching_device(project: &Project, capture: &Capture) -> Option<String> {
    let viewport = &capture.viewport;
    let fits = |profile: &DeviceProfile| {
        (profile.width - viewport.width).abs() <= 0.5
            && (profile.height - viewport.height).abs() <= 0.5
            && (profile.density - viewport.density).abs() < 0.01
    };
    project
        .manifest
        .device(&capture.device)
        .filter(fits)
        .or_else(|| {
            project
                .manifest
                .devices
                .iter()
                .cloned()
                .chain(builtin_devices())
                .find(fits)
        })
        .map(|profile| profile.id)
}

pub fn normalize(input: &CompareInput) -> Result<Normalized> {
    let rendered = input.rendered;
    let capture = input.capture;
    let layout_width = rendered.layout.width;
    if layout_width > 0.0 {
        let scale = f64::from(rendered.image.width) / layout_width;
        if (scale - capture.viewport.density).abs() > 0.5 / layout_width + 1e-9 {
            return Err(ProtodactylError::new(
                ErrorCode::InvalidValue,
                format!(
                    "mockup was rendered at scale {scale:.3} but the capture density is {}",
                    capture.viewport.density
                ),
            )
            .with_hint("render the mockup at the capture's viewport density"));
        }
    }
    let prefix = input.project.manifest.id_tag_prefix.as_str();

    let mut walk = NodeWalk {
        boxes: rendered.layout.walk().map(|b| (b.id.as_str(), b)).collect(),
        tagged: input.tagging.nodes.iter().map(String::as_str).collect(),
        nodes: Vec::new(),
        ignored_ids: BTreeSet::new(),
        ignored_boxes: Vec::new(),
        placeholder_boxes: Vec::new(),
        order: 0,
        photo_boxes: Vec::new(),
        painters: Vec::new(),
    };
    walk.walk(&rendered.resolved.root, None, 0, false);
    let strips = match strip_insets(capture) {
        Some(insets) => bar_strips(insets, capture.viewport.width, capture.viewport.height),
        None => Vec::new(),
    };
    for node in walk.nodes.iter_mut() {
        if strips
            .iter()
            .any(|strip| wholly_inside(&node.bounds, strip))
        {
            node.offscreen = true;
        }
    }

    let mut raw = Vec::new();
    let mut hidden = Hidden::default();
    let known: BTreeSet<&str> = walk.boxes.keys().copied().collect();
    let root_id = rendered.resolved.root.id.as_str();
    let tolerance = input.project.manifest.tolerances.position;
    let structural = capture.source == CaptureSource::RnStructural;
    let synthetic = if structural || covering_roots(capture, tolerance) == 1 {
        None
    } else {
        Some(viewport_root(capture, root_id))
    };
    match &synthetic {
        Some(element) => flatten_raw(element, None, 0, prefix, &known, &mut raw, &mut hidden),
        None => {
            for root in &capture.elements {
                flatten_raw(root, None, 0, prefix, &known, &mut raw, &mut hidden);
            }
        }
    }
    for (index, entry) in raw.iter_mut().enumerate() {
        if structural || entry.id.as_deref() != Some(root_id) {
            continue;
        }
        let is_root = match &synthetic {
            Some(_) => index == 0,
            None => covers(entry.element.bounds, capture, tolerance),
        };
        if !is_root {
            entry.id = None;
        }
    }
    let kept_ids: BTreeSet<&str> = walk.nodes.iter().map(|n| n.id.as_str()).collect();

    let mut regions = walk.ignored_boxes.clone();
    for entry in &raw {
        if let (Some(id), Some(bounds)) = (&entry.id, entry.element.bounds)
            && walk.ignored_ids.contains(id)
        {
            regions.push(bounds);
        }
    }

    let mut pixel_regions = regions.clone();
    pixel_regions.extend(walk.placeholder_boxes.iter().copied());
    pixel_regions.extend(photo_regions(&walk.photo_boxes, &walk.painters));
    pixel_regions.extend(strips.iter().copied());

    let mut removed = vec![false; raw.len()];
    let mut kept_index: Vec<Option<usize>> = vec![None; raw.len()];
    let mut kept_parent: Vec<Option<usize>> = vec![None; raw.len()];
    let mut elements: Vec<NormElement> = Vec::new();
    for (i, entry) in raw.iter().enumerate() {
        let by_id = entry
            .id
            .as_ref()
            .is_some_and(|id| walk.ignored_ids.contains(id));
        let id_matched = entry
            .id
            .as_ref()
            .is_some_and(|id| kept_ids.contains(id.as_str()));
        let ignored = by_id
            || (!id_matched
                && entry
                    .element
                    .bounds
                    .is_some_and(|b| regions.iter().any(|r| centre_inside(&b, r))));
        removed[i] = ignored;
        kept_parent[i] = entry.parent.and_then(|p| kept_index[p].or(kept_parent[p]));
        if ignored {
            continue;
        }
        kept_index[i] = Some(elements.len());
        elements.push(NormElement {
            id: entry.id.clone(),
            native_type: entry.element.native_type.clone(),
            role: entry.element.role.clone(),
            bounds: entry.element.bounds,
            text: entry.element.text.as_deref().and_then(collapse),
            style: entry.element.style.clone(),
            style_source: entry.element.style_source,
            fill_sampled: false,
            window: entry.window,
            parent: kept_parent[i],
            depth: entry.depth,
            has_children: entry.has_children,
        });
    }

    let viewport = &capture.viewport;
    let device = &rendered.resolved.device;
    let viewport_mismatch = if (viewport.width - device.width).abs() > 0.5
        || (viewport.height - device.height).abs() > 0.5
    {
        Some((viewport.width, viewport.height))
    } else {
        None
    };

    let mut notes = if structural {
        vec![
            "structural capture: no bounds or pixels, so only presence, text and declared styles were compared"
                .to_string(),
        ]
    } else {
        Vec::new()
    };
    let on_device = matches!(
        capture.source,
        CaptureSource::Device | CaptureSource::Emulator
    );
    if on_device {
        notes.extend(device_notes(capture));
    }
    let device_match = if on_device && viewport_mismatch.is_some() {
        matching_device(input.project, capture)
    } else {
        None
    };

    Ok(Normalized {
        nodes: walk.nodes,
        elements,
        density: viewport.density,
        viewport_mismatch,
        ignored_regions: pixel_regions,
        device_capture: on_device.then(|| device.id.clone()),
        device_match,
        hidden: hidden.all,
        hidden_tops: hidden.tops,
        structural,
        notes,
    })
}
