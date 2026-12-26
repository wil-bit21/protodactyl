use protodactyl_model::{Result, TokenType};

use crate::naming::{ExportTarget, TokenHolder, token_name};

use super::{
    ExportData, color_hex, css_shadow_list, finish, integer, number, number_field, string_field,
};

pub(super) fn generate(data: &ExportData) -> Result<String> {
    let mut lines = Vec::new();
    let base_mode = 0;
    write_rule(":root", data, base_mode, &mut lines)?;
    if data.has_modes && data.modes.len() > 1 {
        for (index, mode) in data.modes.iter().enumerate().skip(1) {
            lines.push(String::new());
            write_rule(
                &format!("[data-theme=\"{}\"]", escape_double(mode)),
                data,
                index,
                &mut lines,
            )?;
        }
        if let Some(dark) = data.modes.iter().position(|mode| mode == "dark") {
            lines.push(String::new());
            lines.push("@media (prefers-color-scheme: dark) {".to_string());
            lines.push("  :root:not([data-theme]) {".to_string());
            write_declarations(data, dark, "    ", &mut lines)?;
            lines.push("  }".to_string());
            lines.push("}".to_string());
        }
    }
    for entry in data.entries.iter().filter(|entry| {
        token_name(ExportTarget::Web, &entry.path, entry.kind, &entry.modes).holder
            == TokenHolder::Typography
    }) {
        let name = token_name(ExportTarget::Web, &entry.path, entry.kind, &entry.modes);
        lines.push(String::new());
        lines.push(format!(".{} {{", name.css_base));
        for (property, suffix) in [
            ("font-family", "font-family"),
            ("font-size", "font-size"),
            ("font-weight", "font-weight"),
            ("line-height", "line-height"),
        ] {
            lines.push(format!("  {property}: var(--{}-{suffix});", name.css_base));
        }
        lines.push("}".to_string());
    }
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    Ok(finish(lines))
}

fn write_rule(
    selector: &str,
    data: &ExportData,
    mode_index: usize,
    lines: &mut Vec<String>,
) -> Result<()> {
    lines.push(format!("{selector} {{"));
    write_declarations(data, mode_index, "  ", lines)?;
    lines.push("}".to_string());
    Ok(())
}

fn write_declarations(
    data: &ExportData,
    mode_index: usize,
    indent: &str,
    lines: &mut Vec<String>,
) -> Result<()> {
    for entry in &data.entries {
        let value = &entry.values[mode_index];
        let name = token_name(ExportTarget::Web, &entry.path, entry.kind, &entry.modes);
        if name.holder == TokenHolder::Typography {
            let base = name.css_base;
            let family = css_font_family(string_field(value, "fontFamily", &entry.path)?);
            let size = number_field(value, "fontSize", &entry.path)?;
            let weight = number_field(value, "fontWeight", &entry.path)?;
            let height = number_field(value, "lineHeight", &entry.path)?;
            lines.push(format!("{indent}--{base}-font-family: {family};"));
            lines.push(format!("{indent}--{base}-font-size: {size}px;"));
            lines.push(format!("{indent}--{base}-font-weight: {weight};"));
            lines.push(format!("{indent}--{base}-line-height: {height}px;"));
        } else {
            let name = name.css_base;
            let value = match entry.kind {
                TokenType::Color => color_hex(value, &entry.path)?,
                TokenType::Dimension => format!("{}px", number(value, &entry.path)?),
                TokenType::Number => number(value, &entry.path)?,
                TokenType::FontFamily => format!(
                    "\"{}\"",
                    escape_double(
                        value
                            .as_str()
                            .ok_or_else(|| super::invalid(&entry.path, "a font family"))?
                    )
                ),
                TokenType::FontWeight => integer(value, &entry.path)?,
                TokenType::Duration => format!("{}ms", integer(value, &entry.path)?),
                TokenType::Shadow => css_shadow_list(&entry.shadows[mode_index]),
                TokenType::Typography => unreachable!(),
            };
            lines.push(format!("{indent}--{name}: {value};"));
        }
    }
    Ok(())
}

fn css_font_family(value: &str) -> String {
    if value
        .chars()
        .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_'))
    {
        value.to_string()
    } else {
        format!("'{}'", value.replace('\\', "\\\\").replace('\'', "\\'"))
    }
}

fn escape_double(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\A ")
}
