use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::de::{Deserializer, Error as _};
use serde::{Deserialize, Serialize};

use crate::id::NodeId;
use crate::node::Node;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Override {
    #[serde(default, skip_serializing_if = "OverrideOp::is_set")]
    pub op: OverrideOp,
    pub target: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node: Option<Node>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[serde(serialize_with = "crate::canonical::ser_in_order")]
    pub set: BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum OverrideOp {
    #[default]
    Set,
    Add,
    Remove,
    Replace,
}

impl OverrideOp {
    pub fn is_set(&self) -> bool {
        *self == OverrideOp::Set
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            OverrideOp::Set => "set",
            OverrideOp::Add => "add",
            OverrideOp::Remove => "remove",
            OverrideOp::Replace => "replace",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum StatusBarStyle {
    #[default]
    Auto,
    LightContent,
    DarkContent,
}

const STATUS_BAR_HINT: &str = "a status bar style is \"auto\", \"light-content\" or \"dark-content\", or a map from mode to one of them like {\"light\": \"dark-content\", \"dark\": \"light-content\"}";

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum StatusBarSetting {
    Style(StatusBarStyle),
    PerMode(BTreeMap<String, StatusBarStyle>),
}

fn parse_style(value: serde_json::Value) -> Result<StatusBarStyle, String> {
    match &value {
        serde_json::Value::String(text) => match text.as_str() {
            "auto" => Ok(StatusBarStyle::Auto),
            "light-content" => Ok(StatusBarStyle::LightContent),
            "dark-content" => Ok(StatusBarStyle::DarkContent),
            _ => Err(format!(
                "invalid status bar style {text:?}: {STATUS_BAR_HINT}"
            )),
        },
        other => Err(format!(
            "invalid status bar style {other}: {STATUS_BAR_HINT}"
        )),
    }
}

impl<'de> Deserialize<'de> for StatusBarSetting {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(deserializer)?;
        match value {
            serde_json::Value::Object(map) => map
                .into_iter()
                .map(|(mode, style)| parse_style(style).map(|style| (mode, style)))
                .collect::<Result<BTreeMap<_, _>, _>>()
                .map(StatusBarSetting::PerMode)
                .map_err(D::Error::custom),
            other => parse_style(other)
                .map(StatusBarSetting::Style)
                .map_err(D::Error::custom),
        }
    }
}

impl StatusBarSetting {
    pub fn style_for(&self, mode: Option<&str>) -> StatusBarStyle {
        match self {
            StatusBarSetting::Style(style) => *style,
            StatusBarSetting::PerMode(map) => mode
                .and_then(|mode| map.get(mode))
                .copied()
                .unwrap_or_default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct State {
    #[serde(default, rename = "statusBar", skip_serializing_if = "Option::is_none")]
    pub status_bar: Option<StatusBarSetting>,
    pub overrides: Vec<Override>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Annotation {
    pub target: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Screen {
    pub schema: String,
    pub id: NodeId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(default, rename = "statusBar", skip_serializing_if = "Option::is_none")]
    pub status_bar: Option<StatusBarSetting>,
    pub root: Node,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub states: BTreeMap<String, State>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub annotations: Vec<Annotation>,
}

impl Screen {
    pub fn state_added_nodes(&self) -> impl Iterator<Item = (&str, &Node)> {
        self.states.iter().flat_map(|(name, state)| {
            state
                .overrides
                .iter()
                .filter(|ov| matches!(ov.op, OverrideOp::Add | OverrideOp::Replace))
                .filter_map(|ov| ov.node.as_ref())
                .flat_map(|node| node.walk())
                .map(move |node| (name.as_str(), node))
        })
    }

    pub fn find_state_added(&self, id: &str) -> Option<&Node> {
        self.state_added_nodes()
            .find(|(_, node)| node.id.as_str() == id)
            .map(|(_, node)| node)
    }
}
