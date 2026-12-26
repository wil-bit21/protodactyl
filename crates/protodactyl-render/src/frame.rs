use protodactyl_layout::LayoutBox;
use protodactyl_model::{
    Color, Cutout, DeviceProfile, ErrorCode, NavStyle, NodeKind, Platform, ProtodactylError,
    ResolvedScreen, ResolvedStroke, ResolvedTypography, Result, StatusBarStyle, StrokeAlign,
    TextAlign, TextOverflow,
};
use protodactyl_text::FontSet;
use tiny_skia::{Mask, PathBuilder, Pixmap, PixmapPaint, Shader, Transform};

use crate::paint::{self, DeviceRect};
use crate::text;

pub const BEZEL: f64 = 16.0;
const BEZEL_COLOR: Color = Color {
    r: 0x11,
    g: 0x11,
    b: 0x11,
    a: 0xFF,
};
const LIGHT_INK: Color = Color {
    r: 0xFF,
    g: 0xFF,
    b: 0xFF,
    a: 0xFF,
};
const DARK_INK: Color = Color {
    r: 0x00,
    g: 0x00,
    b: 0x00,
    a: 0xFF,
};
const CUTOUT_COLOR: Color = DARK_INK;
const LIGHT_WINDOW: Color = LIGHT_INK;
const DARK_WINDOW: Color = DARK_INK;

pub fn bezel_px(scale: f64) -> u32 {
    (BEZEL * scale).round() as u32
}

struct Surface<'a> {
    pixmap: &'a mut Pixmap,
    clip: &'a Mask,
    scale: f64,
    origin: f32,
}

impl Surface<'_> {
    fn rect(&self, x: f64, y: f64, w: f64, h: f64) -> DeviceRect {
        let k = self.scale;
        DeviceRect {
            x: self.origin + (x * k) as f32,
            y: self.origin + (y * k) as f32,
            w: (w * k) as f32,
            h: (h * k) as f32,
        }
    }

    fn fill_rounded(&mut self, rect: DeviceRect, radius: f64, ink: Color) {
        let radii = paint::clamp_radii([radius; 4], self.scale, rect);
        if let Some(path) = paint::shape_path(NodeKind::Frame, rect, radii, 0.0) {
            paint::fill_path(
                self.pixmap,
                &path,
                Shader::SolidColor(paint::skia_color(ink)),
                Some(self.clip),
            );
        }
    }

    fn fill_triangle(&mut self, points: [(f64, f64); 3], ink: Color) {
        let mut pb = PathBuilder::new();
        for (index, (x, y)) in points.iter().enumerate() {
            let px = self.origin + (*x * self.scale) as f32;
            let py = self.origin + (*y * self.scale) as f32;
            if index == 0 {
                pb.move_to(px, py);
            } else {
                pb.line_to(px, py);
            }
        }
        pb.close();
        if let Some(path) = pb.finish() {
            paint::fill_path(
                self.pixmap,
                &path,
                Shader::SolidColor(paint::skia_color(ink)),
                Some(self.clip),
            );
        }
    }

    fn fill_path(
        &mut self,
        build: impl FnOnce(&dyn Fn(f64, f64) -> (f32, f32)) -> Option<tiny_skia::Path>,
        ink: Color,
    ) {
        let (origin, scale) = (self.origin, self.scale);
        let map = move |x: f64, y: f64| (origin + (x * scale) as f32, origin + (y * scale) as f32);
        if let Some(path) = build(&map) {
            paint::fill_path(
                self.pixmap,
                &path,
                Shader::SolidColor(paint::skia_color(ink)),
                Some(self.clip),
            );
        }
    }

    fn outline_rounded(&mut self, rect: DeviceRect, radius: f64, width: f64, ink: Color) {
        let radii = paint::clamp_radii([radius; 4], self.scale, rect);
        let stroke = ResolvedStroke {
            color: ink,
            width,
            align: StrokeAlign::Inside,
            dash: Vec::new(),
        };
        paint::stroke_shape(
            self.pixmap,
            NodeKind::Frame,
            rect,
            radii,
            &stroke,
            self.scale,
            Some(self.clip),
        );
    }
}

