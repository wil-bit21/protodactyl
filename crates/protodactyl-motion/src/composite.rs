use protodactyl_render::layer::{blur_backdrop, rounded_path};
use tiny_skia::{
    BlendMode, FillRule, FilterQuality, GradientStop, LinearGradient, Mask, Paint, Path,
    PathBuilder, Pattern, Pixmap, Point, Shader, SpreadMode, Stroke, Transform,
};

use crate::ops::{Clip, Frame, Ink, Matrix, Op, Raster, Rect, concat, translate};

#[derive(Clone, Copy, PartialEq)]
struct Area {
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
}

impl Area {
    fn meet(self, other: Area) -> Area {
        Area {
            x0: self.x0.max(other.x0),
            y0: self.y0.max(other.y0),
            x1: self.x1.min(other.x1),
            y1: self.y1.min(other.y1),
        }
    }

    fn empty(self) -> bool {
        self.x1 <= self.x0 || self.y1 <= self.y0
    }

    fn size(self) -> (u32, u32) {
        (
            (self.x1 - self.x0).max(0) as u32,
            (self.y1 - self.y0).max(0) as u32,
        )
    }
}

struct Pen<'a> {
    canvas: &'a mut Pixmap,
    area: Area,
    mask: Option<Mask>,
}

#[derive(Default)]
pub struct Compositor {
    canvas: Option<Pixmap>,
    bands: Vec<Pixmap>,
}

/// The nearest pixel. Halves always go up, so moving a picture by whole pixels moves its edges along.
fn snap(value: f64) -> i32 {
    (value + 0.5).floor() as i32
}

fn upright(matrix: Matrix) -> bool {
    matrix[1].abs() < 1.0e-9 && matrix[2].abs() < 1.0e-9 && matrix[0] > 0.0 && matrix[3] > 0.0
}

fn transform(matrix: Matrix) -> Transform {
    let [a, b, c, d, e, f] = matrix.map(|value| value as f32);
    Transform::from_row(a, b, c, d, e, f)
}

fn place(matrix: Matrix, rect: Rect) -> Rect {
    [
        matrix[0] * rect[0] + matrix[4],
        matrix[3] * rect[1] + matrix[5],
        matrix[0] * rect[2],
        matrix[3] * rect[3],
    ]
}

fn color(ink: Ink, opacity: f64) -> tiny_skia::Color {
    let channel = |value: f64| (value / 255.0).clamp(0.0, 1.0) as f32;
    tiny_skia::Color::from_rgba(
        channel(ink.r),
        channel(ink.g),
        channel(ink.b),
        (ink.a * opacity).clamp(0.0, 1.0) as f32,
    )
    .unwrap_or(tiny_skia::Color::TRANSPARENT)
}

fn shape(rect: Rect, radii: [f64; 4], matrix: Matrix) -> Option<Path> {
    rounded_path(rect, radii, 1.0)?.transform(transform(matrix))
}

fn mul(value: u8, by: u32) -> u32 {
    let product = u32::from(value) * by + 128;
    (product + (product >> 8)) >> 8
}

fn copy(canvas: &mut Pixmap, from: &Pixmap, at: (i32, i32), area: Area, opacity: f64) {
    let area = area.meet(Area {
        x0: at.0,
        y0: at.1,
        x1: at.0 + from.width() as i32,
        y1: at.1 + from.height() as i32,
    });
    if area.empty() {
        return;
    }
    let level = (opacity.clamp(0.0, 1.0) * 255.0).round() as u32;
    let (width, source_width) = (canvas.width() as usize, from.width() as usize);
    let span = (area.x1 - area.x0) as usize * 4;
    let source = from.data();
    let target = canvas.data_mut();
    for y in area.y0..area.y1 {
        let to = (y as usize * width + area.x0 as usize) * 4;
        let start = ((y - at.1) as usize * source_width + (area.x0 - at.0) as usize) * 4;
        let row = &source[start..start + span];
        let line = &mut target[to..to + span];
        for (under, over) in line
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(row.as_chunks::<4>().0)
        {
            if over[3] == 0 {
                continue;
            }
            if level == 255 && over[3] == 255 {
                *under = *over;
                continue;
            }
            let alpha = mul(over[3], level);
            for channel in 0..4 {
                under[channel] =
                    (mul(over[channel], level) + mul(under[channel], 255 - alpha)).min(255) as u8;
            }
        }
    }
}

