use std::collections::{BTreeMap, BTreeSet};

use protodactyl_model::motion_text::easing_text;
use protodactyl_model::{
    Action, Direction, Easing, EasingName, EnterKind, FlowLink, LoopKind, Motion, PressKind,
    Transition, TransitionType,
};
use serde::Serialize;

use crate::bundle::{ContextNode, FlowsSection, StateEntry};
use crate::naming::ExportTarget;

const CURVE_STEPS: u32 = 16;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MotionBrief {
    pub easings: BTreeMap<String, String>,
    pub how: Vec<String>,
}

fn points(easing: Easing) -> Option<[String; 4]> {
    easing
        .control_points()
        .map(|points| points.map(|point| point.to_string()))
}

pub fn css_easing(easing: Easing) -> String {
    if easing == Easing::Named(EasingName::Linear) {
        return "linear".to_string();
    }
    if let Some(points) = points(easing) {
        return format!("cubic-bezier({})", points.join(", "));
    }
    let steps: Vec<String> = (0..=CURVE_STEPS)
        .map(|step| {
            let value = easing.at(f64::from(step) / f64::from(CURVE_STEPS));
            ((value * 1000.0).round() / 1000.0).to_string()
        })
        .collect();
    format!("linear({})", steps.join(", "))
}

pub fn native_easing(target: ExportTarget, easing: Easing) -> String {
    let named = match easing {
        Easing::Named(name) => Some(name),
        Easing::Bezier(_) => None,
    };
    let curve = points(easing).unwrap_or_default();
    match (target, named) {
        (ExportTarget::Web, _) => css_easing(easing),
        (ExportTarget::Flutter, Some(EasingName::Linear)) => "Curves.linear".to_string(),
        (ExportTarget::Flutter, Some(EasingName::EaseIn)) => "Curves.easeIn".to_string(),
        (ExportTarget::Flutter, Some(EasingName::EaseOut)) => "Curves.easeOut".to_string(),
        (ExportTarget::Flutter, Some(EasingName::EaseInOut)) => "Curves.easeInOut".to_string(),
        (ExportTarget::Flutter, Some(EasingName::Spring)) => "Curves.easeOutBack".to_string(),
        (ExportTarget::Flutter, Some(EasingName::Bounce)) => "Curves.bounceOut".to_string(),
        (ExportTarget::Flutter, _) => format!("Cubic({})", curve.join(", ")),
        (ExportTarget::Compose, Some(EasingName::Linear)) => "LinearEasing".to_string(),
        (ExportTarget::Compose, Some(EasingName::Spring)) => {
            "spring(dampingRatio = 0.61f, stiffness = 130f / (s * s)), s = seconds".to_string()
        }
        (ExportTarget::Compose, Some(EasingName::Bounce)) => "EaseOutBounce".to_string(),
        (ExportTarget::Compose, _) => format!(
            "CubicBezierEasing({})",
            curve.map(|point| format!("{point}f")).join(", ")
        ),
        (ExportTarget::Rn, Some(EasingName::Linear)) => "Easing.linear".to_string(),
        (ExportTarget::Rn, Some(EasingName::Spring)) => {
            "withSpring(to, { mass: 1, stiffness: 130 / (s * s), damping: 14 / s }), s = seconds"
                .to_string()
        }
        (ExportTarget::Rn, Some(EasingName::Bounce)) => "Easing.bounce".to_string(),
        (ExportTarget::Rn, _) => format!("Easing.bezier({})", curve.join(", ")),
    }
}

pub fn played(link: &FlowLink) -> Option<Transition> {
    let mut transition = link.transition.clone().or(match link.action {
        Action::Navigate => Some(Transition {
            r#type: TransitionType::Push,
            duration: 300,
            easing: None,
            direction: None,
        }),
        Action::SetState => Some(Transition {
            r#type: TransitionType::Smart,
            duration: 250,
            easing: None,
            direction: None,
        }),
        _ => None,
    })?;
    if transition.r#type != TransitionType::Instant {
        transition
            .easing
            .get_or_insert(transition.r#type.default_easing());
    }
    Some(transition)
}

