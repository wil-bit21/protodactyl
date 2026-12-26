use std::path::Path;

use protodactyl_layout::layout_screen;
use protodactyl_model::{
    Cutout, DeviceProfile, Dim, DiskAssets, Paint, PlaceholderStyle, Platform, Project, Radius,
    ScreenRef, Size, SizeValue, State, StatusBarSetting, StatusBarStyle, resolve_screen,
};
use protodactyl_render::{
    RenderOptions, Rendered, encode_png, icon_cache_len, icon_raster_cache_len, parse_icon_svg,
    render_screen, render_svg,
};
use protodactyl_text::FontSet;

fn root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/render")
}

fn render(screen: &str, scale: f64) -> Rendered {
    let root = root();
    let loaded = Project::load(&root).unwrap();
    let assets = DiskAssets::new(root.join("design"));
    let opts = RenderOptions {
        scale,
        ..RenderOptions::default()
    };
    render_screen(
        &loaded,
        &ScreenRef::parse(screen).unwrap(),
        Some("light"),
        None,
        &assets,
        &opts,
    )
    .unwrap()
}

fn png(screen: &str, scale: f64) -> Vec<u8> {
    encode_png(&render(screen, scale).image)
}

fn pixel(rendered: &Rendered, x: u32, y: u32) -> [u8; 4] {
    let image = &rendered.image;
    let i = ((y * image.width + x) * 4) as usize;
    [
        image.rgba[i],
        image.rgba[i + 1],
        image.rgba[i + 2],
        image.rgba[i + 3],
    ]
}

fn box_pixels(rendered: &Rendered, id: &str, scale: f64) -> Vec<([u32; 2], [u8; 4])> {
    let found = rendered.layout.find(id).unwrap();
    let (x0, y0) = ((found.x * scale) as u32, (found.y * scale) as u32);
    let (w, h) = ((found.w * scale) as u32, (found.h * scale) as u32);
    let mut out = Vec::new();
    for y in y0..y0 + h {
        for x in x0..x0 + w {
            out.push(([x - x0, y - y0], pixel(rendered, x, y)));
        }
    }
    out
}

#[test]
fn every_bundled_icon_parses() {
    let names = protodactyl_icons::names();
    assert!(names.len() >= 1400);
    for name in names {
        let svg = protodactyl_icons::resolve(name).unwrap().svg();
        let (width, height) = parse_icon_svg(&svg).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!((width, height), (24.0, 24.0), "{name}");
    }
}

#[test]
fn icon_parse_is_cached() {
    assert_eq!(icon_cache_len(), 0);
    render("m10-icons", 2.0);
    let first = icon_cache_len();
    assert_eq!(first, 24);
    render("m10-icons", 2.0);
    assert_eq!(icon_cache_len(), first);
}

#[test]
fn icon_raster_is_cached() {
    assert_eq!(icon_raster_cache_len(), 0);
    let first_png = png("m10-icons", 2.0);
    let first = icon_raster_cache_len();
    assert!(first > 0 && first <= 31, "{first}");
    let second_png = png("m10-icons", 2.0);
    assert_eq!(icon_raster_cache_len(), first);
    assert_eq!(first_png, second_png);
}

#[test]
fn cached_draw_matches_cold_draw() {
    let cold = std::thread::spawn(|| png("m10-icons", 2.0)).join().unwrap();
    let warm = std::thread::spawn(|| {
        png("m10-icons", 2.0);
        png("m10-icons", 2.0)
    })
    .join()
    .unwrap();
    assert_eq!(cold, warm);
}

#[test]
fn raster_cache_is_bounded() {
    let mut peak = 0;
    let mut cleared = false;
    let mut previous = 0;
    for step in 0..30 {
        render("m10-icons", 0.3 + 0.05 * step as f64);
        let len = icon_raster_cache_len();
        assert!(len <= 512, "{len}");
        peak = peak.max(len);
        cleared |= len < previous;
        previous = len;
    }
    assert!(cleared, "cache never filled up (peak {peak})");
}

#[test]
fn icons_are_tinted_and_default_to_black() {
    let rendered = render("m10-icons", 2.0);
    let tinted = box_pixels(&rendered, "i01", 2.0);
    assert!(tinted.iter().any(|(_, p)| *p == [0xE8, 0x59, 0x0C, 0xFF]));
    let plain = box_pixels(&rendered, "plain", 2.0);
    assert!(plain.iter().any(|(_, p)| *p == [0, 0, 0, 0xFF]));
    assert!(plain.iter().all(|(_, p)| p[0] == p[1] && p[1] == p[2]));
}

#[test]
fn non_square_box_fits_and_centres_without_distortion() {
    let rendered = render("m10-icons", 2.0);
    let ink = |id: &str| -> Vec<[u32; 2]> {
        box_pixels(&rendered, id, 2.0)
            .into_iter()
            .filter(|(_, p)| *p != [0xE5, 0xE7, 0xEB, 0xFF])
            .map(|(at, _)| at)
            .collect()
    };
    let wide = ink("wide");
    assert!(!wide.is_empty());
    let found = rendered.layout.find("wide").unwrap();
    assert_eq!((found.w, found.h), (40.0, 24.0));
    assert!(wide.iter().all(|at| at[0] >= 15 && at[0] < 65), "{wide:?}");
    let tall = ink("tall");
    assert!(!tall.is_empty());
    assert!(tall.iter().all(|at| at[1] >= 15 && at[1] < 65));
}

