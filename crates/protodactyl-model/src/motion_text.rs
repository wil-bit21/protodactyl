use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::error::{ErrorCode, ProtodactylError, Result};
use crate::flows::{Transition, TransitionType};
use crate::motion::{Direction, Easing, EnterMotion, LoopMotion, PressKind};
use crate::suggest::closest;

pub const TRANSITION_NAMES: [&str; 10] = [
    "instant",
    "push",
    "slide",
    "dissolve",
    "modal",
    "zoom",
    "shared-axis",
    "fade-through",
    "expand",
    "smart",
];
pub const EASING_NAMES: [&str; 8] = [
    "linear",
    "ease-in",
    "ease-out",
    "ease-in-out",
    "standard",
    "emphasized",
    "spring",
    "bounce",
];
pub const DIRECTION_NAMES: [&str; 4] = ["left", "right", "up", "down"];
pub const ENTER_NAMES: [&str; 7] = [
    "fade",
    "slide-up",
    "slide-down",
    "slide-left",
    "slide-right",
    "scale",
    "pop",
];
pub const LOOP_NAMES: [&str; 6] = ["spin", "pulse", "shimmer", "bounce", "blink", "slide"];
pub const PRESS_NAMES: [&str; 4] = ["none", "highlight", "ripple", "scale"];

const TRANSITION_FORM: &str = "<type>[:<ms>[:<easing>[:<direction>]]], for example push:300:spring";
const ENTER_FORM: &str =
    "<type>[:<ms>[:<easing>]][:delay=<ms>][:stagger=<ms>], for example slide-up:300:stagger=60";
const LOOP_FORM: &str = "<type>[:<ms>][:delay=<ms>], for example spin:900";

fn invalid(message: String, hint: String) -> ProtodactylError {
    ProtodactylError::new(ErrorCode::InvalidValue, message).with_hint(hint)
}

fn choice<T: DeserializeOwned>(what: &str, word: &str, known: &[&str]) -> Result<T> {
    if let Ok(found) = serde_json::from_value(Value::String(word.to_string())) {
        return Ok(found);
    }
    let list = known.join(", ");
    Err(invalid(
        format!("unknown {what} {word:?}"),
        match closest(word, known.iter().copied()) {
            Some(near) => format!("did you mean {near:?}? choices: {list}"),
            None => format!("choices: {list}"),
        },
    ))
}

fn millis(raw: &str) -> Option<u32> {
    raw.strip_suffix("ms").unwrap_or(raw).parse().ok()
}

#[derive(Default)]
struct Extras {
    duration: Option<u32>,
    easing: Option<Easing>,
    direction: Option<Direction>,
    delay: Option<u32>,
    stagger: Option<u32>,
}

fn put<T>(slot: &mut Option<T>, value: T) -> bool {
    slot.replace(value).is_none()
}

fn easing(word: &str) -> Option<Easing> {
    if !word.contains(',') {
        return serde_json::from_value(Value::String(word.to_string())).ok();
    }
    let points: Vec<f64> = word
        .split(',')
        .map(|part| part.trim().parse().ok())
        .collect::<Option<_>>()?;
    points.try_into().ok().map(Easing::Bezier)
}

