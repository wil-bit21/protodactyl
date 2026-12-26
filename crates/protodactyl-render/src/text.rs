use protodactyl_layout::LayoutBox;
use protodactyl_model::{Color, ResolvedPaint, TextDecoration};
use tiny_skia::{IntSize, Mask, Paint, Pixmap, PixmapPaint, PremultipliedColorU8, Rect, Transform};

use protodactyl_text::{DecorationMetrics, FontSet, GlyphMask, ShapedText};

use crate::paint::skia_color;

pub fn text_color(fill: Option<&ResolvedPaint>) -> Color {
    let black = Color {
        r: 0,
        g: 0,
        b: 0,
        a: 255,
    };
    match fill {
        Some(ResolvedPaint::Color(color)) => *color,
        Some(ResolvedPaint::Linear { stops, .. } | ResolvedPaint::Radial { stops }) => {
            stops.first().map_or(black, |stop| stop.1)
        }
        _ => black,
    }
}

const FACTOR: f32 = 1.0 / 255.0;

fn unnorm(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round_ties_even() as u8
}

fn premultiplied(mask_alpha: u8, color: Color) -> Option<[u8; 4]> {
    let a = (u32::from(mask_alpha) * u32::from(color.a) + 127) / 255;
    let channel = |c: u8| ((u32::from(c) * a + 127) / 255) as u8;
    let (r, g, b, a) = (
        channel(color.r),
        channel(color.g),
        channel(color.b),
        a as u8,
    );
    (r <= a && g <= a && b <= a).then_some([r, g, b, a])
}

fn blend_through_pipeline(
    pixmap: &mut Pixmap,
    left: i32,
    top: i32,
    mask: &GlyphMask,
    color: Color,
    clip: Option<&Mask>,
) {
    let size = IntSize::from_wh(mask.width, mask.height).unwrap();
    let mut tile = Pixmap::new(size.width(), size.height()).unwrap();
    for (dst, alpha) in tile.pixels_mut().iter_mut().zip(&mask.alpha) {
        let a = (u32::from(*alpha) * u32::from(color.a) + 127) / 255;
        let channel = |c: u8| ((u32::from(c) * a + 127) / 255) as u8;
        if let Some(p) = PremultipliedColorU8::from_rgba(
            channel(color.r),
            channel(color.g),
            channel(color.b),
            a as u8,
        ) {
            *dst = p;
        }
    }
    pixmap.draw_pixmap(
        left,
        top,
        tile.as_ref(),
        &PixmapPaint::default(),
        Transform::identity(),
        clip,
    );
}

fn blend_glyph(
    pixmap: &mut Pixmap,
    left: i32,
    top: i32,
    mask: &GlyphMask,
    color: Color,
    clip: Option<&Mask>,
) {
    let width = pixmap.width() as i32;
    let height = pixmap.height() as i32;
    if left < 0 || top < 0 || left + mask.width as i32 > width || top + mask.height as i32 > height
    {
        blend_through_pipeline(pixmap, left, top, mask, color, clip);
        return;
    }
    let (x0, y0) = (left, top);
    let x1 = left + mask.width as i32;
    let y1 = top + mask.height as i32;
    let clip_data = clip.map(Mask::data);
    let data = pixmap.data_mut();
    for y in y0..y1 {
        let row = (y - top) as usize * mask.width as usize;
        for x in x0..x1 {
            let alpha = mask.alpha[row + (x - left) as usize];
            let Some(tile) = premultiplied(alpha, color) else {
                continue;
            };
            let coverage = match clip_data {
                Some(values) => f32::from(values[y as usize * width as usize + x as usize]) / 255.0,
                None => 1.0,
            };
            let mut source = tile.map(|value| f32::from(value) * FACTOR);
            if clip_data.is_some() {
                for value in &mut source {
                    *value *= coverage;
                }
            }
            let inverse = 1.0 - source[3];
            let index = (y as usize * width as usize + x as usize) * 4;
            for channel in 0..4 {
                let destination = f32::from(data[index + channel]) * FACTOR;
                data[index + channel] = unnorm(destination * inverse + source[channel]);
            }
        }
    }
}

pub fn draw_text(
    pixmap: &mut Pixmap,
    fonts: &mut FontSet,
    layout: &LayoutBox,
    color: Color,
    scale: f64,
    clip: Option<&Mask>,
) {
    let Some(text) = layout.text.as_ref() else {
        return;
    };
    draw_shaped(
        pixmap,
        fonts,
        text,
        (layout.x, layout.y),
        color,
        scale,
        clip,
    );
}

pub fn draw_shaped(
    pixmap: &mut Pixmap,
    fonts: &mut FontSet,
    text: &ShapedText,
    origin: (f64, f64),
    color: Color,
    scale: f64,
    clip: Option<&Mask>,
) {
    let offset_x = origin.0 * scale;
    for line in &text.lines {
        let baseline = ((origin.1 + line.baseline) * scale).round() as i32;
        for glyph in &line.glyphs {
            let Some(mask) = fonts.glyph_mask(glyph, scale, offset_x) else {
                continue;
            };
            blend_glyph(pixmap, mask.left, baseline + mask.top, &mask, color, clip);
        }
    }
}

