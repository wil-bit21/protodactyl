use protodactyl_model::{Result, TokenType};

use crate::naming::{ExportTarget, TokenHolder, identifier};

use super::{
    ExportData, ExportEntry, color_hex, css_shadow_list, entries_in_holder, finish, integer,
    member, number, number_field, string_field,
};

pub(super) fn generate(data: &ExportData) -> Result<String> {
    let colors = entries_in_holder(data, ExportTarget::Rn, TokenHolder::Colors);
    let typography = entries_in_holder(data, ExportTarget::Rn, TokenHolder::Typography);
    let spacing = entries_in_holder(data, ExportTarget::Rn, TokenHolder::Spacing);
    let radius = entries_in_holder(data, ExportTarget::Rn, TokenHolder::Radius);
    let dimens = entries_in_holder(data, ExportTarget::Rn, TokenHolder::Dimens);
    let shadows = entries_in_holder(data, ExportTarget::Rn, TokenHolder::Shadows);
    let mut lines = Vec::new();
    let color_mode = if colors.is_empty() && shadows.is_empty() {
        ColorMode::Flat
    } else {
        color_mode(data)
    };
    match color_mode {
        ColorMode::NativeScheme => {
            lines.push("import { useColorScheme } from 'react-native';".to_string());
            lines.push(String::new());
        }
        ColorMode::Explicit => {
            lines.push(format!(
                "export type Mode = {};",
                data.modes
                    .iter()
                    .map(|mode| quote_single(mode))
                    .collect::<Vec<_>>()
                    .join(" | ")
            ));
            lines.push(String::new());
        }
        ColorMode::Flat => {}
    }
    if !colors.is_empty() {
        write_colors(data, &colors, color_mode, &mut lines)?;
    }
    if !colors.is_empty() {
        write_use_colors(data, color_mode, &mut lines);
    }
    write_shadows(data, &shadows, color_mode, &mut lines);
    write_dimensions("spacing", &spacing, &mut lines)?;
    write_dimensions("radius", &radius, &mut lines)?;
    write_dimensions("dimens", &dimens, &mut lines)?;
    if !typography.is_empty() {
        write_typography(&typography, &mut lines)?;
    }
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    Ok(finish(lines))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ColorMode {
    Flat,
    NativeScheme,
    Explicit,
}

fn color_mode(data: &ExportData) -> ColorMode {
    if data.modes.len() <= 1 {
        ColorMode::Flat
    } else if data.modes.len() == 2
        && data.modes.iter().any(|mode| mode == "light")
        && data.modes.iter().any(|mode| mode == "dark")
    {
        ColorMode::NativeScheme
    } else {
        ColorMode::Explicit
    }
}

fn write_colors(
    data: &ExportData,
    entries: &[&ExportEntry],
    mode: ColorMode,
    lines: &mut Vec<String>,
) -> Result<()> {
    for (name, mode_index) in color_objects(data, mode) {
        lines.push(format!("export const {name} = {{"));
        for entry in entries {
            lines.push(format!(
                "  {}: {},",
                member(entry, ExportTarget::Rn),
                quote_single(&color_hex(&entry.values[mode_index], &entry.path)?)
            ));
        }
        lines.push("} as const;".to_string());
        lines.push(String::new());
    }
    Ok(())
}

fn color_objects(data: &ExportData, mode: ColorMode) -> Vec<(String, usize)> {
    match mode {
        ColorMode::Flat => vec![("colors".to_string(), 0)],
        ColorMode::NativeScheme | ColorMode::Explicit => data
            .modes
            .iter()
            .enumerate()
            .map(|(index, mode)| (format!("{}Colors", identifier(mode)), index))
            .collect(),
    }
}

fn write_use_colors(data: &ExportData, mode: ColorMode, lines: &mut Vec<String>) {
    write_use(data, mode, "useColors", "Colors", "colors", lines);
}

fn write_use(
    data: &ExportData,
    mode: ColorMode,
    function: &str,
    suffix: &str,
    flat: &str,
    lines: &mut Vec<String>,
) {
    match mode {
        ColorMode::Flat => {
            lines.push(format!("export function {function}() {{"));
            lines.push(format!("  return {flat};"));
            lines.push("}".to_string());
        }
        ColorMode::NativeScheme => {
            let light = data
                .modes
                .iter()
                .position(|mode| mode == "light")
                .unwrap_or(0);
            let dark = data
                .modes
                .iter()
                .position(|mode| mode == "dark")
                .unwrap_or(1);
            lines.push(format!("export function {function}() {{"));
            lines.push(format!(
                "  return useColorScheme() === 'dark' ? {}{suffix} : {}{suffix};",
                identifier(&data.modes[dark]),
                identifier(&data.modes[light])
            ));
            lines.push("}".to_string());
        }
        ColorMode::Explicit => {
            lines.push(format!("export function {function}(mode: Mode) {{"));
            lines.push("  switch (mode) {".to_string());
            for name in &data.modes {
                lines.push(format!(
                    "    case {}: return {}{suffix};",
                    quote_single(name),
                    identifier(name)
                ));
            }
            lines.push("  }".to_string());
            lines.push("}".to_string());
        }
    }
    if !lines.last().is_some_and(String::is_empty) {
        lines.push(String::new());
    }
}

fn write_shadows(
    data: &ExportData,
    entries: &[&ExportEntry],
    mode: ColorMode,
    lines: &mut Vec<String>,
) {
    if entries.is_empty() {
        return;
    }
    if !lines.is_empty() && !lines.last().is_some_and(String::is_empty) {
        lines.push(String::new());
    }
    let objects: Vec<(String, usize)> = match mode {
        ColorMode::Flat => vec![("shadows".to_string(), 0)],
        ColorMode::NativeScheme | ColorMode::Explicit => data
            .modes
            .iter()
            .enumerate()
            .map(|(index, mode)| (format!("{}Shadows", identifier(mode)), index))
            .collect(),
    };
    for (name, mode_index) in objects {
        lines.push(format!("export const {name} = {{"));
        for entry in entries {
            lines.push(format!(
                "  {}: {{ boxShadow: {} }},",
                member(entry, ExportTarget::Rn),
                quote_double(&css_shadow_list(&entry.shadows[mode_index]))
            ));
        }
        lines.push("} as const;".to_string());
        lines.push(String::new());
    }
    write_use(data, mode, "useShadows", "Shadows", "shadows", lines);
}

fn quote_double(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

fn write_dimensions(name: &str, entries: &[&ExportEntry], lines: &mut Vec<String>) -> Result<()> {
    if entries.is_empty() {
        return Ok(());
    }
    if !lines.is_empty() && !lines.last().is_some_and(String::is_empty) {
        lines.push(String::new());
    }
    lines.push(format!("export const {name} = {{"));
    for entry in entries {
        let value = match entry.kind {
            TokenType::Dimension | TokenType::Number => number(&entry.values[0], &entry.path)?,
            TokenType::FontFamily => quote_single(
                entry.values[0]
                    .as_str()
                    .ok_or_else(|| super::invalid(&entry.path, "a font family"))?,
            ),
            TokenType::FontWeight | TokenType::Duration => integer(&entry.values[0], &entry.path)?,
            TokenType::Color | TokenType::Typography | TokenType::Shadow => unreachable!(),
        };
        lines.push(format!("  {}: {},", member(entry, ExportTarget::Rn), value));
    }
    lines.push("} as const;".to_string());
    Ok(())
}

fn write_typography(entries: &[&ExportEntry], lines: &mut Vec<String>) -> Result<()> {
    if !lines.is_empty() && !lines.last().is_some_and(String::is_empty) {
        lines.push(String::new());
    }
    lines.push("export const typography = {".to_string());
    for entry in entries {
        let value = &entry.values[0];
        let family = quote_single(string_field(value, "fontFamily", &entry.path)?);
        let font_size = number_field(value, "fontSize", &entry.path)?;
        let font_weight = quote_single(&number_field(value, "fontWeight", &entry.path)?);
        let line_height = number_field(value, "lineHeight", &entry.path)?;
        lines.push(format!(
            "  {}: {{ fontFamily: {family}, fontSize: {font_size}, fontWeight: {font_weight}, lineHeight: {line_height} }},",
            member(entry, ExportTarget::Rn)
        ));
    }
    lines.push("} as const;".to_string());
    Ok(())
}

fn quote_single(value: &str) -> String {
    format!("'{}'", value.replace('\\', "\\\\").replace('\'', "\\'"))
}
