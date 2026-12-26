use std::path::PathBuf;

use protodactyl_compare::{CompareInput, FindingKind, Severity, compare_full, sample_none_colours};
use protodactyl_context::{ExportTarget, build_context};
use protodactyl_model::{
    Capture, CaptureSource, Color, DiskAssets, Element, Project, ScreenRef, StyleSource, Target,
};
use protodactyl_render::{Image, RenderOptions, Rendered, render_screen};
use serde_json::{Value, json};

const BLUE: Color = Color {
    r: 37,
    g: 99,
    b: 235,
    a: 255,
};
const WHITE: Color = Color {
    r: 255,
    g: 255,
    b: 255,
    a: 255,
};

fn image(width: u32, height: u32, pixel: impl Fn(u32, u32) -> Color) -> Image {
    let mut rgba = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let c = pixel(x, y);
            rgba.extend_from_slice(&[c.r, c.g, c.b, c.a]);
        }
    }
    Image {
        width,
        height,
        rgba,
    }
}

fn element(id: &str, bounds: [f64; 4], text: Option<&str>, source: &str) -> Value {
    json!({
        "id": id,
        "nativeType": "Box",
        "role": "none",
        "bounds": bounds,
        "text": text,
        "styleSource": source,
        "children": []
    })
}

fn capture_of(elements: Vec<Value>, width: f64, height: f64) -> Capture {
    serde_json::from_value(json!({
        "schema": "protodactyl.capture/1",
        "source": "compose-host",
        "screen": "login",
        "state": "default",
        "device": "pixel-8",
        "viewport": {"width": width, "height": height, "density": 1.0},
        "image": "screen.png",
        "systemUi": "excluded",
        "elements": elements
    }))
    .unwrap()
}

fn nested() -> Capture {
    let mut root = element("root", [0.0, 0.0, 40.0, 20.0], None, "none");
    root["children"] = json!([element(
        "label",
        [10.0, 5.0, 20.0, 10.0],
        Some("Hi"),
        "none"
    )]);
    capture_of(vec![root], 40.0, 20.0)
}

fn blue_with_white_label() -> Image {
    image(40, 20, |x, y| {
        if (10..30).contains(&x) && (5..15).contains(&y) && (x + y) % 2 == 0 {
            WHITE
        } else {
            BLUE
        }
    })
}

#[test]
fn none_container_gets_a_sampled_fill_and_a_text_child_gets_a_sampled_colour() {
    let capture = nested();
    let out = sample_none_colours(&capture, Some(&blue_with_white_label()));
    let root = &out.capture.elements[0];
    assert_eq!(root.style.background, Some(BLUE));
    assert_eq!(root.style_source, StyleSource::Sampled);
    let label = &root.children[0];
    assert_eq!(label.style.color, Some(WHITE));
    assert_eq!(label.style.background, None);
    assert_eq!(label.style_source, StyleSource::Sampled);
    assert_eq!((out.fills, out.texts), (1, 1));
    assert_eq!(capture.elements[0].style_source, StyleSource::None);
}

#[test]
fn text_pixels_of_a_child_do_not_decide_the_fill() {
    let mut root = element("root", [0.0, 0.0, 40.0, 20.0], None, "none");
    root["children"] = json!([element("label", [0.0, 0.0, 30.0, 20.0], Some("Hi"), "none")]);
    let capture = capture_of(vec![root], 40.0, 20.0);
    let img = image(40, 20, |x, _| if x < 30 { WHITE } else { BLUE });
    let out = sample_none_colours(&capture, Some(&img));
    assert_eq!(out.capture.elements[0].style.background, Some(BLUE));
}