#[test]
fn svg_export_inlines_tinted_groups() {
    let root = root();
    let loaded = Project::load(&root).unwrap();
    let assets = DiskAssets::new(root.join("design"));
    let resolved =
        resolve_screen(&loaded, &ScreenRef::parse("m10-icons").unwrap(), None, None).unwrap();
    let mut fonts = FontSet::from_project(&loaded.manifest, &assets).unwrap();
    let layout = layout_screen(&resolved, &mut fonts).unwrap();
    let svg = render_svg(
        &resolved,
        &layout,
        &mut fonts,
        &assets,
        &RenderOptions::default(),
    )
    .unwrap();
    assert!(!svg.contains("currentColor"));
    assert!(!svg.contains("<image"));
    assert_eq!(svg.matches("<g").count(), 31, "one group per icon node");
    assert!(svg.contains("stroke=\"#E8590C\""));
    assert!(svg.contains("stroke=\"#1F2937\""));
    assert!(svg.contains("stroke=\"#000000\""));
    let small = svg.matches("scale(0.667)").count();
    let large = svg.matches("scale(1.333)").count();
    assert_eq!((small, large), (1, 1));
}

use protodactyl_render::placeholder::{
    PALETTES, geometry, placeholder_raster_cache_len, seed_hash, sin_cos_degrees,
};

