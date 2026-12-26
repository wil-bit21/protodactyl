use std::collections::BTreeMap;
use std::fmt::Write;

use protodactyl_layout::{LayoutBox, LayoutTree};
use protodactyl_model::{
    Assets, Color, ErrorCode, ImageFit, NodeKind, PlaceholderStyle, ProtodactylError,
    ResolvedEffect, ResolvedNode, ResolvedPaint, ResolvedScreen, ResolvedStroke, Result, SrcKind,
    StrokeAlign, TextDecoration, classify_src,
};
use protodactyl_text::{FontSet, PathOp};
use tiny_skia::PathSegment;

use crate::paint::{self, DeviceRect};
use crate::placeholder;
use crate::{assets, check_highlight, collect, text};

fn num(value: f64) -> String {
    let rounded = (value * 1000.0).round() / 1000.0;
    let mut out = format!("{rounded:.3}");
    while out.ends_with('0') {
        out.pop();
    }
    if out.ends_with('.') {
        out.pop();
    }
    if out == "-0" {
        out = "0".to_string();
    }
    out
}

fn numf(value: f32) -> String {
    num(f64::from(value))
}

fn hex(color: Color) -> String {
    format!("#{:02X}{:02X}{:02X}", color.r, color.g, color.b)
}

fn opacity_attr(name: &str, alpha: f64) -> String {
    if alpha >= 1.0 {
        String::new()
    } else {
        format!(" {name}=\"{}\"", num(alpha))
    }
}

fn color_attrs(prefix: &str, color: Color, factor: f64) -> String {
    let mut out = format!("{prefix}=\"{}\"", hex(color));
    out.push_str(&opacity_attr(
        &format!("{prefix}-opacity"),
        f64::from(color.a) / 255.0 * factor,
    ));
    out
}

fn path_data(path: &tiny_skia::Path) -> String {
    let mut out = String::new();
    for segment in path.segments() {
        if !out.is_empty() {
            out.push(' ');
        }
        match segment {
            PathSegment::MoveTo(p) => {
                let _ = write!(out, "M{} {}", numf(p.x), numf(p.y));
            }
            PathSegment::LineTo(p) => {
                let _ = write!(out, "L{} {}", numf(p.x), numf(p.y));
            }
            PathSegment::QuadTo(a, b) => {
                let _ = write!(
                    out,
                    "Q{} {} {} {}",
                    numf(a.x),
                    numf(a.y),
                    numf(b.x),
                    numf(b.y)
                );
            }
            PathSegment::CubicTo(a, b, c) => {
                let _ = write!(
                    out,
                    "C{} {} {} {} {} {}",
                    numf(a.x),
                    numf(a.y),
                    numf(b.x),
                    numf(b.y),
                    numf(c.x),
                    numf(c.y)
                );
            }
            PathSegment::Close => out.push('Z'),
        }
    }
    out
}

fn ops_data(ops: &[PathOp], dx: f64, dy: f64, out: &mut String) {
    for op in ops {
        if !out.is_empty() {
            out.push(' ');
        }
        match *op {
            PathOp::MoveTo(x, y) => {
                let _ = write!(out, "M{} {}", num(x + dx), num(y + dy));
            }
            PathOp::LineTo(x, y) => {
                let _ = write!(out, "L{} {}", num(x + dx), num(y + dy));
            }
            PathOp::QuadTo(a, b, c, d) => {
                let _ = write!(
                    out,
                    "Q{} {} {} {}",
                    num(a + dx),
                    num(b + dy),
                    num(c + dx),
                    num(d + dy)
                );
            }
            PathOp::CubicTo(a, b, c, d, e, f) => {
                let _ = write!(
                    out,
                    "C{} {} {} {} {} {}",
                    num(a + dx),
                    num(b + dy),
                    num(c + dx),
                    num(d + dy),
                    num(e + dx),
                    num(f + dy)
                );
            }
            PathOp::Close => out.push('Z'),
        }
    }
}

fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        out.push(char::from(TABLE[(n >> 18) as usize & 63]));
        out.push(char::from(TABLE[(n >> 12) as usize & 63]));
        out.push(if chunk.len() > 1 {
            char::from(TABLE[(n >> 6) as usize & 63])
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            char::from(TABLE[n as usize & 63])
        } else {
            '='
        });
    }
    out
}

fn parse_error(message: String) -> ProtodactylError {
    ProtodactylError::new(ErrorCode::ParseError, message)
}

