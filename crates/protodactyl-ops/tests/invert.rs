mod common;

use common::{load_basic, ops};
use protodactyl_ops::invert::{invert, narrow_inverse};
use protodactyl_ops::op::op_names;
use protodactyl_ops::{Op, apply_ops};
use serde_json::{Value, json};

#[test]
fn every_op_round_trips_serde() {
    let mut seen = Vec::new();
    for src in include_str!("data/all-ops.jsonl").lines() {
        let op: Op = serde_json::from_str(src).unwrap_or_else(|e| panic!("{src}: {e}"));
        let expected: Value = serde_json::from_str(src).unwrap();
        assert_eq!(serde_json::to_value(&op).unwrap(), expected, "{src}");
        seen.push(expected["op"].as_str().unwrap().to_string());
    }
    for name in op_names() {
        assert!(
            seen.iter().any(|s| s == name),
            "tests/data/all-ops.jsonl has no line for op {name:?}; add one"
        );
    }
}

#[test]
fn screen_put_replaces_and_creates() {
    let (_dir, mut project) = load_basic();
    apply_ops(
        &mut project,
        &ops(json!([
            {"op": "screen.put", "screen": {"schema": "protodactyl/1", "id": "login",
                "root": {"id": "root", "type": "frame", "children": [{"id": "title", "type": "text", "text": "Hi"}]}}},
            {"op": "screen.put", "screen": {"schema": "protodactyl/1", "id": "promo", "root": {"id": "root", "type": "frame"}}}
        ])),
    )
    .unwrap();
    let login = project.screen("login").unwrap();
    assert_eq!(
        login.root.find("title").unwrap().text.as_deref(),
        Some("Hi")
    );
    assert!(login.states.is_empty());
    assert!(project.screen("promo").is_ok());
}

#[test]
fn duplicate_screen_add_hint_names_put() {
    let (_dir, mut project) = load_basic();
    let err = apply_ops(
        &mut project,
        &ops(json!([{"op": "screen.add", "id": "login"}])),
    )
    .unwrap_err();
    assert_eq!(err.code, protodactyl_model::ErrorCode::DuplicateId);
    assert!(err.hint.unwrap().contains("screen.put"));
}

#[test]
fn duplicate_component_add_hint_names_put() {
    let (_dir, mut project) = load_basic();
    let component = serde_json::to_value(project.component("button").unwrap()).unwrap();
    let err = apply_ops(
        &mut project,
        &ops(json!([{"op": "component.add", "component": component}])),
    )
    .unwrap_err();
    assert_eq!(err.code, protodactyl_model::ErrorCode::DuplicateId);
    assert!(err.hint.unwrap().contains("component.put"));
}

#[test]
fn referenced_component_rm_hint_names_put() {
    let (_dir, mut project) = load_basic();
    let err = apply_ops(
        &mut project,
        &ops(json!([{"op": "component.rm", "id": "button"}])),
    )
    .unwrap_err();
    assert_eq!(err.code, protodactyl_model::ErrorCode::Referenced);
    assert!(err.hint.unwrap().contains("component.put"));
}

#[test]
fn tokens_flows_manifest_put_replace_whole_files() {
    let (_dir, mut project) = load_basic();
    apply_ops(
        &mut project,
        &ops(json!([
            {"op": "tokens.put", "tokens": {"$modes": [], "color": {"accent": {"$type": "color", "$value": "#F97316"}}}},
            {"op": "flows.put", "flows": {"schema": "protodactyl/1", "links": []}},
            {"op": "manifest.put", "manifest": {"schema": "protodactyl/1", "name": "Other", "defaultDevice": "pixel-8", "targets": ["flutter"]}}
        ])),
    )
    .unwrap();
    assert!(project.tokens.get("color.accent").is_some());
    assert!(project.tokens.get("color.primary").is_none());
    assert!(project.flows.links.is_empty());
    assert_eq!(project.manifest.name, "Other");
}

#[test]
fn optional_field_forms_round_trip_serde() {
    let forms = [
        json!({"op":"token.set","path":"color.accent","value":"#112233","mode":"dark","type":"color"}),
        json!({"op":"screen.add","id":"copy","from":"login","name":"Copy","device":"pixel-8"}),
        json!({"op":"screen.add","id":"fresh","root":{"id":"root","type":"frame"}}),
        json!({"op":"flow.link","from":"login/title","on":"tap","action":"open-url","url":"https://example.com","state":"error","delay":300}),
        json!({"op":"state.rm","screen":"login","state":"error","cascade":true}),
        json!({"op":"state.add","screen":"login","state":"busy","overrides":[{"target":"submit","set":{"variant.loading":true}}]}),
        json!({"op":"node.rm","screen":"login","id":"title","cascade":true}),
        json!({"op":"screen.rm","id":"home","cascade":true}),
    ];
    for form in forms {
        let op: Op = serde_json::from_value(form.clone()).unwrap_or_else(|e| panic!("{form}: {e}"));
        assert_eq!(serde_json::to_value(&op).unwrap(), form);
    }
}

fn setup(name: &str) -> Vec<Op> {
    match name {
        "component.rm" => ops(json!([
            {"op": "node.rm", "screen": "login", "id": "email", "cascade": true},
            {"op": "node.rm", "screen": "login", "id": "password", "cascade": true}
        ])),
        _ => Vec::new(),
    }
}

#[test]
fn apply_then_invert_restores_bytes() {
    for src in include_str!("data/all-ops.jsonl").lines() {
        let op: Op = serde_json::from_str(src).unwrap();
        let name = op_name(src);
        let (_dir, mut before) = load_basic();
        apply_ops(&mut before, &setup(&name)).unwrap();
        let mut after = before.clone();
        apply_ops(&mut after, &[op]).unwrap();
        let inverse = invert(&before, &after);
        let mut back = after.clone();
        apply_ops(&mut back, &inverse).unwrap_or_else(|e| panic!("{src}: {}", e.message));
        assert_eq!(back.files(), before.files(), "{src}");
    }
}

