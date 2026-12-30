mod common;

use common::{load_basic, ops};
use protodactyl_model::validate::{Severity, validate};
use protodactyl_model::{
    LoopKind, PlatformForm, Project, ScreenRef, TransitionType, resolve_screen,
};
use protodactyl_ops::invert::invert;
use protodactyl_ops::sketch::compile;
use protodactyl_ops::{apply_ops, snippets};
use serde_json::{Value, json};

fn motion(project: &Project, id: &str) -> Value {
    let node = project.screens["login"].root.find(id).unwrap();
    serde_json::to_value(node).unwrap()["motion"].clone()
}

fn apply(project: &mut Project, value: Value) {
    apply_ops(project, &ops(value)).unwrap_or_else(|e| panic!("{} {:?}", e.message, e.hint));
}

fn sketched(project: &Project, text: &str) -> Project {
    let mut after = project.clone();
    let sketch = compile(project, text).unwrap_or_else(|e| panic!("{} {:?}", e.message, e.hint));
    apply_ops(&mut after, &sketch.ops).unwrap();
    after
}

#[test]
fn motion_is_set_and_unset_by_path_and_undone() {
    let (_dir, before) = load_basic();
    let mut project = before.clone();
    apply(
        &mut project,
        json!([
            {"op": "node.set", "screen": "login", "id": "title", "set": {"motion": {"enter": {"type": "fade"}}}},
            {"op": "node.set", "screen": "login", "id": "title", "set": {"motion.enter.duration": 400, "motion.loop": {"type": "pulse"}}}
        ]),
    );
    assert_eq!(
        motion(&project, "title"),
        json!({"enter": {"type": "fade", "duration": 400}, "loop": {"type": "pulse"}})
    );
    let set = project.clone();
    apply(
        &mut project,
        json!([{"op": "node.unset", "screen": "login", "id": "title", "keys": ["motion.loop", "motion.enter.duration"]}]),
    );
    assert_eq!(
        motion(&project, "title"),
        json!({"enter": {"type": "fade"}})
    );
    let mut back = project.clone();
    apply_ops(&mut back, &invert(&set, &project)).unwrap();
    assert_eq!(back.files(), set.files());
    apply(
        &mut project,
        json!([{"op": "node.unset", "screen": "login", "id": "title", "keys": ["motion.enter"]}]),
    );
    assert_eq!(project.files(), before.files());
    let mut back = set.clone();
    apply_ops(&mut back, &invert(&before, &set)).unwrap();
    assert_eq!(back.files(), before.files());
}

