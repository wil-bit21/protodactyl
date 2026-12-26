use std::path::PathBuf;

use protodactyl_compare::{
    CompareInput, Finding, FindingKind, Matching, NormElement, Normalized, Severity, ciede2000,
    match_nodes, measure_geometry, measure_style, normalize,
};
use protodactyl_context::{ExportTarget, build_context};
use protodactyl_model::{
    Capture, CaptureSource, Color, CompareOpts, DiskAssets, Element, Project, ScreenRef,
    StyleSource, Target, Tolerances,
};
use protodactyl_render::{RenderOptions, render_screen};
use serde_json::json;

fn style_findings(fixture: &str, edit: impl Fn(&mut Capture)) -> Vec<Finding> {
    run(fixture, edit, Target::Web).0
}

fn run(fixture: &str, edit: impl Fn(&mut Capture), target: Target) -> (Vec<Finding>, Vec<Finding>) {
    run_with(fixture, edit, |_| {}, target)
}

fn run_with(
    fixture: &str,
    edit: impl Fn(&mut Capture),
    tweak: impl Fn(&mut Normalized),
    target: Target,
) -> (Vec<Finding>, Vec<Finding>) {
    let out = run_full(fixture, edit, tweak, target);
    (out.style, out.geometry)
}

struct Out {
    style: Vec<Finding>,
    geometry: Vec<Finding>,
    normalized: Normalized,
    matching: Matching,
}

fn run_full(
    fixture: &str,
    edit: impl Fn(&mut Capture),
    tweak: impl Fn(&mut Normalized),
    target: Target,
) -> Out {
    run_full_tol(fixture, edit, tweak, |_| {}, target)
}

fn run_full_tol(
    fixture: &str,
    edit: impl Fn(&mut Capture),
    tweak: impl Fn(&mut Normalized),
    tolerances: impl Fn(&mut Tolerances),
    target: Target,
) -> Out {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(fixture);
    let project = Project::load(&root).unwrap();
    let assets = DiskAssets::new(root.join("design"));
    let mut capture = Capture::load(&root.join("capture.json")).unwrap();
    edit(&mut capture);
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
        target,
        tagging: &bundle.tagging,
    };
    let mut normalized = normalize(&input).unwrap();
    tweak(&mut normalized);
    let matching = match_nodes(&normalized);
    let mut tol = project.manifest.tolerances.clone();
    tolerances(&mut tol);
    let tol = &tol;
    Out {
        style: measure_style(&normalized, &matching, tol, target),
        geometry: measure_geometry(&normalized, &matching, tol),
        normalized,
        matching,
    }
}

fn strip_bounds(elements: &mut [Element]) {
    for element in elements {
        element.bounds = None;
        strip_bounds(&mut element.children);
    }
}

fn structural(c: &mut Capture) {
    c.source = CaptureSource::RnStructural;
    strip_bounds(&mut c.elements);
}

fn find<'a>(elements: &'a mut [Element], id: &str) -> Option<&'a mut Element> {
    for element in elements {
        if element.id.as_deref() == Some(id) {
            return Some(element);
        }
        if let Some(found) = find(&mut element.children, id) {
            return Some(found);
        }
    }
    None
}

fn element<'a>(capture: &'a mut Capture, id: &str) -> &'a mut Element {
    find(&mut capture.elements, id).unwrap()
}

fn hex(s: &str) -> Color {
    Color::parse_hex(s).unwrap()
}

fn exact_baseline(capture: &mut Capture) {
    {
        let title = element(capture, "mock-title");
        title.style.color = Some(hex("#0F172A"));
        title.style.font_size = Some(24.0);
        title.style.font_weight = Some(700);
        title.style.font_family = Some("Inter, sans-serif".to_string());
    }
    {
        let submit = element(capture, "mock-submit");
        submit.style.background = Some(hex("#2563EB"));
        submit.style.radius = Some(12.0);
    }
}

