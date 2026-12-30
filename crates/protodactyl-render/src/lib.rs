mod assets;
mod effects;
mod frame;
pub mod layer;
mod paint;
pub mod photo;
pub mod placeholder;
mod svg;
mod text;

pub use assets::{icon_cache_len, icon_raster_cache_len, parse_icon_svg, safe_svg_options};
pub use svg::render_svg;

use std::collections::BTreeMap;

use protodactyl_layout::{LayoutBox, LayoutTree, layout_screen, layout_warnings};
use protodactyl_model::{
    Assets, Color, ErrorCode, NodeKind, Project, ProtodactylError, ResolveOptions, ResolvedEffect,
    ResolvedNode, ResolvedPaint, ResolvedScreen, ResolvedStroke, Result, ScreenRef, SrcKind,
    StrokeAlign, classify_src, resolve_screen_with,
};
use protodactyl_text::FontSet;
use tiny_skia::{Mask, Pixmap, PixmapPaint, Transform};

pub use frame::BEZEL;
use paint::{DeviceRect, clamp_radii, fill_path, intersect_clip, shader_for, shape_path};

#[derive(Debug, Clone, PartialEq)]
pub struct RenderOptions {
    pub scale: f64,
    pub frame: bool,
    pub system_ui: bool,
    pub highlight: Option<String>,
    pub background: Option<Color>,
    pub under: Option<Image>,
    pub insets: Option<[f64; 4]>,
}

impl Default for RenderOptions {
    fn default() -> Self {
        RenderOptions {
            scale: 1.0,
            frame: false,
            system_ui: true,
            highlight: None,
            background: None,
            under: None,
            insets: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Rendered {
    pub image: Image,
    pub layout: LayoutTree,
    pub resolved: ResolvedScreen,
    pub warnings: Vec<String>,
}

#[doc(hidden)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PaintStats {
    pub drawn: u32,
    pub skipped: u32,
    pub clip_masks: u32,
}

struct Painter<'a> {
    fonts: &'a mut FontSet,
    assets: &'a dyn Assets,
    nodes: BTreeMap<&'a str, &'a ResolvedNode>,
    scale: f64,
    size: (u32, u32),
    fast: bool,
    stats: PaintStats,
}

fn is_whole(rect: DeviceRect) -> bool {
    [rect.x, rect.y, rect.w, rect.h]
        .iter()
        .all(|v| v.fract() == 0.0 && v.abs() < 1.0e6)
        && rect.w > 0.0
        && rect.h > 0.0
}

fn disjoint(a: effects::Bounds, b: effects::Bounds) -> bool {
    a.x1 < b.x0 || a.x0 > b.x1 || a.y1 < b.y0 || a.y0 > b.y1
}

fn collect<'a>(node: &'a ResolvedNode, into: &mut BTreeMap<&'a str, &'a ResolvedNode>) {
    into.insert(node.id.as_str(), node);
    for child in &node.children {
        collect(child, into);
    }
}

fn internal(message: &str) -> ProtodactylError {
    ProtodactylError::new(ErrorCode::Internal, message.to_string())
}

fn new_pixmap(size: (u32, u32)) -> Result<Pixmap> {
    Pixmap::new(size.0, size.1).ok_or_else(|| internal("invalid canvas size"))
}

