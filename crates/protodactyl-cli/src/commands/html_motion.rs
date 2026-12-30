use std::collections::{BTreeMap, BTreeSet};

use protodactyl_context::{css_easing, played};
use protodactyl_model::{
    Action, Direction, EnterKind, EnterMotion, LoopKind, OverlayPosition, PressKind, Project,
    ResolvedNode, Transition, TransitionType, Trigger,
};
use serde_json::{Value, json};

pub(super) const SCRIPT: &str = "motion.js";

const SCRIPT_BODY: &str = include_str!("html_motion.js");
const PAGE_CSS: &str = include_str!("html_motion.css");
const STILL_CSS: &str = "\n@media (prefers-reduced-motion: reduce) {\n  *, *::before, *::after { animation: none !important; transition: none !important; }\n}\n";

fn enter_frames(kind: EnterKind) -> (&'static str, &'static str) {
    match kind {
        EnterKind::Fade => ("enter-fade", "from { opacity: 0; }"),
        EnterKind::SlideUp => ("enter-slide-up", "from { opacity: 0; translate: 0 32px; }"),
        EnterKind::SlideDown => (
            "enter-slide-down",
            "from { opacity: 0; translate: 0 -32px; }",
        ),
        EnterKind::SlideLeft => (
            "enter-slide-left",
            "from { opacity: 0; translate: 32px 0; }",
        ),
        EnterKind::SlideRight => (
            "enter-slide-right",
            "from { opacity: 0; translate: -32px 0; }",
        ),
        EnterKind::Scale => ("enter-scale", "from { opacity: 0; scale: 0.9; }"),
        EnterKind::Pop => ("enter-pop", "from { opacity: 0; scale: 0.3; }"),
    }
}

fn loop_frames(kind: LoopKind) -> (&'static str, &'static str, &'static str) {
    match kind {
        LoopKind::Spin => ("loop-spin", "linear", "to { rotate: 1turn; }"),
        LoopKind::Pulse => ("loop-pulse", "ease-in-out", "50% { opacity: 0.5; }"),
        LoopKind::Shimmer => (
            "loop-shimmer",
            "linear",
            "from { mask: linear-gradient(100deg, #000 40%, #0008 50%, #000 60%) 100% 0 / 300% 100%; }\n  to { mask: linear-gradient(100deg, #000 40%, #0008 50%, #000 60%) 0 0 / 300% 100%; }",
        ),
        LoopKind::Bounce => (
            "loop-bounce",
            "linear",
            "from { animation-timing-function: ease-out; }\n  50% { translate: 0 calc(-1 * min(25%, 12px)); animation-timing-function: ease-in; }",
        ),
        LoopKind::Blink => ("loop-blink", "step-end", "50% { opacity: 0; }"),
        LoopKind::Slide => (
            "loop-slide",
            "linear",
            "from { left: 0; translate: -100% 0; }\n  to { left: 100%; translate: 0 0; }",
        ),
    }
}

fn press_rules(kind: PressKind) -> Option<(&'static str, &'static str)> {
    match kind {
        PressKind::None => None,
        PressKind::Highlight => Some((
            "press-highlight",
            ".press-highlight { transition: filter 220ms, opacity 220ms; }\n.press-highlight:active { filter: brightness(0.86); transition-duration: 90ms; }\n",
        )),
        PressKind::Scale => Some((
            "press-scale",
            ".press-scale { transition: scale 220ms; }\n.press-scale:active { scale: 0.96; transition-duration: 90ms; }\n",
        )),
        PressKind::Ripple => Some((
            "press-ripple",
            "@property --ripple { syntax: \"<percentage>\"; inherits: false; initial-value: 0%; }\n.press-ripple:active {\n  --ripple: 150%;\n  background-image: radial-gradient(circle, color-mix(in srgb, currentColor 16%, transparent) var(--ripple), transparent calc(var(--ripple) + 1%));\n  transition: --ripple 380ms cubic-bezier(0.2, 0, 0, 1);\n}\n",
        )),
    }
}

