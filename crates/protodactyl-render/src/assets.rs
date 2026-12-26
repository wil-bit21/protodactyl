use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use protodactyl_model::{
    Assets, Color, ErrorCode, ImageFit, NodeKind, ProtodactylError, ResolvedNode, ResolvedPaint,
    Result, SrcKind, classify_src,
};
use tiny_skia::{FilterQuality, IntSize, Pixmap, PixmapPaint, Shader, Transform};

use crate::effects::{Bounds, Region};
use crate::paint::DeviceRect;

fn internal(message: &str) -> ProtodactylError {
    ProtodactylError::new(ErrorCode::Internal, message.to_string())
}

fn asset_key(path: &str) -> String {
    format!("assets/{path}")
}

pub(crate) fn read_asset(assets: &dyn Assets, path: &str) -> Result<(String, Vec<u8>)> {
    let key = asset_key(path);
    let bytes = assets
        .read(&key)
        .ok_or_else(|| ProtodactylError::new(ErrorCode::Io, format!("cannot read {key}")))?;
    Ok((key, bytes))
}

fn fit_transform(source: (u32, u32), target: DeviceRect, fit: ImageFit) -> Transform {
    let source_width = source.0 as f32;
    let source_height = source.1 as f32;
    let (scale_x, scale_y) = match fit {
        ImageFit::Cover => {
            let scale = (target.w / source_width).max(target.h / source_height);
            (scale, scale)
        }
        ImageFit::Contain => {
            let scale = (target.w / source_width).min(target.h / source_height);
            (scale, scale)
        }
        ImageFit::Fill => (target.w / source_width, target.h / source_height),
    };
    let x = target.x + (target.w - source_width * scale_x) / 2.0;
    let y = target.y + (target.h - source_height * scale_y) / 2.0;
    Transform::from_row(scale_x, 0.0, 0.0, scale_y, x, y)
}

pub fn draw_image(
    pixmap: &mut Pixmap,
    assets: &dyn Assets,
    path: &str,
    target: DeviceRect,
    fit: ImageFit,
    clip: Option<&tiny_skia::Mask>,
) -> Result<()> {
    if classify_src(NodeKind::Image, path) == SrcKind::Photo {
        return Ok(());
    }
    let (key, bytes) = read_asset(assets, path)?;
    let image = image::load_from_memory(&bytes)
        .map_err(|error| ProtodactylError::new(ErrorCode::ParseError, format!("{key}: {error}")))?;
    let image = image.to_rgba8();
    let width = image.width();
    let height = image.height();
    let mut pixels = image.into_raw();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let alpha = u16::from(pixel[3]);
        for channel in &mut pixel[..3] {
            *channel = (u16::from(*channel) * alpha / 255) as u8;
        }
    }
    let size = IntSize::from_wh(width, height).ok_or_else(|| internal("invalid image size"))?;
    let source = Pixmap::from_vec(pixels, size).ok_or_else(|| internal("invalid image data"))?;
    let transform = fit_transform((width, height), target, fit);
    pixmap.draw_pixmap(
        0,
        0,
        source.as_ref(),
        &PixmapPaint {
            quality: FilterQuality::Bilinear,
            ..PixmapPaint::default()
        },
        transform,
        clip,
    );
    Ok(())
}

fn tint(pixmap: &mut Pixmap, color: Color) {
    for pixel in pixmap.data_mut().as_chunks_mut::<4>().0 {
        let alpha = u16::from(pixel[3]) * u16::from(color.a) / 255;
        pixel[0] = (u16::from(color.r) * alpha / 255) as u8;
        pixel[1] = (u16::from(color.g) * alpha / 255) as u8;
        pixel[2] = (u16::from(color.b) * alpha / 255) as u8;
        pixel[3] = alpha as u8;
    }
}

fn render_svg(
    pixmap: &mut Pixmap,
    bytes: &[u8],
    key: &str,
    target: DeviceRect,
    tint_color: Option<Color>,
    clip: Option<&tiny_skia::Mask>,
) -> Result<()> {
    let tree = resvg::usvg::Tree::from_data(bytes, &safe_svg_options())
        .map_err(|error| ProtodactylError::new(ErrorCode::ParseError, format!("{key}: {error}")))?;
    let source_width = tree.size().width();
    let source_height = tree.size().height();
    let scale = (target.w / source_width).min(target.h / source_height);
    let x = target.x + (target.w - source_width * scale) / 2.0;
    let y = target.y + (target.h - source_height * scale) / 2.0;
    let canvas = (pixmap.width(), pixmap.height());
    let Some(region) = Region::within(Bounds::from_rect(target), canvas, 0) else {
        return Ok(());
    };
    let mut rendered =
        Pixmap::new(region.w, region.h).ok_or_else(|| internal("invalid canvas size"))?;
    resvg::render(
        &tree,
        Transform::from_row(
            scale,
            0.0,
            0.0,
            scale,
            x - region.x as f32,
            y - region.y as f32,
        ),
        &mut rendered.as_mut(),
    );
    if let Some(color) = tint_color {
        tint(&mut rendered, color);
    }
    pixmap.draw_pixmap(
        region.x,
        region.y,
        rendered.as_ref(),
        &PixmapPaint {
            quality: FilterQuality::Bilinear,
            ..PixmapPaint::default()
        },
        Transform::identity(),
        clip,
    );
    Ok(())
}

