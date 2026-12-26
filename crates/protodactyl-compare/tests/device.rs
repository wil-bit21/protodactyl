use std::path::PathBuf;

use protodactyl_compare::{
    CompareInput, Finding, FindingKind, Report, Severity, compare_full, match_nodes,
    measure_visual, normalize,
};
use protodactyl_context::{ExportTarget, build_context};
use protodactyl_model::{Capture, DiskAssets, Project, ScreenRef, Target};
use protodactyl_render::{Image, RenderOptions, Rendered, render_screen};
use serde_json::{Value, json};

const DENSITY: f64 = 2.0;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/pixel")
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
        &ScreenRef::parse("login").unwrap(),
        None,
        None,
        &assets,
        &opts,
    )
    .unwrap();
    (project, rendered)
}

fn text_of(node: &protodactyl_model::ResolvedNode, id: &str) -> Option<String> {
    if node.id == id {
        return node.text.clone();
    }
    node.children.iter().find_map(|c| text_of(c, id))
}

fn device_capture(rendered: &Rendered, source: &str, system_ui: &str) -> Capture {
    let elements: Vec<Value> = rendered
        .layout
        .walk()
        .map(|b| {
            json!({
                "id": b.id,
                "nativeType": "android.view.View",
                "role": "none",
                "bounds": [b.x, b.y, b.w, b.h],
                "text": text_of(&rendered.resolved.root, &b.id),
                "styleSource": "exact",
                "children": []
            })
        })
        .collect();
    serde_json::from_value(json!({
        "schema": "protodactyl.capture/1",
        "source": source,
        "screen": "login",
        "state": "default",
        "device": "pixel-8",
        "viewport": {"width": 412.0, "height": 915.0, "density": DENSITY, "safeArea": [24.0, 0.0, 48.0, 0.0]},
        "image": "screen.png",
        "systemUi": system_ui,
        "elements": elements,
        "deviceInfo": {"fontScale": 1.0, "nightMode": false}
    }))
    .unwrap()
}

fn paint(image: &mut Image, b: [f64; 4], value: [u8; 4]) {
    let x0 = (b[0] * DENSITY).round() as usize;
    let y0 = (b[1] * DENSITY).round() as usize;
    let x1 = ((b[0] + b[2]) * DENSITY).round() as usize;
    let y1 = ((b[1] + b[3]) * DENSITY).round() as usize;
    for y in y0..y1 {
        for x in x0..x1 {
            let i = (y * image.width as usize + x) * 4;
            image.rgba[i..i + 4].copy_from_slice(&value);
        }
    }
}

