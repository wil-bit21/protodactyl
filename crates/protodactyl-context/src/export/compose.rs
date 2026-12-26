use protodactyl_model::{ResolvedShadow, Result, TokenType};

use crate::naming::{ExportTarget, TokenHolder, identifier};

use super::{
    ExportData, ExportEntry, argb_color, entries_in_holder, finish, integer, member, number,
    number_field, plain_number, shadow_argb, string_field,
};

pub(super) fn generate(data: &ExportData) -> Result<String> {
    let colors = entries_in_holder(data, ExportTarget::Compose, TokenHolder::Colors);
    let typography = entries_in_holder(data, ExportTarget::Compose, TokenHolder::Typography);
    let spacing = entries_in_holder(data, ExportTarget::Compose, TokenHolder::Spacing);
    let radius = entries_in_holder(data, ExportTarget::Compose, TokenHolder::Radius);
    let dimens = entries_in_holder(data, ExportTarget::Compose, TokenHolder::Dimens);
    let shadows = entries_in_holder(data, ExportTarget::Compose, TokenHolder::Shadows);
    let mut lines = vec![
        "package protodactyl.tokens".to_string(),
        String::new(),
        "import androidx.compose.runtime.Composable".to_string(),
        "import androidx.compose.runtime.staticCompositionLocalOf".to_string(),
        "import androidx.compose.ui.graphics.Color".to_string(),
        "import androidx.compose.ui.text.TextStyle".to_string(),
        "import androidx.compose.ui.text.font.FontFamily".to_string(),
        "import androidx.compose.ui.text.font.FontWeight".to_string(),
        "import androidx.compose.ui.unit.dp".to_string(),
        "import androidx.compose.ui.unit.sp".to_string(),
        String::new(),
    ];
    if !shadows.is_empty() {
        lines.insert(8, "import androidx.compose.ui.unit.Dp".to_string());
    }
    if !colors.is_empty() {
        write_colors(data, &colors, &mut lines)?;
    }
    if !shadows.is_empty() {
        write_shadows(data, &shadows, &mut lines);
    }
    write_dimensions("AppSpacing", &spacing, &mut lines)?;
    write_dimensions("AppRadius", &radius, &mut lines)?;
    write_dimensions("AppDimens", &dimens, &mut lines)?;
    if !typography.is_empty() {
        write_typography(&typography, &mut lines)?;
    }
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    Ok(finish(lines))
}

fn write_colors(
    data: &ExportData,
    entries: &[&ExportEntry],
    lines: &mut Vec<String>,
) -> Result<()> {
    lines.push("data class AppColorScheme(".to_string());
    for entry in entries {
        lines.push(format!(
            "    val {}: Color,",
            member(entry, ExportTarget::Compose)
        ));
    }
    lines.push(")".to_string());
    lines.push(String::new());
    lines.push("object AppColors {".to_string());
    for (name, mode_index) in color_instances(data) {
        lines.push(format!("    val {name} = AppColorScheme("));
        for entry in entries {
            lines.push(format!(
                "        {} = Color({}),",
                member(entry, ExportTarget::Compose),
                argb_color(&entry.values[mode_index], &entry.path)?
            ));
        }
        lines.push("    )".to_string());
    }
    lines.push("}".to_string());
    lines.push(String::new());
    let default = color_instances(data)
        .into_iter()
        .find(|(name, _)| name == "light")
        .or_else(|| color_instances(data).into_iter().next())
        .map(|(name, _)| name)
        .unwrap_or_else(|| "values".to_string());
    lines.push(format!(
        "val LocalAppColors = staticCompositionLocalOf {{ AppColors.{default} }}"
    ));
    lines.push(String::new());
    for entry in entries {
        let member = member(entry, ExportTarget::Compose);
        lines.push(format!(
            "val AppColors.{member}: Color @Composable get() = LocalAppColors.current.{member}"
        ));
    }
    lines.push(String::new());
    Ok(())
}

fn protodactyl_shadow(layer: &ResolvedShadow) -> String {
    let inset = if layer.inset { ", inset = true" } else { "" };
    format!(
        "ProtodactylShadow(color = Color({}), x = {}.dp, y = {}.dp, blur = {}.dp, spread = {}.dp{inset})",
        shadow_argb(layer.color),
        plain_number(layer.offset_x),
        plain_number(layer.offset_y),
        plain_number(layer.blur),
        plain_number(layer.spread)
    )
}