#[test]
fn exact_and_sampled_elements_are_never_touched() {
    let mut root = element("root", [0.0, 0.0, 40.0, 20.0], None, "exact");
    root["children"] = json!([element(
        "label",
        [10.0, 5.0, 20.0, 10.0],
        Some("Hi"),
        "sampled"
    )]);
    let mut capture = capture_of(vec![root], 40.0, 20.0);
    capture.source = CaptureSource::Web;
    let out = sample_none_colours(&capture, Some(&blue_with_white_label()));
    assert_eq!(out.capture, capture);
    assert_eq!((out.fills, out.texts), (0, 0));
}

#[test]
fn without_an_image_or_bounds_nothing_is_sampled() {
    let capture = nested();
    let out = sample_none_colours(&capture, None);
    assert_eq!(out.capture, capture);
    let mut unbounded = nested();
    unbounded.elements[0].bounds = None;
    let out = sample_none_colours(&unbounded, Some(&blue_with_white_label()));
    assert_eq!(out.capture.elements[0].style.background, None);
    assert_eq!(out.capture.elements[0].style_source, StyleSource::None);
}

#[test]
fn hidden_elements_are_skipped() {
    let mut capture = nested();
    capture.elements[0].visible = false;
    let out = sample_none_colours(&capture, Some(&blue_with_white_label()));
    assert_eq!(out.capture, capture);
}

fn pixel_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/pixel")
}

fn render(density: f64) -> (Project, Rendered) {
    let project = Project::load(&pixel_root()).unwrap();
    let assets = DiskAssets::new(pixel_root().join("design"));
    let opts = RenderOptions {
        scale: density,
        ..RenderOptions::default()
    };
    let rendered = render_screen(
        &project,
        &ScreenRef::parse("login").unwrap(),
        None,
        None,
        &assets,
        &opts,
    )
    .unwrap();
    (project, rendered)
}

fn compose_capture(rendered: &Rendered, density: f64) -> Capture {
    let elements: Vec<Value> = rendered
        .layout
        .walk()
        .map(|b| element(&b.id, [b.x, b.y, b.w, b.h], None, "none"))
        .collect();
    let mut capture = capture_of(elements, 412.0, 915.0);
    capture.viewport.density = density;
    capture
}

fn paint(image: &mut Image, b: [f64; 4], density: f64, value: [u8; 4]) {
    let x0 = (b[0] * density).round() as usize;
    let y0 = (b[1] * density).round() as usize;
    let x1 = ((b[0] + b[2]) * density).round() as usize;
    let y1 = ((b[1] + b[3]) * density).round() as usize;
    for y in y0..y1 {
        for x in x0..x1 {
            let i = (y * image.width as usize + x) * 4;
            image.rgba[i..i + 4].copy_from_slice(&value);
        }
    }
}

fn compare(
    project: &Project,
    rendered: &Rendered,
    capture: &Capture,
    image: &Image,
) -> protodactyl_compare::Report {
    let assets = DiskAssets::new(pixel_root().join("design"));
    let sref = ScreenRef::parse("login").unwrap();
    let bundle = build_context(project, &sref, ExportTarget::Compose, None, &assets).unwrap();
    let input = CompareInput {
        project,
        rendered,
        capture,
        capture_image: Some(image),
        target: Target::Compose,
        tagging: &bundle.tagging,
    };
    compare_full(
        &input,
        &project.manifest.tolerances,
        false,
        "2026-12-11T10:20:30Z",
    )
    .unwrap()
    .report
}

#[test]
fn compose_compare_reports_a_wrong_none_fill_as_a_sampled_error() {
    let density = 2.0;
    let (project, rendered) = render(density);
    let capture = compose_capture(&rendered, density);
    let clean = compare(&project, &rendered, &capture, &rendered.image);
    assert!(
        clean
            .findings
            .iter()
            .all(|f| f.kind != FindingKind::Color || f.severity != Severity::Error),
        "{:#?}",
        clean.findings
    );
    let note = clean
        .notes
        .iter()
        .find(|n| n.contains("sampled from pixels"))
        .unwrap_or_else(|| panic!("{:#?}", clean.notes));
    assert!(note.contains("fill"), "{note}");

    let submit = rendered.layout.walk().find(|b| b.id == "card").unwrap();
    let mut wrong = rendered.image.clone();
    paint(
        &mut wrong,
        [submit.x, submit.y, submit.w, submit.h],
        density,
        [220, 20, 20, 255],
    );
    let report = compare(&project, &rendered, &capture, &wrong);
    let colour: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.kind == FindingKind::Color && f.node.as_deref() == Some("card"))
        .collect();
    assert!(!colour.is_empty(), "{:#?}", report.findings);
    for finding in &colour {
        assert_eq!(finding.severity, Severity::Error, "{finding:?}");
        assert_eq!(finding.actual["sampled"], true, "{finding:?}");
    }
    assert!(!report.summary.pass);
}

