use std::path::Path;

use protodactyl_layout::layout_screen;
use protodactyl_model::{DiskAssets, ErrorCode, Project, ScreenRef, resolve_screen};
use protodactyl_render::{Image, RenderOptions, Rendered, render_screen, render_svg};
use protodactyl_text::FontSet;

fn root(project: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(project)
}

fn try_render(
    screen: &str,
    device: Option<&str>,
    opts: RenderOptions,
) -> protodactyl_model::Result<Rendered> {
    let root = root("render");
    let loaded = Project::load(&root).unwrap();
    let assets = DiskAssets::new(root.join("design"));
    render_screen(
        &loaded,
        &ScreenRef::parse(screen).unwrap(),
        None,
        device,
        &assets,
        &opts,
    )
}

fn render_basic_with(screen: &str, opts: RenderOptions) -> Rendered {
    try_render(screen, None, opts).unwrap()
}

fn svg_screen(screen: &str, opts: &RenderOptions) -> String {
    let root = root("render");
    let loaded = Project::load(&root).unwrap();
    let assets = DiskAssets::new(root.join("design"));
    let resolved = resolve_screen(&loaded, &ScreenRef::parse(screen).unwrap(), None, None).unwrap();
    let mut fonts = FontSet::from_project(&loaded.manifest, &assets).unwrap();
    let layout = layout_screen(&resolved, &mut fonts).unwrap();
    render_svg(&resolved, &layout, &mut fonts, &assets, opts).unwrap()
}