fn ink_for(inner: &Pixmap, region: (u32, u32, u32, u32)) -> Color {
    let (x0, y0, x1, y1) = region;
    let mut sum = [0u64; 4];
    for y in y0..y1.min(inner.height()) {
        for x in x0..x1.min(inner.width()) {
            if let Some(pixel) = inner.pixel(x, y) {
                sum[0] += u64::from(pixel.red());
                sum[1] += u64::from(pixel.green());
                sum[2] += u64::from(pixel.blue());
                sum[3] += u64::from(pixel.alpha());
            }
        }
    }
    if sum[3] == 0 {
        return DARK_INK;
    }
    let luminance = (2126 * sum[0] + 7152 * sum[1] + 722 * sum[2]) / 10_000;
    if luminance * 2 < sum[3] {
        LIGHT_INK
    } else {
        DARK_INK
    }
}

fn status_ink(style: StatusBarStyle, inner: &Pixmap, rows: u32) -> Color {
    match style {
        StatusBarStyle::LightContent => LIGHT_INK,
        StatusBarStyle::DarkContent => DARK_INK,
        StatusBarStyle::Auto => ink_for(inner, (0, 0, inner.width(), rows)),
    }
}

fn draw_time(
    surface: &mut Surface<'_>,
    fonts: &mut FontSet,
    x: f64,
    bar_height: f64,
    weight: u16,
    ink: Color,
) {
    let style = ResolvedTypography {
        font_family: "Inter".to_string(),
        font_size: 14.0,
        font_weight: weight,
        line_height: 20.0,
        letter_spacing: 0.0,
    };
    let shaped = fonts.shape(
        "9:41",
        &style,
        None,
        None,
        TextOverflow::Clip,
        TextAlign::Left,
    );
    let origin = f64::from(surface.origin) / surface.scale;
    let layout = LayoutBox {
        id: String::new(),
        kind: NodeKind::Text,
        x: origin + x,
        y: origin + (bar_height - 20.0) / 2.0,
        w: shaped.width,
        h: shaped.height,
        text: Some(shaped),
        offscreen: false,
        scroll: None,
        children: Vec::new(),
    };
    text::draw_text(
        surface.pixmap,
        fonts,
        &layout,
        ink,
        surface.scale,
        Some(surface.clip),
    );
}

fn draw_ios_status_bar(
    surface: &mut Surface<'_>,
    fonts: &mut FontSet,
    device: &DeviceProfile,
    ink: Color,
) {
    let (width, height) = (device.width, device.status_bar);
    draw_time(surface, fonts, 32.0, height, 600, ink);
    let mid = height / 2.0;
    let battery_x = width - 28.0 - 24.0;
    let body = surface.rect(battery_x, mid - 5.5, 22.0, 11.0);
    surface.outline_rounded(body, 3.0, 1.0, ink);
    let level = surface.rect(battery_x + 2.0, mid - 3.5, 16.0, 7.0);
    surface.fill_rounded(level, 1.5, ink);
    let nub = surface.rect(battery_x + 22.5, mid - 2.0, 1.5, 4.0);
    surface.fill_rounded(nub, 0.75, ink);
    let wifi_x = battery_x - 6.0 - 14.0;
    surface.fill_triangle(
        [
            (wifi_x, mid - 4.0),
            (wifi_x + 14.0, mid - 4.0),
            (wifi_x + 7.0, mid + 5.0),
        ],
        ink,
    );
    let signal_x = wifi_x - 6.0 - 17.0;
    for index in 0..4 {
        let bar_height = 4.0 + 2.0 * f64::from(index);
        let bar = surface.rect(
            signal_x + 5.0 * f64::from(index),
            mid + 5.0 - bar_height,
            3.0,
            bar_height,
        );
        surface.fill_rounded(bar, 0.5, ink);
    }
}