#[test]
fn a_compare_without_none_elements_has_no_sampling_note() {
    let density = 2.0;
    let (project, rendered) = render(density);
    let mut capture = compose_capture(&rendered, density);
    capture.source = CaptureSource::Web;
    fn exact(elements: &mut [Element]) {
        for e in elements {
            e.style_source = StyleSource::Exact;
            exact(&mut e.children);
        }
    }
    exact(&mut capture.elements);
    let assets = DiskAssets::new(pixel_root().join("design"));
    let sref = ScreenRef::parse("login").unwrap();
    let bundle = build_context(&project, &sref, ExportTarget::Web, None, &assets).unwrap();
    let input = CompareInput {
        project: &project,
        rendered: &rendered,
        capture: &capture,
        capture_image: Some(&rendered.image),
        target: Target::Web,
        tagging: &bundle.tagging,
    };
    let report = compare_full(
        &input,
        &project.manifest.tolerances,
        false,
        "2026-12-11T10:20:30Z",
    )
    .unwrap()
    .report;
    assert!(
        report.notes.iter().all(|n| !n.contains("sampled")),
        "{:#?}",
        report.notes
    );
}

fn styled_capture(rendered: &Rendered, density: f64, source: &str) -> Capture {
    let elements: Vec<Value> = rendered
        .layout
        .walk()
        .map(|b| {
            let mut e = element(&b.id, [b.x, b.y, b.w, b.h], None, "exact");
            e["style"] = json!({"fontSize": 16});
            e
        })
        .collect();
    let mut capture = capture_of(elements, 412.0, 915.0);
    capture.viewport.density = density;
    capture.source = serde_json::from_value(json!(source)).unwrap();
    capture
}

fn compare_as(
    project: &Project,
    rendered: &Rendered,
    capture: &Capture,
    image: &Image,
    target: Target,
    export: ExportTarget,
) -> protodactyl_compare::Report {
    let assets = DiskAssets::new(pixel_root().join("design"));
    let sref = ScreenRef::parse("login").unwrap();
    let bundle = build_context(project, &sref, export, None, &assets).unwrap();
    let input = CompareInput {
        project,
        rendered,
        capture,
        capture_image: Some(image),
        target,
        tagging: &bundle.tagging,
    };
    compare_full(
        &input,
        &project.manifest.tolerances,
        false,
        "2026-12-11T10:20:30Z",
    )
    .unwrap()
    .report
}

fn card_colour(report: &protodactyl_compare::Report) -> Vec<protodactyl_compare::Finding> {
    report
        .findings
        .iter()
        .filter(|f| f.kind == FindingKind::Color && f.node.as_deref() == Some("card"))
        .cloned()
        .collect()
}

#[test]
fn compose_filled_element_with_exact_text_style_and_matching_fill_has_no_finding() {
    let density = 2.0;
    let (project, rendered) = render(density);
    let capture = styled_capture(&rendered, density, "compose-host");
    let report = compare_as(
        &project,
        &rendered,
        &capture,
        &rendered.image,
        Target::Compose,
        ExportTarget::Compose,
    );
    assert!(card_colour(&report).is_empty(), "{:#?}", report.findings);
}