#[allow(clippy::approx_constant)]
const DIRECTIONS: [(f64, f64); 140] = [
    (0.3420201433256687, 0.9396926207859084),
    (0.35836794954530027, 0.9335804264972017),
    (0.374606593415912, 0.9271838545667874),
    (0.39073112848927377, 0.9205048534524404),
    (0.4067366430758002, 0.9135454576426009),
    (0.42261826174069944, 0.9063077870366499),
    (0.4383711467890774, 0.898794046299167),
    (0.45399049973954675, 0.8910065241883679),
    (0.4694715627858908, 0.882947592858927),
    (0.48480962024633706, 0.8746197071393957),
    (0.49999999999999994, 0.8660254037844387),
    (0.5150380749100542, 0.8571673007021123),
    (0.5299192642332049, 0.848048096156426),
    (0.5446390350150271, 0.838670567945424),
    (0.5591929034707469, 0.8290375725550417),
    (0.573576436351046, 0.8191520442889918),
    (0.5877852522924731, 0.8090169943749475),
    (0.6018150231520483, 0.7986355100472928),
    (0.6156614753256583, 0.7880107536067219),
    (0.6293203910498374, 0.7771459614569709),
    (0.6427876096865393, 0.766044443118978),
    (0.6560590289905073, 0.754709580222772),
    (0.6691306063588582, 0.7431448254773942),
    (0.6819983600624985, 0.7313537016191705),
    (0.6946583704589973, 0.7193398003386512),
    (0.7071067811865476, 0.7071067811865476),
    (0.7193398003386512, 0.6946583704589973),
    (0.7313537016191705, 0.6819983600624985),
    (0.7431448254773942, 0.6691306063588582),
    (0.754709580222772, 0.6560590289905073),
    (0.766044443118978, 0.6427876096865394),
    (0.7771459614569709, 0.6293203910498375),
    (0.788010753606722, 0.6156614753256583),
    (0.7986355100472928, 0.6018150231520484),
    (0.8090169943749475, 0.5877852522924731),
    (0.8191520442889918, 0.573576436351046),
    (0.8290375725550417, 0.5591929034707468),
    (0.838670567945424, 0.5446390350150271),
    (0.8480480961564261, 0.5299192642332049),
    (0.8571673007021123, 0.5150380749100542),
    (0.8660254037844386, 0.5000000000000001),
    (0.8746197071393957, 0.4848096202463371),
    (0.8829475928589269, 0.46947156278589086),
    (0.8910065241883678, 0.4539904997395468),
    (0.898794046299167, 0.43837114678907746),
    (0.9063077870366499, 0.42261826174069944),
    (0.9135454576426009, 0.4067366430758002),
    (0.9205048534524404, 0.3907311284892737),
    (0.9271838545667874, 0.37460659341591196),
    (0.9335804264972017, 0.3583679495453004),
    (0.9396926207859083, 0.3420201433256688),
    (0.9455185755993167, 0.32556815445715676),
    (0.9510565162951535, 0.30901699437494745),
    (0.9563047559630354, 0.29237170472273677),
    (0.9612616959383189, 0.27563735581699916),
    (0.9659258262890683, 0.25881904510252074),
    (0.9702957262759965, 0.24192189559966767),
    (0.9743700647852352, 0.22495105434386492),
    (0.9781476007338056, 0.20791169081775945),
    (0.981627183447664, 0.19080899537654492),
    (0.984807753012208, 0.17364817766693041),
    (0.9876883405951378, 0.15643446504023092),
    (0.9902680687415704, 0.13917310096006547),
    (0.992546151641322, 0.12186934340514749),
    (0.9945218953682733, 0.10452846326765346),
    (0.9961946980917455, 0.08715574274765814),
    (0.9975640502598242, 0.06975647374412523),
    (0.9986295347545738, 0.052335956242943966),
    (0.9993908270190958, 0.03489949670250108),
    (0.9998476951563913, 0.0174524064372836),
    (1.0, 6.123233995736766e-17),
    (0.9998476951563913, -0.017452406437283477),
    (0.9993908270190958, -0.034899496702500955),
    (0.9986295347545738, -0.05233595624294384),
    (0.9975640502598242, -0.06975647374412533),
    (0.9961946980917455, -0.08715574274765824),
    (0.9945218953682733, -0.10452846326765355),
    (0.9925461516413221, -0.12186934340514737),
    (0.9902680687415704, -0.13917310096006535),
    (0.9876883405951378, -0.1564344650402308),
    (0.984807753012208, -0.1736481776669303),
    (0.981627183447664, -0.1908089953765448),
    (0.9781476007338057, -0.20791169081775934),
    (0.9743700647852352, -0.22495105434386503),
    (0.9702957262759965, -0.24192189559966779),
    (0.9659258262890683, -0.25881904510252085),
    (0.9612616959383189, -0.27563735581699905),
    (0.9563047559630355, -0.29237170472273666),
    (0.9510565162951536, -0.30901699437494734),
    (0.9455185755993168, -0.32556815445715664),
    (0.9396926207859084, -0.3420201433256687),
    (0.9335804264972017, -0.35836794954530027),
    (0.9271838545667874, -0.37460659341591207),
    (0.9205048534524403, -0.3907311284892738),
    (0.9135454576426009, -0.40673664307580026),
    (0.90630778703665, -0.42261826174069933),
    (0.8987940462991669, -0.4383711467890775),
    (0.8910065241883679, -0.45399049973954675),
    (0.8829475928589269, -0.4694715627858909),
    (0.8746197071393959, -0.484809620246337),
    (0.8660254037844387, -0.4999999999999998),
    (0.8571673007021123, -0.5150380749100543),
    (0.8480480961564261, -0.5299192642332048),
    (0.838670567945424, -0.5446390350150271),
    (0.8290375725550417, -0.5591929034707467),
    (0.8191520442889917, -0.5735764363510462),
    (0.8090169943749475, -0.587785252292473),
    (0.7986355100472927, -0.6018150231520484),
    (0.788010753606722, -0.6156614753256583),
    (0.777145961456971, -0.6293203910498373),
    (0.766044443118978, -0.6427876096865394),
    (0.7547095802227721, -0.6560590289905072),
    (0.7431448254773942, -0.6691306063588582),
    (0.7313537016191706, -0.6819983600624984),
    (0.7193398003386511, -0.6946583704589974),
    (0.7071067811865476, -0.7071067811865475),
    (0.6946583704589971, -0.7193398003386513),
    (0.6819983600624985, -0.7313537016191705),
    (0.6691306063588583, -0.7431448254773941),
    (0.6560590289905073, -0.754709580222772),
    (0.6427876096865395, -0.7660444431189779),
    (0.6293203910498374, -0.7771459614569709),
    (0.6156614753256584, -0.7880107536067219),
    (0.6018150231520482, -0.7986355100472929),
    (0.5877852522924732, -0.8090169943749473),
    (0.5735764363510459, -0.8191520442889919),
    (0.5591929034707469, -0.8290375725550416),
    (0.5446390350150273, -0.8386705679454239),
    (0.5299192642332049, -0.848048096156426),
    (0.5150380749100544, -0.8571673007021122),
    (0.49999999999999994, -0.8660254037844387),
    (0.48480962024633717, -0.8746197071393957),
    (0.4694715627858907, -0.882947592858927),
    (0.45399049973954686, -0.8910065241883678),
    (0.4383711467890773, -0.898794046299167),
    (0.4226182617406995, -0.9063077870366499),
    (0.40673664307580043, -0.9135454576426008),
    (0.39073112848927377, -0.9205048534524404),
    (0.37460659341591224, -0.9271838545667873),
    (0.3583679495453002, -0.9335804264972017),
];

fn patched(edit: impl FnOnce(&mut protodactyl_model::Node), id: &str) -> Project {
    let mut project = Project::load(&root()).unwrap();
    let screen = project.screens.get_mut("m10-images").unwrap();
    edit(screen.root.find_mut(id).unwrap());
    project
}

fn render_project(project: &Project, scale: f64) -> Rendered {
    let assets = DiskAssets::new(root().join("design"));
    render_screen(
        project,
        &ScreenRef::parse("m10-images").unwrap(),
        Some("light"),
        None,
        &assets,
        &RenderOptions {
            scale,
            ..RenderOptions::default()
        },
    )
    .unwrap()
}

#[test]
fn seed_hash_is_fnv1a() {
    assert_eq!(seed_hash("burger"), 0x1d222149d5d78070);
    assert_eq!(seed_hash("pizza"), 0x658f4765b35947c5);
    assert_eq!(seed_hash(""), 0xcbf29ce484222325);
}

