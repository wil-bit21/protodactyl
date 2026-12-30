use gpui::{Hsla, Styled, Svg, px, svg};

/// A Lucide icon drawn in one color.
pub fn icon(name: &str, size: f32, color: Hsla) -> Svg {
    let drawing = protodactyl_icons::resolve(name).map(|icon| icon.svg());
    debug_assert!(drawing.is_some(), "no icon named {name}");
    svg()
        .data(drawing.unwrap_or_default().as_bytes())
        .size(px(size))
        .flex_none()
        .text_color(color)
}

pub fn mark(size: f32, color: Hsla) -> Svg {
    svg()
        .data(include_bytes!("../../assets/mark.svg"))
        .w(px(size * 1.12))
        .h(px(size))
        .flex_none()
        .text_color(color)
}

/// The icon that stands for a kind of layer.
pub fn of_kind(kind: &str) -> &'static str {
    match kind {
        "frame" => "frame",
        "group" => "layers",
        "text" => "type",
        "image" => "image",
        "icon" => "star",
        "ellipse" => "circle",
        "instance" => "component",
        "path" => "pen-tool",
        _ => "square",
    }
}