#[test]
fn matching_styles_are_silent() {
    let findings = style_findings("exact", exact_baseline);
    assert_eq!(findings, Vec::<Finding>::new());
}

#[test]
fn text_mismatch_is_error() {
    let findings = style_findings("exact", |c| {
        element(c, "mock-title").text = Some("  Welcome   Back ".to_string());
    });
    assert_eq!(findings.len(), 1, "{findings:#?}");
    let f = &findings[0];
    assert_eq!(f.kind, FindingKind::Text);
    assert_eq!(f.severity, Severity::Error);
    assert_eq!(f.node.as_deref(), Some("title"));
    assert_eq!(f.expected, json!("Welcome back"));
    assert_eq!(f.actual, json!("Welcome Back"));
    assert!(f.hint.contains("Welcome back"), "{}", f.hint);
}

#[test]
fn text_whitespace_and_nfc_are_equal() {
    let findings = style_findings("exact", |c| {
        element(c, "mock-title").text = Some("Welcome\u{a0}\n back".to_string());
        element(c, "mock-subtitle").text = Some("Sign in to continue".to_string());
    });
    assert!(findings.is_empty(), "{findings:#?}");
}

#[test]
fn font_weight_mismatch() {
    let findings = style_findings("exact", |c| {
        exact_baseline(c);
        element(c, "mock-title").style.font_weight = Some(400);
    });
    assert_eq!(findings.len(), 1, "{findings:#?}");
    let f = &findings[0];
    assert_eq!(f.kind, FindingKind::Font);
    assert_eq!(f.severity, Severity::Error);
    assert_eq!(f.node.as_deref(), Some("title"));
    assert_eq!(f.expected, json!({"weight": 700}));
    assert_eq!(f.actual, json!({"weight": 400}));
    assert_eq!(f.token_expected.as_deref(), Some("type.headline"));
}

#[test]
fn font_size_tolerance_and_family_case() {
    let within = style_findings("exact", |c| {
        exact_baseline(c);
        let title = element(c, "mock-title");
        title.style.font_size = Some(24.4);
        title.style.font_family = Some("\"inter\", serif".to_string());
    });
    assert!(within.is_empty(), "{within:#?}");

    let beyond = style_findings("exact", |c| {
        exact_baseline(c);
        let title = element(c, "mock-title");
        title.style.font_size = Some(22.0);
        title.style.font_family = Some("Roboto".to_string());
    });
    assert_eq!(beyond.len(), 1, "{beyond:#?}");
    assert_eq!(beyond[0].expected, json!({"size": 24, "family": "Inter"}));
    assert_eq!(beyond[0].actual, json!({"size": 22, "family": "Roboto"}));
    assert_eq!(beyond[0].delta, Some(json!({"size": -2})));
}

#[test]
fn exact_color_beyond_delta_e() {
    let findings = style_findings("exact", |c| {
        exact_baseline(c);
        element(c, "mock-title").style.color = Some(hex("#334155"));
    });
    assert_eq!(findings.len(), 1, "{findings:#?}");
    let f = &findings[0];
    assert_eq!(f.kind, FindingKind::Color);
    assert_eq!(f.severity, Severity::Error);
    assert_eq!(f.node.as_deref(), Some("title"));
    assert_eq!(f.expected, json!("#0F172A"));
    assert_eq!(f.actual, json!("#334155"));
    assert_eq!(f.token_expected.as_deref(), Some("color.on-surface"));
    assert!(f.delta.as_ref().unwrap()["deltaE"].as_f64().unwrap() > 3.0);
}

#[test]
fn color_within_delta_e_is_silent() {
    let findings = style_findings("exact", |c| {
        exact_baseline(c);
        element(c, "mock-title").style.color = Some(hex("#10182B"));
    });
    assert!(findings.is_empty(), "{findings:#?}");
}