struct Svg<'a> {
    fonts: &'a mut FontSet,
    assets: &'a dyn Assets,
    nodes: BTreeMap<&'a str, &'a ResolvedNode>,
    defs: String,
    body: String,
    next: u32,
    icons: u32,
    scale: f64,
}

fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn rect_of(layout: &LayoutBox) -> DeviceRect {
    DeviceRect {
        x: layout.x as f32,
        y: layout.y as f32,
        w: layout.w as f32,
        h: layout.h as f32,
    }
}

fn shape(
    kind: NodeKind,
    rect: DeviceRect,
    radii: [f32; 4],
    grow: f32,
    attrs: &str,
) -> Option<String> {
    let uniform = kind != NodeKind::Ellipse && radii.iter().all(|r| *r == radii[0]);
    if !uniform {
        let path = paint::shape_path(kind, rect, radii, grow)?;
        return Some(format!("<path d=\"{}\"{attrs}/>", path_data(&path)));
    }
    let (w, h) = (rect.w + grow * 2.0, rect.h + grow * 2.0);
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let radius = if radii[0] > 0.0 {
        (radii[0] + grow).max(0.0)
    } else {
        0.0
    };
    let rx = if radius > 0.0 {
        format!(" rx=\"{}\"", numf(radius))
    } else {
        String::new()
    };
    Some(format!(
        "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"{rx}{attrs}/>",
        numf(rect.x - grow),
        numf(rect.y - grow),
        numf(w),
        numf(h)
    ))
}

fn stroke_attrs(stroke: &ResolvedStroke, width: f64) -> String {
    let mut out = format!(
        " fill=\"none\" {}",
        color_attrs("stroke", stroke.color, 1.0)
    );
    let _ = write!(out, " stroke-width=\"{}\"", num(width));
    let dash: Vec<String> = stroke.dash.iter().map(|d| num(*d)).collect();
    if !dash.is_empty() && stroke.dash.iter().sum::<f64>() > 0.0 {
        let _ = write!(out, " stroke-dasharray=\"{}\"", dash.join(" "));
    }
    out
}

impl<'a> Svg<'a> {
    fn id(&mut self, prefix: &str) -> String {
        self.next += 1;
        format!("{prefix}{}", self.next)
    }

    fn clip_def(&mut self, markup: &str) -> String {
        let id = self.id("c");
        let _ = write!(self.defs, "<clipPath id=\"{id}\">{markup}</clipPath>");
        id
    }

    fn paint_attrs(&mut self, paint: &ResolvedPaint, rect: DeviceRect) -> Option<String> {
        match paint {
            ResolvedPaint::Color(color) => Some(color_attrs("fill", *color, 1.0)),
            ResolvedPaint::Linear { angle, stops } => {
                if stops.len() == 1 {
                    return Some(color_attrs("fill", stops[0].1, 1.0));
                }
                if stops.is_empty() {
                    return None;
                }
                let theta = angle.to_radians();
                let (dx, dy) = (theta.sin(), -theta.cos());
                let (w, h) = (f64::from(rect.w), f64::from(rect.h));
                let half = ((w * dx).abs() + (h * dy).abs()) / 2.0;
                let (cx, cy) = (f64::from(rect.x) + w / 2.0, f64::from(rect.y) + h / 2.0);
                let id = self.id("g");
                let _ = write!(
                    self.defs,
                    "<linearGradient id=\"{id}\" gradientUnits=\"userSpaceOnUse\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\">{}</linearGradient>",
                    num(cx - dx * half),
                    num(cy - dy * half),
                    num(cx + dx * half),
                    num(cy + dy * half),
                    stop_markup(stops)
                );
                Some(format!("fill=\"url(#{id})\""))
            }
            ResolvedPaint::Radial { stops } => {
                if stops.len() == 1 {
                    return Some(color_attrs("fill", stops[0].1, 1.0));
                }
                if stops.is_empty() || rect.w <= 0.0 || rect.h <= 0.0 {
                    return None;
                }
                let id = self.id("g");
                let _ = write!(
                    self.defs,
                    "<radialGradient id=\"{id}\" gradientUnits=\"userSpaceOnUse\" cx=\"0.5\" cy=\"0.5\" r=\"0.5\" gradientTransform=\"matrix({} 0 0 {} {} {})\">{}</radialGradient>",
                    numf(rect.w),
                    numf(rect.h),
                    numf(rect.x),
                    numf(rect.y),
                    stop_markup(stops)
                );
                Some(format!("fill=\"url(#{id})\""))
            }
            ResolvedPaint::Image { .. }
            | ResolvedPaint::Placeholder { .. }
            | ResolvedPaint::Photo { .. } => None,
        }
    }

