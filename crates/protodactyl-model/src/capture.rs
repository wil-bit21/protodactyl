use std::borrow::Cow;
use std::path::Path;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize, Serializer};

use crate::canonical::{from_json_bytes, to_canonical_bytes};
use crate::color::Color;
use crate::error::{ErrorCode, ProtodactylError, Result};
use crate::value::{ser_num, ser_num_vec, ser_opt_num};

pub const CAPTURE_SCHEMA: &str = "protodactyl.capture/1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum CaptureSource {
    FlutterHost,
    ComposeHost,
    RnWeb,
    RnStructural,
    Web,
    Device,
    Emulator,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum SystemUi {
    Excluded,
    Cropped,
    Included,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum StyleSource {
    Exact,
    Sampled,
    None,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdapterInfo {
    pub name: String,
    pub version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub framework_version: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Viewport {
    #[serde(serialize_with = "ser_num")]
    pub width: f64,
    #[serde(serialize_with = "ser_num")]
    pub height: f64,
    #[serde(serialize_with = "ser_num")]
    pub density: f64,
    #[serde(
        default,
        rename = "safeArea",
        skip_serializing_if = "Option::is_none",
        serialize_with = "ser_opt_box"
    )]
    pub safe_area: Option<[f64; 4]>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CapturedStyle {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<Color>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub border_color: Option<Color>,
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "ser_opt_num"
    )]
    pub font_size: Option<f64>,
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "ser_opt_num"
    )]
    pub line_height: Option<f64>,
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "ser_opt_num"
    )]
    pub radius: Option<f64>,
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "ser_opt_num"
    )]
    pub border_width: Option<f64>,
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "ser_opt_num"
    )]
    pub opacity: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_weight: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "ser_opt_box"
    )]
    pub padding: Option<[f64; 4]>,
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "ser_opt_num"
    )]
    pub gap: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shadow: Option<bool>,
}

fn ser_opt_box<S: Serializer>(
    value: &Option<[f64; 4]>,
    s: S,
) -> std::result::Result<S::Ok, S::Error> {
    match value {
        Some(items) => ser_num_vec(items, s),
        None => s.serialize_none(),
    }
}

fn nullable_string(_: &mut SchemaGenerator) -> Schema {
    json_schema!({"type": ["string", "null"]})
}

fn is_true(value: &bool) -> bool {
    *value
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Element {
    #[schemars(required, schema_with = "nullable_string")]
    pub id: Option<String>,
    pub native_type: String,
    pub role: String,
    #[serde(serialize_with = "ser_opt_box")]
    pub bounds: Option<[f64; 4]>,
    #[schemars(required, schema_with = "nullable_string")]
    pub text: Option<String>,
    #[serde(default)]
    pub style: CapturedStyle,
    pub style_source: StyleSource,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub visible: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<u32>,
    #[serde(default)]
    pub children: Vec<Element>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DeviceSettings {
    #[serde(serialize_with = "ser_num")]
    pub font_scale: f64,
    pub night_mode: bool,
    #[serde(default, skip_serializing_if = "is_zero_count")]
    pub clipped_elements: u32,
}

fn is_zero_count(value: &u32) -> bool {
    *value == 0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Capture {
    pub schema: String,
    pub source: CaptureSource,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub adapter: Option<AdapterInfo>,
    pub screen: String,
    pub state: String,
    pub device: String,
    pub viewport: Viewport,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    pub system_ui: SystemUi,
    pub elements: Vec<Element>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_info: Option<DeviceSettings>,
}

fn check_schema(capture: Capture, file: &str) -> Result<Capture> {
    if capture.schema != CAPTURE_SCHEMA {
        return Err(ProtodactylError::new(
            ErrorCode::ParseError,
            format!(
                "{file}: unsupported schema {:?}, expected {CAPTURE_SCHEMA:?}",
                capture.schema
            ),
        )
        .with_hint("regenerate the capture with a current protodactyl adapter"));
    }
    check_safe_area(&capture, file)?;
    Ok(capture)
}

fn check_safe_area(capture: &Capture, file: &str) -> Result<()> {
    let Some(insets) = capture.viewport.safe_area else {
        return Ok(());
    };
    let sides = ["top", "right", "bottom", "left"];
    let limits = [
        capture.viewport.height,
        capture.viewport.width,
        capture.viewport.height,
        capture.viewport.width,
    ];
    for ((value, side), limit) in insets.iter().zip(sides).zip(limits) {
        if !value.is_finite() || *value < 0.0 || *value > limit {
            return Err(ProtodactylError::new(
                ErrorCode::CaptureFailed,
                format!(
                    "{file}: viewport.safeArea {side} is {value}, but an inset must be between 0 and {limit}"
                ),
            )
            .with_hint(
                "write safeArea as [top, right, bottom, left] in logical pixels, or leave it out for zero",
            ));
        }
    }
    for (pair, label, limit) in [
        ((0, 2), "top + bottom", capture.viewport.height),
        ((1, 3), "right + left", capture.viewport.width),
    ] {
        let sum = insets[pair.0] + insets[pair.1];
        if sum > limit {
            return Err(ProtodactylError::new(
                ErrorCode::CaptureFailed,
                format!(
                    "{file}: viewport.safeArea {label} is {sum}, but the two insets together must not exceed {limit}"
                ),
            )
            .with_hint(
                "write safeArea as [top, right, bottom, left] in logical pixels, or leave it out for zero",
            ));
        }
    }
    Ok(())
}

fn capture_failed(path: &Path, detail: impl std::fmt::Display) -> ProtodactylError {
    ProtodactylError::new(
        ErrorCode::CaptureFailed,
        format!("{}: {detail}", path.display()),
    )
}

impl Capture {
    pub fn from_bytes(bytes: &[u8], file: &str) -> Result<Capture> {
        check_schema(from_json_bytes(bytes, file)?, file)
    }

    pub fn load(path: &Path) -> Result<Capture> {
        let file = path.display().to_string();
        let bytes = std::fs::read(path).map_err(|e| {
            capture_failed(path, format!("cannot read capture: {e}"))
                .with_hint("run the capture again or check the path")
        })?;
        let capture: Capture = from_json_bytes(&bytes, &file).map_err(|e| {
            capture_failed(path, e.message.trim_start_matches(&format!("{file}: ")))
                .with_hint("regenerate the capture with a current protodactyl adapter")
        })?;
        check_schema(capture, &file)
    }

    pub fn write(&self, path: &Path) -> Result<()> {
        let bytes = to_canonical_bytes(self);
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)
                .map_err(|e| capture_failed(path, format!("cannot create directory: {e}")))?;
        }
        let mut tmp = path.as_os_str().to_owned();
        tmp.push(".tmp");
        let tmp = std::path::PathBuf::from(tmp);
        std::fs::write(&tmp, &bytes)
            .and_then(|()| std::fs::rename(&tmp, path))
            .map_err(|e| {
                let _ = std::fs::remove_file(&tmp);
                capture_failed(path, format!("cannot write capture: {e}"))
            })
    }
}

impl JsonSchema for Color {
    fn schema_name() -> Cow<'static, str> {
        "Color".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "string",
            "pattern": "^#([0-9a-fA-F]{3}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})$",
            "description": "Hex color such as #2563EB"
        })
    }
}