fn draw_android_status_bar(
    surface: &mut Surface<'_>,
    fonts: &mut FontSet,
    device: &DeviceProfile,
    ink: Color,
) {
    let (width, height) = (device.width, device.status_bar);
    draw_time(surface, fonts, 16.0, height, 500, ink);
    let mid = height / 2.0;
    let battery_x = width - 16.0 - 7.0;
    let nub = surface.rect(battery_x + 2.0, mid - 7.0, 3.0, 1.0);
    surface.fill_rounded(nub, 0.5, ink);
    let body = surface.rect(battery_x, mid - 6.0, 7.0, 12.0);
    surface.outline_rounded(body, 1.5, 1.0, ink);
    let level = surface.rect(battery_x + 1.5, mid - 1.0, 4.0, 6.5);
    surface.fill_rounded(level, 0.5, ink);
    let wifi_x = battery_x - 6.0 - 15.0;
    let wifi_top = mid - 5.5;
    surface.fill_path(
        |map| {
            let mut pb = PathBuilder::new();
            let (x, y) = map(wifi_x, wifi_top + 3.5);
            pb.move_to(x, y);
            let (cx, cy) = map(wifi_x + 7.5, wifi_top - 3.5);
            let (x, y) = map(wifi_x + 15.0, wifi_top + 3.5);
            pb.quad_to(cx, cy, x, y);
            let (x, y) = map(wifi_x + 7.5, wifi_top + 11.0);
            pb.line_to(x, y);
            pb.close();
            pb.finish()
        },
        ink,
    );
    let signal_x = wifi_x - 6.0 - 12.0;
    surface.fill_triangle(
        [
            (signal_x + 12.0, mid - 5.5),
            (signal_x + 12.0, mid + 5.5),
            (signal_x, mid + 5.5),
        ],
        ink,
    );
}

fn draw_status_bar(
    surface: &mut Surface<'_>,
    fonts: &mut FontSet,
    device: &DeviceProfile,
    ink: Color,
) {
    match device.platform {
        Platform::Ios => draw_ios_status_bar(surface, fonts, device, ink),
        _ => draw_android_status_bar(surface, fonts, device, ink),
    }
}

fn draw_cutout(surface: &mut Surface<'_>, device: &DeviceProfile) {
    let width = device.width;
    match device.effective_cutout() {
        Cutout::Island => {
            let island = surface.rect((width - 125.0) / 2.0, 11.0, 125.0, 37.0);
            surface.fill_rounded(island, 18.5, CUTOUT_COLOR);
        }
        Cutout::PunchHole => {
            let hole = surface.rect(width / 2.0 - 6.0, device.status_bar / 2.0 - 6.0, 12.0, 12.0);
            surface.fill_rounded(hole, 6.0, CUTOUT_COLOR);
        }
        Cutout::Notch => {
            let notch = surface.rect((width - 160.0) / 2.0, -14.0, 160.0, 42.0);
            surface.fill_rounded(notch, 14.0, CUTOUT_COLOR);
        }
        Cutout::None => {}
    }
}

fn draw_nav(surface: &mut Surface<'_>, device: &DeviceProfile, ink: Color) {
    let (width, height) = (device.width, device.height);
    match device.effective_nav_style() {
        NavStyle::None => {}
        NavStyle::Gesture => {
            if device.platform == Platform::Ios {
                let bar = surface.rect((width - 134.0) / 2.0, height - 13.0, 134.0, 5.0);
                surface.fill_rounded(bar, 2.5, ink);
            } else {
                let y = height - device.nav_bar / 2.0 - 2.0;
                let pill = surface.rect((width - 108.0) / 2.0, y, 108.0, 4.0);
                surface.fill_rounded(pill, 2.0, ink);
            }
        }
        NavStyle::Buttons => {
            let band = if device.nav_bar > 0.0 {
                device.nav_bar
            } else {
                48.0
            };
            let cy = height - band / 2.0;
            let back_x = width * 0.25;
            surface.fill_triangle(
                [
                    (back_x + 6.0, cy - 8.0),
                    (back_x - 7.0, cy),
                    (back_x + 6.0, cy + 8.0),
                ],
                ink,
            );
            let home_x = width * 0.5;
            let home = surface.rect(home_x - 8.0, cy - 8.0, 16.0, 16.0);
            surface.outline_rounded(home, 8.0, 2.0, ink);
            let recents_x = width * 0.75;
            let recents = surface.rect(recents_x - 7.0, cy - 7.0, 14.0, 14.0);
            surface.outline_rounded(recents, 3.0, 2.0, ink);
        }
    }
}