    fn image_markup(
        &mut self,
        src: &str,
        rect: DeviceRect,
        fit: ImageFit,
        clip: Option<&str>,
    ) -> Result<String> {
        if classify_src(NodeKind::Image, src) == SrcKind::Photo {
            return Ok(String::new());
        }
        let (key, bytes) = assets::read_asset(self.assets, src)?;
        let mime = match image::guess_format(&bytes) {
            Ok(image::ImageFormat::Png) => "image/png",
            Ok(image::ImageFormat::Jpeg) => "image/jpeg",
            Ok(image::ImageFormat::WebP) => "image/webp",
            _ => return Err(parse_error(format!("{key}: unsupported image format"))),
        };
        let aspect = match fit {
            ImageFit::Cover => "xMidYMid slice",
            ImageFit::Contain => "xMidYMid meet",
            ImageFit::Fill => "none",
        };
        let clip = clip.map_or(String::new(), |id| format!(" clip-path=\"url(#{id})\""));
        Ok(format!(
            "<image x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" preserveAspectRatio=\"{aspect}\"{clip} href=\"data:{mime};base64,{}\"/>",
            numf(rect.x),
            numf(rect.y),
            numf(rect.w),
            numf(rect.h),
            base64(&bytes)
        ))
    }

    fn photo_markup(
        &mut self,
        id: &str,
        rect: DeviceRect,
        fit: ImageFit,
        clip: Option<&str>,
    ) -> Result<String> {
        let key = protodactyl_model::photo_key(id);
        let bytes = self.assets.read(&key).ok_or_else(|| {
            ProtodactylError::new(ErrorCode::Io, format!("cannot read {key}")).with_hint(format!(
                "the editor fetches bundled photos from /api/files/{key}"
            ))
        })?;
        let aspect = match fit {
            ImageFit::Cover => "xMidYMid slice",
            ImageFit::Contain => "xMidYMid meet",
            ImageFit::Fill => "none",
        };
        let clip = clip.map_or(String::new(), |id| format!(" clip-path=\"url(#{id})\""));
        Ok(format!(
            "<image x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" preserveAspectRatio=\"{aspect}\"{clip} href=\"data:image/webp;base64,{}\"/>",
            numf(rect.x),
            numf(rect.y),
            numf(rect.w),
            numf(rect.h),
            base64(&bytes)
        ))
    }

    fn icon_markup(
        &mut self,
        src: &str,
        rect: DeviceRect,
        tint: Option<Color>,
        clip: Option<&str>,
    ) -> Result<String> {
        if protodactyl_model::classify_src(protodactyl_model::NodeKind::Icon, src)
            == protodactyl_model::SrcKind::Icon
        {
            return bundled_icon_markup(src, rect, tint);
        }
        let (key, bytes) = assets::read_asset(self.assets, src)?;
        let tree = resvg::usvg::Tree::from_data(&bytes, &assets::safe_svg_options())
            .map_err(|error| parse_error(format!("{key}: {error}")))?;
        self.icons += 1;
        let written = tree.to_string(&resvg::usvg::WriteOptions {
            id_prefix: Some(format!("icon{}-", self.icons)),
            coordinates_precision: 3,
            transforms_precision: 3,
            ..resvg::usvg::WriteOptions::default()
        });
        let start = written
            .find("<svg")
            .ok_or_else(|| parse_error(format!("{key}: missing svg element")))?;
        let inner = &written[start..];
        let filter = match tint {
            Some(color) => {
                let id = self.id("f");
                let _ = write!(
                    self.defs,
                    "<filter id=\"{id}\"><feFlood flood-color=\"{}\"{}/><feComposite in2=\"SourceAlpha\" operator=\"in\"/></filter>",
                    hex(color),
                    opacity_attr("flood-opacity", f64::from(color.a) / 255.0)
                );
                format!(" filter=\"url(#{id})\"")
            }
            None => String::new(),
        };
        let open = clip.map_or(String::new(), |id| format!("<g clip-path=\"url(#{id})\">"));
        let close = if clip.is_some() { "</g>" } else { "" };
        Ok(format!(
            "{open}<svg x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {} {}\"{filter}>{inner}</svg>{close}",
            numf(rect.x),
            numf(rect.y),
            numf(rect.w),
            numf(rect.h),
            num(f64::from(tree.size().width())),
            num(f64::from(tree.size().height()))
        ))
    }

