use protodactyl_model::{
    Color, NodeKind, PlaceholderStyle, ResolvedTypography, Result, TextAlign, TextOverflow,
};
use protodactyl_text::{FontSet, ShapedText};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use tiny_skia::{
    GradientStop, LinearGradient, Mask, Pixmap, Point, RadialGradient, Shader, SpreadMode,
    Transform,
};

use crate::paint::{DeviceRect, fill_path, shape_path, skia_color};
use crate::text::draw_shaped;

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub from: Color,
    pub to: Color,
    pub highlight: Color,
}

const fn rgb(hex: u32) -> Color {
    Color {
        r: (hex >> 16) as u8,
        g: (hex >> 8) as u8,
        b: hex as u8,
        a: 0xFF,
    }
}

const fn palette(from: u32, to: u32, highlight: u32) -> Palette {
    Palette {
        from: rgb(from),
        to: rgb(to),
        highlight: rgb(highlight),
    }
}

pub const PALETTES: [Palette; 12] = [
    palette(0x7A3E1D, 0xE0A25A, 0xFFD8A8),
    palette(0x8C1C13, 0xF2A65A, 0xFFE3B3),
    palette(0x1F4E3D, 0x7FB77E, 0xD8F3C4),
    palette(0x123B5C, 0x4FA3D9, 0xC9E8FF),
    palette(0x3D2C5E, 0xB07CC6, 0xF1D7FF),
    palette(0x5C3A21, 0xC9A27E, 0xF3E3CF),
    palette(0x2E3A1F, 0xA3B86C, 0xEEF5C8),
    palette(0x0F3B3A, 0x3FB6A8, 0xC6F4EC),
    palette(0x4A1F2E, 0xE07A8F, 0xFFD3DC),
    palette(0x2B2B2B, 0x8A8A8A, 0xE6E6E6),
    palette(0x6B3B00, 0xF2B134, 0xFFEAB0),
    palette(0x1D2B53, 0x7E57C2, 0xD9CCFF),
];

#[derive(Debug, Clone, PartialEq)]
pub struct Geometry {
    pub palette: usize,
    pub angle: f64,
    pub blobs: [(f64, f64, f64); 3],
}

pub fn seed_hash(seed: &str) -> u64 {
    protodactyl_model::photos::fnv1a64(seed.as_bytes())
}

fn unit(hash: u64, shift: u32) -> f64 {
    ((hash >> shift) & 0xFF) as f64 / 255.0
}

pub fn geometry(hash: u64) -> Geometry {
    let blob = |i: u32| {
        (
            0.15 + 0.7 * unit(hash, 16 + 8 * i),
            0.15 + 0.7 * unit(hash, 40 + 8 * i),
            0.35 + 0.25 * unit(hash, 8 * i),
        )
    };
    Geometry {
        palette: (hash % 12) as usize,
        angle: (20 + (hash >> 8) % 140) as f64,
        blobs: [blob(0), blob(1), blob(2)],
    }
}

pub fn sin_cos_degrees(angle: u32) -> (f64, f64) {
    const PI: f64 = std::f64::consts::PI;
    let folded = if angle > 90 { 180 - angle } else { angle };
    let x = f64::from(folded) * PI / 180.0;
    let x2 = x * x;
    let mut sin = 0.0;
    let mut cos = 0.0;
    let mut sin_term = x;
    let mut cos_term = 1.0;
    for n in 0..16u32 {
        sin += sin_term;
        cos += cos_term;
        let k = f64::from(2 * n + 2);
        cos_term = -cos_term * x2 / (k * (k - 1.0));
        sin_term = -sin_term * x2 / (k * (k + 1.0));
    }
    if angle > 90 { (sin, -cos) } else { (sin, cos) }
}

const LABEL_COLOR: Color = Color {
    r: 0xFF,
    g: 0xFF,
    b: 0xFF,
    a: 0xE6,
};
const PILL_COLOR: Color = Color {
    r: 0,
    g: 0,
    b: 0,
    a: 0x40,
};
const CAP_HEIGHT: f64 = 0.727;