#[test]
fn sampled_color_near_the_mockup_is_warn() {
    let findings = style_findings("exact", |c| {
        exact_baseline(c);
        let submit = element(c, "mock-submit");
        submit.style_source = StyleSource::Sampled;
        submit.style.background = Some(hex("#3F6FDF"));
    });
    assert_eq!(findings.len(), 1, "{findings:#?}");
    let f = &findings[0];
    assert_eq!(f.kind, FindingKind::Color);
    assert_eq!(f.severity, Severity::Warn);
    assert_eq!(f.actual, json!({"color": "#3F6FDF", "sampled": true}));
    assert_eq!(f.expected, json!("#2563EB"));
}

#[test]
fn sampled_color_far_from_the_mockup_is_error() {
    let findings = style_findings("exact", |c| {
        exact_baseline(c);
        let submit = element(c, "mock-submit");
        submit.style_source = StyleSource::Sampled;
        submit.style.background = Some(hex("#DC2626"));
    });
    assert_eq!(findings.len(), 1, "{findings:#?}");
    let f = &findings[0];
    assert_eq!(f.kind, FindingKind::Color);
    assert_eq!(f.severity, Severity::Error);
    assert_eq!(f.actual, json!({"color": "#DC2626", "sampled": true}));
}

fn sampled_submit(c: &mut Capture, colour: &str) {
    exact_baseline(c);
    let submit = element(c, "mock-submit");
    submit.style_source = StyleSource::Sampled;
    submit.style.background = Some(hex(colour));
}

fn index_of(n: &Normalized, id: &str) -> usize {
    n.elements
        .iter()
        .position(|e| e.id.as_deref() == Some(id))
        .unwrap()
}

fn colour_on(findings: &[Finding], node: &str) -> Vec<Finding> {
    findings
        .iter()
        .filter(|f| f.kind == FindingKind::Color && f.node.as_deref() == Some(node))
        .cloned()
        .collect()
}

fn blank_like(source: &NormElement, parent: Option<usize>, bounds: [f64; 4]) -> NormElement {
    let mut blank = source.clone();
    blank.id = None;
    blank.text = None;
    blank.style = Default::default();
    blank.style_source = StyleSource::Exact;
    blank.parent = parent;
    blank.bounds = Some(bounds);
    blank.has_children = false;
    blank
}

#[test]
fn sampled_fill_hidden_by_several_small_children_is_warn() {
    let (findings, _) = run_with(
        "exact",
        |c| sampled_submit(c, "#DC2626"),
        |n| {
            let at = index_of(n, "submit");
            let b = n.elements[at].bounds.unwrap();
            for part in 0..3 {
                let x = b[0] + b[2] * 0.3 * f64::from(part);
                let child = blank_like(&n.elements[at], Some(at), [x, b[1], b[2] * 0.4, b[3]]);
                n.elements.push(child);
            }
        },
        Target::Web,
    );
    let found = colour_on(&findings, "submit");
    assert_eq!(found.len(), 1, "{findings:#?}");
    assert_eq!(found[0].severity, Severity::Warn, "{found:?}");
}

#[test]
fn sampled_fill_behind_a_later_root_is_warn_and_the_later_root_stays_an_error() {
    let behind = run_with(
        "exact",
        |c| sampled_submit(c, "#DC2626"),
        |n| {
            let mut top = blank_like(&n.elements[0], None, [0.0, 0.0, 412.0, 915.0]);
            top.window = 1;
            n.elements.push(top);
        },
        Target::Web,
    )
    .0;
    let found = colour_on(&behind, "submit");
    assert_eq!(found.len(), 1, "{behind:#?}");
    assert_eq!(found[0].severity, Severity::Warn, "{found:?}");

    let own = run_with(
        "exact",
        |c| sampled_submit(c, "#DC2626"),
        |n| {
            let at = index_of(n, "submit");
            let mut dialog = blank_like(&n.elements[0], None, [0.0, 0.0, 412.0, 915.0]);
            dialog.window = 1;
            n.elements.push(dialog);
            let last = n.elements.len() - 1;
            n.elements[at].parent = Some(last);
            n.elements[at].window = 1;
        },
        Target::Web,
    )
    .0;
    let found = colour_on(&own, "submit");
    assert_eq!(found.len(), 1, "{own:#?}");
    assert_eq!(found[0].severity, Severity::Error, "{found:?}");
}