fn op_name(src: &str) -> String {
    serde_json::from_str::<Value>(src).unwrap()["op"]
        .as_str()
        .unwrap()
        .to_string()
}

#[test]
fn multi_op_batch_inverts_to_the_same_bytes() {
    let (_dir, before) = load_basic();
    let mut after = before.clone();
    apply_ops(
        &mut after,
        &ops(json!([
            {"op": "screen.add", "id": "promo"},
            {"op": "node.set", "screen": "login", "id": "title", "set": {"text": "Yo"}},
            {"op": "token.set", "path": "color.accent", "value": "#F97316"},
            {"op": "component.set", "id": "button", "set": {"base.radius": 12}},
            {"op": "flow.link", "from": "promo/root", "on": "tap", "action": "navigate", "to": "home"},
            {"op": "screen.rm", "id": "home", "cascade": true}
        ])),
    )
    .unwrap();
    let mut back = after.clone();
    apply_ops(&mut back, &invert(&before, &after)).unwrap();
    assert_eq!(back.files(), before.files());
}

#[test]
fn created_screen_with_a_flow_link_inverts_and_reapplies() {
    let (_dir, before) = load_basic();
    let mut after = before.clone();
    apply_ops(
        &mut after,
        &ops(json!([
            {"op": "screen.add", "id": "promo"},
            {"op": "flow.link", "from": "login/title", "on": "tap", "action": "navigate", "to": "promo"}
        ])),
    )
    .unwrap();
    let undo = invert(&before, &after);
    let mut back = after.clone();
    apply_ops(&mut back, &undo).unwrap();
    assert_eq!(back.files(), before.files());
    let redo = invert(&after, &back);
    let mut again = back.clone();
    apply_ops(&mut again, &redo).unwrap();
    assert_eq!(again.files(), after.files());
}

fn login_text(project: &protodactyl_model::Project, id: &str) -> Option<String> {
    project
        .screen("login")
        .unwrap()
        .root
        .find(id)
        .unwrap()
        .text
        .clone()
}

#[test]
fn narrow_inverse_keeps_other_edits() {
    let (_dir, before) = load_basic();
    let mut after = before.clone();
    apply_ops(
        &mut after,
        &ops(json!([{"op":"node.set","screen":"login","id":"title","set":{"text":"Hi"}}])),
    )
    .unwrap();
    let mut current = after.clone();
    apply_ops(
        &mut current,
        &ops(json!([{"op":"node.add","screen":"login","parent":"root","node":{"id":"badge","type":"rect"}}])),
    )
    .unwrap();
    let inverse = narrow_inverse(&before, &after, &current).unwrap();
    apply_ops(&mut current, &inverse).unwrap();
    assert_eq!(login_text(&current, "title"), login_text(&before, "title"));
    assert!(
        current
            .screen("login")
            .unwrap()
            .root
            .find("badge")
            .is_some()
    );
}

#[test]
fn narrow_refuses_when_the_same_field_changed() {
    let (_dir, before) = load_basic();
    let mut after = before.clone();
    apply_ops(
        &mut after,
        &ops(json!([{"op":"node.set","screen":"login","id":"title","set":{"text":"Hi"}}])),
    )
    .unwrap();
    let mut current = after.clone();
    apply_ops(
        &mut current,
        &ops(json!([{"op":"node.set","screen":"login","id":"title","set":{"text":"Yo"}}])),
    )
    .unwrap();
    assert!(narrow_inverse(&before, &after, &current).is_none());
}

#[test]
fn narrow_refuses_non_screen_files() {
    let (_dir, before) = load_basic();
    let mut after = before.clone();
    apply_ops(
        &mut after,
        &ops(json!([{"op":"manifest.set","set":{"name":"Renamed"}}])),
    )
    .unwrap();
    let current = after.clone();
    assert!(narrow_inverse(&before, &after, &current).is_none());
}

#[test]
fn narrow_readds_removed_node_at_its_index() {
    let (_dir, before) = load_basic();
    let index = before
        .screen("login")
        .unwrap()
        .root
        .children
        .iter()
        .position(|c| c.id.as_str() == "title")
        .unwrap();
    let mut after = before.clone();
    apply_ops(
        &mut after,
        &ops(json!([{"op":"node.rm","screen":"login","id":"title"}])),
    )
    .unwrap();
    let mut current = after.clone();
    apply_ops(
        &mut current,
        &ops(json!([{"op":"node.add","screen":"login","parent":"root","node":{"id":"badge","type":"rect"}}])),
    )
    .unwrap();
    let inverse = narrow_inverse(&before, &after, &current).unwrap();
    apply_ops(&mut current, &inverse).unwrap();
    let children = &current.screen("login").unwrap().root.children;
    assert_eq!(children[index].id.as_str(), "title");
    assert_eq!(children.last().unwrap().id.as_str(), "badge");
}

#[test]
fn narrow_restores_unset_and_removes_added_nodes() {
    let (_dir, before) = load_basic();
    let mut after = before.clone();
    apply_ops(
        &mut after,
        &ops(json!([
            {"op":"node.add","screen":"login","parent":"root","node":{"id":"extra","type":"rect"}},
            {"op":"node.unset","screen":"login","id":"title","keys":["text"]}
        ])),
    )
    .unwrap();
    let mut current = after.clone();
    let inverse = narrow_inverse(&before, &after, &current).unwrap();
    apply_ops(&mut current, &inverse).unwrap();
    assert_eq!(current.files(), before.files());
}