impl Painter<'_> {
    fn device_rect(&self, layout: &LayoutBox) -> DeviceRect {
        DeviceRect {
            x: (layout.x * self.scale) as f32,
            y: (layout.y * self.scale) as f32,
            w: (layout.w * self.scale) as f32,
            h: (layout.h * self.scale) as f32,
        }
    }

    fn paint_bounds(&self, layout: &LayoutBox) -> Option<effects::Bounds> {
        self.bounds_of(layout, false)
    }

    fn bounds_of(&self, layout: &LayoutBox, generous: bool) -> Option<effects::Bounds> {
        let node = self.nodes.get(layout.id.as_str()).copied()?;
        if !node.visible || node.opacity <= 0.0 {
            return None;
        }
        let rect = self.device_rect(layout);
        let stroke = node
            .stroke
            .as_ref()
            .map_or(0.0, |stroke| (stroke.width * self.scale) as f32);
        let mut bounds = effects::Bounds::from_rect(rect).expand(stroke + 2.0);
        if generous {
            if layout.kind == NodeKind::Vector && node.stroke.is_some() {
                return Some(effects::Bounds {
                    x0: f32::MIN,
                    y0: f32::MIN,
                    x1: f32::MAX,
                    y1: f32::MAX,
                });
            }
            if matches!(node.fill, Some(ResolvedPaint::Placeholder { .. })) {
                bounds = bounds.expand((40.0 * self.scale) as f32);
            }
        }
        if let Some(text) = layout.text.as_ref() {
            let text_box = effects::Bounds {
                x0: rect.x,
                y0: rect.y,
                x1: rect.x + rect.w.max((text.width * self.scale) as f32),
                y1: rect.y + rect.h.max((text.height * self.scale) as f32),
            };
            let overflow = if generous {
                (text.width * self.scale) as f32
            } else {
                0.0
            };
            bounds =
                bounds.union(text_box.expand((text.height * self.scale) as f32 + 2.0 + overflow));
        }
        for child in &layout.children {
            if let Some(child_bounds) = self.bounds_of(child, generous) {
                bounds = bounds.union(child_bounds);
            }
        }
        for effect in &node.effects {
            match effect {
                ResolvedEffect::LayerBlur { radius } => {
                    bounds = bounds.expand(effects::blur_reach(radius * self.scale) as f32);
                }
                ResolvedEffect::DropShadow {
                    x, y, blur, spread, ..
                } => {
                    let shifted = DeviceRect {
                        x: rect.x + (*x * self.scale) as f32,
                        y: rect.y + (*y * self.scale) as f32,
                        ..rect
                    };
                    let reach = effects::blur_reach(blur * self.scale / 2.0) as f32;
                    let shadow = effects::Bounds::from_rect(shifted)
                        .expand((spread * self.scale).abs() as f32 + reach + 2.0);
                    bounds = bounds.union(shadow);
                }
                ResolvedEffect::InnerShadow { .. } | ResolvedEffect::BackgroundBlur { .. } => {}
            }
        }
        Some(bounds)
    }

    fn draw(&mut self, pixmap: &mut Pixmap, layout: &LayoutBox, clip: Option<&Mask>) -> Result<()> {
        let Some(node) = self.nodes.get(layout.id.as_str()).copied() else {
            return Ok(());
        };
        if !node.visible || node.opacity <= 0.0 {
            return Ok(());
        }
        self.stats.drawn += 1;
        let rect = self.device_rect(layout);
        let radii = clamp_radii(node.radius, self.scale, rect);
        let path = shape_path(layout.kind, rect, radii, 0.0);
        let effect_context = effects::NodeEffectContext {
            kind: layout.kind,
            rect,
            radii,
            scale: self.scale,
            clip,
        };
        for effect in &node.effects {
            if let ResolvedEffect::BackgroundBlur { radius } = effect
                && let Some(path) = path.as_ref()
            {
                effects::draw_background_blur(pixmap, path, *radius, self.scale, clip);
            }
        }
        for effect in &node.effects {
            if let ResolvedEffect::DropShadow {
                x,
                y,
                blur,
                spread,
                color,
            } = effect
            {
                effects::draw_drop_shadow(
                    pixmap,
                    &effect_context,
                    (*x, *y),
                    *blur,
                    *spread,
                    *color,
                    node.opacity as f32,
                )?;
            }
        }
        let layer_effects = node.opacity < 1.0
            || node.effects.iter().any(|effect| {
                matches!(
                    effect,
                    ResolvedEffect::LayerBlur { .. } | ResolvedEffect::InnerShadow { .. }
                )
            });
        if layer_effects {
            let mut layer = new_pixmap(self.size)?;
            self.draw_content(&mut layer, layout, node, clip)?;
            let Some(extent) = self.paint_bounds(layout) else {
                return Ok(());
            };
            for effect in &node.effects {
                match effect {
                    ResolvedEffect::LayerBlur { radius } => {
                        let blur = radius * self.scale;
                        let reach = effects::blur_reach(blur);
                        if let Some(region) =
                            effects::Region::within(extent.expand(reach as f32), self.size, reach)
                        {
                            let mut buffer = effects::crop(&mut layer, region)?;
                            effects::blur_pixmap(&mut buffer, blur);
                            effects::write_back(&mut layer, &mut buffer, region);
                        }
                    }
                    ResolvedEffect::InnerShadow {
                        x,
                        y,
                        blur,
                        spread,
                        color,
                    } => {
                        effects::draw_inner_shadow(
                            &mut layer,
                            &effect_context,
                            (*x, *y),
                            *blur,
                            *spread,
                            *color,
                        )?;
                    }
                    ResolvedEffect::DropShadow { .. } | ResolvedEffect::BackgroundBlur { .. } => {}
                }
            }
            if let Some(region) = effects::Region::within(extent, self.size, 0) {
                let buffer = effects::crop(&mut layer, region)?;
                let paint = PixmapPaint {
                    opacity: node.opacity as f32,
                    ..PixmapPaint::default()
                };
                pixmap.draw_pixmap(
                    region.x,
                    region.y,
                    buffer.as_ref(),
                    &paint,
                    Transform::identity(),
                    clip,
                );
            }
            Ok(())
        } else {
            self.draw_content(pixmap, layout, node, clip)
        }
    }

    fn draw_content(
        &mut self,
        pixmap: &mut Pixmap,
        layout: &LayoutBox,
        node: &ResolvedNode,
        clip: Option<&Mask>,
    ) -> Result<()> {
        let rect = self.device_rect(layout);
        let radii = clamp_radii(node.radius, self.scale, rect);
        let path = shape_path(layout.kind, rect, radii, 0.0);
        let size = self.size;
        let content_clip = || {
            path.as_ref()
                .and_then(|path| intersect_clip(clip, path, size))
        };
        match layout.kind {
            NodeKind::Text => {
                let color = text::text_color(node.fill.as_ref());
                text::draw_text(pixmap, self.fonts, layout, color, self.scale, clip);
                if let (Some(decoration), Some(style)) =
                    (node.text_decoration, node.text_style.as_ref())
                {
                    let metrics = self.fonts.decoration_metrics(style);
                    text::draw_decoration(
                        pixmap, layout, decoration, &metrics, color, self.scale, clip,
                    );
                }
            }
            NodeKind::Line => {
                if let Some(stroke) = node.stroke.as_ref() {
                    self.draw_line(pixmap, rect, stroke, clip);
                }
            }
            NodeKind::Image => {
                let asset = node
                    .src
                    .as_deref()
                    .filter(|src| classify_src(NodeKind::Image, src) == SrcKind::Asset);
                if asset.is_some() {
                    self.stats.clip_masks += 1;
                }
                if let (Some(src), Some(content_clip)) = (asset, asset.and_then(|_| content_clip()))
                {
                    assets::draw_image(
                        pixmap,
                        self.assets,
                        src,
                        rect,
                        node.fit.unwrap_or_default(),
                        Some(&content_clip),
                    )?;
                } else if asset.is_none()
                    && let Some(ResolvedPaint::Placeholder { seed, label, style }) =
                        node.fill.as_ref()
                {
                    placeholder::draw_placeholder(
                        pixmap,
                        self.fonts,
                        rect,
                        radii,
                        seed,
                        label.as_deref(),
                        *style,
                        self.scale,
                        clip,
                    )?;
                } else if asset.is_none()
                    && let Some(ResolvedPaint::Photo { id, fit, .. }) = node.fill.as_ref()
                {
                    self.stats.clip_masks += 1;
                    if let Some(content_clip) = content_clip() {
                        photo::draw_photo(
                            pixmap,
                            self.assets,
                            id,
                            rect,
                            *fit,
                            Some(&content_clip),
                        )?;
                    }
                }
                if let Some(stroke) = node.stroke.as_ref() {
                    paint::stroke_shape(pixmap, layout.kind, rect, radii, stroke, self.scale, clip);
                }
            }
            NodeKind::Icon => {
                let tint = match node.fill.as_ref() {
                    Some(ResolvedPaint::Color(color)) => Some(*color),
                    _ => None,
                };
                if self.fast
                    && let Some(src) = node.src.as_deref()
                    && is_whole(rect)
                    && radii.iter().all(|r| *r == 0.0)
                {
                    assets::draw_icon(pixmap, self.assets, src, rect, tint, clip)?;
                } else {
                    if node.src.is_some() {
                        self.stats.clip_masks += 1;
                    }
                    if let (Some(src), Some(content_clip)) = (
                        node.src.as_deref(),
                        node.src.as_deref().and_then(|_| content_clip()),
                    ) {
                        assets::draw_icon(
                            pixmap,
                            self.assets,
                            src,
                            rect,
                            tint,
                            Some(&content_clip),
                        )?;
                    }
                }
            }
            NodeKind::Vector => {
                self.stats.clip_masks += 1;
                if let Some(content_clip) = content_clip() {
                    assets::draw_vector(pixmap, self.assets, node, rect, Some(&content_clip))?;
                }
            }
            kind => {
                if let Some(path) = path.as_ref() {
                    match node.fill.as_ref() {
                        Some(ResolvedPaint::Image { src, fit }) => {
                            self.stats.clip_masks += 1;
                            if let Some(content_clip) = content_clip() {
                                assets::draw_image(
                                    pixmap,
                                    self.assets,
                                    src,
                                    rect,
                                    *fit,
                                    Some(&content_clip),
                                )?;
                            }
                        }
                        Some(ResolvedPaint::Placeholder { seed, label, style }) => {
                            let radii = if kind == NodeKind::Ellipse {
                                [rect.w.min(rect.h) / 2.0; 4]
                            } else {
                                radii
                            };
                            placeholder::draw_placeholder(
                                pixmap,
                                self.fonts,
                                rect,
                                radii,
                                seed,
                                label.as_deref(),
                                *style,
                                self.scale,
                                clip,
                            )?;
                        }
                        Some(ResolvedPaint::Photo { id, fit, .. }) => {
                            self.stats.clip_masks += 1;
                            if let Some(content_clip) = content_clip() {
                                photo::draw_photo(
                                    pixmap,
                                    self.assets,
                                    id,
                                    rect,
                                    *fit,
                                    Some(&content_clip),
                                )?;
                            }
                        }
                        fill => {
                            if let Some(shader) = fill.and_then(|p| shader_for(p, rect)) {
                                fill_path(pixmap, path, shader, clip);
                            }
                        }
                    }
                }
                if let Some(stroke) = node.stroke.as_ref() {
                    paint::stroke_shape(pixmap, kind, rect, radii, stroke, self.scale, clip);
                }
            }
        }
        if !(node.clip || node.scroll.is_some()) {
            for child in &layout.children {
                self.draw(pixmap, child, clip)?;
            }
            return Ok(());
        }
        self.stats.clip_masks += 1;
        let Some(child_clip) = shape_path(layout.kind, rect, radii, 0.0)
            .and_then(|path| intersect_clip(clip, &path, self.size))
        else {
            return Ok(());
        };
        let reach = effects::Bounds::from_rect(rect).expand(2.0);
        for child in &layout.children {
            if self.fast {
                let outside = self
                    .bounds_of(child, true)
                    .is_none_or(|bounds| disjoint(bounds, reach));
                if outside {
                    self.stats.skipped += 1;
                    continue;
                }
            }
            self.draw(pixmap, child, Some(&child_clip))?;
        }
        Ok(())
    }

    fn draw_line(
        &self,
        pixmap: &mut Pixmap,
        rect: DeviceRect,
        stroke: &protodactyl_model::ResolvedStroke,
        clip: Option<&Mask>,
    ) {
        let mut pb = tiny_skia::PathBuilder::new();
        if rect.w >= rect.h {
            let y = rect.y + rect.h / 2.0;
            pb.move_to(rect.x, y);
            pb.line_to(rect.x + rect.w, y);
        } else {
            let x = rect.x + rect.w / 2.0;
            pb.move_to(x, rect.y);
            pb.line_to(x, rect.y + rect.h);
        }
        if let Some(path) = pb.finish() {
            let width = (stroke.width * self.scale) as f32;
            if width > 0.0 {
                paint::stroke_path(pixmap, &path, stroke, width, self.scale, clip);
            }
        }
    }
}

