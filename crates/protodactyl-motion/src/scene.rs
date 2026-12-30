use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

use protodactyl_layout::{LayoutBox, LayoutTree};
use protodactyl_model::{
    Assets, Easing, EnterKind, LoopKind, LoopMotion, NodeKind, Platform, PressKind, ResolvedEffect,
    ResolvedNode, ResolvedPaint, ResolvedScreen, Result,
};
use protodactyl_render::layer::{LayerSource, render_chrome, render_layer};
use protodactyl_text::FontSet;

use crate::ops::{
    Clip, IDENTITY, Ink, Matrix, Op, Raster, Rect, center, concat, fill, group, rotate_about,
    scale_about, span, translate,
};

const RUN_HEIGHT: f64 = 1600.0;
const ENTER_TRAVEL: f64 = 32.0;
const PRESS_IN: f64 = 90.0;
const PRESS_OUT: f64 = 220.0;
const RIPPLE_MS: f64 = 380.0;
const BAR_HOLD: f64 = 700.0;
const BAR_FADE: f64 = 300.0;

#[derive(Debug, Clone, Copy)]
pub struct Enter {
    kind: EnterKind,
    delay: f64,
    duration: f64,
    easing: Easing,
}

#[derive(Debug)]
pub struct Scroller {
    pub content: (f64, f64),
    pub start: (f64, f64),
}

#[derive(Debug)]
pub struct Part {
    id: String,
    rect: Rect,
    radii: [f64; 4],
    parent: Clip,
    opacity: f64,
    clip: bool,
    blur: Option<f64>,
    pub enter: Option<Enter>,
    repeat: Option<LoopMotion>,
    press: Option<PressKind>,
    ink: Option<Ink>,
    scroller: Option<Scroller>,
    under: Vec<Item>,
    own: Vec<Item>,
    items: Vec<Item>,
}

#[derive(Debug)]
pub enum Item {
    Raster(Arc<Raster>),
    Part(Box<Part>),
}

#[derive(Debug, Clone, Copy)]
pub struct Touch {
    pub at: (f64, f64),
    pub down: f64,
    pub up: Option<f64>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Offset {
    pub x: f64,
    pub y: f64,
    pub moved: Option<f64>,
}

pub type Offsets = BTreeMap<String, Offset>;

pub struct Clock<'a> {
    pub now: f64,
    pub shown: f64,
    pub settled: Option<&'a BTreeSet<String>>,
    pub offsets: Option<&'a Offsets>,
    pub touches: &'a BTreeMap<String, Touch>,
    pub reduced: bool,
}

pub struct Scene {
    pub resolved: ResolvedScreen,
    pub layout: LayoutTree,
    pub scale: f64,
    pub touchable: BTreeSet<String>,
    pub window: Ink,
    pub items: Vec<Item>,
    pub chrome: Option<Arc<Raster>>,
}

impl Scene {
    pub fn build(
        resolved: ResolvedScreen,
        layout: LayoutTree,
        scale: f64,
        touchable: BTreeSet<String>,
        framed: bool,
        fonts: &mut FontSet,
        assets: &dyn Assets,
    ) -> Result<Scene> {
        let items = Builder::new(&resolved, scale, &touchable, assets).whole(&layout, fonts)?;
        let chrome = if framed {
            let source = LayerSource {
                boxes: vec![layout.root.clone()],
                replaced: Vec::new(),
                crop: Some([0.0, 0.0, layout.width, layout.height]),
            };
            let size = |side: f64| ((side * scale).round() as u32).max(1);
            let mut whole = tiny_skia::Pixmap::new(size(layout.width), size(layout.height));
            if let (Some(whole), Some(inner)) = (
                whole.as_mut(),
                render_layer(&resolved.root, source, fonts, assets, scale)?,
            ) {
                whole.draw_pixmap(
                    (inner.x * scale).round() as i32,
                    (inner.y * scale).round() as i32,
                    inner.pixels.as_ref(),
                    &tiny_skia::PixmapPaint::default(),
                    tiny_skia::Transform::identity(),
                    None,
                );
            }
            match whole {
                Some(whole) => Some(Raster::new(render_chrome(&whole, &resolved, fonts, scale)?)),
                None => None,
            }
        } else {
            None
        };
        let dark = resolved
            .mode
            .as_deref()
            .is_some_and(|mode| mode.eq_ignore_ascii_case("dark"));
        let base = if dark {
            Ink::black(1.0)
        } else {
            Ink::white(1.0)
        };
        let window = match resolved.root.fill {
            Some(ResolvedPaint::Color(color)) => {
                let ink = Ink::from(color);
                Ink {
                    a: 1.0,
                    ..base.mix(Ink { a: 1.0, ..ink }, ink.a)
                }
            }
            _ => base,
        };
        Ok(Scene {
            resolved,
            layout,
            scale,
            touchable,
            window,
            items,
            chrome,
        })
    }