fn child_ids(project: &protodactyl_model::Project, parent: &str) -> Vec<String> {
    project
        .screen("login")
        .unwrap()
        .root
        .find(parent)
        .unwrap()
        .children
        .iter()
        .map(|c| c.id.as_str().to_string())
        .collect()
}

fn rects(ids: &[&str]) -> Vec<Value> {
    ids.iter()
        .map(|id| json!({"id": id, "type": "rect"}))
        .collect()
}

fn project_with_root_children(ids: &[&str]) -> protodactyl_model::Project {
    let (_dir, mut project) = load_basic();
    let existing: Vec<String> = child_ids(&project, "root");
    let mut batch: Vec<Value> = existing
        .iter()
        .map(|id| json!({"op":"node.rm","screen":"login","id":id,"cascade":true}))
        .collect();
    for node in rects(ids) {
        batch.push(json!({"op":"node.add","screen":"login","parent":"root","node":node}));
    }
    apply_ops(&mut project, &ops(Value::Array(batch))).unwrap();
    project
}

fn run(project: &protodactyl_model::Project, batch: Value) -> protodactyl_model::Project {
    let mut next = project.clone();
    apply_ops(&mut next, &ops(batch)).unwrap();
    next
}

#[test]
fn narrow_refuses_when_another_writer_added_inside_an_added_node() {
    let (_dir, before) = load_basic();
    let after = run(
        &before,
        json!([{"op":"node.add","screen":"login","parent":"root","node":{"id":"card","type":"frame"}}]),
    );
    let current = run(
        &after,
        json!([{"op":"node.add","screen":"login","parent":"card","node":{"id":"note","type":"text"}}]),
    );
    assert!(narrow_inverse(&before, &after, &current).is_none());
}

#[test]
fn narrow_refuses_when_another_writer_moved_a_node_into_an_added_node() {
    let (_dir, before) = load_basic();
    let after = run(
        &before,
        json!([{"op":"node.add","screen":"login","parent":"root","node":{"id":"card","type":"frame"}}]),
    );
    let current = run(
        &after,
        json!([{"op":"node.mv","screen":"login","id":"spacer","parent":"card"}]),
    );
    assert!(narrow_inverse(&before, &after, &current).is_none());
}

#[test]
fn narrow_removes_an_added_subtree_nobody_touched() {
    let (_dir, before) = load_basic();
    let after = run(
        &before,
        json!([
            {"op":"node.add","screen":"login","parent":"root","node":{"id":"card","type":"frame"}},
            {"op":"node.add","screen":"login","parent":"card","node":{"id":"inner","type":"text"}}
        ]),
    );
    let mut current = after.clone();
    let inverse = narrow_inverse(&before, &after, &current).unwrap();
    apply_ops(&mut current, &inverse).unwrap();
    assert_eq!(current.files(), before.files());
}

#[test]
fn narrow_readds_removed_siblings_in_their_original_order() {
    let before = project_with_root_children(&["a", "zeta", "c", "alpha", "e"]);
    let after = run(
        &before,
        json!([
            {"op":"node.rm","screen":"login","id":"zeta"},
            {"op":"node.rm","screen":"login","id":"alpha"}
        ]),
    );
    let mut current = after.clone();
    let inverse = narrow_inverse(&before, &after, &current).unwrap();
    apply_ops(&mut current, &inverse).unwrap();
    assert_eq!(
        child_ids(&current, "root"),
        ["a", "zeta", "c", "alpha", "e"]
    );
}

#[test]
fn narrow_readd_anchors_to_the_preceding_sibling() {
    let before = project_with_root_children(&["a", "b", "c", "d"]);
    let after = run(&before, json!([{"op":"node.rm","screen":"login","id":"b"}]));
    let mut current = run(
        &after,
        json!([{"op":"node.add","screen":"login","parent":"root","index":0,"node":{"id":"zz","type":"rect"}}]),
    );
    let inverse = narrow_inverse(&before, &after, &current).unwrap();
    apply_ops(&mut current, &inverse).unwrap();
    assert_eq!(child_ids(&current, "root"), ["zz", "a", "b", "c", "d"]);
}

#[test]
fn narrow_readd_at_the_start_anchors_to_the_start() {
    let before = project_with_root_children(&["a", "b", "c"]);
    let after = run(&before, json!([{"op":"node.rm","screen":"login","id":"a"}]));
    let mut current = run(
        &after,
        json!([{"op":"node.add","screen":"login","parent":"root","index":0,"node":{"id":"zz","type":"rect"}}]),
    );
    let inverse = narrow_inverse(&before, &after, &current).unwrap();
    apply_ops(&mut current, &inverse).unwrap();
    assert_eq!(child_ids(&current, "root"), ["a", "zz", "b", "c"]);
}

fn nested_project() -> protodactyl_model::Project {
    let mut project = project_with_root_children(&["a", "b", "c"]);
    apply_ops(
        &mut project,
        &ops(json!([
            {"op":"node.add","screen":"login","parent":"root","node":{"id":"box","type":"frame","children":rects(&["x","y","z"])}}
        ])),
    )
    .unwrap();
    project
}

#[test]
fn narrow_moves_a_node_back_across_parents() {
    let before = nested_project();
    let after = run(
        &before,
        json!([{"op":"node.mv","screen":"login","id":"y","parent":"root","index":0}]),
    );
    let mut current = run(
        &after,
        json!([{"op":"node.add","screen":"login","parent":"box","index":0,"node":{"id":"w","type":"rect"}}]),
    );
    let inverse = narrow_inverse(&before, &after, &current).unwrap();
    apply_ops(&mut current, &inverse).unwrap();
    assert_eq!(child_ids(&current, "box"), ["w", "x", "y", "z"]);
    assert_eq!(child_ids(&current, "root"), ["a", "b", "c", "box"]);
}