#[test]
fn sampled_text_colour_behind_a_later_root_is_warn() {
    let findings = run_with(
        "exact",
        |c| {
            exact_baseline(c);
            let title = element(c, "mock-title");
            title.style_source = StyleSource::Sampled;
            title.style.color = Some(hex("#DC2626"));
        },
        |n| {
            let mut top = blank_like(&n.elements[0], None, [0.0, 0.0, 412.0, 915.0]);
            top.window = 1;
            n.elements.push(top);
        },
        Target::Web,
    )
    .0;
    let found = colour_on(&findings, "title");
    assert_eq!(found.len(), 1, "{findings:#?}");
    assert_eq!(found[0].severity, Severity::Warn, "{found:?}");
}

#[test]
fn sampled_colour_against_a_translucent_mockup_fill_is_warn() {
    let findings = run_with(
        "exact",
        |c| sampled_submit(c, "#0A1A55"),
        |n| {
            let node = n.nodes.iter_mut().find(|x| x.id == "submit").unwrap();
            node.paint = Some(Color {
                r: 0,
                g: 0,
                b: 0,
                a: 128,
            });
        },
        Target::Web,
    )
    .0;
    let found = colour_on(&findings, "submit");
    assert_eq!(found.len(), 1, "{findings:#?}");
    assert_eq!(found[0].severity, Severity::Warn, "{found:?}");
}

#[test]
fn sampled_colour_at_exactly_four_times_the_tolerance_is_warn_and_above_is_error() {
    let expected = hex("#2563EB");
    let at_edge = hex("#4D8CF5");
    let beyond = hex("#6A9CF2");
    let edge = ciede2000(expected, at_edge);
    let past = ciede2000(expected, beyond);
    assert!(past > edge, "{past} {edge}");
    let tolerance = edge / 4.0;
    let severity = |colour: &str| {
        let out = run_full_tol(
            "exact",
            |c| sampled_submit(c, colour),
            |_| {},
            |t| t.color_delta_e = tolerance,
            Target::Web,
        );
        let found = colour_on(&out.style, "submit");
        assert_eq!(found.len(), 1, "{:#?}", out.style);
        found[0].severity
    };
    assert_eq!(severity("#4D8CF5"), Severity::Warn);
    assert_eq!(severity("#6A9CF2"), Severity::Error);
}

#[test]
fn style_source_none_is_skipped() {
    let findings = style_findings("exact", |c| {
        exact_baseline(c);
        let submit = element(c, "mock-submit");
        submit.style_source = StyleSource::None;
        submit.style.background = Some(hex("#DC2626"));
        submit.style.radius = Some(0.0);
    });
    assert!(findings.is_empty(), "{findings:#?}");
}

#[test]
fn radius_only_for_exact() {
    let exact = style_findings("exact", |c| {
        exact_baseline(c);
        element(c, "mock-submit").style.radius = Some(4.0);
    });
    assert_eq!(exact.len(), 1, "{exact:#?}");
    assert_eq!(exact[0].kind, FindingKind::Radius);
    assert_eq!(exact[0].severity, Severity::Warn);
    assert_eq!(exact[0].expected, json!(12));
    assert_eq!(exact[0].actual, json!(4));
    assert_eq!(exact[0].delta, Some(json!(-8)));
    assert_eq!(exact[0].token_expected.as_deref(), Some("radius.md"));

    let sampled = style_findings("exact", |c| {
        exact_baseline(c);
        let submit = element(c, "mock-submit");
        submit.style_source = StyleSource::Sampled;
        submit.style.radius = Some(4.0);
    });
    assert!(sampled.is_empty(), "{sampled:#?}");

    let within = style_findings("exact", |c| {
        exact_baseline(c);
        element(c, "mock-submit").style.radius = Some(11.5);
    });
    assert!(within.is_empty(), "{within:#?}");
}

