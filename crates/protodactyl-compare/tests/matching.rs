use std::path::PathBuf;

use protodactyl_compare::{CompareInput, MatchHow, Matching, Normalized, match_nodes, normalize};
use protodactyl_context::{ExportTarget, build_context};
use protodactyl_model::{Capture, DiskAssets, Element, Project, ScreenRef, Target};
use protodactyl_render::{RenderOptions, render_screen};

struct Run {
    normalized: Normalized,
    matching: Matching,
    capture: Capture,
}

fn run(name: &str) -> Run {
    try_run(name, "capture.json", None).unwrap()
}

fn try_run(name: &str, capture_file: &str, scale: Option<f64>) -> protodactyl_model::Result<Run> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    let project = Project::load(&root).unwrap();
    let assets = DiskAssets::new(root.join("design"));
    let capture = Capture::load(&root.join(capture_file)).unwrap();
    let sref = ScreenRef::parse("login").unwrap();
    let opts = RenderOptions {
        scale: scale.unwrap_or(capture.viewport.density),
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
    let normalized = normalize(&input)?;
    let matching = match_nodes(&normalized);
    Ok(Run {
        normalized,
        matching,
        capture,
    })
}

fn pair<'a>(run: &'a Run, node: &str) -> &'a protodactyl_compare::Pair {
    run.matching
        .pairs
        .iter()
        .find(|p| p.node == node)
        .unwrap_or_else(|| panic!("node {node} has no pair"))
}

fn element_text<'a>(run: &'a Run, node: &str) -> &'a str {
    run.normalized.elements[pair(run, node).element]
        .text
        .as_deref()
        .unwrap()
}

fn count_elements(elements: &[Element]) -> usize {
    elements
        .iter()
        .map(|e| 1 + count_elements(&e.children))
        .sum()
}

fn node_ids(run: &Run) -> Vec<&str> {
    run.normalized.nodes.iter().map(|n| n.id.as_str()).collect()
}

#[test]
fn exact_ids_match_first() {
    let m = run("exact");
    assert_eq!(m.matching.pairs.len(), 5);
    assert_eq!(node_ids(&m).len(), 5);
    assert!(m.matching.pairs.iter().all(|p| p.how == MatchHow::Id));
    assert!(m.matching.missing.is_empty() && m.matching.extra.is_empty());
    assert_eq!(pair(&m, "submit.label").how, MatchHow::Id);
}

#[test]
fn id_tag_prefix_is_stripped_from_captured_ids() {
    let m = run("exact");
    let ids: Vec<_> = m
        .normalized
        .elements
        .iter()
        .filter_map(|e| e.id.as_deref())
        .collect();
    assert!(ids.contains(&"title"));
    assert!(ids.iter().all(|id| !id.starts_with("mock-")));
}

#[test]
fn normalize_drops_invisible_and_keeps_boundless_elements() {
    let m = run("exact");
    assert_eq!(count_elements(&m.capture.elements), 7);
    assert_eq!(m.normalized.elements.len(), 6);
    assert!(
        m.normalized
            .elements
            .iter()
            .all(|e| e.id.as_deref() != Some("hidden"))
    );
    let boundless = m
        .normalized
        .elements
        .iter()
        .find(|e| e.id.as_deref() == Some("boundless"))
        .unwrap();
    assert_eq!(boundless.bounds, None);
    let label = m
        .normalized
        .elements
        .iter()
        .position(|e| e.id.as_deref() == Some("submit.label"))
        .unwrap();
    let parent = m.normalized.elements[label].parent.unwrap();
    assert_eq!(m.normalized.elements[parent].id.as_deref(), Some("submit"));
}

#[test]
fn viewport_mismatch_is_recorded() {
    let control = run("exact");
    assert_eq!(control.normalized.viewport_mismatch, None);
    assert_eq!(control.normalized.density, 2.625);

    let m = try_run("exact", "capture-viewport.json", None).unwrap();
    assert_eq!(m.normalized.viewport_mismatch, Some((390.0, 844.0)));
}

