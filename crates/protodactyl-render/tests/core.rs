use std::path::Path;

use protodactyl_layout::LayoutBox;
use protodactyl_model::{DiskAssets, Project, ScreenRef};
use protodactyl_render::{Image, RenderOptions, Rendered, encode_png, render_screen};

fn render_fixture_with(
    project: &str,
    screen: &str,
    scale: f64,
    mode: Option<&str>,
    background: Option<protodactyl_model::Color>,
) -> Rendered {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(project);
    let loaded = Project::load(&root).unwrap();
    let assets = DiskAssets::new(root.join("design"));
    let opts = RenderOptions {
        scale,
        background,
        ..RenderOptions::default()
    };
    render_screen(
        &loaded,
        &ScreenRef::parse(screen).unwrap(),
        mode,
        None,
        &assets,
        &opts,
    )
    .unwrap()
}

fn render_fixture(project: &str, screen: &str, scale: f64) -> Rendered {
    render_fixture_with(project, screen, scale, None, None)
}

fn render_basic(screen: &str, mode: Option<&str>, scale: f64) -> Rendered {
    render_fixture_with("render", screen, scale, mode, None)
}

fn pixel(image: &Image, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * image.width + x) * 4) as usize;
    [
        image.rgba[i],
        image.rgba[i + 1],
        image.rgba[i + 2],
        image.rgba[i + 3],
    ]
}

fn region_has_color_near(image: &Image, b: &LayoutBox, color: [u8; 3]) -> bool {
    for y in b.y as u32..(b.y + b.h) as u32 {
        for x in b.x as u32..(b.x + b.w) as u32 {
            let p = pixel(image, x, y);
            if p[3] > 200 && (0..3).all(|c| (i32::from(p[c]) - i32::from(color[c])).abs() <= 8) {
                return true;
            }
        }
    }
    false
}

#[test]
fn pixel_at_button_center_is_primary() {
    let r = render_basic("login", None, 1.0);
    let b = r.layout.find("submit").unwrap();
    let px = pixel(&r.image, (b.x + 4.0) as u32, (b.y + b.h / 2.0) as u32);
    assert_eq!(px, [0x25, 0x63, 0xEB, 0xFF]);
}

#[test]
fn scale_sets_canvas_size() {
    let r = render_basic("login", None, 2.625);
    assert_eq!((r.image.width, r.image.height), (1082, 2402));
}

#[test]
fn rounded_corner_is_transparent_outside_radius() {
    let r = render_fixture("render", "visual-cases", 1.0);
    let card = r.layout.find("card").unwrap();
    assert_eq!(pixel(&r.image, card.x as u32, card.y as u32)[3], 0);
}

#[test]
fn text_pixels_exist_inside_title() {
    let r = render_basic("login", None, 1.0);
    let t = r.layout.find("title").unwrap();
    assert!(region_has_color_near(&r.image, t, [0x0F, 0x17, 0x2A]));
}

#[test]
fn png_bytes_are_stable_between_runs() {
    let a = encode_png(&render_basic("login", None, 1.0).image);
    let b = encode_png(&render_basic("login", None, 1.0).image);
    assert_eq!(a, b);
    assert_eq!(&a[..8], b"\x89PNG\r\n\x1a\n");
}

#[test]
fn background_fills_canvas() {
    let bg = protodactyl_model::Color {
        r: 1,
        g: 2,
        b: 3,
        a: 255,
    };
    let r = render_fixture_with("render", "visual-cases", 1.0, None, Some(bg));
    assert_eq!(pixel(&r.image, 0, 0), [1, 2, 3, 255]);
}

#[test]
fn linear_gradient_runs_left_to_right_at_90_degrees() {
    let r = render_fixture("render", "visual-cases", 1.0);
    let b = r.layout.find("linear-frame").unwrap();
    let y = (b.y + b.h / 2.0) as u32;
    let left = pixel(&r.image, b.x as u32 + 2, y);
    let right = pixel(&r.image, (b.x + b.w) as u32 - 3, y);
    assert!(left[0] > 230 && left[2] < 25, "{left:?}");
    assert!(right[2] > 230 && right[0] < 25, "{right:?}");
}

