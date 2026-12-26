use std::path::{Path, PathBuf};

use protodactyl_compare::{CompareInput, FindingKind, Report, Severity, compare_full};
use protodactyl_context::{ExportTarget, build_context};
use protodactyl_model::photos::{PHOTO_KEY_PREFIX, PHOTO_KEY_SUFFIX};
use protodactyl_model::{Assets, Capture, DiskAssets, Project, ResolvedNode, ScreenRef, Target};
use protodactyl_render::{Image, RenderOptions, Rendered, render_screen};
use serde_json::{Value, json};

const DENSITY: f64 = 2.0;
const GREEN: [u8; 4] = [0x00, 0xFF, 0x00, 0xFF];
const SCREEN: &str = "m11-photo-region";

struct PhotoDisk {
    design: DiskAssets,
}

impl Assets for PhotoDisk {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        if let Some(id) = path
            .strip_prefix(PHOTO_KEY_PREFIX)
            .and_then(|name| name.strip_suffix(PHOTO_KEY_SUFFIX))
        {
            let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../protodactyl-photos/data/photos")
                .join(format!("{id}.webp"));
            return std::fs::read(file).ok();
        }
        self.design.read(path)
    }
}

struct Workspace {
    dir: PathBuf,
}

impl Workspace {
    fn design(&self) -> PathBuf {
        self.dir.join("design")
    }