fn compare(project: &Project, rendered: &Rendered, capture: &Capture, image: &Image) -> Report {
    let assets = DiskAssets::new(root().join("design"));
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

fn visual(report: &Report) -> Vec<&Finding> {
    report
        .findings
        .iter()
        .filter(|f| f.kind == FindingKind::Visual)
        .collect()
}

fn box_of(rendered: &Rendered, id: &str) -> [f64; 4] {
    let b = rendered.layout.walk().find(|b| b.id == id).unwrap();
    [b.x, b.y, b.w, b.h]
}

fn painted(source: &str, system_ui: &str, insets: [f64; 4], id: &str) -> (Report, Rendered) {
    let (project, rendered) = render();
    let mut capture = device_capture(&rendered, source, system_ui);
    capture.viewport.safe_area = Some(insets);
    let mut image = rendered.image.clone();
    paint(&mut image, box_of(&rendered, id), [220, 20, 20, 255]);
    let report = compare(&project, &rendered, &capture, &image);
    (report, rendered)
}

fn visual_nodes(report: &Report) -> Vec<String> {
    visual(report)
        .iter()
        .filter_map(|f| f.node.clone())
        .collect()
}

#[test]
fn bar_strips_are_ignored_regions() {
    let (_, rendered) = render();
    let card = box_of(&rendered, "card");
    let block = box_of(&rendered, "block");
    let top = card[1] + card[3];
    assert!(block[1] >= top);

    let (inside, _) = painted("device", "cropped", [top, 0.0, 0.0, 0.0], "card");
    assert!(visual_nodes(&inside).is_empty(), "{:#?}", inside.findings);

    let (below, _) = painted("device", "cropped", [top, 0.0, 0.0, 0.0], "block");
    assert_eq!(
        visual_nodes(&below),
        vec!["block".to_string()],
        "{:#?}",
        below.findings
    );

    let (kept, _) = painted("device", "cropped", [0.0; 4], "card");
    assert_eq!(
        visual_nodes(&kept),
        vec!["card".to_string()],
        "{:#?}",
        kept.findings
    );

    let bottom = 915.0 - block[1];
    let (nav, _) = painted("emulator", "cropped", [0.0, 0.0, bottom, 0.0], "block");
    assert!(visual_nodes(&nav).is_empty(), "{:#?}", nav.findings);
    let (above_nav, _) = painted("emulator", "cropped", [0.0, 0.0, bottom, 0.0], "card");
    assert_eq!(
        visual_nodes(&above_nav),
        vec!["card".to_string()],
        "{:#?}",
        above_nav.findings
    );
}

#[test]
fn side_insets_are_ignored_regions() {
    let (_, rendered) = render();
    let block = box_of(&rendered, "block");
    let left = block[0] + block[2];
    let (inside, _) = painted("device", "cropped", [0.0, 0.0, 0.0, left], "block");
    assert!(visual_nodes(&inside).is_empty(), "{:#?}", inside.findings);
    let (outside, _) = painted("device", "cropped", [0.0, 0.0, 0.0, 0.0], "block");
    assert_eq!(visual_nodes(&outside), vec!["block".to_string()]);
    let right = 412.0 - block[0];
    let (inside, _) = painted("device", "cropped", [0.0, right, 0.0, 0.0], "block");
    assert!(visual_nodes(&inside).is_empty(), "{:#?}", inside.findings);
}

#[test]
fn strips_are_kept_for_captures_that_are_not_cropped() {
    let (_, rendered) = render();
    let card = box_of(&rendered, "card");
    let (report, _) = painted(
        "device",
        "excluded",
        [card[1] + card[3], 0.0, 0.0, 0.0],
        "card",
    );
    assert_eq!(
        visual_nodes(&report),
        vec!["card".to_string()],
        "{:#?}",
        report.findings
    );
}

fn root_size_finding(report: &Report) -> &Finding {
    report
        .findings
        .iter()
        .find(|f| {
            f.kind == FindingKind::Size
                && f.severity == Severity::Error
                && f.node.as_deref() == Some("root")
        })
        .unwrap_or_else(|| panic!("{:#?}", report.findings))
}

#[test]
fn a_foreign_phone_gets_the_device_hint() {
    let (project, rendered) = render();
    let mut capture = device_capture(&rendered, "device", "cropped");
    capture.viewport.width = 411.43;
    capture.viewport.height = 914.29;
    let report = compare(&project, &rendered, &capture, &rendered.image);
    let hint = &root_size_finding(&report).hint;
    assert_eq!(
        hint,
        "the phone is 411.43x914.29 dp but the mockup device pixel-8 is 412x915; run protodactyl device add --from-adb and compare with --device <new id>"
    );
}

fn foreign_phone(project: &mut Project, capture: &mut Capture, ids: &[&str], density: f64) {
    capture.viewport.width = 411.43;
    capture.viewport.height = 914.29;
    let base = project.manifest.device("pixel-8").unwrap();
    for id in ids {
        let mut profile = base.clone();
        profile.id = id.to_string();
        profile.width = 411.43;
        profile.height = 914.29;
        profile.density = density;
        project.manifest.devices.push(profile);
    }
}

#[test]
fn a_foreign_phone_with_a_matching_profile_is_pointed_at_it() {
    let (mut project, rendered) = render();
    let mut capture = device_capture(&rendered, "device", "cropped");
    foreign_phone(&mut project, &mut capture, &["my-phone"], DENSITY);
    let report = compare(&project, &rendered, &capture, &rendered.image);
    let hint = &root_size_finding(&report).hint;
    assert_eq!(
        hint,
        "the phone is 411.43x914.29 dp but the mockup device pixel-8 is 412x915; the device profile my-phone matches this capture: compare with --device my-phone"
    );
}

#[test]
fn the_profile_the_capture_was_taken_with_is_named_first() {
    let (mut project, rendered) = render();
    let mut capture = device_capture(&rendered, "emulator", "cropped");
    foreign_phone(&mut project, &mut capture, &["alpha", "my-phone"], DENSITY);
    capture.device = "my-phone".to_string();
    let report = compare(&project, &rendered, &capture, &rendered.image);
    let hint = &root_size_finding(&report).hint;
    assert!(hint.contains("--device my-phone"), "{hint}");
    assert!(!hint.contains("device add"), "{hint}");
}

#[test]
fn a_profile_with_another_density_is_not_a_match() {
    let (mut project, rendered) = render();
    let mut capture = device_capture(&rendered, "device", "cropped");
    foreign_phone(&mut project, &mut capture, &["my-phone"], 3.0);
    let report = compare(&project, &rendered, &capture, &rendered.image);
    let hint = &root_size_finding(&report).hint;
    assert!(
        hint.ends_with("run protodactyl device add --from-adb and compare with --device <new id>"),
        "{hint}"
    );
}

#[test]
fn a_foreign_browser_keeps_the_viewport_hint() {
    let (project, rendered) = render();
    let mut capture = device_capture(&rendered, "web", "excluded");
    capture.viewport.width = 400.0;
    let report = compare(&project, &rendered, &capture, &rendered.image);
    let hint = &root_size_finding(&report).hint;
    assert!(hint.contains("check the viewport meta tag"), "{hint}");
}

#[test]
fn a_device_report_carries_its_notes() {
    let (project, rendered) = render();
    let mut capture = device_capture(&rendered, "device", "cropped");
    capture.device_info =
        serde_json::from_value(json!({"fontScale": 1.3, "nightMode": false, "clippedElements": 3}))
            .unwrap();
    let report = compare(&project, &rendered, &capture, &rendered.image);
    let notes = &report.notes;
    assert!(
        notes.contains(&"font scale is 1.3; text sizes will differ".to_string()),
        "{notes:#?}"
    );
    assert!(
        notes.contains(
            &"3 elements are cut by a scroll container on the device; their size is the visible part"
                .to_string()
        ),
        "{notes:#?}"
    );
    assert!(
        notes.contains(&"font sizes are not checked on device captures".to_string()),
        "{notes:#?}"
    );
}

#[test]
fn a_plain_device_report_has_no_font_scale_or_clip_note() {
    let (project, rendered) = render();
    let capture = device_capture(&rendered, "emulator", "cropped");
    let report = compare(&project, &rendered, &capture, &rendered.image);
    assert!(
        report
            .notes
            .iter()
            .all(|n| !n.contains("font scale") && !n.contains("scroll container")),
        "{:#?}",
        report.notes
    );
    assert!(
        report
            .notes
            .contains(&"font sizes are not checked on device captures".to_string())
    );
}

#[test]
fn a_non_device_capture_gets_no_device_notes() {
    let (project, rendered) = render();
    let mut capture = device_capture(&rendered, "web", "excluded");
    capture.device_info =
        serde_json::from_value(json!({"fontScale": 1.3, "nightMode": true, "clippedElements": 3}))
            .unwrap();
    let report = compare(&project, &rendered, &capture, &rendered.image);
    assert!(
        report.notes.iter().all(|n| !n.contains("font scale")
            && !n.contains("scroll container")
            && !n.contains("device captures")),
        "{:#?}",
        report.notes
    );
}

fn without(
    rendered: &Rendered,
    source: &str,
    system_ui: &str,
    insets: [f64; 4],
    drop: &[&str],
) -> Capture {
    let mut capture = device_capture(rendered, source, system_ui);
    capture.viewport.safe_area = Some(insets);
    capture
        .elements
        .retain(|e| !drop.iter().any(|d| e.id.as_deref() == Some(*d)));
    capture
}

fn node_findings<'a>(report: &'a Report, id: &str) -> Vec<&'a Finding> {
    report
        .findings
        .iter()
        .filter(|f| f.node.as_deref() == Some(id))
        .collect()
}

