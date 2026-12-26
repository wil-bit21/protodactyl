use protodactyl_model::{Color, NodeKind, ResolvedPaint, ResolvedStroke, StrokeAlign};
use tiny_skia::{
    FillRule, GradientStop, LinearGradient, Mask, Paint, Path, PathBuilder, Pixmap, Point,
    RadialGradient, Rect, Shader, SpreadMode, Stroke, StrokeDash, Transform,
};

const KAPPA: f32 = 0.552_284_8;

#[derive(Clone, Copy)]
pub struct DeviceRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub fn skia_color(color: Color) -> tiny_skia::Color {
    tiny_skia::Color::from_rgba8(color.r, color.g, color.b, color.a)
}

pub fn clamp_radii(radius: [f64; 4], scale: f64, rect: DeviceRect) -> [f32; 4] {
    let limit = rect.w.min(rect.h).max(0.0) / 2.0;
    radius.map(|r| ((r * scale) as f32).clamp(0.0, limit))
}

fn rounded_rect_path(rect: DeviceRect, radii: [f32; 4]) -> Option<Path> {
    if rect.w <= 0.0 || rect.h <= 0.0 {
        return None;
    }
    let limit = rect.w.min(rect.h) / 2.0;
    let [tl, tr, br, bl] = radii.map(|r| r.clamp(0.0, limit));
    let (x, y, r, b) = (rect.x, rect.y, rect.x + rect.w, rect.y + rect.h);
    let mut pb = PathBuilder::new();
    pb.move_to(x + tl, y);
    pb.line_to(r - tr, y);
    pb.cubic_to(r - tr + tr * KAPPA, y, r, y + tr - tr * KAPPA, r, y + tr);
    pb.line_to(r, b - br);
    pb.cubic_to(r, b - br + br * KAPPA, r - br + br * KAPPA, b, r - br, b);
    pb.line_to(x + bl, b);
    pb.cubic_to(x + bl - bl * KAPPA, b, x, b - bl + bl * KAPPA, x, b - bl);
    pb.line_to(x, y + tl);
    pb.cubic_to(x, y + tl - tl * KAPPA, x + tl - tl * KAPPA, y, x + tl, y);
    pb.close();
    pb.finish()
}

pub fn shape_path(kind: NodeKind, rect: DeviceRect, radii: [f32; 4], grow: f32) -> Option<Path> {
    let grown = DeviceRect {
        x: rect.x - grow,
        y: rect.y - grow,
        w: rect.w + grow * 2.0,
        h: rect.h + grow * 2.0,
    };
    if grown.w <= 0.0 || grown.h <= 0.0 {
        return None;
    }
    if kind == NodeKind::Ellipse {
        return PathBuilder::from_oval(Rect::from_xywh(grown.x, grown.y, grown.w, grown.h)?);
    }
    let adjusted = radii.map(|r| if r > 0.0 { (r + grow).max(0.0) } else { 0.0 });
    rounded_rect_path(grown, adjusted)
}

fn sorted_stops(stops: &[(f64, Color)]) -> Vec<GradientStop> {
    let mut ordered: Vec<(f64, Color)> = stops.to_vec();
    ordered.sort_by(|a, b| a.0.total_cmp(&b.0));
    ordered
        .into_iter()
        .map(|(at, color)| GradientStop::new(at.clamp(0.0, 1.0) as f32, skia_color(color)))
        .collect()
}

pub fn shader_for(paint: &ResolvedPaint, rect: DeviceRect) -> Option<Shader<'static>> {
    match paint {
        ResolvedPaint::Color(color) => Some(Shader::SolidColor(skia_color(*color))),
        ResolvedPaint::Linear { angle, stops } => {
            if stops.len() == 1 {
                return Some(Shader::SolidColor(skia_color(stops[0].1)));
            }
            if stops.is_empty() {
                return None;
            }
            let theta = angle.to_radians();
            let (dx, dy) = (theta.sin() as f32, -(theta.cos() as f32));
            let length = (rect.w * dx).abs() + (rect.h * dy).abs();
            let (cx, cy) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
            let half = length / 2.0;
            LinearGradient::new(
                Point::from_xy(cx - dx * half, cy - dy * half),
                Point::from_xy(cx + dx * half, cy + dy * half),
                sorted_stops(stops),
                SpreadMode::Pad,
                Transform::identity(),
            )
        }
        ResolvedPaint::Radial { stops } => {
            if stops.len() == 1 {
                return Some(Shader::SolidColor(skia_color(stops[0].1)));
            }
            if stops.is_empty() || rect.w <= 0.0 || rect.h <= 0.0 {
                return None;
            }
            RadialGradient::new(
                Point::from_xy(0.5, 0.5),
                Point::from_xy(0.5, 0.5),
                0.5,
                sorted_stops(stops),
                SpreadMode::Pad,
                Transform::from_row(rect.w, 0.0, 0.0, rect.h, rect.x, rect.y),
            )
        }
        ResolvedPaint::Image { .. }
        | ResolvedPaint::Placeholder { .. }
        | ResolvedPaint::Photo { .. } => None,
    }
}