    fn assets(&self) -> PhotoDisk {
        PhotoDisk {
            design: DiskAssets::new(self.design()),
        }
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn screen_json() -> Value {
    json!({
        "schema": "protodactyl/1",
        "id": SCREEN,
        "name": "Photo regions",
        "device": "iphone-15",
        "root": {
            "id": "root",
            "type": "frame",
            "layout": {"mode": "column", "gap": 8, "padding": [16, 16, 16, 16]},
            "size": {"w": "fill", "h": "fill"},
            "fill": "{color.surface}",
            "children": [
                {
                    "id": "snap",
                    "type": "image",
                    "src": "photo:food-01",
                    "size": {"w": "fill", "h": 120},
                    "radius": 12
                },
                {
                    "id": "tile",
                    "type": "frame",
                    "size": {"w": 160, "h": 120},
                    "radius": 16,
                    "fill": {"type": "image", "src": "photo:food-02", "fit": "cover"}
                },
                {
                    "id": "letterbox",
                    "type": "frame",
                    "size": {"w": "fill", "h": 80},
                    "radius": 12,
                    "fill": "#E5E7EB"
                },
                {
                    "id": "card",
                    "type": "frame",
                    "layout": {"mode": "row", "padding": [16, 16, 16, 16]},
                    "size": {"w": 200, "h": 80},
                    "fill": {"type": "image", "src": "photo:food-03", "fit": "cover"},
                    "children": [
                        {
                            "id": "btn",
                            "type": "frame",
                            "size": {"w": 80, "h": 32},
                            "radius": 8,
                            "fill": "#E11D48"
                        }
                    ]
                },
                {
                    "id": "plain",
                    "type": "frame",
                    "layout": {"mode": "row", "padding": [16, 16, 16, 16]},
                    "size": {"w": 200, "h": 80},
                    "fill": "#E5E7EB",
                    "children": [
                        {
                            "id": "plainbtn",
                            "type": "frame",
                            "size": {"w": 80, "h": 32},
                            "radius": 8,
                            "fill": "#E11D48"
                        }
                    ]
                },
                {
                    "id": "banner",
                    "type": "frame",
                    "layout": {"mode": "column", "justify": "end"},
                    "size": {"w": 200, "h": 80},
                    "fill": {"type": "image", "src": "photo:food-04", "fit": "cover"},
                    "children": [
                        {
                            "id": "caption",
                            "type": "text",
                            "text": "Ramen night",
                            "fill": "#FFFFFF"
                        },
                        {
                            "id": "scrim",
                            "type": "frame",
                            "size": {"w": "fill", "h": 40},
                            "fill": "#000000"
                        }
                    ]
                },
                {
                    "id": "multi",
                    "type": "frame",
                    "layout": {"mode": "row", "gap": 8, "padding": [8, 8, 8, 8]},
                    "size": {"w": 200, "h": 80},
                    "fill": {"type": "image", "src": "photo:food-05", "fit": "cover"},
                    "children": [
                        {"id": "c1", "type": "frame", "size": {"w": 30, "h": 30}, "fill": "#E11D48"},
                        {"id": "c2", "type": "frame", "size": {"w": 30, "h": 30}, "fill": "#2563EB"},
                        {"id": "c3", "type": "frame", "size": {"w": 30, "h": 30}, "fill": "#16A34A"}
                    ]
                },
                {
                    "id": "stacked",
                    "type": "frame",
                    "layout": {"mode": "none"},
                    "size": {"w": 200, "h": 60},
                    "children": [
                        {
                            "id": "under",
                            "type": "image",
                            "src": "photo:food-06",
                            "size": {"w": 200, "h": 60},
                            "position": {"x": 0, "y": 0, "absolute": true}
                        },
                        {
                            "id": "over",
                            "type": "frame",
                            "size": {"w": 48, "h": 24},
                            "position": {"x": 8, "y": 8, "absolute": true},
                            "fill": "#EF4444"
                        }
                    ]
                }
            ]
        }
    })
}

fn drawn_on(prefix: &str) -> Vec<Value> {
    let at = |id: &str, x: u32, y: u32, mut node: Value| {
        node["id"] = json!(format!("{prefix}-{id}"));
        node["position"] = json!({"x": x, "y": y, "absolute": true});
        node
    };
    let square = json!({"w": 40, "h": 40});
    vec![
        at(
            "image",
            8,
            8,
            json!({"type": "image", "src": "images/photo.png", "size": square}),
        ),
        at(
            "vector",
            56,
            8,
            json!({"type": "vector", "src": "M0 0 L40 0 L40 40 L0 40 Z", "size": square}),
        ),
        at(
            "icon",
            104,
            8,
            json!({"type": "icon", "src": "heart", "size": square}),
        ),
        at(
            "text",
            8,
            64,
            json!({"type": "text", "text": "Ramen night", "fill": "#FFFFFF"}),
        ),
        at(
            "overlay",
            160,
            8,
            json!({"type": "frame", "size": square, "fill": "#00000080"}),
        ),
    ]
}

fn layers_screen() -> Value {
    let panel = |id: &str, fill: Option<&str>, children: Vec<Value>| {
        let mut node = json!({
            "id": id,
            "type": "frame",
            "layout": {"mode": "none"},
            "size": {"w": 300, "h": 120},
            "children": children
        });
        if let Some(fill) = fill {
            node["fill"] = json!(fill);
        }
        node
    };
    let mut over_photo = vec![json!({
        "id": "backdrop",
        "type": "image",
        "src": "photo:food-01",
        "size": {"w": 300, "h": 120},
        "position": {"x": 0, "y": 0, "absolute": true}
    })];
    over_photo.extend(drawn_on("photo"));
    json!({
        "schema": "protodactyl/1",
        "id": SCREEN,
        "name": "Layers over a photo",
        "device": "iphone-15",
        "root": {
            "id": "root",
            "type": "frame",
            "layout": {"mode": "column", "gap": 8, "padding": [16, 16, 16, 16]},
            "size": {"w": "fill", "h": "fill"},
            "fill": "{color.surface}",
            "children": [
                panel("onphoto", None, over_photo),
                panel("onplain", Some("#E5E7EB"), drawn_on("plain")),
            ]
        }
    })
}

fn assert_compared_over_a_photo(kind: &str) {
    let space = workspace_of(&layers_screen());
    let (project, rendered) = render(&space);
    let capture = capture_of(&rendered, "web", "exact", None);
    let clean = compare(&space, &project, &rendered, &capture, &rendered.image);
    assert!(
        clean.findings.iter().all(|f| f.kind != FindingKind::Visual),
        "{:#?}",
        clean.findings
    );
    for place in ["plain", "photo"] {
        let id = format!("{place}-{kind}");
        let mut changed = rendered.image.clone();
        paint(&mut changed, &rendered, &id, GREEN);
        let report = compare(&space, &project, &rendered, &capture, &changed);
        assert!(
            !of_kind(&report, FindingKind::Visual, &id).is_empty(),
            "{id}: {:#?}",
            report.findings
        );
    }
}

#[test]
fn an_image_over_a_photo_is_compared() {
    assert_compared_over_a_photo("image");
}

#[test]
fn a_vector_over_a_photo_is_compared() {
    assert_compared_over_a_photo("vector");
}

#[test]
fn an_icon_over_a_photo_is_compared() {
    assert_compared_over_a_photo("icon");
}

#[test]
fn text_over_a_photo_is_compared() {
    assert_compared_over_a_photo("text");
}

#[test]
fn an_overlay_over_a_photo_is_compared() {
    assert_compared_over_a_photo("overlay");
}

fn workspace() -> Workspace {
    workspace_of(&screen_json())
}

fn workspace_of(screen: &Value) -> Workspace {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "protodactyl-photo-region-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    copy_dir(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/render"),
        &dir,
    );
    std::fs::write(
        dir.join("design/screens").join(format!("{SCREEN}.json")),
        serde_json::to_string_pretty(screen).unwrap(),
    )
    .unwrap();
    Workspace { dir }
}