#[test]
fn web_element_without_a_background_is_not_sampled() {
    let density = 2.0;
    let (project, rendered) = render(density);
    let capture = styled_capture(&rendered, density, "web");
    let card = rendered.layout.walk().find(|b| b.id == "card").unwrap();
    let mut wrong = rendered.image.clone();
    paint(
        &mut wrong,
        [card.x, card.y, card.w, card.h],
        density,
        [220, 20, 20, 255],
    );
    let run = |image: &Image| {
        compare_as(
            &project,
            &rendered,
            &capture,
            image,
            Target::Web,
            ExportTarget::Web,
        )
    };
    let with_match = run(&rendered.image);
    let with_wrong = run(&wrong);
    assert_eq!(card_colour(&with_match), card_colour(&with_wrong));
    assert!(
        card_colour(&with_match)
            .iter()
            .all(|f| f.severity == Severity::Error && f.actual.get("sampled").is_none()),
        "{:#?}",
        with_match.findings
    );
    assert!(with_match.notes.iter().all(|n| !n.contains("sampled")));
}

fn none_capture_from(rendered: &Rendered, density: f64, source: &str) -> Capture {
    let mut capture = compose_capture(rendered, density);
    capture.source = serde_json::from_value(json!(source)).unwrap();
    capture
}

#[test]
fn flutter_web_and_rn_captures_with_none_elements_are_not_sampled() {
    let density = 2.0;
    let (project, rendered) = render(density);
    let card = rendered.layout.walk().find(|b| b.id == "card").unwrap();
    let mut wrong = rendered.image.clone();
    paint(
        &mut wrong,
        [card.x, card.y, card.w, card.h],
        density,
        [220, 20, 20, 255],
    );
    let cases = [
        ("flutter-host", Target::Flutter, ExportTarget::Flutter),
        ("web", Target::Web, ExportTarget::Web),
        ("rn-web", Target::Rn, ExportTarget::Rn),
    ];
    for (source, target, export) in cases {
        let capture = none_capture_from(&rendered, density, source);
        let sampled = sample_none_colours(&capture, Some(&wrong));
        assert_eq!(sampled.capture, capture, "{source}");
        assert_eq!((sampled.fills, sampled.texts), (0, 0), "{source}");
        assert!(sampled.marks.is_empty(), "{source}");
        let report = compare_as(&project, &rendered, &capture, &wrong, target, export);
        assert!(
            report.notes.iter().all(|n| !n.contains("sampled")),
            "{source}: {:#?}",
            report.notes
        );
        assert!(
            report
                .findings
                .iter()
                .all(|f| f.actual.get("sampled").is_none()),
            "{source}: {:#?}",
            report.findings
        );
        assert!(
            report
                .findings
                .iter()
                .all(|f| f.kind != FindingKind::Color || f.node.as_deref() != Some("card")),
            "{source}: {:#?}",
            report.findings
        );
    }
}

#[test]
fn compose_wrong_fill_far_from_the_mockup_is_an_error() {
    let density = 2.0;
    let (project, rendered) = render(density);
    let capture = styled_capture(&rendered, density, "compose-host");
    let card = rendered.layout.walk().find(|b| b.id == "card").unwrap();
    let mut wrong = rendered.image.clone();
    paint(
        &mut wrong,
        [card.x, card.y, card.w, card.h],
        density,
        [220, 20, 20, 255],
    );
    let report = compare_as(
        &project,
        &rendered,
        &capture,
        &wrong,
        Target::Compose,
        ExportTarget::Compose,
    );
    let found = card_colour(&report);
    assert!(!found.is_empty(), "{:#?}", report.findings);
    for f in &found {
        assert_eq!(f.severity, Severity::Error, "{f:?}");
        assert_eq!(f.actual["sampled"], true, "{f:?}");
    }
    assert!(!report.summary.pass, "{:#?}", report.summary);
}

fn shift(value: u8, by: i32) -> u8 {
    (i32::from(value) + by).clamp(0, 255) as u8
}

