use std::path::PathBuf;

use protodactyl_compare::{
    CompareInput, Finding, FindingKind, Report, Severity, Side, SpacingSlot, compare, match_nodes,
    normalize, summarize,
};
use protodactyl_context::{ExportTarget, build_context, export_name};
use protodactyl_model::{
    Capture, Color, Dim, DiskAssets, Element, Project, ScreenRef, Target, Token, TokenRef,
    TokenType, TokenValue,
};
use protodactyl_render::{RenderOptions, render_screen};
use serde_json::{Value, json};

const CREATED: &str = "2026-01-01T00:00:00Z";

fn edit_element(elements: &mut [Element], id: &str, f: &dyn Fn(&mut Element)) {
    for element in elements {
        if element.id.as_deref() == Some(id) {
            f(element);
        }
        edit_element(&mut element.children, id, f);
    }
}

fn shift(capture: &mut Capture, ids: &[&str], dx: f64, dy: f64) {
    for id in ids {
        edit_element(&mut capture.elements, &format!("mock-{id}"), &|e| {
            if let Some(b) = e.bounds.as_mut() {
                b[0] += dx;
                b[1] += dy;
            }
        });
    }
}

fn resize(capture: &mut Capture, id: &str, dw: f64, dh: f64) {
    edit_element(&mut capture.elements, &format!("mock-{id}"), &|e| {
        if let Some(b) = e.bounds.as_mut() {
            b[2] += dw;
            b[3] += dh;
        }
    });
}

fn set_color(capture: &mut Capture, id: &str, hex: &str) {
    let color = Color::parse_hex(hex).unwrap();
    edit_element(&mut capture.elements, &format!("mock-{id}"), &|e| {
        e.style.color = Some(color);
    });
}

fn add_color_token(project: &mut Project, path: &str, hex: &str) {
    project
        .tokens
        .set(
            path,
            Token {
                kind: TokenType::Color,
                value: TokenValue::Single(json!(hex)),
            },
        )
        .unwrap();
}

fn run_with(
    fixture: &str,
    capture_file: &str,
    edit: impl Fn(&mut Capture),
    tweak: impl Fn(&mut Project),
    strict: bool,
    target: Target,
) -> Report {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(fixture);
    let mut project = Project::load(&root).unwrap();
    tweak(&mut project);
    let assets = DiskAssets::new(root.join("design"));
    let mut capture = Capture::load(&root.join(capture_file)).unwrap();
    edit(&mut capture);
    let sref = ScreenRef::parse("login").unwrap();
    let opts = RenderOptions {
        scale: capture.viewport.density,
        ..RenderOptions::default()
    };
    let rendered = render_screen(&project, &sref, None, None, &assets, &opts).unwrap();
    let bundle = build_context(&project, &sref, ExportTarget::from(target), None, &assets).unwrap();
    let input = CompareInput {
        project: &project,
        rendered: &rendered,
        capture: &capture,
        capture_image: None,
        target,
        tagging: &bundle.tagging,
    };
    compare(&input, &project.manifest.tolerances, strict, CREATED).unwrap()
}

fn geo(edit: impl Fn(&mut Capture)) -> Report {
    run_with("geo", "base.json", edit, |_| {}, false, Target::Web)
}

fn of_kind<'a>(report: &'a Report, kind: FindingKind, node: &str) -> Vec<&'a Finding> {
    report
        .findings
        .iter()
        .filter(|f| f.kind == kind && f.node.as_deref() == Some(node))
        .collect()
}

#[test]
fn color_names_both_tokens() {
    let report = run_with(
        "geo",
        "base.json",
        |c| set_color(c, "title", "#334155"),
        |p| add_color_token(p, "color.text-muted", "#334155"),
        false,
        Target::Web,
    );
    let found = of_kind(&report, FindingKind::Color, "title");
    assert_eq!(found.len(), 1, "{:#?}", report.findings);
    let f = found[0];
    assert_eq!(f.token_expected.as_deref(), Some("color.on-surface"));
    assert_eq!(f.token_actual.as_deref(), Some("color.text-muted"));
    let expected = export_name(ExportTarget::Web, "color.on-surface", TokenType::Color);
    let actual = export_name(ExportTarget::Web, "color.text-muted", TokenType::Color);
    assert!(f.hint.contains("`color.on-surface`"), "{}", f.hint);
    assert!(f.hint.contains(&format!("`{expected}`")), "{}", f.hint);
    assert!(f.hint.contains("`color.text-muted`"), "{}", f.hint);
    assert!(f.hint.contains(&format!("`{actual}`")), "{}", f.hint);
    assert!(!f.hint.contains("no token matches"), "{}", f.hint);
}