#[test]
fn a_state_and_a_platform_can_change_motion() {
    let (_dir, mut project) = load_basic();
    apply(
        &mut project,
        json!([
            {"op": "node.set", "screen": "login", "id": "title", "set": {
                "motion": {"enter": {"type": "fade"}},
                "platformSet.android.motion.press": "ripple"
            }},
            {"op": "state.override", "screen": "login", "state": "loading", "override": {
                "target": "title", "set": {"motion.loop": {"type": "shimmer"}}
            }}
        ]),
    );
    let shown = |screen: &str, device: &str| {
        let sref = ScreenRef::parse(screen).unwrap();
        let resolved = resolve_screen(&project, &sref, None, Some(device)).unwrap();
        let title = resolved.root.children.iter().find(|n| n.id == "title");
        title.unwrap().motion.unwrap()
    };
    let ios = shown("login", "iphone-15");
    assert!(ios.press.is_none() && ios.repeat.is_none() && ios.enter.is_some());
    assert!(shown("login", "pixel-8").press.is_some());
    let loading = shown("login@loading", "iphone-15");
    assert_eq!(loading.repeat.unwrap().r#type, LoopKind::Shimmer);
    assert!(loading.enter.is_some());
    assert!(
        validate(&project)
            .iter()
            .all(|d| d.severity != Severity::Error)
    );
}

#[test]
fn one_use_of_a_component_adds_to_its_motion() {
    let (_dir, mut project) = load_basic();
    apply(
        &mut project,
        json!([
            {"op": "component.set", "id": "button", "set": {"base.motion": {"press": "scale", "enter": {"type": "fade"}}}},
            {"op": "node.set", "screen": "login", "id": "submit", "set": {"motion": {"enter": {"type": "pop"}}}}
        ]),
    );
    let sref = ScreenRef::parse("login").unwrap();
    let resolved = resolve_screen(&project, &sref, None, None).unwrap();
    let submit = resolved.root.children.iter().find(|n| n.id == "submit");
    assert_eq!(
        serde_json::to_value(submit.unwrap().motion).unwrap(),
        json!({"press": "scale", "enter": {"type": "pop"}})
    );
}

#[test]
fn a_sketch_writes_motion_in_a_few_characters() {
    let (_dir, project) = load_basic();
    let text = "screen list\n  col#rows enter=slide-up:300:stagger=60\n    text \"One\" -> login modal:350:spring\n    text \"Two\" -> state:busy\n    text \"Three\" -> login\n  icon#spin loader loop=spin press=ripple\n  text \"Back\" -> back push:200\nedit list@busy\n  ~ spin loop=none enter=fade\n";
    let after = sketched(&project, text);
    let root = &after.screens["list"].root;
    let value = |id: &str| serde_json::to_value(root.find(id).unwrap()).unwrap()["motion"].clone();
    assert_eq!(
        value("rows"),
        json!({"enter": {"type": "slide-up", "duration": 300, "stagger": 60}})
    );
    assert_eq!(
        value("spin"),
        json!({"loop": {"type": "spin"}, "press": "ripple"})
    );
    let link = |id: &str| {
        let from = format!("list/{id}");
        let found = after
            .flows
            .links
            .iter()
            .find(|l| l.from.to_string() == from);
        found.unwrap().transition.clone()
    };
    let one = link("one").unwrap();
    assert_eq!((one.r#type, one.duration), (TransitionType::Modal, 350));
    assert!(one.easing.is_some());
    assert_eq!(link("two").unwrap().r#type, TransitionType::Smart);
    let three = link("three").unwrap();
    assert_eq!((three.r#type, three.duration), (TransitionType::Push, 250));
    assert_eq!(link("back").unwrap().duration, 200);
    let busy = &after.screens["list"].states["busy"].overrides[0].set;
    assert_eq!(busy["motion.loop"], Value::Null);
    assert_eq!(busy["motion.enter"]["type"], "fade");
    let cleared = sketched(
        &after,
        "edit list\n  ~ spin loop=none press=none\n  ~ rows enter=none\n",
    );
    let rows = cleared.screens["list"].root.find("rows").unwrap();
    assert!(rows.motion.is_none());
    assert!(
        validate(&after)
            .iter()
            .all(|d| d.severity != Severity::Error)
    );
}

#[test]
fn a_mistake_in_a_sketch_names_its_line() {
    let (_dir, project) = load_basic();
    for (line, part) in [
        ("text \"A\" -> login pusch:200", "pusch"),
        ("text \"A\" enter=slideup", "slideup"),
        ("text \"A\" -> https://example.com push", "no transition"),
        ("text \"A\" -> login push more", "one target"),
        ("text \"A\" -> none push", "one target"),
    ] {
        let error = compile(&project, &format!("screen a\n  {line}\n")).unwrap_err();
        assert!(error.message.contains("line 2"), "{}", error.message);
        assert!(error.message.contains(part), "{}", error.message);
        assert!(error.hint.is_some());
    }
}

#[test]
fn loading_parts_move() {
    let expand = |name: &str, params: Value| {
        let params = serde_json::from_value(params).unwrap();
        snippets::expand(&snippets::get(name).unwrap(), "x", &params).unwrap()
    };
    let spinner = expand("spinner", json!({"size": 40}));
    assert_eq!(
        spinner.motion.unwrap().repeat.unwrap().r#type,
        LoopKind::Spin
    );
    assert_eq!(
        serde_json::to_value(&spinner.size).unwrap(),
        json!({"w": 40, "h": 40})
    );
    let android = spinner.platform_set_for(PlatformForm::Android).unwrap();
    assert_eq!(android["src"], "loader-circle");
    let list = expand("skeleton-list", json!({"rows": 3}));
    assert_eq!(list.children.len(), 3);
    let shimmering = list
        .walk()
        .filter(|n| {
            n.motion
                .is_some_and(|m| m.repeat.unwrap().r#type == LoopKind::Shimmer)
        })
        .count();
    assert_eq!(shimmering, 9);
}
