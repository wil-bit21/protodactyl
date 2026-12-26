use std::borrow::Cow;
use std::fmt;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::color::Color;
use crate::error::{ErrorCode, ProtodactylError, Result};
use crate::id::is_kebab;

pub fn ser_num<S: Serializer>(v: &f64, s: S) -> std::result::Result<S::Ok, S::Error> {
    if v.is_finite() && v.fract() == 0.0 && v.abs() < 9_007_199_254_740_992.0 {
        s.serialize_i64(*v as i64)
    } else {
        s.serialize_f64(*v)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct TokenRef(String);

impl TokenRef {
    pub fn parse(s: &str) -> Result<TokenRef> {
        let invalid = || {
            ProtodactylError::new(
                ErrorCode::InvalidValue,
                format!("invalid token reference {s:?}"),
            )
            .with_hint("token references look like \"{color.primary}\" or \"{space.2}\"")
        };
        let path = s
            .strip_prefix('{')
            .and_then(|rest| rest.strip_suffix('}'))
            .ok_or_else(invalid)?;
        if path.split('.').all(is_kebab) {
            Ok(TokenRef(path.to_string()))
        } else {
            Err(invalid())
        }
    }

    pub fn path(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for TokenRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{{{}}}", self.0)
    }
}

impl TryFrom<String> for TokenRef {
    type Error = ProtodactylError;

    fn try_from(s: String) -> Result<Self> {
        TokenRef::parse(&s)
    }
}

impl From<TokenRef> for String {
    fn from(t: TokenRef) -> String {
        t.to_string()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Dim {
    Px(f64),
    Token(TokenRef),
}

impl Serialize for Dim {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        match self {
            Dim::Px(v) => ser_num(v, s),
            Dim::Token(t) => t.serialize(s),
        }
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawDim {
    Num(f64),
    Str(String),
}

impl<'de> Deserialize<'de> for Dim {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        let raw = RawDim::deserialize(d).map_err(|_| {
            D::Error::custom("invalid dimension: expected a number or a token like \"{space.sm}\"")
        })?;
        match raw {
            RawDim::Num(v) => Ok(Dim::Px(v)),
            RawDim::Str(s) => TokenRef::parse(&s).map(Dim::Token).map_err(|_| {
                D::Error::custom(format!(
                    "invalid dimension {s:?}: expected a number or a token like \"{{space.sm}}\""
                ))
            }),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum SizeValue {
    Px(f64),
    Hug,
    Fill,
    Token(TokenRef),
}

impl Serialize for SizeValue {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        match self {
            SizeValue::Px(v) => ser_num(v, s),
            SizeValue::Hug => s.serialize_str("hug"),
            SizeValue::Fill => s.serialize_str("fill"),
            SizeValue::Token(t) => t.serialize(s),
        }
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawSize {
    Num(f64),
    Str(String),
}

impl<'de> Deserialize<'de> for SizeValue {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        let raw = RawSize::deserialize(d).map_err(|_| {
            D::Error::custom("invalid size: expected a number, \"hug\", \"fill\" or a token like \"{size.card}\"")
        })?;
        match raw {
            RawSize::Num(v) => Ok(SizeValue::Px(v)),
            RawSize::Str(s) => match s.as_str() {
                "hug" => Ok(SizeValue::Hug),
                "fill" => Ok(SizeValue::Fill),
                _ => TokenRef::parse(&s).map(SizeValue::Token).map_err(|_| {
                    D::Error::custom(format!(
                        "invalid size {s:?}: expected a number, \"hug\", \"fill\" or a token like \"{{size.card}}\""
                    ))
                }),
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum ColorValue {
    Hex(Color),
    Token(TokenRef),
}

impl TryFrom<String> for ColorValue {
    type Error = ProtodactylError;

    fn try_from(s: String) -> Result<Self> {
        if s.starts_with('{') {
            TokenRef::parse(&s).map(ColorValue::Token)
        } else {
            Color::parse_hex(&s).map(ColorValue::Hex).map_err(|e| {
                e.with_hint("use #RGB, #RRGGBB, #RRGGBBAA or a token like \"{color.primary}\"")
            })
        }
    }
}

impl From<ColorValue> for String {
    fn from(c: ColorValue) -> String {
        match c {
            ColorValue::Hex(c) => c.to_hex(),
            ColorValue::Token(t) => t.to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct GradientStop {
    #[serde(serialize_with = "ser_num")]
    pub at: f64,
    pub color: ColorValue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ImageFit {
    #[default]
    Cover,
    Contain,
    Fill,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum PlaceholderStyle {
    #[default]
    Photo,
    Avatar,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Paint {
    Color(ColorValue),
    Linear {
        angle: f64,
        stops: Vec<GradientStop>,
    },
    Radial {
        stops: Vec<GradientStop>,
    },
    Image {
        src: String,
        fit: ImageFit,
    },
    Placeholder {
        seed: String,
        label: Option<String>,
        style: PlaceholderStyle,
    },
}

#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "lowercase")]
enum PaintObject {
    Linear {
        #[serde(serialize_with = "ser_num")]
        angle: f64,
        stops: Vec<GradientStop>,
    },
    Radial {
        stops: Vec<GradientStop>,
    },
    Image {
        src: String,
        #[serde(default)]
        fit: ImageFit,
    },
    Placeholder {
        seed: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        #[serde(default)]
        style: PlaceholderStyle,
    },
}

impl From<PaintObject> for Paint {
    fn from(o: PaintObject) -> Paint {
        match o {
            PaintObject::Linear { angle, stops } => Paint::Linear { angle, stops },
            PaintObject::Radial { stops } => Paint::Radial { stops },
            PaintObject::Image { src, fit } => Paint::Image { src, fit },
            PaintObject::Placeholder { seed, label, style } => {
                Paint::Placeholder { seed, label, style }
            }
        }
    }
}

impl Serialize for Paint {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        let object = match self {
            Paint::Color(c) => return c.serialize(s),
            Paint::Linear { angle, stops } => PaintObject::Linear {
                angle: *angle,
                stops: stops.clone(),
            },
            Paint::Radial { stops } => PaintObject::Radial {
                stops: stops.clone(),
            },
            Paint::Image { src, fit } => PaintObject::Image {
                src: src.clone(),
                fit: *fit,
            },
            Paint::Placeholder { seed, label, style } => PaintObject::Placeholder {
                seed: seed.clone(),
                label: label.clone(),
                style: *style,
            },
        };
        object.serialize(s)
    }
}

impl<'de> Deserialize<'de> for Paint {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(d)?;
        match value {
            serde_json::Value::String(s) => ColorValue::try_from(s)
                .map(Paint::Color)
                .map_err(D::Error::custom),
            serde_json::Value::Object(_) => serde_json::from_value::<PaintObject>(value)
                .map(Paint::from)
                .map_err(|e| {
                    D::Error::custom(format!(
                        "invalid paint object ({e}); \"type\" is one of linear, radial, image or placeholder, and a placeholder needs a \"seed\""
                    ))
                }),
            other => Err(D::Error::custom(format!(
                "invalid paint {other}: expected a color string, a token like \"{{color.primary}}\" or an object with \"type\" of linear, radial, image or placeholder"
            ))),
        }
    }
}

pub fn ser_opt_num<S: Serializer>(v: &Option<f64>, s: S) -> std::result::Result<S::Ok, S::Error> {
    match v {
        Some(v) => ser_num(v, s),
        None => s.serialize_none(),
    }
}

struct Num<'a>(&'a f64);

impl Serialize for Num<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        ser_num(self.0, s)
    }
}

pub fn ser_num_vec<S: Serializer>(v: &[f64], s: S) -> std::result::Result<S::Ok, S::Error> {
    use serde::ser::SerializeSeq;
    let mut seq = s.serialize_seq(Some(v.len()))?;
    for n in v {
        seq.serialize_element(&Num(n))?;
    }
    seq.end()
}

const TOKEN_REF_PATTERN: &str = r"^\{[a-z0-9.-]+\}$";
const COLOR_PATTERN: &str = r"^(#([0-9a-fA-F]{3}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})|\{[a-z0-9.-]+\})$";

impl JsonSchema for TokenRef {
    fn schema_name() -> Cow<'static, str> {
        "TokenRef".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "string",
            "pattern": TOKEN_REF_PATTERN,
            "description": "Token reference such as {color.primary}"
        })
    }
}

impl JsonSchema for Dim {
    fn schema_name() -> Cow<'static, str> {
        "Dim".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "oneOf": [
                { "type": "number" },
                generator.subschema_for::<TokenRef>()
            ]
        })
    }
}

impl JsonSchema for SizeValue {
    fn schema_name() -> Cow<'static, str> {
        "SizeValue".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "oneOf": [
                { "type": "number" },
                { "enum": ["hug", "fill"] },
                generator.subschema_for::<TokenRef>()
            ]
        })
    }
}

impl JsonSchema for ColorValue {
    fn schema_name() -> Cow<'static, str> {
        "ColorValue".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "string",
            "pattern": COLOR_PATTERN,
            "description": "#RGB, #RRGGBB, #RRGGBBAA or a token reference such as {color.primary}"
        })
    }
}

impl JsonSchema for Paint {
    fn schema_name() -> Cow<'static, str> {
        "Paint".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "oneOf": [
                generator.subschema_for::<ColorValue>(),
                generator.subschema_for::<PaintObject>()
            ]
        })
    }
}
