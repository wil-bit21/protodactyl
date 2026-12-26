use std::path::PathBuf;

use protodactyl_compare::{
    CompareInput, Finding, FindingKind, Severity, effective_tolerances, match_nodes,
    measure_geometry, normalize,
};
use protodactyl_context::{ExportTarget, build_context};
use protodactyl_model::{Capture, CompareOpts, DiskAssets, Project, ScreenRef, Target, Tolerances};
use protodactyl_render::{RenderOptions, render_screen};
use serde_json::json;

fn measure(fixture: &str, capture_file: &str) -> Vec<Finding> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(fixture);
    let project = Project::load(&root).unwrap();
    let assets = DiskAssets::new(root.join("design"));
    let capture = Capture::load(&root.join(capture_file)).unwrap();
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
    measure_geometry(&normalized, &matching, &project.manifest.tolerances)
}

fn viewport_fixture(fixture: &str, capture: &str) -> Vec<Finding> {
    measure(fixture, &format!("{capture}.json"))
}

fn geo(capture: &str) -> Vec<Finding> {
    measure("geo", &format!("{capture}.json"))
}

fn of_kind<'a>(findings: &'a [Finding], kind: FindingKind, node: &str) -> Vec<&'a Finding> {
    findings
        .iter()
        .filter(|f| f.kind == kind && f.node.as_deref() == Some(node))
        .collect()
}

fn one<'a>(findings: &'a [Finding], kind: FindingKind, node: &str) -> &'a Finding {
    let found = of_kind(findings, kind, node);
    assert_eq!(found.len(), 1, "{kind:?} on {node}: {findings:#?}");
    found[0]
}

