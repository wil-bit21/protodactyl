use std::fs;
use std::path::{Path, PathBuf};

use protodactyl_layout::layout_screen;
use protodactyl_model::{DiskAssets, Project, ScreenRef, resolve_screen};
use protodactyl_render::{PaintStats, RenderOptions, render_image_probe};
use protodactyl_text::FontSet;

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn workspace(tag: &str) -> PathBuf {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/render");
    let target = std::env::temp_dir().join(format!(
        "protodactyl-clip-skip-{}-{tag}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&target);
    copy_dir(&source, &target);
    fs::write(
        target.join("design/assets/icons/block.svg"),
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\" width=\"24\" height=\"24\"><rect width=\"24\" height=\"24\" fill=\"#CC0000\"/></svg>",
    )
    .unwrap();
    target
}

fn node(kind: &str, x: f64, y: f64) -> String {
    let at = format!("\"position\":{{\"x\":{x},\"y\":{y},\"absolute\":true}}");
    match kind {
        "icon" => format!(
            "{{\"id\":\"n\",\"type\":\"icon\",\"src\":\"star\",\"size\":{{\"w\":24,\"h\":24}},\"fill\":\"#E8590C\",{at}}}"
        ),
        "icon-asset" => format!(
            "{{\"id\":\"n\",\"type\":\"icon\",\"src\":\"icons/star.svg\",\"size\":{{\"w\":24,\"h\":24}},{at}}}"
        ),
        "icon-block" => format!(
            "{{\"id\":\"n\",\"type\":\"icon\",\"src\":\"icons/block.svg\",\"size\":{{\"w\":24,\"h\":24}},{at}}}"
        ),
        "icon-round" => format!(
            "{{\"id\":\"n\",\"type\":\"icon\",\"src\":\"house\",\"size\":{{\"w\":24,\"h\":24}},\"radius\":6,\"fill\":\"#1F2937\",{at}}}"
        ),
        "icon-odd" => format!(
            "{{\"id\":\"n\",\"type\":\"icon\",\"src\":\"heart\",\"size\":{{\"w\":23.5,\"h\":22.25}},\"fill\":\"#1F2937\",{at}}}"
        ),
        "image-cover" => format!(
            "{{\"id\":\"n\",\"type\":\"image\",\"src\":\"images/photo.png\",\"fit\":\"cover\",\"size\":{{\"w\":48,\"h\":32}},{at}}}"
        ),
        "image-contain" => format!(
            "{{\"id\":\"n\",\"type\":\"image\",\"src\":\"images/photo.png\",\"fit\":\"contain\",\"size\":{{\"w\":48,\"h\":32}},\"radius\":4,{at}}}"
        ),
        "placeholder" => format!(
            "{{\"id\":\"n\",\"type\":\"image\",\"src\":\"placeholder:seed-a\",\"size\":{{\"w\":56,\"h\":56}},\"radius\":8,{at}}}"
        ),
        "placeholder-small" => format!(
            "{{\"id\":\"n\",\"type\":\"image\",\"src\":\"placeholder:seed-b\",\"size\":{{\"w\":30,\"h\":9}},{at}}}"
        ),
        "vector" => format!(
            "{{\"id\":\"n\",\"type\":\"vector\",\"src\":\"M 0 0 L 100 0 L 0 100 Z\",\"size\":{{\"w\":24,\"h\":24}},\"fill\":\"#2563EB\",{at}}}"
        ),
        "vector-stroke" => format!(
            "{{\"id\":\"n\",\"type\":\"vector\",\"src\":\"M 0 0 L 100 50 L 0 100\",\"size\":{{\"w\":30,\"h\":30}},\"stroke\":{{\"color\":\"#EF4444\",\"width\":9,\"align\":\"center\"}},{at}}}"
        ),
        "shadow" => format!(
            "{{\"id\":\"n\",\"type\":\"frame\",\"size\":{{\"w\":40,\"h\":40}},\"radius\":8,\"fill\":\"#F1F5F9\",\"effects\":[{{\"type\":\"drop-shadow\",\"x\":3,\"y\":6,\"blur\":14,\"spread\":2,\"color\":\"#00000066\"}}],{at}}}"
        ),
        "stroke-outside" => format!(
            "{{\"id\":\"n\",\"type\":\"frame\",\"size\":{{\"w\":40,\"h\":24}},\"fill\":\"#FEF3C7\",\"stroke\":{{\"color\":\"#B45309\",\"width\":6,\"align\":\"outside\"}},{at}}}"
        ),
        "text" => format!(
            "{{\"id\":\"n\",\"type\":\"text\",\"text\":\"Hello clipped world\",\"style\":{{\"fontSize\":16,\"lineHeight\":20}},\"size\":{{\"w\":30}},{at}}}"
        ),
        "blur" => format!(
            "{{\"id\":\"n\",\"type\":\"frame\",\"size\":{{\"w\":32,\"h\":32}},\"fill\":\"#10B981\",\"effects\":[{{\"type\":\"layer-blur\",\"radius\":5}}],{at}}}"
        ),
        "faded" => format!(
            "{{\"id\":\"n\",\"type\":\"frame\",\"size\":{{\"w\":36,\"h\":36}},\"fill\":\"#8B5CF6\",\"opacity\":0.5,\"children\":[{{\"id\":\"m\",\"type\":\"icon\",\"src\":\"bell\",\"size\":{{\"w\":24,\"h\":24}},\"position\":{{\"x\":20,\"y\":20,\"absolute\":true}}}}],{at}}}"
        ),
        "nested" => format!(
            "{{\"id\":\"n\",\"type\":\"frame\",\"size\":{{\"w\":50,\"h\":50}},\"clip\":true,\"fill\":\"#E0F2FE\",\"children\":[{{\"id\":\"m\",\"type\":\"icon\",\"src\":\"star\",\"size\":{{\"w\":24,\"h\":24}},\"position\":{{\"x\":40,\"y\":40,\"absolute\":true}}}}],{at}}}"
        ),
        other => panic!("unknown kind {other}"),
    }
}

const KINDS: [&str; 17] = [
    "icon",
    "icon-block",
    "icon-asset",
    "icon-round",
    "icon-odd",
    "image-cover",
    "image-contain",
    "placeholder",
    "placeholder-small",
    "vector",
    "vector-stroke",
    "shadow",
    "stroke-outside",
    "text",
    "blur",
    "faded",
    "nested",
];

const SPOTS: [(f64, f64); 11] = [
    (-300.0, 10.0),
    (-30.0, 20.0),
    (-12.0, -12.0),
    (0.0, 0.0),
    (60.0, 80.0),
    (136.0, 100.0),
    (148.0, 220.0),
    (160.0, 40.0),
    (100.0, 240.0),
    (100.0, 300.0),
    (70.0, -60.0),
];

struct Case {
    id: &'static str,
    fraction: f64,
    x: f64,
    y: f64,
    scroll: bool,
    scales: &'static [f64],
}

fn screen_json(
    id: &str,
    fraction: f64,
    container_x: f64,
    container_y: f64,
    scroll: bool,
) -> String {
    let mut children = Vec::new();
    for (index, kind) in KINDS.iter().enumerate() {
        for (spot, (x, y)) in SPOTS.iter().enumerate() {
            let shift = if (index + spot) % 2 == 0 {
                0.0
            } else {
                fraction
            };
            let json = node(kind, x + shift, y + shift)
                .replacen("\"id\":\"n\"", &format!("\"id\":\"n{index}-{spot}\""), 1)
                .replacen("\"id\":\"m\"", &format!("\"id\":\"m{index}-{spot}\""), 1);
            children.push(json);
        }
    }
    let mode = if scroll {
        "\"scroll\":{\"axis\":\"y\"}"
    } else {
        "\"clip\":true"
    };
    format!(
        "{{\"schema\":\"protodactyl/1\",\"id\":\"{id}\",\"name\":\"{id}\",\"device\":\"iphone-15\",\"root\":{{\"id\":\"root\",\"type\":\"frame\",\"size\":{{\"w\":\"fill\",\"h\":\"fill\"}},\"fill\":\"#FFFFFF\",\"children\":[{{\"id\":\"box\",\"type\":\"frame\",\"size\":{{\"w\":160,\"h\":240}},\"radius\":0,\"fill\":\"#F8FAFC\",{mode},\"position\":{{\"x\":{container_x},\"y\":{container_y},\"absolute\":true}},\"children\":[{}]}}]}}}}",
        children.join(",")
    )
}

fn render(
    project: &Project,
    root: &Path,
    id: &str,
    scale: f64,
    fast: bool,
) -> (Vec<u8>, PaintStats) {
    let assets = DiskAssets::new(root.join("design"));
    let sref = ScreenRef::parse(id).unwrap();
    let resolved = resolve_screen(project, &sref, Some("light"), None).unwrap();
    let mut fonts = FontSet::from_project(&project.manifest, &assets).unwrap();
    let layout = layout_screen(&resolved, &mut fonts).unwrap();
    let options = RenderOptions {
        scale,
        ..RenderOptions::default()
    };
    let (image, stats) =
        render_image_probe(&resolved, &layout, &mut fonts, &assets, &options, fast).unwrap();
    (image.rgba, stats)
}

#[test]
fn skipping_and_the_icon_shortcut_leave_every_pixel_alone() {
    let root = workspace("identity");
    let case =
        |id: &'static str, fraction: f64, x: f64, y: f64, scroll: bool, scales: &'static [f64]| {
            Case {
                id,
                fraction,
                x,
                y,
                scroll,
                scales,
            }
        };
    let cases = [
        case("clip-whole", 0.0, 20.0, 100.0, false, &[1.0, 2.0, 3.0]),
        case("clip-frac", 0.0, 20.5, 100.25, false, &[1.0]),
        case("clip-childfrac", 0.4, 20.0, 100.0, false, &[3.0]),
        case("clip-bothfrac", 0.4, 20.5, 100.25, false, &[1.0, 2.0, 3.0]),
        case("scroll-whole", 0.0, 20.0, 100.0, true, &[1.0]),
        case("scroll-bothfrac", 0.4, 20.5, 100.25, true, &[2.0, 3.0]),
    ];
    for Case {
        id,
        fraction,
        x,
        y,
        scroll,
        ..
    } in &cases
    {
        let (id, fraction, x, y, scroll) = (*id, *fraction, *x, *y, *scroll);
        fs::write(
            root.join("design/screens").join(format!("{id}.json")),
            screen_json(id, fraction, x, y, scroll),
        )
        .unwrap();
    }
    let project = Project::load(&root).unwrap();
    for Case { id, scales, .. } in &cases {
        let id = *id;
        for &scale in *scales {
            let (reference, slow) = render(&project, &root, id, scale, false);
            let (optimised, quick) = render(&project, &root, id, scale, true);
            assert_eq!(slow.skipped, 0, "{id} {scale}");
            assert!(quick.skipped > 0, "{id} {scale}");
            assert!(quick.drawn < slow.drawn, "{id} {scale}");
            assert!(
                reference == optimised,
                "{id} at {scale}x differs from the reference render"
            );
        }
    }
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn zero_radius_icons_under_one_clip_build_no_masks_of_their_own() {
    let root = workspace("masks");
    let mut children = Vec::new();
    for index in 0..40 {
        children.push(format!(
            "{{\"id\":\"i{index}\",\"type\":\"icon\",\"src\":\"star\",\"size\":{{\"w\":24,\"h\":24}},\"position\":{{\"x\":{},\"y\":{},\"absolute\":true}}}}",
            4 + (index % 5) * 28,
            4 + (index / 5) * 28
        ));
    }
    let json = format!(
        "{{\"schema\":\"protodactyl/1\",\"id\":\"icon-grid\",\"name\":\"icon-grid\",\"device\":\"iphone-15\",\"root\":{{\"id\":\"root\",\"type\":\"frame\",\"size\":{{\"w\":\"fill\",\"h\":\"fill\"}},\"children\":[{{\"id\":\"box\",\"type\":\"frame\",\"size\":{{\"w\":160,\"h\":240}},\"clip\":true,\"position\":{{\"x\":16,\"y\":100,\"absolute\":true}},\"children\":[{}]}}]}}}}",
        children.join(",")
    );
    fs::write(root.join("design/screens/icon-grid.json"), json).unwrap();
    let project = Project::load(&root).unwrap();
    let (reference, slow) = render(&project, &root, "icon-grid", 3.0, false);
    let (optimised, quick) = render(&project, &root, "icon-grid", 3.0, true);
    assert_eq!(slow.clip_masks, 41);
    assert_eq!(quick.clip_masks, 1);
    assert!(reference == optimised);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_feed_paints_only_the_rows_that_reach_the_viewport() {
    let root = workspace("feed");
    let mut rows = Vec::new();
    for index in 0..200 {
        rows.push(format!(
            "{{\"id\":\"row-{index}\",\"type\":\"frame\",\"size\":{{\"w\":\"fill\",\"h\":48}},\"fill\":\"#F1F5F9\",\"children\":[{{\"id\":\"ic-{index}\",\"type\":\"icon\",\"src\":\"star\",\"size\":{{\"w\":24,\"h\":24}}}},{{\"id\":\"tx-{index}\",\"type\":\"text\",\"text\":\"Row {index}\"}}]}}"
        ));
    }
    let json = format!(
        "{{\"schema\":\"protodactyl/1\",\"id\":\"long-feed\",\"name\":\"long-feed\",\"device\":\"iphone-15\",\"root\":{{\"id\":\"root\",\"type\":\"frame\",\"layout\":{{\"mode\":\"column\"}},\"size\":{{\"w\":\"fill\",\"h\":\"fill\"}},\"children\":[{{\"id\":\"feed\",\"type\":\"frame\",\"layout\":{{\"mode\":\"column\",\"gap\":8,\"padding\":16}},\"scroll\":{{\"axis\":\"y\"}},\"size\":{{\"w\":\"fill\",\"h\":\"fill\"}},\"children\":[{}]}}]}}}}",
        rows.join(",")
    );
    fs::write(root.join("design/screens/long-feed.json"), json).unwrap();
    let project = Project::load(&root).unwrap();
    let (reference, slow) = render(&project, &root, "long-feed", 2.0, false);
    let (optimised, quick) = render(&project, &root, "long-feed", 2.0, true);
    assert!(reference == optimised);
    assert_eq!(slow.drawn, 2 + 200 * 3);
    assert!(quick.drawn <= 2 + 3 * 18, "drew {} nodes", quick.drawn);
    assert!(quick.skipped >= 180);
    assert_eq!(quick.clip_masks, 1);
    let _ = fs::remove_dir_all(&root);
}