#[test]
fn hidden_in_code_is_missing() {
    let (style, geometry) = run(
        "exact",
        |c| {
            exact_baseline(c);
            element(c, "mock-title").visible = false;
        },
        Target::Web,
    );
    let hidden: Vec<_> = style
        .iter()
        .filter(|f| f.kind == FindingKind::Missing)
        .collect();
    assert_eq!(hidden.len(), 1, "{style:#?}");
    assert_eq!(hidden[0].severity, Severity::Error);
    assert_eq!(hidden[0].node.as_deref(), Some("title"));
    assert_eq!(hidden[0].hint, "`title` is hidden in code");
    assert!(
        geometry
            .iter()
            .all(|f| !(f.kind == FindingKind::Missing && f.node.as_deref() == Some("title"))),
        "{geometry:#?}"
    );
}

#[test]
fn opacity_difference_is_color_warn() {
    let findings = style_findings("exact", |c| {
        exact_baseline(c);
        element(c, "mock-submit").style.opacity = Some(0.5);
    });
    assert_eq!(findings.len(), 1, "{findings:#?}");
    let f = &findings[0];
    assert_eq!(f.kind, FindingKind::Color);
    assert_eq!(f.severity, Severity::Warn);
    assert_eq!(f.expected, json!(1));
    assert_eq!(f.actual, json!(0.5));

    let tiny = style_findings("exact", |c| {
        exact_baseline(c);
        element(c, "mock-submit").style.opacity = Some(0.97);
    });
    assert!(tiny.is_empty(), "{tiny:#?}");
}

#[test]
fn structural_capture_checks_only_declared() {
    let out = run_full(
        "exact",
        |c| {
            structural(c);
            let title = element(c, "mock-title");
            title.style.color = Some(hex("#334155"));
            title.style.font_weight = Some(400);
            element(c, "mock-subtitle").text = Some("Sign up".to_string());
            let submit = element(c, "mock-submit");
            submit.style.radius = Some(0.0);
            submit.style.opacity = Some(0.1);
        },
        |_| {},
        Target::Web,
    );
    assert!(out.normalized.elements.iter().all(|e| e.bounds.is_none()));
    assert_eq!(out.matching.pairs.len(), 5, "{:#?}", out.matching);
    assert!(out.matching.missing.is_empty() && out.matching.extra.is_empty());
    let mut kinds: Vec<_> = out
        .style
        .iter()
        .map(|f| format!("{:?}:{}", f.kind, f.node.as_deref().unwrap()))
        .collect();
    kinds.sort();
    assert_eq!(
        kinds,
        vec!["Color:title", "Font:title", "Text:subtitle"],
        "{:#?}",
        out.style
    );
    assert_eq!(out.geometry, Vec::<Finding>::new());
    assert_eq!(out.normalized.notes.len(), 1);
    assert!(out.normalized.notes[0].contains("structural"));
    assert!(out.normalized.notes[0].contains("presence, text and declared styles"));
}

#[test]
fn structural_capture_reports_missing_node() {
    let out = run_full(
        "exact",
        |c| {
            structural(c);
            element(c, "mock-submit").children.clear();
        },
        |_| {},
        Target::Web,
    );
    let missing: Vec<_> = out
        .geometry
        .iter()
        .filter(|f| f.kind == FindingKind::Missing)
        .collect();
    assert_eq!(missing.len(), 1, "{:#?}", out.geometry);
    assert_eq!(missing[0].node.as_deref(), Some("submit.label"));
    assert!(
        out.geometry.iter().all(|f| f.kind == FindingKind::Missing),
        "{:#?}",
        out.geometry
    );
}

#[test]
fn non_structural_capture_has_no_note() {
    let out = run_full("exact", |_| {}, |_| {}, Target::Web);
    assert!(out.normalized.notes.is_empty());
}