#[test]
fn narrow_moves_two_nodes_back_in_their_original_order() {
    let before = nested_project();
    let after = run(
        &before,
        json!([
            {"op":"node.mv","screen":"login","id":"z","parent":"root","index":0},
            {"op":"node.mv","screen":"login","id":"x","parent":"root","index":0}
        ]),
    );
    let mut current = after.clone();
    let inverse = narrow_inverse(&before, &after, &current).unwrap();
    apply_ops(&mut current, &inverse).unwrap();
    assert_eq!(current.files(), before.files());
}

#[test]
fn narrow_refuses_when_a_moved_node_moved_again() {
    let before = nested_project();
    let after = run(
        &before,
        json!([{"op":"node.mv","screen":"login","id":"y","parent":"root","index":0}]),
    );
    let current = run(
        &after,
        json!([{"op":"node.mv","screen":"login","id":"y","parent":"box"}]),
    );
    let inverse = narrow_inverse(&before, &after, &current).unwrap();
    assert!(inverse.is_empty());
    assert_eq!(child_ids(&current, "box"), ["x", "z", "y"]);
}

#[test]
fn narrow_reorders_within_one_parent_around_a_concurrent_insert() {
    let before = project_with_root_children(&["a", "b", "c"]);
    let after = run(
        &before,
        json!([{"op":"node.mv","screen":"login","id":"a","parent":"root"}]),
    );
    let mut current = run(
        &after,
        json!([{"op":"node.add","screen":"login","parent":"root","index":1,"node":{"id":"zz","type":"rect"}}]),
    );
    let inverse = narrow_inverse(&before, &after, &current).unwrap();
    assert!(!inverse.is_empty());
    apply_ops(&mut current, &inverse).unwrap();
    assert_eq!(child_ids(&current, "root"), ["a", "b", "zz", "c"]);
}

#[test]
fn narrow_refuses_when_the_siblings_were_reordered_by_another_writer() {
    let before = project_with_root_children(&["a", "b", "c"]);
    let after = run(
        &before,
        json!([{"op":"node.mv","screen":"login","id":"a","parent":"root"}]),
    );
    let current = run(
        &after,
        json!([{"op":"node.mv","screen":"login","id":"c","parent":"root","index":0}]),
    );
    assert!(narrow_inverse(&before, &after, &current).is_none());
}

#[test]
fn narrow_restores_one_nested_field_and_keeps_the_neighbour() {
    let (_dir, before) = load_basic();
    let start = run(
        &before,
        json!([{"op":"node.set","screen":"login","id":"root","set":{"layout":{"mode":"column","gap":4,"padding":8}}}]),
    );
    let after = run(
        &start,
        json!([{"op":"node.set","screen":"login","id":"root","set":{"layout.gap":12}}]),
    );
    let mut current = run(
        &after,
        json!([{"op":"node.set","screen":"login","id":"root","set":{"layout.padding":20}}]),
    );
    let inverse = narrow_inverse(&start, &after, &current).unwrap();
    apply_ops(&mut current, &inverse).unwrap();
    let layout = serde_json::to_value(&current.screen("login").unwrap().root.layout).unwrap();
    assert_eq!(layout["gap"], json!(4));
    assert_eq!(layout["padding"], json!(20));
}

fn wrap_edit(before: &protodactyl_model::Project) -> protodactyl_model::Project {
    run(
        before,
        json!([
            {"op":"node.add","screen":"login","parent":"root","index":0,"node":{"id":"card","type":"frame"}},
            {"op":"node.mv","screen":"login","id":"email","parent":"card"}
        ]),
    )
}

#[test]
fn narrow_undoes_a_wrap_in_a_new_frame_beside_an_unrelated_edit() {
    let (_dir, before) = load_basic();
    let after = wrap_edit(&before);
    let mut current = run(
        &after,
        json!([{"op":"node.set","screen":"login","id":"title","set":{"text":"Other"}}]),
    );
    let inverse = narrow_inverse(&before, &after, &current).unwrap();
    apply_ops(&mut current, &inverse).unwrap();
    assert_eq!(child_ids(&current, "root"), child_ids(&before, "root"));
    assert!(current.screen("login").unwrap().root.find("card").is_none());
    assert_eq!(login_text(&current, "title").as_deref(), Some("Other"));
}

#[test]
fn narrow_refuses_a_wrap_when_another_writer_added_inside_the_frame() {
    let (_dir, before) = load_basic();
    let after = wrap_edit(&before);
    let current = run(
        &after,
        json!([{"op":"node.add","screen":"login","parent":"card","node":{"id":"note","type":"text"}}]),
    );
    assert!(narrow_inverse(&before, &after, &current).is_none());
}

#[test]
fn narrow_moves_two_nodes_back_when_ids_sort_against_index_order() {
    let (_dir, mut before) = load_basic();
    apply_ops(
        &mut before,
        &ops(json!([
            {"op":"node.add","screen":"login","parent":"root","node":{"id":"box","type":"frame","children":rects(&["p","zed","ant","q"])}}
        ])),
    )
    .unwrap();
    let after = run(
        &before,
        json!([
            {"op":"node.mv","screen":"login","id":"zed","parent":"root"},
            {"op":"node.mv","screen":"login","id":"ant","parent":"root"}
        ]),
    );
    let mut current = run(
        &after,
        json!([{"op":"node.add","screen":"login","parent":"box","index":0,"node":{"id":"w","type":"rect"}}]),
    );
    let inverse = narrow_inverse(&before, &after, &current).unwrap();
    apply_ops(&mut current, &inverse).unwrap();
    assert_eq!(child_ids(&current, "box"), ["w", "p", "zed", "ant", "q"]);
    assert_eq!(child_ids(&current, "root"), child_ids(&before, "root"));
}