fn shifted_card(rendered: &Rendered, density: f64, by: i32) -> Image {
    let card = rendered.layout.walk().find(|b| b.id == "card").unwrap();
    let mut shifted = rendered.image.clone();
    let x0 = (card.x * density).round() as usize;
    let y0 = (card.y * density).round() as usize;
    let x1 = ((card.x + card.w) * density).round() as usize;
    let y1 = ((card.y + card.h) * density).round() as usize;
    for y in y0..y1 {
        for x in x0..x1 {
            let i = (y * shifted.width as usize + x) * 4;
            for c in 0..3 {
                shifted.rgba[i + c] = shift(shifted.rgba[i + c], by);
            }
        }
    }
    shifted
}

#[test]
fn compose_near_miss_fill_stays_a_warning() {
    let density = 2.0;
    let (project, rendered) = render(density);
    let capture = styled_capture(&rendered, density, "compose-host");
    let mut seen = None;
    for by in [-14, 14, -22, 22, -30, 30] {
        let shifted = shifted_card(&rendered, density, by);
        let report = compare_as(
            &project,
            &rendered,
            &capture,
            &shifted,
            Target::Compose,
            ExportTarget::Compose,
        );
        let found = card_colour(&report);
        if let Some(f) = found.first() {
            let distance = f.delta.as_ref().unwrap()["deltaE"].as_f64().unwrap();
            if distance > 3.0 && distance < 12.0 {
                seen = Some((found, report));
                break;
            }
        }
    }
    let (found, report) = seen.expect("no shift produced a deltaE between 3 and 12");
    for f in &found {
        assert_eq!(f.severity, Severity::Warn, "{f:?}");
        assert_eq!(f.actual["sampled"], true, "{f:?}");
    }
    assert!(
        report
            .findings
            .iter()
            .all(|f| f.kind != FindingKind::Color || f.severity != Severity::Error),
        "{:#?}",
        report.findings
    );
}

#[test]
fn compose_fill_mostly_covered_by_a_child_stays_a_warning() {
    let density = 2.0;
    let (project, rendered) = render(density);
    let card = rendered.layout.walk().find(|b| b.id == "card").unwrap();
    let image_child = json!({
        "id": null,
        "nativeType": "Image",
        "role": "image",
        "bounds": [card.x, card.y, card.w, card.h * 0.9],
        "styleSource": "exact",
        "children": []
    });
    let elements: Vec<Value> = rendered
        .layout
        .walk()
        .map(|b| {
            let mut e = element(&b.id, [b.x, b.y, b.w, b.h], None, "exact");
            if b.id == "card" {
                e["style"] = json!({"fontSize": 16});
                e["children"] = json!([image_child.clone()]);
            }
            e
        })
        .collect();
    let mut capture = capture_of(elements, 412.0, 915.0);
    capture.viewport.density = density;
    let mut wrong = rendered.image.clone();
    paint(
        &mut wrong,
        [card.x, card.y, card.w, card.h],
        density,
        [220, 20, 20, 255],
    );
    let report = compare_as(
        &project,
        &rendered,
        &capture,
        &wrong,
        Target::Compose,
        ExportTarget::Compose,
    );
    let found = card_colour(&report);
    assert!(!found.is_empty(), "{:#?}", report.findings);
    for f in &found {
        assert_eq!(f.severity, Severity::Warn, "{f:?}");
        assert_eq!(f.actual["sampled"], true, "{f:?}");
    }
}

fn dialog_capture(rendered: &Rendered, density: f64) -> Capture {
    let mut elements: Vec<Value> = rendered
        .layout
        .walk()
        .map(|b| element(&b.id, [b.x, b.y, b.w, b.h], None, "none"))
        .collect();
    let at = elements.iter().position(|e| e["id"] == "block").unwrap();
    let mut dialog = elements.remove(at);
    dialog["window"] = json!(1);
    elements.push(dialog);
    let mut capture = capture_of(elements, 412.0, 915.0);
    capture.viewport.density = density;
    capture
}

