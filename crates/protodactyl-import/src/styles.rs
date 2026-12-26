use protodactyl_compare::{sample_fill, sample_text_color};
use protodactyl_model::{
    Color, ColorValue, Dim, Effect, Element, Stroke, StrokeAlign, StyleSource, TextStyleValue,
    Typography,
};
use protodactyl_render::Image;

pub const SHADOW_NOTE: &str = "shadow: parameters unknown";

#[derive(Debug, Clone, PartialEq, Default)]
pub struct NodeStyle {
    pub fill: Option<ColorValue>,
    pub text_color: Option<ColorValue>,
    pub radius: Option<Dim>,
    pub stroke: Option<Stroke>,
    pub opacity: Option<f64>,
    pub effects: Vec<Effect>,
    pub shadow_unknown: bool,
    pub typography: Option<TextStyleValue>,
    pub sampled: bool,
    pub interactive: bool,
    pub in_interactive: bool,
    pub button: bool,
    pub fallback_primary: bool,
    pub line_height_estimated: bool,
}

pub fn is_interactive_role(role: &str) -> bool {
    matches!(
        role,
        "button" | "textfield" | "switch" | "checkbox" | "tab" | "link"
    )
}

pub fn derived_line_height(font_size: f64, box_height: f64) -> f64 {
    let target = 1.4 * font_size;
    let mut best: Option<(f64, f64)> = None;
    let max_lines = (box_height / font_size).floor().max(1.0) as u32;
    for n in 1..=max_lines {
        let each = box_height / f64::from(n);
        if each < font_size || each > 2.0 * font_size {
            continue;
        }
        let distance = (each - target).abs();
        if best.is_none_or(|(_, d)| distance < d - 1e-9) {
            best = Some((each, distance));
        }
    }
    best.map_or(box_height, |(each, _)| each).round()
}

pub fn node_style(
    el: &Element,
    image: Option<&Image>,
    density: f64,
    text_boxes: &[[f64; 4]],
    parent_interactive: bool,
    inherited_backdrop: Option<Color>,
) -> NodeStyle {
    let s = &el.style;
    let has_text = el.text.is_some();
    let is_text_leaf = has_text && text_boxes.is_empty();
    let mut fill = s.background;
    let mut text_color = if has_text { s.color } else { None };
    let mut sampled = el.style_source == StyleSource::Sampled;
    if el.style_source == StyleSource::None
        && let (Some(img), Some(bounds)) = (image, el.bounds)
    {
        if fill.is_none() && !is_text_leaf {
            fill = sample_fill(img, bounds, density, text_boxes);
            sampled |= fill.is_some();
        }
        if has_text && text_color.is_none() {
            let backdrop = fill.or(inherited_backdrop).unwrap_or(Color {
                r: 255,
                g: 255,
                b: 255,
                a: 255,
            });
            text_color = sample_text_color(img, bounds, density, backdrop);
            sampled |= text_color.is_some();
        }
    }
    let radius = s.radius.filter(|r| *r > 0.0).map(Dim::Px);
    let stroke = match (s.border_width, s.border_color) {
        (Some(width), Some(color)) if width > 0.0 => Some(Stroke {
            color: ColorValue::Hex(color),
            width,
            align: StrokeAlign::Inside,
            dash: Vec::new(),
        }),
        _ => None,
    };
    let shadow_unknown = s.shadow == Some(true);
    let effects = if shadow_unknown {
        vec![Effect::DropShadow {
            x: 0.0,
            y: 2.0,
            blur: 4.0,
            spread: 0.0,
            color: ColorValue::Hex(Color {
                r: 0,
                g: 0,
                b: 0,
                a: 0x33,
            }),
        }]
    } else {
        Vec::new()
    };
    let line_height_estimated = has_text
        && s.line_height.is_none()
        && matches!((s.font_size, el.bounds), (Some(size), Some(b)) if size > 0.0 && b[3] > 0.0);
    let typography = has_text.then(|| {
        let line_height = s.line_height.or_else(|| match (s.font_size, el.bounds) {
            (Some(size), Some(b)) if size > 0.0 && b[3] > 0.0 => {
                Some(derived_line_height(size, b[3]))
            }
            _ => None,
        });
        TextStyleValue::Inline(Typography {
            font_family: s.font_family.clone(),
            font_size: s.font_size,
            font_weight: s.font_weight,
            line_height,
            letter_spacing: None,
        })
    });
    let interactive = is_interactive_role(&el.role);
    NodeStyle {
        fill: fill.map(ColorValue::Hex),
        text_color: text_color.map(ColorValue::Hex),
        radius,
        stroke,
        opacity: s.opacity.filter(|o| (*o - 1.0).abs() > f64::EPSILON),
        effects,
        shadow_unknown,
        typography,
        sampled,
        interactive,
        in_interactive: interactive || parent_interactive,
        button: el.role == "button",
        fallback_primary: matches!(el.role.as_str(), "switch" | "checkbox" | "tab"),
        line_height_estimated,
    }
}