#[test]
fn hardcoded_value_says_so() {
    let report = geo(|c| set_color(c, "title", "#FF00AA"));
    let f = of_kind(&report, FindingKind::Color, "title")[0];
    assert_eq!(f.token_actual, None);
    assert_eq!(f.token_expected.as_deref(), Some("color.on-surface"));
    assert!(
        f.hint
            .contains("(no token matches #FF00AA; often a hard-coded value)"),
        "{}",
        f.hint
    );
}

#[test]
fn spacing_hint_names_the_token_export() {
    let report = run_with(
        "geo",
        "base.json",
        |c| {
            shift(
                c,
                &["subtitle", "submit", "card", "badge", "chip", "pill"],
                0.0,
                8.0,
            );
        },
        |p| {
            let screen = p.screens.get_mut("login").unwrap();
            let layout = screen.root.layout.as_mut().unwrap();
            layout.gap = Some(Dim::Token(TokenRef::parse("{space.md}").unwrap()));
        },
        false,
        Target::Web,
    );
    let f = of_kind(&report, FindingKind::Spacing, "subtitle")[0];
    assert_eq!(f.token_expected.as_deref(), Some("space.md"));
    let export = export_name(ExportTarget::Web, "space.md", TokenType::Dimension);
    assert!(f.hint.contains("`space.md`"), "{}", f.hint);
    assert!(f.hint.contains(&format!("`{export}`")), "{}", f.hint);
    assert_eq!(f.token_actual.as_deref(), Some("space.lg"), "{}", f.hint);
}

#[test]
fn cascade_is_reported_once() {
    let report = geo(|c| {
        resize(c, "card", 0.0, 16.0);
        shift(c, &["badge", "chip", "pill"], 0.0, 16.0);
    });
    let size = of_kind(&report, FindingKind::Size, "card");
    assert_eq!(size.len(), 1, "{:#?}", report.findings);
    assert!(
        size[0].hint.contains("(moves 3 nodes below)"),
        "{}",
        size[0].hint
    );
    assert!(
        report
            .findings
            .iter()
            .all(|f| f.kind != FindingKind::Position),
        "{:#?}",
        report.findings
    );
}

#[test]
fn gap_cascade_is_reported_once() {
    let report = geo(|c| {
        shift(
            c,
            &[
                "subtitle",
                "submit",
                "submit.label",
                "card",
                "badge",
                "chip",
                "pill",
            ],
            0.0,
            8.0,
        );
    });
    assert_eq!(of_kind(&report, FindingKind::Spacing, "subtitle").len(), 1);
    assert!(
        report
            .findings
            .iter()
            .all(|f| f.kind != FindingKind::Position),
        "{:#?}",
        report.findings
    );
    let f = of_kind(&report, FindingKind::Spacing, "subtitle")[0];
    assert!(f.hint.contains("(moves 5 nodes below)"), "{}", f.hint);
}

#[test]
fn independent_shift_is_not_swallowed() {
    let report = geo(|c| {
        resize(c, "card", 0.0, 16.0);
        shift(c, &["badge", "chip", "pill"], 0.0, 16.0);
        shift(c, &["pill"], 9.0, 0.0);
    });
    let pill = of_kind(&report, FindingKind::Position, "pill");
    assert_eq!(pill.len(), 1, "{:#?}", report.findings);
    assert!(of_kind(&report, FindingKind::Position, "badge").is_empty());
}

#[test]
fn untagged_nodes_get_info_findings() {
    let report = run_with(
        "untagged",
        "capture.json",
        |_| {},
        |_| {},
        false,
        Target::Web,
    );
    assert_eq!(report.summary.matched_by_id, 0);
    assert!(report.summary.matched_by_heuristic > 0);
    assert_eq!(report.summary.match_rate, 1.0);
    let infos: Vec<&Finding> = report
        .findings
        .iter()
        .filter(|f| f.severity == Severity::Info)
        .collect();
    assert!(!infos.is_empty());
    assert_eq!(report.summary.infos, infos.len());
    let ids: Vec<&str> = infos.iter().filter_map(|f| f.node.as_deref()).collect();
    let mut unique = ids.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(ids.len(), unique.len(), "one info per node");
    for id in ["title", "submit"] {
        assert!(ids.contains(&id), "{ids:?}");
    }
    let submit = infos
        .iter()
        .find(|f| f.node.as_deref() == Some("submit"))
        .unwrap();
    assert_eq!(
        submit.hint,
        "tag `submit` in code (`data-mock-id=\"submit\"`)"
    );
}