fn colour_severity(report: &protodactyl_compare::Report, node: &str) -> Vec<Severity> {
    report
        .findings
        .iter()
        .filter(|f| f.kind == FindingKind::Color && f.node.as_deref() == Some(node))
        .map(|f| f.severity)
        .collect()
}

#[test]
fn a_dialog_window_keeps_the_warning_behind_it_and_the_error_on_its_own_element() {
    let density = 2.0;
    let (project, rendered) = render(density);
    let capture = dialog_capture(&rendered, density);
    let mut wrong = rendered.image.clone();
    for id in ["card", "block"] {
        let b = rendered.layout.walk().find(|b| b.id == id).unwrap();
        paint(
            &mut wrong,
            [b.x, b.y, b.w, b.h],
            density,
            [220, 20, 20, 255],
        );
    }
    let report = compare(&project, &rendered, &capture, &wrong);
    let behind = colour_severity(&report, "card");
    assert!(!behind.is_empty(), "{:#?}", report.findings);
    assert!(behind.iter().all(|s| *s == Severity::Warn), "{behind:?}");
    let own = colour_severity(&report, "block");
    assert!(!own.is_empty(), "{:#?}", report.findings);
    assert!(own.iter().all(|s| *s == Severity::Error), "{own:?}");
}

#[test]
fn a_flat_capture_without_a_dialog_gives_an_error_on_the_first_element() {
    let density = 2.0;
    let (project, rendered) = render(density);
    let capture = compose_capture(&rendered, density);
    let tops: Vec<_> = capture
        .elements
        .iter()
        .map(|e| e.id.clone().unwrap())
        .collect();
    assert!(tops.len() > 3, "{tops:?}");
    let first = capture
        .elements
        .iter()
        .position(|e| e.id.as_deref() == Some("card"))
        .unwrap();
    assert!(first < capture.elements.len() - 1);
    let card = rendered.layout.walk().find(|b| b.id == "card").unwrap();
    let mut wrong = rendered.image.clone();
    paint(
        &mut wrong,
        [card.x, card.y, card.w, card.h],
        density,
        [220, 20, 20, 255],
    );
    let report = compare(&project, &rendered, &capture, &wrong);
    let found = colour_severity(&report, "card");
    assert!(!found.is_empty(), "{:#?}", report.findings);
    assert!(found.iter().all(|s| *s == Severity::Error), "{found:?}");
}

#[test]
fn device_capture_is_sampled() {
    let density = 2.0;
    let (project, rendered) = render(density);
    for source in [CaptureSource::Device, CaptureSource::Emulator] {
        let mut capture = compose_capture(&rendered, density);
        capture.source = source;
        let clean = compare(&project, &rendered, &capture, &rendered.image);
        let note = clean
            .notes
            .iter()
            .find(|n| n.contains("sampled from pixels"))
            .unwrap_or_else(|| panic!("{:#?}", clean.notes));
        assert!(note.contains("fill"), "{note}");

        let card = rendered.layout.walk().find(|b| b.id == "card").unwrap();
        let mut wrong = rendered.image.clone();
        paint(
            &mut wrong,
            [card.x, card.y, card.w, card.h],
            density,
            [220, 20, 20, 255],
        );
        let report = compare(&project, &rendered, &capture, &wrong);
        let colour = card_colour(&report);
        assert!(!colour.is_empty(), "{:#?}", report.findings);
        assert!(
            colour.iter().all(|f| f.actual["sampled"] == true),
            "{colour:?}"
        );
    }
}

#[test]
fn device_capture_does_not_sample_exact_fills() {
    let density = 2.0;
    let (_, rendered) = render(density);
    let mut capture = styled_capture(&rendered, density, "compose-host");
    capture.source = CaptureSource::Device;
    let out = sample_none_colours(&capture, Some(&rendered.image));
    assert!(out.marks.is_empty());
}
