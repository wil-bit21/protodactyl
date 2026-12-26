use protodactyl_model::{ResolvedShadow, Result, TokenType};

use crate::naming::{ExportTarget, TokenHolder, identifier};

use super::{
    ExportData, ExportEntry, argb_color, entries_in_holder, finish, integer, member, number,
    number_field, plain_number, shadow_argb, string_field,
};

pub(super) fn generate(data: &ExportData) -> Result<String> {
    let colors = entries_in_holder(data, ExportTarget::Flutter, TokenHolder::Colors);
    let typography = entries_in_holder(data, ExportTarget::Flutter, TokenHolder::Typography);
    let spacing = entries_in_holder(data, ExportTarget::Flutter, TokenHolder::Spacing);
    let radius = entries_in_holder(data, ExportTarget::Flutter, TokenHolder::Radius);
    let dimens = entries_in_holder(data, ExportTarget::Flutter, TokenHolder::Dimens);
    let shadows = entries_in_holder(data, ExportTarget::Flutter, TokenHolder::Shadows);
    let mut lines = Vec::new();
    if !colors.is_empty() || !typography.is_empty() || !shadows.is_empty() {
        lines.push("import 'package:flutter/material.dart';".to_string());
        lines.push(String::new());
    }
    if !colors.is_empty() {
        write_colors(data, &colors, &mut lines)?;
        lines.push(String::new());
    }
    if !shadows.is_empty() {
        write_shadows(data, &shadows, &mut lines);
        lines.push(String::new());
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
    lines.push("class AppColors extends ThemeExtension<AppColors> {".to_string());
    for entry in entries {
        lines.push(format!(
            "  final Color {};",
            member(entry, ExportTarget::Flutter)
        ));
    }
    lines.push(String::new());
    lines.push("  const AppColors({".to_string());
    for entry in entries {
        lines.push(format!(
            "    required this.{},",
            member(entry, ExportTarget::Flutter)
        ));
    }
    lines.push("  });".to_string());
    lines.push(String::new());
    for (name, mode_index) in color_instances(data) {
        lines.push(format!("  static const {name} = AppColors("));
        for entry in entries {
            lines.push(format!(
                "    {}: Color({}),",
                member(entry, ExportTarget::Flutter),
                argb_color(&entry.values[mode_index], &entry.path)?
            ));
        }
        lines.push("  );".to_string());
        lines.push(String::new());
    }
    lines.push("  @override".to_string());
    lines.push("  AppColors copyWith({".to_string());
    for entry in entries {
        lines.push(format!(
            "    Color? {},",
            member(entry, ExportTarget::Flutter)
        ));
    }
    lines.push("  }) {".to_string());
    lines.push("    return AppColors(".to_string());
    for entry in entries {
        let member = member(entry, ExportTarget::Flutter);
        lines.push(format!("      {member}: {member} ?? this.{member},"));
    }
    lines.push("    );".to_string());
    lines.push("  }".to_string());
    lines.push(String::new());
    lines.push("  @override".to_string());
    lines.push(
        "  AppColors lerp(covariant ThemeExtension<AppColors>? other, double t) {".to_string(),
    );
    lines.push("    if (other is! AppColors) return this;".to_string());
    lines.push("    return AppColors(".to_string());
    for entry in entries {
        let member = member(entry, ExportTarget::Flutter);
        lines.push(format!(
            "      {member}: Color.lerp({member}, other.{member}, t)!,"
        ));
    }
    lines.push("    );".to_string());
    lines.push("  }".to_string());
    lines.push("}".to_string());
    Ok(())
}

fn color_instances(data: &ExportData) -> Vec<(String, usize)> {
    if data.modes.len() == 1 {
        let name = if data.has_modes && data.modes[0] == "light" {
            "light".to_string()
        } else {
            "values".to_string()
        };
        return vec![(name, 0)];
    }
    data.modes
        .iter()
        .enumerate()
        .map(|(index, mode)| (identifier(mode), index))
        .collect()
}

fn box_shadow(layer: &ResolvedShadow) -> String {
    format!(
        "BoxShadow(color: Color({}), offset: Offset({}, {}), blurRadius: {}, spreadRadius: {})",
        shadow_argb(layer.color),
        plain_number(layer.offset_x),
        plain_number(layer.offset_y),
        plain_number(layer.blur),
        plain_number(layer.spread)
    )
}

fn box_shadow_list(layers: &[ResolvedShadow], inset: bool) -> String {
    let items: Vec<String> = layers
        .iter()
        .filter(|layer| layer.inset == inset)
        .map(box_shadow)
        .collect();
    format!("[{}]", items.join(", "))
}

fn write_shadows(data: &ExportData, entries: &[&ExportEntry], lines: &mut Vec<String>) {
    let has_inset = |entry: &ExportEntry| {
        entry
            .shadows
            .iter()
            .any(|layers| layers.iter().any(|layer| layer.inset))
    };
    lines.push("class AppShadows {".to_string());
    for entry in entries {
        let member = member(entry, ExportTarget::Flutter);
        lines.push(format!("  final List<BoxShadow> {member};"));
        if has_inset(entry) {
            lines.push(format!("  final List<BoxShadow> {member}Inset;"));
        }
    }
    lines.push(String::new());
    lines.push("  const AppShadows({".to_string());
    for entry in entries {
        let member = member(entry, ExportTarget::Flutter);
        lines.push(format!("    required this.{member},"));
        if has_inset(entry) {
            lines.push(format!("    required this.{member}Inset,"));
        }
    }
    lines.push("  });".to_string());
    for (name, mode_index) in color_instances(data) {
        lines.push(String::new());
        lines.push(format!("  static const {name} = AppShadows("));
        for entry in entries {
            let member = member(entry, ExportTarget::Flutter);
            let layers = &entry.shadows[mode_index];
            lines.push(format!("    {member}: {},", box_shadow_list(layers, false)));
            if has_inset(entry) {
                lines.push(format!(
                    "    {member}Inset: {},",
                    box_shadow_list(layers, true)
                ));
            }
        }
        lines.push("  );".to_string());
    }
    lines.push("}".to_string());
}

fn write_dimensions(name: &str, entries: &[&ExportEntry], lines: &mut Vec<String>) -> Result<()> {
    if entries.is_empty() {
        return Ok(());
    }
    if !lines.is_empty() && !lines.last().is_some_and(String::is_empty) {
        lines.push(String::new());
    }
    lines.push(format!("abstract final class {name} {{"));
    for entry in entries {
        let member = member(entry, ExportTarget::Flutter);
        let value = &entry.values[0];
        lines.push(match entry.kind {
            TokenType::Dimension | TokenType::Number => format!(
                "  static const double {member} = {};",
                number(value, &entry.path)?
            ),
            TokenType::FontFamily => format!(
                "  static const String {member} = '{}';",
                escape_single(
                    value
                        .as_str()
                        .ok_or_else(|| super::invalid(&entry.path, "a font family"))?
                )
            ),
            TokenType::FontWeight => format!(
                "  static const int {member} = {};",
                integer(value, &entry.path)?
            ),
            TokenType::Duration => format!(
                "  static const Duration {member} = Duration(milliseconds: {});",
                integer(value, &entry.path)?
            ),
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
    lines.push("abstract final class AppTypography {".to_string());
    for entry in entries {
        let value = &entry.values[0];
        let family = escape_single(string_field(value, "fontFamily", &entry.path)?);
        let font_size = number_field(value, "fontSize", &entry.path)?;
        let font_weight = dart_weight(value, &entry.path)?;
        let line_height = number_field(value, "lineHeight", &entry.path)?;
        lines.push(format!(
            "  static const TextStyle {} = TextStyle(fontFamily: '{family}', fontSize: {font_size}, fontWeight: FontWeight.w{font_weight}, height: {line_height} / {font_size});",
            member(entry, ExportTarget::Flutter)
        ));
    }
    lines.push("}".to_string());
    Ok(())
}

fn dart_weight(value: &serde_json::Value, path: &str) -> Result<String> {
    let weight = number_field(value, "fontWeight", path)?
        .parse::<f64>()
        .map_err(|_| super::invalid(path, "a numeric fontWeight field"))?;
    let rounded = ((weight / 100.0).round() * 100.0).clamp(100.0, 900.0);
    Ok(format!("{rounded:.0}"))
}

fn escape_single(value: &str) -> String {
    value.replace('\\', "\\\\").replace('\'', "\\'")
}