#[test]
fn placeholder_geometry_from_seed() {
    let g = geometry(seed_hash("burger"));
    assert_eq!(g.palette, 0);
    assert_eq!(g.angle, 140.0);
    let expected = [
        (0.7402, 0.2406, 0.4598),
        (0.7347, 0.2433, 0.4755),
        (0.3504, 0.2296, 0.5608),
    ];
    for (blob, want) in g.blobs.iter().zip(expected) {
        assert!((blob.0 - want.0).abs() < 1e-4, "{blob:?} {want:?}");
        assert!((blob.1 - want.1).abs() < 1e-4, "{blob:?} {want:?}");
        assert!((blob.2 - want.2).abs() < 1e-4, "{blob:?} {want:?}");
    }
    assert_eq!(geometry(seed_hash("pizza")).palette, 1);
}

#[test]
fn palettes_match_the_spec_order() {
    assert_eq!(PALETTES.len(), 12);
    assert_eq!(PALETTES[0].from.to_hex(), "#7A3E1D");
    assert_eq!(PALETTES[0].to.to_hex(), "#E0A25A");
    assert_eq!(PALETTES[0].highlight.to_hex(), "#FFD8A8");
    assert_eq!(PALETTES[11].from.to_hex(), "#1D2B53");
    assert_eq!(PALETTES[11].to.to_hex(), "#7E57C2");
    assert_eq!(PALETTES[11].highlight.to_hex(), "#D9CCFF");
}

#[test]
fn gradient_directions_are_pinned_for_every_angle() {
    for (i, (sin, cos)) in DIRECTIONS.iter().enumerate() {
        let angle = 20 + i as u32;
        let (got_sin, got_cos) = sin_cos_degrees(angle);
        assert!(
            (got_sin - sin).abs() < 1e-14,
            "sin {angle}: {got_sin} {sin}"
        );
        assert!(
            (got_cos - cos).abs() < 1e-14,
            "cos {angle}: {got_cos} {cos}"
        );
    }
}

#[test]
fn same_seed_same_pixels_different_seed_differs() {
    let first = render("m10-images", 2.0);
    let second = render("m10-images", 2.0);
    assert_eq!(first.image.rgba, second.image.rgba);
    let strip = |rendered: &Rendered, id: &str| {
        box_pixels(rendered, id, 2.0)
            .into_iter()
            .map(|(_, p)| p)
            .collect::<Vec<_>>()
    };
    assert_ne!(strip(&first, "pizza"), strip(&first, "salad"));
    let same = render_project(
        &patched(
            |node| {
                node.fill = Some(Paint::Placeholder {
                    seed: "pizza".to_string(),
                    label: None,
                    style: PlaceholderStyle::Photo,
                })
            },
            "salad",
        ),
        2.0,
    );
    let worst = strip(&same, "pizza")
        .iter()
        .zip(strip(&same, "salad"))
        .flat_map(|(a, b)| a.iter().zip(b).map(|(a, b)| a.abs_diff(b)))
        .max()
        .unwrap();
    assert!(worst <= 2, "{worst}");
    let other = strip(&first, "pizza")
        .iter()
        .zip(strip(&first, "salad"))
        .flat_map(|(a, b)| a.iter().zip(b).map(|(a, b)| a.abs_diff(b)))
        .max()
        .unwrap();
    assert!(other > 30, "{other}");
}

#[test]
fn placeholder_is_not_flat_and_stays_in_its_shape() {
    let rendered = render("m10-images", 2.0);
    let pixels = box_pixels(&rendered, "pizza", 2.0);
    let distinct: std::collections::BTreeSet<_> = pixels.iter().map(|(_, p)| *p).collect();
    assert!(distinct.len() > 200, "{}", distinct.len());
    let corner = pixel(
        &rendered,
        (rendered.layout.find("pizza").unwrap().x * 2.0) as u32,
        (rendered.layout.find("pizza").unwrap().y * 2.0) as u32,
    );
    assert_eq!(corner[3], 0xFF);
    assert_ne!(corner, [0x7A, 0x3E, 0x1D, 0xFF]);
}

fn differing_rows(with: &Rendered, without: &Rendered, id: &str, scale: f64) -> Vec<u32> {
    let found = with.layout.find(id).unwrap();
    let top = ((found.y - 6.0) * scale) as u32;
    let bottom = ((found.y + found.h + 6.0) * scale) as u32;
    let left = ((found.x - 2.0) * scale) as u32;
    let right = ((found.x + found.w + 2.0) * scale) as u32;
    let mut rows = std::collections::BTreeSet::new();
    for y in top..bottom {
        for x in left..right {
            if pixel(with, x, y) != pixel(without, x, y) {
                rows.insert(y);
            }
        }
    }
    rows.into_iter().collect()
}

#[test]
fn underline_draws_below_baseline() {
    for scale in [1.0, 2.0] {
        let plain = render_project(&patched(|n| n.text_decoration = None, "all"), scale);
        let decorated = render_project(&patched(|_| {}, "all"), scale);
        let found = decorated.layout.find("all").unwrap();
        let baseline =
            ((found.y + found.text.as_ref().unwrap().lines[0].baseline) * scale).round() as u32;
        let rows = differing_rows(&decorated, &plain, "all", scale);
        assert!(!rows.is_empty(), "scale {scale}");
        assert!(
            rows.iter().all(|row| *row >= baseline),
            "scale {scale}: {rows:?} baseline {baseline}"
        );
        assert!(
            rows.iter().any(|row| *row > baseline),
            "scale {scale}: {rows:?}"
        );
        assert!(
            rows.len() <= (2.0 * scale) as usize + 1,
            "scale {scale}: {rows:?}"
        );
    }
}