#[test]
fn strict_turns_warnings_into_failure() {
    let edit = |c: &mut Capture| resize(c, "card", 0.0, 3.0);
    let lenient = run_with("geo", "base.json", edit, |_| {}, false, Target::Web);
    assert_eq!(lenient.summary.errors, 0, "{:#?}", lenient.findings);
    assert_eq!(lenient.summary.warnings, 1);
    assert!(lenient.summary.pass);
    let strict = run_with("geo", "base.json", edit, |_| {}, true, Target::Web);
    assert!(!strict.summary.pass);
    let broken = geo(|c| shift(c, &["title"], 8.0, 0.0));
    assert!(broken.summary.errors > 0);
    assert!(!broken.summary.pass);
}

#[test]
fn clean_capture_passes_with_full_match_rate() {
    let report = geo(|_| {});
    assert!(report.summary.pass);
    assert_eq!(report.summary.errors, 0);
    assert_eq!(report.summary.missing, 0);
    assert_eq!(report.summary.match_rate, 1.0);
    assert_eq!(report.summary.matched_by_heuristic, 0);
    assert_eq!(report.schema, "protodactyl.report/1");
    assert_eq!(report.screen, "login");
    assert_eq!(report.created, CREATED);
    assert_eq!(report.target, Target::Web);
}

#[test]
fn match_rate_counts_missing_nodes() {
    let report = geo(|c| {
        edit_element(&mut c.elements, "mock-root", &|e| {
            e.children
                .retain(|ch| ch.id.as_deref() != Some("mock-pill"));
        });
    });
    assert_eq!(report.summary.missing, 1);
    let total = report.summary.matched_by_id + report.summary.matched_by_heuristic + 1;
    let expected = (total - 1) as f64 / total as f64;
    assert!((report.summary.match_rate - expected).abs() < 0.001);
}

#[test]
fn findings_are_sorted_and_deterministic() {
    let edit = |c: &mut Capture| {
        shift(c, &["title"], 8.0, 0.0);
        resize(c, "card", 0.0, 3.0);
        set_color(c, "subtitle", "#FF00AA");
    };
    let a = run_with("geo", "base.json", edit, |_| {}, false, Target::Web);
    let b = run_with("geo", "base.json", edit, |_| {}, false, Target::Web);
    assert_eq!(
        serde_json::to_string(&a).unwrap(),
        serde_json::to_string(&b).unwrap()
    );
    let rank = |s: Severity| match s {
        Severity::Error => 0,
        Severity::Warn => 1,
        Severity::Info => 2,
    };
    let ranks: Vec<u8> = a.findings.iter().map(|f| rank(f.severity)).collect();
    let mut sorted = ranks.clone();
    sorted.sort();
    assert_eq!(ranks, sorted);
    assert!(ranks.contains(&0) && ranks.contains(&1));
    let errors: Vec<&str> = a
        .findings
        .iter()
        .filter(|f| f.severity == Severity::Error)
        .filter_map(|f| f.node.as_deref())
        .collect();
    let title = errors.iter().position(|n| *n == "title").unwrap();
    let subtitle = errors.iter().position(|n| *n == "subtitle").unwrap();
    assert!(title < subtitle, "{errors:?}");
}

#[test]
fn report_serialises_whole_numbers_as_integers() {
    let report = geo(|_| {});
    let value: Value = serde_json::to_value(&report).unwrap();
    assert_eq!(value["summary"]["matchRate"], json!(1));
    assert_eq!(value["schema"], json!("protodactyl.report/1"));
    assert!(value["findings"].is_array());
    assert!(value.get("mode").is_some());
    assert_eq!(value["summary"]["pass"], json!(true));
}

#[test]
fn structural_note_is_carried() {
    let report = run_with(
        "geo",
        "base.json",
        |c| {
            c.source = protodactyl_model::CaptureSource::RnStructural;
            fn strip(elements: &mut [Element]) {
                for e in elements {
                    e.bounds = None;
                    strip(&mut e.children);
                }
            }
            strip(&mut c.elements);
        },
        |_| {},
        false,
        Target::Rn,
    );
    assert!(
        report
            .notes
            .iter()
            .any(|n| n.contains("structural capture")),
        "{:?}",
        report.notes
    );
}

