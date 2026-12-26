use std::path::PathBuf;

use protodactyl_compare::{
    CompareInput, Finding, FindingKind, Normalized, compare_full, match_nodes, measure_visual,
    normalize,
};
use protodactyl_context::{ExportTarget, build_context};
use protodactyl_model::{Capture, CompareOpts, DiskAssets, Project, ScreenRef, Target};
use protodactyl_render::{Image, RenderOptions, Rendered, render_screen};

fn project_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/render")
}

fn capture(without: &[&str]) -> Capture {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/scroll/capture.json");
    let mut capture = Capture::load(&path).unwrap();
    capture
        .elements
        .retain(|e| !without.contains(&e.id.as_deref().unwrap_or("")));
    capture
}

fn report(capture: &Capture, screen: &str) -> protodactyl_compare::Report {
    let project = Project::load(&project_root()).unwrap();
    let assets = DiskAssets::new(project.design_dir());
    let sref = ScreenRef::parse(screen).unwrap();
    let options = RenderOptions {
        scale: 1.0,
        insets: Some(capture.viewport.safe_area.unwrap_or([0.0; 4])),
        ..RenderOptions::default()
    };
    let rendered = render_screen(&project, &sref, None, None, &assets, &options).unwrap();
    let bundle = build_context(&project, &sref, ExportTarget::Web, None, &assets).unwrap();
    let input = CompareInput {
        project: &project,
        rendered: &rendered,
        capture,
        capture_image: None,
        target: Target::Web,
        tagging: &bundle.tagging,
    };
    compare_full(
        &input,
        &project.manifest.tolerances,
        false,
        "2026-12-22T10:20:30Z",
    )
    .unwrap()
    .report
}

fn findings(capture: &Capture) -> Vec<Finding> {
    report(capture, "m10-scroll").findings
}

fn scrolled(without: &[&str]) -> Capture {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/scroll/capture-scrolled.json");
    let mut capture = Capture::load(&path).unwrap();
    capture
        .elements
        .retain(|e| !without.contains(&e.id.as_deref().unwrap_or("")));
    capture
}

fn missing(findings: &[Finding]) -> Vec<String> {
    findings
        .iter()
        .filter(|f| f.kind == FindingKind::Missing)
        .filter_map(|f| f.node.clone())
        .collect()
}

#[test]
fn offscreen_scrolled_nodes_are_not_missing() {
    let all = findings(&capture(&[]));
    let gone = missing(&all);
    assert!(!gone.contains(&"card-7".to_string()), "{all:#?}");
    assert!(!gone.contains(&"card-8".to_string()), "{all:#?}");
    assert!(!gone.contains(&"card-6".to_string()), "{all:#?}");
}

#[test]
fn partly_visible_missing_node_is_reported() {
    let all = findings(&capture(&["card-6"]));
    let gone = missing(&all);
    assert!(gone.contains(&"card-6".to_string()), "{all:#?}");
    assert!(!gone.contains(&"card-7".to_string()), "{all:#?}");
    assert!(!gone.contains(&"card-8".to_string()), "{all:#?}");
}

#[test]
fn offscreen_nodes_are_marked_in_the_normalized_nodes() {
    let project = Project::load(&project_root()).unwrap();
    let assets = DiskAssets::new(project.design_dir());
    let sref = ScreenRef::parse("m10-scroll").unwrap();
    let options = RenderOptions {
        scale: 1.0,
        insets: Some([0.0; 4]),
        ..RenderOptions::default()
    };
    let rendered = render_screen(&project, &sref, None, None, &assets, &options).unwrap();
    let bundle = build_context(&project, &sref, ExportTarget::Web, None, &assets).unwrap();
    let loaded = capture(&[]);
    let input = CompareInput {
        project: &project,
        rendered: &rendered,
        capture: &loaded,
        capture_image: None,
        target: Target::Web,
        tagging: &bundle.tagging,
    };
    let n = normalize(&input).unwrap();
    let flag = |id: &str| n.nodes.iter().find(|x| x.id == id).unwrap().offscreen;
    assert!(flag("card-7") && flag("card-8"));
    assert!(!flag("card-6") && !flag("card-5") && !flag("feed"));
    let card7 = rendered.layout.walk().find(|b| b.id == "card-7").unwrap();
    assert!(card7.offscreen);
}

#[test]
fn capture_safe_area_is_optional_and_round_trips() {
    let mut loaded = capture(&[]);
    assert_eq!(loaded.viewport.safe_area, None);
    loaded.viewport.safe_area = Some([59.0, 0.0, 34.0, 0.0]);
    let text = String::from_utf8(protodactyl_model::to_canonical_bytes(&loaded)).unwrap();
    let value: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        value["viewport"]["safeArea"],
        serde_json::json!([59, 0, 34, 0])
    );
    let plain = String::from_utf8(protodactyl_model::to_canonical_bytes(&capture(&[]))).unwrap();
    assert!(!plain.contains("safeArea"), "{plain}");
    let back = Capture::from_bytes(text.as_bytes(), "x").unwrap();
    assert_eq!(back.viewport.safe_area, Some([59.0, 0.0, 34.0, 0.0]));
}

#[test]
fn summary_missing_equals_the_missing_findings_in_the_default_state() {
    let report = report(&capture(&[]), "m10-scroll");
    let shown = missing(&report.findings).len();
    assert_eq!(report.summary.missing, shown, "{:#?}", report.summary);
}

#[test]
fn scrolled_state_with_every_visible_node_present_is_a_full_match() {
    let report = report(&scrolled(&[]), "m10-scroll@scrolled");
    assert_eq!(report.summary.missing, 0, "{:#?}", report.findings);
    assert_eq!(report.summary.match_rate, 1.0, "{:#?}", report.summary);
    assert_eq!(report.summary.errors, 0, "{:#?}", report.findings);
    assert_eq!(report.summary.warnings, 0, "{:#?}", report.findings);
    assert!(report.findings.is_empty(), "{:#?}", report.findings);
}

