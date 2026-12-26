use std::path::PathBuf;

use protodactyl_compare::{CompareInput, MatchHow, Matching, Normalized, match_nodes, normalize};
use protodactyl_context::{ExportTarget, build_context};
use protodactyl_model::{
    AdapterInfo, Capture, CaptureSource, DiskAssets, Project, ScreenRef, StyleSource, SystemUi,
    Target,
};
use protodactyl_render::{RenderOptions, render_screen};

fn run(capture: impl Fn(&mut Capture)) -> (Normalized, Matching) {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/geo");
    let project = Project::load(&root).unwrap();
    let assets = DiskAssets::new(root.join("design"));
    let mut loaded = Capture::load(&root.join("base.json")).unwrap();
    capture(&mut loaded);
    let sref = ScreenRef::parse("login").unwrap();
    let opts = RenderOptions {
        scale: loaded.viewport.density,
        ..RenderOptions::default()
    };
    let rendered = render_screen(&project, &sref, None, None, &assets, &opts).unwrap();
    let bundle = build_context(&project, &sref, ExportTarget::Web, None, &assets).unwrap();
    let input = CompareInput {
        project: &project,
        rendered: &rendered,
        capture: &loaded,
        capture_image: None,
        target: Target::Web,
        tagging: &bundle.tagging,
    };
    let normalized = normalize(&input).unwrap();
    let matching = match_nodes(&normalized);
    (normalized, matching)
}

fn strip_root(capture: &mut Capture) {
    let children = std::mem::take(&mut capture.elements[0].children);
    capture.elements = children;
}

#[test]
fn tagged_root_is_bound_by_id() {
    let (normalized, matching) = run(|_| {});
    assert!(
        matching
            .pairs
            .iter()
            .any(|p| p.node == "root" && p.how == MatchHow::Id)
    );
    assert!(normalized.elements[0].style_source == StyleSource::Exact);
}

#[test]
fn capture_without_the_root_id_gets_a_synthetic_viewport_root() {
    let (normalized, matching) = run(strip_root);
    let pair = matching
        .pairs
        .iter()
        .find(|p| p.node == "root")
        .unwrap_or_else(|| panic!("root unbound: {matching:#?}"));
    assert_eq!(pair.how, MatchHow::Id);
    assert!(!matching.missing.contains(&"root".to_string()));
    let element = &normalized.elements[pair.element];
    assert_eq!(element.style_source, StyleSource::None);
    assert_eq!(element.bounds, Some([0.0, 0.0, 412.0, 915.0]));
    assert!(element.has_children);
    assert!(
        normalized.elements[1..]
            .iter()
            .filter(|e| e.depth == 1)
            .all(|e| e.parent == Some(pair.element))
    );
}

#[test]
fn a_hidden_or_nested_root_id_suppresses_the_synthetic_root() {
    let (normalized, matching) = run(|capture| {
        let root = capture.elements.remove(0);
        let mut wrapper = root.clone();
        wrapper.id = None;
        wrapper.children = vec![root];
        capture.elements = vec![wrapper];
    });
    assert!(
        matching
            .pairs
            .iter()
            .any(|p| p.node == "root" && p.how == MatchHow::Id)
    );
    assert_eq!(
        normalized
            .elements
            .iter()
            .filter(|e| e.native_type == "viewport")
            .count(),
        0
    );
}

#[test]
fn a_top_level_element_covering_the_viewport_keeps_heuristic_root_matching() {
    let (normalized, matching) = run(|capture| {
        capture.elements[0].id = None;
    });
    assert_eq!(
        normalized
            .elements
            .iter()
            .filter(|e| e.native_type == "viewport")
            .count(),
        0
    );
    let pair = matching.pairs.iter().find(|p| p.node == "root").unwrap();
    assert_eq!(pair.how, MatchHow::Heuristic);
}

#[test]
fn an_untagged_extra_image_never_raises_an_error() {
    use protodactyl_compare::{FindingKind, Severity, measure_geometry};
    use protodactyl_model::{CapturedStyle, Element};

    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/geo");
    let project = Project::load(&root).unwrap();
    let assets = DiskAssets::new(root.join("design"));
    let mut capture = Capture::load(&root.join("base.json")).unwrap();
    capture.elements[0].children.push(Element {
        id: None,
        native_type: "img".to_string(),
        role: "image".to_string(),
        bounds: Some([24.0, 600.0, 120.0, 80.0]),
        text: None,
        style: CapturedStyle::default(),
        style_source: StyleSource::Exact,
        visible: true,
        window: None,
        children: Vec::new(),
    });
    let sref = ScreenRef::parse("login").unwrap();
    let opts = RenderOptions {
        scale: capture.viewport.density,
        ..RenderOptions::default()
    };
    let rendered = render_screen(&project, &sref, None, None, &assets, &opts).unwrap();
    let bundle = build_context(&project, &sref, ExportTarget::Web, None, &assets).unwrap();
    let input = CompareInput {
        project: &project,
        rendered: &rendered,
        capture: &capture,
        capture_image: None,
        target: Target::Web,
        tagging: &bundle.tagging,
    };
    let normalized = normalize(&input).unwrap();
    let matching = match_nodes(&normalized);
    let findings = measure_geometry(&normalized, &matching, &project.manifest.tolerances);
    let extras: Vec<_> = findings
        .iter()
        .filter(|f| f.kind == FindingKind::Extra)
        .collect();
    assert!(extras.is_empty(), "{findings:#?}");
    assert!(matching.extra.is_empty());
    assert!(normalized.elements.iter().any(|e| e.native_type == "img"));
    assert!(findings.iter().all(|f| f.severity != Severity::Error));
}

