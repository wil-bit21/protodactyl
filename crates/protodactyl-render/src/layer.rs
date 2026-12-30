use std::collections::BTreeMap;

use protodactyl_layout::LayoutBox;
use protodactyl_model::{Assets, ResolvedNode, ResolvedScreen, Result};
use protodactyl_text::FontSet;
use tiny_skia::{Path, Pixmap};

use crate::paint::{self, DeviceRect};
use crate::{PaintStats, Painter, check_scale, collect, effects, frame, new_pixmap, photo};

const MAX_LAYER_SIDE: f32 = 8192.0;

pub struct Layer {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub pixels: Pixmap,
}

pub struct LayerSource<'a> {
    pub boxes: Vec<LayoutBox>,
    pub replaced: Vec<&'a ResolvedNode>,
    pub crop: Option<[f64; 4]>,
}

fn shift(layout: &mut LayoutBox, dx: f64, dy: f64) {
    layout.x -= dx;
    layout.y -= dy;
    for child in &mut layout.children {
        shift(child, dx, dy);
    }
}

pub fn render_layer(
    root: &ResolvedNode,
    source: LayerSource<'_>,
    fonts: &mut FontSet,
    assets: &dyn Assets,
    scale: f64,
) -> Result<Option<Layer>> {
    check_scale(scale)?;
    let _scope = photo::render_scope();
    let mut nodes = BTreeMap::new();
    collect(root, &mut nodes);
    for node in &source.replaced {
        nodes.insert(node.id.as_str(), node);
    }
    let mut painter = Painter {
        fonts,
        assets,
        nodes,
        scale,
        size: (1, 1),
        fast: true,
        stats: PaintStats::default(),
    };
    let Some(mut bounds) = source
        .boxes
        .iter()
        .filter_map(|layout| painter.paint_bounds(layout))
        .reduce(effects::Bounds::union)
    else {
        return Ok(None);
    };
    if let Some([x, y, w, h]) = source.crop {
        bounds.x0 = bounds.x0.max((x * scale) as f32);
        bounds.y0 = bounds.y0.max((y * scale) as f32);
        bounds.x1 = bounds.x1.min(((x + w) * scale) as f32);
        bounds.y1 = bounds.y1.min(((y + h) * scale) as f32);
    }
    let (x, y) = (bounds.x0.floor(), bounds.y0.floor());
    let width = (bounds.x1.ceil() - x).min(MAX_LAYER_SIDE);
    let height = (bounds.y1.ceil() - y).min(MAX_LAYER_SIDE);
    if width.is_nan() || height.is_nan() || width < 1.0 || height < 1.0 {
        return Ok(None);
    }
    painter.size = (width as u32, height as u32);
    let mut pixels = new_pixmap(painter.size)?;
    let (dx, dy) = (f64::from(x) / scale, f64::from(y) / scale);
    for mut layout in source.boxes {
        shift(&mut layout, dx, dy);
        painter.draw(&mut pixels, &layout, None)?;
    }
    painter.fonts.take_warnings();
    Ok(Some(Layer {
        x: dx,
        y: dy,
        w: f64::from(width) / scale,
        h: f64::from(height) / scale,
        pixels,
    }))
}

pub fn render_chrome(
    inner: &Pixmap,
    screen: &ResolvedScreen,
    fonts: &mut FontSet,
    scale: f64,
) -> Result<Layer> {
    check_scale(scale)?;
    let (pixels, bezel) = frame::chrome(inner, screen, fonts, scale)?;
    fonts.take_warnings();
    let offset = f64::from(bezel) / scale;
    Ok(Layer {
        x: -offset,
        y: -offset,
        w: f64::from(pixels.width()) / scale,
        h: f64::from(pixels.height()) / scale,
        pixels,
    })
}

pub fn rounded_path(rect: [f64; 4], radii: [f64; 4], scale: f64) -> Option<Path> {
    let rect = DeviceRect {
        x: (rect[0] * scale) as f32,
        y: (rect[1] * scale) as f32,
        w: (rect[2] * scale) as f32,
        h: (rect[3] * scale) as f32,
    };
    let radii = paint::clamp_radii(radii, scale, rect);
    paint::shape_path(protodactyl_model::NodeKind::Frame, rect, radii, 0.0)
}

pub fn blur_backdrop(pixmap: &mut Pixmap, path: &Path, radius: f64) {
    effects::draw_background_blur(pixmap, path, radius, 1.0, None);
}