fn render(space: &Workspace) -> (Project, Rendered) {
    let project = Project::load(&space.dir).unwrap();
    let opts = RenderOptions {
        scale: DENSITY,
        ..RenderOptions::default()
    };
    let rendered = render_screen(
        &project,
        &ScreenRef::parse(SCREEN).unwrap(),
        Some("light"),
        None,
        &space.assets(),
        &opts,
    )
    .unwrap();
    (project, rendered)
}

fn text_of(node: &ResolvedNode, id: &str) -> Option<String> {
    if node.id == id {
        return node.text.clone();
    }
    node.children.iter().find_map(|c| text_of(c, id))
}

fn capture_of(
    rendered: &Rendered,
    source: &str,
    style_source: &str,
    widen: Option<(&str, f64)>,
) -> Capture {
    let elements: Vec<Value> = rendered
        .layout
        .walk()
        .map(|b| {
            let extra = widen.filter(|(id, _)| *id == b.id).map_or(0.0, |(_, w)| w);
            json!({
                "id": b.id,
                "nativeType": "Box",
                "role": "none",
                "bounds": [b.x, b.y, b.w + extra, b.h],
                "text": text_of(&rendered.resolved.root, &b.id),
                "styleSource": style_source,
                "children": []
            })
        })
        .collect();
    let device = &rendered.resolved.device;
    let mut capture = json!({
        "schema": "protodactyl.capture/1",
        "source": source,
        "screen": SCREEN,
        "state": "default",
        "device": "iphone-15",
        "viewport": {"width": device.width, "height": device.height, "density": DENSITY},
        "systemUi": "excluded",
        "elements": elements
    });
    if source == "compose-host" {
        capture["image"] = json!("screen.png");
    }
    serde_json::from_value(capture).unwrap()
}

fn paint(image: &mut Image, rendered: &Rendered, id: &str, value: [u8; 4]) {
    let b = rendered.layout.walk().find(|b| b.id == id).unwrap();
    let x0 = (b.x * DENSITY).round() as usize;
    let y0 = (b.y * DENSITY).round() as usize;
    let x1 = ((b.x + b.w) * DENSITY).round() as usize;
    let y1 = ((b.y + b.h) * DENSITY).round() as usize;
    for y in y0..y1 {
        for x in x0..x1 {
            let i = (y * image.width as usize + x) * 4;
            image.rgba[i..i + 4].copy_from_slice(&value);
        }
    }
}

fn compare(
    space: &Workspace,
    project: &Project,
    rendered: &Rendered,
    capture: &Capture,
    image: &Image,
) -> Report {
    let sref = ScreenRef::parse(SCREEN).unwrap();
    let bundle = build_context(
        project,
        &sref,
        ExportTarget::Web,
        Some("light"),
        &space.assets(),
    )
    .unwrap();
    let input = CompareInput {
        project,
        rendered,
        capture,
        capture_image: Some(image),
        target: if capture.source == protodactyl_model::CaptureSource::ComposeHost {
            Target::Compose
        } else {
            Target::Web
        },
        tagging: &bundle.tagging,
    };
    compare_full(
        &input,
        &project.manifest.tolerances,
        false,
        "2026-12-23T10:20:30Z",
    )
    .unwrap()
    .report
}