#[test]
fn radial_gradient_is_light_at_centre_and_dark_at_edge() {
    let r = render_fixture("render", "visual-cases", 1.0);
    let b = r.layout.find("radial-frame").unwrap();
    let centre = pixel(&r.image, (b.x + b.w / 2.0) as u32, (b.y + b.h / 2.0) as u32);
    let edge = pixel(&r.image, b.x as u32 + 1, (b.y + b.h / 2.0) as u32);
    assert!(centre[0] > 200, "{centre:?}");
    assert!(edge[0] < 60, "{edge:?}");
}

#[test]
fn opacity_blends_subtree() {
    let r = render_fixture("render", "visual-cases", 1.0);
    let b = r.layout.find("half").unwrap();
    let p = pixel(&r.image, (b.x + b.w / 2.0) as u32, (b.y + b.h / 2.0) as u32);
    assert_eq!(p[0], 0);
    assert!((i32::from(p[3]) - 128).abs() <= 1, "{p:?}");
}

#[test]
fn dashed_stroke_has_gaps_on_the_top_edge() {
    let r = render_fixture("render", "visual-cases", 1.0);
    let card = r.layout.find("card").unwrap();
    let y = card.y as u32;
    let pixels: Vec<[u8; 4]> = (card.x as u32 + 20..card.x as u32 + 80)
        .map(|x| pixel(&r.image, x, y))
        .collect();
    assert!(pixels.contains(&[0xB4, 0x53, 0x09, 0xFF]));
    assert!(pixels.contains(&[0xFE, 0xF3, 0xC7, 0xFF]));
}

#[test]
fn render_is_deterministic_across_scales() {
    let a = render_fixture("render", "visual-cases", 2.0);
    let b = render_fixture("render", "visual-cases", 2.0);
    assert_eq!(a.image, b.image);
}

#[test]
fn clip_hides_child_overflow() {
    let r = render_fixture("render", "visual-cases", 1.0);
    let b = r.layout.find("clip-box").unwrap();
    let y = (b.y + b.h / 2.0) as u32;
    assert_eq!(
        pixel(&r.image, (b.x + 50.0) as u32, y),
        [0x16, 0xA3, 0x4A, 0xFF]
    );
    assert_eq!(pixel(&r.image, (b.x + b.w) as u32 + 20, y)[3], 0);
}

#[test]
fn zero_size_clip_draws_no_descendants() {
    let r = render_fixture("render", "visual-cases", 1.0);
    let z = r.layout.find("zero-clip").unwrap();
    assert_eq!(z.w, 0.0);
    let c = r.layout.find("zero-child").unwrap();
    assert!(c.w > 0.0);
    assert_eq!(
        pixel(&r.image, (c.x + 5.0) as u32, (c.y + 5.0) as u32)[3],
        0
    );
}

fn scale_error(scale: f64) -> protodactyl_model::ProtodactylError {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/render");
    let loaded = Project::load(&root).unwrap();
    let assets = DiskAssets::new(root.join("design"));
    let opts = RenderOptions {
        scale,
        ..RenderOptions::default()
    };
    render_screen(
        &loaded,
        &ScreenRef::parse("login").unwrap(),
        None,
        None,
        &assets,
        &opts,
    )
    .unwrap_err()
}

#[test]
fn unsupported_scales_are_rejected() {
    for scale in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let e = scale_error(scale);
        assert_eq!(
            e.code,
            protodactyl_model::ErrorCode::InvalidValue,
            "{scale}"
        );
        assert!(e.message.starts_with("scale must be a positive number"));
    }
    let e = scale_error(0.0001);
    assert_eq!(e.code, protodactyl_model::ErrorCode::InvalidValue);
    assert!(e.message.contains("gives an empty"), "{}", e.message);
}

#[test]
fn oversized_canvases_are_rejected_before_allocating() {
    let e = scale_error(30.0);
    assert_eq!(e.code, protodactyl_model::ErrorCode::InvalidValue);
    assert_eq!(
        e.message,
        "canvas 12360×27450 is too large (max 16384 px per side)"
    );
    let e = scale_error(17.0);
    assert_eq!(e.code, protodactyl_model::ErrorCode::InvalidValue);
    assert!(e.message.contains("is too large"), "{}", e.message);
    let e = scale_error(1.0e12);
    assert_eq!(e.code, protodactyl_model::ErrorCode::InvalidValue);
    assert!(e.message.contains("is too large"), "{}", e.message);
    assert!(!e.message.contains("empty"));
}