fn with_alpha(color: Color, a: u8) -> tiny_skia::Color {
    skia_color(Color { a, ..color })
}

fn point(x: f64, y: f64) -> Point {
    Point::from_xy(x as f32, y as f32)
}

fn radial(
    center: (f64, f64),
    radius: f64,
    inner: tiny_skia::Color,
    outer: tiny_skia::Color,
) -> Option<Shader<'static>> {
    RadialGradient::new(
        point(center.0, center.1),
        point(center.0, center.1),
        radius as f32,
        vec![GradientStop::new(0.0, inner), GradientStop::new(1.0, outer)],
        SpreadMode::Pad,
        Transform::identity(),
    )
}

fn label_style(size: f64) -> ResolvedTypography {
    ResolvedTypography {
        font_family: "Inter".to_string(),
        font_size: size,
        font_weight: 600,
        line_height: size * 1.2,
        letter_spacing: 0.0,
    }
}

fn initials(label: &str) -> String {
    label
        .split_whitespace()
        .take(2)
        .filter_map(|word| word.chars().next())
        .flat_map(char::to_uppercase)
        .collect()
}

pub(crate) struct PhotoLayers {
    pub line: ((f64, f64), (f64, f64)),
    pub blobs: [((f64, f64), f64); 3],
    pub vignette: ((f64, f64), f64),
}

pub(crate) fn photo_layers(rect: DeviceRect, geometry: &Geometry) -> PhotoLayers {
    let (x, y) = (f64::from(rect.x), f64::from(rect.y));
    let (w, h) = (f64::from(rect.w), f64::from(rect.h));
    let (sin, cos) = sin_cos_degrees(geometry.angle as u32);
    let (dx, dy) = (sin, -cos);
    let half = ((w * dx).abs() + (h * dy).abs()) / 2.0;
    let center = (x + w / 2.0, y + h / 2.0);
    let longer = w.max(h);
    let blob = |i: usize| {
        let (bx, by, br) = geometry.blobs[i];
        ((x + bx * w, y + by * h), br * longer)
    };
    PhotoLayers {
        line: (
            (center.0 - dx * half, center.1 - dy * half),
            (center.0 + dx * half, center.1 + dy * half),
        ),
        blobs: [blob(0), blob(1), blob(2)],
        vignette: (center, (w * w + h * h).sqrt() / 2.0),
    }
}

pub(crate) fn avatar_layer(rect: DeviceRect) -> ((f64, f64), f64) {
    let (x, y) = (f64::from(rect.x), f64::from(rect.y));
    let (w, h) = (f64::from(rect.w), f64::from(rect.h));
    ((x + w * 0.4, y + h * 0.35), w.max(h) * 0.85)
}

pub(crate) struct LabelLayout {
    pub shaped: ShapedText,
    pub origin: (f64, f64),
    pub size: f64,
    pub pill: Option<DeviceRect>,
    pub center_x: f64,
    pub baseline: f64,
    pub text: String,
}

pub(crate) fn label_layout(
    fonts: &mut FontSet,
    rect: DeviceRect,
    label: &str,
    scale: f64,
) -> Option<LabelLayout> {
    let (w, h) = (f64::from(rect.w) / scale, f64::from(rect.h) / scale);
    let size = (w.min(h) * 0.09).clamp(11.0, 20.0);
    let available = w - 16.0 - 20.0;
    if available < size * 4.0 {
        return None;
    }
    let style = label_style(size);
    let shaped = fonts.shape(
        label,
        &style,
        Some(available),
        Some(1),
        TextOverflow::Ellipsis,
        TextAlign::Left,
    );
    let line = shaped.lines.first()?;
    if line.glyphs.len() < 2 || line.ink_right <= line.ink_left {
        return None;
    }
    let text_width = line.ink_right - line.ink_left;
    let (pill_w, pill_h) = (text_width + 20.0, style.line_height + 12.0);
    let (cx, cy) = (
        f64::from(rect.x) / scale + w / 2.0,
        f64::from(rect.y) / scale + h / 2.0,
    );
    let pill = DeviceRect {
        x: ((cx - pill_w / 2.0) * scale) as f32,
        y: ((cy - pill_h / 2.0) * scale) as f32,
        w: (pill_w * scale) as f32,
        h: (pill_h * scale) as f32,
    };
    let origin = (
        cx - pill_w / 2.0 + 10.0 - line.ink_left,
        cy - pill_h / 2.0 + 6.0,
    );
    let chars = label.chars().count();
    let text = if line.glyphs.len() >= chars {
        label.to_string()
    } else {
        let kept: String = label.chars().take(line.glyphs.len() - 1).collect();
        format!("{}\u{2026}", kept.trim_end())
    };
    Some(LabelLayout {
        baseline: origin.1 + line.baseline,
        shaped,
        origin,
        size,
        pill: Some(pill),
        center_x: cx,
        text,
    })
}