fn of_kind<'a>(
    report: &'a Report,
    kind: FindingKind,
    node: &str,
) -> Vec<&'a protodactyl_compare::Finding> {
    report
        .findings
        .iter()
        .filter(|f| f.kind == kind && f.node.as_deref() == Some(node))
        .collect()
}

#[test]
fn photo_region_has_no_visual_finding() {
    let space = workspace();
    let (project, rendered) = render(&space);
    let capture = capture_of(&rendered, "web", "exact", None);
    let clean = compare(&space, &project, &rendered, &capture, &rendered.image);
    assert!(
        clean.findings.iter().all(|f| f.kind != FindingKind::Visual),
        "{:#?}",
        clean.findings
    );

    for id in ["snap", "tile"] {
        let mut changed = rendered.image.clone();
        paint(&mut changed, &rendered, id, GREEN);
        let report = compare(&space, &project, &rendered, &capture, &changed);
        assert!(
            of_kind(&report, FindingKind::Visual, id).is_empty(),
            "{id}: {:#?}",
            report.findings
        );
        assert!(
            report
                .findings
                .iter()
                .all(|f| f.kind != FindingKind::Visual),
            "{id}: {:#?}",
            report.findings
        );
    }

    let mut control = rendered.image.clone();
    paint(&mut control, &rendered, "letterbox", GREEN);
    let report = compare(&space, &project, &rendered, &capture, &control);
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.kind == FindingKind::Visual),
        "a changed non-photo box must still be flagged: {:#?}",
        report.findings
    );
}

#[test]
fn photo_size_is_still_measured() {
    let space = workspace();
    let (project, rendered) = render(&space);
    let capture = capture_of(&rendered, "web", "exact", Some(("tile", 20.0)));
    let report = compare(&space, &project, &rendered, &capture, &rendered.image);
    let sizes = of_kind(&report, FindingKind::Size, "tile");
    assert_eq!(sizes.len(), 1, "{:#?}", report.findings);
    assert_eq!(
        report
            .findings
            .iter()
            .filter(|f| f.kind == FindingKind::Size)
            .count(),
        1,
        "{:#?}",
        report.findings
    );
}

#[test]
fn photo_fill_has_no_sampled_colour_finding() {
    let space = workspace();
    let (project, rendered) = render(&space);
    let capture = capture_of(&rendered, "compose-host", "none", None);
    let mut changed = rendered.image.clone();
    for id in ["snap", "tile"] {
        paint(&mut changed, &rendered, id, GREEN);
    }
    let report = compare(&space, &project, &rendered, &capture, &changed);
    for id in ["snap", "tile"] {
        assert!(
            of_kind(&report, FindingKind::Color, id).is_empty(),
            "{id}: {:#?}",
            report.findings
        );
    }

    let mut control = rendered.image.clone();
    paint(&mut control, &rendered, "letterbox", GREEN);
    let report = compare(&space, &project, &rendered, &capture, &control);
    let colour = of_kind(&report, FindingKind::Color, "letterbox");
    assert!(!colour.is_empty(), "{:#?}", report.findings);
    assert!(colour.iter().all(|f| f.severity == Severity::Error));
}

fn paint_rect(image: &mut Image, rect: [f64; 4], value: [u8; 4]) {
    let x0 = (rect[0] * DENSITY).round() as usize;
    let y0 = (rect[1] * DENSITY).round() as usize;
    let x1 = ((rect[0] + rect[2]) * DENSITY).round() as usize;
    let y1 = ((rect[1] + rect[3]) * DENSITY).round() as usize;
    for y in y0..y1 {
        for x in x0..x1 {
            let i = (y * image.width as usize + x) * 4;
            image.rgba[i..i + 4].copy_from_slice(&value);
        }
    }
}

fn box_of(rendered: &Rendered, id: &str) -> [f64; 4] {
    let b = rendered.layout.walk().find(|b| b.id == id).unwrap();
    [b.x, b.y, b.w, b.h]
}