    fn effect_filter(&mut self, effects: &[ResolvedEffect]) -> Option<String> {
        let mut steps = String::new();
        let mut current = "SourceGraphic".to_string();
        let mut count = 0u32;
        for effect in effects {
            match effect {
                ResolvedEffect::LayerBlur { radius } => {
                    count += 1;
                    let result = format!("r{count}");
                    let _ = write!(
                        steps,
                        "<feGaussianBlur in=\"{current}\" stdDeviation=\"{}\" result=\"{result}\"/>",
                        num(*radius)
                    );
                    current = result;
                }
                ResolvedEffect::InnerShadow {
                    x,
                    y,
                    blur,
                    spread,
                    color,
                } => {
                    count += 1;
                    let n = count;
                    let _ = write!(
                        steps,
                        "<feOffset in=\"SourceAlpha\" dx=\"{}\" dy=\"{}\" result=\"o{n}\"/>",
                        num(*x),
                        num(*y)
                    );
                    let mut shifted = format!("o{n}");
                    if *spread != 0.0 {
                        let operator = if *spread > 0.0 { "erode" } else { "dilate" };
                        let _ = write!(
                            steps,
                            "<feMorphology in=\"{shifted}\" operator=\"{operator}\" radius=\"{}\" result=\"m{n}\"/>",
                            num(spread.abs())
                        );
                        shifted = format!("m{n}");
                    }
                    let _ = write!(
                        steps,
                        "<feGaussianBlur in=\"{shifted}\" stdDeviation=\"{}\" result=\"b{n}\"/>",
                        num(*blur / 2.0)
                    );
                    let _ = write!(
                        steps,
                        "<feFlood flood-color=\"{}\"{} result=\"l{n}\"/>",
                        hex(*color),
                        opacity_attr("flood-opacity", f64::from(color.a) / 255.0)
                    );
                    let _ = write!(
                        steps,
                        "<feComposite in=\"l{n}\" in2=\"b{n}\" operator=\"out\" result=\"d{n}\"/>"
                    );
                    let _ = write!(
                        steps,
                        "<feComposite in=\"d{n}\" in2=\"SourceAlpha\" operator=\"in\" result=\"e{n}\"/>"
                    );
                    let _ = write!(
                        steps,
                        "<feMerge result=\"s{n}\"><feMergeNode in=\"{current}\"/><feMergeNode in=\"e{n}\"/></feMerge>"
                    );
                    current = format!("s{n}");
                }
                ResolvedEffect::BackgroundBlur { radius } => {
                    count += 1;
                    let n = count;
                    let _ = write!(
                        steps,
                        "<feGaussianBlur in=\"BackgroundImage\" stdDeviation=\"{}\" result=\"k{n}\"/>",
                        num(*radius)
                    );
                    let _ = write!(
                        steps,
                        "<feComposite in=\"k{n}\" in2=\"SourceAlpha\" operator=\"in\" result=\"q{n}\"/>"
                    );
                    let _ = write!(
                        steps,
                        "<feMerge result=\"u{n}\"><feMergeNode in=\"q{n}\"/><feMergeNode in=\"{current}\"/></feMerge>"
                    );
                    current = format!("u{n}");
                }
                ResolvedEffect::DropShadow { .. } => {}
            }
        }
        if steps.is_empty() {
            return None;
        }
        let id = self.id("f");
        let _ = write!(
            self.defs,
            "<filter id=\"{id}\" x=\"-50%\" y=\"-50%\" width=\"200%\" height=\"200%\">{steps}</filter>"
        );
        Some(id)
    }

    fn shadows(&mut self, layout: &LayoutBox, node: &ResolvedNode, radii: [f32; 4]) {
        for effect in &node.effects {
            let ResolvedEffect::DropShadow {
                x,
                y,
                blur,
                spread,
                color,
            } = effect
            else {
                continue;
            };
            let base = rect_of(layout);
            let rect = DeviceRect {
                x: base.x + *x as f32,
                y: base.y + *y as f32,
                ..base
            };
            let mut attrs = format!(" {}", color_attrs("fill", *color, node.opacity));
            if *blur > 0.0 {
                let id = self.id("f");
                let _ = write!(
                    self.defs,
                    "<filter id=\"{id}\" x=\"-50%\" y=\"-50%\" width=\"200%\" height=\"200%\"><feGaussianBlur stdDeviation=\"{}\"/></filter>",
                    num(*blur / 2.0)
                );
                let _ = write!(attrs, " filter=\"url(#{id})\"");
            }
            if let Some(markup) = shape(layout.kind, rect, radii, *spread as f32, &attrs) {
                self.body.push_str(&markup);
            }
        }
    }

