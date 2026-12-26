use protodactyl_model::{Capture, CaptureSource, Color, Element, StyleSource};
use protodactyl_render::Image;

use crate::colors::{sample_fill, sample_text_color};

#[derive(Debug, Clone, PartialEq)]
pub struct Sampled {
    pub capture: Capture,
    pub fills: usize,
    pub texts: usize,
    pub marks: Vec<FillMark>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FillMark {
    pub native_type: String,
    pub bounds: Option<[f64; 4]>,
    pub text: Option<String>,
    pub fill: Color,
}

const WHITE: Color = Color {
    r: 255,
    g: 255,
    b: 255,
    a: 255,
};

fn walk(
    element: &mut Element,
    image: &Image,
    density: f64,
    backdrop: Option<Color>,
    fill_exact: bool,
    counts: &mut (usize, usize),
    marks: &mut Vec<FillMark>,
) {
    if !element.visible {
        return;
    }
    let text_boxes: Vec<[f64; 4]> = element
        .children
        .iter()
        .filter(|c| c.text.is_some())
        .filter_map(|c| c.bounds)
        .collect();
    if element.style_source == StyleSource::None
        && let Some(bounds) = element.bounds
    {
        let has_text = element.text.is_some();
        let leaf = has_text && text_boxes.is_empty();
        let mut touched = false;
        if element.style.background.is_none()
            && !leaf
            && let Some(fill) = sample_fill(image, bounds, density, &text_boxes)
        {
            element.style.background = Some(fill);
            counts.0 += 1;
            touched = true;
        }
        if has_text && element.style.color.is_none() {
            let under = element.style.background.or(backdrop).unwrap_or(WHITE);
            if let Some(color) = sample_text_color(image, bounds, density, under) {
                element.style.color = Some(color);
                counts.1 += 1;
                touched = true;
            }
        }
        if touched {
            element.style_source = StyleSource::Sampled;
        }
    }
    if fill_exact
        && element.style_source == StyleSource::Exact
        && element.style.background.is_none()
        && let Some(bounds) = element.bounds
        && let Some(fill) = sample_fill(image, bounds, density, &text_boxes)
    {
        element.style.background = Some(fill);
        counts.0 += 1;
        marks.push(FillMark {
            native_type: element.native_type.clone(),
            bounds: element.bounds,
            text: element.text.clone(),
            fill,
        });
    }
    let next = element.style.background.filter(|c| c.a == 255).or(backdrop);
    for child in &mut element.children {
        walk(child, image, density, next, fill_exact, counts, marks);
    }
}

pub fn sample_none_colours(capture: &Capture, image: Option<&Image>) -> Sampled {
    let mut out = capture.clone();
    let mut counts = (0, 0);
    let mut marks = Vec::new();
    let fill_exact = capture.source == CaptureSource::ComposeHost;
    let samples = matches!(
        capture.source,
        CaptureSource::ComposeHost | CaptureSource::Device | CaptureSource::Emulator
    );
    if samples && let Some(image) = image {
        let density = capture.viewport.density;
        for element in &mut out.elements {
            walk(
                element,
                image,
                density,
                None,
                fill_exact,
                &mut counts,
                &mut marks,
            );
        }
    }
    Sampled {
        capture: out,
        fills: counts.0,
        texts: counts.1,
        marks,
    }
}

pub(crate) fn sampling_note(fills: usize, texts: usize) -> String {
    format!(
        "colours were sampled from pixels for elements the capture carries no colour for ({fills} fill{}, {texts} text colour{}); sampled colour findings are warnings up to four times the colour tolerance, and errors above it only where the sample is trustworthy",
        if fills == 1 { "" } else { "s" },
        if texts == 1 { "" } else { "s" },
    )
}