    pub fn screen(&self) -> &str {
        &self.resolved.screen
    }

    pub fn bounds(&self) -> Rect {
        [0.0, 0.0, self.layout.width, self.layout.height]
    }

    pub fn style(&self) -> Style {
        Style {
            platform: self.resolved.device.platform,
            window: self.window,
        }
    }

    pub fn find(&self, id: &str) -> Option<&ResolvedNode> {
        fn find<'a>(node: &'a ResolvedNode, id: &str) -> Option<&'a ResolvedNode> {
            if node.id == id {
                return Some(node);
            }
            node.children.iter().find_map(|child| find(child, id))
        }
        find(&self.resolved.root, id)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Style {
    pub platform: Platform,
    pub window: Ink,
}

pub fn overflows(node: &ResolvedNode, layout: &LayoutBox) -> bool {
    node.scroll.is_some()
        && layout.scroll.is_some_and(|extent| {
            extent.content_w > layout.w + 0.5 || extent.content_h > layout.h + 0.5
        })
}

pub fn whole_only(node: &ResolvedNode) -> bool {
    node.effects.iter().any(|effect| {
        matches!(
            effect,
            ResolvedEffect::LayerBlur { .. } | ResolvedEffect::InnerShadow { .. }
        )
    })
}

fn is_shadow(effect: &ResolvedEffect) -> bool {
    matches!(effect, ResolvedEffect::DropShadow { .. })
}

fn casts(node: &ResolvedNode) -> bool {
    node.effects.iter().any(is_shadow)
}

fn backdrop(node: &ResolvedNode) -> Option<f64> {
    node.effects.iter().find_map(|effect| match effect {
        ResolvedEffect::BackgroundBlur { radius } => Some(*radius),
        _ => None,
    })
}

pub fn inherited(node: &ResolvedNode, index: usize) -> Option<Enter> {
    let enter = node.motion?.enter?;
    if enter.stagger == 0 {
        return None;
    }
    let (duration, easing) = enter.timing();
    Some(Enter {
        kind: enter.r#type,
        delay: f64::from(enter.delay) + index as f64 * f64::from(enter.stagger),
        duration: f64::from(duration),
        easing,
    })
}

fn own_enter(node: &ResolvedNode) -> Option<Enter> {
    let enter = node.motion?.enter?;
    if enter.stagger > 0 && !node.children.is_empty() {
        return None;
    }
    let (duration, easing) = enter.timing();
    Some(Enter {
        kind: enter.r#type,
        delay: f64::from(enter.delay),
        duration: f64::from(duration),
        easing,
    })
}

pub fn rect_of(layout: &LayoutBox) -> Rect {
    [layout.x, layout.y, layout.w, layout.h]
}

pub fn radii_of(node: &ResolvedNode, layout: &LayoutBox) -> [f64; 4] {
    let limit = (layout.w.min(layout.h) / 2.0).max(0.0);
    if node.kind == NodeKind::Ellipse {
        return [limit; 4];
    }
    node.radius.map(|radius| radius.clamp(0.0, limit))
}

pub fn clip_of(node: &ResolvedNode, layout: &LayoutBox) -> Clip {
    Clip {
        rect: rect_of(layout),
        radii: radii_of(node, layout),
    }
}

pub fn solid(node: &ResolvedNode) -> Option<Ink> {
    match node.fill {
        Some(ResolvedPaint::Color(color)) => Some(Ink::from(color)),
        _ => None,
    }
}

type Run = Vec<(LayoutBox, Option<ResolvedNode>)>;