pub(crate) fn initials_layout(
    fonts: &mut FontSet,
    rect: DeviceRect,
    label: &str,
    scale: f64,
) -> Option<LabelLayout> {
    let text = initials(label);
    if text.is_empty() {
        return None;
    }
    let (w, h) = (f64::from(rect.w) / scale, f64::from(rect.h) / scale);
    let size = 0.4 * w.min(h);
    let style = label_style(size);
    let shaped = fonts.shape(
        &text,
        &style,
        None,
        None,
        TextOverflow::Clip,
        TextAlign::Left,
    );
    let line = shaped.lines.first()?;
    let (cx, cy) = (
        f64::from(rect.x) / scale + w / 2.0,
        f64::from(rect.y) / scale + h / 2.0,
    );
    let baseline = cy + CAP_HEIGHT * size / 2.0;
    let origin = (
        cx - (line.ink_left + line.ink_right) / 2.0,
        baseline - line.baseline,
    );
    Some(LabelLayout {
        shaped,
        origin,
        size,
        pill: None,
        center_x: cx,
        baseline,
        text,
    })
}

pub(crate) const fn label_color() -> Color {
    LABEL_COLOR
}

pub(crate) const fn pill_color() -> Color {
    PILL_COLOR
}

pub(crate) const VIGNETTE_EDGE: u8 = 0x33;
pub(crate) const BLOB_ALPHA: u8 = 0x55;

const RASTER_BYTE_LIMIT: usize = 64 * 1024 * 1024;

type RasterKey = (
    String,
    Option<String>,
    PlaceholderStyle,
    [u32; 2],
    [u32; 4],
    u64,
);

#[derive(Default)]
struct RasterCache {
    entries: HashMap<RasterKey, Rc<Pixmap>>,
    bytes: usize,
}

thread_local! {
    static PLACEHOLDER_RASTERS: RefCell<RasterCache> = RefCell::new(RasterCache::default());
    static RASTER_LIMIT: Cell<usize> = const { Cell::new(RASTER_BYTE_LIMIT) };
}

#[cfg(test)]
pub(crate) fn raster_cache_bytes() -> usize {
    PLACEHOLDER_RASTERS.with(|cache| cache.borrow().bytes)
}