impl Pen<'_> {
    fn whole(&self) -> bool {
        self.area
            == Area {
                x0: 0,
                y0: 0,
                x1: self.canvas.width() as i32,
                y1: self.canvas.height() as i32,
            }
    }

    fn held(&self) -> Option<Mask> {
        if self.mask.is_some() || self.whole() {
            return self.mask.clone();
        }
        let mut mask = Mask::new(self.canvas.width(), self.canvas.height())?;
        let width = self.canvas.width() as usize;
        for y in self.area.y0..self.area.y1 {
            let start = y as usize * width;
            mask.data_mut()[start + self.area.x0 as usize..start + self.area.x1 as usize].fill(255);
        }
        Some(mask)
    }

    fn clipped(&mut self, clip: Option<Clip>, matrix: Matrix) -> (Area, Option<Mask>) {
        let Some(clip) = clip else {
            return (self.area, self.mask.clone());
        };
        let square = clip.radii.iter().all(|radius| *radius <= 0.0);
        let mut area = self.area;
        if upright(matrix) {
            let [x, y, w, h] = place(matrix, clip.rect);
            area = area.meet(if square {
                Area {
                    x0: snap(x),
                    y0: snap(y),
                    x1: snap(x + w),
                    y1: snap(y + h),
                }
            } else {
                Area {
                    x0: x.floor() as i32,
                    y0: y.floor() as i32,
                    x1: (x + w).ceil() as i32,
                    y1: (y + h).ceil() as i32,
                }
            });
            if square {
                return (area, self.mask.clone());
            }
        }
        let Some(path) = shape(clip.rect, clip.radii, matrix) else {
            return (
                Area {
                    x1: area.x0,
                    ..area
                },
                None,
            );
        };
        let mask = match self.mask.clone() {
            Some(mut mask) => {
                mask.intersect_path(&path, FillRule::Winding, true, Transform::identity());
                Some(mask)
            }
            None => Mask::new(self.canvas.width(), self.canvas.height()).map(|mut mask| {
                mask.fill_path(&path, FillRule::Winding, true, Transform::identity());
                mask
            }),
        };
        (area, mask)
    }

    fn raster(&mut self, raster: &Raster, rect: Rect, matrix: Matrix, opacity: f64) {
        let pixels = &raster.pixels;
        let (wide, tall) = (f64::from(pixels.width()), f64::from(pixels.height()));
        if upright(matrix) {
            let [x, y, w, h] = place(matrix, rect);
            if (w - wide).abs() < 0.01 && (h - tall).abs() < 0.01 && self.mask.is_none() {
                let at = (snap(x), snap(y));
                copy(self.canvas, pixels, at, self.area, opacity);
                return;
            }
        }
        let local = concat(
            matrix,
            [rect[2] / wide, 0.0, 0.0, rect[3] / tall, rect[0], rect[1]],
        );
        let Some(bounds) = tiny_skia::Rect::from_xywh(0.0, 0.0, wide as f32, tall as f32) else {
            return;
        };
        let paint = Paint {
            shader: Pattern::new(
                pixels.as_ref(),
                SpreadMode::Pad,
                FilterQuality::Bilinear,
                opacity.clamp(0.0, 1.0) as f32,
                Transform::identity(),
            ),
            ..Paint::default()
        };
        let mask = self.held();
        self.canvas.fill_path(
            &PathBuilder::from_rect(bounds),
            &paint,
            FillRule::Winding,
            transform(local),
            mask.as_ref(),
        );
    }

    fn paint(&mut self, path: &Path, shader: Shader<'_>, blend_mode: BlendMode) {
        let paint = Paint {
            shader,
            blend_mode,
            anti_alias: true,
            ..Paint::default()
        };
        let mask = self.held();
        self.canvas.fill_path(
            path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            mask.as_ref(),
        );
    }

    fn run(&mut self, ops: &[Op], matrix: Matrix, opacity: f64) {
        for op in ops {
            match op {
                Op::Layer { raster, rect } => self.raster(raster, *rect, matrix, opacity),
                Op::Fill {
                    rect,
                    radii,
                    fill,
                    stroke,
                } => {
                    if fill.a > 0.0
                        && let Some(path) = shape(*rect, *radii, matrix)
                    {
                        self.paint(
                            &path,
                            Shader::SolidColor(color(*fill, opacity)),
                            BlendMode::SourceOver,
                        );
                    }
                    if let Some((ink, width)) = stroke
                        && *width > 0.0
                    {
                        let half = width / 2.0;
                        let inner = [
                            rect[0] + half,
                            rect[1] + half,
                            rect[2] - width,
                            rect[3] - width,
                        ];
                        let radii = radii.map(|radius| (radius - half).max(0.0));
                        if let Some(path) = shape(inner, radii, matrix) {
                            let paint = Paint {
                                shader: Shader::SolidColor(color(*ink, opacity)),
                                anti_alias: true,
                                ..Paint::default()
                            };
                            let stroke = Stroke {
                                width: (width * matrix[0].hypot(matrix[1])) as f32,
                                ..Stroke::default()
                            };
                            let mask = self.held();
                            self.canvas.stroke_path(
                                &path,
                                &paint,
                                &stroke,
                                Transform::identity(),
                                mask.as_ref(),
                            );
                        }
                    }
                }
                Op::Blur {
                    rect,
                    radii,
                    radius,
                } => {
                    if let Some(path) = shape(*rect, *radii, matrix) {
                        blur_backdrop(self.canvas, &path, radius * matrix[0]);
                    }
                }
                Op::Sheen { rect, at, ink } => {
                    let band = (rect[2] * 0.4).max(60.0);
                    let middle = rect[0] - band + (rect[2] + band * 2.0) * at;
                    let point = |x: f64| {
                        Point::from_xy(
                            (matrix[0] * x + matrix[2] * rect[1] + matrix[4]) as f32,
                            (matrix[1] * x + matrix[3] * rect[1] + matrix[5]) as f32,
                        )
                    };
                    let clear = Ink { a: 0.0, ..*ink };
                    let shader = LinearGradient::new(
                        point(middle - band),
                        point(middle + band),
                        vec![
                            GradientStop::new(0.0, color(clear, 1.0)),
                            GradientStop::new(0.5, color(*ink, opacity)),
                            GradientStop::new(1.0, color(clear, 1.0)),
                        ],
                        SpreadMode::Pad,
                        Transform::identity(),
                    );
                    if let (Some(shader), Some(path)) = (shader, shape(*rect, [0.0; 4], matrix)) {
                        self.paint(&path, shader, BlendMode::SourceAtop);
                    }
                }
                Op::Group {
                    matrix: inner,
                    opacity: seen,
                    clip,
                    isolate,
                    ops,
                } => {
                    let matrix = concat(matrix, *inner);
                    let (area, mask) = self.clipped(*clip, matrix);
                    if area.empty() {
                        continue;
                    }
                    let seen = seen * opacity;
                    let single = matches!(ops.as_slice(), [Op::Layer { .. }]);
                    if *isolate || (seen < 0.999 && !single) {
                        self.isolated(ops, matrix, seen, area, mask);
                        continue;
                    }
                    let mut pen = Pen {
                        canvas: self.canvas,
                        area,
                        mask,
                    };
                    pen.run(ops, matrix, if single { seen } else { 1.0 });
                }
            }
        }
    }

    fn trim(&mut self, rect: Rect, corner: f64, matrix: Matrix) {
        let mut path = PathBuilder::new();
        let square = place(matrix, rect).map(|value| value as f32);
        if let Some(square) = tiny_skia::Rect::from_xywh(square[0], square[1], square[2], square[3])
        {
            path.push_rect(square);
        }
        if let Some(round) = shape(rect, [corner; 4], matrix) {
            path.push_path(&round);
        }
        if let Some(path) = path.finish() {
            let paint = Paint {
                shader: Shader::SolidColor(tiny_skia::Color::BLACK),
                blend_mode: BlendMode::DestinationOut,
                anti_alias: true,
                ..Paint::default()
            };
            self.canvas.fill_path(
                &path,
                &paint,
                FillRule::EvenOdd,
                Transform::identity(),
                None,
            );
        }
    }

    fn isolated(
        &mut self,
        ops: &[Op],
        matrix: Matrix,
        opacity: f64,
        area: Area,
        mask: Option<Mask>,
    ) {
        let (width, height) = area.size();
        let Some(mut sheet) = Pixmap::new(width, height) else {
            return;
        };
        let mut pen = Pen {
            canvas: &mut sheet,
            area: Area {
                x0: 0,
                y0: 0,
                x1: width as i32,
                y1: height as i32,
            },
            mask: None,
        };
        pen.run(
            ops,
            concat(translate(-f64::from(area.x0), -f64::from(area.y0)), matrix),
            1.0,
        );
        if mask.is_none() {
            copy(self.canvas, &sheet, (area.x0, area.y0), area, opacity);
            return;
        }
        self.canvas.draw_pixmap(
            area.x0,
            area.y0,
            sheet.as_ref(),
            &tiny_skia::PixmapPaint {
                opacity: opacity.clamp(0.0, 1.0) as f32,
                ..tiny_skia::PixmapPaint::default()
            },
            Transform::identity(),
            mask.as_ref(),
        );
    }
}