#[test]
fn underline_at_1x_is_one_crisp_row() {
    let plain = render_project(&patched(|n| n.text_decoration = None, "all"), 1.0);
    let decorated = render_project(&patched(|_| {}, "all"), 1.0);
    let rows = differing_rows(&decorated, &plain, "all", 1.0);
    assert_eq!(rows.len(), 1, "{rows:?}");
    let found = decorated.layout.find("all").unwrap();
    let y = rows[0];
    let inked: Vec<u32> = (0..decorated.image.width)
        .filter(|x| pixel(&decorated, *x, y) != pixel(&plain, *x, y))
        .collect();
    let colour = pixel(&decorated, inked[0], y);
    assert!(inked.iter().all(|x| pixel(&decorated, *x, y) == colour));
    assert_eq!(colour, [0x25, 0x63, 0xEB, 0xFF]);
    let ink = found.text.as_ref().unwrap().lines[0].ink_right;
    let span = (inked[inked.len() - 1] - inked[0] + 1) as f64;
    assert!((span - ink).abs() <= 1.5, "span {span} ink {ink}");
}

#[test]
fn line_through_crosses_at_mid_x_height() {
    let plain = render_project(&patched(|n| n.text_decoration = None, "was"), 2.0);
    let decorated = render_project(&patched(|_| {}, "was"), 2.0);
    let found = decorated.layout.find("was").unwrap();
    let baseline =
        ((found.y + found.text.as_ref().unwrap().lines[0].baseline) * 2.0).round() as u32;
    let rows = differing_rows(&decorated, &plain, "was", 2.0);
    assert!(!rows.is_empty());
    assert!(
        rows.iter().all(|row| *row < baseline),
        "{rows:?} {baseline}"
    );
    let middle = rows.iter().sum::<u32>() as f64 / rows.len() as f64;
    let height = baseline as f64 - middle;
    assert!(height > 4.0 && height < 12.0, "{height}");
}

#[test]
fn decorations_follow_wrapped_centred_and_right_aligned_lines() {
    let rendered = render("m10-images", 2.0);
    for id in ["wrapped", "centred", "right", "cut"] {
        let found = rendered.layout.find(id).unwrap();
        let text = found.text.as_ref().unwrap();
        let lines = if id == "wrapped" { 2 } else { 1 };
        assert!(text.lines.len() >= lines, "{id}");
        for line in &text.lines {
            assert!(line.ink_right > line.ink_left, "{id}");
            assert!(line.ink_right <= found.w + 0.01, "{id}");
        }
    }
    let centred = rendered
        .layout
        .find("centred")
        .unwrap()
        .text
        .as_ref()
        .unwrap()
        .lines[0]
        .clone();
    assert!(centred.ink_left > 20.0, "{centred:?}");
    let right = rendered
        .layout
        .find("right")
        .unwrap()
        .text
        .as_ref()
        .unwrap()
        .lines[0]
        .clone();
    assert!(right.ink_left > centred.ink_left - 40.0);
    assert!((right.ink_right - 240.0).abs() < 1.0, "{right:?}");
    let wrapped = &rendered
        .layout
        .find("wrapped")
        .unwrap()
        .text
        .as_ref()
        .unwrap()
        .lines;
    assert!(wrapped[1].ink_right < wrapped[0].ink_right);
}

#[test]
fn image_fit_contain_letterboxes() {
    let contain = render("m10-images", 2.0);
    let found = contain.layout.find("photo").unwrap();
    let (x0, y0) = ((found.x * 2.0) as u32, (found.y * 2.0) as u32);
    let bar = [0xE5, 0xE7, 0xEB, 0xFF];
    assert_eq!(pixel(&contain, x0 + 4, y0 + 80), bar);
    assert_eq!(pixel(&contain, x0 + 235, y0 + 80), bar);
    assert_ne!(pixel(&contain, x0 + 120, y0 + 80), bar);
    let cover = render_project(&patched(|n| n.fit = None, "photo"), 2.0);
    assert_ne!(pixel(&cover, x0 + 4, y0 + 80), bar);
    assert_ne!(pixel(&cover, x0 + 235, y0 + 80), bar);
    let fill = render_project(
        &patched(|n| n.fit = Some(protodactyl_model::ImageFit::Fill), "photo"),
        2.0,
    );
    assert_ne!(pixel(&fill, x0 + 4, y0 + 80), bar);
    assert_ne!(pixel(&fill, x0 + 4, y0 + 4), bar);
}

#[test]
fn image_node_placeholder_src_matches_the_fill_form() {
    let by_src = render("m10-images", 2.0);
    let by_fill = render_project(
        &patched(
            |node| {
                node.src = None;
                node.fill = Some(Paint::Placeholder {
                    seed: "thumb".to_string(),
                    label: None,
                    style: PlaceholderStyle::Photo,
                })
            },
            "thumb",
        ),
        2.0,
    );
    assert_eq!(by_src.image.rgba, by_fill.image.rgba);
}

