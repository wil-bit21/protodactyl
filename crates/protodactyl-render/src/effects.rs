use protodactyl_model::{Color, ErrorCode, NodeKind, ProtodactylError, Result};
use tiny_skia::{Mask, Pixmap, PixmapPaint, Shader, Transform};

use crate::paint::{DeviceRect, fill_path, intersect_clip, shape_path, skia_color};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl Bounds {
    pub fn from_rect(rect: DeviceRect) -> Bounds {
        Bounds {
            x0: rect.x,
            y0: rect.y,
            x1: rect.x + rect.w,
            y1: rect.y + rect.h,
        }
    }

    pub fn expand(self, amount: f32) -> Bounds {
        Bounds {
            x0: self.x0 - amount,
            y0: self.y0 - amount,
            x1: self.x1 + amount,
            y1: self.y1 + amount,
        }
    }

    pub fn union(self, other: Bounds) -> Bounds {
        Bounds {
            x0: self.x0.min(other.x0),
            y0: self.y0.min(other.y0),
            x1: self.x1.max(other.x1),
            y1: self.y1.max(other.y1),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Region {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

impl Region {
    pub fn within(bounds: Bounds, canvas: (u32, u32), reach: i32) -> Option<Region> {
        let x0 = (bounds.x0.floor() as i64).max(-i64::from(reach));
        let y0 = (bounds.y0.floor() as i64).max(-i64::from(reach));
        let x1 = (bounds.x1.ceil() as i64).min(i64::from(canvas.0) + i64::from(reach));
        let y1 = (bounds.y1.ceil() as i64).min(i64::from(canvas.1) + i64::from(reach));
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        Some(Region {
            x: x0 as i32,
            y: y0 as i32,
            w: (x1 - x0) as u32,
            h: (y1 - y0) as u32,
        })
    }

    pub fn translation(self) -> Transform {
        Transform::from_translate(-(self.x as f32), -(self.y as f32))
    }
}

pub fn blur_radius(value: f64) -> usize {
    value.round().max(0.0) as usize
}

pub fn blur_reach(value: f64) -> i32 {
    blur_radius(value) as i32 * 3 + 1
}

fn copy_rows(canvas: &mut Pixmap, buffer: &mut Pixmap, region: Region, into_buffer: bool) {
    let x0 = i64::from(region.x).max(0);
    let y0 = i64::from(region.y).max(0);
    let x1 = (i64::from(region.x) + i64::from(region.w)).min(i64::from(canvas.width()));
    let y1 = (i64::from(region.y) + i64::from(region.h)).min(i64::from(canvas.height()));
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let canvas_width = canvas.width() as usize;
    let buffer_width = region.w as usize;
    let length = (x1 - x0) as usize * 4;
    let canvas_data = canvas.data_mut();
    let buffer_data = buffer.data_mut();
    for y in y0..y1 {
        let canvas_at = (y as usize * canvas_width + x0 as usize) * 4;
        let buffer_at = ((y - i64::from(region.y)) as usize * buffer_width
            + (x0 - i64::from(region.x)) as usize)
            * 4;
        if into_buffer {
            buffer_data[buffer_at..buffer_at + length]
                .copy_from_slice(&canvas_data[canvas_at..canvas_at + length]);
        } else {
            canvas_data[canvas_at..canvas_at + length]
                .copy_from_slice(&buffer_data[buffer_at..buffer_at + length]);
        }
    }
}

pub fn crop(canvas: &mut Pixmap, region: Region) -> Result<Pixmap> {
    let mut buffer = new_pixmap((region.w, region.h))?;
    copy_rows(canvas, &mut buffer, region, true);
    Ok(buffer)
}

pub fn write_back(canvas: &mut Pixmap, buffer: &mut Pixmap, region: Region) {
    copy_rows(canvas, buffer, region, false);
}

pub struct NodeEffectContext<'a> {
    pub kind: NodeKind,
    pub rect: DeviceRect,
    pub radii: [f32; 4],
    pub scale: f64,
    pub clip: Option<&'a Mask>,
}

fn internal(message: &str) -> ProtodactylError {
    ProtodactylError::new(ErrorCode::Internal, message.to_string())
}

fn new_pixmap(size: (u32, u32)) -> Result<Pixmap> {
    Pixmap::new(size.0, size.1).ok_or_else(|| internal("invalid canvas size"))
}

struct Divider {
    window: u32,
    magic: u64,
}

impl Divider {
    const SHIFT: u32 = 40;

    fn new(window: u32) -> Divider {
        let magic = if window <= 32768 {
            ((1_u64 << Self::SHIFT) + u64::from(window) - 1) / u64::from(window)
        } else {
            0
        };
        Divider { window, magic }
    }

    fn divide(&self, value: u32) -> u32 {
        if self.magic == 0 {
            value / self.window
        } else {
            ((u64::from(value) * self.magic) >> Self::SHIFT) as u32
        }
    }
}

fn blur_horizontal(
    source: &[u8],
    target: &mut [u8],
    width: usize,
    height: usize,
    radius: usize,
    divider: &Divider,
) {
    let stride = width * 4;
    for y in 0..height {
        let row = &source[y * stride..(y + 1) * stride];
        let out = &mut target[y * stride..(y + 1) * stride];
        let mut sums = [0_u32; 4];
        for offset in -(radius as i64)..=radius as i64 {
            let x = offset.clamp(0, width as i64 - 1) as usize;
            for channel in 0..4 {
                sums[channel] += u32::from(row[x * 4 + channel]);
            }
        }
        for x in 0..width {
            for channel in 0..4 {
                out[x * 4 + channel] = divider.divide(sums[channel]) as u8;
            }
            let remove = x.saturating_sub(radius);
            let add = (x + radius + 1).min(width - 1);
            for channel in 0..4 {
                sums[channel] = sums[channel] + u32::from(row[add * 4 + channel])
                    - u32::from(row[remove * 4 + channel]);
            }
        }
    }
}

fn blur_vertical(
    source: &[u8],
    target: &mut [u8],
    width: usize,
    height: usize,
    radius: usize,
    divider: &Divider,
) {
    let stride = width * 4;
    let mut sums = vec![0_u32; stride];
    for offset in -(radius as i64)..=radius as i64 {
        let y = offset.clamp(0, height as i64 - 1) as usize;
        let row = &source[y * stride..(y + 1) * stride];
        for (sum, value) in sums.iter_mut().zip(row) {
            *sum += u32::from(*value);
        }
    }
    for y in 0..height {
        let out = &mut target[y * stride..(y + 1) * stride];
        for (value, sum) in out.iter_mut().zip(&sums) {
            *value = divider.divide(*sum) as u8;
        }
        let remove = y.saturating_sub(radius);
        let add = (y + radius + 1).min(height - 1);
        let removed = &source[remove * stride..(remove + 1) * stride];
        let added = &source[add * stride..(add + 1) * stride];
        for ((sum, added), removed) in sums.iter_mut().zip(added).zip(removed) {
            *sum = *sum + u32::from(*added) - u32::from(*removed);
        }
    }
}

fn blur_axis(
    source: &[u8],
    target: &mut [u8],
    width: u32,
    height: u32,
    radius: usize,
    horizontal: bool,
) {
    let limit = if horizontal { width } else { height };
    let radius = radius.min(limit as usize);
    let divider = Divider::new((radius * 2 + 1) as u32);
    if horizontal {
        blur_horizontal(
            source,
            target,
            width as usize,
            height as usize,
            radius,
            &divider,
        );
    } else {
        blur_vertical(
            source,
            target,
            width as usize,
            height as usize,
            radius,
            &divider,
        );
    }
}

pub fn blur_pixmap(pixmap: &mut Pixmap, radius: f64) {
    let radius = blur_radius(radius);
    if radius == 0 {
        return;
    }
    let width = pixmap.width();
    let height = pixmap.height();
    let mut data = pixmap.data().to_vec();
    let mut horizontal = vec![0; data.len()];
    let mut vertical = vec![0; data.len()];
    for _ in 0..3 {
        blur_axis(&data, &mut horizontal, width, height, radius, true);
        blur_axis(&horizontal, &mut vertical, width, height, radius, false);
        std::mem::swap(&mut data, &mut vertical);
    }
    pixmap.data_mut().copy_from_slice(&data);
}

fn canvas_of(pixmap: &Pixmap) -> (u32, u32) {
    (pixmap.width(), pixmap.height())
}

pub fn draw_background_blur(
    pixmap: &mut Pixmap,
    path: &tiny_skia::Path,
    radius: f64,
    scale: f64,
    clip: Option<&Mask>,
) {
    let canvas = canvas_of(pixmap);
    let Some(mask) = intersect_clip(clip, path, canvas) else {
        return;
    };
    let blur = radius * scale;
    let bounds = path.bounds();
    let area = Bounds {
        x0: bounds.left(),
        y0: bounds.top(),
        x1: bounds.right(),
        y1: bounds.bottom(),
    }
    .expand(blur_reach(blur) as f32 + 1.0);
    let Some(region) = Region::within(area, canvas, 0) else {
        return;
    };
    let Ok(mut blurred) = crop(pixmap, region) else {
        return;
    };
    blur_pixmap(&mut blurred, blur);
    let source = blurred.data();
    let coverage = mask.data();
    let canvas_width = canvas.0 as usize;
    let region_width = region.w as usize;
    let target = pixmap.data_mut();
    for row in 0..region.h as usize {
        let y = region.y as usize + row;
        for column in 0..region_width {
            let x = region.x as usize + column;
            let amount = coverage[y * canvas_width + x];
            if amount == 0 {
                continue;
            }
            let offset = (y * canvas_width + x) * 4;
            let blurred_offset = (row * region_width + column) * 4;
            for channel in 0..4 {
                let original = u16::from(target[offset + channel]);
                let blurred = u16::from(source[blurred_offset + channel]);
                target[offset + channel] = ((original * u16::from(255 - amount)
                    + blurred * u16::from(amount)
                    + 127)
                    / 255) as u8;
            }
        }
    }
}

pub fn draw_drop_shadow(
    pixmap: &mut Pixmap,
    context: &NodeEffectContext<'_>,
    offset: (f64, f64),
    blur: f64,
    spread: f64,
    color: Color,
    opacity: f32,
) -> Result<()> {
    let shifted = DeviceRect {
        x: context.rect.x + (offset.0 * context.scale) as f32,
        y: context.rect.y + (offset.1 * context.scale) as f32,
        ..context.rect
    };
    let grow = (spread * context.scale) as f32;
    let Some(path) = shape_path(context.kind, shifted, context.radii, grow) else {
        return Ok(());
    };
    let blur_px = blur * context.scale / 2.0;
    let reach = blur_reach(blur_px);
    let area = Bounds::from_rect(shifted).expand(grow.abs() + reach as f32 + 2.0);
    let Some(region) = Region::within(area, canvas_of(pixmap), reach) else {
        return Ok(());
    };
    let Some(path) = path.transform(region.translation()) else {
        return Ok(());
    };
    let mut shadow = new_pixmap((region.w, region.h))?;
    fill_path(
        &mut shadow,
        &path,
        Shader::SolidColor(skia_color(color)),
        None,
    );
    blur_pixmap(&mut shadow, blur_px);
    pixmap.draw_pixmap(
        region.x,
        region.y,
        shadow.as_ref(),
        &PixmapPaint {
            opacity,
            ..PixmapPaint::default()
        },
        Transform::identity(),
        context.clip,
    );
    Ok(())
}

pub fn draw_inner_shadow(
    pixmap: &mut Pixmap,
    context: &NodeEffectContext<'_>,
    offset: (f64, f64),
    blur: f64,
    spread: f64,
    color: Color,
) -> Result<()> {
    let Some(inside_path) = shape_path(context.kind, context.rect, context.radii, 0.0) else {
        return Ok(());
    };
    let shifted = DeviceRect {
        x: context.rect.x + (offset.0 * context.scale) as f32,
        y: context.rect.y + (offset.1 * context.scale) as f32,
        ..context.rect
    };
    let Some(offset_path) = shape_path(
        context.kind,
        shifted,
        context.radii,
        (-spread * context.scale) as f32,
    ) else {
        return Ok(());
    };
    let blur_px = blur * context.scale / 2.0;
    let reach = blur_reach(blur_px);
    let area = Bounds::from_rect(context.rect)
        .union(Bounds::from_rect(shifted))
        .expand((spread * context.scale).abs() as f32 + reach as f32 + 2.0);
    let Some(region) = Region::within(area, canvas_of(pixmap), reach) else {
        return Ok(());
    };
    let (Some(inside_path), Some(offset_path)) = (
        inside_path.transform(region.translation()),
        offset_path.transform(region.translation()),
    ) else {
        return Ok(());
    };
    let size = (region.w, region.h);
    let mut inside = new_pixmap(size)?;
    let mut shifted = new_pixmap(size)?;
    fill_path(
        &mut inside,
        &inside_path,
        Shader::SolidColor(tiny_skia::Color::WHITE),
        None,
    );
    fill_path(
        &mut shifted,
        &offset_path,
        Shader::SolidColor(tiny_skia::Color::WHITE),
        None,
    );
    blur_pixmap(&mut shifted, blur_px);
    let mut shadow = new_pixmap(size)?;
    let shadow_pixels = shadow.data_mut().as_chunks_mut::<4>().0;
    let inside_pixels = inside.data().as_chunks::<4>().0;
    let shifted_pixels = shifted.data().as_chunks::<4>().0;
    for ((out, inside), shifted) in shadow_pixels
        .iter_mut()
        .zip(inside_pixels)
        .zip(shifted_pixels)
    {
        let alpha =
            u32::from(inside[3]) * u32::from(255 - shifted[3]) * u32::from(color.a) / (255 * 255);
        out[0] = (u32::from(color.r) * alpha / 255) as u8;
        out[1] = (u32::from(color.g) * alpha / 255) as u8;
        out[2] = (u32::from(color.b) * alpha / 255) as u8;
        out[3] = alpha as u8;
    }
    pixmap.draw_pixmap(
        region.x,
        region.y,
        shadow.as_ref(),
        &PixmapPaint::default(),
        Transform::identity(),
        context.clip,
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const CANVAS: (u32, u32) = (200, 160);

    fn context(rect: DeviceRect) -> NodeEffectContext<'static> {
        NodeEffectContext {
            kind: NodeKind::Frame,
            rect,
            radii: [6.0; 4],
            scale: 2.0,
            clip: None,
        }
    }

    fn full_canvas_shadow(
        context: &NodeEffectContext<'_>,
        offset: (f64, f64),
        blur: f64,
        spread: f64,
        color: Color,
        opacity: f32,
    ) -> Pixmap {
        let shifted = DeviceRect {
            x: context.rect.x + (offset.0 * context.scale) as f32,
            y: context.rect.y + (offset.1 * context.scale) as f32,
            ..context.rect
        };
        let path = shape_path(
            context.kind,
            shifted,
            context.radii,
            (spread * context.scale) as f32,
        )
        .unwrap();
        let mut shadow = new_pixmap(CANVAS).unwrap();
        fill_path(
            &mut shadow,
            &path,
            Shader::SolidColor(skia_color(color)),
            None,
        );
        blur_pixmap(&mut shadow, blur * context.scale / 2.0);
        let mut target = new_pixmap(CANVAS).unwrap();
        target.draw_pixmap(
            0,
            0,
            shadow.as_ref(),
            &PixmapPaint {
                opacity,
                ..PixmapPaint::default()
            },
            Transform::identity(),
            None,
        );
        target
    }

    const SHADOW: Color = Color {
        r: 10,
        g: 20,
        b: 30,
        a: 200,
    };

    #[test]
    fn bounded_drop_shadow_matches_the_full_canvas_result_away_from_the_border() {
        for (offset, blur, spread) in [
            ((0.0, 4.0), 12.0, 0.0),
            ((3.0, -2.0), 8.0, 2.0),
            ((-5.0, 6.0), 20.0, -3.0),
            ((0.0, 0.0), 0.0, 4.0),
        ] {
            let rect = DeviceRect {
                x: 70.0,
                y: 60.0,
                w: 60.0,
                h: 40.0,
            };
            let context = context(rect);
            let expected = full_canvas_shadow(&context, offset, blur, spread, SHADOW, 0.75);
            let mut actual = new_pixmap(CANVAS).unwrap();
            draw_drop_shadow(&mut actual, &context, offset, blur, spread, SHADOW, 0.75).unwrap();
            assert_eq!(actual.data(), expected.data(), "{offset:?} {blur} {spread}");
        }
    }

    #[test]
    fn drop_shadow_blur_does_not_smear_at_the_canvas_border() {
        let rect = DeviceRect {
            x: 0.0,
            y: 50.0,
            w: 60.0,
            h: 40.0,
        };
        let context = context(rect);
        let mut actual = new_pixmap(CANVAS).unwrap();
        draw_drop_shadow(&mut actual, &context, (0.0, 0.0), 20.0, 0.0, SHADOW, 1.0).unwrap();
        let edge = actual.pixel(0, 70).unwrap().alpha();
        let inside = actual.pixel(30, 70).unwrap().alpha();
        assert!(edge < inside, "{edge} {inside}");
        assert!(edge > 0);
    }

    #[test]
    fn layer_extent_is_bounded_by_the_blur_reach() {
        let bounds = Bounds {
            x0: 100.0,
            y0: 100.0,
            x1: 120.0,
            y1: 110.0,
        };
        let region = Region::within(bounds.expand(blur_reach(4.0) as f32), CANVAS, 13).unwrap();
        assert_eq!(
            region,
            Region {
                x: 87,
                y: 87,
                w: 46,
                h: 36
            }
        );
        assert!(Region::within(bounds, (50, 50), 0).is_none());
    }

    #[test]
    fn crop_and_write_back_round_trip_with_a_transparent_margin() {
        let mut canvas = new_pixmap((8, 8)).unwrap();
        canvas.fill(tiny_skia::Color::from_rgba8(200, 100, 50, 255));
        let region = Region {
            x: -2,
            y: 3,
            w: 6,
            h: 8,
        };
        let mut buffer = crop(&mut canvas, region).unwrap();
        assert_eq!(buffer.pixel(0, 0).unwrap().alpha(), 0);
        assert_eq!(buffer.pixel(2, 0).unwrap().alpha(), 255);
        assert_eq!(buffer.pixel(2, 7).unwrap().alpha(), 0);
        buffer.fill(tiny_skia::Color::TRANSPARENT);
        write_back(&mut canvas, &mut buffer, region);
        assert_eq!(canvas.pixel(0, 3).unwrap().alpha(), 0);
        assert_eq!(canvas.pixel(3, 7).unwrap().alpha(), 0);
        assert_eq!(canvas.pixel(4, 3).unwrap().alpha(), 255);
        assert_eq!(canvas.pixel(0, 0).unwrap().alpha(), 255);
    }

    fn reference_blur_axis(
        source: &[u8],
        target: &mut [u8],
        width: u32,
        height: u32,
        radius: usize,
        horizontal: bool,
    ) {
        let limit = if horizontal { width } else { height };
        let radius = radius.min(limit as usize);
        let window = radius * 2 + 1;
        if horizontal {
            for y in 0..height {
                let mut sums = [0_u64; 4];
                for offset in -(radius as i64)..=radius as i64 {
                    let x = offset.clamp(0, i64::from(width) - 1) as u32;
                    let index = ((y * width + x) * 4) as usize;
                    for channel in 0..4 {
                        sums[channel] += u64::from(source[index + channel]);
                    }
                }
                for x in 0..width {
                    let index = ((y * width + x) * 4) as usize;
                    for channel in 0..4 {
                        target[index + channel] = (sums[channel] / window as u64) as u8;
                    }
                    let remove =
                        (i64::from(x) - radius as i64).clamp(0, i64::from(width) - 1) as u32;
                    let add =
                        (i64::from(x) + radius as i64 + 1).clamp(0, i64::from(width) - 1) as u32;
                    let remove_index = ((y * width + remove) * 4) as usize;
                    let add_index = ((y * width + add) * 4) as usize;
                    for channel in 0..4 {
                        sums[channel] = sums[channel] - u64::from(source[remove_index + channel])
                            + u64::from(source[add_index + channel]);
                    }
                }
            }
        } else {
            for x in 0..width {
                let mut sums = [0_u64; 4];
                for offset in -(radius as i64)..=radius as i64 {
                    let y = offset.clamp(0, i64::from(height) - 1) as u32;
                    let index = ((y * width + x) * 4) as usize;
                    for channel in 0..4 {
                        sums[channel] += u64::from(source[index + channel]);
                    }
                }
                for y in 0..height {
                    let index = ((y * width + x) * 4) as usize;
                    for channel in 0..4 {
                        target[index + channel] = (sums[channel] / window as u64) as u8;
                    }
                    let remove =
                        (i64::from(y) - radius as i64).clamp(0, i64::from(height) - 1) as u32;
                    let add =
                        (i64::from(y) + radius as i64 + 1).clamp(0, i64::from(height) - 1) as u32;
                    let remove_index = ((remove * width + x) * 4) as usize;
                    let add_index = ((add * width + x) * 4) as usize;
                    for channel in 0..4 {
                        sums[channel] = sums[channel] - u64::from(source[remove_index + channel])
                            + u64::from(source[add_index + channel]);
                    }
                }
            }
        }
    }

    #[test]
    fn divider_matches_integer_division() {
        for window in (1..=300_u32).chain([4095, 32767, 32768, 32769, 70001]) {
            let divider = Divider::new(window);
            for value in (0..=window.min(70001) * 255)
                .step_by(7)
                .chain([window * 255])
            {
                assert_eq!(divider.divide(value), value / window, "{window} {value}");
            }
        }
    }

    #[test]
    fn blur_axes_match_the_reference_implementation() {
        let mut state = 12345_u32;
        let mut next = move || {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 24) as u8
        };
        for (width, height) in [(1_u32, 1_u32), (7, 5), (23, 31), (64, 9)] {
            let source: Vec<u8> = (0..width * height * 4).map(|_| next()).collect();
            for radius in [0_usize, 1, 2, 5, 9, 40] {
                for horizontal in [true, false] {
                    let mut expected = vec![0; source.len()];
                    let mut actual = vec![0; source.len()];
                    reference_blur_axis(&source, &mut expected, width, height, radius, horizontal);
                    blur_axis(&source, &mut actual, width, height, radius, horizontal);
                    assert_eq!(actual, expected, "{width}x{height} r{radius} h{horizontal}");
                }
            }
        }
    }
}
