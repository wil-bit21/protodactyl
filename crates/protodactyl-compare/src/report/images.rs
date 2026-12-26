use protodactyl_render::Image;

use crate::pixel::PixelDiff;

const GUTTER: usize = 16;
const GUTTER_COLOR: [u8; 4] = [0x0A, 0x0A, 0x0A, 255];
const HEAT_COLOR: [u8; 4] = [0xF2, 0x6B, 0x6B, 255];

fn pixel(image: &Image, x: usize, y: usize) -> Option<[u8; 4]> {
    if x >= image.width as usize || y >= image.height as usize {
        return None;
    }
    let i = (y * image.width as usize + x) * 4;
    Some([
        image.rgba[i],
        image.rgba[i + 1],
        image.rgba[i + 2],
        image.rgba[i + 3],
    ])
}

fn over_white(p: [u8; 4]) -> [u8; 3] {
    let a = u32::from(p[3]);
    let blend = |c: u8| ((u32::from(c) * a + 255 * (255 - a) + 127) / 255) as u8;
    [blend(p[0]), blend(p[1]), blend(p[2])]
}

fn canvas(width: usize, height: usize, fill: [u8; 4]) -> Image {
    Image {
        width: width as u32,
        height: height as u32,
        rgba: fill.repeat(width * height),
    }
}

fn set(image: &mut Image, x: usize, y: usize, value: [u8; 4]) {
    let i = (y * image.width as usize + x) * 4;
    image.rgba[i..i + 4].copy_from_slice(&value);
}

fn copy_into(target: &mut Image, source: &Image, left: usize) {
    for y in 0..source.height as usize {
        for x in 0..source.width as usize {
            if let Some(p) = pixel(source, x, y) {
                set(target, left + x, y, p);
            }
        }
    }
}

fn mix(a: u8, b: u8) -> u8 {
    (u32::from(a) + u32::from(b)).div_ceil(2) as u8
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReportImages {
    pub side_by_side: Image,
    pub overlay: Image,
    pub heatmap: Image,
}

pub fn comparison_images(mockup: &Image, capture: &Image, diff: &PixelDiff) -> ReportImages {
    let (mw, mh) = (mockup.width as usize, mockup.height as usize);
    let (cw, ch) = (capture.width as usize, capture.height as usize);

    let mut side = canvas(mw + GUTTER + cw, mh.max(ch), GUTTER_COLOR);
    copy_into(&mut side, mockup, 0);
    copy_into(&mut side, capture, mw + GUTTER);

    let mut overlay = canvas(mw, mh, GUTTER_COLOR);
    let mut heat = canvas(mw, mh, GUTTER_COLOR);
    for y in 0..mh {
        for x in 0..mw {
            let base = over_white(pixel(mockup, x, y).unwrap_or([255, 255, 255, 255]));
            let top = pixel(capture, x, y).map(over_white).unwrap_or(base);
            set(
                &mut overlay,
                x,
                y,
                [
                    mix(base[0], top[0]),
                    mix(base[1], top[1]),
                    mix(base[2], top[2]),
                    255,
                ],
            );
            let changed = x < diff.width && y < diff.height && diff.mask[y * diff.width + x];
            let value = if changed {
                HEAT_COLOR
            } else {
                let dim = |c: u8| (f64::from(c) * 0.3).round() as u8;
                [dim(base[0]), dim(base[1]), dim(base[2]), 255]
            };
            set(&mut heat, x, y, value);
        }
    }
    ReportImages {
        side_by_side: side,
        overlay,
        heatmap: heat,
    }
}