    fn node(&mut self, layout: &LayoutBox) -> Result<()> {
        let Some(node) = self.nodes.get(layout.id.as_str()).copied() else {
            return Ok(());
        };
        if !node.visible || node.opacity <= 0.0 {
            return Ok(());
        }
        let rect = rect_of(layout);
        let radii = paint::clamp_radii(node.radius, 1.0, rect);
        self.shadows(layout, node, radii);
        let filter = self.effect_filter(&node.effects);
        let grouped = node.opacity < 1.0 || filter.is_some();
        if grouped {
            let mut open = String::from("<g");
            open.push_str(&opacity_attr("opacity", node.opacity));
            if let Some(id) = &filter {
                let _ = write!(open, " filter=\"url(#{id})\"");
            }
            open.push('>');
            self.body.push_str(&open);
        }
        self.content(layout, node, rect, radii)?;
        if grouped {
            self.body.push_str("</g>");
        }
        Ok(())
    }

    fn stroke_markup(
        &self,
        kind: NodeKind,
        rect: DeviceRect,
        radii: [f32; 4],
        stroke: &ResolvedStroke,
    ) -> Option<String> {
        let width = stroke.width as f32;
        if width <= 0.0 {
            return None;
        }
        let grow = match stroke.align {
            StrokeAlign::Inside => -width / 2.0,
            StrokeAlign::Center => 0.0,
            StrokeAlign::Outside => width / 2.0,
        };
        shape(
            kind,
            rect,
            radii,
            grow,
            &stroke_attrs(stroke, f64::from(width)),
        )
    }

    fn content(
        &mut self,
        layout: &LayoutBox,
        node: &ResolvedNode,
        rect: DeviceRect,
        radii: [f32; 4],
    ) -> Result<()> {
        let kind = layout.kind;
        let own_clip = shape(kind, rect, radii, 0.0, "");
        match kind {
            NodeKind::Text => self.text(layout, node),
            NodeKind::Line => {
                if let Some(stroke) = node.stroke.as_ref() {
                    self.line(rect, stroke);
                }
            }
            NodeKind::Image => {
                let asset = node
                    .src
                    .as_deref()
                    .filter(|src| classify_src(NodeKind::Image, src) == SrcKind::Asset);
                if let (Some(src), Some(shape_markup)) = (asset, own_clip.as_deref()) {
                    let clip = self.clip_def(shape_markup);
                    let markup =
                        self.image_markup(src, rect, node.fit.unwrap_or_default(), Some(&clip))?;
                    self.body.push_str(&markup);
                } else if asset.is_none()
                    && let Some(ResolvedPaint::Placeholder { seed, label, style }) =
                        node.fill.as_ref()
                {
                    self.placeholder(kind, rect, radii, seed, label.as_deref(), *style);
                } else if asset.is_none()
                    && let Some(ResolvedPaint::Photo { id, fit, .. }) = node.fill.as_ref()
                    && let Some(shape_markup) = own_clip.as_deref()
                {
                    let clip = self.clip_def(shape_markup);
                    let markup = self.photo_markup(id, rect, *fit, Some(&clip))?;
                    self.body.push_str(&markup);
                }
                if let Some(stroke) = node.stroke.as_ref()
                    && let Some(markup) = self.stroke_markup(kind, rect, radii, stroke)
                {
                    self.body.push_str(&markup);
                }
            }
            NodeKind::Icon => {
                if let (Some(src), Some(shape_markup)) = (node.src.as_deref(), own_clip.as_deref())
                {
                    let clip = self.clip_def(shape_markup);
                    let tint = match node.fill.as_ref() {
                        Some(ResolvedPaint::Color(color)) => Some(*color),
                        _ => None,
                    };
                    let markup = self.icon_markup(src, rect, tint, Some(&clip))?;
                    self.body.push_str(&markup);
                }
            }
            NodeKind::Vector => self.vector(node, rect)?,
            _ => {
                match node.fill.as_ref() {
                    Some(ResolvedPaint::Image { src, fit }) => {
                        if let Some(shape_markup) = own_clip.as_deref() {
                            let clip = self.clip_def(shape_markup);
                            let markup = self.image_markup(src, rect, *fit, Some(&clip))?;
                            self.body.push_str(&markup);
                        }
                    }
                    Some(ResolvedPaint::Placeholder { seed, label, style }) => {
                        self.placeholder(kind, rect, radii, seed, label.as_deref(), *style);
                    }
                    Some(ResolvedPaint::Photo { id, fit, .. }) => {
                        if let Some(shape_markup) = own_clip.as_deref() {
                            let clip = self.clip_def(shape_markup);
                            let markup = self.photo_markup(id, rect, *fit, Some(&clip))?;
                            self.body.push_str(&markup);
                        }
                    }
                    Some(fill) => {
                        if let Some(attrs) = self.paint_attrs(fill, rect)
                            && let Some(markup) =
                                shape(kind, rect, radii, 0.0, &format!(" {attrs}"))
                        {
                            self.body.push_str(&markup);
                        }
                    }
                    None => {}
                }
                if let Some(stroke) = node.stroke.as_ref()
                    && let Some(markup) = self.stroke_markup(kind, rect, radii, stroke)
                {
                    self.body.push_str(&markup);
                }
            }
        }
        if !(node.clip || node.scroll.is_some()) {
            for child in &layout.children {
                self.node(child)?;
            }
            return Ok(());
        }
        let Some(shape_markup) = own_clip else {
            return Ok(());
        };
        let clip = self.clip_def(&shape_markup);
        let _ = write!(self.body, "<g clip-path=\"url(#{clip})\">");
        for child in &layout.children {
            self.node(child)?;
        }
        self.body.push_str("</g>");
        Ok(())
    }