#[test]
fn scrolled_state_reports_a_dropped_on_screen_card() {
    let report = report(&scrolled(&["card-7"]), "m10-scroll@scrolled");
    let gone = missing(&report.findings);
    assert_eq!(gone, vec!["card-7".to_string()], "{:#?}", report.findings);
    assert_eq!(report.summary.missing, 1, "{:#?}", report.summary);
}

fn unscrolled_card_positions() -> Capture {
    let mut capture = scrolled(&[]);
    for element in &mut capture.elements {
        if element
            .id
            .as_deref()
            .is_some_and(|id| id.starts_with("card-"))
            && let Some(bounds) = element.bounds.as_mut()
        {
            bounds[1] += 120.0;
        }
    }
    capture
}

#[test]
fn capture_at_offset_zero_against_the_scrolled_state_names_the_offset() {
    let report = report(&unscrolled_card_positions(), "m10-scroll@scrolled");
    let cards: Vec<&Finding> = report
        .findings
        .iter()
        .filter(|f| {
            f.node
                .as_deref()
                .is_some_and(|n| n.starts_with("card-") || n == "feed")
        })
        .collect();

    assert!(!cards.is_empty(), "{:#?}", report.findings);
    assert!(
        cards
            .iter()
            .any(|f| f.hint.contains("scroll offset") && f.hint.contains("mockup's 120")),
        "{cards:#?}"
    );
}

fn normalized_with(project: &Project, loaded: &Capture) -> (Rendered, Normalized) {
    let assets = DiskAssets::new(project.design_dir());
    let sref = ScreenRef::parse("m10-scroll").unwrap();
    let options = RenderOptions {
        scale: 1.0,
        insets: Some([0.0; 4]),
        ..RenderOptions::default()
    };
    let rendered = render_screen(project, &sref, None, None, &assets, &options).unwrap();
    let bundle = build_context(project, &sref, ExportTarget::Web, None, &assets).unwrap();
    let input = CompareInput {
        project,
        rendered: &rendered,
        capture: loaded,
        capture_image: None,
        target: Target::Web,
        tagging: &bundle.tagging,
    };
    let normalized = normalize(&input).unwrap();
    (rendered, normalized)
}

fn ignoring(id: &str) -> Project {
    let mut project = Project::load(&project_root()).unwrap();
    let screen = project.screen_mut("m10-scroll").unwrap();
    screen.root.find_mut(id).unwrap().compare = Some(CompareOpts {
        ignore: true,
        ..CompareOpts::default()
    });
    project
}

#[test]
fn an_ignored_offscreen_node_does_not_blank_a_pixel_region() {
    let loaded = capture(&[]);
    let (_, off) = normalized_with(&ignoring("card-7"), &loaded);
    assert!(off.ignored_regions.is_empty(), "{:?}", off.ignored_regions);
    let (_, on) = normalized_with(&ignoring("card-3"), &loaded);
    assert!(
        on.ignored_regions.contains(&[16.0, 324.0, 361.0, 120.0]),
        "{:?}",
        on.ignored_regions
    );
}

fn painted(rendered: &Rendered, id: &str) -> Image {
    let b = rendered.layout.walk().find(|b| b.id == id).unwrap();
    let mut image = rendered.image.clone();
    let width = image.width as usize;
    for y in (b.y as usize)..((b.y + b.h) as usize) {
        for x in (b.x as usize)..((b.x + b.w) as usize) {
            let i = (y * width + x) * 4;
            image.rgba[i..i + 4].copy_from_slice(&[220, 20, 20, 255]);
        }
    }
    image
}

fn visual_nodes(normalized: &Normalized, rendered: &Rendered, image: &Image) -> Vec<String> {
    let project = Project::load(&project_root()).unwrap();
    let matching = match_nodes(normalized);
    measure_visual(
        normalized,
        &matching,
        &rendered.image,
        Some(image),
        &[],
        &project.manifest.tolerances,
    )
    .findings
    .iter()
    .filter(|f| f.kind == FindingKind::Visual)
    .filter_map(|f| f.node.clone())
    .collect()
}

#[test]
fn offscreen_nodes_are_left_out_of_the_pixel_pass_and_on_screen_ones_are_not() {
    let project = Project::load(&project_root()).unwrap();
    let (rendered, mut normalized) = normalized_with(&project, &capture(&[]));
    let image = painted(&rendered, "card-3");
    let shown = visual_nodes(&normalized, &rendered, &image);
    assert!(shown.contains(&"card-3".to_string()), "{shown:?}");
    normalized
        .nodes
        .iter_mut()
        .find(|n| n.id == "card-3")
        .unwrap()
        .offscreen = true;
    let hidden = visual_nodes(&normalized, &rendered, &image);
    assert!(!hidden.contains(&"card-3".to_string()), "{hidden:?}");
}

#[test]
fn the_scroll_offset_hint_is_left_off_when_only_the_first_row_moved() {
    let mut capture = scrolled(&[]);
    for element in &mut capture.elements {
        if element.id.as_deref() == Some("card-1")
            && let Some(bounds) = element.bounds.as_mut()
        {
            bounds[1] += 30.0;
        }
    }
    let report = report(&capture, "m10-scroll@scrolled");
    let spacing: Vec<&Finding> = report
        .findings
        .iter()
        .filter(|f| f.kind == FindingKind::Spacing)
        .collect();
    assert!(!spacing.is_empty(), "{:#?}", report.findings);
    assert!(
        spacing.iter().all(|f| !f.hint.contains("scroll offset")),
        "{spacing:#?}"
    );
}
