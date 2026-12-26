use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use protodactyl_model::{
    Align, Assets, CaptureConfig, DeviceProfile, Dim, Element, Flows, FontDecl, Layout, LayoutMode,
    Manifest, MemoryAssets, NodeId, Padding, Platform, Project, Screen, ScreenRef, ScrollAxis,
    Size, SizeValue, TextStyleValue, Tokens, Tolerances,
};
use protodactyl_ops::Op;
use protodactyl_render::{RenderOptions, render_screen};

use crate::analyse::{AnalyseCtx, Analysis, family_known, node_at, paints_box};
use crate::clean::{CleanNode, CleanTree};
use crate::ids::{Shape, assign, shape_of};
use crate::layout::{Confidence, InferredContainer, Spacer};
use crate::plan::{ImportOpts, import_screen};
use crate::styles::{NodeStyle, derived_line_height};
use crate::tokens::TokenUse;

const DEVICE: &str = "fit-probe";
const SCREEN: &str = "fit";
const ROUNDS: usize = 16;
const HUG_EPS: f64 = 0.5;
pub(crate) const TEXT_EPS: f64 = 1.0;
pub(crate) const NO_FAMILY: &str = "(no family recorded)";
const SHARE: f64 = 3.0;
const CAP_SHARE: f64 = 0.5;
const NAMED: usize = 8;
const DRIFT_EPS: f64 = 0.01;
const PAST_EPS: f64 = 0.05;
const TRIALS: usize = 16;
const SQUEEZE_EPS: f64 = 0.001;
const SNAP: f64 = 1.0 / 64.0;
const KEPT_GAP: f64 = 16.0;
const WRAP_SLACK: f64 = 0.9;
const GLYPH_BOX: f64 = 1.1;
const NEAR_FIT: f64 = 1.15;
const LINE_FIT: f64 = 1.0;
const DEFAULT_LINE: f64 = 20.0;
const INLINE_TYPES: [&str; 21] = [
    "a", "abbr", "b", "cite", "code", "del", "em", "i", "ins", "kbd", "label", "mark", "q", "s",
    "samp", "small", "span", "strong", "time", "u", "var",
];

pub struct FitEnv<'a> {
    pub fonts: &'a [FontDecl],
    pub assets: Option<&'a dyn Assets>,
    pub device: Option<DeviceProfile>,
}