#[test]
fn transparent_background_on_a_matched_node_is_a_color_finding() {
    let findings = style_findings("exact", |c| {
        exact_baseline(c);
        element(c, "mock-submit").style.background = Some(hex("#00000000"));
    });
    assert_eq!(findings.len(), 1, "{findings:#?}");
    assert_eq!(findings[0].kind, FindingKind::Color);
    assert_eq!(findings[0].node.as_deref(), Some("submit"));
    assert_eq!(findings[0].severity, Severity::Error);
    assert_eq!(findings[0].expected, json!("#2563EB"));
}

#[test]
fn absent_background_is_compared_against_the_ancestor_background() {
    let lost = style_findings("exact", |c| {
        exact_baseline(c);
        element(c, "mock-submit").style.background = None;
    });
    assert_eq!(lost.len(), 1, "{lost:#?}");
    assert_eq!(lost[0].kind, FindingKind::Color);

    let inherited = style_findings("exact", |c| {
        exact_baseline(c);
        element(c, "mock-root").style.background = Some(hex("#2563EB"));
        element(c, "mock-submit").style.background = None;
    });
    assert!(
        inherited
            .iter()
            .all(|f| f.node.as_deref() != Some("submit")),
        "{inherited:#?}"
    );

    let blended = style_findings("exact", |c| {
        exact_baseline(c);
        element(c, "mock-root").style.background = Some(hex("#2563EB"));
        element(c, "mock-submit").style.background = Some(hex("#2563EB80"));
    });
    assert!(
        blended.iter().all(|f| f.node.as_deref() != Some("submit")),
        "{blended:#?}"
    );
}

#[test]
fn semi_transparent_color_is_composited_over_white() {
    let close = style_findings("exact", |c| {
        exact_baseline(c);
        element(c, "mock-root").style.background = Some(hex("#00000004"));
    });
    assert!(close.is_empty(), "{close:#?}");

    let far = style_findings("exact", |c| {
        exact_baseline(c);
        element(c, "mock-submit").style.background = Some(hex("#2563EB80"));
    });
    assert_eq!(far.len(), 1, "{far:#?}");
    assert_eq!(far[0].kind, FindingKind::Color);
    assert_eq!(far[0].expected, json!("#2563EB"));
    assert_eq!(far[0].actual, json!("#2563EB80"));
}

#[test]
fn opaque_color_behaves_as_before() {
    let findings = style_findings("exact", |c| {
        exact_baseline(c);
        element(c, "mock-title").style.color = Some(hex("#334155FF"));
    });
    assert_eq!(findings.len(), 1, "{findings:#?}");
    assert_eq!(findings[0].actual, json!("#334155"));
}

fn add_lookalike(c: &mut Capture) {
    let mut other = element(c, "mock-subtitle").clone();
    other.id = Some("lookalike".to_string());
    other.text = Some("Welcome back".to_string());
    other.bounds = Some([24.0, 24.0, 364.0, 32.0]);
    element(c, "mock-root").children.push(other);
}

#[test]
fn hidden_node_is_not_heuristically_matched() {
    let out = run_full(
        "exact",
        |c| {
            exact_baseline(c);
            add_lookalike(c);
            element(c, "mock-title").visible = false;
        },
        |_| {},
        Target::Web,
    );
    let hidden: Vec<_> = out
        .style
        .iter()
        .filter(|f| f.kind == FindingKind::Missing)
        .collect();
    assert_eq!(hidden.len(), 1, "{:#?}", out.style);
    assert_eq!(hidden[0].node.as_deref(), Some("title"));
    assert_eq!(hidden[0].hint, "`title` is hidden in code");
    assert!(out.matching.pairs.iter().all(|p| p.node != "title"));
}