#[test]
fn summarize_counts_by_severity() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/geo");
    let project = Project::load(&root).unwrap();
    let assets = DiskAssets::new(root.join("design"));
    let capture = Capture::load(&root.join("base.json")).unwrap();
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
    let summary = summarize(&[], &matching, true);
    assert!(summary.pass);
    assert_eq!(summary.errors + summary.warnings + summary.infos, 0);
}

#[test]
fn token_fields_are_always_serialised() {
    let report = geo(|c| resize(c, "card", 0.0, 3.0));
    let value = serde_json::to_value(&report).unwrap();
    for finding in value["findings"].as_array().unwrap() {
        assert!(finding.get("tokenExpected").is_some(), "{finding}");
        assert!(finding.get("tokenActual").is_some(), "{finding}");
    }
    let size = value["findings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["kind"] == "size")
        .unwrap();
    assert_eq!(size["tokenExpected"], Value::Null);
    assert_eq!(size["tokenActual"], Value::Null);
}

fn stretch_edit(c: &mut Capture, ids: &[&str], dx: f64, dw: f64) {
    for id in ids {
        shift(c, &[id], dx, 0.0);
        resize(c, id, dw, 0.0);
    }
}

fn padding_findings(report: &Report, side: Side) -> Vec<&Finding> {
    report
        .findings
        .iter()
        .filter(|f| f.slot == Some(SpacingSlot::Padding(side)) && f.node.as_deref() == Some("root"))
        .collect()
}

fn stretch_children_clean(report: &Report) {
    for id in ["title", "subtitle", "submit"] {
        for kind in [FindingKind::Size, FindingKind::Position] {
            assert!(
                of_kind(report, kind, id).is_empty(),
                "{id} {kind:?}: {:#?}",
                report.findings
            );
        }
    }
}

fn exact(edit: impl Fn(&mut Capture)) -> Report {
    run_with("exact", "capture.json", edit, |_| {}, false, Target::Web)
}

#[test]
fn both_cross_paddings_growing_are_reported_on_the_parent() {
    let report = exact(|c| stretch_edit(c, &["title", "subtitle", "submit"], 8.0, -16.0));
    let left = padding_findings(&report, Side::Left);
    let right = padding_findings(&report, Side::Right);
    assert_eq!(left.len(), 1, "{:#?}", report.findings);
    assert_eq!(right.len(), 1, "{:#?}", report.findings);
    assert_eq!(left[0].node.as_deref(), Some("root"));
    assert_eq!(right[0].node.as_deref(), Some("root"));
    assert!(
        left[0].hint.contains("left padding of `root`"),
        "{}",
        left[0].hint
    );
    stretch_children_clean(&report);
}

#[test]
fn only_left_padding_growing_is_one_finding() {
    let report = exact(|c| stretch_edit(c, &["title", "subtitle", "submit"], 8.0, -8.0));
    assert_eq!(
        padding_findings(&report, Side::Left).len(),
        1,
        "{:#?}",
        report.findings
    );
    assert!(padding_findings(&report, Side::Right).is_empty());
    stretch_children_clean(&report);
}

#[test]
fn one_wide_stretch_child_keeps_its_own_finding() {
    let report = exact(|c| resize(c, "submit", 40.0, 0.0));
    assert!(padding_findings(&report, Side::Left).is_empty());
    assert!(padding_findings(&report, Side::Right).is_empty());
    assert_eq!(
        of_kind(&report, FindingKind::Size, "submit").len(),
        1,
        "{:#?}",
        report.findings
    );
}

#[test]
fn vertical_padding_change_does_not_hide_a_width_error() {
    let report = exact(|c| {
        shift(
            c,
            &["title", "subtitle", "submit", "submit.label"],
            0.0,
            -8.0,
        );
        resize(c, "submit", 16.0, 0.0);
    });
    assert_eq!(
        of_kind(&report, FindingKind::Size, "submit").len(),
        1,
        "{:#?}",
        report.findings
    );
}

fn spacing_severities(report: &Report, node: &str) -> Vec<Severity> {
    of_kind(report, FindingKind::Spacing, node)
        .iter()
        .map(|f| f.severity)
        .collect()
}

#[test]
fn tagged_child_shifted_by_a_wider_gap_is_an_error() {
    let report = geo(|c| {
        shift(
            c,
            &["submit", "submit.label", "card", "badge", "chip", "pill"],
            0.0,
            12.0,
        );
    });
    assert_eq!(
        spacing_severities(&report, "submit"),
        vec![Severity::Error],
        "{:#?}",
        report.findings
    );
    assert!(!report.summary.pass, "{:#?}", report.findings);
    assert!(report.summary.errors > 0);
}

#[test]
fn tagged_child_just_over_tolerance_in_a_column_is_an_error() {
    let report = geo(|c| {
        shift(
            c,
            &["submit", "submit.label", "card", "badge", "chip", "pill"],
            0.0,
            3.0,
        );
    });
    assert_eq!(
        spacing_severities(&report, "submit"),
        vec![Severity::Error],
        "{:#?}",
        report.findings
    );
    assert!(!report.summary.pass);
}

#[test]
fn tagged_first_child_under_a_wider_lead_padding_is_an_error() {
    let report = geo(|c| {
        shift(
            c,
            &[
                "title",
                "subtitle",
                "submit",
                "submit.label",
                "card",
                "badge",
                "chip",
                "pill",
            ],
            0.0,
            12.0,
        );
    });
    assert_eq!(
        spacing_severities(&report, "root"),
        vec![Severity::Error],
        "{:#?}",
        report.findings
    );
    assert!(!report.summary.pass);
}

#[test]
fn untagged_child_in_the_warn_band_stays_a_warning() {
    let report = geo(|c| shift(c, &["card", "badge", "chip", "pill"], 0.0, 3.0));
    assert_eq!(
        spacing_severities(&report, "card"),
        vec![Severity::Warn],
        "{:#?}",
        report.findings
    );
    assert_eq!(report.summary.errors, 0, "{:#?}", report.findings);
    assert!(report.summary.pass);
}

#[test]
fn untagged_child_beyond_the_warn_band_is_an_error() {
    let report = geo(|c| shift(c, &["card", "badge", "chip", "pill"], 0.0, 12.0));
    assert_eq!(
        spacing_severities(&report, "card"),
        vec![Severity::Error],
        "{:#?}",
        report.findings
    );
    assert!(!report.summary.pass);
}

#[test]
fn tagged_child_shifted_along_a_row_is_an_error() {
    let report = geo(|c| shift(c, &["submit.label"], 6.0, 0.0));
    let spacing: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.kind == FindingKind::Spacing)
        .collect();
    assert_eq!(spacing.len(), 1, "{:#?}", report.findings);
    assert_eq!(
        spacing[0].severity,
        Severity::Error,
        "{:#?}",
        report.findings
    );
    assert!(!report.summary.pass);
}