#[test]
fn a_child_on_a_photo_is_compared_like_the_same_child_on_a_plain_frame() {
    let space = workspace();
    let (project, rendered) = render(&space);
    let capture = capture_of(&rendered, "web", "exact", None);
    for id in ["plainbtn", "btn"] {
        let mut changed = rendered.image.clone();
        paint(&mut changed, &rendered, id, GREEN);
        let report = compare(&space, &project, &rendered, &capture, &changed);
        assert!(
            !of_kind(&report, FindingKind::Visual, id).is_empty(),
            "{id}: {:#?}",
            report.findings
        );
    }
}

#[test]
fn a_scrim_and_the_text_over_a_photo_are_compared() {
    let space = workspace();
    let (project, rendered) = render(&space);
    let capture = capture_of(&rendered, "web", "exact", None);
    let mut changed = rendered.image.clone();
    paint(&mut changed, &rendered, "scrim", GREEN);
    let report = compare(&space, &project, &rendered, &capture, &changed);
    assert!(
        !of_kind(&report, FindingKind::Visual, "scrim").is_empty(),
        "{:#?}",
        report.findings
    );
    let mut label = rendered.image.clone();
    paint(&mut label, &rendered, "caption", GREEN);
    let report = compare(&space, &project, &rendered, &capture, &label);
    assert!(
        !of_kind(&report, FindingKind::Visual, "caption").is_empty(),
        "{:#?}",
        report.findings
    );
    let banner = box_of(&rendered, "banner");
    let caption = box_of(&rendered, "caption");
    assert!(caption[1] - banner[1] >= 8.0, "{caption:?} in {banner:?}");
    assert!(caption[2] < banner[2] - 16.0, "{caption:?} in {banner:?}");
    let mut above = rendered.image.clone();
    paint_rect(
        &mut above,
        [banner[0], banner[1], banner[2], caption[1] - banner[1]],
        GREEN,
    );
    let beside = caption[0] + caption[2] + 4.0;
    paint_rect(
        &mut above,
        [
            beside,
            caption[1],
            banner[0] + banner[2] - beside,
            caption[3],
        ],
        GREEN,
    );
    let report = compare(&space, &project, &rendered, &capture, &above);
    assert!(
        report
            .findings
            .iter()
            .all(|f| f.kind != FindingKind::Visual),
        "{:#?}",
        report.findings
    );
}

#[test]
fn a_later_sibling_over_a_photo_is_compared() {
    let space = workspace();
    let (project, rendered) = render(&space);
    let capture = capture_of(&rendered, "web", "exact", None);
    let mut changed = rendered.image.clone();
    paint(&mut changed, &rendered, "over", GREEN);
    let report = compare(&space, &project, &rendered, &capture, &changed);
    assert!(
        !of_kind(&report, FindingKind::Visual, "over").is_empty(),
        "{:#?}",
        report.findings
    );
}

#[test]
fn every_child_of_a_photo_frame_is_compared_and_the_photo_itself_is_not() {
    let space = workspace();
    let (project, rendered) = render(&space);
    let capture = capture_of(&rendered, "web", "exact", None);
    for id in ["c1", "c2", "c3"] {
        let mut changed = rendered.image.clone();
        paint(&mut changed, &rendered, id, GREEN);
        let report = compare(&space, &project, &rendered, &capture, &changed);
        assert!(
            !of_kind(&report, FindingKind::Visual, id).is_empty(),
            "{id}: {:#?}",
            report.findings
        );
    }
    let multi = box_of(&rendered, "multi");
    let c3 = box_of(&rendered, "c3");
    let right = c3[0] + c3[2] + 4.0;
    let mut bare = rendered.image.clone();
    paint_rect(
        &mut bare,
        [right, multi[1], multi[0] + multi[2] - right, multi[3]],
        GREEN,
    );
    let report = compare(&space, &project, &rendered, &capture, &bare);
    assert!(
        report
            .findings
            .iter()
            .all(|f| f.kind != FindingKind::Visual),
        "{:#?}",
        report.findings
    );
}
