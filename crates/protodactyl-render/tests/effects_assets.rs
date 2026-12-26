use std::collections::BTreeMap;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use protodactyl_layout::LayoutBox;
use protodactyl_model::{
    Assets, DiskAssets, ErrorCode, MemoryAssets, Project, ProtodactylError, ScreenRef,
};
use protodactyl_render::{Image, RenderOptions, Rendered, render_screen};

struct OverrideAssets {
    base: DiskAssets,
    path: String,
    bytes: Option<Vec<u8>>,
}

impl Assets for OverrideAssets {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        if path == self.path {
            self.bytes.clone()
        } else {
            self.base.read(path)
        }
    }
}

fn fixture_root(project: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(project)
}

fn render_with_assets(
    project: &str,
    screen: &str,
    scale: f64,
    assets: &dyn Assets,
    background: Option<protodactyl_model::Color>,
) -> std::result::Result<Rendered, ProtodactylError> {
    let root = fixture_root(project);
    let loaded = Project::load(&root)?;
    render_screen(
        &loaded,
        &ScreenRef::parse(screen)?,
        None,
        None,
        assets,
        &RenderOptions {
            scale,
            background,
            ..RenderOptions::default()
        },
    )
}

fn render_fixture(project: &str, screen: &str, scale: f64) -> Rendered {
    let root = fixture_root(project);
    let assets = DiskAssets::new(root.join("design"));
    render_with_assets(project, screen, scale, &assets, None).unwrap()
}

fn render_with_asset_override(
    project: &str,
    screen: &str,
    path: &str,
    bytes: &[u8],
) -> std::result::Result<Rendered, ProtodactylError> {
    render_with_asset_override_background(project, screen, path, bytes, None)
}

fn render_with_asset_override_background(
    project: &str,
    screen: &str,
    path: &str,
    bytes: &[u8],
    background: Option<protodactyl_model::Color>,
) -> std::result::Result<Rendered, ProtodactylError> {
    let root = fixture_root(project);
    let assets = OverrideAssets {
        base: DiskAssets::new(root.join("design")),
        path: path.to_string(),
        bytes: Some(bytes.to_vec()),
    };
    render_with_assets(project, screen, 1.0, &assets, background)
}

fn render_with_missing_asset(
    project: &str,
    screen: &str,
    path: &str,
) -> std::result::Result<Rendered, ProtodactylError> {
    let root = fixture_root(project);
    let assets = OverrideAssets {
        base: DiskAssets::new(root.join("design")),
        path: path.to_string(),
        bytes: None,
    };
    render_with_assets(project, screen, 1.0, &assets, None)
}

fn rgba_png(pixel: [u8; 4]) -> Vec<u8> {
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, 1, 1);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&pixel).unwrap();
    }
    bytes
}

