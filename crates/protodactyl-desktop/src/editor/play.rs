//! Running the mockup: which screen shows, what is pressed, and what each touch leads to.

use crate::logic::flows::{screen_part, start_ref};
use crate::logic::geometry::{Pt, contains};
use crate::logic::target::LayoutRequest;
use crate::project::store::{Canvas, Store};
use protodactyl_model::{Action, FlowLink, Transition, Trigger};
use protodactyl_motion::Frame;
use protodactyl_motion::{PreviewState, overlay_rect};
use protodactyl_render_wasm::{Cast, CastOverlay};
use std::collections::BTreeMap;

pub const BEZEL: f64 = 16.0;
const MARGIN: f64 = 24.0;
const DRAG_PX: f64 = 6.0;
const SETTLE_MS: f64 = 80.0;
const HINT_MS: f64 = 600.0;
const LONG_PRESS_MS: f64 = 500.0;
const SWIPE_PX: f64 = 40.0;
const TOAST_MS: f64 = 3000.0;
const USUAL_DELAY_MS: u32 = 1000;

#[derive(Debug, Clone, Default)]
struct Step {
    transition: Option<Transition>,
    back: bool,
    origin: Option<String>,
}

/// A place that leads somewhere, in screen units.
#[derive(Debug, Clone, PartialEq)]
pub struct Spot {
    pub screen: String,
    pub id: String,
    pub rect: [f64; 4],
}

#[derive(Debug, Default)]
struct Touch {
    start: Pt,
    last: Pt,
    moved: bool,
    held: bool,
    spot: Option<Spot>,
    fired: bool,
    trace: Vec<(Pt, f64)>,
}

/// One run of the mockup from its start screen.
pub struct Play {
    start: String,
    pub state: PreviewState,
    pub mode: Option<String>,
    pub device: Option<String>,
    pub reduced: bool,
    pub size: (f64, f64),
    pub problem: Option<String>,
    scale: f64,
    step: Step,
    shown: Option<String>,
    links: Vec<FlowLink>,
    screens: Vec<String>,
    spots: Vec<Spot>,
    /// Where each open overlay stands.
    overlay_rects: Vec<[f64; 4]>,
    touch: Option<Touch>,
    /// Links waiting for their delay, by when they follow.
    waiting: Vec<(f64, FlowLink)>,
    waiting_for: String,
    long_press: Option<(f64, FlowLink)>,
    toast_until: Option<f64>,
    hint_until: f64,
}

fn node_of(link: &FlowLink) -> String {
    let from = link.from.to_string();
    from.split_once('/')
        .map_or(String::new(), |(_, node)| node.to_owned())
}

fn screen_of(link: &FlowLink) -> String {
    link.from.screen.as_str().to_owned()
}

impl Play {
    pub fn new(start: &str, mode: Option<String>, device: Option<String>, reduced: bool) -> Play {
        Play {
            start: start.into(),
            state: PreviewState::new(start),
            mode,
            device,
            reduced,
            size: (0.0, 0.0),
            problem: None,
            scale: 1.0,
            step: Step::default(),
            shown: None,
            links: Vec::new(),
            screens: Vec::new(),
            spots: Vec::new(),
            overlay_rects: Vec::new(),
            touch: None,
            waiting: Vec::new(),
            waiting_for: String::new(),
            long_press: None,
            toast_until: None,
            hint_until: 0.0,
        }
    }

    /// Units of the window for each unit of the screen, so that the phone fits the room.
    /// `sharp` is the number of pixels in each unit of the window.
    pub fn zoom(&self, room: (f64, f64), sharp: f64) -> f64 {
        let outer = (self.size.0 + BEZEL * 2.0, self.size.1 + BEZEL * 2.0);
        let zoom = ((room.0 - MARGIN * 2.0) / outer.0)
            .min((room.1 - MARGIN * 2.0) / outer.1)
            .clamp(0.1, 1.0);
        whole_pixels(self.size, zoom * sharp) / sharp
    }