pub fn fill_path(pixmap: &mut Pixmap, path: &Path, shader: Shader<'static>, clip: Option<&Mask>) {
    let paint = Paint {
        shader,
        anti_alias: true,
        ..Paint::default()
    };
    pixmap.fill_path(path, &paint, FillRule::Winding, Transform::identity(), clip);
}

fn dash_for(dash: &[f64], scale: f64) -> Option<StrokeDash> {
    let mut intervals: Vec<f32> = dash.iter().map(|d| ((d * scale) as f32).max(0.0)).collect();
    if intervals.is_empty() || intervals.iter().sum::<f32>() <= 0.0 {
        return None;
    }
    if intervals.len() % 2 == 1 {
        intervals.extend_from_slice(&intervals.clone());
    }
    StrokeDash::new(intervals, 0.0)
}

pub fn stroke_shape(
    pixmap: &mut Pixmap,
    kind: NodeKind,
    rect: DeviceRect,
    radii: [f32; 4],
    stroke: &ResolvedStroke,
    scale: f64,
    clip: Option<&Mask>,
) {
    let width = (stroke.width * scale) as f32;
    if width <= 0.0 {
        return;
    }
    let grow = match stroke.align {
        StrokeAlign::Inside => -width / 2.0,
        StrokeAlign::Center => 0.0,
        StrokeAlign::Outside => width / 2.0,
    };
    let Some(path) = shape_path(kind, rect, radii, grow) else {
        return;
    };
    stroke_path(pixmap, &path, stroke, width, scale, clip);
}

pub fn stroke_path(
    pixmap: &mut Pixmap,
    path: &Path,
    stroke: &ResolvedStroke,
    width: f32,
    scale: f64,
    clip: Option<&Mask>,
) {
    let style = Stroke {
        width,
        dash: dash_for(&stroke.dash, scale),
        ..Stroke::default()
    };
    let mut paint = Paint::default();
    paint.set_color(skia_color(stroke.color));
    paint.anti_alias = true;
    pixmap.stroke_path(path, &paint, &style, Transform::identity(), clip);
}

pub fn stroke_path_aligned(
    pixmap: &mut Pixmap,
    path: &Path,
    stroke: &ResolvedStroke,
    width: f32,
    scale: f64,
    clip: Option<&Mask>,
) {
    if width <= 0.0 {
        return;
    }
    if stroke.align == StrokeAlign::Center {
        stroke_path(pixmap, path, stroke, width, scale, clip);
        return;
    }
    let style = Stroke {
        width: width * 2.0,
        dash: dash_for(&stroke.dash, scale),
        ..Stroke::default()
    };
    let Some(outline) = path.stroke(&style, 1.0) else {
        return;
    };
    let Some(mut align_clip) = intersect_clip(None, path, (pixmap.width(), pixmap.height())) else {
        return;
    };
    if stroke.align == StrokeAlign::Outside {
        align_clip.invert();
    }
    if let Some(clip) = clip {
        for (target, source) in align_clip.data_mut().iter_mut().zip(clip.data()) {
            *target = (u16::from(*target) * u16::from(*source) / 255) as u8;
        }
    }
    fill_path(
        pixmap,
        &outline,
        Shader::SolidColor(skia_color(stroke.color)),
        Some(&align_clip),
    );
}

pub fn intersect_clip(existing: Option<&Mask>, path: &Path, size: (u32, u32)) -> Option<Mask> {
    let mut mask = match existing {
        Some(mask) => {
            let mut next = mask.clone();
            next.intersect_path(path, FillRule::Winding, true, Transform::identity());
            return Some(next);
        }
        None => Mask::new(size.0, size.1)?,
    };
    mask.fill_path(path, FillRule::Winding, true, Transform::identity());
    Some(mask)
}