pub struct Builder<'a> {
    screen: &'a ResolvedScreen,
    pub nodes: BTreeMap<&'a str, &'a ResolvedNode>,
    scale: f64,
    touchable: &'a BTreeSet<String>,
    assets: &'a dyn Assets,
}

fn index<'a>(node: &'a ResolvedNode, into: &mut BTreeMap<&'a str, &'a ResolvedNode>) {
    into.insert(&node.id, node);
    for child in &node.children {
        index(child, into);
    }
}

impl<'a> Builder<'a> {
    pub fn new(
        screen: &'a ResolvedScreen,
        scale: f64,
        touchable: &'a BTreeSet<String>,
        assets: &'a dyn Assets,
    ) -> Builder<'a> {
        let mut nodes = BTreeMap::new();
        index(&screen.root, &mut nodes);
        Builder {
            screen,
            nodes,
            scale,
            touchable,
            assets,
        }
    }

    pub fn whole(&self, layout: &LayoutTree, fonts: &mut FontSet) -> Result<Vec<Item>> {
        let parent = Clip {
            rect: [0.0, 0.0, layout.width, layout.height],
            radii: [0.0; 4],
        };
        self.subtree(&layout.root, parent, None, fonts)
    }

    pub fn subtree(
        &self,
        layout: &LayoutBox,
        parent: Clip,
        enter: Option<Enter>,
        fonts: &mut FontSet,
    ) -> Result<Vec<Item>> {
        let (mut run, mut items) = (Vec::new(), Vec::new());
        self.emit(layout, parent, enter, &mut run, &mut items, fonts)?;
        self.flush(&mut run, &mut items, fonts)?;
        Ok(items)
    }

    pub fn own(&self, layout: &LayoutBox, fonts: &mut FontSet) -> Result<Vec<Item>> {
        let Some(node) = self.nodes.get(layout.id.as_str()).copied() else {
            return Ok(Vec::new());
        };
        let (mut run, mut items) = (vec![bare(node, layout)], Vec::new());
        self.flush(&mut run, &mut items, fonts)?;
        Ok(items)
    }

    fn moves(&self, node: &ResolvedNode, layout: &LayoutBox) -> bool {
        node.motion.is_some_and(|motion| !motion.is_empty())
            || self.touchable.contains(&node.id)
            || overflows(node, layout)
            || backdrop(node).is_some()
    }

    fn splits(&self, layout: &LayoutBox) -> bool {
        let Some(node) = self.nodes.get(layout.id.as_str()) else {
            return false;
        };
        if !node.visible || node.opacity <= 0.0 {
            return false;
        }
        self.moves(node, layout)
            || (!whole_only(node) && layout.children.iter().any(|child| self.splits(child)))
    }

    fn flush(&self, run: &mut Run, items: &mut Vec<Item>, fonts: &mut FontSet) -> Result<()> {
        if run.is_empty() {
            return Ok(());
        }
        let run = std::mem::take(run);
        let replaced: Vec<&ResolvedNode> =
            run.iter().filter_map(|(_, node)| node.as_ref()).collect();
        let source = LayerSource {
            boxes: run.iter().map(|(layout, _)| layout.clone()).collect(),
            replaced,
            crop: None,
        };
        let layer = render_layer(&self.screen.root, source, fonts, self.assets, self.scale)?;
        if let Some(layer) = layer {
            items.push(Item::Raster(Raster::new(layer)));
        }
        Ok(())
    }

    fn emit(
        &self,
        layout: &LayoutBox,
        parent: Clip,
        enter: Option<Enter>,
        run: &mut Run,
        items: &mut Vec<Item>,
        fonts: &mut FontSet,
    ) -> Result<()> {
        let Some(node) = self.nodes.get(layout.id.as_str()).copied() else {
            return Ok(());
        };
        if !node.visible || node.opacity <= 0.0 {
            return Ok(());
        }
        if enter.is_none() && !self.splits(layout) {
            let top = run.first().map_or(layout.y, |(first, _)| first.y);
            if !run.is_empty() && layout.y + layout.h - top > RUN_HEIGHT {
                self.flush(run, items, fonts)?;
            }
            run.push((layout.clone(), None));
            return Ok(());
        }
        let plain = enter.is_none()
            && !self.moves(node, layout)
            && !node.clip
            && node.scroll.is_none()
            && node.opacity >= 1.0;
        let here = clip_of(node, layout);
        if plain {
            run.push(bare(node, layout));
            for child in &layout.children {
                self.emit(child, here, None, run, items, fonts)?;
            }
            return Ok(());
        }
        self.flush(run, items, fonts)?;
        let motion = node.motion.unwrap_or_default();
        let mut own = Vec::new();
        let mut children = Vec::new();
        let mut under = Vec::new();
        let apart = node.opacity < 1.0 && casts(node);
        if apart {
            let (mut layout, mut shade) = bare(node, layout);
            layout.text = None;
            if let Some(shade) = &mut shade {
                shade.fill = None;
                shade.stroke = None;
                shade.src = None;
                shade.effects.retain(is_shadow);
            }
            self.flush(&mut vec![(layout, shade)], &mut under, fonts)?;
        }
        let lit = |mut entry: (LayoutBox, Option<ResolvedNode>)| {
            if apart && let Some(node) = &mut entry.1 {
                node.effects.retain(|effect| !is_shadow(effect));
            }
            entry
        };
        if whole_only(node) {
            let mut node = node.clone();
            node.opacity = 1.0;
            let mut whole = vec![lit((layout.clone(), Some(node)))];
            self.flush(&mut whole, &mut own, fonts)?;
        } else {
            let mut bare = vec![lit(bare(node, layout))];
            let clips = node.clip || node.scroll.is_some();
            if clips {
                self.flush(&mut bare, &mut own, fonts)?;
            }
            for (index, child) in layout.children.iter().enumerate() {
                self.emit(
                    child,
                    here,
                    inherited(node, index),
                    &mut bare,
                    &mut children,
                    fonts,
                )?;
            }
            self.flush(&mut bare, &mut children, fonts)?;
        }
        items.push(Item::Part(Box::new(Part {
            id: node.id.clone(),
            rect: here.rect,
            radii: here.radii,
            parent,
            opacity: node.opacity,
            clip: node.clip || node.scroll.is_some(),
            blur: backdrop(node),
            enter: enter.or_else(|| own_enter(node)),
            repeat: motion.repeat,
            press: motion.press,
            ink: solid(node),
            scroller: overflows(node, layout)
                .then_some(layout.scroll)
                .flatten()
                .map(|extent| Scroller {
                    content: (extent.content_w, extent.content_h),
                    start: (extent.x, extent.y),
                }),
            under,
            own,
            items: children,
        })));
        Ok(())
    }
}