#[test]
fn tagged_stretch_children_absorbed_into_padding_keep_error() {
    let report = exact(|c| stretch_edit(c, &["title", "subtitle", "submit"], 8.0, -16.0));
    for side in [Side::Left, Side::Right] {
        let found = padding_findings(&report, side);
        assert_eq!(found[0].severity, Severity::Error, "{:#?}", report.findings);
    }
    assert_eq!(report.summary.errors, 2, "{:#?}", report.findings);
    assert_eq!(report.findings.len(), 2, "{:#?}", report.findings);
    assert!(!report.summary.pass);
}

fn wrap(edit: impl Fn(&mut Capture)) -> Report {
    run_with("wrap", "base.json", edit, |_| {}, false, Target::Web)
}

fn position_severities(report: &Report, node: &str) -> Vec<Severity> {
    of_kind(report, FindingKind::Position, node)
        .iter()
        .map(|f| f.severity)
        .collect()
}

#[test]
fn wrap_fixture_is_clean() {
    let report = wrap(|_| {});
    assert!(report.summary.pass, "{:#?}", report.findings);
    assert_eq!(report.summary.errors + report.summary.warnings, 0);
}

#[test]
fn untagged_wrapper_absorbing_a_tagged_child_takes_error() {
    let report = wrap(|c| {
        shift(c, &["wrap"], 12.0, 0.0);
        shift(c, &["wtitle"], 24.0, 0.0);
    });
    assert_eq!(
        position_severities(&report, "wrap"),
        vec![Severity::Error],
        "{:#?}",
        report.findings
    );
    assert!(!report.summary.pass);
}

