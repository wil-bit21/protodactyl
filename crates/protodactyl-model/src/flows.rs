use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::id::NodeAddress;
use crate::motion::{Direction, Easing};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Trigger {
    Tap,
    LongPress,
    SwipeLeft,
    SwipeRight,
    AfterDelay,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Action {
    Navigate,
    Back,
    Overlay,
    CloseOverlay,
    OpenUrl,
    SetState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum TransitionType {
    Instant,
    Push,
    Slide,
    Dissolve,
    Modal,
    Zoom,
    SharedAxis,
    FadeThrough,
    Expand,
    Smart,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum OverlayPosition {
    Center,
    Top,
    Bottom,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Transition {
    pub r#type: TransitionType,
    pub duration: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub easing: Option<Easing>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<Direction>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FlowLink {
    pub from: NodeAddress,
    pub on: Trigger,
    pub action: Action,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transition: Option<Transition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<OverlayPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delay: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Flows {
    pub schema: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<String>,
    #[serde(default)]
    pub links: Vec<FlowLink>,
}

impl TransitionType {
    pub fn default_duration(self) -> u32 {
        match self {
            TransitionType::Instant => 0,
            TransitionType::Push | TransitionType::Dissolve | TransitionType::Smart => 250,
            _ => 300,
        }
    }

    pub fn takes_direction(self) -> bool {
        matches!(
            self,
            TransitionType::Push
                | TransitionType::Slide
                | TransitionType::Modal
                | TransitionType::SharedAxis
        )
    }

    pub fn default_easing(self) -> Easing {
        use crate::motion::EasingName;
        match self {
            TransitionType::Push | TransitionType::Modal | TransitionType::Expand => {
                Easing::Named(EasingName::Emphasized)
            }
            TransitionType::Dissolve => Easing::Named(EasingName::EaseInOut),
            TransitionType::Instant => Easing::Named(EasingName::Linear),
            _ => Easing::STANDARD,
        }
    }
}