pub(super) fn slides(node: &ResolvedNode) -> bool {
    node.motion
        .and_then(|motion| motion.repeat)
        .is_some_and(|repeat| repeat.r#type == LoopKind::Slide)
}

pub(super) fn staggered(node: &ResolvedNode) -> Option<EnterMotion> {
    node.motion?.enter.filter(|enter| enter.stagger > 0)
}

#[derive(Default)]
pub(super) struct Used {
    frames: BTreeMap<&'static str, &'static str>,
    presses: BTreeMap<&'static str, &'static str>,
}

impl Used {
    pub(super) fn animation(
        &mut self,
        node: &ResolvedNode,
        inherited: Option<EnterMotion>,
    ) -> Option<String> {
        let motion = node.motion.unwrap_or_default();
        let own = motion
            .enter
            .filter(|enter| enter.stagger == 0 || node.children.is_empty());
        let mut parts = Vec::new();
        if let Some(repeat) = motion.repeat {
            let (name, easing, frames) = loop_frames(repeat.r#type);
            self.frames.insert(name, frames);
            parts.push(format!(
                "{name} {}ms {easing} {}ms infinite",
                repeat.period(),
                repeat.delay
            ));
        }
        if let Some(enter) = inherited.or(own) {
            let (name, frames) = enter_frames(enter.r#type);
            self.frames.insert(name, frames);
            let (duration, easing) = enter.timing();
            let delay = match inherited {
                Some(_) => format!("calc({}ms + var(--i) * {}ms)", enter.delay, enter.stagger),
                None => format!("{}ms", enter.delay),
            };
            parts.push(format!(
                "{name} {duration}ms {} {delay} backwards",
                css_easing(easing)
            ));
        }
        (!parts.is_empty()).then(|| parts.join(", "))
    }

    pub(super) fn press(&mut self, node: &ResolvedNode) -> Option<String> {
        let (name, rules) = press_rules(node.motion?.press?)?;
        self.presses.insert(name, rules);
        Some(name.to_string())
    }

    pub(super) fn css(&self, moves: bool) -> String {
        let mut css = String::new();
        for (name, frames) in &self.frames {
            css.push_str(&format!("\n@keyframes {name} {{\n  {frames}\n}}\n"));
        }
        for rules in self.presses.values() {
            css.push('\n');
            css.push_str(rules);
        }
        if moves {
            css.push('\n');
            css.push_str(&PAGE_CSS.replace("\r\n", "\n"));
        }
        if !css.is_empty() {
            css.push_str(STILL_CSS);
        }
        css
    }
}

fn overlaid(position: Option<OverlayPosition>) -> Transition {
    Transition {
        r#type: match position {
            Some(OverlayPosition::Bottom) => TransitionType::Modal,
            Some(OverlayPosition::Top) => TransitionType::Slide,
            _ => TransitionType::Zoom,
        },
        duration: 300,
        easing: None,
        direction: (position == Some(OverlayPosition::Top)).then_some(Direction::Down),
    }
}

fn page(href: &str) -> &str {
    let file = href.split('?').next().unwrap_or(href);
    file.strip_suffix(".html").unwrap_or(file)
}

fn entry(transition: &Transition, back: bool) -> Value {
    let kind = match transition.r#type {
        TransitionType::Expand => json!("zoom"),
        other => json!(other),
    };
    let (x, y) = match (transition.r#type, transition.direction) {
        (TransitionType::Modal, None) => (0, 1),
        (_, Some(Direction::Right)) => (-1, 0),
        (_, Some(Direction::Up)) => (0, 1),
        (_, Some(Direction::Down)) => (0, -1),
        _ => (1, 0),
    };
    let easing = transition
        .easing
        .unwrap_or(transition.r#type.default_easing());
    let mut entry = json!({
        "kind": kind,
        "ms": transition.duration,
        "ease": css_easing(easing),
        "x": x,
        "y": y,
    });
    if back {
        entry["back"] = json!(true);
    }
    entry
}

pub(super) fn script(
    project: &Project,
    files: &BTreeMap<String, String>,
    hrefs: &BTreeMap<(String, String), String>,
) -> Option<String> {
    let mut moves: BTreeMap<String, Value> = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for link in project.flows.links.iter().filter(|l| l.on == Trigger::Tap) {
        let screen = link.from.screen.as_str();
        let node = link
            .from
            .path
            .iter()
            .map(|id| id.as_str())
            .collect::<Vec<_>>()
            .join(".");
        let (Some(file), Some(href)) = (
            files.get(screen),
            hrefs.get(&(screen.to_string(), node.clone())),
        ) else {
            continue;
        };
        let transition = match link.action {
            Action::OpenUrl => None,
            Action::Overlay => played(link).or_else(|| Some(overlaid(link.position))),
            _ => played(link),
        };
        let Some(transition) = transition.filter(|_| !href.starts_with("javascript:")) else {
            continue;
        };
        let back = matches!(link.action, Action::Back | Action::CloseOverlay);
        let key = format!("{} {}", page(file), page(href));
        if seen.insert(key.clone()) {
            moves.insert(key, entry(&transition, back));
        }
    }
    if moves.is_empty() {
        return None;
    }
    let table: Vec<String> = moves
        .iter()
        .map(|(key, entry)| format!("  {}: {entry},\n", json!(key)))
        .collect();
    Some(format!(
        "const moves = {{\n{}}};\n{}",
        table.concat(),
        SCRIPT_BODY.replace("\r\n", "\n")
    ))
}