pub fn settled(mut motion: Motion) -> Motion {
    if let Some(enter) = &mut motion.enter {
        let (duration, easing) = enter.timing();
        enter.duration = Some(duration);
        enter.easing = Some(easing);
    }
    if let Some(repeat) = &mut motion.repeat {
        repeat.duration = Some(repeat.period());
    }
    motion
}

fn name(value: &impl Serialize) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|value| value.as_str().map(str::to_string))
        .unwrap_or_default()
}

pub(crate) fn motion_words(motion: &Motion) -> String {
    let mut parts = Vec::new();
    if let Some(enter) = &motion.enter {
        let (duration, easing) = enter.timing();
        let mut text = format!(
            "enter {} {duration} ms {}",
            name(&enter.r#type),
            easing_text(easing)
        );
        for (key, value) in [("delay", enter.delay), ("stagger", enter.stagger)] {
            if value > 0 {
                text.push_str(&format!(" {key} {value} ms"));
            }
        }
        parts.push(text);
    }
    if let Some(repeat) = &motion.repeat {
        let mut text = format!("loop {} {} ms", name(&repeat.r#type), repeat.period());
        if repeat.delay > 0 {
            text.push_str(&format!(" delay {} ms", repeat.delay));
        }
        parts.push(text);
    }
    if let Some(press) = &motion.press {
        parts.push(format!("press {}", name(press)));
    }
    parts.join(", ")
}

pub(crate) fn transition_words(transition: &Transition) -> String {
    let mut text = format!("{}, {} ms", name(&transition.r#type), transition.duration);
    if let Some(easing) = transition.easing {
        text.push_str(&format!(", {}", easing_text(easing)));
    }
    if let Some(direction) = &transition.direction {
        text.push_str(&format!(", {}", name(direction)));
    }
    text
}

fn enter_note(kind: EnterKind) -> &'static str {
    match kind {
        EnterKind::Fade => "`fade` from transparent",
        EnterKind::SlideUp => "`slide-up` from 32 px lower, fading in",
        EnterKind::SlideDown => "`slide-down` from 32 px higher, fading in",
        EnterKind::SlideLeft => "`slide-left` from 32 px to the right, fading in",
        EnterKind::SlideRight => "`slide-right` from 32 px to the left, fading in",
        EnterKind::Scale => "`scale` from 0.9, fading in",
        EnterKind::Pop => "`pop` from 0.3, fading in",
    }
}

fn loop_note(kind: LoopKind) -> &'static str {
    match kind {
        LoopKind::Spin => "`spin` one linear turn",
        LoopKind::Pulse => "`pulse` opacity 1 to 0.5 and back",
        LoopKind::Shimmer => "`shimmer` a light band crosses the layer's own pixels",
        LoopKind::Bounce => "`bounce` up a quarter of its height (at most 12 px) and back",
        LoopKind::Blink => "`blink` visible for half, hidden for half",
        LoopKind::Slide => "`slide` from left of the parent to right of it, clipped by the parent",
    }
}

fn press_note(kind: PressKind) -> &'static str {
    match kind {
        PressKind::None => "`none` no feedback",
        PressKind::Highlight => "`highlight` darkens a filled layer, dims an unfilled one",
        PressKind::Ripple => "`ripple` a circle grows from the finger",
        PressKind::Scale => "`scale` shrinks to 0.96",
    }
}

fn transition_note(transition: &Transition, target: ExportTarget) -> String {
    let kind = transition.r#type;
    let usual = if kind == TransitionType::Modal {
        Direction::Up
    } else {
        Direction::Left
    };
    let side = match transition.direction.unwrap_or(usual) {
        Direction::Left => "right",
        Direction::Right => "left",
        Direction::Up => "bottom",
        Direction::Down => "top",
    };
    let what = match kind {
        TransitionType::Instant => return "`instant` no animation".to_string(),
        TransitionType::Push => {
            "`push` the new screen slides in from the {side} over the old one, which moves 30% as far"
        }
        TransitionType::Slide => "`slide` both screens move together, the new one from the {side}",
        TransitionType::Dissolve => "`dissolve` cross-fade",
        TransitionType::Modal => "`modal` the new screen slides over the old one from the {side}",
        TransitionType::Zoom => "`zoom` the new screen grows a little while it fades in",
        TransitionType::SharedAxis => {
            "`shared-axis` both shift a little along one axis while they fade"
        }
        TransitionType::FadeThrough => "`fade-through` the old fades out, then the new fades in",
        TransitionType::Expand => "`expand` the tapped layer grows into the new screen",
        TransitionType::Smart => {
            "`smart` layers with the same id move, resize and recolor; the others fade"
        }
    };
    let with = match (target, kind) {
        (ExportTarget::Web, TransitionType::Smart | TransitionType::Expand) => {
            "View Transitions, one `view-transition-name` per layer"
        }
        (ExportTarget::Web, _) => "View Transitions",
        (ExportTarget::Flutter, TransitionType::Push) => "`CupertinoPageRoute`",
        (ExportTarget::Flutter, TransitionType::Modal) => {
            "`CupertinoPageRoute(fullscreenDialog: true)`"
        }
        (ExportTarget::Flutter, TransitionType::Smart) => {
            "`AnimatedContainer`, `Hero` across screens"
        }
        (ExportTarget::Flutter, TransitionType::Expand) => "`OpenContainer`",
        (ExportTarget::Flutter, TransitionType::SharedAxis) => "`SharedAxisTransition`",
        (ExportTarget::Flutter, TransitionType::FadeThrough) => "`FadeThroughTransition`",
        (ExportTarget::Flutter, _) => "`PageRouteBuilder`",
        (ExportTarget::Compose, TransitionType::Smart) => {
            "`animate*AsState`, `sharedElement` across screens"
        }
        (ExportTarget::Compose, TransitionType::Expand) => "`SharedTransitionLayout`",
        (ExportTarget::Compose, TransitionType::Push | TransitionType::Slide) => {
            "`slideInHorizontally` and `slideOutHorizontally` on the `NavHost` route"
        }
        (ExportTarget::Compose, TransitionType::Modal) => "`slideInVertically`",
        (ExportTarget::Compose, _) => {
            "`enterTransition` and `exitTransition` of the `NavHost` route"
        }
        (ExportTarget::Rn, TransitionType::Push) => "native stack `slide_from_right`",
        (ExportTarget::Rn, TransitionType::Modal) => "native stack `slide_from_bottom`",
        (ExportTarget::Rn, TransitionType::Dissolve | TransitionType::FadeThrough) => {
            "native stack `fade`"
        }
        (ExportTarget::Rn, TransitionType::Smart) => "Reanimated `layout={LinearTransition}`",
        (ExportTarget::Rn, TransitionType::Expand) => "Reanimated `sharedTransitionTag`",
        (ExportTarget::Rn, _) => "Reanimated `entering` and `exiting`",
    };
    format!("{} ({with})", what.replace("{side}", side))
}

fn line(what: &str, notes: Vec<String>, with: &str) -> Option<String> {
    if notes.is_empty() {
        return None;
    }
    let with = if with.is_empty() {
        String::new()
    } else {
        format!(". Build with {with}")
    };
    Some(format!("{what}: {}{with}.", notes.join("; ")))
}

fn motions(node: &ContextNode, into: &mut Vec<Motion>) {
    into.extend(node.motion);
    for child in &node.children {
        motions(child, into);
    }
}

pub(crate) fn brief(
    target: ExportTarget,
    tree: &ContextNode,
    states: &[StateEntry],
    flows: &FlowsSection,
) -> Option<MotionBrief> {
    let mut found = Vec::new();
    motions(tree, &mut found);
    for change in states.iter().flat_map(|state| &state.changes) {
        if let Some(detail) = &change.detail {
            motions(detail, &mut found);
        }
        if change.field == "motion"
            && let Ok(motion) = serde_json::from_value(change.to.clone())
        {
            found.push(motion);
        }
    }
    let transitions: Vec<&Transition> = flows
        .incoming
        .iter()
        .filter_map(|flow| flow.transition.as_ref())
        .chain(flows.outgoing.iter().filter_map(|f| f.transition.as_ref()))
        .collect();
    let easings: BTreeMap<String, String> = found
        .iter()
        .filter_map(|motion| motion.enter?.easing)
        .chain(transitions.iter().filter_map(|t| t.easing))
        .map(|easing| (easing_text(easing), native_easing(target, easing)))
        .collect();
    let unique = |notes: Vec<String>| -> Vec<String> {
        let mut seen = BTreeSet::new();
        notes
            .into_iter()
            .filter(|note| seen.insert(note.clone()))
            .collect()
    };
    let mut enters: Vec<String> = found
        .iter()
        .filter_map(|motion| Some(enter_note(motion.enter?.r#type).to_string()))
        .collect();
    if found
        .iter()
        .any(|motion| motion.enter.is_some_and(|enter| enter.stagger > 0))
    {
        enters.push(
            "with a stagger the children play it, each that much after the one before".to_string(),
        );
    }
    let loops = found
        .iter()
        .filter_map(|motion| Some(loop_note(motion.repeat?.r#type).to_string()))
        .collect();
    let presses = found
        .iter()
        .filter_map(|motion| Some(press_note(motion.press?).to_string()))
        .collect();
    let mut screens: Vec<String> = transitions
        .iter()
        .map(|transition| transition_note(transition, target))
        .collect();
    let incoming = flows.incoming.iter().map(|f| (f.action, &f.transition));
    let outgoing = flows.outgoing.iter().map(|f| (f.action, &f.transition));
    for (action, _) in incoming.chain(outgoing).filter(|(_, set)| set.is_none()) {
        match action {
            Action::Back => screens.push("back reverses the way in".to_string()),
            Action::Overlay => screens.push(
                "an overlay takes 300 ms: at the bottom it slides up, at the top it slides down, in the center it scales and fades in; closing reverses it"
                    .to_string(),
            ),
            _ => {}
        }
    }
    let [enter_with, loop_with, press_with] = match target {
        ExportTarget::Web => [
            "`@keyframes` and `animation-fill-mode: backwards`",
            "`animation-iteration-count: infinite`",
            "`:active`",
        ],
        ExportTarget::Flutter => [
            "`TweenAnimationBuilder`, or one `AnimationController` with an `Interval` per child",
            "`AnimationController..repeat()`",
            "`InkWell` (ripple) or `AnimatedScale`",
        ],
        ExportTarget::Compose => [
            "`Animatable` with `tween(ms, easing = ...)`",
            "`rememberInfiniteTransition`",
            "`clickable(indication = ripple())` or `collectIsPressedAsState`",
        ],
        ExportTarget::Rn => [
            "Reanimated `withDelay(ms, withTiming(to, { duration, easing }))`",
            "`withRepeat(withTiming(...), -1)`",
            "`Pressable`, `android_ripple` for the ripple",
        ],
    };
    let how: Vec<String> = [
        line("Enter", unique(enters), enter_with),
        line("Loop", unique(loops), loop_with),
        line("Press", unique(presses), press_with),
        line("Screens", unique(screens), ""),
    ]
    .into_iter()
    .flatten()
    .collect();
    (!how.is_empty()).then_some(MotionBrief { easings, how })
}