fn svg_basic(screen: &str) -> String {
    svg_screen(screen, &RenderOptions::default())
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

#[test]
fn frame_adds_bezel() {
    let r = render_basic_with(
        "login",
        RenderOptions {
            scale: 1.0,
            frame: true,
            ..Default::default()
        },
    );
    assert_eq!((r.image.width, r.image.height), (412 + 32, 915 + 32));
    assert_eq!(pixel(&r.image, 222, 2)[..3], [0x11, 0x11, 0x11]);
    assert_eq!(pixel(&r.image, 20, 2)[3], 0);
}

#[test]
fn frame_screen_corner_is_rounded_to_frame_radius() {
    let r = render_basic_with(
        "login",
        RenderOptions {
            frame: true,
            ..Default::default()
        },
    );
    assert_eq!(pixel(&r.image, 16, 16)[..3], [0x11, 0x11, 0x11]);
    assert_ne!(pixel(&r.image, 16 + 28, 16 + 28)[..3], [0x11, 0x11, 0x11]);
}

#[test]
fn frame_without_radius_keeps_square_screen_corner() {
    let r = try_render(
        "login",
        Some("small-android"),
        RenderOptions {
            frame: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!((r.image.width, r.image.height), (360 + 32, 640 + 32));
    assert_eq!(pixel(&r.image, 16, 300)[3], 255);
    assert_ne!(pixel(&r.image, 16, 300)[..3], [0x11, 0x11, 0x11]);
    assert_eq!(pixel(&r.image, 2, 2)[3], 0);
}

#[test]
fn system_ui_draws_status_bar_icons_only_when_enabled() {
    let on = render_basic_with(
        "login",
        RenderOptions {
            frame: true,
            system_ui: true,
            ..Default::default()
        },
    );
    let off = render_basic_with(
        "login",
        RenderOptions {
            frame: true,
            system_ui: false,
            ..Default::default()
        },
    );
    assert_ne!(on.image, off.image);
    let w = on.image.width;
    let differs = |x0: u32, x1: u32, y0: u32, y1: u32| {
        (y0..y1).any(|y| (x0..x1).any(|x| pixel(&on.image, x, y) != pixel(&off.image, x, y)))
    };
    assert!(differs(16, 120, 16, 16 + 24));
    assert!(differs(w - 120, w - 16, 16, 16 + 24));
    assert!(differs(150, 290, 16 + 915 - 24, 16 + 915));
    assert!(!differs(150, 290, 400, 500));
}

#[test]
fn frame_off_ignores_system_ui() {
    let a = render_basic_with(
        "login",
        RenderOptions {
            system_ui: true,
            ..Default::default()
        },
    );
    let b = render_basic_with(
        "login",
        RenderOptions {
            system_ui: false,
            ..Default::default()
        },
    );
    assert_eq!(a.image, b.image);
}

#[test]
fn framed_render_is_deterministic() {
    let opts = RenderOptions {
        frame: true,
        scale: 2.0,
        ..Default::default()
    };
    let a = render_basic_with("login", opts.clone());
    let b = render_basic_with("login", opts);
    assert_eq!(a.image, b.image);
}

#[test]
fn highlight_outlines_node() {
    let r = render_basic_with(
        "login",
        RenderOptions {
            scale: 1.0,
            highlight: Some("submit".into()),
            ..Default::default()
        },
    );
    let b = r.layout.find("submit").unwrap();
    let y = (b.y + b.h / 2.0) as u32;
    assert_eq!(pixel(&r.image, b.x as u32, y)[..3], [0x4C, 0x8D, 0xFF]);
    assert_eq!(pixel(&r.image, b.x as u32 + 1, y)[..3], [0x4C, 0x8D, 0xFF]);
    assert_ne!(pixel(&r.image, b.x as u32 + 2, y)[..3], [0x4C, 0x8D, 0xFF]);
    assert_ne!(pixel(&r.image, b.x as u32 - 1, y)[..3], [0x4C, 0x8D, 0xFF]);
}

#[test]
fn highlight_follows_frame_offset() {
    let r = render_basic_with(
        "login",
        RenderOptions {
            frame: true,
            highlight: Some("submit".into()),
            ..Default::default()
        },
    );
    let b = r.layout.find("submit").unwrap();
    let y = (b.y + b.h / 2.0) as u32 + 16;
    assert_eq!(pixel(&r.image, b.x as u32 + 16, y)[..3], [0x4C, 0x8D, 0xFF]);
}

#[test]
fn unknown_highlight_is_node_not_found() {
    let e = try_render(
        "login",
        None,
        RenderOptions {
            highlight: Some("nope".into()),
            ..Default::default()
        },
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::NodeNotFound);
    assert_eq!(e.message, "no node nope on this screen");
}

#[test]
fn svg_is_self_contained_and_stable() {
    let a = svg_basic("login");
    assert!(a.starts_with("<svg") && a.contains("viewBox=\"0 0 412 915\""));
    assert!(!a.contains("font-family"));
    assert_eq!(a, svg_basic("login"));
}

#[test]
fn svg_uses_paths_for_text_and_no_external_references() {
    let a = svg_basic("login");
    assert!(a.contains("<path"));
    assert!(a.contains("<rect"));
    assert!(!a.contains("href=\"http"));
    assert!(!a.contains("<text"));
}

#[test]
fn svg_covers_gradients_images_icons_and_effects() {
    let visual = svg_basic("visual-cases");
    assert!(visual.contains("<linearGradient"));
    assert!(visual.contains("<radialGradient"));
    assert_eq!(visual, svg_basic("visual-cases"));
    let effects = svg_basic("effects-cases");
    assert!(effects.contains("href=\"data:image/png;base64,"));
    assert!(effects.contains("<svg x="));
    assert!(effects.contains("<filter"));
    assert!(effects.contains("feGaussianBlur"));
    assert_eq!(effects, svg_basic("effects-cases"));
}

#[test]
fn svg_highlight_adds_outline_and_unknown_id_fails() {
    let opts = RenderOptions {
        highlight: Some("submit".into()),
        ..Default::default()
    };
    let with = svg_screen("login", &opts);
    assert!(with.contains("#4C8DFF"));
    assert!(!svg_basic("login").contains("#4C8DFF"));
    let root = root("render");
    let loaded = Project::load(&root).unwrap();
    let assets = DiskAssets::new(root.join("design"));
    let resolved =
        resolve_screen(&loaded, &ScreenRef::parse("login").unwrap(), None, None).unwrap();
    let mut fonts = FontSet::from_project(&loaded.manifest, &assets).unwrap();
    let layout = layout_screen(&resolved, &mut fonts).unwrap();
    let bad = RenderOptions {
        highlight: Some("nope".into()),
        ..Default::default()
    };
    let e = render_svg(&resolved, &layout, &mut fonts, &assets, &bad).unwrap_err();
    assert_eq!(e.code, ErrorCode::NodeNotFound);
}

#[test]
fn svg_output_parses_and_rasterises() {
    for screen in ["login", "visual-cases", "effects-cases"] {
        let svg = svg_basic(screen);
        let tree = resvg::usvg::Tree::from_str(&svg, &resvg::usvg::Options::default())
            .unwrap_or_else(|e| panic!("{screen}: {e}"));
        let mut pixmap =
            tiny_skia::Pixmap::new(tree.size().width() as u32, tree.size().height() as u32)
                .unwrap();
        resvg::render(
            &tree,
            tiny_skia::Transform::identity(),
            &mut pixmap.as_mut(),
        );
        assert!(pixmap.data().iter().any(|b| *b != 0), "{screen}");
    }
}

struct IconAssets {
    base: DiskAssets,
    icon: Vec<u8>,
}

impl protodactyl_model::Assets for IconAssets {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        if path == "assets/icons/star.svg" {
            Some(self.icon.clone())
        } else {
            self.base.read(path)
        }
    }
}

fn duplicate_resolved(node: &mut protodactyl_model::ResolvedNode, id: &str, copy: &str) {
    if let Some(at) = node.children.iter().position(|c| c.id == id) {
        let mut twin = node.children[at].clone();
        twin.id = copy.to_string();
        node.children.insert(at + 1, twin);
    }
    for child in &mut node.children {
        duplicate_resolved(child, id, copy);
    }
}

fn duplicate_layout(node: &mut protodactyl_layout::LayoutBox, id: &str, copy: &str) {
    if let Some(at) = node.children.iter().position(|c| c.id == id) {
        let mut twin = node.children[at].clone();
        twin.id = copy.to_string();
        node.children.insert(at + 1, twin);
    }
    for child in &mut node.children {
        duplicate_layout(child, id, copy);
    }
}

fn svg_with_icon(icon: &str, twin: bool) -> String {
    let root = root("render");
    let loaded = Project::load(&root).unwrap();
    let assets = IconAssets {
        base: DiskAssets::new(root.join("design")),
        icon: icon.as_bytes().to_vec(),
    };
    let mut resolved = resolve_screen(
        &loaded,
        &ScreenRef::parse("effects-cases").unwrap(),
        None,
        None,
    )
    .unwrap();
    let mut fonts = FontSet::from_project(&loaded.manifest, &assets).unwrap();
    let mut layout = layout_screen(&resolved, &mut fonts).unwrap();
    if twin {
        duplicate_resolved(&mut resolved.root, "star", "star2");
        duplicate_layout(&mut layout.root, "star", "star2");
    }
    render_svg(
        &resolved,
        &layout,
        &mut fonts,
        &assets,
        &RenderOptions::default(),
    )
    .unwrap()
}

const SHINE_ICON: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"24\" height=\"24\" viewBox=\"0 0 24 24\"><defs><linearGradient id=\"shine\"><stop offset=\"0\" stop-color=\"#ff0000\"/><stop offset=\"1\" stop-color=\"#0000ff\"/></linearGradient></defs><rect width=\"24\" height=\"24\" fill=\"url(#shine)\"/></svg>";

#[test]
fn icon_internal_ids_are_namespaced_per_icon() {
    let svg = svg_with_icon(SHINE_ICON, true);
    assert!(svg.contains("id=\"icon1-shine\""), "missing icon1");
    assert!(svg.contains("id=\"icon2-shine\""), "missing icon2");
    assert!(!svg.contains("id=\"shine\""));
    assert_eq!(svg, svg_with_icon(SHINE_ICON, true));
}

#[test]
fn icon_external_references_are_dropped_even_with_spaces() {
    let icon = "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"24\" height=\"24\" viewBox=\"0 0 24 24\"><image width=\"24\" height=\"24\" href = \"https://example.test/x.png\"/><image width=\"24\" height=\"24\" xlink:href\n=\n'https://example.test/y.png'/><rect width=\"4\" height=\"4\"/></svg>";
    let svg = svg_with_icon(icon, false);
    assert!(!svg.contains("https:"));
    assert!(!svg.contains("example.test"));
}

#[test]
fn icon_numbers_are_rounded_to_three_decimals() {
    let icon = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"24\" height=\"24\" viewBox=\"0 0 24 24\"><path d=\"M1.12345 2.12345 L10.98765 20.55555 L3.33333 7.77777 Z\" fill=\"#123456\"/></svg>";
    let svg = svg_with_icon(icon, false);
    let bytes = svg.as_bytes();
    let long = bytes
        .windows(5)
        .any(|w| w[0] == b'.' && w[1..].iter().all(u8::is_ascii_digit));
    assert!(!long);
    assert!(svg.contains("10.988") || svg.contains("10.987"));
}

#[test]
fn background_blur_emits_filter_and_still_rasterises() {
    let svg = svg_basic("effects-cases");
    assert!(svg.contains("<feGaussianBlur in=\"BackgroundImage\""));
    let at = svg.find("in=\"BackgroundImage\"").unwrap();
    let tail = &svg[at..];
    assert!(tail.contains("<feComposite"));
    assert!(tail.contains("<feMergeNode in=\"SourceGraphic\"/>"));
    let tree = resvg::usvg::Tree::from_str(&svg, &resvg::usvg::Options::default()).unwrap();
    let mut pixmap =
        tiny_skia::Pixmap::new(tree.size().width() as u32, tree.size().height() as u32).unwrap();
    resvg::render(
        &tree,
        tiny_skia::Transform::identity(),
        &mut pixmap.as_mut(),
    );
    assert!(pixmap.data().iter().any(|b| *b != 0));
}

fn differing_rows(a: &Image, b: &Image, x: u32, from: u32) -> Vec<u32> {
    (from..a.height)
        .filter(|y| pixel(a, x, *y) != pixel(b, x, *y))
        .collect()
}

fn nav_rows(device: Option<&str>) -> (Vec<u32>, u32) {
    let make = |system_ui| {
        try_render(
            "login",
            device,
            RenderOptions {
                frame: true,
                system_ui,
                ..Default::default()
            },
        )
        .unwrap()
    };
    let (on, off) = (make(true), make(false));
    let from = on.image.height - 16 - 34;
    (
        differing_rows(&on.image, &off.image, on.image.width / 2, from),
        on.image.height,
    )
}

#[test]
fn gesture_pill_is_centred_in_nav_bar_on_android() {
    let (rows, height) = nav_rows(None);
    let centre = f64::from(height) - 16.0 - 12.0;
    assert_eq!(rows.len(), 4, "{rows:?}");
    assert_eq!(f64::from(rows[0]), centre - 2.0);
    assert_eq!(f64::from(rows[3]), centre + 1.0);
}

#[test]
fn gesture_pill_is_centred_in_nav_bar_on_ios() {
    let (rows, height) = nav_rows(Some("iphone-15"));
    assert_eq!(rows.len(), 5, "{rows:?}");
    assert_eq!(rows[0], height - 16 - 13);
    assert_eq!(rows[4], height - 16 - 9);
}

#[test]
fn background_blur_std_deviation_matches_layer_blur_radius() {
    let svg = svg_basic("effects-cases");
    assert!(svg.contains("<feGaussianBlur in=\"BackgroundImage\" stdDeviation=\"4\""));
}

#[test]
fn svg_size_follows_scale_and_view_box_stays_in_layout_units() {
    let svg = svg_screen(
        "login",
        &RenderOptions {
            scale: 2.625,
            ..Default::default()
        },
    );
    let rendered = render_basic_with(
        "login",
        RenderOptions {
            scale: 2.625,
            ..Default::default()
        },
    );
    assert!(svg.contains(&format!(
        "width=\"{}\" height=\"{}\" viewBox=\"0 0 412 915\"",
        rendered.image.width, rendered.image.height
    )));
}

#[test]
fn svg_rejects_a_non_positive_scale() {
    let root = root("render");
    let loaded = Project::load(&root).unwrap();
    let assets = DiskAssets::new(root.join("design"));
    let resolved =
        resolve_screen(&loaded, &ScreenRef::parse("login").unwrap(), None, None).unwrap();
    let mut fonts = FontSet::from_project(&loaded.manifest, &assets).unwrap();
    let layout = layout_screen(&resolved, &mut fonts).unwrap();
    let error = render_svg(
        &resolved,
        &layout,
        &mut fonts,
        &assets,
        &RenderOptions {
            scale: 0.0,
            ..Default::default()
        },
    )
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidValue);
}