#[test]
fn a_node_wholly_inside_the_status_bar_strip_is_not_missing() {
    let (project, rendered) = render();
    let title = box_of(&rendered, "title");
    let top = title[1] + title[3];
    let capture = without(
        &rendered,
        "device",
        "cropped",
        [top, 0.0, 0.0, 0.0],
        &["title"],
    );
    let report = compare(&project, &rendered, &capture, &rendered.image);
    assert!(
        node_findings(&report, "title").is_empty(),
        "{:#?}",
        report.findings
    );
    assert!(report.summary.pass, "{:#?}", report.findings);
}

#[test]
fn a_node_wholly_inside_the_bottom_strip_is_not_missing() {
    let (project, rendered) = render();
    let block = box_of(&rendered, "block");
    let bottom = 915.0 - block[1];
    let capture = without(
        &rendered,
        "emulator",
        "cropped",
        [0.0, 0.0, bottom, 0.0],
        &["block", "dot"],
    );
    let report = compare(&project, &rendered, &capture, &rendered.image);
    assert!(
        node_findings(&report, "block").is_empty(),
        "{:#?}",
        report.findings
    );
    assert!(
        node_findings(&report, "dot").is_empty(),
        "{:#?}",
        report.findings
    );
    assert!(report.summary.pass, "{:#?}", report.findings);
}