#[test]
fn hidden_node_children_are_silent() {
    let out = run_full(
        "exact",
        |c| {
            exact_baseline(c);
            element(c, "mock-submit").visible = false;
        },
        |_| {},
        Target::Web,
    );
    let hidden: Vec<_> = out
        .style
        .iter()
        .filter(|f| f.kind == FindingKind::Missing)
        .collect();
    assert_eq!(hidden.len(), 1, "{:#?}", out.style);
    assert_eq!(hidden[0].node.as_deref(), Some("submit"));
    assert!(
        out.geometry.iter().all(|f| f.kind != FindingKind::Missing),
        "{:#?}",
        out.geometry
    );
}

#[test]
fn compose_target_skips_radius() {
    let (findings, _) = run(
        "exact",
        |c| {
            exact_baseline(c);
            element(c, "mock-submit").style.radius = Some(0.0);
        },
        Target::Compose,
    );
    assert!(findings.is_empty(), "{findings:#?}");
}

#[test]
fn per_node_overrides_are_honoured() {
    let (findings, _) = run_with(
        "exact",
        |c| {
            exact_baseline(c);
            let title = element(c, "mock-title");
            title.style.color = Some(hex("#334155"));
            title.style.font_size = Some(22.0);
        },
        |n| {
            let title = n.nodes.iter_mut().find(|x| x.id == "title").unwrap();
            title.compare = Some(CompareOpts {
                color_delta_e: Some(40.0),
                font_size: Some(3.0),
                ..CompareOpts::default()
            });
        },
        Target::Web,
    );
    assert!(findings.is_empty(), "{findings:#?}");
}

fn text_carrying_button(c: &mut Capture, color: &str) {
    exact_baseline(c);
    let submit = element(c, "mock-submit");
    submit.children.clear();
    submit.text = Some("Sign in".to_string());
    submit.style.color = Some(hex(color));
}

#[test]
fn text_carrying_button_wrong_color_is_one_finding_on_the_label() {
    let out = run_full(
        "exact",
        |c| text_carrying_button(c, "#334155"),
        |_| {},
        Target::Web,
    );
    let colors: Vec<_> = out
        .style
        .iter()
        .filter(|f| f.kind == FindingKind::Color)
        .collect();
    assert_eq!(colors.len(), 1, "{:#?}", out.style);
    assert_eq!(colors[0].node.as_deref(), Some("submit.label"));
    assert_eq!(colors[0].expected, json!("#FFFFFF"));
    assert_eq!(colors[0].actual, json!("#334155"));
    assert!(colors[0].hint.contains("text color"), "{}", colors[0].hint);
    let missing: Vec<_> = out
        .geometry
        .iter()
        .chain(out.style.iter())
        .filter(|f| f.kind == FindingKind::Missing)
        .collect();
    assert_eq!(missing, Vec::<&Finding>::new());
}

#[test]
fn text_carrying_button_right_color_is_silent() {
    let out = run_full(
        "exact",
        |c| text_carrying_button(c, "#FFFFFF"),
        |_| {},
        Target::Web,
    );
    assert_eq!(out.style, Vec::<Finding>::new());
    let missing: Vec<_> = out
        .geometry
        .iter()
        .filter(|f| f.kind == FindingKind::Missing)
        .collect();
    assert_eq!(missing, Vec::<&Finding>::new());
}

#[test]
fn removed_label_without_carried_text_is_still_missing() {
    let out = run_full(
        "exact",
        |c| {
            exact_baseline(c);
            element(c, "mock-submit").children.clear();
        },
        |_| {},
        Target::Web,
    );
    assert!(
        out.geometry
            .iter()
            .any(|f| f.kind == FindingKind::Missing && f.node.as_deref() == Some("submit.label")),
        "{:#?}",
        out.geometry
    );
}