    fn placeholder(
        &mut self,
        kind: NodeKind,
        rect: DeviceRect,
        radii: [f32; 4],
        seed: &str,
        label: Option<&str>,
        style: PlaceholderStyle,
    ) {
        let geometry = placeholder::geometry(placeholder::seed_hash(seed));
        let palette = placeholder::PALETTES[geometry.palette];
        let stops = |colors: [(f64, Color, f64); 2]| {
            colors
                .iter()
                .map(|(at, color, alpha)| {
                    format!(
                        "<stop offset=\"{}\" stop-color=\"{}\"{}/>",
                        num(*at),
                        hex(*color),
                        opacity_attr("stop-opacity", *alpha)
                    )
                })
                .collect::<String>()
        };
        let radial = |this: &mut Self, center: (f64, f64), radius: f64, stops: String| {
            let id = this.id("g");
            let _ = write!(
                this.defs,
                "<radialGradient id=\"{id}\" gradientUnits=\"userSpaceOnUse\" cx=\"{}\" cy=\"{}\" r=\"{}\">{stops}</radialGradient>",
                num(center.0),
                num(center.1),
                num(radius)
            );
            id
        };
        let fill = |this: &mut Self, id: &str| {
            if let Some(markup) = shape(kind, rect, radii, 0.0, &format!(" fill=\"url(#{id})\"")) {
                this.body.push_str(&markup);
            }
        };
        let black = Color {
            r: 0,
            g: 0,
            b: 0,
            a: 0xFF,
        };
        let alpha = |value: u8| f64::from(value) / 255.0;
        let laid = match style {
            PlaceholderStyle::Photo => {
                let layers = placeholder::photo_layers(rect, &geometry);
                let id = self.id("g");
                let _ = write!(
                    self.defs,
                    "<linearGradient id=\"{id}\" gradientUnits=\"userSpaceOnUse\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\">{}</linearGradient>",
                    num(layers.line.0.0),
                    num(layers.line.0.1),
                    num(layers.line.1.0),
                    num(layers.line.1.1),
                    stops([(0.0, palette.from, 1.0), (1.0, palette.to, 1.0)])
                );
                fill(self, &id);
                for (center, radius) in layers.blobs {
                    let id = radial(
                        self,
                        center,
                        radius,
                        stops([
                            (0.0, palette.highlight, alpha(placeholder::BLOB_ALPHA)),
                            (1.0, palette.highlight, 0.0),
                        ]),
                    );
                    fill(self, &id);
                }
                let id = radial(
                    self,
                    layers.vignette.0,
                    layers.vignette.1,
                    stops([
                        (0.0, black, 0.0),
                        (1.0, black, alpha(placeholder::VIGNETTE_EDGE)),
                    ]),
                );
                fill(self, &id);
                label.and_then(|label| placeholder::label_layout(self.fonts, rect, label, 1.0))
            }
            PlaceholderStyle::Avatar => {
                let (center, radius) = placeholder::avatar_layer(rect);
                let id = radial(
                    self,
                    center,
                    radius,
                    stops([(0.0, palette.to, 1.0), (1.0, palette.from, 1.0)]),
                );
                fill(self, &id);
                label.and_then(|label| placeholder::initials_layout(self.fonts, rect, label, 1.0))
            }
        };
        let Some(laid) = laid else {
            return;
        };
        if let Some(pill) = laid.pill {
            let radius = pill.w.min(pill.h) / 2.0;
            let attrs = color_attrs("fill", placeholder::pill_color(), 1.0);
            if let Some(markup) = shape(
                NodeKind::Frame,
                pill,
                [radius; 4],
                0.0,
                &format!(" {attrs}"),
            ) {
                self.body.push_str(&markup);
            }
        }
        let _ = write!(
            self.body,
            "<text x=\"{}\" y=\"{}\" text-anchor=\"middle\" font-family=\"Inter\" font-weight=\"600\" font-size=\"{}\" {}>{}</text>",
            num(laid.center_x),
            num(laid.baseline),
            num(laid.size),
            color_attrs("fill", placeholder::label_color(), 1.0),
            xml_escape(&laid.text)
        );
    }