    pub fn measure(&mut self, store: &Store) {
        self.screens = store.screens();
        let screens = &self.screens;
        let known = |screen: &str| screens.iter().any(|known| known == screen);
        if !known(screen_part(&self.start)) {
            let start = start_ref(screens, &store.flows(), None);
            self.start = start.unwrap_or_default();
        }
        if !screens.is_empty() && self.state.keep(&known, &self.start) {
            self.step = Step::default();
        }
        self.links = store.flows().links;
        match self.layout_of(store, self.state.screen()) {
            Ok(size) => {
                self.size = size;
                self.problem = None;
            }
            Err(problem) => self.problem = Some(problem),
        }
        let placed = |(screen, position): &(String, _)| {
            let size = self.layout_of(store, screen).ok()?;
            Some(overlay_rect(*position, self.size, size))
        };
        self.overlay_rects = self.state.overlays.iter().filter_map(placed).collect();
    }

    fn layout_of(&self, store: &Store, screen: &str) -> Result<(f64, f64), String> {
        let request = LayoutRequest {
            screen: screen.into(),
            state: self.state.state_of(screen).map(str::to_owned),
            mode: self.mode.clone(),
            device: self.device.clone(),
        };
        let layout = store.layout(&Canvas::Screen(request))?;
        Ok((layout.width, layout.height))
    }

    /// Hands the player what should be on the screen, when that changed.
    pub fn show(&mut self, store: &Store, scale: f64, now: f64) {
        let state = |screen: &str| self.state.state_of(screen).map(str::to_owned);
        let screen = self.state.screen().to_owned();
        let key = format!(
            "{} {screen} {:?} {:?} {:?} {:?} {scale}",
            store.revision(),
            self.state.states,
            self.state.overlays,
            self.mode,
            self.device
        );
        if self.shown.as_ref() == Some(&key) {
            return;
        }
        let step = std::mem::take(&mut self.step);
        let cast = Cast {
            state: state(&screen),
            overlays: self
                .state
                .overlays
                .iter()
                .map(|(screen, position)| CastOverlay {
                    screen: screen.clone(),
                    state: state(screen),
                    position: *position,
                })
                .collect(),
            screen,
            mode: self.mode.clone(),
            device: self.device.clone(),
            scale,
            framed: true,
            reduced: self.reduced,
            transition: step.transition,
            back: step.back,
            origin: step.origin,
        };
        self.scale = scale;
        match store.engine().play(&cast, now) {
            Ok(()) => {
                self.shown = Some(key);
                self.wait(now);
            }
            Err(error) => self.problem = Some(error.message),
        }
    }

    /// Starts the clocks of the links that follow by themselves.
    fn wait(&mut self, now: f64) {
        let mut on_show = vec![self.state.screen().to_owned()];
        on_show.extend(self.state.overlays.iter().map(|(screen, _)| screen.clone()));
        let key = format!(
            "{on_show:?} {:?} {}",
            self.state.states,
            self.state.history.len()
        );
        if key == self.waiting_for {
            return;
        }
        self.waiting_for = key;
        self.waiting = self
            .links
            .iter()
            .filter(|link| link.on == Trigger::AfterDelay && on_show.contains(&screen_of(link)))
            .map(|link| {
                let delay = link.delay.unwrap_or(USUAL_DELAY_MS);
                (now + f64::from(delay), link.clone())
            })
            .collect();
    }

    /// Follows whatever has become due; true when the screen has to be shown again.
    pub fn tick(&mut self, now: f64) -> bool {
        if self.toast_until.is_some_and(|until| now >= until) {
            self.toast_until = None;
            self.state.toast = None;
        }
        if let Some((_, link)) = self.long_press.take_if(|(at, _)| now >= *at) {
            if let Some(touch) = &mut self.touch {
                touch.fired = true;
            }
            self.follow(&link, now);
            return true;
        }
        let due = self.waiting.iter().position(|(at, _)| now >= *at);
        if let Some(due) = due {
            let (_, link) = self.waiting.remove(due);
            self.follow(&link, now);
            return true;
        }
        false
    }

