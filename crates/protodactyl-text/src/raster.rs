use cosmic_text::{CacheKey, CacheKeyFlags, Weight};
use swash::scale::image::Content;
use swash::zeno::Command;

use crate::fonts::FontSet;
use crate::shape::Glyph;

#[derive(Debug, Clone, PartialEq)]
pub struct GlyphMask {
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    pub alpha: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PathOp {
    MoveTo(f64, f64),
    LineTo(f64, f64),
    QuadTo(f64, f64, f64, f64),
    CubicTo(f64, f64, f64, f64, f64, f64),
    Close,
}

impl FontSet {
    pub fn glyph_mask(&mut self, glyph: &Glyph, scale: f64, offset_x: f64) -> Option<GlyphMask> {
        let pen = (glyph.x * scale + offset_x) as f32;
        let (key, x, _) = CacheKey::new(
            glyph.face.0,
            glyph.id,
            (glyph.size * scale) as f32,
            (pen, 0.0),
            Weight::NORMAL,
            CacheKeyFlags::DISABLE_HINTING,
        );
        let cached = match self.masks.get(&key) {
            Some(hit) => hit.clone(),
            None => {
                let built = self
                    .swash
                    .get_image_uncached(&mut self.system, key)
                    .filter(|image| {
                        image.content == Content::Mask
                            && image.placement.width != 0
                            && image.placement.height != 0
                    })
                    .map(|image| GlyphMask {
                        left: image.placement.left,
                        top: -image.placement.top,
                        width: image.placement.width,
                        height: image.placement.height,
                        alpha: image.data,
                    });
                let cost = 96 + built.as_ref().map_or(0, |mask| mask.alpha.len());
                if cost <= self.mask_cap {
                    if self.mask_bytes + cost > self.mask_cap {
                        self.masks.clear();
                        self.mask_bytes = 0;
                    }
                    self.mask_bytes += cost;
                    self.masks.insert(key, built.clone());
                }
                built
            }
        };
        cached.map(|mask| GlyphMask {
            left: x + mask.left,
            ..mask
        })
    }

    pub fn glyph_outline(&mut self, glyph: &Glyph) -> Option<Vec<PathOp>> {
        let (key, _, _) = CacheKey::new(
            glyph.face.0,
            glyph.id,
            glyph.size as f32,
            (0.0, 0.0),
            Weight::NORMAL,
            CacheKeyFlags::DISABLE_HINTING,
        );
        let commands = self
            .swash
            .get_outline_commands_uncached(&mut self.system, key)?;
        let p = |v: swash::zeno::Vector| (f64::from(v.x), -f64::from(v.y));
        Some(
            commands
                .iter()
                .map(|c| match *c {
                    Command::MoveTo(a) => {
                        let a = p(a);
                        PathOp::MoveTo(a.0, a.1)
                    }
                    Command::LineTo(a) => {
                        let a = p(a);
                        PathOp::LineTo(a.0, a.1)
                    }
                    Command::QuadTo(a, b) => {
                        let (a, b) = (p(a), p(b));
                        PathOp::QuadTo(a.0, a.1, b.0, b.1)
                    }
                    Command::CurveTo(a, b, c) => {
                        let (a, b, c) = (p(a), p(b), p(c));
                        PathOp::CubicTo(a.0, a.1, b.0, b.1, c.0, c.1)
                    }
                    Command::Close => PathOp::Close,
                })
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use protodactyl_model::{ResolvedTypography, TextAlign, TextOverflow};

    #[test]
    fn mask_cache_stays_under_its_byte_cap_and_output_is_stable() {
        let mut fonts = FontSet::new();
        fonts.mask_cap = 200_000;
        let style = ResolvedTypography {
            font_family: "Inter".into(),
            font_size: 120.0,
            font_weight: 400,
            line_height: 144.0,
            letter_spacing: 0.0,
        };
        let shaped = fonts.shape(
            "Hamburgefonstiv 0123456789",
            &style,
            None,
            None,
            TextOverflow::Clip,
            TextAlign::Left,
        );
        let glyphs: Vec<Glyph> = shaped.lines[0].glyphs.clone();
        let first = fonts.glyph_mask(&glyphs[0], 3.0, 0.0);
        let mut total = 0;
        for glyph in &glyphs {
            total += fonts
                .glyph_mask(glyph, 3.0, 0.0)
                .map_or(0, |m| m.alpha.len());
            assert!(fonts.mask_bytes <= fonts.mask_cap);
        }
        assert!(total > fonts.mask_cap);
        assert!(fonts.mask_bytes > 0);
        assert_eq!(first, fonts.glyph_mask(&glyphs[0], 3.0, 0.0));
        assert_eq!(first, FontSet::new().glyph_mask(&glyphs[0], 3.0, 0.0));
    }
}