fn blurs(ops: &[Op]) -> bool {
    ops.iter().any(|op| match op {
        Op::Blur { .. } => true,
        Op::Group { ops, .. } => blurs(ops),
        _ => false,
    })
}

fn size_of(frame: &Frame, scale: f64) -> (u32, u32) {
    let edge = (frame.bezel * scale).round();
    let side = |length: f64| ((length * scale).round() + edge * 2.0).max(1.0) as u32;
    (side(frame.width), side(frame.height))
}

/// Draws the part of a frame that starts `top` pixels down.
fn paint_from(canvas: &mut Pixmap, frame: &Frame, scale: f64, top: u32) {
    let edge = (frame.bezel * scale).round();
    canvas.data_mut().fill(0);
    let mut pen = Pen {
        area: Area {
            x0: 0,
            y0: 0,
            x1: canvas.width() as i32,
            y1: canvas.height() as i32,
        },
        canvas,
        mask: None,
    };
    let page = [scale, 0.0, 0.0, scale, edge, edge - f64::from(top)];
    let (content, chrome) = frame.ops.split_at(frame.ops.len().min(1));
    pen.run(content, page, 1.0);
    if frame.corner > 0.0 {
        pen.trim([0.0, 0.0, frame.width, frame.height], frame.corner, page);
    }
    pen.run(chrome, page, 1.0);
}

