use std::path::PathBuf;

use protodactyl_compare::{CompareInput, MatchHow, Matching, Normalized, match_nodes, normalize};
use protodactyl_context::{ExportTarget, build_context};
use protodactyl_model::{Capture, DiskAssets, Project, ScreenRef, State, Target};
use protodactyl_render::{RenderOptions, render_screen};
use serde_json::{Value, json};

struct Run {
    normalized: Normalized,
    matching: Matching,
}

fn run(state: &str, overrides: Value, edit_capture: impl FnOnce(&mut Value)) -> Run {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/exact");
    let mut project = Project::load(&root).unwrap();
    let parsed: State = serde_json::from_value(json!({ "overrides": overrides })).unwrap();
    project
        .screens
        .get_mut("login")
        .unwrap()
        .states
        .insert(state.to_string(), parsed);
    let assets = DiskAssets::new(root.join("design"));
    let mut capture: Value =
        serde_json::from_slice(&std::fs::read(root.join("capture.json")).unwrap()).unwrap();
    edit_capture(&mut capture);
    let capture: Capture = serde_json::from_value(capture).unwrap();
    let sref = ScreenRef::parse(&format!("login@{state}")).unwrap();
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
    Run {
        normalized,
        matching,
    }
}

#[test]
fn a_capture_lacking_a_state_added_node_reports_it_missing() {
    let run = run(
        "promo",
        json!([{
            "op": "add", "target": "root", "index": 1,
            "node": {
                "id": "banner", "type": "frame", "name": "Promo banner",
                "size": {"w": "fill", "h": 40}, "fill": "{color.primary}"
            }
        }]),
        |capture| {
            capture["elements"][0]["children"]
                .as_array_mut()
                .unwrap()
                .truncate(3);
        },
    );
    assert!(
        run.matching.missing.contains(&"banner".to_string()),
        "{:?} {:?}",
        run.matching.missing,
        run.matching.pairs
    );
}

#[test]
fn a_capture_that_still_has_a_state_removed_node_reports_it_extra() {
    let run = run(
        "plain",
        json!([{"op": "remove", "target": "subtitle"}]),
        |_| {},
    );
    assert!(!run.matching.missing.contains(&"subtitle".to_string()));
    assert!(
        run.matching
            .extra
            .iter()
            .any(|index| run.normalized.elements[*index].text.as_deref()
                == Some("Sign in to continue")),
        "{:?}",
        run.matching.extra
    );
}

#[test]
fn a_replaced_node_is_matched_by_its_new_id() {
    let run = run(
        "retitled",
        json!([{
            "op": "replace", "target": "title",
            "node": {"id": "title-2", "type": "text", "text": "Welcome back", "role": "heading"}
        }]),
        |capture| {
            let title = &mut capture["elements"][0]["children"][0];
            assert_eq!(title["id"], "mock-title");
            title["id"] = json!("mock-title-2");
        },
    );
    let pair = run
        .matching
        .pairs
        .iter()
        .find(|pair| pair.node == "title-2")
        .unwrap_or_else(|| panic!("{:?}", run.matching.pairs));
    assert_eq!(pair.how, MatchHow::Id);
    assert!(!run.matching.missing.contains(&"title-2".to_string()));
    assert!(!run.matching.missing.contains(&"title".to_string()));
}