fn notes(project: &protodactyl_model::Project) -> Vec<(String, String)> {
    project
        .screen("login")
        .unwrap()
        .annotations
        .iter()
        .map(|a| (a.target.clone(), a.text.clone()))
        .collect()
}

fn note(target: &str, text: &str) -> (String, String) {
    (target.to_string(), text.to_string())
}

fn add_note(
    project: &protodactyl_model::Project,
    target: &str,
    text: &str,
) -> protodactyl_model::Project {
    run(
        project,
        json!([{"op":"annotation.add","screen":"login","target":target,"text":text}]),
    )
}

fn rm_note(project: &protodactyl_model::Project, target: &str) -> protodactyl_model::Project {
    run(
        project,
        json!([{"op":"annotation.rm","screen":"login","target":target}]),
    )
}

fn undo(
    before: &protodactyl_model::Project,
    after: &protodactyl_model::Project,
    current: &protodactyl_model::Project,
) -> Option<protodactyl_model::Project> {
    let inverse = narrow_inverse(before, after, current)?;
    let mut next = current.clone();
    apply_ops(&mut next, &inverse).unwrap();
    Some(next)
}

fn set_title(project: &protodactyl_model::Project, text: &str) -> protodactyl_model::Project {
    run(
        project,
        json!([{"op":"node.set","screen":"login","id":"title","set":{"text":text}}]),
    )
}

#[test]
fn narrow_undoes_an_added_annotation() {
    let (_dir, before) = load_basic();
    let after = add_note(&before, "title", "mine");
    let undone = undo(&before, &after, &after).unwrap();
    assert_eq!(notes(&undone), notes(&before));
}

#[test]
fn narrow_undoes_an_added_annotation_and_keeps_an_agents_node_edit() {
    let (_dir, before) = load_basic();
    let after = add_note(&before, "title", "mine");
    let current = set_title(&after, "Agent title");
    let undone = undo(&before, &after, &current).unwrap();
    assert_eq!(notes(&undone), notes(&before));
    assert_eq!(login_text(&undone, "title").as_deref(), Some("Agent title"));
}

#[test]
fn narrow_undoes_only_my_annotation_when_the_agent_added_its_own() {
    let (_dir, before) = load_basic();
    let after = add_note(&before, "title", "mine");
    let current = add_note(&after, "email", "agent");
    let undone = undo(&before, &after, &current).unwrap();
    assert_eq!(
        notes(&undone),
        vec![
            note("submit", "Disabled until both fields are non-empty."),
            note("email", "agent")
        ]
    );
}

#[test]
fn narrow_refuses_an_added_annotation_the_agent_rewrote() {
    let (_dir, before) = load_basic();
    let after = add_note(&before, "title", "mine");
    let current = add_note(&rm_note(&after, "title"), "title", "agent text");
    assert!(narrow_inverse(&before, &after, &current).is_none());
}

#[test]
fn narrow_has_nothing_to_do_when_the_agent_already_removed_my_annotation() {
    let (_dir, before) = load_basic();
    let after = add_note(&before, "title", "mine");
    let current = rm_note(&after, "title");
    let inverse = narrow_inverse(&before, &after, &current).unwrap();
    assert!(inverse.is_empty());
}

#[test]
fn narrow_puts_a_removed_annotation_back_and_keeps_the_agents_edit() {
    let (_dir, before) = load_basic();
    let after = rm_note(&before, "submit");
    let current = set_title(&add_note(&after, "email", "agent"), "Agent title");
    let undone = undo(&before, &after, &current).unwrap();
    assert_eq!(
        notes(&undone),
        vec![
            note("email", "agent"),
            note("submit", "Disabled until both fields are non-empty.")
        ]
    );
    assert_eq!(login_text(&undone, "title").as_deref(), Some("Agent title"));
}

#[test]
fn narrow_puts_a_removed_annotation_back_beside_one_the_agent_wrote_for_that_node() {
    let (_dir, before) = load_basic();
    let after = rm_note(&before, "submit");
    let current = add_note(&after, "submit", "agent text");
    let undone = undo(&before, &after, &current).unwrap();
    assert_eq!(
        notes(&undone),
        vec![
            note("submit", "agent text"),
            note("submit", "Disabled until both fields are non-empty.")
        ]
    );
}

#[test]
fn narrow_accepts_a_removed_annotation_the_agent_already_restored_identically() {
    let (_dir, before) = load_basic();
    let after = rm_note(&before, "submit");
    let current = before.clone();
    let inverse = narrow_inverse(&before, &after, &current).unwrap();
    assert!(inverse.is_empty());
}

#[test]
fn narrow_refuses_to_put_back_an_annotation_whose_node_is_gone() {
    let (_dir, before) = load_basic();
    let after = rm_note(&before, "submit");
    let current = run(
        &after,
        json!([{"op":"node.rm","screen":"login","id":"submit","cascade":true}]),
    );
    assert!(narrow_inverse(&before, &after, &current).is_none());
}

fn edit_note(
    project: &protodactyl_model::Project,
    target: &str,
    text: &str,
) -> protodactyl_model::Project {
    add_note(&rm_note(project, target), target, text)
}

#[test]
fn narrow_restores_an_edited_annotation() {
    let (_dir, before) = load_basic();
    let after = edit_note(&before, "submit", "new text");
    let current = set_title(&after, "Agent title");
    let undone = undo(&before, &after, &current).unwrap();
    assert_eq!(notes(&undone), notes(&before));
    assert_eq!(login_text(&undone, "title").as_deref(), Some("Agent title"));
}