pub fn safe_svg_options() -> resvg::usvg::Options<'static> {
    resvg::usvg::Options {
        image_href_resolver: resvg::usvg::ImageHrefResolver {
            resolve_data: resvg::usvg::ImageHrefResolver::default_data_resolver(),
            resolve_string: Box::new(|_, _| None),
        },
        ..resvg::usvg::Options::default()
    }
}

const RASTER_ENTRY_LIMIT: usize = 512;
const RASTER_BYTE_LIMIT: usize = 32 * 1024 * 1024;

type RasterKey = (String, u32, u32, [u8; 4]);

#[derive(Default)]
struct RasterCache {
    entries: BTreeMap<RasterKey, Rc<Pixmap>>,
    bytes: usize,
}

thread_local! {
    static ICON_TREES: RefCell<BTreeMap<String, Rc<resvg::usvg::Tree>>> =
        const { RefCell::new(BTreeMap::new()) };
    static ICON_RASTERS: RefCell<RasterCache> = RefCell::new(RasterCache::default());
}

pub fn icon_cache_len() -> usize {
    ICON_TREES.with(|trees| trees.borrow().len())
}

pub fn icon_raster_cache_len() -> usize {
    ICON_RASTERS.with(|cache| cache.borrow().entries.len())
}

pub fn parse_icon_svg(svg: &str) -> Result<(f32, f32)> {
    let tree = resvg::usvg::Tree::from_str(svg, &safe_svg_options())
        .map_err(|error| ProtodactylError::new(ErrorCode::ParseError, error.to_string()))?;
    Ok((tree.size().width(), tree.size().height()))
}

pub(crate) fn bundled_icon(name: &str) -> Result<&'static protodactyl_icons::IconEntry> {
    protodactyl_icons::resolve(name).ok_or_else(|| {
        let error =
            ProtodactylError::new(ErrorCode::InvalidValue, format!("unknown icon {name:?}"));
        match protodactyl_icons::closest(name) {
            Some(found) => error.with_hint(format!(
                "did you mean \"{found}\"? run protodactyl icon search <word>"
            )),
            None => error.with_hint("run protodactyl icon search <word>"),
        }
    })
}

fn icon_tree(entry: &protodactyl_icons::IconEntry) -> Result<Rc<resvg::usvg::Tree>> {
    if let Some(tree) = ICON_TREES.with(|trees| trees.borrow().get(entry.name).cloned()) {
        return Ok(tree);
    }
    let tree = Rc::new(
        resvg::usvg::Tree::from_str(&entry.svg(), &safe_svg_options()).map_err(|error| {
            ProtodactylError::new(
                ErrorCode::ParseError,
                format!("icon {}: {error}", entry.name),
            )
        })?,
    );
    ICON_TREES.with(|trees| {
        trees
            .borrow_mut()
            .insert(entry.name.to_string(), Rc::clone(&tree));
    });
    Ok(tree)
}

fn rasterise_icon(
    entry: &protodactyl_icons::IconEntry,
    width: u32,
    height: u32,
    tint_color: Option<Color>,
) -> Result<Pixmap> {
    let tree = icon_tree(entry)?;
    let mut rendered = Pixmap::new(width, height).ok_or_else(|| internal("invalid icon size"))?;
    let scale = (width as f32 / tree.size().width()).min(height as f32 / tree.size().height());
    let x = (width as f32 - tree.size().width() * scale) / 2.0;
    let y = (height as f32 - tree.size().height() * scale) / 2.0;
    resvg::render(
        &tree,
        Transform::from_row(scale, 0.0, 0.0, scale, x, y),
        &mut rendered.as_mut(),
    );
    if let Some(color) = tint_color {
        tint(&mut rendered, color);
    }
    Ok(rendered)
}

fn cached_icon_raster(
    entry: &protodactyl_icons::IconEntry,
    width: u32,
    height: u32,
    tint_color: Option<Color>,
) -> Result<Rc<Pixmap>> {
    let rgba = tint_color.map_or([0, 0, 0, 255], |c| [c.r, c.g, c.b, c.a]);
    let key = (entry.name.to_string(), width, height, rgba);
    if let Some(found) = ICON_RASTERS.with(|cache| cache.borrow().entries.get(&key).cloned()) {
        return Ok(found);
    }
    let pixmap = Rc::new(rasterise_icon(entry, width, height, tint_color)?);
    let size = pixmap.data().len();
    ICON_RASTERS.with(|cache| {
        let mut cache = cache.borrow_mut();
        if cache.entries.len() >= RASTER_ENTRY_LIMIT || cache.bytes + size > RASTER_BYTE_LIMIT {
            cache.entries.clear();
            cache.bytes = 0;
        }
        if size <= RASTER_BYTE_LIMIT {
            cache.bytes += size;
            cache.entries.insert(key, Rc::clone(&pixmap));
        }
    });
    Ok(pixmap)
}