fn extras(raw: &str, form: &str, keys: &[&str], eased: bool, turned: bool) -> Result<Extras> {
    let mut found = Extras::default();
    for word in raw.split(':').skip(1) {
        let fresh = if let Some((key, value)) = word
            .split_once('=')
            .filter(|(key, value)| keys.contains(key) && millis(value).is_some())
        {
            let value = millis(value).unwrap_or_default();
            match key {
                "delay" => put(&mut found.delay, value),
                _ => put(&mut found.stagger, value),
            }
        } else if let Some(value) = millis(word) {
            put(&mut found.duration, value)
        } else if let Some(value) = easing(word).filter(|_| eased) {
            put(&mut found.easing, value)
        } else if let Some(value) = serde_json::from_value(Value::String(word.to_string()))
            .ok()
            .filter(|_| turned)
        {
            put(&mut found.direction, value)
        } else {
            let mut known: Vec<&str> = Vec::new();
            if eased {
                known.extend(EASING_NAMES);
            }
            if turned {
                known.extend(DIRECTION_NAMES);
            }
            let near = closest(word, known.into_iter())
                .map(|near| format!("did you mean {near:?}? "))
                .unwrap_or_default();
            return Err(invalid(
                format!("cannot read {word:?} in {raw:?}"),
                format!("{near}write {form}; times are whole milliseconds"),
            ));
        };
        if !fresh {
            return Err(invalid(
                format!("{raw:?} sets the same value twice, at {word:?}"),
                format!("write {form}"),
            ));
        }
    }
    Ok(found)
}

fn head(raw: &str) -> &str {
    raw.split(':').next().unwrap_or_default()
}

pub fn parse_transition(raw: &str) -> Result<Transition> {
    let r#type: TransitionType = choice("transition type", head(raw), &TRANSITION_NAMES)?;
    let extras = extras(raw, TRANSITION_FORM, &[], true, true)?;
    Ok(Transition {
        r#type,
        duration: extras.duration.unwrap_or(r#type.default_duration()),
        easing: extras.easing,
        direction: extras.direction,
    })
}

pub fn parse_enter(raw: &str) -> Result<EnterMotion> {
    let r#type = choice("enter motion", head(raw), &ENTER_NAMES)?;
    let extras = extras(raw, ENTER_FORM, &["delay", "stagger"], true, false)?;
    Ok(EnterMotion {
        r#type,
        duration: extras.duration,
        delay: extras.delay.unwrap_or_default(),
        stagger: extras.stagger.unwrap_or_default(),
        easing: extras.easing,
    })
}

pub fn parse_loop(raw: &str) -> Result<LoopMotion> {
    let r#type = choice("loop motion", head(raw), &LOOP_NAMES)?;
    let extras = extras(raw, LOOP_FORM, &["delay"], false, false)?;
    Ok(LoopMotion {
        r#type,
        duration: extras.duration,
        delay: extras.delay.unwrap_or_default(),
    })
}

pub fn parse_press(raw: &str) -> Result<PressKind> {
    choice("press feedback", raw, &PRESS_NAMES)
}

fn name(value: &impl Serialize) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|value| value.as_str().map(str::to_string))
        .unwrap_or_default()
}

pub fn easing_text(easing: Easing) -> String {
    match easing {
        Easing::Named(named) => name(&named),
        Easing::Bezier(points) => points.map(|point| point.to_string()).join(","),
    }
}

pub fn transition_text(transition: &Transition) -> String {
    let mut text = format!("{}:{}", name(&transition.r#type), transition.duration);
    if let Some(easing) = transition.easing {
        text.push_str(&format!(":{}", easing_text(easing)));
    }
    if let Some(direction) = &transition.direction {
        text.push_str(&format!(":{}", name(direction)));
    }
    text
}

pub fn enter_text(enter: &EnterMotion) -> String {
    let mut text = name(&enter.r#type);
    if let Some(duration) = enter.duration {
        text.push_str(&format!(":{duration}"));
    }
    if let Some(easing) = enter.easing {
        text.push_str(&format!(":{}", easing_text(easing)));
    }
    for (key, value) in [("delay", enter.delay), ("stagger", enter.stagger)] {
        if value > 0 {
            text.push_str(&format!(":{key}={value}"));
        }
    }
    text
}

pub fn loop_text(repeat: &LoopMotion) -> String {
    let mut text = name(&repeat.r#type);
    if let Some(duration) = repeat.duration {
        text.push_str(&format!(":{duration}"));
    }
    if repeat.delay > 0 {
        text.push_str(&format!(":delay={}", repeat.delay));
    }
    text
}

pub fn press_text(press: PressKind) -> String {
    name(&press)
}