#[test]
fn narrow_refuses_an_edited_annotation_the_agent_edited_again() {
    let (_dir, before) = load_basic();
    let after = edit_note(&before, "submit", "new text");
    let current = edit_note(&after, "submit", "agent text");
    assert!(narrow_inverse(&before, &after, &current).is_none());
}

#[test]
fn narrow_refuses_an_edited_annotation_the_agent_removed() {
    let (_dir, before) = load_basic();
    let after = edit_note(&before, "submit", "new text");
    let current = rm_note(&after, "submit");
    assert!(narrow_inverse(&before, &after, &current).is_none());
}

#[test]
fn narrow_undoes_an_annotation_on_a_node_the_same_edit_added_before_removing_the_node() {
    let (_dir, before) = load_basic();
    let added = run(
        &before,
        json!([{"op":"node.add","screen":"login","parent":"root","node":{"id":"badge","type":"rect"}}]),
    );
    let after = add_note(&added, "badge", "on the badge");
    let inverse = narrow_inverse(&before, &after, &after).unwrap();
    let rm_note_at = inverse
        .iter()
        .position(|op| matches!(op, Op::AnnotationRm { .. }))
        .unwrap();
    let rm_node_at = inverse
        .iter()
        .position(|op| matches!(op, Op::NodeRm { .. }))
        .unwrap();
    assert!(rm_note_at < rm_node_at);
    let mut current = after.clone();
    apply_ops(&mut current, &inverse).unwrap();
    assert_eq!(notes(&current), notes(&before));
    assert!(
        current
            .screen("login")
            .unwrap()
            .root
            .find("badge")
            .is_none()
    );
}

#[test]
fn narrow_restores_an_annotation_after_the_node_it_targets_is_back() {
    let (_dir, base) = load_basic();
    let before = add_note(
        &run(
            &base,
            json!([{"op":"node.add","screen":"login","parent":"root","node":{"id":"badge","type":"rect"}}]),
        ),
        "badge",
        "on the badge",
    );
    let after = run(
        &before,
        json!([
            {"op":"annotation.rm","screen":"login","target":"badge"},
            {"op":"node.rm","screen":"login","id":"badge","cascade":true}
        ]),
    );
    let inverse = narrow_inverse(&before, &after, &after).unwrap();
    let add_node_at = inverse
        .iter()
        .position(|op| matches!(op, Op::NodeAdd { .. }))
        .unwrap();
    let add_note_at = inverse
        .iter()
        .position(|op| matches!(op, Op::AnnotationAdd { .. }))
        .unwrap();
    assert!(add_node_at < add_note_at);
    let mut current = after.clone();
    apply_ops(&mut current, &inverse).unwrap();
    assert_eq!(notes(&current), notes(&before));
}

#[test]
fn narrow_restores_every_note_of_a_target_that_held_two() {
    let (_dir, before) = load_basic();
    let twin = add_note(&before, "submit", "second");
    let after = rm_note(&twin, "submit");
    let current = set_title(&after, "Agent title");
    let undone = undo(&twin, &after, &current).unwrap();
    assert_eq!(notes(&undone), notes(&twin));
    assert_eq!(login_text(&undone, "title").as_deref(), Some("Agent title"));
}

#[test]
fn narrow_undoes_a_second_note_on_a_node_after_the_agent_edited_the_screen() {
    let (_dir, before) = load_basic();
    let after = add_note(&before, "submit", "second");
    let current = set_title(&after, "Agent title");
    let undone = undo(&before, &after, &current).unwrap();
    assert_eq!(notes(&undone), notes(&before));
    assert_eq!(login_text(&undone, "title").as_deref(), Some("Agent title"));
}

#[test]
fn narrow_undoes_my_note_and_keeps_the_note_the_agent_added_on_the_same_node() {
    let (_dir, before) = load_basic();
    let after = add_note(&before, "title", "mine");
    let current = add_note(&after, "title", "agent");
    let undone = undo(&before, &after, &current).unwrap();
    assert_eq!(
        notes(&undone),
        vec![
            note("submit", "Disabled until both fields are non-empty."),
            note("title", "agent"),
        ]
    );
}

#[test]
fn narrow_undoes_my_second_note_when_the_agent_replaced_the_first() {
    let (_dir, before) = load_basic();
    let after = add_note(&before, "submit", "mine");
    let replaced = edit_note(&after, "submit", "x");
    let current = add_note(&replaced, "submit", "mine");
    assert_eq!(
        notes(&current),
        vec![note("submit", "x"), note("submit", "mine")]
    );
    let undone = undo(&before, &after, &current).unwrap();
    assert_eq!(notes(&undone), vec![note("submit", "x")]);
}

#[test]
fn narrow_tells_identical_notes_apart_by_how_many_there_are() {
    let (_dir, before) = load_basic();
    let after = add_note(
        &before,
        "submit",
        "Disabled until both fields are non-empty.",
    );
    let current = set_title(&after, "Agent title");
    let undone = undo(&before, &after, &current).unwrap();
    assert_eq!(notes(&undone), notes(&before));
}

#[test]
fn narrow_refuses_when_the_agent_removed_one_of_two_identical_notes() {
    let (_dir, before) = load_basic();
    let after = add_note(
        &before,
        "submit",
        "Disabled until both fields are non-empty.",
    );
    let current = rm_note(&after, "submit");
    assert!(narrow_inverse(&before, &after, &current).is_none());
}

fn badge_project() -> protodactyl_model::Project {
    let (_dir, base) = load_basic();
    run(
        &base,
        json!([{"op":"node.add","screen":"login","parent":"root","node":{"id":"badge","type":"frame","children":[{"id":"dot","type":"rect"}]}}]),
    )
}

