use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use protodactyl_layout::LayoutBox;
use protodactyl_model::{Assets, Easing, OverlayPosition, Result, Transition, TransitionType};
use protodactyl_text::FontSet;

use crate::ops::{
    Clip, Frame, IDENTITY, Ink, Op, Rect, center, fill, group, scale_about, span, translate,
};
use crate::preview::overlay_rect;
use crate::scene::{Clock, Offset, Offsets, Scene, Touch, clip_of, draw, overflows, rect_of};
use crate::smart::Smart;
use crate::transition::{Plan, Side};

const BEZEL: f64 = protodactyl_render::BEZEL;
const TUCK: f64 = 0.75;
const SCRIM: f64 = 0.4;
const GLIDE: f64 = 325.0;
const REDUCED_MS: f64 = 120.0;
const TOUCH_TAIL: f64 = 240.0;

#[derive(Clone)]
pub struct Target {
    pub base: Arc<Scene>,
    pub overlays: Vec<(Arc<Scene>, OverlayPosition)>,
}

#[derive(Debug, Clone, Default)]
pub struct Change {
    pub transition: Option<Transition>,
    pub back: bool,
    pub origin: Option<String>,
}

#[derive(Clone, Copy)]
struct Timing {
    start: f64,
    duration: f64,
    easing: Easing,
}

impl Timing {
    fn at(&self, now: f64) -> f64 {
        span(now, self.start, self.start + self.duration.max(1.0))
    }
}

#[derive(Clone, Copy)]
struct Beat {
    now: f64,
    reduced: bool,
}

struct Morph {
    from: Arc<Scene>,
    shown: f64,
    kind: TransitionType,
    direction: Option<protodactyl_model::Direction>,
    smart: Option<Smart>,
    timing: Timing,
}

struct View {
    scene: Arc<Scene>,
    shown: f64,
    settled: Option<BTreeSet<String>>,
    morph: Option<Morph>,
}

struct Overlay {
    view: View,
    position: OverlayPosition,
    timing: Timing,
    fades: bool,
    closing: bool,
}

struct Leaving {
    view: View,
    overlays: Vec<Overlay>,
    smart: Option<Smart>,
    plan: Plan,
    back: bool,
    timing: Timing,
}

struct Trip {
    kind: TransitionType,
    direction: Option<protodactyl_model::Direction>,
    duration: f64,
    easing: Easing,
    origin: Option<Clip>,
}

struct Fling {
    screen: String,
    id: String,
    from: (f64, f64),
    speed: (f64, f64),
    start: f64,
}

pub struct Player {
    view: View,
    overlays: Vec<Overlay>,
    leaving: Option<Leaving>,
    trail: Vec<Trip>,
    offsets: BTreeMap<String, Offsets>,
    touches: BTreeMap<String, BTreeMap<String, Touch>>,
    fling: Option<Fling>,
    held: Option<(String, String)>,
    pub reduced: bool,
}

fn ids(layout: &LayoutBox, into: &mut BTreeSet<String>) {
    into.insert(layout.id.clone());
    for child in &layout.children {
        ids(child, into);
    }
}

struct Spot {
    layout: Rect,
    visual: Rect,
    port: Option<Rect>,
}

fn overlap(a: Rect, b: Rect) -> Rect {
    let x = a[0].max(b[0]);
    let y = a[1].max(b[1]);
    let right = (a[0] + a[2]).min(b[0] + b[2]);
    let bottom = (a[1] + a[3]).min(b[1] + b[3]);
    [x, y, (right - x).max(0.0), (bottom - y).max(0.0)]
}

fn inside(rect: Rect, (x, y): (f64, f64)) -> bool {
    x >= rect[0] && y >= rect[1] && x < rect[0] + rect[2] && y < rect[1] + rect[3]
}

fn moved_by(layout: &LayoutBox, offsets: Option<&Offsets>) -> (f64, f64) {
    match (layout.scroll, offsets.and_then(|all| all.get(&layout.id))) {
        (Some(extent), Some(offset)) => (extent.x - offset.x, extent.y - offset.y),
        _ => (0.0, 0.0),
    }
}