fn draw_bundled_icon(
    pixmap: &mut Pixmap,
    name: &str,
    target: DeviceRect,
    tint_color: Option<Color>,
    clip: Option<&tiny_skia::Mask>,
) -> Result<()> {
    let entry = bundled_icon(name)?;
    let width = target.w.round();
    let height = target.h.round();
    if !(width >= 1.0 && height >= 1.0 && width <= 16384.0 && height <= 16384.0) {
        return Ok(());
    }
    let raster = cached_icon_raster(entry, width as u32, height as u32, tint_color)?;
    pixmap.draw_pixmap(
        target.x.round() as i32,
        target.y.round() as i32,
        raster.as_ref().as_ref(),
        &PixmapPaint::default(),
        Transform::identity(),
        clip,
    );
    Ok(())
}

pub fn draw_icon(
    pixmap: &mut Pixmap,
    assets: &dyn Assets,
    path: &str,
    target: DeviceRect,
    tint_color: Option<Color>,
    clip: Option<&tiny_skia::Mask>,
) -> Result<()> {
    match classify_src(NodeKind::Icon, path) {
        SrcKind::Icon => draw_bundled_icon(pixmap, path, target, tint_color, clip),
        SrcKind::Photo => Ok(()),
        SrcKind::Asset | SrcKind::Placeholder => {
            let (key, bytes) = read_asset(assets, path)?;
            render_svg(pixmap, &bytes, &key, target, tint_color, clip)
        }
    }
}

pub fn fitted_vector(
    node: &ResolvedNode,
    target: DeviceRect,
) -> Result<Option<(tiny_skia::Path, f32)>> {
    let Some(path_data) = node.src.as_deref() else {
        return Ok(None);
    };
    let stroke = node.stroke.as_ref();
    let invalid = || {
        ProtodactylError::new(
            ErrorCode::ParseError,
            format!("{}: invalid path data", node.id),
        )
    };
    let geometry = protodactyl_model::vector::vector_geometry(path_data, stroke.is_some())
        .map_err(|_| invalid())?;
    let path = geometry.path;
    let half_stroke = stroke.map_or(0.0, |value| value.width.max(0.0) as f32 / 2.0);
    let view_x = geometry.left - half_stroke;
    let view_y = geometry.top - half_stroke;
    let view_width = geometry.width + half_stroke * 2.0;
    let view_height = geometry.height + half_stroke * 2.0;
    if view_width <= 0.0 || view_height <= 0.0 || target.w <= 0.0 || target.h <= 0.0 {
        return Ok(None);
    }
    let fit_scale = (target.w / view_width).min(target.h / view_height);
    if !fit_scale.is_finite() || fit_scale <= 0.0 {
        return Ok(None);
    }
    let x = target.x + (target.w - view_width * fit_scale) / 2.0 - view_x * fit_scale;
    let y = target.y + (target.h - view_height * fit_scale) / 2.0 - view_y * fit_scale;
    let transform = Transform::from_row(fit_scale, 0.0, 0.0, fit_scale, x, y);
    let path = path.transform(transform).ok_or_else(invalid)?;
    Ok(Some((path, fit_scale)))
}

pub fn draw_vector(
    pixmap: &mut Pixmap,
    assets: &dyn Assets,
    node: &ResolvedNode,
    target: DeviceRect,
    clip: Option<&tiny_skia::Mask>,
) -> Result<()> {
    let Some((path, fit_scale)) = fitted_vector(node, target)? else {
        return Ok(());
    };
    let fill = node.fill.as_ref();
    let stroke = node.stroke.as_ref();
    let Some(path_clip) =
        crate::paint::intersect_clip(clip, &path, (pixmap.width(), pixmap.height()))
    else {
        return Ok(());
    };
    match fill {
        Some(ResolvedPaint::Image { src, fit }) => {
            draw_image(pixmap, assets, src, target, *fit, Some(&path_clip))?;
        }
        Some(ResolvedPaint::Photo { id, fit, .. }) => {
            crate::photo::draw_photo(pixmap, assets, id, target, *fit, Some(&path_clip))?;
        }
        Some(paint) => {
            if let Some(shader) = crate::paint::shader_for(paint, target) {
                crate::paint::fill_path(pixmap, &path, shader, Some(&path_clip));
            }
        }
        None if stroke.is_none() => {
            crate::paint::fill_path(
                pixmap,
                &path,
                Shader::SolidColor(tiny_skia::Color::BLACK),
                Some(&path_clip),
            );
        }
        None => {}
    }
    if let Some(stroke) = stroke {
        let width = (stroke.width * f64::from(fit_scale)) as f32;
        crate::paint::stroke_path_aligned(pixmap, &path, stroke, width, fit_scale as f64, clip);
    }
    Ok(())
}