fn write_shadows(data: &ExportData, entries: &[&ExportEntry], lines: &mut Vec<String>) {
    lines.push("data class ProtodactylShadow(val color: Color, val x: Dp, val y: Dp, val blur: Dp, val spread: Dp, val inset: Boolean = false)".to_string());
    lines.push(String::new());
    lines.push("data class AppShadowScheme(".to_string());
    for entry in entries {
        lines.push(format!(
            "    val {}: List<ProtodactylShadow>,",
            member(entry, ExportTarget::Compose)
        ));
    }
    lines.push(")".to_string());
    lines.push(String::new());
    lines.push("object AppShadows {".to_string());
    for (name, mode_index) in color_instances(data) {
        lines.push(format!("    val {name} = AppShadowScheme("));
        for entry in entries {
            let layers: Vec<String> = entry.shadows[mode_index]
                .iter()
                .map(protodactyl_shadow)
                .collect();
            lines.push(format!(
                "        {} = listOf({}),",
                member(entry, ExportTarget::Compose),
                layers.join(", ")
            ));
        }
        lines.push("    )".to_string());
    }
    lines.push("}".to_string());
    lines.push(String::new());
    let default = color_instances(data)
        .into_iter()
        .find(|(name, _)| name == "light")
        .or_else(|| color_instances(data).into_iter().next())
        .map(|(name, _)| name)
        .unwrap_or_else(|| "values".to_string());
    lines.push(format!(
        "val LocalAppShadows = staticCompositionLocalOf {{ AppShadows.{default} }}"
    ));
    lines.push(String::new());
    for entry in entries {
        let member = member(entry, ExportTarget::Compose);
        lines.push(format!(
            "val AppShadows.{member}: List<ProtodactylShadow> @Composable get() = LocalAppShadows.current.{member}"
        ));
    }
    lines.push(String::new());
}

fn color_instances(data: &ExportData) -> Vec<(String, usize)> {
    if data.modes.len() == 1 {
        return vec![("values".to_string(), 0)];
    }
    data.modes
        .iter()
        .enumerate()
        .map(|(index, mode)| (identifier(mode), index))
        .collect()
}

fn write_dimensions(name: &str, entries: &[&ExportEntry], lines: &mut Vec<String>) -> Result<()> {
    if entries.is_empty() {
        return Ok(());
    }
    if !lines.is_empty() && !lines.last().is_some_and(String::is_empty) {
        lines.push(String::new());
    }
    lines.push(format!("object {name} {{"));
    for entry in entries {
        let member = member(entry, ExportTarget::Compose);
        let value = &entry.values[0];
        lines.push(match entry.kind {
            TokenType::Dimension => {
                format!("    val {member} = {}.dp", number(value, &entry.path)?)
            }
            TokenType::Number => {
                format!("    val {member} = {}", number(value, &entry.path)?)
            }
            TokenType::FontFamily => format!(
                "    val {member} = \"{}\"",
                escape_double(
                    value
                        .as_str()
                        .ok_or_else(|| super::invalid(&entry.path, "a font family"))?
                )
            ),
            TokenType::FontWeight | TokenType::Duration => {
                format!("    val {member} = {}", integer(value, &entry.path)?)
            }
            TokenType::Color | TokenType::Typography | TokenType::Shadow => unreachable!(),
        });
    }
    lines.push("}".to_string());
    Ok(())
}

fn write_typography(entries: &[&ExportEntry], lines: &mut Vec<String>) -> Result<()> {
    if !lines.is_empty() && !lines.last().is_some_and(String::is_empty) {
        lines.push(String::new());
    }
    let mut families = Vec::new();
    for entry in entries {
        let family = string_field(&entry.values[0], "fontFamily", &entry.path)?.to_string();
        if !families.contains(&family) {
            families.push(family);
        }
    }
    lines.push("object AppTypography {".to_string());
    for entry in entries {
        let value = &entry.values[0];
        let family = string_field(value, "fontFamily", &entry.path)?;
        let font_size = number_field(value, "fontSize", &entry.path)?;
        let font_weight = number_field(value, "fontWeight", &entry.path)?;
        let line_height = number_field(value, "lineHeight", &entry.path)?;
        lines.push(format!(
            "    val {} = TextStyle(fontFamily = AppFonts.{}, fontSize = {font_size}.sp, fontWeight = FontWeight({font_weight}), lineHeight = {line_height}.sp)",
            member(entry, ExportTarget::Compose),
            identifier(family)
        ));
    }
    lines.push("}".to_string());
    lines.push(String::new());
    lines.push("object AppFonts {".to_string());
    for family in families {
        lines.push(format!(
            "    val {}: FontFamily = FontFamily.Default",
            identifier(&family)
        ));
    }
    lines.push("}".to_string());
    Ok(())
}

fn escape_double(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('$', "\\$")
}