#[test]
fn untagged_wrapper_in_the_warn_band_with_a_tagged_child_reports_the_child_itself() {
    let report = wrap(|c| {
        shift(c, &["wrap"], 3.0, 0.0);
        shift(c, &["wtitle"], 6.0, 0.0);
    });
    assert_eq!(
        position_severities(&report, "wrap"),
        vec![Severity::Warn],
        "{:#?}",
        report.findings
    );
    assert_eq!(
        position_severities(&report, "wtitle"),
        vec![Severity::Error],
        "{:#?}",
        report.findings
    );
    assert_eq!(report.summary.errors, 1, "{:#?}", report.findings);
    assert!(!report.summary.pass);
}

#[test]
fn untagged_wrapper_absorbing_an_untagged_child_stays_a_warning() {
    let report = wrap(|c| {
        shift(c, &["box"], 3.0, 0.0);
        shift(c, &["inner"], 6.0, 0.0);
    });
    assert_eq!(
        position_severities(&report, "box"),
        vec![Severity::Warn],
        "{:#?}",
        report.findings
    );
    assert!(report.summary.pass);
}

#[test]
fn nested_shifts_are_each_reported_on_their_own_node() {
    let report = wrap(|c| {
        shift(c, &["outer"], 3.0, 0.0);
        shift(c, &["middle"], 6.0, 0.0);
        shift(c, &["leaf"], 9.0, 0.0);
    });
    assert_eq!(
        position_severities(&report, "outer"),
        vec![Severity::Warn],
        "{:#?}",
        report.findings
    );
    assert_eq!(position_severities(&report, "middle").len(), 1);
    assert_eq!(position_severities(&report, "leaf").len(), 1);
    assert!(!report.summary.pass);
}

#[test]
fn untagged_size_change_that_displaces_a_tagged_node_is_an_error() {
    let report = wrap(|c| {
        resize(c, "pad", 0.0, 3.0);
        shift(c, &["after"], 0.0, 3.0);
    });
    let sizes = of_kind(&report, FindingKind::Size, "pad");
    assert_eq!(sizes.len(), 1, "{:#?}", report.findings);
    assert_eq!(sizes[0].severity, Severity::Error, "{:#?}", report.findings);
    assert!(of_kind(&report, FindingKind::Position, "after").is_empty());
    assert!(!report.summary.pass);
}

fn spacer_run(fixture: &str, edit: impl Fn(&mut Capture)) -> Report {
    run_with(fixture, "capture.json", edit, |_| {}, false, Target::Web)
}

fn vertical_padding_grows(c: &mut Capture, fills: &[&str], per_fill: f64) {
    shift(c, &["title"], 0.0, 8.0);
    let mut offset = 8.0;
    for id in fills {
        shift(c, &[id], 0.0, offset);
        resize(c, id, 0.0, per_fill);
        offset += per_fill;
    }
    shift(c, &["submit", "submit.label"], 0.0, offset);
}

#[test]
fn fill_child_shrunk_by_exact_padding_change_is_absorbed_and_escalates() {
    let report = spacer_run("spacer", |c| vertical_padding_grows(c, &["spacer"], -16.0));
    assert!(
        of_kind(&report, FindingKind::Size, "spacer").is_empty(),
        "{:#?}",
        report.findings
    );
    for side in [Side::Top, Side::Bottom] {
        let found = padding_findings(&report, side);
        assert_eq!(found.len(), 1, "{side:?} {:#?}", report.findings);
        assert_eq!(found[0].severity, Severity::Error, "{:#?}", report.findings);
    }
    assert_eq!(report.findings.len(), 2, "{:#?}", report.findings);
}

#[test]
fn fill_child_explained_by_padding_and_sibling_size_keeps_the_sibling_finding() {
    let report = spacer_run("spacer", |c| {
        shift(c, &["title"], 0.0, 8.0);
        resize(c, "title", 0.0, 10.0);
        shift(c, &["spacer"], 0.0, 18.0);
        resize(c, "spacer", 0.0, -26.0);
        shift(c, &["submit", "submit.label"], 0.0, -8.0);
    });
    assert!(
        of_kind(&report, FindingKind::Size, "spacer").is_empty(),
        "{:#?}",
        report.findings
    );
    assert_eq!(
        of_kind(&report, FindingKind::Size, "title").len(),
        1,
        "{:#?}",
        report.findings
    );
}