fn none_of(findings: &[Finding], kind: FindingKind) {
    let found: Vec<_> = findings.iter().filter(|f| f.kind == kind).collect();
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn matching_capture_is_silent() {
    assert_eq!(geo("base"), Vec::<Finding>::new());
}

#[test]
fn position_off_by_8_is_error() {
    let findings = geo("title-down-8");
    let f = one(&findings, FindingKind::Position, "title");
    assert_eq!(f.severity, Severity::Error);
    assert_eq!(f.delta, Some(json!({"x": 0, "y": 8})));
    assert_eq!(f.expected, json!({"x": 24, "y": 24}));
    assert_eq!(f.actual, json!({"x": 24, "y": 32}));
    assert!(f.hint.starts_with("move `title` up by 8"), "{}", f.hint);
}

#[test]
fn within_tolerance_is_silent() {
    assert_eq!(geo("title-at-tol"), Vec::<Finding>::new());
}

#[test]
fn tagged_just_over_tolerance_is_error() {
    let findings = geo("title-over-tol");
    let f = one(&findings, FindingKind::Position, "title");
    assert_eq!(f.severity, Severity::Error);
}

#[test]
fn untagged_position_severity_follows_the_2x_rule() {
    let warn = geo("card-over-tol");
    assert_eq!(
        one(&warn, FindingKind::Position, "card").severity,
        Severity::Warn
    );
    let edge = geo("card-at-2tol");
    assert_eq!(
        one(&edge, FindingKind::Position, "card").severity,
        Severity::Warn
    );
    let error = geo("card-over-2tol");
    assert_eq!(
        one(&error, FindingKind::Position, "card").severity,
        Severity::Error
    );
}

#[test]
fn size_findings_follow_the_same_rules() {
    let warn = geo("card-taller");
    let f = one(&warn, FindingKind::Size, "card");
    assert_eq!(f.severity, Severity::Warn);
    assert_eq!(f.delta, Some(json!({"w": 0, "h": 3})));
    assert!(
        f.hint.starts_with("decrease height of `card` by 3"),
        "{}",
        f.hint
    );
    let error = geo("card-much-taller");
    assert_eq!(
        one(&error, FindingKind::Size, "card").severity,
        Severity::Error
    );
    let tagged = geo("title-wider");
    let f = one(&tagged, FindingKind::Size, "title");
    assert_eq!(f.severity, Severity::Error);
    assert_eq!(f.delta, Some(json!({"w": 4, "h": 0})));
}

#[test]
fn gap_difference_names_both_nodes() {
    let findings = geo("gap");
    let f = one(&findings, FindingKind::Spacing, "subtitle");
    assert_eq!(f.severity, Severity::Warn);
    assert_eq!(f.delta, Some(json!(8)));
    assert!(
        f.hint
            .starts_with("decrease gap between `title` and `subtitle` by 8"),
        "{}",
        f.hint
    );
}

#[test]
fn padding_difference_names_the_parent() {
    let findings = geo("title-down-8");
    let f = one(&findings, FindingKind::Spacing, "root");
    assert_eq!(f.severity, Severity::Warn);
    assert!(
        f.hint.starts_with("decrease top padding of `root` by 8"),
        "{}",
        f.hint
    );
}

#[test]
fn per_node_tolerance_overrides() {
    let findings = geo("override");
    let card = one(&findings, FindingKind::Position, "card");
    assert_eq!(card.severity, Severity::Error);
    assert!(of_kind(&findings, FindingKind::Position, "badge").is_empty());
}

#[test]
fn non_default_tolerance_is_strict() {
    let findings = geo("override-strict");
    let badge = one(&findings, FindingKind::Position, "badge");
    assert_eq!(badge.severity, Severity::Error);
}

#[test]
fn viewport_mismatch_reported_once() {
    let findings = geo("viewport");
    let f = one(&findings, FindingKind::Size, "root");
    assert_eq!(f.severity, Severity::Error);
    assert_eq!(f.expected, json!({"w": 412, "h": 915}));
    assert_eq!(f.actual, json!({"w": 390, "h": 844}));
    assert_eq!(f.delta, Some(json!({"w": -22, "h": -71})));
    assert!(f.hint.contains("viewport meta tag"), "{}", f.hint);
    assert_eq!(
        findings
            .iter()
            .filter(|f| f.kind == FindingKind::Size)
            .count(),
        1
    );
    assert!(of_kind(&findings, FindingKind::Size, "submit").is_empty());
    none_of(&findings, FindingKind::Spacing);
    none_of(&findings, FindingKind::Position);
    assert_eq!(findings.len(), 1, "{findings:#?}");
}

#[test]
fn fixed_size_child_still_reports_under_viewport_mismatch() {
    let findings = geo("viewport-fixed-wrong");
    let card = one(&findings, FindingKind::Size, "card");
    assert_eq!(card.delta, Some(json!({"w": 0, "h": 10})));
    one(&findings, FindingKind::Size, "root");
    assert!(of_kind(&findings, FindingKind::Size, "submit").is_empty());
}

#[test]
fn untagged_exactly_at_tolerance_is_silent() {
    assert_eq!(geo("card-at-tol"), Vec::<Finding>::new());
}

#[test]
fn per_node_size_override_applies() {
    assert_eq!(geo("chip-size-ok"), Vec::<Finding>::new());
    let over = geo("chip-size-over");
    let f = one(&over, FindingKind::Size, "chip");
    assert_eq!(f.severity, Severity::Error);
}

#[test]
fn size_override_equal_to_default_is_strict() {
    let findings = geo("pill-size");
    let f = one(&findings, FindingKind::Size, "pill");
    assert_eq!(f.severity, Severity::Error);
    assert_eq!(f.delta, Some(json!({"w": 3, "h": 0})));
}

#[test]
fn parent_shift_does_not_cascade() {
    let findings = geo("submit-shifted");
    let positions: Vec<_> = findings
        .iter()
        .filter(|f| f.kind == FindingKind::Position)
        .map(|f| f.node.as_deref().unwrap())
        .collect();
    assert_eq!(positions, vec!["submit"]);
}

#[test]
fn cross_axis_offset_names_align() {
    let findings = geo("title-x");
    let f = one(&findings, FindingKind::Position, "title");
    assert!(f.hint.starts_with("check align of `root`"), "{}", f.hint);
    assert_eq!(f.delta, Some(json!({"x": 16, "y": 0})));
}

#[test]
fn missing_interactive_is_error() {
    let findings = measure("missing-extra", "capture.json");
    let missing = one(&findings, FindingKind::Missing, "forgot-link");
    assert_eq!(missing.severity, Severity::Error);
    assert!(
        missing.hint.starts_with("add `forgot-link`"),
        "{}",
        missing.hint
    );
    let extra: Vec<_> = findings
        .iter()
        .filter(|f| f.kind == FindingKind::Extra)
        .collect();
    assert_eq!(extra.len(), 1);
    assert_eq!(extra[0].severity, Severity::Error);
    assert_eq!(extra[0].node, None);
    assert_eq!(extra[0].actual["text"], json!("Need help?"));
}

#[test]
fn missing_untagged_is_warn() {
    let findings = geo("card-gone");
    let f = one(&findings, FindingKind::Missing, "card");
    assert_eq!(f.severity, Severity::Warn);
}

#[test]
fn effective_tolerance_reads_node_overrides() {
    let base = Tolerances::default();
    let none = effective_tolerances(None, &base);
    assert_eq!(none, base);
    let opts = CompareOpts {
        position: Some(9.0),
        font_size: Some(1.5),
        ..CompareOpts::default()
    };
    let over = effective_tolerances(Some(&opts), &base);
    assert_eq!(over.position, 9.0);
    assert_eq!(over.size, 2.0);
    assert_eq!(over.font_size, 1.5);
    assert_eq!(over.color_delta_e, 3.0);
}

#[test]
fn finding_serialises_to_spec_fields() {
    let findings = geo("title-down-8");
    let f = one(&findings, FindingKind::Position, "title");
    let value = serde_json::to_value(f).unwrap();
    let keys: Vec<_> = value.as_object().unwrap().keys().cloned().collect();
    assert!(!keys.contains(&"element".to_string()));
    assert_eq!(value["severity"], "error");
    assert_eq!(value["kind"], "position");
    assert_eq!(
        serde_json::to_string(&value["delta"]).unwrap(),
        r#"{"x":0,"y":8}"#
    );
}

#[test]
fn findings_are_deterministic() {
    assert_eq!(geo("gap"), geo("gap"));
}

fn only_root_size(findings: &[Finding]) {
    assert_eq!(findings.len(), 1, "{findings:#?}");
    assert_eq!(findings[0].kind, FindingKind::Size);
    assert_eq!(findings[0].node.as_deref(), Some("root"));
}

#[test]
fn centred_fixed_child_shifting_by_half_the_delta_is_explained() {
    only_root_size(&viewport_fixture("viewport-fixed", "ok"));
}

#[test]
fn centred_fixed_child_shifting_further_is_reported() {
    let findings = viewport_fixture("viewport-fixed", "shifted");
    let f = one(&findings, FindingKind::Position, "box");
    assert_eq!(f.severity, Severity::Error);
    assert!(f.hint.ends_with("move `box` right by 8"), "{}", f.hint);
    assert_eq!(f.delta, Some(json!({"x": -19, "y": 0})));
}

#[test]
fn gap_between_fixed_siblings_is_reported_under_mismatch() {
    let findings = viewport_fixture("viewport-fixed", "gap");
    let f = one(&findings, FindingKind::Spacing, "b");
    assert!(
        f.hint.starts_with("decrease gap between `a` and `b` by 8"),
        "{}",
        f.hint
    );
    one(&findings, FindingKind::Position, "b");
}

#[test]
fn hug_container_around_fill_child_is_explained() {
    only_root_size(&viewport_fixture("viewport-hug", "ok"));
}

#[test]
fn hug_container_with_wrong_extra_child_still_reports() {
    let findings = viewport_fixture("viewport-hug", "wrong");
    let wrap2 = one(&findings, FindingKind::Size, "wrap2");
    assert_eq!(wrap2.delta, Some(json!({"w": -22, "h": 10})));
    let extra = one(&findings, FindingKind::Size, "extra");
    assert_eq!(extra.delta, Some(json!({"w": 0, "h": 10})));
    assert!(of_kind(&findings, FindingKind::Size, "wrap").is_empty());
}
