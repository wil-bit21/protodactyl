use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::id::NodeId;
use crate::node::Node;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum PropType {
    Text,
    Icon,
    Color,
    Boolean,
    Number,
    Instance,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PropDef {
    pub r#type: PropType,
    #[serde(serialize_with = "crate::canonical::ser_in_order")]
    pub default: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VariantRule {
    #[serde(serialize_with = "crate::canonical::ser_in_order")]
    pub when: BTreeMap<String, serde_json::Value>,
    pub target: String,
    #[serde(serialize_with = "crate::canonical::ser_in_order")]
    pub set: BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Component {
    pub schema: String,
    pub id: NodeId,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub props: BTreeMap<String, PropDef>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[serde(serialize_with = "crate::canonical::ser_in_order")]
    pub variants: BTreeMap<String, Vec<serde_json::Value>>,
    pub base: Node,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variant_rules: Vec<VariantRule>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub slots: Vec<String>,
}