#[test]
fn a_tagged_root_that_does_not_cover_the_viewport_is_not_the_root() {
    let (normalized, matching) = run(|capture| {
        capture.elements[0].bounds = Some([20.0, 30.0, 200.0, 100.0]);
    });
    let pair = matching.pairs.iter().find(|p| p.node == "root").unwrap();
    assert_eq!(normalized.elements[pair.element].native_type, "viewport");
    assert_eq!(
        normalized
            .elements
            .iter()
            .filter(|e| e.native_type == "viewport")
            .count(),
        1
    );
}

#[test]
fn two_covering_top_level_elements_get_a_synthetic_root() {
    let (normalized, matching) = run(|capture| {
        let mut second = capture.elements[0].clone();
        second.id = Some("overlay".to_string());
        second.children = Vec::new();
        capture.elements.push(second);
    });
    let pair = matching.pairs.iter().find(|p| p.node == "root").unwrap();
    assert_eq!(normalized.elements[pair.element].native_type, "viewport");
}

fn as_flutter_host(capture: &mut Capture) {
    capture.source = CaptureSource::FlutterHost;
    capture.system_ui = SystemUi::Excluded;
    capture.adapter = Some(AdapterInfo {
        name: "protodactyl_flutter".to_string(),
        version: "0.1.0".to_string(),
        framework_version: Some("3.50.3".to_string()),
    });
    capture.elements[0].id = None;
    capture.elements[0].native_type = "Material".to_string();
}

fn viewport_roots(normalized: &Normalized) -> usize {
    normalized
        .elements
        .iter()
        .filter(|e| e.native_type == "viewport")
        .count()
}

#[test]
fn flutter_host_untagged_root_pairs_heuristically() {
    let (normalized, matching) = run(as_flutter_host);
    assert_eq!(viewport_roots(&normalized), 0);
    let pair = matching.pairs.iter().find(|p| p.node == "root").unwrap();
    assert_eq!(pair.how, MatchHow::Heuristic);
    assert_eq!(normalized.elements[pair.element].native_type, "Material");
    assert!(normalized.elements[pair.element].bounds.is_some());
}

#[test]
fn flutter_host_two_covering_roots_control_gets_a_synthetic_root() {
    let (normalized, matching) = run(|capture| {
        as_flutter_host(capture);
        let mut second = capture.elements[0].clone();
        second.children = Vec::new();
        capture.elements.push(second);
    });
    assert_eq!(viewport_roots(&normalized), 1);
    let pair = matching.pairs.iter().find(|p| p.node == "root").unwrap();
    assert_eq!(normalized.elements[pair.element].native_type, "viewport");
}

fn as_compose_host(capture: &mut Capture) {
    capture.source = CaptureSource::ComposeHost;
    capture.system_ui = SystemUi::Excluded;
    capture.adapter = Some(AdapterInfo {
        name: "protodactyl-compose".to_string(),
        version: "0.1.0".to_string(),
        framework_version: Some("compose-ui 1.9.0; robolectric 4.18.1".to_string()),
    });
    capture.elements[0].id = None;
    capture.elements[0].native_type = "Box".to_string();
    capture.elements[0].style_source = StyleSource::None;
}

#[test]
fn compose_host_untagged_root_pairs_heuristically() {
    let (normalized, matching) = run(as_compose_host);
    assert_eq!(viewport_roots(&normalized), 0);
    let pair = matching.pairs.iter().find(|p| p.node == "root").unwrap();
    assert_eq!(pair.how, MatchHow::Heuristic);
    assert_eq!(normalized.elements[pair.element].native_type, "Box");
    assert!(normalized.elements[pair.element].bounds.is_some());
}

#[test]
fn compose_host_two_covering_roots_control_gets_a_synthetic_root() {
    let (normalized, matching) = run(|capture| {
        as_compose_host(capture);
        let mut second = capture.elements[0].clone();
        second.children = Vec::new();
        capture.elements.push(second);
    });
    assert_eq!(viewport_roots(&normalized), 1);
    let pair = matching.pairs.iter().find(|p| p.node == "root").unwrap();
    assert_eq!(normalized.elements[pair.element].native_type, "viewport");
}
