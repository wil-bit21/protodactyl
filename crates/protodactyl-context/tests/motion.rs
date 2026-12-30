use std::path::PathBuf;

use protodactyl_context::{ContextBundle, ExportTarget, build_context, css_easing, to_markdown};
use protodactyl_model::motion_text::parse_transition;
use protodactyl_model::{DiskAssets, Easing, Project, ScreenRef};
use serde_json::{Value, json};

fn moving(target: ExportTarget) -> ContextBundle {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/basic");
    let mut project = Project::load(&root).unwrap();
    let screen = project.screens.get_mut("login").unwrap();
    let mut set = |id: &str, motion: Value| {
        screen.root.find_mut(id).unwrap().motion = Some(serde_json::from_value(motion).unwrap());
    };
    set(
        "root",
        json!({"enter": {"type": "slide-up", "stagger": 60}}),
    );
    set(
        "title",
        json!({"loop": {"type": "spin"}, "press": "ripple"}),
    );
    project.flows.links[0].transition = Some(parse_transition("modal:350:spring").unwrap());
    let sref = ScreenRef::parse("login").unwrap();
    build_context(
        &project,
        &sref,
        target,
        None,
        &DiskAssets::new(root.join("design")),
    )
    .unwrap()
}

#[test]
fn a_brief_states_times_and_curves_once_in_the_words_of_the_framework() {
    for (target, words) in [
        (
            ExportTarget::Web,
            ["cubic-bezier(0.05, 0.7, 0.1, 1)", "linear(0, "],
        ),
        (
            ExportTarget::Flutter,
            ["Cubic(0.05, 0.7, 0.1, 1)", "Curves.easeOutBack"],
        ),
        (
            ExportTarget::Compose,
            [
                "CubicBezierEasing(0.05f, 0.7f, 0.1f, 1f)",
                "spring(dampingRatio",
            ],
        ),
        (
            ExportTarget::Rn,
            ["Easing.bezier(0.05, 0.7, 0.1, 1)", "withSpring("],
        ),
    ] {
        let text = to_markdown(&moving(target));
        assert!(
            text.contains("enter slide-up 350 ms emphasized stagger 60 ms"),
            "{text}"
        );
        assert!(text.contains("loop spin 900 ms, press ripple"), "{text}");
        assert!(text.contains("(modal, 350 ms, spring)"), "{text}");
        for word in words {
            assert_eq!(text.matches(word).count(), 1, "{word}: {text}");
        }
        for part in [
            "- Enter: ",
            "- Loop: ",
            "- Press: ",
            "- Screens: ",
            "reduced motion",
        ] {
            assert_eq!(text.matches(part).count(), 1, "{part}: {text}");
        }
    }
}

#[test]
fn the_json_bundle_carries_the_same_motion() {
    let value = serde_json::to_value(moving(ExportTarget::Web)).unwrap();
    assert_eq!(value["tree"]["motion"]["enter"]["duration"], 350);
    assert_eq!(value["tree"]["motion"]["enter"]["easing"], "emphasized");
    assert_eq!(
        value["flows"]["outgoing"][0]["transition"]["easing"],
        "spring"
    );
    assert_eq!(
        value["motion"]["easings"]["emphasized"],
        "cubic-bezier(0.05, 0.7, 0.1, 1)"
    );
    assert_eq!(value["motion"]["how"].as_array().unwrap().len(), 4);
}

#[test]
fn css_curves_without_control_points_are_sampled() {
    let of = |name: &str| css_easing(serde_json::from_value::<Easing>(json!(name)).unwrap());
    assert_eq!(of("linear"), "linear");
    assert_eq!(of("standard"), "cubic-bezier(0.2, 0, 0, 1)");
    for name in ["spring", "bounce"] {
        let text = of(name);
        assert!(
            text.starts_with("linear(0, ") && text.ends_with(", 1)"),
            "{text}"
        );
    }
}