#[test]
fn two_fill_children_share_the_padding_change_and_are_absorbed() {
    let report = spacer_run("spacers", |c| {
        vertical_padding_grows(c, &["spacer1", "spacer2"], -8.0);
    });
    for id in ["spacer1", "spacer2"] {
        assert!(
            of_kind(&report, FindingKind::Size, id).is_empty(),
            "{id}: {:#?}",
            report.findings
        );
    }
    for side in [Side::Top, Side::Bottom] {
        assert_eq!(
            padding_findings(&report, side).len(),
            1,
            "{:#?}",
            report.findings
        );
    }
    assert_eq!(report.findings.len(), 2, "{:#?}", report.findings);
}

fn submit_shrinks(c: &mut Capture, by: f64, spacer_extra: f64) {
    resize(c, "submit", 0.0, -by);
    shift(c, &["submit"], 0.0, by + spacer_extra);
    shift(c, &["submit.label"], 0.0, by / 2.0 + spacer_extra);
    resize(c, "spacer", 0.0, by + spacer_extra);
}

#[test]
fn sibling_shrink_is_absorbed_into_the_fill_child_cascade() {
    let report = spacer_run("spacer", |c| submit_shrinks(c, 4.0, 0.0));
    assert!(
        of_kind(&report, FindingKind::Size, "spacer").is_empty(),
        "{:#?}",
        report.findings
    );
    let submit = of_kind(&report, FindingKind::Size, "submit");
    assert_eq!(submit.len(), 1, "{:#?}", report.findings);
    assert_eq!(
        submit[0].severity,
        Severity::Error,
        "{:#?}",
        report.findings
    );
    assert_eq!(report.findings.len(), 1, "{:#?}", report.findings);
    assert_eq!(report.summary.errors, 1);
}

#[test]
fn sibling_shrink_with_an_independent_fill_child_change_reports_both() {
    let report = spacer_run("spacers", |c| {
        resize(c, "submit", 0.0, -4.0);
        shift(c, &["submit"], 0.0, 4.0);
        shift(c, &["submit.label"], 0.0, 2.0);
        resize(c, "spacer1", 0.0, 6.0);
        shift(c, &["spacer2"], 0.0, 6.0);
        resize(c, "spacer2", 0.0, -2.0);
    });
    assert_eq!(
        of_kind(&report, FindingKind::Size, "spacer1").len(),
        1,
        "{:#?}",
        report.findings
    );
    assert_eq!(
        of_kind(&report, FindingKind::Size, "submit").len(),
        1,
        "{:#?}",
        report.findings
    );
    assert!(
        of_kind(&report, FindingKind::Size, "spacer2").is_empty(),
        "spacer2 changes by 2, within tolerance: {:#?}",
        report.findings
    );
}

#[test]
fn lone_fill_child_with_an_independent_change_is_still_reported() {
    let report = spacer_run("spacer", |c| {
        resize(c, "spacer", 0.0, -30.0);
        shift(c, &["submit", "submit.label"], 0.0, -30.0);
    });
    assert!(!report.summary.pass, "{:#?}", report.findings);
    assert!(report.summary.errors >= 1, "{:#?}", report.findings);
    assert_eq!(report.findings.len(), 1, "{:#?}", report.findings);
    assert_eq!(
        report.findings[0].slot,
        Some(SpacingSlot::Padding(Side::Bottom)),
        "{:#?}",
        report.findings
    );
}

#[test]
fn gap_change_is_absorbed_into_the_fill_child() {
    let report = spacer_run("spacer", |c| {
        shift(c, &["spacer"], 0.0, 8.0);
        resize(c, "spacer", 0.0, -8.0);
    });
    assert!(
        of_kind(&report, FindingKind::Size, "spacer").is_empty(),
        "{:#?}",
        report.findings
    );
    let gaps: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.slot == Some(SpacingSlot::Gap))
        .collect();
    assert_eq!(gaps.len(), 1, "{:#?}", report.findings);
    assert_eq!(gaps[0].severity, Severity::Error, "{:#?}", report.findings);
    assert_eq!(report.findings.len(), 1, "{:#?}", report.findings);
}

#[test]
fn unreadable_text_color_is_noted_by_node() {
    let report = exact(|c| {
        edit_element(&mut c.elements, "mock-title", &|e| {
            e.style.font_size = Some(24.0);
            e.style.color = None;
        });
    });
    assert!(
        report
            .notes
            .iter()
            .any(|n| n.contains("`title`") && n.contains("text color")),
        "{:#?}",
        report.notes
    );
}