fn bare(node: &ResolvedNode, layout: &LayoutBox) -> (LayoutBox, Option<ResolvedNode>) {
    let mut own = node.clone();
    own.children = Vec::new();
    own.opacity = 1.0;
    own.effects
        .retain(|effect| !matches!(effect, ResolvedEffect::BackgroundBlur { .. }));
    let mut layout = layout.clone();
    layout.children = Vec::new();
    (layout, Some(own))
}

pub fn draw(items: &[Item], clock: &Clock<'_>, style: Style, out: &mut Vec<Op>) -> bool {
    let mut active = false;
    for item in items {
        match item {
            Item::Raster(raster) => out.push(Op::Layer {
                raster: raster.clone(),
                rect: raster.rect,
            }),
            Item::Part(part) => active |= part.draw(clock, style, out),
        }
    }
    active
}

fn enter_pose(enter: Enter, elapsed: f64) -> (Matrix, f64, Option<f64>, bool) {
    if elapsed >= enter.delay + enter.duration {
        return (IDENTITY, 1.0, None, false);
    }
    let t = span(elapsed, enter.delay, enter.delay + enter.duration.max(1.0));
    let k = enter.easing.at(t);
    let far = (1.0 - k) * ENTER_TRAVEL;
    let seen = span(t, 0.0, 0.6);
    let started = if elapsed < enter.delay { 0.0 } else { 1.0 };
    let (matrix, opacity, scale) = match enter.kind {
        EnterKind::Fade => (IDENTITY, k, None),
        EnterKind::SlideUp => (translate(0.0, far), seen, None),
        EnterKind::SlideDown => (translate(0.0, -far), seen, None),
        EnterKind::SlideLeft => (translate(far, 0.0), seen, None),
        EnterKind::SlideRight => (translate(-far, 0.0), seen, None),
        EnterKind::Scale => (IDENTITY, seen, Some(0.9 + 0.1 * k)),
        EnterKind::Pop => (IDENTITY, span(t, 0.0, 0.25), Some(0.3 + 0.7 * k)),
    };
    (matrix, opacity.clamp(0.0, 1.0) * started, scale, true)
}