const MAX_CANVAS_SIDE: f64 = 16384.0;
const MAX_CANVAS_PIXELS: f64 = 100_000_000.0;

const HIGHLIGHT: Color = Color {
    r: 0x4C,
    g: 0x8D,
    b: 0xFF,
    a: 0xFF,
};

pub(crate) fn check_highlight(layout: &LayoutTree, opts: &RenderOptions) -> Result<()> {
    if let Some(id) = opts.highlight.as_deref()
        && layout.find(id).is_none()
    {
        return Err(ProtodactylError::new(
            ErrorCode::NodeNotFound,
            format!("no node {id} on this screen"),
        ));
    }
    Ok(())
}

pub(crate) fn check_scale(scale: f64) -> Result<()> {
    if !scale.is_finite() || scale <= 0.0 {
        return Err(ProtodactylError::new(
            ErrorCode::InvalidValue,
            format!("scale must be a positive number, got {scale}"),
        ));
    }
    Ok(())
}

fn paint_screen(
    screen: &ResolvedScreen,
    layout: &LayoutTree,
    fonts: &mut FontSet,
    assets: &dyn Assets,
    opts: &RenderOptions,
    fast: bool,
) -> Result<(Pixmap, PaintStats)> {
    let width = (layout.width * opts.scale).round();
    let height = (layout.height * opts.scale).round();
    if width.is_nan() || height.is_nan() || width < 1.0 || height < 1.0 {
        return Err(ProtodactylError::new(
            ErrorCode::InvalidValue,
            format!(
                "scale {} gives an empty {}×{} canvas",
                opts.scale, width, height
            ),
        ));
    }
    if width > MAX_CANVAS_SIDE || height > MAX_CANVAS_SIDE || width * height > MAX_CANVAS_PIXELS {
        return Err(ProtodactylError::new(
            ErrorCode::InvalidValue,
            format!("canvas {width}×{height} is too large (max 16384 px per side)"),
        ));
    }
    let (width, height) = (width as u32, height as u32);
    let mut pixmap = new_pixmap((width, height))?;
    if let Some(background) = opts.background {
        pixmap.fill(paint::skia_color(background));
    }
    if let Some(under) = opts
        .under
        .as_ref()
        .filter(|under| (under.width, under.height) == (pixmap.width(), pixmap.height()))
    {
        for (pixel, color) in pixmap
            .pixels_mut()
            .iter_mut()
            .zip(under.rgba.as_chunks::<4>().0)
        {
            *pixel =
                tiny_skia::ColorU8::from_rgba(color[0], color[1], color[2], color[3]).premultiply();
        }
    }
    let mut nodes = BTreeMap::new();
    collect(&screen.root, &mut nodes);
    let mut painter = Painter {
        fonts,
        assets,
        nodes,
        scale: opts.scale,
        size: (width, height),
        fast,
        stats: PaintStats::default(),
    };
    painter.draw(&mut pixmap, &layout.root, None)?;
    Ok((pixmap, painter.stats))
}