    /// When something happens next without a touch.
    pub fn next_due(&self) -> Option<f64> {
        let waiting = self.waiting.iter().map(|(at, _)| *at);
        waiting
            .chain(self.long_press.as_ref().map(|(at, _)| *at))
            .chain(self.toast_until)
            .chain(Some(self.hint_until).filter(|until| *until > 0.0))
            .min_by(f64::total_cmp)
    }

    pub fn frame(&mut self, store: &Store, now: f64) -> Option<Frame> {
        let mut engine = store.engine();
        let frame = engine.stage.frame(now)?;
        // Behind overlays the screen itself is out of reach.
        let live: Vec<String> = if self.state.overlays.is_empty() {
            vec![self.state.screen().to_owned()]
        } else {
            let overlays = self.state.overlays.iter();
            overlays.map(|(screen, _)| screen.clone()).collect()
        };
        self.spots.clear();
        for screen in live {
            let mut ids: Vec<String> = self
                .links
                .iter()
                .filter(|link| link.on != Trigger::AfterDelay && screen_of(link) == screen)
                .map(node_of)
                .collect();
            ids.sort();
            ids.dedup();
            let rects: BTreeMap<_, _> = engine.stage.hit_rects(&screen, &ids);
            let mut spots: Vec<Spot> = rects
                .into_iter()
                .map(|(id, rect)| Spot {
                    screen: screen.clone(),
                    id,
                    rect,
                })
                .collect();
            // The smallest lies on top.
            let area = |spot: &Spot| spot.rect[2] * spot.rect[3];
            spots.sort_by(|a, b| area(b).total_cmp(&area(a)));
            self.spots.extend(spots);
        }
        if now >= self.hint_until {
            self.hint_until = 0.0;
        }
        Some(frame)
    }

    pub fn hinting(&self) -> &[Spot] {
        if self.hint_until > 0.0 {
            &self.spots
        } else {
            &[]
        }
    }

    pub fn spots(&self) -> &[Spot] {
        &self.spots
    }

    /// Follows a place's link without a pointer.
    pub fn choose(&mut self, spot: &Spot, now: f64) {
        if let Some(link) = self.link(spot, Trigger::Tap) {
            self.follow(&link, now);
        }
    }

    pub fn spot_at(&self, at: Pt) -> Option<&Spot> {
        self.spots
            .iter()
            .rev()
            .find(|spot| contains(&spot.rect, at))
    }

    fn link(&self, spot: &Spot, on: Trigger) -> Option<FlowLink> {
        self.links
            .iter()
            .find(|link| {
                link.on == on && screen_of(link) == spot.screen && node_of(link) == spot.id
            })
            .cloned()
    }

    /// `at` is in screen units; `client` in the window's, for telling taps from drags.
    pub fn press(&mut self, store: &Store, at: Pt, client: Pt, now: f64) {
        let spot = self.spot_at(at).cloned();
        if let Some(spot) = &spot {
            if let Some(player) = store.engine().stage.player() {
                player.press(&spot.screen, &spot.id, (at.x, at.y), now);
            }
            self.long_press = self
                .link(spot, Trigger::LongPress)
                .map(|link| (now + LONG_PRESS_MS, link));
        }
        self.touch = Some(Touch {
            start: client,
            last: client,
            spot,
            ..Touch::default()
        });
    }

    pub fn drag(&mut self, store: &Store, at: Pt, client: Pt, zoom: f64, now: f64) {
        let Some(touch) = &mut self.touch else { return };
        let (dx, dy) = (client.x - touch.last.x, client.y - touch.last.y);
        let mut engine = store.engine();
        let Some(player) = engine.stage.player() else {
            return;
        };
        if !touch.moved {
            if dx.hypot(dy) < DRAG_PX {
                return;
            }
            touch.moved = true;
            touch.held = player.grab((at.x, at.y), (-dx, -dy));
            if touch.held {
                self.long_press = None;
                player.release(now);
            }
        }
        if !touch.held {
            return;
        }
        player.drag((-dx / zoom, -dy / zoom), now);
        touch.last = client;
        touch.trace.push((client, now));
    }

