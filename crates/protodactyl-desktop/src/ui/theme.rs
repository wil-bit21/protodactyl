use crate::project::settings::ThemeChoice;
use gpui::{App, Global, Hsla, Pixels, Rgba, SharedString, Window, WindowAppearance, px};
use gpui_component::{Theme, ThemeMode};
use protodactyl_model::{DiskAssets, Manifest};
use std::borrow::Cow;
use std::path::Path;

pub const UI_FONT: &str = "Geist";
pub const MONO_FONT: &str = "JetBrains Mono";

pub const TOP_BAR: Pixels = px(44.0);
pub const STATUS_BAR: Pixels = px(28.0);
pub const LEFT: Pixels = px(240.0);
pub const RIGHT: Pixels = px(336.0);
/// The right panel of a small window, so that the canvas keeps its room.
pub const RIGHT_NARROW: Pixels = px(280.0);
pub const ROW: Pixels = px(28.0);
pub const RADIUS_SMALL: Pixels = px(4.0);
pub const RADIUS: Pixels = px(6.0);
pub const RADIUS_LARGE: Pixels = px(8.0);

/// Every color of the app. The frame is one tone; blue only marks canvas selection.
#[derive(Clone, Copy)]
pub struct Look {
    pub dark: bool,
    pub app: Hsla,
    pub raised: Hsla,
    pub hover: Hsla,
    pub active: Hsla,
    /// The chosen half of a segmented switch.
    pub selected: Hsla,
    pub canvas: Hsla,
    pub dot: Hsla,
    pub border: Hsla,
    pub border_strong: Hsla,
    pub text: Hsla,
    pub text_2: Hsla,
    pub text_3: Hsla,
    pub primary: Hsla,
    pub primary_text: Hsla,
    pub ring: Hsla,
    pub accent: Hsla,
    pub error: Hsla,
    pub warn: Hsla,
    pub info: Hsla,
    pub pass: Hsla,
    pub shadow: Hsla,
    pub scrim: Hsla,
}

impl Global for Look {}

/// `0xRRGGBBAA` as a color.
fn color(value: u32) -> Hsla {
    let part = |shift: u32| ((value >> shift) & 0xff) as f32 / 255.0;
    Rgba {
        r: part(24),
        g: part(16),
        b: part(8),
        a: part(0),
    }
    .into()
}

impl Look {
    pub fn of(dark: bool) -> Look {
        let pick = |light: u32, night: u32| color(if dark { night } else { light });
        Look {
            dark,
            app: pick(0xFAFAFAFF, 0x171717FF),
            raised: pick(0xFFFFFFFF, 0x1F1F1FFF),
            hover: pick(0xF0F0F0FF, 0x262626FF),
            active: pick(0xE5E5E5FF, 0x333333FF),
            selected: pick(0xFFFFFFFF, 0x333333FF),
            canvas: pick(0xF2F2F2FF, 0x0A0A0AFF),
            dot: pick(0xD9D9D9FF, 0x262626FF),
            border: pick(0xE5E5E5FF, 0x2B2B2BFF),
            border_strong: pick(0xD4D4D4FF, 0x3D3D3DFF),
            text: pick(0x0A0A0AFF, 0xF0F0F0FF),
            text_2: pick(0x5F5F5FFF, 0xACACACFF),
            text_3: pick(0x737373FF, 0x8A8A8AFF),
            primary: pick(0x171717FF, 0xE5E5E5FF),
            primary_text: pick(0xFAFAFAFF, 0x171717FF),
            ring: pick(0x8F8F8FFF, 0x8F8F8FFF),
            accent: pick(0x2563EBFF, 0x4C8DFFFF),
            error: pick(0xC81E1EFF, 0xF26B6BFF),
            warn: pick(0x8A5300FF, 0xE8B04BFF),
            info: pick(0x1D5FBFFF, 0x6BA4F2FF),
            pass: pick(0x19734AFF, 0x4CC38AFF),
            shadow: pick(0x0000002E, 0x00000080),
            scrim: pick(0x0A0A0A40, 0x0A0A0A99),
        }
    }
}

pub fn look(cx: &App) -> Look {
    *cx.global::<Look>()
}

pub fn install_fonts(cx: &mut App) {
    let fonts: [&'static [u8]; 4] = [
        include_bytes!("../../fonts/Geist-Regular.ttf"),
        include_bytes!("../../fonts/Geist-Medium.ttf"),
        include_bytes!("../../fonts/Geist-SemiBold.ttf"),
        include_bytes!("../../fonts/JetBrainsMono-Regular.ttf"),
    ];
    let added = cx.text_system().add_fonts(fonts.map(Cow::Borrowed).into());
    debug_assert!(added.is_ok(), "{added:?}");
}

/// Makes the fonts of a project known, for text that is typed right on the canvas.
pub fn add_project_fonts(manifest: &Manifest, design: &Path, cx: &mut App) {
    let files = protodactyl_text::font_files(manifest, &DiskAssets::new(design.to_owned()));
    let fonts = files
        .into_iter()
        .map(|file| Cow::Owned(file.bytes))
        .collect();
    // A font that cannot be read only costs the look of the field.
    let _ = cx.text_system().add_fonts(fonts);
}

fn is_dark(choice: ThemeChoice, appearance: WindowAppearance) -> bool {
    match choice {
        ThemeChoice::Light => false,
        ThemeChoice::Dark => true,
        ThemeChoice::System => matches!(
            appearance,
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        ),
    }
}

/// Dresses the app and the widget library in one set of colors.
pub fn apply(choice: ThemeChoice, window: &mut Window, cx: &mut App) {
    let dark = is_dark(choice, window.appearance());
    if cx
        .try_global::<Look>()
        .is_some_and(|known| known.dark == dark)
    {
        return;
    }
    let look = Look::of(dark);
    cx.set_global(look);
    let mode = if dark {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    };
    Theme::change(mode, Some(window), cx);
    Theme::update(cx, |theme| {
        theme.font_family = SharedString::from(UI_FONT);
        theme.mono_font_family = SharedString::from(MONO_FONT);
        // Sizes of the library's own texts follow from this one.
        theme.font_size = px(14.0);
        theme.radius = RADIUS;
        theme.radius_lg = RADIUS_LARGE;
        let colors = &mut theme.colors;
        colors.background = look.app;
        colors.foreground = look.text;
        colors.border = look.border;
        colors.input = look.border;
        colors.ring = look.ring;
        colors.caret = look.text;
        colors.selection = look.accent.opacity(0.3);
        colors.accent = look.hover;
        colors.accent_foreground = look.text;
        colors.muted = look.hover;
        colors.muted_foreground = look.text_2;
        colors.popover = look.raised;
        colors.popover_foreground = look.text;
        colors.primary = look.primary;
        colors.primary_hover = look.primary.opacity(0.9);
        colors.primary_active = look.primary.opacity(0.8);
        colors.primary_foreground = look.primary_text;
        colors.secondary = look.hover;
        colors.secondary_hover = look.active;
        colors.secondary_active = look.active;
        colors.secondary_foreground = look.text;
        colors.scrollbar = look.app.opacity(0.0);
        colors.scrollbar_thumb = look.border_strong;
        colors.scrollbar_thumb_hover = look.text_3;
        colors.overlay = look.scrim;
        colors.window_border = look.border;
        colors.title_bar = look.app;
        colors.danger = look.error;
    });
    window.refresh();
}