impl FitEnv<'static> {
    pub fn none() -> FitEnv<'static> {
        FitEnv {
            fonts: &[],
            assets: None,
            device: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Fitted {
    pub path: Vec<usize>,
    pub axis: char,
    pub was: String,
    pub now: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GaveUp {
    pub path: Option<Vec<usize>>,
    pub reason: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct FitLog {
    pub fitted: Vec<Fitted>,
    pub gave_up: Vec<GaveUp>,
    pub missing_fonts: BTreeMap<String, Vec<Vec<usize>>>,
    pub max_lines: BTreeMap<Vec<usize>, u32>,
    pub height_exempt: BTreeSet<Vec<usize>>,
    pub text_fixed: BTreeSet<Vec<usize>>,
    pub wrapped: BTreeMap<Vec<usize>, [f64; 2]>,
    pub widened: BTreeMap<Vec<usize>, [f64; 2]>,
    pub clipped: BTreeMap<Vec<usize>, [f64; 2]>,
    pub taller: BTreeMap<Vec<usize>, [f64; 2]>,
    pub gaps: BTreeMap<Vec<usize>, [f64; 2]>,
    pub paddings: BTreeMap<(Vec<usize>, &'static str), [f64; 2]>,
    pub spacers: BTreeMap<(Vec<usize>, usize), [f64; 2]>,
    pub layouts: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Axis {
    W,
    H,
}

impl Axis {
    fn index(self) -> usize {
        match self {
            Axis::W => 0,
            Axis::H => 1,
        }
    }

    fn letter(self) -> char {
        match self {
            Axis::W => 'w',
            Axis::H => 'h',
        }
    }
}

type Path = Vec<usize>;
type Lay = BTreeMap<Path, [f64; 4]>;

#[derive(Clone)]
struct Probe {
    project: Project,
    opts: ImportOpts,
}

impl Probe {
    fn new(fonts: &[FontDecl], device: DeviceProfile) -> Probe {
        let manifest = Manifest {
            schema: "protodactyl/1".to_string(),
            name: SCREEN.to_string(),
            default_device: device.id.clone(),
            targets: Vec::new(),
            fonts: fonts.to_vec(),
            id_tag_prefix: String::new(),
            tolerances: Tolerances::default(),
            devices: vec![device.clone()],
            capture: CaptureConfig::default(),
        };
        let project = Project {
            root: PathBuf::new(),
            manifest,
            tokens: Tokens::default(),
            screens: BTreeMap::new(),
            components: BTreeMap::new(),
            flows: Flows {
                schema: "protodactyl/1".to_string(),
                start: None,
                links: Vec::new(),
            },
            original: BTreeMap::new(),
            pending_assets: BTreeSet::new(),
        };
        let opts = ImportOpts {
            device: device.id,
            created: String::new(),
            source: "web".to_string(),
            adapter: None,
            id_tag_prefix: String::new(),
            token_use: TokenUse::default(),
            inferred: None,
        };
        Probe { project, opts }
    }

    fn layout(
        &self,
        view: &Analysis,
        assets: &dyn Assets,
    ) -> Result<BTreeMap<String, [f64; 4]>, String> {
        let plan =
            import_screen(&self.project, view, None, SCREEN, &self.opts).map_err(|e| e.message)?;
        let Some(Op::ScreenAdd {
            root: Some(root), ..
        }) = plan.ops.into_iter().next()
        else {
            return Err("the probe screen has no root".to_string());
        };
        let mut project = self.project.clone();
        let id = NodeId::new(SCREEN).map_err(|e| e.message)?;
        project.screens.insert(
            SCREEN.to_string(),
            Screen {
                schema: "protodactyl/1".to_string(),
                id,
                name: None,
                device: Some(self.opts.device.clone()),
                mode: None,
                notes: None,
                status_bar: None,
                root,
                states: BTreeMap::new(),
                annotations: Vec::new(),
            },
        );
        let sref = ScreenRef::parse(SCREEN).map_err(|e| e.message)?;
        let rendered = render_screen(
            &project,
            &sref,
            None,
            None,
            assets,
            &RenderOptions {
                scale: 0.05,
                frame: false,
                system_ui: false,
                ..RenderOptions::default()
            },
        )
        .map_err(|e| e.message)?;
        Ok(rendered
            .layout
            .walk()
            .map(|b| (b.id.clone(), [b.x, b.y, b.w, b.h]))
            .collect())
    }
}

fn synthetic_device(a: &Analysis) -> DeviceProfile {
    DeviceProfile {
        id: DEVICE.to_string(),
        width: a.viewport[0],
        height: a.viewport[1],
        density: a.density,
        platform: Platform::Web,
        safe_area: [0.0; 4],
        status_bar: 0.0,
        nav_bar: 0.0,
        frame_radius: None,
        cutout: None,
        nav_style: None,
    }
}

pub(crate) fn text_widths(
    a: &Analysis,
    paths: &[Path],
    env: &FitEnv,
) -> Result<BTreeMap<Path, f64>, String> {
    let free: Vec<(Path, Room)> = paths.iter().map(|p| (p.clone(), Room::Free)).collect();
    Ok(text_boxes(a, &free, env)?
        .into_iter()
        .map(|(p, b)| (p, b[0]))
        .collect())
}

pub(crate) fn text_heights(
    a: &Analysis,
    texts: &[(Path, f64)],
    env: &FitEnv,
) -> Result<BTreeMap<Path, f64>, String> {
    let rooms: Vec<(Path, Room)> = texts
        .iter()
        .map(|(p, width)| (p.clone(), Room::Exactly(*width)))
        .collect();
    Ok(text_boxes(a, &rooms, env)?
        .into_iter()
        .map(|(p, b)| (p, b[1]))
        .collect())
}

#[derive(Clone, Copy)]
enum Room {
    Free,
    Exactly(f64),
    UpTo(f64),
}

fn text_boxes(
    a: &Analysis,
    texts: &[(Path, Room)],
    env: &FitEnv,
) -> Result<BTreeMap<Path, [f64; 2]>, String> {
    let mut out = BTreeMap::new();
    let mut root = a.tree.root.clone();
    root.children = Vec::new();
    root.element.children = Vec::new();
    root.element.text = None;
    let mut styles = BTreeMap::new();
    if let Some(s) = a.styles.get(&Path::new()) {
        styles.insert(Path::new(), s.clone());
    }
    let mut kept: Vec<&Path> = Vec::new();
    let mut child_sizes: Vec<Size> = Vec::new();
    for (p, room) in texts {
        let Some(n) = node_at(&a.tree, p) else {
            continue;
        };
        let k = kept.len();
        let mut leaf: CleanNode = n.clone();
        leaf.path = vec![k];
        if let Some(s) = a.styles.get(p) {
            styles.insert(vec![k], s.clone());
        }
        root.children.push(leaf);
        kept.push(p);
        child_sizes.push(Size {
            w: Some(match room {
                Room::Exactly(width) => SizeValue::Px(*width),
                _ => SizeValue::Hug,
            }),
            max_w: match room {
                Room::UpTo(width) => Some(Dim::Px(*width)),
                _ => None,
            },
            h: Some(SizeValue::Hug),
            ..Size::default()
        });
    }
    if kept.is_empty() {
        return Ok(out);
    }
    let view = Analysis {
        tree: CleanTree { root },
        containers: vec![InferredContainer {
            path: Path::new(),
            layout: Layout {
                mode: LayoutMode::Column,
                gap: None,
                padding: None,
                align: Some(Align::Start),
                justify: None,
                columns: None,
                rows: None,
            },
            order: (0..kept.len()).collect(),
            child_sizes,
            spacers: Vec::new(),
            scroll: None,
            confidence: Confidence::High,
            note: None,
        }],
        styles,
        viewport: a.viewport,
        density: a.density,
        fit: FitLog::default(),
    };
    let empty = MemoryAssets::new(BTreeMap::new());
    let assets: &dyn Assets = env.assets.unwrap_or(&empty);
    let probe = Probe::new(env.fonts, synthetic_device(a));
    let boxes = probe.layout(&view, assets)?;
    let ids = assign(&view, None, "");
    for (k, p) in kept.into_iter().enumerate() {
        if let Some(b) = ids.get(&vec![k]).and_then(|e| boxes.get(&e.id)) {
            out.insert(p.clone(), [b[2], b[3]]);
        }
    }
    Ok(out)
}

fn content_height(e: &Element) -> f64 {
    let padding = e.style.padding.map_or(0.0, |p| p[0] + p[2]);
    e.bounds.map_or(0.0, |b| (b[3] - padding).max(0.0))
}

fn line_height(e: &Element) -> Option<f64> {
    let height = content_height(e);
    e.style
        .line_height
        .or_else(|| {
            e.style
                .font_size
                .filter(|s| *s > 0.0 && height > 0.0)
                .map(|s| derived_line_height(s, height))
        })
        .filter(|lh| *lh > 0.0)
}

fn is_inline(node: &CleanNode) -> bool {
    INLINE_TYPES.contains(&node.element.native_type.as_str())
}

pub(crate) fn one_line_control(styles: &BTreeMap<Path, NodeStyle>, node: &CleanNode) -> bool {
    if !paints_box(styles, &node.path) {
        return false;
    }
    let content = content_height(&node.element) + WRAP_SLACK;
    let line = line_height(&node.element).unwrap_or(DEFAULT_LINE);
    let two_inline_lines = is_inline(node)
        && node
            .element
            .style
            .font_size
            .is_some_and(|s| content >= line + s * GLYPH_BOX);
    let style = &node.element.style;
    let estimated = style.line_height.is_none() && style.font_size.is_some();
    let two_estimated_lines = estimated && (content_height(&node.element) / line).round() >= 2.0;
    content < line * 2.0 && !two_inline_lines && !two_estimated_lines
}

fn scrolls_sideways(container: &InferredContainer) -> bool {
    container
        .scroll
        .as_ref()
        .is_some_and(|s| matches!(s.axis, ScrollAxis::X | ScrollAxis::Both))
}

fn nearest(path: &[usize], widened: &BTreeMap<Path, Widened>) -> Vec<Path> {
    let shared = |p: &Path| p.iter().zip(path).take_while(|(a, b)| a == b).count();
    let most = widened.keys().map(&shared).max().unwrap_or(0);
    widened
        .keys()
        .filter(|p| shared(p) == most)
        .cloned()
        .collect()
}

fn family_label(raw: Option<&str>) -> String {
    let first = raw
        .and_then(|r| r.split(',').next())
        .map(|f| f.trim().trim_matches(|c| c == '"' || c == '\'').trim())
        .unwrap_or("");
    if first.is_empty() {
        NO_FAMILY.to_string()
    } else {
        first.to_string()
    }
}

fn mark_fonts(a: &mut Analysis, ctx: &AnalyseCtx) {
    let mut missing: BTreeMap<String, Vec<Path>> = BTreeMap::new();
    let mut lines: BTreeMap<Path, u32> = BTreeMap::new();
    let mut exempt: BTreeSet<Path> = BTreeSet::new();
    fn walk(
        n: &CleanNode,
        styles: &BTreeMap<Path, NodeStyle>,
        ctx: &AnalyseCtx,
        missing: &mut BTreeMap<String, Vec<Path>>,
        lines: &mut BTreeMap<Path, u32>,
        exempt: &mut BTreeSet<Path>,
    ) {
        if n.element.text.is_some()
            && n.children.is_empty()
            && !n.path.is_empty()
            && !family_known(n.element.style.font_family.as_deref(), &ctx.known_families)
        {
            missing
                .entry(family_label(n.element.style.font_family.as_deref()))
                .or_default()
                .push(n.path.clone());
            if one_line_control(styles, n) {
                lines.insert(n.path.clone(), 1);
            } else {
                exempt.insert(n.path.clone());
            }
        }
        for c in &n.children {
            walk(c, styles, ctx, missing, lines, exempt);
        }
    }
    walk(
        &a.tree.root,
        &a.styles,
        ctx,
        &mut missing,
        &mut lines,
        &mut exempt,
    );
    a.fit.missing_fonts = missing;
    a.fit.max_lines = lines;
    a.fit.height_exempt = exempt;
}

fn number(v: f64) -> String {
    let rounded = (v * 100.0).round() / 100.0;
    if rounded.fract() == 0.0 {
        format!("{}", rounded as i64)
    } else {
        format!("{rounded}")
    }
}

#[derive(Clone)]
struct Change {
    path: Path,
    axis: Axis,
    value: SizeValue,
    max: Option<f64>,
}

enum Pick {
    Pin(Path),
    Ladder(Path, Vec<Path>),
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Give {
    Width,
    Free,
}

type Claims = Vec<((Path, Give), f64)>;
type Taken = BTreeMap<(Path, Give), f64>;
type Spaces = BTreeMap<Path, (Layout, Vec<Spacer>)>;

struct Widened {
    size: Size,
    claims: Claims,
}

struct Fitter<'a> {
    a: &'a mut Analysis,
    probe: Probe,
    assets: &'a dyn Assets,
    ids: BTreeMap<Path, String>,
    index: BTreeMap<Path, usize>,
    orig: BTreeMap<(Path, Axis), SizeValue>,
    suspects: BTreeSet<(Path, Axis)>,
    held: BTreeSet<Path>,
    natural: Option<BTreeMap<Path, f64>>,
    barred: BTreeSet<Path>,
    env: &'a FitEnv<'a>,
    trials: usize,
    untried: Vec<Path>,
    tol_size: f64,
    tol_pos: f64,
    cache: Option<Lay>,
    layouts: usize,
}

impl Fitter<'_> {
    fn id(&self, path: &[usize]) -> String {
        self.ids.get(path).cloned().unwrap_or_default()
    }

    fn captured(&self, path: &[usize]) -> Option<[f64; 4]> {
        node_at(&self.a.tree, path)?.element.bounds
    }

    fn size(&self, path: &[usize]) -> Option<&Size> {
        let (last, parent) = path.split_last()?;
        let i = *self.index.get(parent)?;
        self.a.containers[i].child_sizes.get(*last)
    }

    fn size_mut(&mut self, path: &[usize]) -> Option<&mut Size> {
        let (last, parent) = path.split_last()?;
        let i = *self.index.get(parent)?;
        self.cache = None;
        self.a.containers[i].child_sizes.get_mut(*last)
    }

    fn mode(&self, path: &[usize], axis: Axis) -> Option<SizeValue> {
        let s = self.size(path)?;
        match axis {
            Axis::W => s.w.clone(),
            Axis::H => s.h.clone(),
        }
    }

    fn set(&mut self, path: &[usize], axis: Axis, value: SizeValue, max: Option<f64>) {
        if let Some(s) = self.size_mut(path) {
            match axis {
                Axis::W => {
                    s.w = Some(value);
                    s.max_w = max.map(Dim::Px);
                }
                Axis::H => {
                    s.h = Some(value);
                    s.max_h = max.map(Dim::Px);
                }
            }
        }
    }

    fn pin(&mut self, path: &[usize], axis: Axis) {
        let Some(c) = self.captured(path) else {
            return;
        };
        if let Some(m) = self.mode(path, axis) {
            self.orig.entry((path.to_vec(), axis)).or_insert(m);
        }
        self.set(path, axis, SizeValue::Px(c[2 + axis.index()]), None);
    }

    fn unpin(&mut self, path: &[usize], axis: Axis) {
        if let Some(m) = self.orig.remove(&(path.to_vec(), axis)) {
            self.set(path, axis, m, None);
        }
    }

    fn is_text_leaf(&self, path: &[usize]) -> bool {
        node_at(&self.a.tree, path)
            .is_some_and(|n| n.element.text.is_some() && n.children.is_empty())
    }

    fn main_axis(&self, path: &[usize]) -> Option<Axis> {
        let i = *self.index.get(path)?;
        match self.a.containers[i].layout.mode {
            LayoutMode::Column => Some(Axis::H),
            LayoutMode::Row => Some(Axis::W),
            _ => None,
        }
    }

    fn measure(&mut self) -> Result<Lay, String> {
        if let Some(lay) = &self.cache {
            return Ok(lay.clone());
        }
        let mut view = self.a.clone();
        for path in &self.held {
            let Some(c) = node_at(&view.tree, path).and_then(|n| n.element.bounds) else {
                continue;
            };
            if let Some((last, parent)) = path.split_last()
                && let Some(i) = self.index.get(parent)
                && let Some(s) = view.containers[*i].child_sizes.get_mut(*last)
            {
                s.h = Some(SizeValue::Px(c[3]));
            }
        }
        self.layouts += 1;
        let by_id = self.probe.layout(&view, self.assets)?;
        let mut lay = Lay::new();
        for (path, id) in &self.ids {
            if let Some(b) = by_id.get(id) {
                lay.insert(path.clone(), *b);
            }
        }
        self.cache = Some(lay.clone());
        Ok(lay)
    }

    fn off(&self, lay: &Lay, path: &[usize], axis: Axis, eps: f64) -> bool {
        let (Some(got), Some(want)) = (lay.get(path), self.captured(path)) else {
            return false;
        };
        (got[2 + axis.index()] - want[2 + axis.index()]).abs() > eps
    }

    fn hug_eps(&self, path: &[usize], axis: Axis) -> f64 {
        if axis == Axis::W && self.is_text_leaf(path) {
            TEXT_EPS
        } else {
            HUG_EPS
        }
    }

    fn mismatches_on(&self, lay: &Lay, axis: Axis) -> BTreeSet<Path> {
        let k = axis.index();
        lay.iter()
            .filter(|(path, got)| {
                self.captured(path).is_some_and(|want| {
                    (got[k] - want[k]).abs() > self.tol_pos
                        || (got[2 + k] - want[2 + k]).abs() > self.tol_size
                })
            })
            .map(|(path, _)| path.clone())
            .collect()
    }

    fn mismatches(&self, lay: &Lay) -> BTreeSet<Path> {
        let mut out = self.mismatches_on(lay, Axis::W);
        out.extend(self.mismatches_on(lay, Axis::H));
        out
    }

    fn parent_ok(&self, lay: &Lay, path: &[usize], axis: Axis) -> bool {
        match path.split_last() {
            Some((_, parent)) if !parent.is_empty() => !self.off(lay, parent, axis, self.tol_size),
            _ => true,
        }
    }

    fn ancestors_ok(&self, lay: &Lay, path: &[usize], axis: Axis) -> bool {
        (1..path.len()).all(|n| {
            let ancestor = &path[..n];
            self.mode(ancestor, axis) == Some(SizeValue::Hug)
                || !self.off(lay, ancestor, axis, self.tol_size)
        })
    }

    fn sibling_off(&self, lay: &Lay, path: &[usize], axis: Axis) -> bool {
        let Some((last, parent)) = path.split_last() else {
            return false;
        };
        if self.main_axis(parent) != Some(axis) {
            return false;
        }
        let Some(&i) = self.index.get(parent) else {
            return false;
        };
        (0..self.a.containers[i].child_sizes.len())
            .filter(|k| k != last)
            .any(|k| {
                let mut s = parent.to_vec();
                s.push(k);
                matches!(self.mode(&s, axis), Some(SizeValue::Hug | SizeValue::Fill))
                    && self.off(lay, &s, axis, self.tol_size)
            })
    }

    fn ladder_children(&self, path: &[usize], axis: Axis) -> Vec<Path> {
        let Some(&i) = self.index.get(path) else {
            return Vec::new();
        };
        let main = self.main_axis(path) == Some(axis);
        let mut out = Vec::new();
        for (k, s) in self.a.containers[i].child_sizes.iter().enumerate() {
            let v = match axis {
                Axis::W => &s.w,
                Axis::H => &s.h,
            };
            if v.as_ref() != Some(&SizeValue::Fill) {
                continue;
            }
            let mut p = path.to_vec();
            p.push(k);
            if self.a.fit.height_exempt.contains(&p) {
                continue;
            }
            let empty = node_at(&self.a.tree, &p)
                .is_some_and(|n| n.children.is_empty() && n.element.text.is_none());
            if main || empty {
                out.push(p);
            }
        }
        out
    }

    fn culprits(&self, lay: &Lay, axis: Axis) -> (Vec<Pick>, bool) {
        let mut off_hug: BTreeSet<Path> = BTreeSet::new();
        let mut off_fill: Vec<Path> = Vec::new();
        for path in self.ids.keys() {
            if self.a.fit.height_exempt.contains(path) {
                continue;
            }
            match self.mode(path, axis) {
                Some(SizeValue::Hug) if self.off(lay, path, axis, self.tol_size) => {
                    off_hug.insert(path.clone());
                }
                Some(SizeValue::Fill) if self.off(lay, path, axis, self.tol_size) => {
                    off_fill.push(path.clone());
                }
                _ => {}
            }
        }
        let deepest: Vec<Path> = off_hug
            .iter()
            .filter(|p| {
                !off_hug
                    .iter()
                    .any(|q| q.len() > p.len() && q.starts_with(p))
            })
            .cloned()
            .collect();
        let sure_hug: Vec<Path> = deepest
            .iter()
            .filter(|p| self.ancestors_ok(lay, p, axis))
            .cloned()
            .collect();
        let sure_fill: Vec<Path> = off_fill
            .iter()
            .filter(|p| self.parent_ok(lay, p, axis) && !self.sibling_off(lay, p, axis))
            .cloned()
            .collect();
        let (hugs, fills, unsure) = if !sure_hug.is_empty() || !sure_fill.is_empty() {
            (sure_hug, sure_fill, false)
        } else if !deepest.is_empty() {
            (deepest, Vec::new(), true)
        } else {
            let loose = off_fill
                .into_iter()
                .filter(|p| self.parent_ok(lay, p, axis))
                .collect();
            (Vec::new(), loose, false)
        };
        let mut picks = Vec::new();
        for p in hugs {
            let kids = self.ladder_children(&p, axis);
            if kids.is_empty() {
                picks.push(Pick::Pin(p));
            } else {
                picks.push(Pick::Ladder(p, kids));
            }
        }
        picks.extend(fills.into_iter().map(Pick::Pin));
        (picks, unsure)
    }

    fn fit_axis(&mut self, axis: Axis) -> Result<Vec<Path>, String> {
        let mut pending: Vec<(Path, Vec<Path>)> = Vec::new();
        let mut last: Vec<Path> = Vec::new();
        for _ in 0..ROUNDS {
            let lay = self.measure()?;
            let mut undone = false;
            for (parent, kids) in std::mem::take(&mut pending) {
                if self.off(&lay, &parent, axis, self.tol_size) {
                    for k in &kids {
                        self.unpin(k, axis);
                    }
                    self.pin(&parent, axis);
                    undone = true;
                }
            }
            if undone {
                continue;
            }
            let (picks, unsure) = self.culprits(&lay, axis);
            if picks.is_empty() {
                return Ok(Vec::new());
            }
            last = picks
                .iter()
                .map(|p| match p {
                    Pick::Pin(path) | Pick::Ladder(path, _) => path.clone(),
                })
                .collect();
            for pick in picks {
                match pick {
                    Pick::Pin(path) => {
                        self.pin(&path, axis);
                        if unsure {
                            self.suspects.insert((path, axis));
                        }
                    }
                    Pick::Ladder(parent, kids) => {
                        for k in &kids {
                            self.pin(k, axis);
                        }
                        pending.push((parent, kids));
                    }
                }
            }
        }
        Ok(last)
    }

    fn apply(&mut self, changes: &[Change]) -> Vec<(Path, Size)> {
        let mut saved = Vec::new();
        for c in changes {
            if let Some(s) = self.size(&c.path) {
                saved.push((c.path.clone(), s.clone()));
            }
            self.set(&c.path, c.axis, c.value.clone(), c.max);
        }
        saved
    }

    fn revert(&mut self, saved: Vec<(Path, Size)>) {
        for (path, size) in saved.into_iter().rev() {
            if let Some(s) = self.size_mut(&path) {
                *s = size;
            }
        }
    }

    fn change_off(&self, lay: &Lay, c: &Change) -> bool {
        self.off(lay, &c.path, c.axis, self.tol_size)
    }

    fn drifting(&self, lay: &Lay, axis: Axis, fine: bool) -> Vec<Path> {
        let mut scopes: BTreeSet<Path> = BTreeSet::new();
        for m in self.mismatches_on(lay, axis) {
            for n in 0..m.len() {
                scopes.insert(m[..n].to_vec());
            }
        }
        let off: BTreeSet<Path> = self
            .ids
            .keys()
            .filter(|p| {
                !p.is_empty()
                    && scopes.contains(&p[..p.len() - 1])
                    && self.mode(p, axis) == Some(SizeValue::Hug)
                    && !self.a.fit.height_exempt.contains(*p)
                    && !(axis == Axis::W && self.must_not_shrink(lay, p))
                    && self.off(
                        lay,
                        p,
                        axis,
                        if fine {
                            DRIFT_EPS
                        } else {
                            self.hug_eps(p, axis)
                        },
                    )
            })
            .cloned()
            .collect();
        off.iter()
            .filter(|p| !off.iter().any(|q| q.len() > p.len() && q.starts_with(p)))
            .cloned()
            .collect()
    }

    fn must_not_shrink(&self, lay: &Lay, path: &[usize]) -> bool {
        self.barred.contains(path)
            || (self.is_text_leaf(path)
                && matches!(
                    (lay.get(path), self.captured(path)),
                    (Some(got), Some(want)) if got[2] > want[2]
                ))
    }

    fn natural(&mut self) -> Result<BTreeMap<Path, f64>, String> {
        if let Some(widths) = &self.natural {
            return Ok(widths.clone());
        }
        let unknown: BTreeSet<&Path> = self.a.fit.missing_fonts.values().flatten().collect();
        let texts: Vec<Path> = self
            .ids
            .keys()
            .filter(|p| self.is_text_leaf(p) && !unknown.contains(p))
            .cloned()
            .collect();
        let widths = text_widths(self.a, &texts, self.env)?;
        self.natural = Some(widths.clone());
        Ok(widths)
    }

    fn squeezed(&mut self, before: &Lay, after: &Lay) -> Result<Vec<Path>, String> {
        let natural = self.natural()?;
        Ok(natural
            .into_iter()
            .filter(|(path, needs)| {
                let (Some(was), Some(now)) = (before.get(path), after.get(path)) else {
                    return false;
                };
                let fits = |b: &[f64; 4]| b[2] >= needs - SQUEEZE_EPS;
                let line = node_at(&self.a.tree, path).and_then(|n| line_height(&n.element));
                (fits(was) && !fits(now))
                    || (now[2] < was[2] && line.is_some_and(|l| now[3] - was[3] >= l * 0.5))
            })
            .map(|(path, _)| path)
            .collect())
    }

    fn release_squeezed(&mut self, before: &Lay, pinned: &[Path]) -> Result<Vec<Path>, String> {
        let mut dropped = Vec::new();
        for everything in [false, true] {
            if pinned.len() == dropped.len() {
                break;
            }
            let after = self.measure()?;
            let tight = self.squeezed(before, &after)?;
            if tight.is_empty() {
                break;
            }
            for path in pinned {
                if !dropped.contains(path)
                    && (everything || tight.iter().any(|t| t.starts_with(path)))
                {
                    self.unpin(path, Axis::W);
                    self.barred.insert(path.clone());
                    dropped.push(path.clone());
                }
            }
        }
        Ok(dropped)
    }

    fn settle(&mut self) -> Result<Vec<Path>, String> {
        let mut last: Vec<Path> = Vec::new();
        for _ in 0..ROUNDS {
            let lay = self.measure()?;
            last.clear();
            let mut across: Vec<Path> = Vec::new();
            for fine in [false, true] {
                for axis in [Axis::W, Axis::H] {
                    for path in self.drifting(&lay, axis, fine) {
                        self.pin(&path, axis);
                        if axis == Axis::W {
                            across.push(path.clone());
                        }
                        last.push(path);
                    }
                }
                if !last.is_empty() {
                    break;
                }
            }
            if last.is_empty() {
                break;
            }
            let dropped = self.release_squeezed(&lay, &across)?;
            last.retain(|p| !dropped.contains(p));
        }
        Ok(last)
    }

    fn gap_changes(&self, lay: &Lay) -> Vec<(Path, f64, f64)> {
        let missed = self.mismatches_on(lay, Axis::W);
        let mut out = Vec::new();
        for (path, &i) in &self.index {
            let container = &self.a.containers[i];
            let count = container.order.len();
            let Some(Dim::Px(gap)) = container.layout.gap else {
                continue;
            };
            if self.main_axis(path) != Some(Axis::W)
                || count < 2
                || !missed
                    .iter()
                    .any(|m| m.len() > path.len() && m.starts_with(path))
            {
                continue;
            }
            let extra: f64 = container.order[..count - 1]
                .iter()
                .filter_map(|k| {
                    let mut child = path.clone();
                    child.push(*k);
                    Some(lay.get(&child)?[2] - self.captured(&child)?[2])
                })
                .sum();
            let now = ((gap - extra / (count - 1) as f64) * 100.0).round() / 100.0;
            if now >= 0.0 && (now - gap).abs() >= DRIFT_EPS && (now - gap).abs() <= self.tol_size {
                out.push((path.clone(), gap, now));
            }
        }
        out
    }

    fn set_gaps(&mut self, changes: &[(Path, f64, f64)], forward: bool) {
        for (path, was, now) in changes {
            if let Some(&i) = self.index.get(path) {
                self.a.containers[i].layout.gap = Some(Dim::Px(if forward { *now } else { *was }));
            }
        }
        self.cache = None;
    }

    fn try_gaps(&mut self, changes: &[(Path, f64, f64)]) -> Result<bool, String> {
        let before = self.measure()?;
        let base = self.mismatches(&before);
        self.set_gaps(changes, true);
        let after = self.measure()?;
        let left = self.mismatches(&after);
        if left.is_subset(&base)
            && left.len() < base.len()
            && self.squeezed(&before, &after)?.is_empty()
        {
            for (path, was, now) in changes {
                self.a
                    .fit
                    .gaps
                    .entry(path.clone())
                    .and_modify(|g| g[1] = *now)
                    .or_insert([*was, *now]);
            }
            return Ok(true);
        }
        self.set_gaps(changes, false);
        self.cache = Some(before);
        Ok(false)
    }

    fn absorb(&mut self) -> Result<(), String> {
        let lay = self.measure()?;
        let changes = self.gap_changes(&lay);
        if changes.is_empty() || self.try_gaps(&changes)? || changes.len() == 1 {
            return Ok(());
        }
        for change in changes.iter().take(TRIALS) {
            self.try_gaps(std::slice::from_ref(change))?;
        }
        Ok(())
    }

    fn names(&self, paths: &[Path]) -> String {
        let mut names: Vec<String> = paths.iter().map(|p| self.id(p)).collect();
        names.sort();
        names.dedup();
        let shown = names[..names.len().min(NAMED)].join(", ");
        if names.len() > NAMED {
            format!("{shown} and {} more", names.len() - NAMED)
        } else {
            shown
        }
    }

    fn attempt(
        &mut self,
        changes: &[Change],
        base: &mut BTreeSet<Path>,
    ) -> Result<Option<Lay>, String> {
        let before = self.measure()?;
        let saved = self.apply(changes);
        let lay = self.measure()?;
        let now = self.mismatches(&lay);
        if now.is_subset(base)
            && changes.iter().all(|c| !self.change_off(&lay, c))
            && self.squeezed(&before, &lay)?.is_empty()
        {
            *base = now;
            return Ok(None);
        }
        self.revert(saved);
        self.cache = Some(before);
        Ok(Some(lay))
    }

    fn misses_inside(&self, lay: &Lay, home: &[usize]) -> BTreeSet<Path> {
        let mut out = BTreeSet::new();
        let (Some(at), Some(origin)) = (lay.get(home), self.captured(home)) else {
            return out;
        };
        for (path, got) in lay {
            if !path.starts_with(home) {
                continue;
            }
            let Some(want) = self.captured(path) else {
                continue;
            };
            let size = (0..2).any(|k| (got[2 + k] - want[2 + k]).abs() > self.tol_size);
            let place =
                (0..2).any(|k| ((got[k] - at[k]) - (want[k] - origin[k])).abs() > self.tol_pos);
            if size || place {
                out.insert(path.clone());
            }
        }
        out
    }

    fn batch(
        &mut self,
        changes: Vec<Change>,
        base: &mut BTreeSet<Path>,
    ) -> Result<Vec<Change>, String> {
        if changes.is_empty() || self.attempt(&changes, base)?.is_none() {
            return Ok(changes);
        }
        let mut levels: BTreeMap<usize, Vec<Change>> = BTreeMap::new();
        for c in changes {
            levels.entry(c.path.len()).or_default().push(c);
        }
        let mut kept = Vec::new();
        for level in levels.into_values() {
            kept.extend(self.keep_level(level, base)?);
        }
        Ok(kept)
    }

    fn keep_level(
        &mut self,
        changes: Vec<Change>,
        base: &mut BTreeSet<Path>,
    ) -> Result<Vec<Change>, String> {
        let before = self.measure()?;
        let Some(lay) = self.attempt(&changes, base)? else {
            return Ok(changes);
        };
        let home = |c: &Change| c.path[..c.path.len().saturating_sub(1)].to_vec();
        let mut broken: BTreeMap<Path, bool> = BTreeMap::new();
        let mut guilty: BTreeSet<Path> = BTreeSet::new();
        for c in &changes {
            let parent = home(c);
            if self.change_off(&lay, c) {
                guilty.insert(parent.clone());
            }
            broken.entry(parent).or_insert_with_key(|parent| {
                !self
                    .misses_inside(&lay, parent)
                    .is_subset(&self.misses_inside(&before, parent))
            });
        }
        let total = changes.len();
        let mut rest = Vec::new();
        let mut unsure = Vec::new();
        for c in changes {
            let parent = home(&c);
            if self.change_off(&lay, &c) {
                continue;
            }
            if broken[&parent] && !guilty.contains(&parent) {
                unsure.push(c);
            } else {
                rest.push(c);
            }
        }
        let mut kept = if rest.len() == total {
            self.halves(rest, base)?
        } else {
            self.bisect(rest, base)?
        };
        let mut homes: BTreeMap<Path, Vec<Change>> = BTreeMap::new();
        for c in unsure {
            homes.entry(home(&c)).or_default().push(c);
        }
        for group in homes.into_values() {
            kept.extend(if group.len() > 1 {
                self.halves(group, base)?
            } else {
                self.bisect(group, base)?
            });
        }
        Ok(kept)
    }

    fn halves(
        &mut self,
        mut changes: Vec<Change>,
        base: &mut BTreeSet<Path>,
    ) -> Result<Vec<Change>, String> {
        if changes.len() < 2 {
            return Ok(Vec::new());
        }
        let tail = changes.split_off(changes.len() / 2);
        let mut kept = self.bisect(changes, base)?;
        kept.extend(self.bisect(tail, base)?);
        Ok(kept)
    }

    fn bisect(
        &mut self,
        changes: Vec<Change>,
        base: &mut BTreeSet<Path>,
    ) -> Result<Vec<Change>, String> {
        if changes.is_empty() {
            return Ok(changes);
        }
        if self.trials == 0 {
            self.untried.extend(changes.into_iter().map(|c| c.path));
            return Ok(Vec::new());
        }
        self.trials -= 1;
        if self.attempt(&changes, base)?.is_none() {
            return Ok(changes);
        }
        self.halves(changes, base)
    }

    fn keep_control(&mut self, path: &[usize], needs: f64, captured: f64, lines: u32) {
        self.pin(path, Axis::H);
        let width = self.mode(path, Axis::W);
        if let Some(SizeValue::Px(_)) = width
            && needs <= captured * NEAR_FIT
        {
            self.orig
                .entry((path.to_vec(), Axis::W))
                .or_insert(SizeValue::Px(captured));
            self.set(path, Axis::W, SizeValue::Hug, None);
            self.a.fit.widened.insert(path.to_vec(), [needs, captured]);
        } else {
            self.a.fit.widened.remove(path);
            self.a.fit.max_lines.insert(path.to_vec(), lines);
            self.a.fit.clipped.insert(path.to_vec(), [needs, captured]);
        }
        self.cache = None;
    }

    fn recheck_wrapped(&mut self) -> Result<(), String> {
        let wrapped = std::mem::take(&mut self.a.fit.wrapped);
        let taller = std::mem::take(&mut self.a.fit.taller);
        for path in wrapped.keys().chain(taller.keys()) {
            self.held.remove(path);
        }
        self.cache = None;
        let kept = |log: &FitLog| (log.widened.len(), log.clipped.len());
        for _ in 0..ROUNDS {
            let before = kept(&self.a.fit);
            self.hold_wrapped()?;
            if kept(&self.a.fit) == before {
                break;
            }
        }
        Ok(())
    }

    fn grow_boxes(&mut self) -> Result<(), String> {
        let texts: Vec<Path> = self.a.fit.height_exempt.iter().cloned().collect();
        let around: BTreeSet<Path> = texts
            .iter()
            .flat_map(|p| (1..p.len()).map(|n| p[..n].to_vec()))
            .collect();
        if around.is_empty() {
            return Ok(());
        }
        let held = std::mem::take(&mut self.held);
        self.cache = None;
        let done = self.grow_around(&around);
        self.held = held;
        self.cache = None;
        done
    }

    fn grow_around(&mut self, around: &BTreeSet<Path>) -> Result<(), String> {
        let depth = around.iter().map(Vec::len).max().unwrap_or(0);
        for _ in 0..=depth {
            let lay = self.measure()?;
            let full: Vec<(Path, f64)> = around
                .iter()
                .filter_map(|p| Some((p.clone(), self.outgrown(&lay, p)?)))
                .collect();
            if full.is_empty() {
                break;
            }
            for (path, needs) in full {
                self.grow(&path, needs);
            }
        }
        Ok(())
    }

    fn outgrown(&self, lay: &Lay, path: &[usize]) -> Option<f64> {
        let container = &self.a.containers[*self.index.get(path)?];
        let size = self.size(path)?;
        if size.h == Some(SizeValue::Hug) && size.max_h.is_none() {
            return None;
        }
        let (got, want) = (lay.get(path)?, self.captured(path)?);
        let bottom = |of: &dyn Fn(&[usize]) -> Option<[f64; 4]>| {
            (0..container.child_sizes.len())
                .filter_map(|k| {
                    let mut child = path.to_vec();
                    child.push(k);
                    of(&child).map(|b| b[1] + b[3])
                })
                .fold(f64::MIN, f64::max)
        };
        let drawn = bottom(&|p| lay.get(p).copied()) - (got[1] + got[3]);
        let captured = bottom(&|p| self.captured(p)) - (want[1] + want[3]);
        if container.scroll.is_some() && captured >= DEFAULT_LINE {
            return None;
        }
        let padding = node_at(&self.a.tree, path)?
            .element
            .style
            .padding
            .map_or(0.0, |p| p[2]);
        let limit = captured.max(-padding);
        (drawn > limit + HUG_EPS).then(|| got[3] + drawn - limit)
    }

    fn grow(&mut self, path: &[usize], needs: f64) {
        if let Some(mode) = self.mode(path, Axis::H) {
            self.orig.entry((path.to_vec(), Axis::H)).or_insert(mode);
        }
        let Some(&i) = self.index.get(path) else {
            return;
        };
        let container = &mut self.a.containers[i];
        container.scroll = None;
        let value = if container.layout.mode == LayoutMode::None {
            SizeValue::Px(needs)
        } else {
            SizeValue::Hug
        };
        self.set(path, Axis::H, value, None);
    }

    fn widen_controls(&mut self) -> Result<(), String> {
        let unknown: BTreeSet<Path> = self
            .a
            .fit
            .missing_fonts
            .values()
            .flatten()
            .cloned()
            .collect();
        let controls: Vec<Path> = unknown
            .iter()
            .filter(|p| self.a.fit.max_lines.contains_key(*p))
            .cloned()
            .collect();
        if controls.is_empty() {
            return Ok(());
        }
        let mut needs = self.natural()?;
        let missing: Vec<Path> = unknown.into_iter().collect();
        needs.extend(text_widths(self.a, &missing, self.env)?);
        let before = self.measure()?;
        let mut tight: Vec<(f64, Path)> = Vec::new();
        for path in controls {
            let (Some(got), Some(want), Some(need)) =
                (before.get(&path), self.captured(&path), needs.get(&path))
            else {
                continue;
            };
            if got[2] >= need - SQUEEZE_EPS {
                self.a.fit.max_lines.remove(&path);
            } else if *need <= want[2] * NEAR_FIT {
                tight.push((need - got[2], path));
            }
        }
        tight.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let mut taken: Taken = BTreeMap::new();
        let mut widened: BTreeMap<Path, Widened> = BTreeMap::new();
        for (extra, path) in tight {
            let Some(claims) = self.claim(&before, &needs, &taken, &path, extra) else {
                continue;
            };
            let Some(size) = self.size(&path).cloned() else {
                continue;
            };
            for (at, more) in &claims {
                *taken.entry(at.clone()).or_insert(0.0) += more;
            }
            self.set(&path, Axis::W, SizeValue::Hug, None);
            widened.insert(path, Widened { size, claims });
        }
        let layouts: Spaces = self
            .a
            .containers
            .iter()
            .map(|c| (c.path.clone(), (c.layout.clone(), c.spacers.clone())))
            .collect();
        self.make_room(&before, &layouts, &taken);
        while !widened.is_empty() {
            let after = self.measure()?;
            let short = widened.keys().filter(|p| {
                let drawn = after.get(*p).map_or(0.0, |b| b[2]);
                needs.get(*p).is_some_and(|need| drawn < need - SQUEEZE_EPS)
            });
            let blamed: BTreeSet<Path> = self
                .displaced(&before, &after, &needs)
                .iter()
                .flat_map(|p| nearest(p, &widened))
                .chain(short.cloned())
                .collect();
            if blamed.is_empty() {
                break;
            }
            for path in blamed {
                let Some(undo) = widened.remove(&path) else {
                    continue;
                };
                for (at, more) in &undo.claims {
                    *taken.entry(at.clone()).or_insert(0.0) -= more;
                }
                if let Some(slot) = self.size_mut(&path) {
                    *slot = undo.size;
                }
            }
            self.make_room(&before, &layouts, &taken);
        }
        for (path, done) in widened {
            self.a.fit.max_lines.remove(&path);
            if let Some(was) = done.size.w {
                self.orig.entry((path, Axis::W)).or_insert(was);
            }
        }
        for (path, (was, spacers)) in &layouts {
            self.note_room(path, was, spacers);
        }
        Ok(())
    }

    fn note_room(&mut self, path: &Path, was: &Layout, spacers: &[Spacer]) {
        let Some(&i) = self.index.get(path) else {
            return;
        };
        for (k, (old, new)) in spacers
            .iter()
            .zip(&self.a.containers[i].spacers)
            .enumerate()
        {
            if let (Some(SizeValue::Px(a)), Some(SizeValue::Px(b))) = (&old.size.w, &new.size.w)
                && a != b
            {
                self.a.fit.spacers.insert((path.clone(), k), [*a, *b]);
            }
        }
        let now = &self.a.containers[i].layout;
        if let (Some(Dim::Px(old)), Some(Dim::Px(new))) = (&was.gap, &now.gap)
            && old != new
        {
            self.a
                .fit
                .gaps
                .entry(path.clone())
                .and_modify(|g| g[1] = *new)
                .or_insert([*old, *new]);
        }
        if let (Some(Padding::Sides(old)), Some(Padding::Sides(new))) = (&was.padding, &now.padding)
        {
            for (k, side) in [(3, "left"), (1, "right")] {
                if let (Dim::Px(a), Dim::Px(b)) = (&old[k], &new[k])
                    && a != b
                {
                    self.a.fit.paddings.insert((path.clone(), side), [*a, *b]);
                }
            }
        }
    }

    fn free_sides(&self, path: &[usize], layout: &Layout) -> [f64; 2] {
        let styled = node_at(&self.a.tree, path).and_then(|n| n.element.style.padding);
        let (Some(styled), Some(Padding::Sides(sides))) = (styled, &layout.padding) else {
            return [0.0; 2];
        };
        [3, 1].map(|k| match &sides[k] {
            Dim::Px(v) => (v - styled[k]).max(0.0),
            Dim::Token(_) => 0.0,
        })
    }

    fn free_gap(&self, path: &[usize], layout: &Layout) -> f64 {
        let (LayoutMode::Row, Some(Dim::Px(gap))) = (layout.mode, &layout.gap) else {
            return 0.0;
        };
        let styled = node_at(&self.a.tree, path)
            .and_then(|n| n.element.style.gap)
            .unwrap_or(0.0);
        (gap - styled.max(KEPT_GAP)).max(0.0) * self.gap_count(path)
    }

    fn gap_count(&self, path: &[usize]) -> f64 {
        let spacers = self
            .index
            .get(path)
            .map_or(0, |i| self.a.containers[*i].spacers.len());
        (self.kids(path).len().saturating_sub(1) + spacers) as f64
    }

    fn free_spacers(&self, path: &[usize], layout: &Layout, spacers: &[Spacer]) -> Vec<f64> {
        let styled = node_at(&self.a.tree, path)
            .and_then(|n| n.element.style.gap)
            .unwrap_or(0.0);
        let around = match (layout.mode, &layout.gap) {
            (LayoutMode::Row, Some(Dim::Px(gap))) => 2.0 * gap.min(styled.max(KEPT_GAP)),
            (LayoutMode::Row, _) => 0.0,
            _ => return vec![0.0; spacers.len()],
        };
        let kept = (styled.max(KEPT_GAP) - around).max(0.0);
        spacers
            .iter()
            .map(|s| match s.size.w {
                Some(SizeValue::Px(v)) => (v - kept).max(0.0),
                _ => 0.0,
            })
            .collect()
    }

    fn pinned_hug(&self, path: &[usize]) -> bool {
        matches!(self.mode(path, Axis::W), Some(SizeValue::Px(_)))
            && self.orig.get(&(path.to_vec(), Axis::W)) == Some(&SizeValue::Hug)
    }

    fn make_room(&mut self, before: &Lay, layouts: &Spaces, taken: &Taken) {
        for ((path, give), more) in taken {
            if *give == Give::Free {
                self.use_free_space(path, layouts, *more);
            } else if self.index.contains_key(path)
                && self.pinned_hug(path)
                && let Some(was) = before.get(path)
            {
                let width = if *more > SQUEEZE_EPS {
                    ((was[2] + more + SNAP) * 100.0).ceil() / 100.0
                } else {
                    was[2]
                };
                self.set(path, Axis::W, SizeValue::Px(width), None);
            }
        }
    }

    fn use_free_space(&mut self, path: &Path, layouts: &Spaces, more: f64) {
        let (Some(&i), Some((was, spaced))) = (self.index.get(path), layouts.get(path)) else {
            return;
        };
        let mut layout = was.clone();
        let mut spacers = spaced.clone();
        let mut more = more;
        for (spacer, free) in spacers.iter_mut().zip(self.free_spacers(path, was, spaced)) {
            if let Some(SizeValue::Px(v)) = &mut spacer.size.w
                && more > SQUEEZE_EPS
                && free > 0.0
            {
                let used = (more + SNAP).min(free);
                *v = (((*v - used) * 100.0).floor() / 100.0).max(0.0);
                more -= used;
            }
        }
        if more > SQUEEZE_EPS {
            let sides = self.free_sides(path, was);
            let around = sides[0] + sides[1];
            let from_sides = (more + SNAP).min(around);
            if let Some(Padding::Sides(all)) = &mut layout.padding
                && around > 0.0
            {
                for (k, free) in [3, 1].into_iter().zip(sides) {
                    if let Dim::Px(v) = &mut all[k]
                        && free > 0.0
                    {
                        *v = ((*v - from_sides * free / around) * 100.0).floor() / 100.0;
                    }
                }
            }
            let rest = more - from_sides;
            let gaps = self.gap_count(path);
            if let Some(Dim::Px(gap)) = &mut layout.gap
                && rest > 0.0
                && gaps > 0.0
            {
                *gap = ((*gap - (rest + SNAP) / gaps) * 100.0).floor() / 100.0;
            }
        }
        self.a.containers[i].layout = layout;
        self.a.containers[i].spacers = spacers;
        self.cache = None;
    }

    fn claim(
        &self,
        lay: &Lay,
        needs: &BTreeMap<Path, f64>,
        taken: &Taken,
        path: &[usize],
        extra: f64,
    ) -> Option<Claims> {
        let (_, parent) = path.split_last()?;
        let container = &self.a.containers[*self.index.get(parent)?];
        let given = |p: &[usize], give: Give| taken.get(&(p.to_vec(), give)).copied();
        let width = |p: &[usize]| {
            let more = given(p, Give::Width).unwrap_or(0.0);
            lay.get(p).map_or(0.0, |b| b[2] + more)
        };
        let [left, right] = self.sides(parent);
        let freed = given(parent, Give::Free).unwrap_or(0.0);
        let inner = width(parent) - left - right + freed;
        let own = width(path) + extra;
        let used = match container.layout.mode {
            LayoutMode::Column => own,
            LayoutMode::Row if scrolls_sideways(container) => 0.0,
            LayoutMode::Row | LayoutMode::Wrap => {
                let kids = self.kids(parent);
                let spare = kids
                    .iter()
                    .filter(|k| *k != path && self.mode(k, Axis::W) == Some(SizeValue::Fill))
                    .map(|k| width(k) - self.least(lay, needs, k))
                    .collect::<Vec<f64>>();
                let give = spare.iter().copied().fold(f64::MAX, f64::min);
                let all: f64 = kids.iter().map(|k| width(k)).sum();
                let spaced: f64 = container
                    .spacers
                    .iter()
                    .map(|s| match s.size.w {
                        Some(SizeValue::Px(v)) => v,
                        _ => 0.0,
                    })
                    .sum();
                let gaps = self.gap(lay, parent) * self.gap_count(parent) + spaced;
                let free = if spare.is_empty() {
                    0.0
                } else {
                    give.max(0.0) * spare.len() as f64
                };
                all + extra + gaps - free
            }
            LayoutMode::Grid => {
                let columns = f64::from(container.layout.columns.unwrap_or(1).max(1));
                own * columns + self.gap(lay, parent) * (columns - 1.0)
            }
            LayoutMode::None => {
                let (me, home) = (lay.get(path)?, lay.get(parent)?);
                let end = me[0] + own;
                let covers = self.kids(parent).iter().any(|k| {
                    k != path
                        && lay.get(k).is_some_and(|o| {
                            o[0] >= me[0] + me[2] - HUG_EPS
                                && end > o[0]
                                && o[1] < me[1] + me[3]
                                && me[1] < o[1] + o[3]
                        })
                });
                if covers {
                    return None;
                }
                end - home[0] - left
            }
        };
        let mut claims = vec![((path.to_vec(), Give::Width), extra)];
        let mut lack = used - inner;
        if lack > SQUEEZE_EPS
            && matches!(container.layout.mode, LayoutMode::Row | LayoutMode::Column)
        {
            let [a, b] = self.free_sides(parent, &container.layout);
            let spacers = self.free_spacers(parent, &container.layout, &container.spacers);
            let free =
                a + b + self.free_gap(parent, &container.layout) + spacers.iter().sum::<f64>()
                    - freed;
            let used = lack.min(free);
            if used > SQUEEZE_EPS {
                claims.push(((parent.to_vec(), Give::Free), used));
                lack -= used;
            }
        }
        if lack > SQUEEZE_EPS {
            let hugs = self.mode(parent, Axis::W) == Some(SizeValue::Hug);
            if parent.is_empty() || !(hugs || self.pinned_hug(parent)) {
                return None;
            }
            claims.extend(self.claim(lay, needs, taken, parent, lack)?);
        }
        Some(claims)
    }

    fn kids(&self, path: &[usize]) -> Vec<Path> {
        let count = self
            .index
            .get(path)
            .map_or(0, |i| self.a.containers[*i].child_sizes.len());
        (0..count)
            .map(|k| {
                let mut child = path.to_vec();
                child.push(k);
                child
            })
            .collect()
    }

    fn sides(&self, path: &[usize]) -> [f64; 2] {
        let styled = node_at(&self.a.tree, path)
            .and_then(|n| n.element.style.padding)
            .unwrap_or([0.0; 4]);
        let px = |d: &Dim, or: f64| match d {
            Dim::Px(v) => *v,
            Dim::Token(_) => or,
        };
        let padding = self
            .index
            .get(path)
            .and_then(|i| self.a.containers[*i].layout.padding.as_ref());
        match padding {
            None => [0.0; 2],
            Some(Padding::All(d)) => [px(d, styled[3]), px(d, styled[1])],
            Some(Padding::Sides(s)) => [px(&s[3], styled[3]), px(&s[1], styled[1])],
        }
    }

    fn gap(&self, lay: &Lay, path: &[usize]) -> f64 {
        let gap = self
            .index
            .get(path)
            .and_then(|i| self.a.containers[*i].layout.gap.as_ref());
        match gap {
            None => 0.0,
            Some(Dim::Px(v)) => *v,
            Some(Dim::Token(_)) => {
                let mut spans: Vec<[f64; 2]> = self
                    .kids(path)
                    .iter()
                    .filter_map(|k| lay.get(k).map(|b| [b[0], b[0] + b[2]]))
                    .collect();
                spans.sort_by(|a, b| a[0].total_cmp(&b[0]));
                spans
                    .windows(2)
                    .map(|w| w[1][0] - w[0][1])
                    .filter(|g| *g >= 0.0)
                    .reduce(f64::min)
                    .unwrap_or(0.0)
            }
        }
    }

    fn least(&self, lay: &Lay, needs: &BTreeMap<Path, f64>, path: &[usize]) -> f64 {
        let drawn = lay.get(path).map_or(0.0, |b| b[2]);
        if let Some(need) = needs.get(path) {
            return need.min(drawn);
        }
        let Some(&i) = self.index.get(path) else {
            return drawn;
        };
        if matches!(self.mode(path, Axis::W), Some(SizeValue::Px(_))) {
            return drawn;
        }
        let kids = self.kids(path);
        let widths = kids.iter().map(|k| self.least(lay, needs, k));
        let inside = match self.a.containers[i].layout.mode {
            LayoutMode::Column => widths.fold(0.0, f64::max),
            LayoutMode::Row => {
                widths.sum::<f64>() + self.gap(lay, path) * kids.len().saturating_sub(1) as f64
            }
            _ => return drawn,
        };
        let [left, right] = self.sides(path);
        (inside + left + right).min(drawn)
    }

    fn displaced(&self, before: &Lay, after: &Lay, needs: &BTreeMap<Path, f64>) -> Vec<Path> {
        let past = |lay: &Lay, path: &[usize], parent: &[usize]| {
            let (b, home) = (lay.get(path)?, lay.get(parent)?);
            let [left, right] = self.sides(parent);
            let end = b[0] + b[2] - (home[0] + home[2] - right);
            Some(end.max(home[0] + left - b[0]).max(0.0))
        };
        after
            .iter()
            .filter(|(path, now)| {
                let (Some(was), Some((_, parent))) = (before.get(*path), path.split_last()) else {
                    return false;
                };
                let squeezed = needs
                    .get(*path)
                    .is_some_and(|need| now[2] < need.min(was[2]) - SQUEEZE_EPS);
                let sideways = self
                    .index
                    .get(parent)
                    .is_some_and(|i| scrolls_sideways(&self.a.containers[*i]));
                let left_home = !sideways
                    && past(after, path, parent)
                        .zip(past(before, path, parent))
                        .is_some_and(|(now, was)| now > was + PAST_EPS);
                squeezed || left_home
            })
            .map(|(path, _)| path.clone())
            .collect()
    }

    fn drawn_line(&self, path: &[usize]) -> Option<f64> {
        match self.a.styles.get(path)?.typography.as_ref()? {
            TextStyleValue::Inline(t) => t.line_height,
            TextStyleValue::Token(_) => None,
        }
    }

    fn fills_its_longest_line(&self, path: &Path, line: f64) -> Result<bool, String> {
        let Some(node) = node_at(&self.a.tree, path) else {
            return Ok(false);
        };
        let Some(b) = node.element.bounds else {
            return Ok(false);
        };
        let sides = node.element.style.padding.map_or(0.0, |p| p[1] + p[3]);
        let inner = b[2] - sides;
        let spare = if is_inline(node) { sides } else { 0.0 };
        let mut plain = self.a.clone();
        if let Some(s) = plain.styles.get_mut(path) {
            s.fill = None;
            s.stroke = None;
            s.radius = None;
            s.effects = Vec::new();
            s.shadow_unknown = false;
        }
        let room = Room::UpTo(inner + spare + LINE_FIT);
        let drawn = text_boxes(&plain, &[(path.clone(), room)], self.env)?;
        Ok(drawn
            .get(path)
            .is_some_and(|d| d[1] >= line * 1.5 && d[0] >= inner - LINE_FIT))
    }

    fn hold_wrapped(&mut self) -> Result<(), String> {
        let lay = self.measure()?;
        let natural = self.natural()?;
        let tight: Vec<(Path, Room)> = natural
            .iter()
            .filter(|(path, _)| {
                !self.held.contains(*path) && !self.a.fit.clipped.contains_key(*path)
            })
            .filter_map(|(path, needs)| {
                let got = lay.get(path)?[2];
                (got < needs - SQUEEZE_EPS).then(|| (path.clone(), Room::Exactly(got)))
            })
            .collect();
        for (path, needs) in text_boxes(self.a, &tight, self.env)? {
            let (Some(want), Some(node)) = (self.captured(&path), node_at(&self.a.tree, &path))
            else {
                continue;
            };
            let Some(line) = line_height(&node.element) else {
                continue;
            };
            let bare = shape_of(self.a, node, None) == Shape::Text;
            let room = if bare {
                content_height(&node.element)
            } else {
                want[3]
            };
            let content = content_height(&node.element);
            let painted = paints_box(&self.a.styles, &path);
            let estimated = node.element.style.line_height.is_none();
            let one_line = content + WRAP_SLACK < line * 2.0;
            let slack = if !one_line && (painted || estimated) {
                line * 0.5
            } else {
                WRAP_SLACK
            };
            if needs[1] - room <= slack {
                continue;
            }
            let text = needs[1] - (room - content);
            let glyphs = node.element.style.font_size.map(|s| s * GLYPH_BOX);
            let lines = (text / self.drawn_line(&path).unwrap_or(line)).round();
            let holds = |count: f64| {
                glyphs.is_some_and(|g| content + WRAP_SLACK >= (count - 1.0) * line + g)
            };
            let far = natural[&path] > want[2] * NEAR_FIT;
            let inline = holds(2.0)
                && ((far && (bare || is_inline(node)))
                    || (one_line && self.fills_its_longest_line(&path, line)?));
            if inline && holds(lines) {
                continue;
            }
            if estimated && lines > 1.0 && glyphs.is_some_and(|g| content / lines >= g) {
                self.a.fit.taller.insert(path.clone(), [text, content]);
                self.held.insert(path);
                self.cache = None;
            } else if painted && one_line && !inline {
                self.keep_control(&path, natural[&path], want[2], 1);
            } else {
                self.a
                    .fit
                    .wrapped
                    .insert(path.clone(), [natural[&path], want[2]]);
                self.held.insert(path);
                self.cache = None;
            }
        }
        Ok(())
    }

    fn restore(&mut self) -> Result<(), String> {
        let lay = self.measure()?;
        let mut base = self.mismatches(&lay);

        let hugs: Vec<Change> = self
            .suspects
            .iter()
            .filter_map(|key| {
                self.orig.get(key).map(|v| Change {
                    path: key.0.clone(),
                    axis: key.1,
                    value: v.clone(),
                    max: None,
                })
            })
            .collect();
        for c in self.batch(hugs, &mut base)? {
            self.orig.remove(&(c.path, c.axis));
        }
        self.suspects.clear();

        let fills = self.fill_candidates();
        let changes: Vec<Change> = fills
            .iter()
            .map(|(p, a, _)| Change {
                path: p.clone(),
                axis: *a,
                value: SizeValue::Fill,
                max: None,
            })
            .collect();
        for c in self.batch(changes, &mut base)? {
            let was = fills
                .iter()
                .find(|(p, a, _)| *p == c.path && *a == c.axis)
                .map_or(0.0, |f| f.2);
            self.orig
                .entry((c.path, c.axis))
                .or_insert(SizeValue::Px(was));
        }

        let maxes = self.max_candidates();
        let changes: Vec<Change> = maxes
            .iter()
            .map(|(p, a, m)| Change {
                path: p.clone(),
                axis: *a,
                value: SizeValue::Fill,
                max: Some(*m),
            })
            .collect();
        self.batch(changes, &mut base)?;
        Ok(())
    }

    fn fill_candidates(&self) -> Vec<(Path, Axis, f64)> {
        let mut out = Vec::new();
        for (parent, &i) in &self.index {
            let Some(axis) = self.main_axis(parent) else {
                continue;
            };
            if !parent.is_empty() && self.mode(parent, axis) == Some(SizeValue::Hug) {
                continue;
            }
            let container = &self.a.containers[i];
            let sizes = &container.child_sizes;
            let pick = |s: &Size| match axis {
                Axis::W => s.w.clone(),
                Axis::H => s.h.clone(),
            };
            if sizes.len() < 2
                || sizes.iter().any(|s| pick(s) == Some(SizeValue::Fill))
                || container
                    .spacers
                    .iter()
                    .any(|s| pick(&s.size) == Some(SizeValue::Fill))
            {
                continue;
            }
            let mut px: Vec<(Path, f64)> = Vec::new();
            for (k, s) in sizes.iter().enumerate() {
                let Some(SizeValue::Px(v)) = pick(s) else {
                    continue;
                };
                let mut p = parent.clone();
                p.push(k);
                px.push((p, v));
            }
            let alone: Vec<&(Path, f64)> = px
                .iter()
                .filter(|(_, v)| px.iter().filter(|(_, o)| (o - v).abs() <= 0.01).count() == 1)
                .collect();
            let largest = alone.iter().map(|(_, v)| *v).fold(0.0, f64::max);
            let large: Vec<&(Path, f64)> = alone
                .into_iter()
                .filter(|(_, v)| *v >= largest / SHARE - 0.01)
                .collect();
            let picked = if large.iter().all(|(p, _)| self.is_text_leaf(p)) {
                large.iter().max_by(|x, y| x.1.total_cmp(&y.1))
            } else {
                large.iter().min_by(|x, y| x.1.total_cmp(&y.1))
            };
            let Some((p, v)) = picked else {
                continue;
            };
            if self.orig.contains_key(&(p.clone(), axis))
                || (axis == Axis::W && self.a.fit.text_fixed.contains(p))
            {
                out.push((p.clone(), axis, *v));
            }
        }
        out
    }

    fn max_candidates(&self) -> Vec<(Path, Axis, f64)> {
        let mut out = Vec::new();
        for ((path, axis), was) in &self.orig {
            if *was != SizeValue::Hug {
                continue;
            }
            let Some(SizeValue::Px(v)) = self.mode(path, *axis) else {
                continue;
            };
            let Some((last, parent)) = path.split_last() else {
                continue;
            };
            let Some(&pi) = self.index.get(parent) else {
                continue;
            };
            let container = &self.a.containers[pi];
            let cross = self.main_axis(parent).is_some_and(|m| m != *axis);
            let leading = matches!(container.layout.align, Some(Align::Start | Align::Stretch));
            let boxed = node_at(&self.a.tree, path).is_some_and(|n| !n.children.is_empty());
            let stretched = container.child_sizes.iter().enumerate().any(|(k, s)| {
                k != *last
                    && match axis {
                        Axis::W => s.w == Some(SizeValue::Fill),
                        Axis::H => s.h == Some(SizeValue::Fill),
                    }
            });
            let Some(pb) = self.captured(parent) else {
                continue;
            };
            let room = pb[2 + axis.index()];
            if cross
                && leading
                && boxed
                && stretched
                && v >= CAP_SHARE * room
                && room > v + self.tol_size * 2.0
            {
                out.push((path.clone(), *axis, v));
            }
        }
        out
    }

    fn describe(&self, path: &[usize], axis: Axis) -> String {
        match self.mode(path, axis) {
            Some(SizeValue::Px(v)) => number(v),
            Some(SizeValue::Fill) => {
                let max = self.size(path).and_then(|s| match axis {
                    Axis::W => s.max_w.clone(),
                    Axis::H => s.max_h.clone(),
                });
                match max {
                    Some(Dim::Px(m)) => format!("fill, max {}", number(m)),
                    _ => "fill".to_string(),
                }
            }
            Some(SizeValue::Hug) => "hug".to_string(),
            _ => String::new(),
        }
    }

    fn root_ok(&self, lay: &Lay) -> Result<(), String> {
        let (Some(got), Some(want)) = (lay.get(&Vec::new()), self.captured(&[])) else {
            return Err("the probe screen has no root box".to_string());
        };
        if (got[2] - want[2]).abs() > self.tol_size || (got[3] - want[3]).abs() > self.tol_size {
            return Err(format!(
                "the laid-out root is {}x{} but the capture's is {}x{}",
                got[2], got[3], want[2], want[3]
            ));
        }
        Ok(())
    }

    fn run(&mut self, probes: Vec<Probe>) {
        let mut why = String::new();
        let mut ready = false;
        for p in probes {
            self.probe = p;
            self.cache = None;
            match self.measure() {
                Ok(lay) => match self.root_ok(&lay) {
                    Ok(()) => {
                        ready = true;
                        break;
                    }
                    Err(e) => why = e,
                },
                Err(e) => why = e,
            }
        }
        if !ready {
            self.give_up(format!("sizes were not checked against a layout: {why}"));
            return;
        }
        let mut failed = false;
        for axis in [Axis::W, Axis::H] {
            if axis == Axis::H
                && let Err(e) = self.hold_wrapped()
            {
                self.give_up(format!("wrapped text was not checked: {e}"));
            }
            match self.fit_axis(axis) {
                Ok(stuck) if stuck.is_empty() => {}
                Ok(stuck) => self.give_up(format!(
                    "the pass reached its limit of {ROUNDS} rounds while {} sizes were still changing at {}",
                    axis.letter(),
                    self.names(&stuck)
                )),
                Err(e) => {
                    self.give_up(format!("sizes were not fully checked: {e}"));
                    failed = true;
                    break;
                }
            }
        }
        if !failed {
            match self.settle() {
                Ok(stuck) if stuck.is_empty() => {}
                Ok(stuck) => self.give_up(format!(
                    "the pass reached its limit of {ROUNDS} rounds while positions were still drifting at {}",
                    self.names(&stuck)
                )),
                Err(e) => self.give_up(format!("positions were not fully checked: {e}")),
            }
            if let Err(e) = self.absorb() {
                self.give_up(format!("gaps were not fully checked: {e}"));
            }
            if let Err(e) = self.restore() {
                self.give_up(format!("restoring hug and fill sizes failed: {e}"));
            }
            if let Err(e) = self.recheck_wrapped() {
                self.give_up(format!("wrapped text was not checked: {e}"));
            }
            let untried = std::mem::take(&mut self.untried);
            if !untried.is_empty() {
                self.give_up(format!(
                    "restoring hug and fill sizes stopped after {TRIALS} extra trials, so a fixed size may remain at {}",
                    self.names(&untried)
                ));
            }
            match self.measure() {
                Ok(lay) => {
                    let bad: Vec<Path> = self.mismatches(&lay).into_iter().collect();
                    if !bad.is_empty() {
                        self.give_up(format!(
                            "{} nodes still differ from the capture after fitting: {}",
                            bad.len(),
                            self.names(&bad)
                        ));
                    }
                    let blind: Vec<Path> = self
                        .ids
                        .keys()
                        .filter(|p| self.captured(p).is_none() || !lay.contains_key(*p))
                        .cloned()
                        .collect();
                    for path in blind {
                        self.a.fit.gave_up.push(GaveUp {
                            path: Some(path),
                            reason: "it has no box to compare, so its size was not checked"
                                .to_string(),
                        });
                    }
                }
                Err(e) => self.give_up(format!("the final check failed: {e}")),
            }
        }
        if let Err(e) = self.grow_boxes() {
            self.give_up(format!(
                "boxes around text in a missing font were not checked: {e}"
            ));
        }
        if let Err(e) = self.widen_controls() {
            self.give_up(format!("labels in a missing font were not checked: {e}"));
        }
        let mut fitted = Vec::new();
        for ((path, axis), was) in &self.orig {
            let now = self.describe(path, *axis);
            let was = match was {
                SizeValue::Hug => "hug".to_string(),
                SizeValue::Fill => "fill".to_string(),
                SizeValue::Px(v) => number(*v),
                _ => continue,
            };
            if now != was {
                fitted.push(Fitted {
                    path: path.clone(),
                    axis: axis.letter(),
                    was,
                    now,
                });
            }
        }
        fitted.sort_by_key(|f| (self.id(&f.path), f.axis));
        self.a.fit.fitted.extend(fitted);
    }

    fn give_up(&mut self, reason: String) {
        self.a.fit.gave_up.push(GaveUp { path: None, reason });
    }
}

pub fn refit(a: &mut Analysis, ctx: &AnalyseCtx, env: &FitEnv) {
    fit_sizes(a, ctx, env);
}

pub(crate) fn fit_sizes(a: &mut Analysis, ctx: &AnalyseCtx, env: &FitEnv) {
    mark_fonts(a, ctx);
    a.fit.wrapped.clear();
    a.fit.clipped.clear();
    a.fit.taller.clear();
    let empty = MemoryAssets::new(BTreeMap::new());
    let assets: &dyn Assets = env.assets.unwrap_or(&empty);
    let ids: BTreeMap<Path, String> = assign(a, None, "")
        .into_iter()
        .map(|(p, e)| (p, e.id))
        .collect();
    let index: BTreeMap<Path, usize> = a
        .containers
        .iter()
        .enumerate()
        .map(|(i, c)| (c.path.clone(), i))
        .collect();
    let mut probes = Vec::new();
    let viewport_fits = |d: &DeviceProfile| {
        (d.width - a.viewport[0]).abs() <= 0.5 && (d.height - a.viewport[1]).abs() <= 0.5
    };
    if let Some(d) = env.device.clone()
        && viewport_fits(&d)
    {
        probes.push(Probe::new(env.fonts, d));
    }
    probes.push(Probe::new(env.fonts, synthetic_device(a)));
    let first = probes[0].clone();
    let held: BTreeSet<Path> = a.fit.height_exempt.clone();
    let mut fitter = Fitter {
        a,
        probe: first,
        assets,
        ids,
        index,
        orig: BTreeMap::new(),
        suspects: BTreeSet::new(),
        held,
        natural: None,
        barred: BTreeSet::new(),
        env,
        trials: TRIALS,
        untried: Vec::new(),
        tol_size: ctx.tolerances.size,
        tol_pos: ctx.tolerances.position,
        cache: None,
        layouts: 0,
    };
    fitter.run(probes);
    let layouts = fitter.layouts;
    a.fit.layouts = layouts;
}