pub fn draw_decoration(
    pixmap: &mut Pixmap,
    layout: &LayoutBox,
    decoration: TextDecoration,
    metrics: &DecorationMetrics,
    color: Color,
    scale: f64,
    clip: Option<&Mask>,
) {
    let Some(text) = layout.text.as_ref() else {
        return;
    };
    let thickness = (metrics.underline_thickness.max(1.0 / scale) * scale)
        .round()
        .max(1.0);
    let mut paint = Paint::default();
    paint.set_color(skia_color(color));
    paint.anti_alias = false;
    for line in &text.lines {
        if line.ink_right <= line.ink_left {
            continue;
        }
        let left = ((layout.x + line.ink_left) * scale).round();
        let right = ((layout.x + line.ink_right) * scale)
            .round()
            .max(left + 1.0);
        let baseline = ((layout.y + line.baseline) * scale).round();
        let top = match decoration {
            TextDecoration::Underline => {
                baseline + (metrics.underline_offset * scale).round().max(1.0)
            }
            TextDecoration::LineThrough => {
                baseline - (metrics.strike_offset * scale).round() - (thickness / 2.0).floor()
            }
        };
        if let Some(rect) = Rect::from_xywh(
            left as f32,
            top as f32,
            (right - left) as f32,
            thickness as f32,
        ) {
            pixmap.fill_rect(rect, &paint, Transform::identity(), clip);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tiny_skia::{FillRule, PathBuilder};

    struct Lcg(u64);

    impl Lcg {
        fn next(&mut self) -> u32 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (self.0 >> 33) as u32
        }
    }

    fn random_pixmap(rng: &mut Lcg, w: u32, h: u32) -> Pixmap {
        let mut pixmap = Pixmap::new(w, h).unwrap();
        for pixel in pixmap.pixels_mut() {
            let a = (rng.next() % 256) as u8;
            let channel = |rng: &mut Lcg| (rng.next() % (u32::from(a) + 1)) as u8;
            let (r, g, b) = (channel(rng), channel(rng), channel(rng));
            *pixel = PremultipliedColorU8::from_rgba(r, g, b, a).unwrap();
        }
        pixmap
    }

    fn random_clip(rng: &mut Lcg, w: u32, h: u32) -> Mask {
        let mut mask = Mask::new(w, h).unwrap();
        let mut builder = PathBuilder::new();
        let cx = (rng.next() % w) as f32;
        let cy = (rng.next() % h) as f32;
        builder.push_circle(cx, cy, 6.0 + (rng.next() % 20) as f32);
        mask.fill_path(
            &builder.finish().unwrap(),
            FillRule::Winding,
            true,
            Transform::identity(),
        );
        mask
    }

    #[test]
    fn blend_matches_draw_pixmap() {
        let mut rng = Lcg(7);
        for round in 0..400 {
            let (w, h) = (48, 40);
            let mut fast = random_pixmap(&mut rng, w, h);
            let mut slow = fast.clone();
            let glyph = GlyphMask {
                left: 0,
                top: 0,
                width: 1 + rng.next() % 20,
                height: 1 + rng.next() % 20,
                alpha: Vec::new(),
            };
            let alpha: Vec<u8> = (0..glyph.width * glyph.height)
                .map(|_| match rng.next() % 4 {
                    0 => 0,
                    1 => 255,
                    _ => (rng.next() % 256) as u8,
                })
                .collect();
            let glyph = GlyphMask { alpha, ..glyph };
            let color = Color {
                r: (rng.next() % 256) as u8,
                g: (rng.next() % 256) as u8,
                b: (rng.next() % 256) as u8,
                a: if round % 3 == 0 {
                    255
                } else {
                    (rng.next() % 256) as u8
                },
            };
            let left = (rng.next() % 70) as i32 - 12;
            let top = (rng.next() % 60) as i32 - 10;
            let clip = (round % 2 == 0).then(|| random_clip(&mut rng, w, h));
            blend_glyph(&mut fast, left, top, &glyph, color, clip.as_ref());
            blend_through_pipeline(&mut slow, left, top, &glyph, color, clip.as_ref());
            if fast.data() != slow.data() {
                for (i, (a, b)) in fast.data().chunks(4).zip(slow.data().chunks(4)).enumerate() {
                    if a != b {
                        panic!(
                            "round {round} px {i} fast {a:?} slow {b:?} left {left} top {top} w {} h {} clip {}",
                            glyph.width,
                            glyph.height,
                            clip.is_some()
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn round_trip_keeps_every_byte() {
        for value in 0..=255u8 {
            assert_eq!(unnorm(f32::from(value) * FACTOR), value);
        }
    }
}