fn locate(
    layout: &LayoutBox,
    id: &str,
    offsets: Option<&Offsets>,
    (dx, dy): (f64, f64),
    port: Option<Rect>,
) -> Option<Spot> {
    let rect = rect_of(layout);
    let visual = [rect[0] + dx, rect[1] + dy, rect[2], rect[3]];
    if layout.id == id {
        return Some(Spot {
            layout: rect,
            visual,
            port,
        });
    }
    let port = if layout.scroll.is_some() {
        Some(port.map_or(visual, |port| overlap(port, visual)))
    } else {
        port
    };
    let (mx, my) = moved_by(layout, offsets);
    layout
        .children
        .iter()
        .find_map(|child| locate(child, id, offsets, (dx + mx, dy + my), port))
}

fn scroller_at(
    scene: &Scene,
    layout: &LayoutBox,
    offsets: Option<&Offsets>,
    (dx, dy): (f64, f64),
    at: (f64, f64),
    by: (f64, f64),
) -> Option<String> {
    let visual = [layout.x + dx, layout.y + dy, layout.w, layout.h];
    if layout.scroll.is_some() && !inside(visual, at) {
        return None;
    }
    let (mx, my) = moved_by(layout, offsets);
    let deeper = layout
        .children
        .iter()
        .rev()
        .find_map(|child| scroller_at(scene, child, offsets, (dx + mx, dy + my), at, by));
    if deeper.is_some() {
        return deeper;
    }
    let extent = layout.scroll?;
    let node = scene.find(&layout.id)?;
    if !overflows(node, layout) {
        return None;
    }
    let offset = offsets
        .and_then(|all| all.get(&layout.id))
        .map_or((extent.x, extent.y), |offset| (offset.x, offset.y));
    let room = |value: f64, by: f64, most: f64| {
        by == 0.0 || (by > 0.0 && value < most - 0.5) || (by < 0.0 && value > 0.5)
    };
    let wide = extent.content_w - layout.w;
    let tall = extent.content_h - layout.h;
    let fits = if by.1.abs() >= by.0.abs() {
        tall > 0.5 && room(offset.1, by.1, tall)
    } else {
        wide > 0.5 && room(offset.0, by.0, wide)
    };
    fits.then(|| layout.id.clone())
}

impl View {
    fn new(scene: Arc<Scene>, now: f64) -> View {
        View {
            scene,
            shown: now,
            settled: Some(BTreeSet::new()),
            morph: None,
        }
    }

    fn clock<'a>(
        &'a self,
        now: f64,
        offsets: Option<&'a Offsets>,
        touches: &'a BTreeMap<String, Touch>,
        reduced: bool,
    ) -> Clock<'a> {
        Clock {
            now,
            shown: self.shown,
            settled: self.settled.as_ref(),
            offsets,
            touches,
            reduced,
        }
    }

    fn finish(&mut self, now: f64) {
        if self
            .morph
            .as_ref()
            .is_some_and(|morph| morph.timing.at(now) >= 1.0)
        {
            self.morph = None;
        }
    }

    fn draw(
        &self,
        now: f64,
        offsets: Option<&Offsets>,
        touches: &BTreeMap<String, Touch>,
        reduced: bool,
        out: &mut Vec<Op>,
    ) -> bool {
        let clock = self.clock(now, offsets, touches, reduced);
        let scene = &self.scene;
        let Some(morph) = &self.morph else {
            return draw(&scene.items, &clock, scene.style(), out);
        };
        let before = Clock {
            now,
            shown: morph.shown,
            settled: None,
            offsets,
            touches,
            reduced,
        };
        let t = morph.timing.at(now);
        let k = morph.timing.easing.at(t);
        if let Some(smart) = &morph.smart {
            smart.draw(&before, &clock, scene, k, t, out);
            return true;
        }
        let (mut first, mut second) = (Vec::new(), Vec::new());
        draw(&morph.from.items, &before, morph.from.style(), &mut first);
        draw(&scene.items, &clock, scene.style(), &mut second);
        let plan = Plan {
            kind: morph.kind,
            direction: morph.direction,
            origin: None,
            size: (scene.layout.width, scene.layout.height),
        };
        let side = |ops, scene: &Scene| Side {
            ops,
            window: scene.window,
        };
        plan.blend(side(first, &morph.from), side(second, scene), k, t, out);
        true
    }
}

impl Overlay {
    fn seen(&self, now: f64) -> (f64, f64) {
        let t = self.timing.at(now);
        let k = self.timing.easing.at(t);
        if self.closing {
            (1.0 - k, 1.0 - t)
        } else {
            (k, t)
        }
    }

    fn rect(&self, base: &Scene) -> Rect {
        let over = &self.view.scene.layout;
        overlay_rect(
            self.position,
            (base.layout.width, base.layout.height),
            (over.width, over.height),
        )
    }
}