pub fn placeholder_raster_cache_len() -> usize {
    PLACEHOLDER_RASTERS.with(|cache| cache.borrow().entries.len())
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_placeholder(
    pixmap: &mut Pixmap,
    fonts: &mut FontSet,
    rect: DeviceRect,
    radii: [f32; 4],
    seed: &str,
    label: Option<&str>,
    style: PlaceholderStyle,
    scale: f64,
    clip: Option<&Mask>,
) -> Result<()> {
    if !(rect.w > 0.0 && rect.h > 0.0 && rect.x.is_finite() && rect.y.is_finite()) {
        return Ok(());
    }
    let whole = [rect.x, rect.y, rect.w, rect.h]
        .iter()
        .all(|v| v.fract() == 0.0 && v.abs() < 1.0e6);
    if !whole {
        return draw_direct(pixmap, fonts, rect, radii, seed, label, style, scale, clip);
    }
    let local_bytes = f64::from(rect.w) * f64::from(rect.h) * 4.0;
    if local_bytes > (RASTER_LIMIT.with(Cell::get) / 4) as f64 {
        return draw_direct(pixmap, fonts, rect, radii, seed, label, style, scale, clip);
    }
    let key: RasterKey = (
        seed.to_string(),
        label.map(str::to_string),
        style,
        [rect.w.to_bits(), rect.h.to_bits()],
        radii.map(f32::to_bits),
        scale.to_bits(),
    );
    let cached = PLACEHOLDER_RASTERS.with(|cache| cache.borrow().entries.get(&key).cloned());
    let raster = match cached {
        Some(found) => found,
        None => {
            let Some(mut fresh) = Pixmap::new(rect.w as u32, rect.h as u32) else {
                return Ok(());
            };
            let local = DeviceRect {
                x: 0.0,
                y: 0.0,
                ..rect
            };
            draw_direct(
                &mut fresh, fonts, local, radii, seed, label, style, scale, None,
            )?;
            let fresh = Rc::new(fresh);
            let size = fresh.data().len();
            let limit = RASTER_LIMIT.with(Cell::get);
            if size <= limit / 4 {
                PLACEHOLDER_RASTERS.with(|cache| {
                    let mut cache = cache.borrow_mut();
                    if cache.bytes + size > limit {
                        cache.entries.clear();
                        cache.bytes = 0;
                    }
                    cache.bytes += size;
                    cache.entries.insert(key, Rc::clone(&fresh));
                });
            }
            fresh
        }
    };
    blit(pixmap, &raster, rect.x as i32, rect.y as i32, clip);
    Ok(())
}

fn div255(value: u32) -> u32 {
    (value + 127) / 255
}

pub(crate) fn blit(dest: &mut Pixmap, source: &Pixmap, left: i32, top: i32, clip: Option<&Mask>) {
    let (dest_w, dest_h) = (dest.width() as i32, dest.height() as i32);
    let (source_w, source_h) = (source.width() as i32, source.height() as i32);
    let x0 = left.max(0);
    let x1 = (left + source_w).min(dest_w);
    let y0 = top.max(0);
    let y1 = (top + source_h).min(dest_h);
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let clip_data = clip.map(Mask::data);
    let from = source.data();
    let to = dest.data_mut();
    let span = (x1 - x0) as usize;
    for y in y0..y1 {
        let s = (((y - top) * source_w + (x0 - left)) as usize) * 4;
        let d = ((y * dest_w + x0) as usize) * 4;
        let m = (y * dest_w + x0) as usize;
        let source_row = from[s..s + span * 4].as_chunks::<4>().0.iter();
        let dest_row = to[d..d + span * 4].as_chunks_mut::<4>().0.iter_mut();
        for (index, (src, out)) in source_row.zip(dest_row).enumerate() {
            let mut pixel = *src;
            if pixel[3] == 0 {
                continue;
            }
            if let Some(mask) = clip_data {
                let cover = u32::from(mask[m + index]);
                if cover == 0 {
                    continue;
                }
                if cover != 255 {
                    for channel in &mut pixel {
                        *channel = div255(u32::from(*channel) * cover) as u8;
                    }
                }
            }
            if pixel[3] == 255 {
                out.copy_from_slice(&pixel);
            } else {
                let inverse = 255 - u32::from(pixel[3]);
                for channel in 0..4 {
                    out[channel] = (u32::from(pixel[channel])
                        + div255(u32::from(out[channel]) * inverse))
                    .min(255) as u8;
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_direct(
    pixmap: &mut Pixmap,
    fonts: &mut FontSet,
    rect: DeviceRect,
    radii: [f32; 4],
    seed: &str,
    label: Option<&str>,
    style: PlaceholderStyle,
    scale: f64,
    clip: Option<&Mask>,
) -> Result<()> {
    let Some(path) = shape_path(NodeKind::Frame, rect, radii, 0.0) else {
        return Ok(());
    };
    let geometry = geometry(seed_hash(seed));
    let palette = PALETTES[geometry.palette];
    let black = Color {
        r: 0,
        g: 0,
        b: 0,
        a: 0,
    };
    match style {
        PlaceholderStyle::Photo => {
            let layers = photo_layers(rect, &geometry);
            if let Some(shader) = LinearGradient::new(
                point(layers.line.0.0, layers.line.0.1),
                point(layers.line.1.0, layers.line.1.1),
                vec![
                    GradientStop::new(0.0, skia_color(palette.from)),
                    GradientStop::new(1.0, skia_color(palette.to)),
                ],
                SpreadMode::Pad,
                Transform::identity(),
            ) {
                fill_path(pixmap, &path, shader, clip);
            }
            for (center, radius) in layers.blobs {
                if let Some(shader) = radial(
                    center,
                    radius,
                    with_alpha(palette.highlight, BLOB_ALPHA),
                    with_alpha(palette.highlight, 0),
                ) {
                    fill_path(pixmap, &path, shader, clip);
                }
            }
            if let Some(shader) = radial(
                layers.vignette.0,
                layers.vignette.1,
                with_alpha(black, 0),
                with_alpha(black, VIGNETTE_EDGE),
            ) {
                fill_path(pixmap, &path, shader, clip);
            }
            if let Some(label) = label
                && let Some(layout) = label_layout(fonts, rect, label, scale)
            {
                if let Some(pill) = layout.pill {
                    let radius = pill.w.min(pill.h) / 2.0;
                    if let Some(pill_path) = shape_path(NodeKind::Frame, pill, [radius; 4], 0.0) {
                        fill_path(
                            pixmap,
                            &pill_path,
                            Shader::SolidColor(skia_color(PILL_COLOR)),
                            clip,
                        );
                    }
                }
                draw_shaped(
                    pixmap,
                    fonts,
                    &layout.shaped,
                    layout.origin,
                    LABEL_COLOR,
                    scale,
                    clip,
                );
            }
        }
        PlaceholderStyle::Avatar => {
            let (center, radius) = avatar_layer(rect);
            if let Some(shader) = radial(
                center,
                radius,
                skia_color(palette.to),
                skia_color(palette.from),
            ) {
                fill_path(pixmap, &path, shader, clip);
            }
            if let Some(label) = label
                && let Some(layout) = initials_layout(fonts, rect, label, scale)
            {
                draw_shaped(
                    pixmap,
                    fonts,
                    &layout.shaped,
                    layout.origin,
                    LABEL_COLOR,
                    scale,
                    clip,
                );
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draw(w: f32, h: f32, radius: f32, label: Option<&str>, style: PlaceholderStyle) -> Pixmap {
        let mut pixmap = Pixmap::new(300, 260).unwrap();
        let mut fonts = FontSet::new();
        let rect = DeviceRect {
            x: 40.0,
            y: 30.0,
            w,
            h,
        };
        draw_placeholder(
            &mut pixmap,
            &mut fonts,
            rect,
            [radius; 4],
            "combo",
            label,
            style,
            1.0,
            None,
        )
        .unwrap();
        pixmap
    }

    fn outside_is_clear(pixmap: &Pixmap, w: u32, h: u32) -> bool {
        (0..pixmap.height()).all(|y| {
            (0..pixmap.width()).all(|x| {
                let inside = x >= 40 && x < 40 + w && y >= 30 && y < 30 + h;
                inside || pixmap.pixel(x, y).unwrap().alpha() == 0
            })
        })
    }

    #[test]
    fn nothing_is_drawn_outside_the_box() {
        for (w, h, radius) in [
            (64, 64, 12.0),
            (64, 64, 32.0),
            (40, 24, 12.0),
            (200, 40, 20.0),
        ] {
            for style in [PlaceholderStyle::Photo, PlaceholderStyle::Avatar] {
                let pixmap = draw(
                    w as f32,
                    h as f32,
                    radius,
                    Some("Extra large smash burger combo"),
                    style,
                );
                assert!(outside_is_clear(&pixmap, w, h), "{w}x{h} {style:?}");
            }
        }
    }

    #[test]
    fn small_boxes_drop_the_label_and_large_ones_truncate_it() {
        let mut fonts = FontSet::new();
        let rect = |w: f32, h: f32| DeviceRect {
            x: 0.0,
            y: 0.0,
            w,
            h,
        };
        assert!(
            label_layout(
                &mut fonts,
                rect(64.0, 64.0),
                "Extra large smash burger combo",
                1.0
            )
            .is_none()
        );
        let layout = label_layout(
            &mut fonts,
            rect(120.0, 120.0),
            "Extra large smash burger combo",
            1.0,
        )
        .unwrap();
        assert!(layout.text.ends_with('\u{2026}'), "{}", layout.text);
        let pill = layout.pill.unwrap();
        assert!(pill.x >= 8.0 && pill.x + pill.w <= 112.0, "{}", pill.x);
        let whole = label_layout(&mut fonts, rect(160.0, 120.0), "Smash Burger", 1.0).unwrap();
        assert_eq!(whole.text, "Smash Burger");
    }

    #[test]
    fn byte_cap_evicts_and_oversized_entries_are_not_cached() {
        RASTER_LIMIT.with(|limit| limit.set(1024 * 1024));
        let mut fonts = FontSet::new();
        let mut canvas = Pixmap::new(400, 400).unwrap();
        let mut draw = |seed: &str, side: f32| {
            let rect = DeviceRect {
                x: 0.0,
                y: 0.0,
                w: side,
                h: side,
            };
            draw_placeholder(
                &mut canvas,
                &mut fonts,
                rect,
                [8.0; 4],
                seed,
                None,
                PlaceholderStyle::Photo,
                1.0,
                None,
            )
            .unwrap();
        };
        let mut peak = 0;
        let mut shrank = false;
        for i in 0..8 {
            let last = placeholder_raster_cache_len();
            draw(&format!("cap-{i}"), 250.0);
            assert!(raster_cache_bytes() <= 1024 * 1024);
            shrank |= placeholder_raster_cache_len() <= last;
            peak = peak.max(placeholder_raster_cache_len());
        }
        assert!(shrank && peak < 8, "{peak}");
        let len = placeholder_raster_cache_len();
        draw("too-big", 390.0);
        assert_eq!(placeholder_raster_cache_len(), len);
    }

    #[test]
    fn clipped_blit_touches_only_the_mask() {
        let mut fonts = FontSet::new();
        let mut canvas = Pixmap::new(120, 100).unwrap();
        let mut mask = Mask::new(120, 100).unwrap();
        let mut builder = tiny_skia::PathBuilder::new();
        builder.push_rect(tiny_skia::Rect::from_xywh(0.0, 0.0, 60.0, 100.0).unwrap());
        mask.fill_path(
            &builder.finish().unwrap(),
            tiny_skia::FillRule::Winding,
            false,
            Transform::identity(),
        );
        let rect = DeviceRect {
            x: 10.5,
            y: 10.25,
            w: 100.0,
            h: 80.0,
        };
        draw_placeholder(
            &mut canvas,
            &mut fonts,
            rect,
            [10.0; 4],
            "clip",
            None,
            PlaceholderStyle::Photo,
            1.0,
            Some(&mask),
        )
        .unwrap();
        assert_eq!(canvas.pixel(30, 50).unwrap().alpha(), 255);
        assert_eq!(canvas.pixel(80, 50).unwrap().alpha(), 0);
    }

    fn draw_rect(canvas: &mut Pixmap, fonts: &mut FontSet, rect: DeviceRect, direct: bool) {
        let args = (rect, [24.0; 4], "huge", Some("Huge"));
        if direct {
            draw_direct(
                canvas,
                fonts,
                args.0,
                args.1,
                args.2,
                args.3,
                PlaceholderStyle::Photo,
                2.0,
                None,
            )
            .unwrap();
        } else {
            draw_placeholder(
                canvas,
                fonts,
                args.0,
                args.1,
                args.2,
                args.3,
                PlaceholderStyle::Photo,
                2.0,
                None,
            )
            .unwrap();
        }
    }

    #[test]
    fn oversize_placeholder_draws_within_the_canvas_cost() {
        let mut fonts = FontSet::new();
        let rect = DeviceRect {
            x: -30.0,
            y: 10.0,
            w: 20000.0,
            h: 20000.0,
        };
        let mut through = Pixmap::new(120, 100).unwrap();
        draw_rect(&mut through, &mut fonts, rect, false);
        assert_eq!(placeholder_raster_cache_len(), 0);
        let mut direct = Pixmap::new(120, 100).unwrap();
        draw_rect(&mut direct, &mut fonts, rect, true);
        assert!(through.data().iter().any(|byte| *byte != 0));
        assert_eq!(through.data(), direct.data());
        let huge = DeviceRect {
            x: 0.0,
            y: 0.0,
            w: 100000.0,
            h: 100000.0,
        };
        draw_rect(&mut through, &mut fonts, huge, false);
        assert_eq!(placeholder_raster_cache_len(), 0);
    }

    #[test]
    fn placeholder_just_under_the_limit_is_cached() {
        RASTER_LIMIT.with(|limit| limit.set(1024 * 1024));
        let mut fonts = FontSet::new();
        let mut canvas = Pixmap::new(300, 300).unwrap();
        let at_limit = DeviceRect {
            x: 0.0,
            y: 0.0,
            w: 256.0,
            h: 256.0,
        };
        draw_rect(&mut canvas, &mut fonts, at_limit, false);
        assert_eq!(placeholder_raster_cache_len(), 1);
        let over = DeviceRect {
            w: 257.0,
            ..at_limit
        };
        draw_rect(&mut canvas, &mut fonts, over, false);
        assert_eq!(placeholder_raster_cache_len(), 1);
    }

    fn draw_at(canvas: &mut Pixmap, fonts: &mut FontSet, x: f32, y: f32) {
        let rect = DeviceRect {
            x,
            y,
            w: 120.0,
            h: 90.0,
        };
        draw_placeholder(
            canvas,
            fonts,
            rect,
            [16.0; 4],
            "moving",
            Some("Moving"),
            PlaceholderStyle::Photo,
            2.0,
            None,
        )
        .unwrap();
    }

    #[test]
    fn moving_placeholder_hits_the_cache() {
        let mut fonts = FontSet::new();
        let mut first = Pixmap::new(300, 260).unwrap();
        draw_at(&mut first, &mut fonts, 20.0, 30.0);
        assert_eq!(placeholder_raster_cache_len(), 1);
        let mut moved = Pixmap::new(300, 260).unwrap();
        draw_at(&mut moved, &mut fonts, 140.0, 101.0);
        assert_eq!(placeholder_raster_cache_len(), 1);
        let cold = std::thread::spawn(|| {
            let mut fonts = FontSet::new();
            let mut canvas = Pixmap::new(300, 260).unwrap();
            draw_at(&mut canvas, &mut fonts, 140.0, 101.0);
            canvas.data().to_vec()
        })
        .join()
        .unwrap();
        assert_eq!(moved.data(), cold.as_slice());
    }

    #[test]
    fn partly_off_canvas_placeholders_match_the_shifted_draw() {
        let mut fonts = FontSet::new();
        let mut inside = Pixmap::new(300, 260).unwrap();
        draw_at(&mut inside, &mut fonts, 60.0, 50.0);
        let mut off = Pixmap::new(300, 260).unwrap();
        draw_at(&mut off, &mut fonts, -20.0, -10.0);
        for y in 0..80u32 {
            for x in 0..100u32 {
                assert_eq!(
                    off.pixel(x, y).unwrap(),
                    inside.pixel(x + 80, y + 60).unwrap(),
                    "{x},{y}"
                );
            }
        }
        assert_eq!(placeholder_raster_cache_len(), 1);
    }

    #[test]
    fn initials_take_the_first_letter_of_up_to_two_words() {
        assert_eq!(initials("Sam Lee"), "SL");
        assert_eq!(initials("priya"), "P");
        assert_eq!(initials("ana maria de souza"), "AM");
        assert_eq!(initials("  "), "");
    }
}