#[test]
fn placeholder_svg_export_has_gradients_label_and_decoration_lines() {
    let root = root();
    let loaded = Project::load(&root).unwrap();
    let assets = DiskAssets::new(root.join("design"));
    let resolved = resolve_screen(
        &loaded,
        &ScreenRef::parse("m10-images").unwrap(),
        None,
        None,
    )
    .unwrap();
    let mut fonts = FontSet::from_project(&loaded.manifest, &assets).unwrap();
    let layout = layout_screen(&resolved, &mut fonts).unwrap();
    let svg = render_svg(
        &resolved,
        &layout,
        &mut fonts,
        &assets,
        &RenderOptions::default(),
    )
    .unwrap();
    assert!(svg.contains("linearGradient"));
    assert!(svg.contains("radialGradient"));
    assert!(svg.contains("Smash Burger"));
    assert!(svg.contains("<line"));
    assert!(!svg.contains("<image href=\"placeholder"));
    let again = render_svg(
        &resolved,
        &layout,
        &mut fonts,
        &assets,
        &RenderOptions::default(),
    )
    .unwrap();
    assert_eq!(svg, again);
}

#[test]
fn placeholder_raster_is_cached() {
    let before = placeholder_raster_cache_len();
    let first = png("m10-images", 2.0);
    let len = placeholder_raster_cache_len();
    assert!(len >= before + 4, "{len}");
    let second = png("m10-images", 2.0);
    assert_eq!(placeholder_raster_cache_len(), len);
    assert_eq!(first, second);
}

#[test]
fn cached_placeholders_match_cold_draw() {
    let cold = std::thread::spawn(|| png("m10-images", 2.0))
        .join()
        .unwrap();
    let warm = std::thread::spawn(|| {
        png("m10-images", 2.0);
        png("m10-images", 2.0)
    })
    .join()
    .unwrap();
    assert_eq!(cold, warm);
    let golden =
        std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/m10-images@2x.png"))
            .unwrap();
    let warm = protodactyl_render::decode_png(&warm).unwrap();
    let golden = protodactyl_render::decode_png(&golden).unwrap();
    assert_eq!((warm.width, warm.height), (golden.width, golden.height));
    assert!(
        warm.rgba == golden.rgba,
        "warm draw differs from the golden pixels"
    );
}

fn salad_with(edit: impl FnOnce(&mut protodactyl_model::Node)) -> (Rendered, usize) {
    render_project(&patched(|_| {}, "salad"), 2.0);
    let before = placeholder_raster_cache_len();
    let rendered = render_project(&patched(edit, "salad"), 2.0);
    (rendered, placeholder_raster_cache_len() - before)
}

fn salad_strip(rendered: &Rendered) -> Vec<[u8; 4]> {
    box_pixels(rendered, "salad", 2.0)
        .into_iter()
        .map(|(_, p)| p)
        .collect()
}

#[test]
fn placeholders_differing_in_one_input_get_their_own_entries() {
    let base = salad_strip(&render_project(&patched(|_| {}, "salad"), 2.0));
    type Edit = Box<dyn FnOnce(&mut protodactyl_model::Node)>;
    let variants: Vec<(&str, Edit)> = vec![
        (
            "label",
            Box::new(|n| {
                n.fill = Some(Paint::Placeholder {
                    seed: "salad".to_string(),
                    label: Some("Green Salad".to_string()),
                    style: PlaceholderStyle::Photo,
                })
            }),
        ),
        (
            "style",
            Box::new(|n| {
                n.fill = Some(Paint::Placeholder {
                    seed: "salad".to_string(),
                    label: None,
                    style: PlaceholderStyle::Avatar,
                })
            }),
        ),
        (
            "radii",
            Box::new(|n| {
                n.radius = Some(Radius::Corners([
                    Dim::Px(2.0),
                    Dim::Px(30.0),
                    Dim::Px(2.0),
                    Dim::Px(30.0),
                ]))
            }),
        ),
        (
            "size",
            Box::new(|n| {
                n.size = Some(Size {
                    w: Some(SizeValue::Px(150.0)),
                    h: Some(SizeValue::Px(110.0)),
                    ..Size::default()
                })
            }),
        ),
    ];
    for (name, edit) in variants {
        let (rendered, added) = salad_with(edit);
        assert_eq!(added, 1, "{name}");
        let strip = salad_strip(&rendered);
        assert!(strip.len() != base.len() || strip != base, "{name}");
    }
}

fn project_at(name: &str) -> (Project, DiskAssets) {
    let base = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(name);
    (
        Project::load(&base).unwrap(),
        DiskAssets::new(base.join("design")),
    )
}

fn framed(
    project: &Project,
    assets: &DiskAssets,
    screen: &str,
    mode: &str,
    device: Option<&str>,
    scale: f64,
) -> Rendered {
    render_screen(
        project,
        &ScreenRef::parse(screen).unwrap(),
        Some(mode),
        device,
        assets,
        &RenderOptions {
            scale,
            frame: true,
            system_ui: true,
            ..RenderOptions::default()
        },
    )
    .unwrap()
}

fn luma(p: [u8; 4]) -> u32 {
    (2126 * u32::from(p[0]) + 7152 * u32::from(p[1]) + 722 * u32::from(p[2])) / 10_000
}

