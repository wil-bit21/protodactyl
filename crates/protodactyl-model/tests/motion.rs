use protodactyl_model::motion_text::{
    DIRECTION_NAMES, EASING_NAMES, ENTER_NAMES, LOOP_NAMES, PRESS_NAMES, TRANSITION_NAMES,
    enter_text, loop_text, parse_enter, parse_loop, parse_press, parse_transition, press_text,
    transition_text,
};
use protodactyl_model::path::apply_set;
use protodactyl_model::schema::{FileKind, schema_for};
use protodactyl_model::validate::{DiagCode, Diagnostic, Severity, validate};
use protodactyl_model::{Easing, Motion, Node, Project};
use serde_json::{Value, json};

mod common;

fn easing(value: Value) -> Easing {
    serde_json::from_value(value).unwrap()
}

#[test]
fn every_easing_starts_at_zero_ends_at_one_and_never_jumps() {
    let mut easings: Vec<Easing> = EASING_NAMES
        .iter()
        .map(|name| easing(json!(name)))
        .collect();
    easings.push(easing(json!([0.3, -0.4, 0.6, 1.5])));
    for easing in easings {
        assert_eq!(easing.at(0.0), 0.0, "{easing:?}");
        assert_eq!(easing.at(1.0), 1.0, "{easing:?}");
        let steps = 5000;
        let mut last = 0.0;
        for step in 1..=steps {
            let value = easing.at(f64::from(step) / f64::from(steps));
            assert!(value.is_finite(), "{easing:?} at {step}");
            assert!((value - last).abs() < 0.02, "{easing:?} jumps at {step}");
            last = value;
        }
    }
}

#[test]
fn motion_survives_a_round_trip_and_leaves_defaults_out() {
    let full = json!({
        "enter": {"type": "slide-up", "duration": 300, "delay": 40, "stagger": 60, "easing": [0.2, 0.0, 0.0, 1.0]},
        "loop": {"type": "spin", "duration": 900, "delay": 10},
        "press": "ripple"
    });
    let short = json!({"enter": {"type": "fade"}, "press": "none"});
    for value in [full, short, json!({})] {
        let motion: Motion = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(serde_json::to_value(motion).unwrap(), value);
    }
}

#[test]
fn a_node_without_motion_does_not_mention_it() {
    let node: Node = serde_json::from_value(json!({"id": "a", "type": "frame"})).unwrap();
    assert_eq!(
        serde_json::to_value(&node).unwrap(),
        json!({"id": "a", "type": "frame"})
    );
}

#[test]
fn files_without_motion_keep_their_bytes() {
    let dir = common::copy_fixture("basic");
    for (path, bytes) in Project::load(dir.path()).unwrap().files() {
        let text = String::from_utf8(bytes).unwrap();
        assert!(!text.contains("motion"), "{path}");
        let written = std::fs::read_to_string(dir.path().join("design").join(&path)).unwrap();
        assert_eq!(text, written.replace("\r\n", "\n"), "{path}");
    }
}

#[test]
fn the_short_form_reads_back_what_it_writes() {
    for text in [
        "push:300:spring",
        "slide:250:standard:left",
        "modal:350",
        "smart:250:0.2,0,0,1",
    ] {
        assert_eq!(transition_text(&parse_transition(text).unwrap()), text);
    }
    for text in [
        "fade",
        "slide-up:300:stagger=60",
        "pop:450:spring:delay=20:stagger=5",
    ] {
        assert_eq!(enter_text(&parse_enter(text).unwrap()), text);
    }
    for text in ["spin", "pulse:1200:delay=100"] {
        assert_eq!(loop_text(&parse_loop(text).unwrap()), text);
    }
    for name in TRANSITION_NAMES {
        parse_transition(name).unwrap();
    }
    for name in ENTER_NAMES {
        parse_enter(name).unwrap();
    }
    for name in LOOP_NAMES {
        parse_loop(name).unwrap();
    }
    for name in PRESS_NAMES {
        assert_eq!(press_text(parse_press(name).unwrap()), name);
    }
    for name in DIRECTION_NAMES {
        parse_transition(&format!("push:{name}")).unwrap();
    }
    assert_eq!(parse_transition("push").unwrap().duration, 250);
    assert_eq!(parse_transition("instant").unwrap().duration, 0);
}