fn fitted(canvas: Option<Pixmap>, (width, height): (u32, u32)) -> Option<Pixmap> {
    canvas
        .filter(|canvas| (canvas.width(), canvas.height()) == (width, height))
        .or_else(|| Pixmap::new(width, height))
}

impl Compositor {
    pub fn draw(&mut self, frame: &Frame, scale: f64) -> Option<&Pixmap> {
        self.canvas = fitted(self.canvas.take(), size_of(frame, scale));
        paint_from(self.canvas.as_mut()?, frame, scale, 0);
        self.canvas.as_ref()
    }

    /// Draws like [`Compositor::draw`] on up to `threads` threads, and hands the size and the
    /// bytes over after `finish` went through them, which also happens on those threads.
    pub fn draw_on(
        &mut self,
        frame: &Frame,
        scale: f64,
        threads: usize,
        finish: impl Fn(&mut [u8]) + Sync,
    ) -> Option<(u32, u32, Vec<u8>)> {
        let (width, height) = size_of(frame, scale);
        // A blur reads the pixels around it, which another band may hold.
        let threads = if blurs(&frame.ops) { 1 } else { threads.max(1) };
        let tall = height.div_ceil(threads as u32);
        let count = height.div_ceil(tall);
        let mut known = std::mem::take(&mut self.bands).into_iter();
        for band in 0..count {
            let size = (width, tall.min(height - band * tall));
            self.bands.push(fitted(known.next(), size)?);
        }
        let mut bytes = vec![0; width as usize * height as usize * 4];
        let paint = |index: u32, band: &mut Pixmap, part: &mut [u8]| {
            paint_from(band, frame, scale, index * tall);
            part.copy_from_slice(band.data());
            finish(part);
        };
        std::thread::scope(|scope| {
            let parts = bytes.chunks_mut(width as usize * tall as usize * 4);
            let mut parts = (0..).zip(self.bands.iter_mut().zip(parts));
            let first = parts.next();
            for (index, (band, part)) in parts {
                let paint = &paint;
                scope.spawn(move || paint(index, band, part));
            }
            if let Some((index, (band, part))) = first {
                paint(index, band, part);
            }
        });
        Some((width, height, bytes))
    }
}