#[test]
fn wrong_render_density_is_rejected() {
    let err = try_run("exact", "capture.json", Some(1.0))
        .err()
        .expect("density mismatch must fail");
    assert_eq!(err.code, protodactyl_model::ErrorCode::InvalidValue);
    assert!(err.message.contains("1.000"), "{}", err.message);
    assert!(err.message.contains("2.625"), "{}", err.message);
}

#[test]
fn hidden_mockup_nodes_are_excluded() {
    let control = run("hidden-node-control");
    assert!(node_ids(&control).contains(&"secret"));
    assert_eq!(control.matching.missing, vec!["secret"]);

    let m = run("hidden-node");
    assert!(!node_ids(&m).contains(&"secret"));
    assert!(m.matching.missing.is_empty());
    assert!(m.matching.pairs.iter().all(|p| p.node != "secret"));
    assert_eq!(m.matching.pairs.len(), 2);
}

#[test]
fn heuristic_matches_untagged_by_text_and_box() {
    let m = run("untagged");
    assert_eq!(m.matching.pairs.len(), 5);
    assert_eq!(pair(&m, "title").how, MatchHow::Heuristic);
    assert_eq!(element_text(&m, "title"), "Welcome back");
    assert_eq!(element_text(&m, "subtitle"), "Sign in to continue");
    assert_eq!(element_text(&m, "submit.label"), "Sign in");
    let submit = &m.normalized.elements[pair(&m, "submit").element];
    assert_eq!(submit.role, "button");
    assert!(m.matching.missing.is_empty() && m.matching.extra.is_empty());
}

#[test]
fn missing_and_extra() {
    let m = run("missing-extra");
    assert_eq!(m.matching.pairs.len(), 3);
    assert_eq!(m.matching.missing, vec!["forgot-link"]);
    assert_eq!(m.matching.extra.len(), 1);
    assert_eq!(
        m.normalized.elements[m.matching.extra[0]].text.as_deref(),
        Some("Need help?")
    );
}

#[test]
fn more_nodes_than_elements_does_not_panic() {
    let m = run("sparse");
    assert!(m.normalized.nodes.len() > m.normalized.elements.len());
    assert_eq!(pair(&m, "title").how, MatchHow::Heuristic);
    assert_eq!(element_text(&m, "title"), "Welcome back");
    assert_eq!(
        m.matching.missing,
        vec!["subtitle", "submit", "submit.label"]
    );
    assert!(m.matching.extra.is_empty());
}

#[test]
fn ignored_nodes_are_out() {
    let control = run("ignored-map-control");
    assert!(node_ids(&control).contains(&"map"));
    assert_eq!(pair(&control, "map").how, MatchHow::Id);
    assert_eq!(control.matching.extra.len(), 1);
    assert_eq!(
        control.normalized.elements[control.matching.extra[0]]
            .text
            .as_deref(),
        Some("OpenStreetMap contributors")
    );

    let m = run("ignored-map");
    let ids = node_ids(&m);
    assert!(!ids.contains(&"map") && !ids.contains(&"pin"));
    assert_eq!(m.matching.pairs.len(), 2);
    assert!(m.matching.missing.is_empty());
    assert!(m.matching.extra.is_empty());
    assert!(m.normalized.elements.iter().all(|e| {
        !matches!(e.id.as_deref(), Some("map") | Some("pin"))
            && e.text.as_deref() != Some("OpenStreetMap contributors")
    }));
    assert!(
        m.normalized
            .ignored_regions
            .contains(&[24.0, 72.0, 364.0, 200.0])
    );
}

#[test]
fn matching_is_deterministic() {
    assert_eq!(run("untagged").matching, run("untagged").matching);
}

#[test]
fn narrow_layout_render_is_not_rejected() {
    let m = try_run("narrow", "capture.json", None).unwrap();
    assert_eq!(m.normalized.density, 2.6354166);
    assert_eq!(m.normalized.viewport_mismatch, None);
}