#[test]
fn nodes_in_a_strip_are_still_missing_without_a_cropped_capture() {
    let (project, rendered) = render();
    let title = box_of(&rendered, "title");
    let top = title[1] + title[3];
    for system_ui in ["excluded", "included"] {
        let capture = without(
            &rendered,
            "device",
            system_ui,
            [top, 0.0, 0.0, 0.0],
            &["title"],
        );
        let report = compare(&project, &rendered, &capture, &rendered.image);
        let missing: Vec<_> = node_findings(&report, "title")
            .into_iter()
            .filter(|f| f.kind == FindingKind::Missing)
            .collect();
        assert_eq!(missing.len(), 1, "{system_ui}: {:#?}", report.findings);
    }
    let capture = without(
        &rendered,
        "web",
        "excluded",
        [top, 0.0, 0.0, 0.0],
        &["title"],
    );
    let report = compare(&project, &rendered, &capture, &rendered.image);
    assert_eq!(
        node_findings(&report, "title")
            .iter()
            .filter(|f| f.kind == FindingKind::Missing)
            .count(),
        1
    );
}

#[test]
fn a_node_straddling_a_strip_edge_is_still_matched_and_measured() {
    let (project, rendered) = render();
    let block = box_of(&rendered, "block");
    let bottom = 915.0 - (block[1] + block[3] / 2.0);
    let capture = without(&rendered, "device", "cropped", [0.0, 0.0, bottom, 0.0], &[]);
    let report = compare(&project, &rendered, &capture, &rendered.image);
    assert!(
        node_findings(&report, "block").is_empty(),
        "{:#?}",
        report.findings
    );

    let mut wider = capture.clone();
    let element = wider
        .elements
        .iter_mut()
        .find(|e| e.id.as_deref() == Some("block"))
        .unwrap();
    let b = element.bounds.as_mut().unwrap();
    b[2] += 20.0;
    let report = compare(&project, &rendered, &wider, &rendered.image);
    assert!(
        node_findings(&report, "block")
            .iter()
            .any(|f| f.kind == FindingKind::Size),
        "{:#?}",
        report.findings
    );

    let mut gone = capture.clone();
    gone.elements.retain(|e| e.id.as_deref() != Some("block"));
    let report = compare(&project, &rendered, &gone, &rendered.image);
    assert!(
        node_findings(&report, "block")
            .iter()
            .any(|f| f.kind == FindingKind::Missing),
        "{:#?}",
        report.findings
    );
}

fn normalized_for(
    capture: &Capture,
    rendered: &Rendered,
    project: &Project,
) -> protodactyl_compare::Normalized {
    let assets = DiskAssets::new(root().join("design"));
    let sref = ScreenRef::parse("login").unwrap();
    let bundle = build_context(project, &sref, ExportTarget::Compose, None, &assets).unwrap();
    let input = CompareInput {
        project,
        rendered,
        capture,
        capture_image: Some(&rendered.image),
        target: Target::Compose,
        tagging: &bundle.tagging,
    };
    normalize(&input).unwrap()
}