fn draw_highlight(
    pixmap: &mut Pixmap,
    screen: &ResolvedScreen,
    layout: &LayoutTree,
    id: &str,
    scale: f64,
    origin: u32,
) {
    let Some(target) = layout.find(id) else {
        return;
    };
    let mut nodes = BTreeMap::new();
    collect(&screen.root, &mut nodes);
    let radius = nodes.get(id).map_or([0.0; 4], |node| node.radius);
    let rect = DeviceRect {
        x: origin as f32 + (target.x * scale) as f32,
        y: origin as f32 + (target.y * scale) as f32,
        w: (target.w * scale) as f32,
        h: (target.h * scale) as f32,
    };
    let radii = clamp_radii(radius, scale, rect);
    let stroke = ResolvedStroke {
        color: HIGHLIGHT,
        width: 2.0,
        align: StrokeAlign::Inside,
        dash: Vec::new(),
    };
    paint::stroke_shape(pixmap, target.kind, rect, radii, &stroke, scale, None);
}

pub fn render_image(
    screen: &ResolvedScreen,
    layout: &LayoutTree,
    fonts: &mut FontSet,
    assets: &dyn Assets,
    opts: &RenderOptions,
) -> Result<Image> {
    render_image_with(screen, layout, fonts, assets, opts, true).map(|(image, _)| image)
}