fn count_in(
    rendered: &Rendered,
    x: std::ops::Range<u32>,
    y: std::ops::Range<u32>,
    test: impl Fn([u8; 4]) -> bool,
) -> usize {
    let mut n = 0;
    for yy in y {
        for xx in x.clone() {
            if test(pixel(rendered, xx, yy)) {
                n += 1;
            }
        }
    }
    n
}

fn set_status_bar(project: &mut Project, screen: &str, style: StatusBarStyle) {
    project.screens.get_mut(screen).unwrap().status_bar = Some(StatusBarSetting::Style(style));
}

#[test]
fn status_bar_style_sets_glyph_ink() {
    let (mut project, assets) = project_at("basic");
    set_status_bar(&mut project, "login", StatusBarStyle::DarkContent);
    let dark = framed(&project, &assets, "login", "light", None, 1.0);
    set_status_bar(&mut project, "login", StatusBarStyle::LightContent);
    let light = framed(&project, &assets, "login", "light", None, 1.0);
    let dim = |p: [u8; 4]| luma(p) < 64;
    assert!(count_in(&dark, 32..66, 20..40, dim) > 20);
    assert_eq!(count_in(&light, 32..66, 20..40, dim), 0);
}

#[test]
fn pixel8_frame_has_punch_hole() {
    let (project, assets) = project_at("basic");
    let r = framed(&project, &assets, "login", "light", None, 1.0);
    assert_eq!(pixel(&r, 16 + 206, 16 + 12), [0, 0, 0, 255]);
    assert_ne!(pixel(&r, 16 + 206, 16 + 20), [0, 0, 0, 255]);
    assert_ne!(pixel(&r, 16 + 206 + 8, 16 + 12), [0, 0, 0, 255]);
}

#[test]
fn iphone15_frame_has_island() {
    let (project, assets) = project_at("render");
    let r = framed(&project, &assets, "frame-ios", "light", None, 1.0);
    assert_eq!(pixel(&r, 16 + 196, 16 + 29), [0, 0, 0, 255]);
}

#[test]
fn island_is_125_by_37_and_scales_to_250_by_74_at_2x() {
    let (project, assets) = project_at("render");
    let r = framed(&project, &assets, "frame-ios", "light", None, 2.0);
    let black = |x, y| pixel(&r, x, y) == [0, 0, 0, 255];
    let mid_y = 32 + 59;
    assert!(!black(32 + 267, mid_y));
    assert!(black(32 + 268, mid_y));
    assert!(black(32 + 517, mid_y));
    assert!(!black(32 + 518, mid_y));
    let mid_x = 32 + 393;
    assert!(!black(mid_x, 32 + 21));
    assert!(black(mid_x, 32 + 22));
    assert!(black(mid_x, 32 + 95));
    assert!(!black(mid_x, 32 + 96));
}

#[test]
fn buttons_nav_draws_three_glyphs() {
    let (project, assets) = project_at("render");
    let r = framed(&project, &assets, "frame-buttons", "light", None, 1.0);
    let ink = |p: [u8; 4]| luma(p) < 96;
    for centre in [90u32, 180, 270] {
        let x0 = 16 + centre - 12;
        assert!(
            count_in(&r, x0..x0 + 25, 16 + 592..16 + 640, ink) > 10,
            "{centre}"
        );
    }
    assert_eq!(
        count_in(
            &r,
            16 + 135 - 12..16 + 135 + 13,
            16 + 592..16 + 640,
            |p| luma(p) < 200
        ),
        0
    );
}

#[test]
fn android_status_bar_draws_time_and_three_right_glyphs() {
    let (mut project, assets) = project_at("basic");
    set_status_bar(&mut project, "login", StatusBarStyle::DarkContent);
    let r = framed(&project, &assets, "login", "light", None, 1.0);
    let ink = |p: [u8; 4]| luma(p) < 96;
    assert!(count_in(&r, 32..64, 16..40, ink) > 20);
    assert!(count_in(&r, 16 + 389..16 + 396, 16 + 5..16 + 19, ink) > 20);
    assert!(count_in(&r, 16 + 367..16 + 383, 16 + 4..16 + 20, ink) > 20);
    assert!(count_in(&r, 16 + 349..16 + 362, 16 + 4..16 + 20, ink) > 20);
    assert_eq!(count_in(&r, 16 + 100..16 + 200, 16..40, ink), 0);
}

fn project_with_notch() -> (Project, DiskAssets) {
    let (mut project, assets) = project_at("render");
    project.manifest.devices.push(DeviceProfile {
        id: "notched".to_string(),
        width: 300.0,
        height: 640.0,
        density: 2.0,
        platform: Platform::Ios,
        safe_area: [34.0, 0.0, 20.0, 0.0],
        status_bar: 34.0,
        nav_bar: 20.0,
        frame_radius: None,
        cutout: Some(Cutout::Notch),
        nav_style: None,
    });
    (project, assets)
}

#[test]
fn notch_cutout_draws_a_plain_centred_notch() {
    let (project, assets) = project_with_notch();
    let r = framed(
        &project,
        &assets,
        "frame-ios",
        "light",
        Some("notched"),
        1.0,
    );
    let black = |x, y| pixel(&r, x, y) == [0, 0, 0, 255];
    assert!(black(16 + 150, 16 + 2));
    assert!(black(16 + 150, 16 + 20));
    assert!(black(16 + 80, 16 + 2));
    assert!(black(16 + 219, 16 + 2));
    assert!(!black(16 + 150, 16 + 30));
    assert!(!black(16 + 60, 16 + 2));
    assert!(!black(16 + 240, 16 + 2));
}

