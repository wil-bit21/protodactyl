mod compose;
mod flutter;
mod rn;
mod web;

use protodactyl_model::{ErrorCode, ProtodactylError, ResolvedShadow, Result, TokenType, Tokens};
use serde_json::Value;

use crate::naming::{ExportTarget, TokenHolder, name_collisions, token_name};

#[derive(Debug)]
pub(crate) struct ExportEntry {
    pub(crate) path: String,
    pub(crate) kind: TokenType,
    pub(crate) values: Vec<Value>,
    pub(crate) shadows: Vec<Vec<ResolvedShadow>>,
    pub(crate) modes: Vec<String>,
}

#[derive(Debug)]
pub(crate) struct ExportData {
    pub(crate) modes: Vec<String>,
    pub(crate) has_modes: bool,
    pub(crate) entries: Vec<ExportEntry>,
}

impl ExportData {
    fn new(tokens: &Tokens) -> Result<Self> {
        let has_modes = !tokens.modes.is_empty();
        let modes = if has_modes {
            tokens.modes.clone()
        } else {
            vec!["values".to_string()]
        };
        let mut entries = Vec::with_capacity(tokens.entries().len());
        for (path, token) in tokens.entries() {
            let mut values = Vec::with_capacity(modes.len());
            let mut shadows = Vec::new();
            for mode in &modes {
                let mode = has_modes.then_some(mode.as_str());
                if token.kind == TokenType::Shadow {
                    shadows.push(tokens.resolve_shadow(path, mode)?);
                    values.push(Value::Null);
                } else {
                    values.push(tokens.resolve(path, mode)?);
                }
            }
            entries.push(ExportEntry {
                path: path.clone(),
                kind: token.kind,
                values,
                shadows,
                modes: tokens.modes.clone(),
            });
        }
        Ok(Self {
            modes,
            has_modes,
            entries,
        })
    }
}

pub fn export_tokens(target: ExportTarget, tokens: &Tokens) -> Result<String> {
    if let Some(collision) = name_collisions(target, tokens).into_iter().next() {
        return Err(
            ProtodactylError::new(ErrorCode::InvalidValue, collision.message()).with_hint(format!(
                "rename {:?} or {:?} so their exported names differ",
                collision.first, collision.second
            )),
        );
    }
    let data = ExportData::new(tokens)?;
    match target {
        ExportTarget::Flutter => flutter::generate(&data),
        ExportTarget::Compose => compose::generate(&data),
        ExportTarget::Rn => rn::generate(&data),
        ExportTarget::Web => web::generate(&data),
    }
}

pub fn first_mode_only_tokens(target: ExportTarget, tokens: &Tokens) -> Vec<String> {
    if target == ExportTarget::Web || tokens.modes.len() < 2 {
        return Vec::new();
    }
    let mut paths = Vec::new();
    for (path, token) in tokens.entries() {
        if matches!(token.kind, TokenType::Color | TokenType::Shadow) {
            continue;
        }
        let mut values = tokens
            .modes
            .iter()
            .filter_map(|mode| tokens.resolve(path, Some(mode)).ok());
        if let Some(first) = values.next()
            && values.any(|value| value != first)
        {
            paths.push(path.clone());
        }
    }
    paths
}

pub(crate) fn finish(lines: Vec<String>) -> String {
    format!("{}\n", lines.join("\n"))
}

pub(crate) fn color_hex(value: &Value, path: &str) -> Result<String> {
    let hex = value.as_str().ok_or_else(|| invalid(path, "a hex color"))?;
    let color =
        protodactyl_model::Color::parse_hex(hex).map_err(|_| invalid(path, "a valid hex color"))?;
    Ok(if color.a == 255 {
        format!("#{:02X}{:02X}{:02X}", color.r, color.g, color.b)
    } else {
        format!(
            "#{:02X}{:02X}{:02X}{:02X}",
            color.r, color.g, color.b, color.a
        )
    })
}

pub(crate) fn plain_number(value: f64) -> String {
    if value == 0.0 {
        "0".to_string()
    } else if value.fract() == 0.0 {
        format!("{value:.0}")
    } else {
        value.to_string()
    }
}

pub(crate) fn shadow_hex(color: protodactyl_model::Color) -> String {
    if color.a == 255 {
        format!("#{:02X}{:02X}{:02X}", color.r, color.g, color.b)
    } else {
        format!(
            "#{:02X}{:02X}{:02X}{:02X}",
            color.r, color.g, color.b, color.a
        )
    }
}

pub(crate) fn shadow_argb(color: protodactyl_model::Color) -> String {
    format!(
        "0x{:02X}{:02X}{:02X}{:02X}",
        color.a, color.r, color.g, color.b
    )
}

pub(crate) fn css_shadow_list(layers: &[ResolvedShadow]) -> String {
    layers
        .iter()
        .map(|layer| {
            format!(
                "{}{}px {}px {}px {}px {}",
                if layer.inset { "inset " } else { "" },
                plain_number(layer.offset_x),
                plain_number(layer.offset_y),
                plain_number(layer.blur),
                plain_number(layer.spread),
                shadow_hex(layer.color)
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

pub(crate) fn argb_color(value: &Value, path: &str) -> Result<String> {
    let hex = value.as_str().ok_or_else(|| invalid(path, "a hex color"))?;
    let color =
        protodactyl_model::Color::parse_hex(hex).map_err(|_| invalid(path, "a valid hex color"))?;
    Ok(format!(
        "0x{:02X}{:02X}{:02X}{:02X}",
        color.a, color.r, color.g, color.b
    ))
}

pub(crate) fn number(value: &Value, path: &str) -> Result<String> {
    let number = value
        .as_number()
        .ok_or_else(|| invalid(path, "a number"))?
        .to_string();
    Ok(number.strip_suffix(".0").unwrap_or(&number).to_string())
}

pub(crate) fn string_field<'a>(value: &'a Value, field: &str, path: &str) -> Result<&'a str> {
    value
        .get(field)
        .and_then(Value::as_str)
        .ok_or_else(|| invalid(path, &format!("a string {field} field")))
}

pub(crate) fn number_field(value: &Value, field: &str, path: &str) -> Result<String> {
    let field_value = value
        .get(field)
        .ok_or_else(|| invalid(path, &format!("a {field} field")))?;
    number(field_value, path)
}

pub(crate) fn member(entry: &ExportEntry, target: ExportTarget) -> String {
    token_name(target, &entry.path, entry.kind, &entry.modes).member
}

pub(crate) fn entries_in_holder(
    data: &ExportData,
    target: ExportTarget,
    holder: TokenHolder,
) -> Vec<&ExportEntry> {
    data.entries
        .iter()
        .filter(|entry| token_name(target, &entry.path, entry.kind, &entry.modes).holder == holder)
        .collect()
}

pub(crate) fn integer(value: &Value, path: &str) -> Result<String> {
    let value = value
        .as_number()
        .ok_or_else(|| invalid(path, "an integer"))?;
    if let Some(value) = value.as_i64() {
        return Ok(value.to_string());
    }
    if let Some(value) = value.as_u64() {
        return Ok(value.to_string());
    }
    let value = value
        .as_f64()
        .filter(|value| value.fract() == 0.0)
        .ok_or_else(|| invalid(path, "an integer"))?;
    Ok(format!("{value:.0}"))
}

pub(crate) fn invalid(path: &str, expected: &str) -> ProtodactylError {
    ProtodactylError::new(
        ErrorCode::InvalidValue,
        format!("cannot export token {path:?}: expected {expected}"),
    )
}