fn wrap_in(c: &mut Capture, id: &str, wrapper_id: &str, visible: bool, bounds: Option<[f64; 4]>) {
    fn go(
        elements: &mut Vec<Element>,
        id: &str,
        wrapper_id: &str,
        visible: bool,
        b: Option<[f64; 4]>,
    ) -> bool {
        if let Some(pos) = elements.iter().position(|e| e.id.as_deref() == Some(id)) {
            let inner = elements.remove(pos);
            let wrapper = Element {
                id: Some(wrapper_id.to_string()),
                native_type: "div".to_string(),
                role: "none".to_string(),
                bounds: b,
                text: None,
                style: Default::default(),
                style_source: StyleSource::Exact,
                visible,
                window: None,
                children: vec![inner],
            };
            elements.insert(pos, wrapper);
            return true;
        }
        elements
            .iter_mut()
            .any(|e| go(&mut e.children, id, wrapper_id, visible, b))
    }
    assert!(go(&mut c.elements, id, wrapper_id, visible, bounds));
}

#[test]
fn hidden_unknown_wrapper_does_not_hide_a_missing_tagged_node() {
    let out = run_full(
        "exact",
        |c| {
            exact_baseline(c);
            wrap_in(
                c,
                "mock-title",
                "form-wrapper",
                false,
                Some([24.0, 24.0, 364.0, 32.0]),
            );
        },
        |_| {},
        Target::Web,
    );
    let hidden: Vec<_> = out
        .style
        .iter()
        .filter(|f| f.kind == FindingKind::Missing && f.node.as_deref() == Some("title"))
        .collect();
    assert_eq!(hidden.len(), 1, "{:#?}", out.style);
    assert_eq!(hidden[0].severity, Severity::Error);
    assert_eq!(hidden[0].hint, "`title` is hidden in code");
}

#[test]
fn zero_size_wrapper_keeps_visible_children() {
    let out = run_full(
        "exact",
        |c| {
            exact_baseline(c);
            wrap_in(
                c,
                "mock-title",
                "zero-wrapper",
                true,
                Some([24.0, 24.0, 364.0, 0.0]),
            );
        },
        |_| {},
        Target::Web,
    );
    assert!(
        out.normalized
            .elements
            .iter()
            .any(|e| e.id.as_deref() == Some("title")),
        "{:#?}",
        out.normalized.elements
    );
    assert!(
        out.style
            .iter()
            .all(|f| !(f.kind == FindingKind::Missing && f.node.as_deref() == Some("title"))),
        "{:#?}",
        out.style
    );
}

#[test]
fn tall_ignored_region_does_not_remove_root_or_tagged_children() {
    let out = run_full(
        "ignored-map-float",
        |c| {
            element(c, "map").bounds = Some([24.0, 72.0, 364.0, 700.0]);
        },
        |_| {},
        Target::Web,
    );
    let missing: Vec<_> = out
        .style
        .iter()
        .chain(out.geometry.iter())
        .filter(|f| f.kind == FindingKind::Missing)
        .collect();
    assert!(missing.is_empty(), "{missing:#?}");
    assert!(
        out.normalized
            .elements
            .iter()
            .any(|e| e.id.as_deref() == Some("locate"))
    );
    assert!(
        out.normalized
            .elements
            .iter()
            .any(|e| e.id.as_deref() == Some("root"))
    );
}

#[test]
fn extra_elements_with_rn_interactive_roles_are_errors() {
    for role in ["adjustable", "menuitem", "combobox", "spinbutton", "search"] {
        let out = run_full(
            "exact",
            |c| {
                exact_baseline(c);
                let root = element(c, "mock-root");
                root.children.push(Element {
                    id: None,
                    native_type: "X".to_string(),
                    role: role.to_string(),
                    bounds: Some([24.0, 400.0, 100.0, 40.0]),
                    text: Some("stray".to_string()),
                    style: Default::default(),
                    style_source: StyleSource::Exact,
                    visible: true,
                    window: None,
                    children: Vec::new(),
                });
            },
            |_| {},
            Target::Web,
        );
        let extra: Vec<_> = out
            .geometry
            .iter()
            .filter(|f| f.kind == FindingKind::Extra)
            .collect();
        assert_eq!(extra.len(), 1, "{role}: {:#?}", out.geometry);
        assert_eq!(extra[0].severity, Severity::Error, "{role}");
    }
}