#[doc(hidden)]
pub fn render_image_probe(
    screen: &ResolvedScreen,
    layout: &LayoutTree,
    fonts: &mut FontSet,
    assets: &dyn Assets,
    opts: &RenderOptions,
    fast: bool,
) -> Result<(Image, PaintStats)> {
    render_image_with(screen, layout, fonts, assets, opts, fast)
}

fn render_image_with(
    screen: &ResolvedScreen,
    layout: &LayoutTree,
    fonts: &mut FontSet,
    assets: &dyn Assets,
    opts: &RenderOptions,
    fast: bool,
) -> Result<(Image, PaintStats)> {
    check_scale(opts.scale)?;
    check_highlight(layout, opts)?;
    let _scope = photo::render_scope();
    let (inner, stats) = paint_screen(screen, layout, fonts, assets, opts, fast)?;
    let (mut pixmap, origin) = if opts.frame {
        frame::compose(
            &inner,
            screen,
            fonts,
            opts.scale,
            opts.system_ui,
            opts.background,
        )?
    } else {
        (inner, 0)
    };
    if let Some(id) = opts.highlight.as_deref() {
        draw_highlight(&mut pixmap, screen, layout, id, opts.scale, origin);
    }
    let (width, height) = (pixmap.width(), pixmap.height());
    let mut rgba = Vec::with_capacity(pixmap.pixels().len() * 4);
    for pixel in pixmap.pixels() {
        let straight = pixel.demultiply();
        rgba.extend_from_slice(&[
            straight.red(),
            straight.green(),
            straight.blue(),
            straight.alpha(),
        ]);
    }
    Ok((
        Image {
            width,
            height,
            rgba,
        },
        stats,
    ))
}

