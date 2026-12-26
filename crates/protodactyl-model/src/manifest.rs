use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::devices::{DeviceProfile, builtin_devices};
use crate::value::ser_num;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Target {
    Flutter,
    Compose,
    Rn,
    Web,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FontDecl {
    pub family: String,
    pub files: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct Tolerances {
    #[serde(serialize_with = "ser_num")]
    pub position: f64,
    #[serde(serialize_with = "ser_num")]
    pub size: f64,
    #[serde(serialize_with = "ser_num")]
    pub color_delta_e: f64,
    #[serde(serialize_with = "ser_num")]
    pub font_size: f64,
    #[serde(serialize_with = "ser_num")]
    pub pixel_threshold: f64,
}

impl Default for Tolerances {
    fn default() -> Self {
        Tolerances {
            position: 2.0,
            size: 2.0,
            color_delta_e: 3.0,
            font_size: 0.5,
            pixel_threshold: 0.1,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct RnCaptureConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dev_server: Option<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub routes: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, BTreeMap<String, String>>,
}

impl RnCaptureConfig {
    pub fn is_empty(&self) -> bool {
        self.dev_server.is_none() && self.routes.is_empty() && self.params.is_empty()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct DeviceCaptureConfig {
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub links: BTreeMap<String, String>,
}

impl DeviceCaptureConfig {
    pub fn is_empty(&self) -> bool {
        self.links.is_empty()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct CaptureConfig {
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub web: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "RnCaptureConfig::is_empty")]
    pub rn: RnCaptureConfig,
    #[serde(skip_serializing_if = "DeviceCaptureConfig::is_empty")]
    pub device: DeviceCaptureConfig,
}

impl CaptureConfig {
    pub fn is_empty(&self) -> bool {
        self.web.is_empty() && self.rn.is_empty() && self.device.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Manifest {
    pub schema: String,
    pub name: String,
    pub default_device: String,
    #[serde(default)]
    pub targets: Vec<Target>,
    #[serde(default)]
    pub fonts: Vec<FontDecl>,
    #[serde(default)]
    pub id_tag_prefix: String,
    #[serde(default)]
    pub tolerances: Tolerances,
    #[serde(default)]
    pub devices: Vec<DeviceProfile>,
    #[serde(default, skip_serializing_if = "CaptureConfig::is_empty")]
    pub capture: CaptureConfig,
}

impl Manifest {
    pub fn device(&self, id: &str) -> Option<DeviceProfile> {
        self.devices
            .iter()
            .find(|d| d.id == id)
            .cloned()
            .or_else(|| builtin_devices().into_iter().find(|d| d.id == id))
    }
}