    pub fn release(&mut self, store: &Store, at: Pt, client: Pt, zoom: f64, now: f64) {
        let Some(touch) = self.touch.take() else {
            return;
        };
        self.long_press = None;
        if let Some(player) = store.engine().stage.player() {
            player.release(now);
            if touch.held {
                player.let_go(speed(&touch.trace, zoom, now), now);
            }
        }
        if touch.held || touch.fired {
            return;
        }
        let Some(spot) = &touch.spot else {
            return self.tap_beside(at, now);
        };
        let across = client.x - touch.start.x;
        let swiped = if across >= SWIPE_PX {
            self.link(spot, Trigger::SwipeRight)
        } else if across <= -SWIPE_PX {
            self.link(spot, Trigger::SwipeLeft)
        } else {
            None
        };
        let tapped = || {
            contains(&spot.rect, at)
                .then(|| self.link(spot, Trigger::Tap))
                .flatten()
        };
        if let Some(link) = swiped.or_else(tapped) {
            self.follow(&link, now);
        }
    }

    /// Outside an overlay a tap closes it; elsewhere it shows what can be tapped.
    fn tap_beside(&mut self, at: Pt, now: f64) {
        let on_screen = contains(&[0.0, 0.0, self.size.0, self.size.1], at);
        if !self.state.overlays.is_empty() && on_screen && !self.over_overlay(at) {
            return self.back();
        }
        self.hint_until = now + HINT_MS;
    }

    fn over_overlay(&self, at: Pt) -> bool {
        self.overlay_rects.iter().any(|rect| contains(rect, at))
    }

    pub fn leave(&mut self) {
        self.long_press = None;
    }

    pub fn wheel(&mut self, store: &Store, at: Pt, by: (f64, f64), now: f64) -> bool {
        store
            .engine()
            .stage
            .player()
            .is_some_and(|player| player.wheel((at.x, at.y), by, now))
    }

    fn follow(&mut self, link: &FlowLink, now: f64) {
        self.step = Step {
            transition: link.transition.clone(),
            back: matches!(link.action, Action::Back | Action::CloseOverlay),
            origin: (link.on != Trigger::AfterDelay).then(|| node_of(link)),
        };
        let screens = &self.screens;
        self.state
            .follow(link, &|screen| screens.iter().any(|known| known == screen));
        self.toast_until = self.state.toast.as_ref().map(|_| now + TOAST_MS);
    }

    pub fn back(&mut self) {
        self.step = Step {
            back: true,
            ..Step::default()
        };
        self.state.back();
    }

    pub fn restart(&mut self, store: &Store) {
        store.engine().stage.close();
        self.state = PreviewState::new(&self.start);
        self.step = Step::default();
        self.shown = None;
        self.waiting_for = String::new();
        self.waiting.clear();
        self.touch = None;
        self.toast_until = None;
    }

    pub fn path(&self) -> String {
        let state = self.state.state_of(self.state.screen());
        let state = state.map_or(String::new(), |state| format!(" @{state}"));
        format!("{}{state}", self.state.history.join(" / "))
    }
}

/// How fast the finger moved just before it left, in screen units for each millisecond.
/// The nearest smaller scale at which a screen fills whole pixels, so its edges stay clean.
fn whole_pixels(size: (f64, f64), scale: f64) -> f64 {
    let tallest = (size.1 * scale + 1e-6).floor();
    (0..24)
        .map(|less| (tallest - f64::from(less)) / size.1)
        .find(|scale| *scale > 0.0 && (size.0 * scale + 1e-6).fract() < 0.1)
        .unwrap_or(scale)
}