pub fn encode_png(image: &Image) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, image.width, image.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        encoder.set_filter(png::FilterType::Sub);
        let Ok(mut writer) = encoder.write_header() else {
            return Vec::new();
        };
        if writer.write_image_data(&image.rgba).is_err() {
            return Vec::new();
        }
    }
    out
}

pub fn decode_png(bytes: &[u8]) -> Result<Image> {
    let invalid = |message: String| ProtodactylError::new(ErrorCode::InvalidValue, message);
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder
        .read_info()
        .map_err(|e| invalid(format!("cannot read PNG: {e}")))?;
    let mut buffer = vec![0; reader.output_buffer_size()];
    let info = reader
        .next_frame(&mut buffer)
        .map_err(|e| invalid(format!("cannot decode PNG: {e}")))?;
    let data = &buffer[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => data.to_vec(),
        png::ColorType::Rgb => data
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::Grayscale => data.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::GrayscaleAlpha => data
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Indexed => return Err(invalid("indexed PNG was not expanded".to_string())),
    };
    Ok(Image {
        width: info.width,
        height: info.height,
        rgba,
    })
}

fn screen_warnings(
    fonts: &mut FontSet,
    resolved: &ResolvedScreen,
    layout: &LayoutTree,
) -> Vec<String> {
    let mut warnings = fonts.take_warnings();
    warnings.extend(layout_warnings(resolved, layout));
    warnings.extend(photo::photo_warning_strings(resolved));
    warnings
}

pub fn render_screen(
    project: &Project,
    sref: &ScreenRef,
    mode: Option<&str>,
    device: Option<&str>,
    assets: &dyn Assets,
    opts: &RenderOptions,
) -> Result<Rendered> {
    let resolved = resolve_screen_with(
        project,
        sref,
        mode,
        device,
        &ResolveOptions {
            insets: opts.insets,
        },
    )?;
    let mut fonts = FontSet::from_project(&project.manifest, assets)?;
    let layout = layout_screen(&resolved, &mut fonts)?;
    let image = render_image(&resolved, &layout, &mut fonts, assets, opts)?;
    let warnings = screen_warnings(&mut fonts, &resolved, &layout);
    Ok(Rendered {
        image,
        layout,
        resolved,
        warnings,
    })
}