fn expect_error(result: std::result::Result<Rendered, ProtodactylError>) -> ProtodactylError {
    match result {
        Err(error) => error,
        Ok(_) => panic!("expected rendering to fail"),
    }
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

fn region_has_color_near_scaled(
    image: &Image,
    bounds: &LayoutBox,
    scale: f64,
    color: [u8; 3],
) -> bool {
    let x0 = (bounds.x * scale).floor().max(0.0) as u32;
    let y0 = (bounds.y * scale).floor().max(0.0) as u32;
    let x1 = ((bounds.x + bounds.w) * scale)
        .ceil()
        .min(f64::from(image.width)) as u32;
    let y1 = ((bounds.y + bounds.h) * scale)
        .ceil()
        .min(f64::from(image.height)) as u32;
    (y0..y1).any(|y| {
        (x0..x1).any(|x| {
            let p = pixel(image, x, y);
            p[3] > 200 && (0..3).all(|c| (i32::from(p[c]) - i32::from(color[c])).abs() <= 8)
        })
    })
}

#[test]
fn drop_shadow_darkens_below_card() {
    let r = render_fixture("render", "effects-cases", 1.0);
    let c = r.layout.find("raised").unwrap();
    let below = pixel(&r.image, (c.x + c.w / 2.0) as u32, (c.y + c.h + 3.0) as u32);
    assert!(below[3] > 0 && below[0] < 0xFF);
}

#[test]
fn icon_is_tinted() {
    let r = render_fixture("render", "effects-cases", 2.0);
    let i = r.layout.find("star").unwrap();
    assert!(region_has_color_near_scaled(
        &r.image,
        i,
        2.0,
        [0x25, 0x63, 0xEB]
    ));
}

#[test]
fn image_cover_fills_box() {
    let r = render_fixture("render", "effects-cases", 1.0);
    let p = r.layout.find("photo").unwrap();
    assert_eq!(
        pixel(&r.image, (p.x + 1.0) as u32, (p.y + 1.0) as u32)[3],
        0xFF
    );
}

#[test]
fn image_alpha_blends_over_background() {
    let r = render_with_asset_override_background(
        "render",
        "effects-cases",
        "assets/images/photo.png",
        &rgba_png([255, 0, 0, 128]),
        Some(protodactyl_model::Color {
            r: 0,
            g: 0,
            b: 255,
            a: 255,
        }),
    )
    .unwrap();
    let photo = r.layout.find("photo").unwrap();
    assert_eq!(
        pixel(&r.image, (photo.x + 1.0) as u32, (photo.y + 1.0) as u32),
        [128, 0, 127, 255]
    );
}

#[test]
fn corrupt_svg_names_file() {
    let err = expect_error(render_with_asset_override(
        "render",
        "effects-cases",
        "assets/icons/star.svg",
        b"not svg",
    ));
    assert_eq!(err.code, ErrorCode::ParseError);
    assert!(err.message.contains("assets/icons/star.svg"));
}

#[test]
fn inner_shadow_darkens_inside_card() {
    let r = render_fixture("render", "effects-cases", 1.0);
    let c = r.layout.find("inner").unwrap();
    let edge = pixel(&r.image, (c.x + c.w / 2.0) as u32, (c.y + 1.0) as u32);
    let center = pixel(&r.image, (c.x + c.w / 2.0) as u32, (c.y + c.h / 2.0) as u32);
    assert!(edge[0] < center[0]);
}

#[test]
fn positive_inner_shadow_spread_darkens_near_the_edge() {
    let r = render_fixture("render", "effects-cases", 1.0);
    let tight = r.layout.find("inner").unwrap();
    let spread = r.layout.find("inner-spread").unwrap();
    let tight_edge = pixel(
        &r.image,
        (tight.x + 1.0) as u32,
        (tight.y + tight.h / 2.0) as u32,
    );
    let spread_edge = pixel(
        &r.image,
        (spread.x + 1.0) as u32,
        (spread.y + spread.h / 2.0) as u32,
    );
    assert!(
        spread_edge[0] < tight_edge[0],
        "{spread_edge:?} was not darker than {tight_edge:?}"
    );
}

#[test]
fn layer_blur_spreads_pixels_past_node_bounds() {
    let r = render_fixture("render", "effects-cases", 1.0);
    let b = r.layout.find("layer-blur").unwrap();
    let outside = pixel(&r.image, (b.x - 1.0) as u32, (b.y + b.h / 2.0) as u32);
    assert!(outside[3] > 0 && outside[0] > 0);
}

#[test]
fn background_blur_blends_adjacent_backdrop_colors() {
    let r = render_fixture("render", "effects-cases", 1.0);
    let b = r.layout.find("background-blur").unwrap();
    let blended = pixel(&r.image, (b.x + 15.0) as u32, (b.y + b.h / 2.0) as u32);
    assert!(blended[0] > 0 && blended[2] > 0);
}

#[test]
fn image_paint_fit_respects_modes() {
    let r = render_fixture("render", "effects-cases", 1.0);
    let cover = r.layout.find("paint-cover").unwrap();
    let contain = r.layout.find("paint-contain").unwrap();
    let fill = r.layout.find("paint-fill").unwrap();
    assert_eq!(
        pixel(&r.image, (cover.x + 1.0) as u32, (cover.y + 1.0) as u32)[3],
        0xFF
    );
    assert_eq!(
        pixel(
            &r.image,
            (contain.x + 1.0) as u32,
            (contain.y + contain.h / 2.0) as u32
        )[3],
        0
    );
    assert_eq!(
        pixel(
            &r.image,
            (contain.x + contain.w / 2.0) as u32,
            (contain.y + contain.h / 2.0) as u32
        )[3],
        0xFF
    );
    assert_eq!(
        pixel(&r.image, (fill.x + 1.0) as u32, (fill.y + 1.0) as u32)[3],
        0xFF
    );
}

#[test]
fn vector_path_is_rendered_with_its_fill() {
    let r = render_fixture("render", "effects-cases", 1.0);
    let v = r.layout.find("vector").unwrap();
    assert!(region_has_color_near_scaled(
        &r.image,
        v,
        1.0,
        [0x16, 0xA3, 0x4A]
    ));
}

#[test]
fn vector_bounds_fit_and_preserve_unfilled_area() {
    let r = render_fixture("render", "effects-cases", 1.0);
    let vector = r.layout.find("vector").unwrap();
    assert_eq!(
        pixel(&r.image, (vector.x + 4.0) as u32, (vector.y + 4.0) as u32),
        [0x16, 0xA3, 0x4A, 0xFF]
    );
    assert_eq!(
        pixel(&r.image, (vector.x + 20.0) as u32, (vector.y + 20.0) as u32)[3],
        0
    );
}

#[test]
fn vector_stroke_only_keeps_its_center_transparent() {
    let r = render_fixture("render", "effects-cases", 1.0);
    let vector = r.layout.find("vector-stroke").unwrap();
    assert!(region_has_color_near_scaled(
        &r.image,
        vector,
        1.0,
        [0xEF, 0x44, 0x44]
    ));
    assert_eq!(
        pixel(
            &r.image,
            (vector.x + vector.w / 2.0) as u32,
            (vector.y + vector.h / 2.0) as u32
        )[3],
        0
    );
}

#[test]
fn vector_without_fill_or_stroke_defaults_to_black() {
    let r = render_fixture("render", "effects-cases", 1.0);
    let vector = r.layout.find("vector-default-fill").unwrap();
    assert_eq!(
        pixel(&r.image, (vector.x + 4.0) as u32, (vector.y + 4.0) as u32),
        [0, 0, 0, 255]
    );
}

#[test]
fn degenerate_vector_path_can_render_its_stroke() {
    let r = render_fixture("render", "effects-cases", 1.0);
    let vector = r.layout.find("vector-line-stroke").unwrap();
    assert_eq!(
        pixel(
            &r.image,
            (vector.x + vector.w / 2.0) as u32,
            (vector.y + vector.h / 2.0) as u32
        ),
        [0x7C, 0x3A, 0xED, 0xFF]
    );
}

#[test]
fn vector_stroke_alignment_controls_which_side_is_painted() {
    let r = render_fixture("render", "effects-cases", 1.0);
    let inside = r.layout.find("vector-stroke-inside").unwrap();
    let outside = r.layout.find("vector-stroke-outside").unwrap();
    let inside_edge = pixel(
        &r.image,
        inside.x as u32,
        (inside.y + inside.h / 2.0) as u32,
    );
    let outside_edge = pixel(
        &r.image,
        outside.x as u32,
        (outside.y + outside.h / 2.0) as u32,
    );
    assert!(
        outside_edge[3] > inside_edge[3],
        "{outside_edge:?} was not more outside than {inside_edge:?}"
    );
}

#[test]
fn vector_uses_linear_radial_and_image_fills() {
    let r = render_fixture("render", "effects-cases", 1.0);
    let linear = r.layout.find("vector-linear").unwrap();
    let left = pixel(
        &r.image,
        (linear.x + 7.0) as u32,
        (linear.y + linear.h / 2.0) as u32,
    );
    let right = pixel(
        &r.image,
        (linear.x + 17.0) as u32,
        (linear.y + linear.h / 2.0) as u32,
    );
    assert!(left[0] > left[2] && right[2] > right[0]);
    let radial = r.layout.find("vector-radial").unwrap();
    let center = pixel(
        &r.image,
        (radial.x + radial.w / 2.0) as u32,
        (radial.y + radial.h / 2.0) as u32,
    );
    let edge = pixel(
        &r.image,
        (radial.x + 7.0) as u32,
        (radial.y + radial.h / 2.0) as u32,
    );
    assert!(center[0] > edge[0]);
    let image = r.layout.find("vector-image").unwrap();
    assert_eq!(
        pixel(
            &r.image,
            (image.x + image.w / 2.0) as u32,
            (image.y + image.h / 2.0) as u32
        )[3],
        0xFF
    );
}

#[test]
fn invalid_vector_path_reports_node_id() {
    let root = fixture_root("render");
    let mut project = Project::load(&root).unwrap();
    project
        .screens
        .get_mut("effects-cases")
        .unwrap()
        .root
        .find_mut("vector")
        .unwrap()
        .src = Some("M 0 0 L 100".into());
    let assets = DiskAssets::new(root.join("design"));
    let result = render_screen(
        &project,
        &ScreenRef::parse("effects-cases").unwrap(),
        None,
        None,
        &assets,
        &RenderOptions::default(),
    );
    let error = match result {
        Err(error) => error,
        Ok(_) => panic!("invalid vector path unexpectedly rendered"),
    };
    assert_eq!(error.code, ErrorCode::ParseError);
    assert_eq!(error.message, "vector: invalid path data");
    project
        .screens
        .get_mut("effects-cases")
        .unwrap()
        .root
        .find_mut("vector")
        .unwrap()
        .src = Some("M 0 0 L 0 0".into());
    let error = match render_screen(
        &project,
        &ScreenRef::parse("effects-cases").unwrap(),
        None,
        None,
        &assets,
        &RenderOptions::default(),
    ) {
        Err(error) => error,
        Ok(_) => panic!("zero bounds vector path unexpectedly rendered"),
    };
    assert_eq!(error.code, ErrorCode::ParseError);
    assert_eq!(error.message, "vector: invalid path data");
}

#[test]
fn svg_external_image_href_is_ignored_with_memory_assets() {
    let root = fixture_root("render");
    let disk = DiskAssets::new(root.join("design"));
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let relative = format!("protodactyl-external-{nonce}.svg");
    let external = std::env::current_dir().unwrap().join(&relative);
    std::fs::write(
        &external,
        b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"24\" height=\"24\"><rect width=\"24\" height=\"24\" fill=\"#ff0000\"/></svg>",
    )
    .unwrap();
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"24\" height=\"24\"><image xlink:href=\"{relative}\" width=\"24\" height=\"24\"/></svg>"
    );
    let mut files = BTreeMap::new();
    files.insert("assets/icons/star.svg".into(), svg.into_bytes());
    files.insert(
        "assets/images/photo.png".into(),
        disk.read("assets/images/photo.png").unwrap(),
    );
    let assets = MemoryAssets::new(files);
    let result = render_with_assets("render", "effects-cases", 1.0, &assets, None);
    std::fs::remove_file(&external).unwrap();
    let r = result.unwrap();
    let icon = r.layout.find("star").unwrap();
    assert_eq!(
        pixel(
            &r.image,
            (icon.x + icon.w / 2.0) as u32,
            (icon.y + icon.h / 2.0) as u32
        )[3],
        0
    );
}

#[test]
fn missing_asset_reports_io_path() {
    let err = expect_error(render_with_missing_asset(
        "render",
        "effects-cases",
        "assets/images/photo.png",
    ));
    assert_eq!(err.code, ErrorCode::Io);
    assert_eq!(err.message, "cannot read assets/images/photo.png");
}

#[test]
fn corrupt_image_names_file() {
    let err = expect_error(render_with_asset_override(
        "render",
        "effects-cases",
        "assets/images/photo.png",
        b"not an image",
    ));
    assert_eq!(err.code, ErrorCode::ParseError);
    assert!(err.message.contains("assets/images/photo.png"));
}