fn speed(trace: &[(Pt, f64)], zoom: f64, now: f64) -> (f64, f64) {
    let recent: Vec<_> = trace
        .iter()
        .filter(|(_, at)| now - at < SETTLE_MS)
        .collect();
    let (Some((from, began)), Some((to, ended))) = (recent.first(), recent.last()) else {
        return (0.0, 0.0);
    };
    let span = ended - began;
    if span <= 0.0 {
        return (0.0, 0.0);
    }
    (
        -(to.x - from.x) / span / zoom,
        -(to.y - from.y) / span / zoom,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::tests::example;
    use crate::logic::flows::screen_part;
    use crate::logic::geometry::{centre, pt};
    use protodactyl_motion::Compositor;

    #[test]
    fn a_phone_fills_whole_pixels_at_any_window_size() {
        for step in 0..400 {
            let scale = 0.3 + f64::from(step) * 0.005;
            for size in [(393.0, 852.0), (412.0, 915.0), (1440.0, 900.0)] {
                let whole = whole_pixels(size, scale);
                assert!(whole <= scale + 1e-6 && scale - whole < 24.0 / size.1 + 1e-6);
                let spare = |side: f64| (side * whole + 1e-6).fract();
                assert!(
                    spare(size.0) < 0.1 && spare(size.1) < 0.1,
                    "{size:?} at {scale}"
                );
            }
        }
        assert!((whole_pixels((393.0, 852.0), 2.0) - 2.0).abs() < 1e-9);
    }

    /// Draws frames until nothing moves, as the window does.
    fn settle(play: &mut Play, store: &Store, now: &mut f64) -> usize {
        let mut frames = 0;
        loop {
            play.tick(*now);
            play.measure(store);
            play.show(store, 1.0, *now);
            let frame = play.frame(store, *now).expect("a frame");
            frames += 1;
            *now += 16.0;
            if !frame.active || frames > 400 {
                return frames;
            }
        }
    }

    #[test]
    fn tapping_a_link_animates_to_the_next_screen_and_back() {
        let (_folder, root) = example("food");
        let store = Store::open(&root).unwrap();
        let start = store.flows().start.unwrap().to_string();
        let mut play = Play::new(screen_part(&start), None, None, false);
        let mut now = 0.0;
        settle(&mut play, &store, &mut now);
        assert_eq!(play.problem, None);
        let link = store
            .flows()
            .links
            .into_iter()
            .find(|link| {
                link.on == Trigger::Tap
                    && link.action == Action::Navigate
                    && screen_of(link) == play.state.screen()
                    && play.spots.iter().any(|spot| spot.id == node_of(link))
            })
            .unwrap_or_else(|| panic!("no link among {:?} on {}", play.spots, play.state.screen()));
        let spot = play
            .spots
            .iter()
            .find(|spot| spot.id == node_of(&link))
            .unwrap()
            .clone();
        let at = centre(&spot.rect);
        let at = if play.spot_at(at) == Some(&spot) {
            at
        } else {
            pt(spot.rect[0] + 2.0, spot.rect[1] + 2.0)
        };
        play.press(&store, at, at, now);
        now += 60.0;
        play.release(&store, at, at, 1.0, now);
        assert_eq!(Some(play.state.screen()), link.to.as_deref());
        assert!(
            settle(&mut play, &store, &mut now) > 3,
            "the change is animated"
        );
        let frame = play.frame(&store, now).unwrap();
        let mut compositor = Compositor::default();
        assert!(compositor.draw(&frame, 0.5).is_some());
        assert!(play.state.can_go_back());
        play.back();
        settle(&mut play, &store, &mut now);
        assert_eq!(play.state.screen(), screen_part(&start));
    }

    #[test]
    fn a_flick_keeps_the_speed_it_left_with() {
        let trace = [
            (pt(0.0, 100.0), 0.0),
            (pt(0.0, 90.0), 990.0),
            (pt(0.0, 50.0), 1010.0),
        ];
        assert_eq!(speed(&trace, 0.5, 1020.0), (0.0, 4.0));
        assert_eq!(speed(&trace, 0.5, 2000.0), (0.0, 0.0));
    }
}