#[test]
fn nav_style_none_draws_nothing_at_the_bottom() {
    let (project, assets) = project_at("render");
    let with = framed(
        &project,
        &assets,
        "frame-ios",
        "light",
        Some("iphone-se"),
        1.0,
    );
    let without = render_screen(
        &project,
        &ScreenRef::parse("frame-ios").unwrap(),
        Some("light"),
        Some("iphone-se"),
        &assets,
        &RenderOptions {
            frame: true,
            system_ui: false,
            ..RenderOptions::default()
        },
    )
    .unwrap();
    let h = with.image.height;
    let w = with.image.width;
    assert_eq!(count_in(&with, 16..w - 16, 16 + 40..h - 16, |_| false), 0);
    let differs = (16 + 40..h - 16)
        .any(|y| (16..w - 16).any(|x| pixel(&with, x, y) != pixel(&without, x, y)));
    assert!(!differs);
    let status_differs =
        (16..16 + 20).any(|y| (16..w - 16).any(|x| pixel(&with, x, y) != pixel(&without, x, y)));
    assert!(status_differs);
}

#[test]
fn ios_home_indicator_is_134_wide_and_5_tall() {
    let (project, assets) = project_at("render");
    let on = framed(&project, &assets, "frame-ios", "light", None, 1.0);
    let h = on.image.height;
    let y = h - 16 - 11;
    let dark = |p: [u8; 4]| luma(p) < 128;
    let columns = count_in(&on, 16 + 60..16 + 333, y..y + 1, dark);
    assert!((133..=136).contains(&columns), "{columns}");
    let rows = count_in(&on, 16 + 196..16 + 197, h - 16 - 20..h - 16, dark);
    assert_eq!(rows, 5);
    assert!(dark(pixel(&on, 16 + 196, h - 16 - 13)));
    assert!(dark(pixel(&on, 16 + 196, h - 16 - 9)));
    assert!(!dark(pixel(&on, 16 + 196, h - 16 - 8)));
    assert!(!dark(pixel(&on, 16 + 196, h - 16 - 14)));
}

#[test]
fn framed_screen_without_root_fill_gets_an_opaque_default_background() {
    let (project, assets) = project_at("render");
    let light = framed(&project, &assets, "m10-scroll", "light", None, 1.0);
    assert_eq!(pixel(&light, 16 + 8, 16 + 400), [255, 255, 255, 255]);
    assert_eq!(pixel(&light, 16 + 20, 16 + 20), [255, 255, 255, 255]);
    let dark = framed(&project, &assets, "m10-scroll", "dark", None, 1.0);
    assert_eq!(pixel(&dark, 16 + 8, 16 + 400), [0, 0, 0, 255]);
    assert_eq!(pixel(&dark, 16 + 20, 16 + 20), [0, 0, 0, 255]);
    let plain = render("m10-scroll", 1.0);
    assert_eq!(pixel(&plain, 8, 400)[3], 0);
}

#[test]
fn auto_ink_follows_the_composed_default_background() {
    let (project, assets) = project_at("render");
    let light = framed(&project, &assets, "m10-scroll", "light", None, 1.0);
    let dim = |p: [u8; 4]| luma(p) < 64;
    let bright = |p: [u8; 4]| luma(p) > 192;
    assert!(count_in(&light, 16 + 32..16 + 66, 16 + 17..16 + 37, dim) > 20);
    let dark = framed(&project, &assets, "m10-scroll", "dark", None, 1.0);
    assert!(count_in(&dark, 16 + 32..16 + 66, 16 + 17..16 + 37, bright) > 20);
}

#[test]
fn status_bar_style_does_not_change_plain_renders() {
    let (mut project, assets) = project_at("render");
    let plain = |project: &Project| {
        render_screen(
            project,
            &ScreenRef::parse("frame-ios").unwrap(),
            Some("light"),
            None,
            &assets,
            &RenderOptions::default(),
        )
        .unwrap()
        .image
    };
    let before = plain(&project);
    set_status_bar(&mut project, "frame-ios", StatusBarStyle::DarkContent);
    assert_eq!(before, plain(&project));
}

#[test]
fn state_status_bar_changes_the_framed_ink() {
    let (mut project, assets) = project_at("basic");
    set_status_bar(&mut project, "login", StatusBarStyle::DarkContent);
    project.screens.get_mut("login").unwrap().states.insert(
        "night".to_string(),
        State {
            status_bar: Some(StatusBarSetting::Style(StatusBarStyle::LightContent)),
            overrides: Vec::new(),
        },
    );
    let base = framed(&project, &assets, "login", "light", None, 1.0);
    let state = framed(&project, &assets, "login@night", "light", None, 1.0);
    let dim = |p: [u8; 4]| luma(p) < 64;
    assert!(count_in(&base, 32..66, 20..40, dim) > 20);
    assert_eq!(count_in(&state, 32..66, 20..40, dim), 0);
}