fn without_badge(project: &protodactyl_model::Project) -> protodactyl_model::Project {
    run(
        project,
        json!([{"op":"node.rm","screen":"login","id":"badge","cascade":true}]),
    )
}

fn has_node(project: &protodactyl_model::Project, id: &str) -> bool {
    project.screen("login").unwrap().root.find(id).is_some()
}

#[test]
fn narrow_keeps_an_added_node_the_agent_edited() {
    let before = without_badge(&badge_project());
    let after = badge_project();
    let current = run(
        &after,
        json!([{"op":"node.set","screen":"login","id":"badge","set":{"fill":"#00ff00"}}]),
    );
    assert!(narrow_inverse(&before, &after, &current).is_none());
}

#[test]
fn narrow_keeps_an_added_node_whose_descendant_the_agent_edited() {
    let before = without_badge(&badge_project());
    let after = badge_project();
    let current = run(
        &after,
        json!([{"op":"node.set","screen":"login","id":"dot","set":{"fill":"#00ff00"}}]),
    );
    assert!(narrow_inverse(&before, &after, &current).is_none());
}

#[test]
fn narrow_keeps_an_added_node_the_agent_changed_inside() {
    let before = without_badge(&badge_project());
    let after = badge_project();
    let removed = run(
        &after,
        json!([{"op":"node.rm","screen":"login","id":"dot"}]),
    );
    assert!(narrow_inverse(&before, &after, &removed).is_none());
    let grown = run(
        &after,
        json!([{"op":"node.add","screen":"login","parent":"badge","node":{"id":"extra","type":"rect"}}]),
    );
    assert!(narrow_inverse(&before, &after, &grown).is_none());
}

#[test]
fn narrow_keeps_an_added_node_the_agent_attached_a_note_to() {
    let before = without_badge(&badge_project());
    let after = badge_project();
    let current = add_note(&after, "dot", "agent note");
    assert!(narrow_inverse(&before, &after, &current).is_none());
}

#[test]
fn narrow_removes_an_added_subtree_nobody_touched_beside_other_edits() {
    let before = without_badge(&badge_project());
    let after = badge_project();
    let current = set_title(&after, "Agent title");
    let undone = undo(&before, &after, &current).unwrap();
    assert!(!has_node(&undone, "badge"));
    assert!(!has_node(&undone, "dot"));
    assert_eq!(login_text(&undone, "title").as_deref(), Some("Agent title"));
}

#[test]
fn narrow_redo_of_a_delete_keeps_a_node_the_agent_edited() {
    let present = badge_project();
    let deleted = without_badge(&present);
    let edited = run(
        &present,
        json!([{"op":"node.set","screen":"login","id":"badge","set":{"fill":"#00ff00"}}]),
    );
    assert!(narrow_inverse(&deleted, &present, &edited).is_none());
    let deep = run(
        &present,
        json!([{"op":"node.set","screen":"login","id":"dot","set":{"fill":"#00ff00"}}]),
    );
    assert!(narrow_inverse(&deleted, &present, &deep).is_none());
}

#[test]
fn narrow_redo_of_a_delete_removes_an_untouched_node() {
    let present = badge_project();
    let deleted = without_badge(&present);
    let current = set_title(&present, "Agent title");
    let redone = undo(&deleted, &present, &current).unwrap();
    assert!(!has_node(&redone, "badge"));
    assert_eq!(login_text(&redone, "title").as_deref(), Some("Agent title"));
}

#[test]
fn narrow_keeps_an_added_node_the_agent_moved_to_another_parent() {
    let before = without_badge(&badge_project());
    let after = badge_project();
    let current = run(
        &after,
        json!([{"op":"node.mv","screen":"login","id":"badge","parent":"spacer"}]),
    );
    assert!(narrow_inverse(&before, &after, &current).is_none());
}

#[test]
fn narrow_keeps_an_added_node_the_agent_reordered() {
    let before = without_badge(&badge_project());
    let after = badge_project();
    let current = run(
        &after,
        json!([{"op":"node.mv","screen":"login","id":"badge","parent":"root","index":0}]),
    );
    assert!(narrow_inverse(&before, &after, &current).is_none());
}

#[test]
fn narrow_keeps_an_added_node_when_the_agent_moved_its_neighbour_past_it() {
    let before = without_badge(&badge_project());
    let after = badge_project();
    let neighbour = before
        .screen("login")
        .unwrap()
        .root
        .children
        .last()
        .unwrap()
        .id
        .clone();
    let current = run(
        &after,
        json!([{"op":"node.mv","screen":"login","id":neighbour,"parent":"root"}]),
    );
    assert!(narrow_inverse(&before, &after, &current).is_none());
}

#[test]
fn narrow_removes_an_added_node_when_the_agent_inserted_a_sibling_before_it() {
    let before = without_badge(&badge_project());
    let after = badge_project();
    let current = run(
        &after,
        json!([{"op":"node.add","screen":"login","parent":"root","index":0,"node":{"id":"extra","type":"rect"}}]),
    );
    let undone = undo(&before, &after, &current).unwrap();
    assert!(!has_node(&undone, "badge"));
    assert!(has_node(&undone, "extra"));
}

#[test]
fn narrow_removes_an_added_node_the_agent_moved_away_and_back() {
    let before = without_badge(&badge_project());
    let after = badge_project();
    let current = run(
        &after,
        json!([
            {"op":"node.mv","screen":"login","id":"badge","parent":"spacer"},
            {"op":"node.mv","screen":"login","id":"badge","parent":"root"}
        ]),
    );
    let undone = undo(&before, &after, &current).unwrap();
    assert!(!has_node(&undone, "badge"));
}