#[test]
fn a_mistake_in_the_short_form_is_named_with_a_way_out() {
    let hint = |error: protodactyl_model::ProtodactylError| (error.message, error.hint.unwrap());
    let (message, near) = hint(parse_transition("pusch:300").unwrap_err());
    assert!(
        message.contains("pusch") && near.contains("did you mean \"push\""),
        "{near}"
    );
    let (message, near) = hint(parse_transition("push:300:sprng").unwrap_err());
    assert!(
        message.contains("sprng") && near.contains("did you mean \"spring\""),
        "{near}"
    );
    let (_, near) = hint(parse_enter("fade:0.3").unwrap_err());
    assert!(near.contains("whole milliseconds"), "{near}");
    let (message, _) = hint(parse_enter("fade:200:300").unwrap_err());
    assert!(message.contains("twice"), "{message}");
    parse_loop("spin:900:spring").unwrap_err();
    parse_enter("fade:left").unwrap_err();
    parse_transition("push:1,2,3").unwrap_err();
}

#[test]
fn a_wrong_motion_field_says_what_to_write() {
    let node: Node = serde_json::from_value(json!({"id": "a", "type": "frame"})).unwrap();
    let set = |path: &str, value: Value| {
        let set = [(path.to_string(), value)].into();
        apply_set(&node, FileKind::Screen, &["root"], &set).unwrap_err()
    };
    for error in [
        set("motion.enter.duration", json!(300)),
        set("motion.enter", json!("fade")),
    ] {
        assert!(
            error.hint.unwrap().contains("motion.enter={"),
            "{}",
            error.message
        );
    }
    let error = set("motion.loop.type", json!("spinn"));
    assert_eq!(
        error.hint.as_deref(),
        Some("did you mean \"spin\"?"),
        "{}",
        error.message
    );
    let error = set("motion.pres", json!("ripple"));
    assert!(error.hint.unwrap().contains("press"));
    let error = set("motion.enter", json!({"type": "fade", "easing": "sprung"}));
    assert!(error.message.contains("spring"), "{}", error.message);
}

fn basic() -> Project {
    Project::load(common::copy_fixture("basic").path()).unwrap()
}

fn with_motion(motion: Value) -> Vec<Diagnostic> {
    let mut project = basic();
    let root = &mut project.screens.get_mut("login").unwrap().root;
    root.motion = Some(serde_json::from_value(motion).unwrap());
    let all = validate(&project);
    all.into_iter()
        .filter(|d| d.at.as_deref().is_some_and(|at| at.contains("motion")))
        .collect()
}

#[test]
fn times_and_curves_out_of_range_are_errors() {
    for (motion, at) in [
        (
            json!({"enter": {"type": "fade", "duration": 10001}}),
            "enter.duration",
        ),
        (
            json!({"enter": {"type": "fade", "delay": 10001}}),
            "enter.delay",
        ),
        (
            json!({"enter": {"type": "fade", "stagger": 10001}}),
            "enter.stagger",
        ),
        (
            json!({"enter": {"type": "fade", "easing": [1.2, 0.0, 0.0, 1.0]}}),
            "enter.easing",
        ),
        (
            json!({"loop": {"type": "spin", "duration": 0}}),
            "loop.duration",
        ),
        (
            json!({"loop": {"type": "spin", "delay": 10001}}),
            "loop.delay",
        ),
    ] {
        let found = with_motion(motion);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].severity, Severity::Error);
        assert_eq!(found[0].code, DiagCode::InvalidValue);
        assert!(found[0].at.as_deref().unwrap().ends_with(at), "{found:?}");
        assert!(found[0].hint.is_some());
    }
    let fine =
        json!({"enter": {"type": "fade", "duration": 10000, "easing": [0.0, -1.0, 1.0, 2.0]}});
    assert!(with_motion(fine).is_empty());
}

#[test]
fn motion_that_does_nothing_is_a_warning() {
    let found = with_motion(json!({}));
    assert_eq!(found[0].code, DiagCode::MotionIgnored);
    assert_eq!(found[0].severity, Severity::Warning);

    let mut project = basic();
    let link = &mut project.flows.links[0];
    link.transition = Some(parse_transition("dissolve:300:left").unwrap());
    let warned = |project: &Project| {
        validate(project)
            .into_iter()
            .filter(|d| d.code == DiagCode::MotionIgnored)
            .count()
    };
    assert_eq!(warned(&project), 1);
    project.flows.links[0].transition = Some(parse_transition("push:300:left").unwrap());
    assert_eq!(warned(&project), 0);
    project.flows.links[0].transition = Some(parse_transition("push:10001").unwrap());
    assert!(
        validate(&project)
            .iter()
            .any(|d| d.at.as_deref() == Some("links[0].transition.duration"))
    );
}

#[test]
fn the_schema_lists_motion() {
    let screen = schema_for(FileKind::Screen).to_string();
    for word in ["\"stagger\"", "\"shimmer\"", "\"ripple\"", "\"emphasized\""] {
        assert!(screen.contains(word), "{word}");
    }
    let flows = schema_for(FileKind::Flows).to_string();
    for word in ["\"shared-axis\"", "\"direction\"", "\"easing\""] {
        assert!(flows.contains(word), "{word}");
    }
}