#[test]
fn the_strip_rectangles_are_exact() {
    let (project, rendered) = render();
    let mut capture = device_capture(&rendered, "device", "cropped");
    capture.viewport.safe_area = Some([24.0, 10.0, 48.0, 6.0]);
    let n = normalized_for(&capture, &rendered, &project);
    assert_eq!(
        n.ignored_regions,
        vec![
            [0.0, 0.0, 412.0, 24.0],
            [0.0, 867.0, 412.0, 48.0],
            [0.0, 0.0, 6.0, 915.0],
            [402.0, 0.0, 10.0, 915.0],
        ]
    );
    capture.viewport.safe_area = Some([0.0, 0.0, 0.0, 0.0]);
    assert!(
        normalized_for(&capture, &rendered, &project)
            .ignored_regions
            .is_empty()
    );
    capture.viewport.safe_area = Some([-3.0, 0.0, 12.0, 0.0]);
    assert_eq!(
        normalized_for(&capture, &rendered, &project).ignored_regions,
        vec![[0.0, 867.0 + 36.0, 412.0, 12.0]]
    );
    let plain = device_capture(&rendered, "device", "excluded");
    assert!(
        normalized_for(&plain, &rendered, &project)
            .ignored_regions
            .is_empty()
    );
}

fn mask_after(
    capture: &Capture,
    rendered: &Rendered,
    project: &Project,
    changed: [f64; 4],
) -> (Vec<bool>, usize) {
    let n = normalized_for(capture, rendered, project);
    let matching = match_nodes(&n);
    let mut image = rendered.image.clone();
    paint(&mut image, changed, [220, 20, 20, 255]);
    let outcome = measure_visual(
        &n,
        &matching,
        &rendered.image,
        Some(&image),
        &[],
        &project.manifest.tolerances,
    );
    let diff = outcome.diff.unwrap();
    (diff.mask, diff.width)
}

fn row_changed(mask: &[bool], width: usize, row: usize) -> usize {
    mask[row * width..(row + 1) * width]
        .iter()
        .filter(|c| **c)
        .count()
}

#[test]
fn the_strip_edge_is_exact_in_pixels() {
    let (project, rendered) = render();
    let mut capture = device_capture(&rendered, "device", "cropped");
    capture.viewport.safe_area = Some([24.0, 10.0, 48.0, 6.0]);
    let top_rows = (24.0 * DENSITY) as usize;
    let bottom_start = (867.0 * DENSITY) as usize;

    let row = |y: usize| [0.0, y as f64 / DENSITY, 412.0, 1.0 / DENSITY];
    let (mask, w) = mask_after(&capture, &rendered, &project, row(top_rows - 1));
    assert_eq!(row_changed(&mask, w, top_rows - 1), 0);
    let (mask, w) = mask_after(&capture, &rendered, &project, row(top_rows));
    assert_eq!(
        row_changed(&mask, w, top_rows),
        (402.0 * DENSITY) as usize - (6.0 * DENSITY) as usize
    );
    let (mask, w) = mask_after(&capture, &rendered, &project, row(bottom_start - 1));
    assert!(row_changed(&mask, w, bottom_start - 1) > 0);
    let (mask, w) = mask_after(&capture, &rendered, &project, row(bottom_start));
    assert_eq!(row_changed(&mask, w, bottom_start), 0);

    let column = |x: usize| [x as f64 / DENSITY, 100.0, 1.0 / DENSITY, 400.0];
    let left_cols = (6.0 * DENSITY) as usize;
    let right_start = (402.0 * DENSITY) as usize;
    let count_col = |mask: &[bool], w: usize, x: usize| {
        (0..915 * DENSITY as usize)
            .filter(|y| mask[y * w + x])
            .count()
    };
    let (mask, w) = mask_after(&capture, &rendered, &project, column(left_cols - 1));
    assert_eq!(count_col(&mask, w, left_cols - 1), 0);
    let (mask, w) = mask_after(&capture, &rendered, &project, column(left_cols));
    assert!(count_col(&mask, w, left_cols) > 0);
    let (mask, w) = mask_after(&capture, &rendered, &project, column(right_start - 1));
    assert!(count_col(&mask, w, right_start - 1) > 0);
    let (mask, w) = mask_after(&capture, &rendered, &project, column(right_start));
    assert_eq!(count_col(&mask, w, right_start), 0);
}

#[test]
fn one_clipped_element_gets_the_singular_note() {
    let (project, rendered) = render();
    let mut capture = device_capture(&rendered, "device", "cropped");
    capture.device_info =
        serde_json::from_value(json!({"fontScale": 1.0, "nightMode": false, "clippedElements": 1}))
            .unwrap();
    let report = compare(&project, &rendered, &capture, &rendered.image);
    assert!(
        report.notes.contains(
            &"1 element is cut by a scroll container on the device; its size is the visible part"
                .to_string()
        ),
        "{:#?}",
        report.notes
    );
}