fn default_window(screen: &ResolvedScreen) -> Color {
    let dark = screen
        .mode
        .as_deref()
        .is_some_and(|mode| mode.eq_ignore_ascii_case("dark"));
    if dark { DARK_WINDOW } else { LIGHT_WINDOW }
}

pub fn compose(
    inner: &Pixmap,
    screen: &ResolvedScreen,
    fonts: &mut FontSet,
    scale: f64,
    system_ui: bool,
    background: Option<Color>,
) -> Result<(Pixmap, u32)> {
    let bezel = bezel_px(scale);
    let mut canvas = Pixmap::new(inner.width() + bezel * 2, inner.height() + bezel * 2)
        .ok_or_else(|| {
            ProtodactylError::new(ErrorCode::Internal, "invalid canvas size".to_string())
        })?;
    if let Some(background) = background {
        canvas.fill(paint::skia_color(background));
    }
    let device = &screen.device;
    let radius = device.frame_radius.unwrap_or(0.0);
    let outer_rect = DeviceRect {
        x: 0.0,
        y: 0.0,
        w: canvas.width() as f32,
        h: canvas.height() as f32,
    };
    let outer_radius = ((radius + BEZEL) * scale) as f32;
    if let Some(path) = paint::shape_path(NodeKind::Frame, outer_rect, [outer_radius; 4], 0.0) {
        paint::fill_path(
            &mut canvas,
            &path,
            Shader::SolidColor(paint::skia_color(BEZEL_COLOR)),
            None,
        );
    }
    let screen_rect = DeviceRect {
        x: bezel as f32,
        y: bezel as f32,
        w: inner.width() as f32,
        h: inner.height() as f32,
    };
    let screen_radius = paint::clamp_radii([radius; 4], scale, screen_rect);
    let size = (canvas.width(), canvas.height());
    let clip = paint::shape_path(NodeKind::Frame, screen_rect, screen_radius, 0.0)
        .and_then(|path| paint::intersect_clip(None, &path, size));
    let Some(clip) = clip else {
        return Ok((canvas, bezel));
    };
    let mut composed = Pixmap::new(inner.width(), inner.height()).ok_or_else(|| {
        ProtodactylError::new(ErrorCode::Internal, "invalid canvas size".to_string())
    })?;
    composed.fill(paint::skia_color(default_window(screen)));
    composed.draw_pixmap(
        0,
        0,
        inner.as_ref(),
        &PixmapPaint::default(),
        Transform::identity(),
        None,
    );
    canvas.draw_pixmap(
        bezel as i32,
        bezel as i32,
        composed.as_ref(),
        &PixmapPaint::default(),
        Transform::identity(),
        Some(&clip),
    );
    if system_ui && device.platform != Platform::Web {
        let mut surface = Surface {
            pixmap: &mut canvas,
            clip: &clip,
            scale,
            origin: bezel as f32,
        };
        if device.status_bar > 0.0 {
            let rows = (device.status_bar * scale).ceil() as u32;
            let ink = status_ink(screen.status_bar, &composed, rows);
            draw_status_bar(&mut surface, fonts, device, ink);
        }
        draw_cutout(&mut surface, device);
        if device.effective_nav_style() != NavStyle::None {
            let rows = (device.nav_bar.max(34.0) * scale).ceil() as u32;
            let top = composed.height().saturating_sub(rows);
            let ink = ink_for(&composed, (0, top, composed.width(), composed.height()));
            draw_nav(&mut surface, device, ink);
        }
    }
    Ok((canvas, bezel))
}