    fn line(&mut self, rect: DeviceRect, stroke: &ResolvedStroke) {
        if stroke.width <= 0.0 {
            return;
        }
        let d = if rect.w >= rect.h {
            let y = rect.y + rect.h / 2.0;
            format!(
                "M{} {} L{} {}",
                numf(rect.x),
                numf(y),
                numf(rect.x + rect.w),
                numf(y)
            )
        } else {
            let x = rect.x + rect.w / 2.0;
            format!(
                "M{} {} L{} {}",
                numf(x),
                numf(rect.y),
                numf(x),
                numf(rect.y + rect.h)
            )
        };
        let _ = write!(
            self.body,
            "<path d=\"{d}\"{}/>",
            stroke_attrs(stroke, stroke.width)
        );
    }

    fn text(&mut self, layout: &LayoutBox, node: &ResolvedNode) {
        let Some(shaped) = layout.text.as_ref() else {
            return;
        };
        let mut d = String::new();
        for line in &shaped.lines {
            for glyph in &line.glyphs {
                if let Some(ops) = self.fonts.glyph_outline(glyph) {
                    ops_data(&ops, layout.x + glyph.x, layout.y + line.baseline, &mut d);
                }
            }
        }
        let color = text::text_color(node.fill.as_ref());
        if !d.is_empty() {
            let _ = write!(
                self.body,
                "<path d=\"{d}\" {}/>",
                color_attrs("fill", color, 1.0)
            );
        }
        if let (Some(decoration), Some(style)) = (node.text_decoration, node.text_style.as_ref()) {
            let metrics = self.fonts.decoration_metrics(style);
            let thickness = metrics.underline_thickness.max(1.0 / self.scale);
            for line in &shaped.lines {
                if line.ink_right <= line.ink_left {
                    continue;
                }
                let baseline = layout.y + line.baseline;
                let y = match decoration {
                    TextDecoration::Underline => {
                        baseline + metrics.underline_offset + thickness / 2.0
                    }
                    TextDecoration::LineThrough => baseline - metrics.strike_offset,
                };
                let _ = write!(
                    self.body,
                    "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"{}\" stroke-width=\"{}\"{}/>",
                    num(layout.x + line.ink_left),
                    num(y),
                    num(layout.x + line.ink_right),
                    num(y),
                    hex(color),
                    num(thickness),
                    opacity_attr("stroke-opacity", f64::from(color.a) / 255.0)
                );
            }
        }
    }

    fn vector(&mut self, node: &ResolvedNode, rect: DeviceRect) -> Result<()> {
        let Some((path, fit_scale)) = assets::fitted_vector(node, rect)? else {
            return Ok(());
        };
        let d = path_data(&path);
        let fill = node.fill.as_ref();
        let stroke = node.stroke.as_ref();
        match fill {
            Some(ResolvedPaint::Image { src, fit }) => {
                let clip = self.clip_def(&format!("<path d=\"{d}\"/>"));
                let markup = self.image_markup(src, rect, *fit, Some(&clip))?;
                self.body.push_str(&markup);
            }
            Some(ResolvedPaint::Photo { id, fit, .. }) => {
                let clip = self.clip_def(&format!("<path d=\"{d}\"/>"));
                let markup = self.photo_markup(id, rect, *fit, Some(&clip))?;
                self.body.push_str(&markup);
            }
            Some(paint) => {
                if let Some(attrs) = self.paint_attrs(paint, rect) {
                    let _ = write!(self.body, "<path d=\"{d}\" {attrs}/>");
                }
            }
            None if stroke.is_none() => {
                let _ = write!(self.body, "<path d=\"{d}\" fill=\"#000000\"/>");
            }
            None => {}
        }
        if let Some(stroke) = stroke {
            let width = stroke.width * f64::from(fit_scale);
            if width > 0.0 {
                if stroke.align == StrokeAlign::Inside {
                    let clip = self.clip_def(&format!("<path d=\"{d}\"/>"));
                    let _ = write!(
                        self.body,
                        "<path d=\"{d}\"{} clip-path=\"url(#{clip})\"/>",
                        stroke_attrs(stroke, width * 2.0)
                    );
                } else {
                    let _ = write!(
                        self.body,
                        "<path d=\"{d}\"{}/>",
                        stroke_attrs(stroke, width)
                    );
                }
            }
        }
        Ok(())
    }
}

