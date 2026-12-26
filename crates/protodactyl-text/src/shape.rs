use cosmic_text::{Attrs, Buffer, Family, Metrics, Shaping, Weight, Wrap};
use protodactyl_model::{ResolvedTypography, TextAlign, TextOverflow};

use crate::fonts::{FaceId, FontSet, SHAPE_CACHE_BYTES, ShapeKey};

const ELLIPSIS: &str = "\u{2026}";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glyph {
    pub face: FaceId,
    pub id: u16,
    pub x: f64,
    pub size: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShapedLine {
    pub top: f64,
    pub baseline: f64,
    pub width: f64,
    pub ink_left: f64,
    pub ink_right: f64,
    pub glyphs: Vec<Glyph>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DecorationMetrics {
    pub underline_offset: f64,
    pub underline_thickness: f64,
    pub strike_offset: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShapedText {
    pub width: f64,
    pub height: f64,
    pub lines: Vec<ShapedLine>,
}

struct RawLine {
    baseline_offset: f64,
    width: f64,
    glyphs: Vec<Glyph>,
    spaces: Vec<bool>,
    advances: Vec<f64>,
    paragraph_end: bool,
    source: String,
}

struct Params {
    family: String,
    weight: u16,
    size: f64,
    line_height: f64,
    letter_spacing: f64,
}

impl FontSet {
    fn layout_raw(&mut self, text: &str, p: &Params, width: Option<f64>) -> Vec<RawLine> {
        let size = p.size.max(0.01) as f32;
        let line_height = p.line_height.max(0.01) as f32;
        let mut buffer = Buffer::new_empty(Metrics::new(size, line_height));
        buffer.set_wrap(if width.is_some() {
            Wrap::WordOrGlyph
        } else {
            Wrap::None
        });
        buffer.set_size(width.map(|w| w as f32), None);
        let attrs = Attrs::new()
            .family(Family::Name(&p.family))
            .weight(Weight(p.weight))
            .letter_spacing((p.letter_spacing / f64::from(size)) as f32);
        buffer.set_text(text, &attrs, Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut self.system, false);
        let runs: Vec<_> = buffer.layout_runs().collect();
        runs.iter()
            .enumerate()
            .map(|(i, run)| {
                let mut start = usize::MAX;
                let mut end = 0;
                let mut spaces = Vec::new();
                let mut advances = Vec::new();
                let glyphs = run
                    .glyphs
                    .iter()
                    .map(|g| {
                        start = start.min(g.start);
                        end = end.max(g.end);
                        spaces.push(
                            run.text
                                .get(g.start..g.end)
                                .is_some_and(|t| t.chars().all(char::is_whitespace)),
                        );
                        advances.push(f64::from(g.w));
                        Glyph {
                            face: FaceId(g.font_id),
                            id: g.glyph_id,
                            x: f64::from(g.x + g.x_offset),
                            size: p.size,
                        }
                    })
                    .collect();
                let source = if start <= end && end <= run.text.len() {
                    run.text[start..end].to_string()
                } else {
                    String::new()
                };
                RawLine {
                    baseline_offset: f64::from(run.line_y - run.line_top),
                    width: f64::from(run.line_w),
                    glyphs,
                    spaces,
                    advances,
                    paragraph_end: runs.get(i + 1).is_none_or(|n| n.line_i != run.line_i),
                    source,
                }
            })
            .collect()
    }

    fn longest_fit(
        &mut self,
        line: &RawLine,
        p: &Params,
        limit: f64,
        suffix: &str,
    ) -> Option<RawLine> {
        let chars: Vec<usize> = line
            .source
            .char_indices()
            .map(|(i, _)| i)
            .chain(std::iter::once(line.source.len()))
            .collect();
        let candidate = |n: usize| format!("{}{suffix}", line.source[..chars[n]].trim_end());
        let measure = |this: &mut FontSet, n: usize| {
            this.layout_raw(&candidate(n), p, None)
                .into_iter()
                .next()
                .filter(|l| l.width <= limit)
        };
        measure(self, 0)?;
        let (mut lo, mut hi) = (0, chars.len() - 1);
        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            if measure(self, mid).is_some() {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        let mut out = measure(self, lo)?;
        out.baseline_offset = line.baseline_offset;
        Some(out)
    }

    fn ellipsize(&mut self, line: &RawLine, p: &Params, max_width: Option<f64>) -> RawLine {
        let limit = max_width.unwrap_or(f64::INFINITY);
        if let Some(out) = self.longest_fit(line, p, limit, ELLIPSIS) {
            return out;
        }
        if let Some(out) = self.longest_fit(line, p, limit, "") {
            return out;
        }
        RawLine {
            baseline_offset: line.baseline_offset,
            width: 0.0,
            glyphs: Vec::new(),
            spaces: Vec::new(),
            advances: Vec::new(),
            paragraph_end: true,
            source: String::new(),
        }
    }

    pub fn min_content_width(&mut self, text: &str, style: &ResolvedTypography) -> f64 {
        text.split_whitespace()
            .map(|word| {
                self.shape(word, style, None, None, TextOverflow::Clip, TextAlign::Left)
                    .width
            })
            .fold(0.0, f64::max)
    }

    pub fn decoration_metrics(&mut self, style: &ResolvedTypography) -> DecorationMetrics {
        let size = style.font_size;
        let fallback = DecorationMetrics {
            underline_offset: size * 0.1,
            underline_thickness: size * 0.07,
            strike_offset: size * 0.25,
        };
        let (_, weight) = self.resolve_family(&style.font_family, style.font_weight);
        let shaped = self.shape("x", style, None, None, TextOverflow::Clip, TextAlign::Left);
        let Some(face) = shaped
            .lines
            .first()
            .and_then(|line| line.glyphs.first())
            .map(|glyph| glyph.face)
        else {
            return fallback;
        };
        let Some(font) = self.system.get_font(face.0, fontdb::Weight(weight)) else {
            return fallback;
        };
        let metrics = font.as_swash().metrics(&[]).scale(size as f32);
        let underline_offset = -f64::from(metrics.underline_offset);
        let thickness = f64::from(metrics.stroke_size);
        let x_height = f64::from(metrics.x_height);
        DecorationMetrics {
            underline_offset: if underline_offset > 0.0 {
                underline_offset
            } else {
                fallback.underline_offset
            },
            underline_thickness: if thickness > 0.0 {
                thickness
            } else {
                fallback.underline_thickness
            },
            strike_offset: if x_height > 0.0 {
                x_height / 2.0
            } else {
                fallback.strike_offset
            },
        }
    }

    pub fn shape_cache_len(&self) -> usize {
        self.shaped.len()
    }

    pub fn shape(
        &mut self,
        text: &str,
        style: &ResolvedTypography,
        max_width: Option<f64>,
        max_lines: Option<u32>,
        overflow: TextOverflow,
        align: TextAlign,
    ) -> ShapedText {
        let (family, weight) = self.resolve_family(&style.font_family, style.font_weight);
        let key = ShapeKey {
            text: text.to_string(),
            family: family.clone(),
            weight,
            size: style.font_size.to_bits(),
            line_height: style.line_height.to_bits(),
            letter_spacing: style.letter_spacing.to_bits(),
            max_width: max_width.map(f64::to_bits),
            max_lines,
            overflow,
            align,
        };
        if let Some(hit) = self.shaped.get(&key) {
            return hit.clone();
        }
        let shaped = self.shape_uncached(
            text, style, family, weight, max_width, max_lines, overflow, align,
        );
        let cost = key.text.len()
            + key.family.len()
            + 128
            + shaped
                .lines
                .iter()
                .map(|line| 64 + line.glyphs.len() * std::mem::size_of::<Glyph>())
                .sum::<usize>();
        if cost <= SHAPE_CACHE_BYTES {
            if self.shaped_bytes + cost > SHAPE_CACHE_BYTES {
                self.shaped.clear();
                self.shaped_bytes = 0;
            }
            self.shaped_bytes += cost;
            self.shaped.insert(key, shaped.clone());
        }
        shaped
    }

    #[allow(clippy::too_many_arguments)]
    fn shape_uncached(
        &mut self,
        text: &str,
        style: &ResolvedTypography,
        family: String,
        weight: u16,
        max_width: Option<f64>,
        max_lines: Option<u32>,
        overflow: TextOverflow,
        align: TextAlign,
    ) -> ShapedText {
        let p = Params {
            family,
            weight,
            size: style.font_size,
            line_height: style.line_height,
            letter_spacing: style.letter_spacing,
        };
        let mut raw = self.layout_raw(text, &p, max_width);
        if let Some(limit) = max_lines {
            let limit = limit.max(1) as usize;
            if raw.len() > limit {
                raw.truncate(limit);
                if overflow == TextOverflow::Ellipsis {
                    let last = raw.pop().expect("at least one line");
                    let replaced = self.ellipsize(&last, &p, max_width);
                    raw.push(replaced);
                }
            }
        }
        let mut lines = Vec::with_capacity(raw.len());
        let mut width: f64 = 0.0;
        for (i, line) in raw.into_iter().enumerate() {
            let mut line = line;
            if let (TextAlign::Justify, Some(w)) = (align, max_width) {
                justify(&mut line, w);
            }
            let shift = match (align, max_width) {
                (TextAlign::Center, Some(w)) => (w - line.width) / 2.0,
                (TextAlign::Right, Some(w)) => w - line.width,
                _ => 0.0,
            };
            let top = i as f64 * style.line_height;
            width = width.max(line.width);
            let first = line.spaces.iter().position(|s| !s);
            let last = line.spaces.iter().rposition(|s| !s);
            let (ink_left, ink_right) = match (first, last) {
                (Some(first), Some(last)) => (
                    line.glyphs[first].x + shift,
                    line.glyphs[last].x + line.advances[last] + shift,
                ),
                _ => (0.0, 0.0),
            };
            lines.push(ShapedLine {
                top,
                baseline: top + line.baseline_offset,
                width: line.width,
                ink_left,
                ink_right,
                glyphs: line
                    .glyphs
                    .into_iter()
                    .map(|g| Glyph {
                        x: g.x + shift,
                        ..g
                    })
                    .collect(),
            });
        }
        ShapedText {
            width,
            height: lines.len() as f64 * style.line_height,
            lines,
        }
    }
}

fn justify(line: &mut RawLine, max_width: f64) {
    if line.paragraph_end {
        return;
    }
    let Some(last) = line.spaces.iter().rposition(|s| !s) else {
        return;
    };
    let first = line.spaces.iter().position(|s| !s).unwrap_or(0);
    let gaps = line.spaces[first..last].iter().filter(|s| **s).count();
    let content_end = line.glyphs[last].x + line.advances[last];
    let extra = max_width - content_end;
    if gaps == 0 || extra <= 0.0 {
        return;
    }
    let per_gap = extra / gaps as f64;
    let mut seen = 0usize;
    for i in first..=last {
        if line.spaces[i] {
            seen += 1;
        } else {
            line.glyphs[i].x += per_gap * seen as f64;
        }
    }
    line.width = max_width;
}
