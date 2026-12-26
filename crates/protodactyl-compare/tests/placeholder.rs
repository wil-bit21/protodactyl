use std::path::PathBuf;

use protodactyl_compare::{CompareInput, FindingKind, Report, Severity, compare_full};
use protodactyl_context::{ExportTarget, build_context};
use protodactyl_model::{Capture, DiskAssets, Project, ResolvedNode, ScreenRef, Target};
use protodactyl_render::{Image, RenderOptions, Rendered, render_screen};
use serde_json::{Value, json};

const DENSITY: f64 = 2.0;
const GREEN: [u8; 4] = [0x00, 0xFF, 0x00, 0xFF];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/render")
}

fn render() -> (Project, Rendered) {
    let project = Project::load(&root()).unwrap();
    let assets = DiskAssets::new(root().join("design"));
    let opts = RenderOptions {
        scale: DENSITY,
        ..RenderOptions::default()
    };
    let rendered = render_screen(
        &project,
        &ScreenRef::parse("m10-images").unwrap(),
        Some("light"),
        None,
        &assets,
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
        "screen": "m10-images",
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

fn compare(project: &Project, rendered: &Rendered, capture: &Capture, image: &Image) -> Report {
    let assets = DiskAssets::new(root().join("design"));
    let sref = ScreenRef::parse("m10-images").unwrap();
    let bundle = build_context(project, &sref, ExportTarget::Web, Some("light"), &assets).unwrap();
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
fn placeholder_region_has_no_visual_finding() {
    let (project, rendered) = render();
    let capture = capture_of(&rendered, "web", "exact", None);
    let clean = compare(&project, &rendered, &capture, &rendered.image);
    assert!(
        clean.findings.iter().all(|f| f.kind != FindingKind::Visual),
        "{:#?}",
        clean.findings
    );

    let mut changed = rendered.image.clone();
    paint(&mut changed, &rendered, "burger", GREEN);
    let report = compare(&project, &rendered, &capture, &changed);
    assert!(
        of_kind(&report, FindingKind::Visual, "burger").is_empty(),
        "{:#?}",
        report.findings
    );
    assert!(
        report
            .findings
            .iter()
            .all(|f| f.kind != FindingKind::Visual),
        "{:#?}",
        report.findings
    );

    let mut control = rendered.image.clone();
    paint(&mut control, &rendered, "letterbox", GREEN);
    let report = compare(&project, &rendered, &capture, &control);
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.kind == FindingKind::Visual),
        "a changed non-placeholder box must still be flagged: {:#?}",
        report.findings
    );
}

#[test]
fn placeholder_size_is_still_measured() {
    let (project, rendered) = render();
    let capture = capture_of(&rendered, "web", "exact", Some(("burger", 20.0)));
    let report = compare(&project, &rendered, &capture, &rendered.image);
    let sizes = of_kind(&report, FindingKind::Size, "burger");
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
fn placeholder_fill_has_no_sampled_colour_finding() {
    let (project, rendered) = render();
    let capture = capture_of(&rendered, "compose-host", "none", None);
    let mut changed = rendered.image.clone();
    for id in ["burger", "pizza", "sam", "hero"] {
        paint(&mut changed, &rendered, id, GREEN);
    }
    let report = compare(&project, &rendered, &capture, &changed);
    for id in ["burger", "pizza", "sam", "hero"] {
        assert!(
            of_kind(&report, FindingKind::Color, id).is_empty(),
            "{id}: {:#?}",
            report.findings
        );
    }

    let mut control = rendered.image.clone();
    paint(&mut control, &rendered, "letterbox", GREEN);
    let report = compare(&project, &rendered, &capture, &control);
    let colour = of_kind(&report, FindingKind::Color, "letterbox");
    assert!(!colour.is_empty(), "{:#?}", report.findings);
    assert!(colour.iter().all(|f| f.severity == Severity::Error));
}