fn stop_markup(stops: &[(f64, Color)]) -> String {
    let mut ordered: Vec<(f64, Color)> = stops.to_vec();
    ordered.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out = String::new();
    for (at, color) in ordered {
        let _ = write!(
            out,
            "<stop offset=\"{}\" stop-color=\"{}\"{}/>",
            num(at.clamp(0.0, 1.0)),
            hex(color),
            opacity_attr("stop-opacity", f64::from(color.a) / 255.0)
        );
    }
    out
}

fn bundled_icon_markup(src: &str, rect: DeviceRect, tint: Option<Color>) -> Result<String> {
    let entry = assets::bundled_icon(src)?;
    let full = entry.svg();
    let start = full
        .find('>')
        .ok_or_else(|| parse_error(format!("icon {}: malformed svg", entry.name)))?
        + 1;
    let end = full
        .rfind("</svg>")
        .ok_or_else(|| parse_error(format!("icon {}: malformed svg", entry.name)))?;
    let paint = tint.map_or("#000000".to_string(), hex);
    let body = full[start..end].replace("#000000", &paint);
    let scale = (rect.w / 24.0).min(rect.h / 24.0);
    let x = rect.x + (rect.w - 24.0 * scale) / 2.0;
    let y = rect.y + (rect.h - 24.0 * scale) / 2.0;
    let opacity = tint.map_or(String::new(), |color| {
        opacity_attr("opacity", f64::from(color.a) / 255.0)
    });
    Ok(format!(
        "<g transform=\"translate({} {}) scale({})\" fill=\"none\" stroke=\"{paint}\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\"{opacity}>{body}</g>",
        numf(x),
        numf(y),
        numf(scale)
    ))
}

pub fn render_svg(
    screen: &ResolvedScreen,
    layout: &LayoutTree,
    fonts: &mut FontSet,
    assets: &dyn Assets,
    opts: &crate::RenderOptions,
) -> Result<String> {
    crate::check_scale(opts.scale)?;
    check_highlight(layout, opts)?;
    let mut nodes = BTreeMap::new();
    collect(&screen.root, &mut nodes);
    let mut svg = Svg {
        fonts,
        assets,
        nodes,
        defs: String::new(),
        body: String::new(),
        next: 0,
        icons: 0,
        scale: opts.scale,
    };
    if let Some(background) = opts.background {
        let _ = write!(
            svg.body,
            "<rect x=\"0\" y=\"0\" width=\"{}\" height=\"{}\" {}/>",
            num(layout.width),
            num(layout.height),
            color_attrs("fill", background, 1.0)
        );
    }
    svg.node(&layout.root)?;
    if let Some(id) = opts.highlight.as_deref()
        && let Some(target) = layout.find(id)
    {
        let radius = svg.nodes.get(id).map_or([0.0; 4], |node| node.radius);
        let rect = rect_of(target);
        let radii = paint::clamp_radii(radius, 1.0, rect);
        let stroke = ResolvedStroke {
            color: Color {
                r: 0x4C,
                g: 0x8D,
                b: 0xFF,
                a: 0xFF,
            },
            width: 2.0,
            align: StrokeAlign::Inside,
            dash: Vec::new(),
        };
        if let Some(markup) = svg.stroke_markup(target.kind, rect, radii, &stroke) {
            svg.body.push_str(&markup);
        }
    }
    let (w, h) = (num(layout.width), num(layout.height));
    let (pixel_w, pixel_h) = (
        num((layout.width * opts.scale).round()),
        num((layout.height * opts.scale).round()),
    );
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{pixel_w}\" height=\"{pixel_h}\" viewBox=\"0 0 {w} {h}\">"
    );
    if !svg.defs.is_empty() {
        let _ = write!(out, "<defs>{}</defs>", svg.defs);
    }
    out.push_str(&svg.body);
    out.push_str("</svg>");
    Ok(out)
}
