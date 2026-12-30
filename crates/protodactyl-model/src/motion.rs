use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum EasingName {
    Linear,
    EaseIn,
    EaseOut,
    EaseInOut,
    Standard,
    Emphasized,
    Spring,
    Bounce,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(
    untagged,
    expecting = "easing is linear, ease-in, ease-out, ease-in-out, standard, emphasized, spring, bounce or four numbers such as [0.2, 0, 0, 1]"
)]
pub enum Easing {
    Named(EasingName),
    Bezier([f64; 4]),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum EnterKind {
    Fade,
    SlideUp,
    SlideDown,
    SlideLeft,
    SlideRight,
    Scale,
    Pop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum LoopKind {
    Spin,
    Pulse,
    Shimmer,
    Bounce,
    Blink,
    Slide,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum PressKind {
    None,
    Highlight,
    Ripple,
    Scale,
}

fn is_zero(value: &u32) -> bool {
    *value == 0
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EnterMotion {
    pub r#type: EnterKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration: Option<u32>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub delay: u32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub stagger: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub easing: Option<Easing>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LoopMotion {
    pub r#type: LoopKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration: Option<u32>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub delay: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Motion {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enter: Option<EnterMotion>,
    #[serde(default, rename = "loop", skip_serializing_if = "Option::is_none")]
    pub repeat: Option<LoopMotion>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub press: Option<PressKind>,
}

impl Motion {
    pub fn is_empty(&self) -> bool {
        self.enter.is_none() && self.repeat.is_none() && self.press.is_none()
    }

    pub fn over(self, base: Motion) -> Motion {
        Motion {
            enter: self.enter.or(base.enter),
            repeat: self.repeat.or(base.repeat),
            press: self.press.or(base.press),
        }
    }
}

pub const MAX_MOTION_MS: u32 = 10_000;

fn bezier(t: f64, [x1, y1, x2, y2]: [f64; 4]) -> f64 {
    let at = |s: f64, a: f64, b: f64| {
        let r = 1.0 - s;
        3.0 * r * r * s * a + 3.0 * r * s * s * b + s * s * s
    };
    let (mut low, mut high) = (0.0, 1.0);
    let mut s = t;
    for _ in 0..24 {
        let x = at(s, x1, x2);
        if (x - t).abs() < 1.0e-6 {
            break;
        }
        if x < t {
            low = s;
        } else {
            high = s;
        }
        s = (low + high) / 2.0;
    }
    at(s, y1, y2)
}

impl Easing {
    pub const STANDARD: Easing = Easing::Named(EasingName::Standard);

    pub fn control_points(self) -> Option<[f64; 4]> {
        match self {
            Easing::Bezier(points) => Some(points),
            Easing::Named(name) => match name {
                EasingName::Linear => Some([0.0, 0.0, 1.0, 1.0]),
                EasingName::EaseIn => Some([0.42, 0.0, 1.0, 1.0]),
                EasingName::EaseOut => Some([0.0, 0.0, 0.58, 1.0]),
                EasingName::EaseInOut => Some([0.42, 0.0, 0.58, 1.0]),
                EasingName::Standard => Some([0.2, 0.0, 0.0, 1.0]),
                EasingName::Emphasized => Some([0.05, 0.7, 0.1, 1.0]),
                EasingName::Spring | EasingName::Bounce => None,
            },
        }
    }

    pub fn at(self, t: f64) -> f64 {
        if t <= 0.0 {
            return 0.0;
        }
        if t >= 1.0 {
            return 1.0;
        }
        match self {
            Easing::Named(EasingName::Linear) => t,
            Easing::Named(EasingName::Spring) => {
                let settle = (-7.0 * t).exp();
                let phase = 9.0 * t;
                1.0 - settle * (phase.cos() + 7.0 / 9.0 * phase.sin()) * (1.0 - t.powi(6))
            }
            Easing::Named(EasingName::Bounce) => {
                const N: f64 = 7.5625;
                const D: f64 = 2.75;
                let hop = |shift: f64, floor: f64| {
                    let u = t - shift / D;
                    N * u * u + floor
                };
                if t < 1.0 / D {
                    hop(0.0, 0.0)
                } else if t < 2.0 / D {
                    hop(1.5, 0.75)
                } else if t < 2.5 / D {
                    hop(2.25, 0.9375)
                } else {
                    hop(2.625, 0.984375)
                }
            }
            other => bezier(t, other.control_points().unwrap_or([0.0, 0.0, 1.0, 1.0])),
        }
    }
}

impl EnterMotion {
    pub fn timing(&self) -> (u32, Easing) {
        let (duration, easing) = match self.r#type {
            EnterKind::Fade => (250, EasingName::EaseOut),
            EnterKind::Scale => (250, EasingName::Standard),
            EnterKind::Pop => (450, EasingName::Spring),
            _ => (350, EasingName::Emphasized),
        };
        (
            self.duration.unwrap_or(duration),
            self.easing.unwrap_or(Easing::Named(easing)),
        )
    }
}

impl LoopMotion {
    pub fn period(&self) -> u32 {
        self.duration.unwrap_or(match self.r#type {
            LoopKind::Spin | LoopKind::Bounce => 900,
            LoopKind::Pulse => 1600,
            LoopKind::Shimmer => 1400,
            LoopKind::Blink => 1060,
            LoopKind::Slide => 1500,
        })
    }
}