fn smart_kind(kind: TransitionType) -> bool {
    kind == TransitionType::Smart
}

impl Player {
    pub fn new(target: Target, now: f64) -> Player {
        let mut player = Player {
            view: View::new(target.base, now),
            overlays: Vec::new(),
            leaving: None,
            trail: Vec::new(),
            offsets: BTreeMap::new(),
            touches: BTreeMap::new(),
            fling: None,
            held: None,
            reduced: false,
        };
        for (scene, position) in target.overlays {
            player.open(scene, position, None, now);
        }
        player
    }

    fn open(
        &mut self,
        scene: Arc<Scene>,
        position: OverlayPosition,
        transition: Option<&Transition>,
        now: f64,
    ) {
        let fades = transition.is_some_and(|transition| {
            matches!(
                transition.r#type,
                TransitionType::Dissolve | TransitionType::FadeThrough
            )
        });
        let instant = transition.is_some_and(|t| t.r#type == TransitionType::Instant);
        let duration = if instant {
            0.0
        } else if self.reduced {
            REDUCED_MS
        } else {
            transition.map_or(300.0, |transition| f64::from(transition.duration))
        };
        let easing = transition
            .and_then(|transition| transition.easing)
            .unwrap_or(Easing::Named(protodactyl_model::EasingName::Emphasized));
        self.offsets.remove(scene.screen());
        self.overlays.push(Overlay {
            view: View::new(scene, now),
            position,
            timing: Timing {
                start: now,
                duration,
                easing,
            },
            fades: fades || self.reduced,
            closing: false,
        });
    }

    fn update(
        view: &mut View,
        scene: Arc<Scene>,
        change: &Change,
        offsets: Option<&Offsets>,
        Beat { now, reduced }: Beat,
        fonts: &mut FontSet,
        assets: &dyn Assets,
    ) -> Result<()> {
        if Arc::ptr_eq(&view.scene, &scene) {
            return Ok(());
        }
        if view.scene.resolved.state == scene.resolved.state {
            view.scene = scene;
            view.morph = None;
            return Ok(());
        }
        let asked = change.transition.as_ref();
        let kind = if reduced {
            TransitionType::Dissolve
        } else {
            asked.map_or(TransitionType::Smart, |transition| transition.r#type)
        };
        let smart = if smart_kind(kind) {
            Smart::new(&view.scene, offsets, &scene, offsets, fonts, assets)?
        } else {
            None
        };
        let mut settled = BTreeSet::new();
        ids(&view.scene.layout.root, &mut settled);
        let duration = if reduced {
            REDUCED_MS
        } else {
            asked.map_or(250.0, |transition| f64::from(transition.duration))
        };
        view.morph = (kind != TransitionType::Instant).then(|| Morph {
            from: view.scene.clone(),
            shown: view.shown,
            kind,
            direction: asked.and_then(|transition| transition.direction),
            smart,
            timing: Timing {
                start: now,
                duration,
                easing: asked
                    .and_then(|transition| transition.easing)
                    .unwrap_or(kind.default_easing()),
            },
        });
        view.scene = scene;
        view.shown = now;
        view.settled = Some(settled);
        Ok(())
    }

    fn trip(&self, change: &Change) -> Trip {
        let asked = change.transition.as_ref();
        let kind = asked.map_or(TransitionType::Push, |transition| transition.r#type);
        let origin = change.origin.as_deref().and_then(|id| {
            let scene = &self.view.scene;
            let offsets = self.offsets.get(scene.screen());
            let spot = locate(&scene.layout.root, id, offsets, (0.0, 0.0), None)?;
            let clip = clip_of(scene.find(id)?, scene.layout.find(id)?);
            Some(Clip {
                rect: spot.visual,
                radii: clip.radii,
            })
        });
        Trip {
            kind,
            direction: asked.and_then(|transition| transition.direction),
            duration: asked.map_or(300.0, |transition| f64::from(transition.duration)),
            easing: asked
                .and_then(|transition| transition.easing)
                .unwrap_or(kind.default_easing()),
            origin,
        }
    }

    pub fn go(
        &mut self,
        target: Target,
        change: &Change,
        now: f64,
        fonts: &mut FontSet,
        assets: &dyn Assets,
    ) -> Result<()> {
        self.fling = None;
        if self.view.scene.screen() == target.base.screen() {
            let offsets = self.offsets.get(target.base.screen());
            let reduced = self.reduced;
            Self::update(
                &mut self.view,
                target.base,
                change,
                offsets,
                Beat { now, reduced },
                fonts,
                assets,
            )?;
            return self.stack(target.overlays, change, now, fonts, assets);
        }
        let trip = if change.back {
            match (&change.transition, self.trail.pop()) {
                (None, Some(trip)) => trip,
                _ => self.trip(&Change {
                    origin: None,
                    ..change.clone()
                }),
            }
        } else {
            self.trip(change)
        };
        if !change.back {
            self.offsets.remove(target.base.screen());
        }
        let kind = if self.reduced && trip.kind != TransitionType::Instant {
            TransitionType::Dissolve
        } else {
            trip.kind
        };
        let next = View::new(target.base.clone(), now);
        let mut old = std::mem::replace(&mut self.view, next);
        old.morph = None;
        if change.back {
            self.view.settled = None;
        }
        let smart = if smart_kind(kind) {
            Smart::new(
                &old.scene,
                self.offsets.get(old.scene.screen()),
                &target.base,
                self.offsets.get(target.base.screen()),
                fonts,
                assets,
            )?
        } else {
            None
        };
        let layout = &target.base.layout;
        self.leaving = (kind != TransitionType::Instant).then(|| Leaving {
            view: old,
            overlays: std::mem::take(&mut self.overlays),
            smart,
            plan: Plan {
                kind,
                direction: trip.direction,
                origin: trip.origin,
                size: (layout.width, layout.height),
            },
            back: change.back,
            timing: Timing {
                start: now,
                duration: if self.reduced {
                    REDUCED_MS
                } else {
                    trip.duration
                },
                easing: trip.easing,
            },
        });
        self.overlays.clear();
        if !change.back {
            self.trail.push(trip);
        }
        self.stack(target.overlays, change, now, fonts, assets)
    }

    fn stack(
        &mut self,
        wanted: Vec<(Arc<Scene>, OverlayPosition)>,
        change: &Change,
        now: f64,
        fonts: &mut FontSet,
        assets: &dyn Assets,
    ) -> Result<()> {
        let mut at = 0;
        let reduced = self.reduced;
        for overlay in &mut self.overlays {
            if overlay.closing {
                continue;
            }
            match wanted.get(at) {
                Some((scene, _)) if scene.screen() == overlay.view.scene.screen() => {
                    let offsets = self.offsets.get(scene.screen());
                    Self::update(
                        &mut overlay.view,
                        scene.clone(),
                        change,
                        offsets,
                        Beat { now, reduced },
                        fonts,
                        assets,
                    )?;
                    at += 1;
                }
                _ => {
                    overlay.closing = true;
                    overlay.timing.start = now;
                    overlay.timing.duration *= 0.8;
                    at = usize::MAX;
                }
            }
        }
        let kept = self.overlays.iter().filter(|o| !o.closing).count();
        for (scene, position) in wanted.into_iter().skip(kept) {
            self.open(scene, position, change.transition.as_ref(), now);
        }
        Ok(())
    }

    pub fn screen(&self) -> &str {
        self.view.scene.screen()
    }

    fn view_of(&self, screen: &str) -> Option<(&View, (f64, f64))> {
        for overlay in self.overlays.iter().rev() {
            if !overlay.closing && overlay.view.scene.screen() == screen {
                let rect = overlay.rect(&self.view.scene);
                return Some((&overlay.view, (rect[0], rect[1])));
            }
        }
        (self.view.scene.screen() == screen).then_some((&self.view, (0.0, 0.0)))
    }

    fn top(&self) -> (&View, (f64, f64)) {
        self.overlays
            .iter()
            .rev()
            .find(|overlay| !overlay.closing)
            .map_or((&self.view, (0.0, 0.0)), |overlay| {
                let rect = overlay.rect(&self.view.scene);
                (&overlay.view, (rect[0], rect[1]))
            })
    }

    pub fn hit_rect(&self, screen: &str, id: &str) -> Option<Rect> {
        let (view, (x, y)) = self.view_of(screen)?;
        let offsets = self.offsets.get(screen);
        let spot = locate(&view.scene.layout.root, id, offsets, (0.0, 0.0), None)?;
        let rect = spot
            .port
            .map_or(spot.visual, |port| overlap(port, spot.visual));
        (rect[2] > 0.0 && rect[3] > 0.0).then_some([rect[0] + x, rect[1] + y, rect[2], rect[3]])
    }

    pub fn press(&mut self, screen: &str, id: &str, at: (f64, f64), now: f64) {
        let Some((view, (x, y))) = self.view_of(screen) else {
            return;
        };
        let offsets = self.offsets.get(screen);
        let root = &view.scene.layout.root;
        let Some(spot) = locate(root, id, offsets, (0.0, 0.0), None) else {
            return;
        };
        let at = (
            at.0 - x + spot.layout[0] - spot.visual[0],
            at.1 - y + spot.layout[1] - spot.visual[1],
        );
        self.touches.entry(screen.to_string()).or_default().insert(
            id.to_string(),
            Touch {
                at,
                down: now,
                up: None,
            },
        );
    }

    pub fn release(&mut self, now: f64) {
        for touch in self.touches.values_mut().flat_map(BTreeMap::values_mut) {
            touch.up.get_or_insert(now.max(touch.down + 60.0));
        }
    }

    pub fn grab(&mut self, at: (f64, f64), by: (f64, f64)) -> bool {
        let (view, (x, y)) = self.top();
        let screen = view.scene.screen().to_string();
        let found = scroller_at(
            &view.scene,
            &view.scene.layout.root,
            self.offsets.get(&screen),
            (0.0, 0.0),
            (at.0 - x, at.1 - y),
            by,
        );
        self.fling = None;
        self.held = found.map(|id| (screen, id));
        self.held.is_some()
    }

    fn shift(&mut self, screen: &str, id: &str, to: impl Fn(f64, f64) -> (f64, f64), now: f64) {
        let Some((view, _)) = self.view_of(screen) else {
            return;
        };
        let Some(layout) = view.scene.layout.find(id) else {
            return;
        };
        let Some(extent) = layout.scroll else {
            return;
        };
        let most = (
            (extent.content_w - layout.w).max(0.0),
            (extent.content_h - layout.h).max(0.0),
        );
        let offset = self
            .offsets
            .entry(screen.to_string())
            .or_default()
            .entry(id.to_string())
            .or_insert(Offset {
                x: extent.x,
                y: extent.y,
                moved: None,
            });
        let (x, y) = to(offset.x, offset.y);
        offset.x = x.clamp(0.0, most.0);
        offset.y = y.clamp(0.0, most.1);
        offset.moved = Some(now);
    }

    pub fn drag(&mut self, by: (f64, f64), now: f64) {
        if let Some((screen, id)) = self.held.clone() {
            self.shift(&screen, &id, |x, y| (x + by.0, y + by.1), now);
        }
    }

    pub fn let_go(&mut self, speed: (f64, f64), now: f64) {
        let Some((screen, id)) = self.held.take() else {
            return;
        };
        if self.reduced || speed.0.hypot(speed.1) < 0.05 {
            return;
        }
        let from = self
            .offsets
            .get(&screen)
            .and_then(|all| all.get(&id))
            .map(|offset| (offset.x, offset.y));
        if let Some(from) = from {
            self.fling = Some(Fling {
                screen,
                id,
                from,
                speed,
                start: now,
            });
        }
    }

    pub fn wheel(&mut self, at: (f64, f64), by: (f64, f64), now: f64) -> bool {
        let found = self.grab(at, by);
        self.drag(by, now);
        self.held = None;
        found
    }

    fn glide(&mut self, now: f64) {
        let Some(fling) = self.fling.take() else {
            return;
        };
        let elapsed = now - fling.start;
        let gone = GLIDE * (1.0 - (-elapsed / GLIDE).exp());
        let to = (
            fling.from.0 + fling.speed.0 * gone,
            fling.from.1 + fling.speed.1 * gone,
        );
        let (screen, id) = (fling.screen.clone(), fling.id.clone());
        self.shift(&screen, &id, |_, _| to, now);
        if elapsed < GLIDE * 6.0 {
            self.fling = Some(fling);
        }
    }

    fn stage(&self, view: &View, overlays: &[Overlay], now: f64, out: &mut Vec<Op>) -> bool {
        let none = BTreeMap::new();
        let touches = |scene: &Scene| self.touches.get(scene.screen()).unwrap_or(&none);
        let offsets = |scene: &Scene| self.offsets.get(scene.screen());
        let mut active = view.draw(
            now,
            offsets(&view.scene),
            touches(&view.scene),
            self.reduced,
            out,
        );
        for overlay in overlays {
            let (k, t) = overlay.seen(now);
            if overlay.closing && t <= 0.0 {
                continue;
            }
            active |= overlay.timing.at(now) < 1.0;
            let scene = &overlay.view.scene;
            out.push(fill(view.scene.bounds(), Ink::black(SCRIM * t)));
            let mut ops = Vec::new();
            active |=
                overlay
                    .view
                    .draw(now, offsets(scene), touches(scene), self.reduced, &mut ops);
            let rect = overlay.rect(&view.scene);
            let mut placed = Vec::new();
            group(translate(rect[0], rect[1]), 1.0, None, ops, &mut placed);
            let (matrix, opacity) = if overlay.fades {
                (IDENTITY, t)
            } else {
                match overlay.position {
                    OverlayPosition::Bottom => (translate(0.0, (1.0 - k) * rect[3]), 1.0),
                    OverlayPosition::Top => (translate(0.0, (k - 1.0) * rect[3]), 1.0),
                    OverlayPosition::Center => {
                        (scale_about(0.9 + 0.1 * k, center(rect)), span(t, 0.0, 0.6))
                    }
                }
            };
            group(matrix, opacity, None, placed, out);
        }
        active
    }

    pub fn frame(&mut self, now: f64) -> Frame {
        self.glide(now);
        self.view.finish(now);
        for overlay in &mut self.overlays {
            overlay.view.finish(now);
        }
        self.overlays
            .retain(|overlay| !(overlay.closing && overlay.timing.at(now) >= 1.0));
        if self
            .leaving
            .as_ref()
            .is_some_and(|leaving| leaving.timing.at(now) >= 1.0)
        {
            self.leaving = None;
        }
        for touches in self.touches.values_mut() {
            touches.retain(|_, touch| touch.up.is_none_or(|up| now < up + TOUCH_TAIL));
        }
        let mut active = self.fling.is_some() || self.leaving.is_some();
        let mut content = Vec::new();
        let scene = self.view.scene.clone();
        let mut chrome = Vec::new();
        let mut put = |scene: &Scene, opacity: f64| {
            if let Some(raster) = &scene.chrome {
                let layer = Op::Layer {
                    raster: raster.clone(),
                    rect: raster.rect,
                };
                group(IDENTITY, opacity, None, vec![layer], &mut chrome);
            }
        };
        if let Some(leaving) = &self.leaving {
            let t = leaving.timing.at(now);
            let k = leaving.timing.easing.at(t);
            put(&leaving.view.scene, 1.0);
            put(&scene, t);
            if let Some(smart) = &leaving.smart {
                let none = BTreeMap::new();
                let (a, b) = (&leaving.view.scene, &scene);
                content.push(fill(scene.bounds(), a.window.mix(b.window, t)));
                let from = Clock {
                    settled: None,
                    ..leaving.view.clock(now, None, &none, self.reduced)
                };
                let to = self.view.clock(now, None, &none, self.reduced);
                smart.draw(&from, &to, &scene, k, t, &mut content);
            } else {
                let (mut old, mut new) = (Vec::new(), Vec::new());
                self.stage(&leaving.view, &leaving.overlays, now, &mut old);
                self.stage(&self.view, &self.overlays, now, &mut new);
                let old = Side {
                    ops: old,
                    window: leaving.view.scene.window,
                };
                let new = Side {
                    ops: new,
                    window: scene.window,
                };
                if leaving.back {
                    leaving.plan.blend(new, old, 1.0 - k, 1.0 - t, &mut content);
                } else {
                    leaving.plan.blend(old, new, k, t, &mut content);
                }
            }
        } else {
            content.push(fill(scene.bounds(), scene.window));
            active |= self.stage(&self.view, &self.overlays, now, &mut content);
            put(&scene, 1.0);
        }
        let mut ops = Vec::new();
        let page = Clip {
            rect: scene.bounds(),
            radii: [0.0; 4],
        };
        group(IDENTITY, 1.0, Some(page), content, &mut ops);
        let (bezel, corner) = if scene.chrome.is_some() {
            let radius = scene.resolved.device.frame_radius.unwrap_or(0.0);
            (BEZEL, radius * TUCK)
        } else {
            (0.0, 0.0)
        };
        ops.push(Op::Group {
            matrix: IDENTITY,
            opacity: 1.0,
            clip: None,
            isolate: false,
            ops: chrome,
        });
        Frame {
            width: scene.layout.width,
            height: scene.layout.height,
            bezel,
            corner,
            active,
            ops,
        }
    }
}