#[test]
fn narrow_redo_of_a_delete_keeps_a_node_the_agent_moved_into_its_own_frame() {
    let present = badge_project();
    let deleted = without_badge(&present);
    let current = run(
        &present,
        json!([
            {"op":"node.add","screen":"login","parent":"root","node":{"id":"box","type":"frame"}},
            {"op":"node.mv","screen":"login","id":"badge","parent":"box"}
        ]),
    );
    assert!(narrow_inverse(&deleted, &present, &current).is_none());
}

fn mv_to_front(id: &str) -> Value {
    json!({"op":"node.mv","screen":"login","id":id,"parent":"root","index":0})
}

#[test]
fn narrow_keeps_an_added_node_the_agent_moved_to_the_front_with_its_neighbour() {
    let before = without_badge(&badge_project());
    let after = badge_project();
    let current = run(&after, json!([mv_to_front("badge"), mv_to_front("submit")]));
    assert!(narrow_inverse(&before, &after, &current).is_none());
}

#[test]
fn narrow_keeps_an_added_node_the_agent_moved_to_the_front_alone() {
    let before = without_badge(&badge_project());
    let after = badge_project();
    let current = run(&after, json!([mv_to_front("badge")]));
    assert!(narrow_inverse(&before, &after, &current).is_none());
}

#[test]
fn narrow_redo_of_a_delete_keeps_a_node_the_agent_moved_to_the_front_with_its_neighbour() {
    let present = badge_project();
    let deleted = without_badge(&present);
    let current = run(
        &present,
        json!([mv_to_front("badge"), mv_to_front("submit")]),
    );
    assert!(narrow_inverse(&deleted, &present, &current).is_none());
}

#[test]
fn narrow_keeps_an_added_node_when_the_agent_reordered_two_earlier_siblings() {
    let before = without_badge(&badge_project());
    let after = badge_project();
    let current = run(
        &after,
        json!([{"op":"node.mv","screen":"login","id":"email","parent":"root","index":0}]),
    );
    assert!(narrow_inverse(&before, &after, &current).is_none());
}

#[test]
fn narrow_removes_an_added_node_when_the_agent_inserted_a_sibling_after_it() {
    let before = without_badge(&badge_project());
    let after = badge_project();
    let current = run(
        &after,
        json!([{"op":"node.add","screen":"login","parent":"root","node":{"id":"late","type":"rect"}}]),
    );
    let undone = undo(&before, &after, &current).unwrap();
    assert!(!has_node(&undone, "badge"));
    assert!(has_node(&undone, "late"));
}

#[test]
fn narrow_removes_an_added_node_when_the_agent_deleted_an_earlier_sibling() {
    let before = without_badge(&badge_project());
    let after = badge_project();
    let current = run(
        &after,
        json!([{"op":"node.rm","screen":"login","id":"password"}]),
    );
    let undone = undo(&before, &after, &current).unwrap();
    assert!(!has_node(&undone, "badge"));
    assert!(!has_node(&undone, "password"));
}

#[test]
fn narrow_removes_an_added_node_when_the_agent_reordered_only_later_siblings() {
    let before = without_badge(&badge_project());
    let after = run(
        &badge_project(),
        json!([{"op":"node.mv","screen":"login","id":"badge","parent":"root","index":1}]),
    );
    let current = run(
        &after,
        json!([{"op":"node.mv","screen":"login","id":"submit","parent":"root","index":2}]),
    );
    let undone = undo(&before, &after, &current).unwrap();
    assert!(!has_node(&undone, "badge"));
}

fn set_shell(
    project: &protodactyl_model::Project,
    key: &str,
    value: Value,
) -> protodactyl_model::Project {
    run(
        project,
        json!([{"op":"screen.set","screen":"login","set":{key: value}}]),
    )
}

fn shell_field(project: &protodactyl_model::Project, key: &str) -> Value {
    serde_json::to_value(project.screen("login").unwrap())
        .unwrap()
        .get(key)
        .cloned()
        .unwrap_or(Value::Null)
}

#[test]
fn narrow_restores_a_changed_shell_field_beside_an_agents_change_to_another() {
    let (_dir, before) = load_basic();
    let after = set_shell(&before, "notes", json!("my notes"));
    let current = set_shell(&after, "name", json!("Agent name"));
    let undone = undo(&before, &after, &current).unwrap();
    assert_eq!(shell_field(&undone, "notes"), shell_field(&before, "notes"));
    assert_eq!(shell_field(&undone, "name"), json!("Agent name"));
}

#[test]
fn narrow_refuses_a_shell_field_the_agent_changed_too() {
    let (_dir, before) = load_basic();
    let after = set_shell(&before, "notes", json!("my notes"));
    let current = set_shell(&after, "notes", json!("agent notes"));
    assert!(narrow_inverse(&before, &after, &current).is_none());
}

#[test]
fn narrow_removes_a_shell_field_the_edit_added() {
    let (_dir, before) = load_basic();
    let bare = run(
        &before,
        json!([{"op":"screen.put","screen":{"schema":"protodactyl/1","id":"login","root":{"id":"root","type":"frame"}}}]),
    );
    let after = set_shell(&bare, "notes", json!("mine"));
    let current = set_shell(&after, "name", json!("Agent name"));
    let undone = undo(&bare, &after, &current).unwrap();
    assert_eq!(shell_field(&undone, "notes"), Value::Null);
    assert_eq!(shell_field(&undone, "name"), json!("Agent name"));
}

#[test]
fn narrow_refuses_a_changed_states_list() {
    let (_dir, before) = load_basic();
    let after = run(
        &before,
        json!([{"op":"state.add","screen":"login","state":"busy"}]),
    );
    assert!(narrow_inverse(&before, &after, &after).is_none());
}