impl Part {
    fn offset(&self, clock: &Clock<'_>) -> Offset {
        let start = self
            .scroller
            .as_ref()
            .map_or((0.0, 0.0), |scroller| scroller.start);
        clock
            .offsets
            .and_then(|offsets| offsets.get(&self.id))
            .copied()
            .unwrap_or(Offset {
                x: start.0,
                y: start.1,
                moved: None,
            })
    }

    fn draw(&self, clock: &Clock<'_>, style: Style, out: &mut Vec<Op>) -> bool {
        let mut active = false;
        let mut matrix = IDENTITY;
        let mut opacity = 1.0;
        let middle = center(self.rect);
        let known = clock
            .settled
            .is_none_or(|settled| settled.contains(&self.id));
        if let Some(enter) = self.enter
            && !clock.reduced
            && !known
        {
            let (pose, seen, scale, moving) = enter_pose(enter, clock.now - clock.shown);
            active |= moving;
            opacity *= seen;
            matrix = concat(
                pose,
                scale.map_or(IDENTITY, |scale| scale_about(scale, middle)),
            );
        }
        let mut sheen = None;
        let mut within = None;
        if let Some(repeat) = self.repeat.filter(|_| !clock.reduced) {
            active = true;
            let period = f64::from(repeat.period().max(1));
            let elapsed = (clock.now - clock.shown - f64::from(repeat.delay)).max(0.0);
            let t = (elapsed / period).fract();
            match repeat.r#type {
                LoopKind::Spin => matrix = concat(matrix, rotate_about(t * TAU, middle)),
                LoopKind::Pulse => opacity *= 0.75 + 0.25 * (t * TAU).cos(),
                LoopKind::Bounce => {
                    let lift = (self.rect[3] / 4.0).min(12.0) * (t * PI).sin();
                    matrix = concat(matrix, translate(0.0, -lift));
                }
                LoopKind::Blink => {
                    if t >= 0.5 {
                        opacity = 0.0;
                    }
                }
                LoopKind::Slide => {
                    let start = self.parent.rect[0] - self.rect[2] - self.rect[0];
                    let travel = self.parent.rect[2] + self.rect[2];
                    matrix = concat(matrix, translate(start + travel * t, 0.0));
                    within = Some(self.parent);
                }
                LoopKind::Shimmer => sheen = Some(t),
            }
        }
        let mut ops = Vec::new();
        if let Some(radius) = self.blur {
            ops.push(Op::Blur {
                rect: self.rect,
                radii: self.radii,
                radius,
            });
        }
        active |= draw(&self.own, clock, style, &mut ops);
        let offset = self.offset(clock);
        let shift = self.scroller.as_ref().map_or(IDENTITY, |scroller| {
            translate(scroller.start.0 - offset.x, scroller.start.1 - offset.y)
        });
        let mut inner = Vec::new();
        active |= draw(&self.items, clock, style, &mut inner);
        let mut moved = Vec::new();
        group(shift, 1.0, None, inner, &mut moved);
        let clip = self.clip.then_some(Clip {
            rect: self.rect,
            radii: self.radii,
        });
        group(IDENTITY, 1.0, clip, moved, &mut ops);
        active |= self.scrollbars(offset, clock, style, &mut ops);
        if let Some(touch) = clock.touches.get(&self.id) {
            let press = self.press.unwrap_or(match style.platform {
                Platform::Android => PressKind::Ripple,
                _ => PressKind::Highlight,
            });
            active = true;
            let held = span(clock.now, touch.down, touch.down + PRESS_IN);
            let left = touch
                .up
                .map_or(0.0, |up| span(clock.now, up, up + PRESS_OUT));
            let amount = held * (1.0 - left);
            self.press(press, *touch, amount, clock.now, style, &mut ops);
            match press {
                PressKind::Scale => {
                    matrix = concat(matrix, scale_about(1.0 - 0.04 * amount, middle));
                }
                PressKind::Highlight if self.ink.is_none_or(|ink| ink.a < 0.2) => {
                    opacity *= 1.0 - 0.5 * amount;
                }
                _ => {}
            }
        }
        let mut under = Vec::new();
        active |= draw(&self.under, clock, style, &mut under);
        let mut seen = Vec::new();
        group(IDENTITY, self.opacity, None, under, &mut seen);
        group(IDENTITY, self.opacity, None, ops, &mut seen);
        let mut ops = seen;
        if let Some(at) = sheen {
            let ink = if style.window.luminance() < 0.4 {
                Ink::white(0.16)
            } else {
                Ink::white(0.6)
            };
            ops.push(Op::Sheen {
                rect: self.rect,
                at,
                ink,
            });
            if opacity > 0.0 {
                out.push(Op::Group {
                    matrix,
                    opacity,
                    clip: None,
                    isolate: true,
                    ops,
                });
            }
        } else if within.is_some() {
            let mut slid = Vec::new();
            group(matrix, opacity, None, ops, &mut slid);
            group(IDENTITY, 1.0, within, slid, out);
        } else {
            group(matrix, opacity, None, ops, out);
        }
        active
    }

    fn press(
        &self,
        press: PressKind,
        touch: Touch,
        amount: f64,
        now: f64,
        style: Style,
        ops: &mut Vec<Op>,
    ) {
        let under = self
            .ink
            .filter(|ink| ink.a >= 0.2)
            .unwrap_or(style.window)
            .luminance();
        let ink = |alpha: f64| {
            if under < 0.4 {
                Ink::white(alpha * 1.4)
            } else {
                Ink::black(alpha)
            }
        };
        let clip = Clip {
            rect: self.rect,
            radii: self.radii,
        };
        match press {
            PressKind::Ripple => {
                let (x, y) = touch.at;
                let reach = [
                    (self.rect[0], self.rect[1]),
                    (self.rect[0] + self.rect[2], self.rect[1]),
                    (self.rect[0], self.rect[1] + self.rect[3]),
                    (self.rect[0] + self.rect[2], self.rect[1] + self.rect[3]),
                ]
                .iter()
                .map(|(cx, cy)| (cx - x).hypot(cy - y))
                .fold(0.0, f64::max);
                let grown = Easing::STANDARD.at(span(now, touch.down, touch.down + RIPPLE_MS));
                let radius = reach * (0.2 + 0.8 * grown);
                let circle = Op::Fill {
                    rect: [x - radius, y - radius, radius * 2.0, radius * 2.0],
                    radii: [radius; 4],
                    fill: ink(0.12 * amount),
                    stroke: None,
                };
                group(
                    IDENTITY,
                    1.0,
                    Some(clip),
                    vec![fill(self.rect, ink(0.05 * amount)), circle],
                    ops,
                );
            }
            PressKind::Highlight if self.ink.is_some_and(|ink| ink.a >= 0.2) => {
                ops.push(Op::Fill {
                    rect: self.rect,
                    radii: self.radii,
                    fill: ink(0.14 * amount),
                    stroke: None,
                });
            }
            _ => {}
        }
    }

    fn scrollbars(
        &self,
        offset: Offset,
        clock: &Clock<'_>,
        style: Style,
        ops: &mut Vec<Op>,
    ) -> bool {
        let (Some(scroller), Some(moved)) = (&self.scroller, offset.moved) else {
            return false;
        };
        let gone = span(clock.now, moved + BAR_HOLD, moved + BAR_HOLD + BAR_FADE);
        if gone >= 1.0 {
            return false;
        }
        let ink = if style.window.luminance() < 0.4 {
            Ink::white(0.45 * (1.0 - gone))
        } else {
            Ink::black(0.35 * (1.0 - gone))
        };
        let [x, y, w, h] = self.rect;
        if scroller.content.1 > h + 0.5 {
            let length = (h * h / scroller.content.1).max(36.0).min(h - 8.0);
            let at = offset.y / (scroller.content.1 - h) * (h - 8.0 - length);
            ops.push(Op::Fill {
                rect: [x + w - 6.0, y + 4.0 + at, 3.0, length],
                radii: [1.5; 4],
                fill: ink,
                stroke: None,
            });
        }
        true
    }
}
