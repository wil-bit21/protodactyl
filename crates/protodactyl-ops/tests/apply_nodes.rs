mod common;

use common::{load_basic, ops};
use protodactyl_model::ErrorCode;
use protodactyl_ops::apply_ops;
use serde_json::json;

#[test]
fn add_set_move_and_remove_nodes() {
    let (_d, mut p) = load_basic();
    apply_ops(
        &mut p,
        &ops(json!([
            {"op":"node.add","screen":"login","parent":"root","index":0,"node":{"id":"logo","type":"icon","src":"icons/logo.svg"}},
            {"op":"node.set","screen":"login","id":"title","set":{"text":"Hello"}},
            {"op":"node.mv","screen":"login","id":"logo","parent":"root","index":2}
        ])),
    )
    .unwrap();
    let root = &p.screens["login"].root;
    assert_eq!(root.children[2].id.as_str(), "logo");
    assert_eq!(root.find("title").unwrap().text.as_deref(), Some("Hello"));
}

#[test]
fn failing_op_reports_its_index() {
    let (_d, mut p) = load_basic();
    let e = apply_ops(
        &mut p,
        &ops(json!([
            {"op":"node.set","screen":"login","id":"title","set":{"text":"ok"}},
            {"op":"node.add","screen":"login","parent":"root","node":{"id":"title","type":"text"}}
        ])),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::DuplicateId);
    assert_eq!(e.details.unwrap()["opIndex"], 1);
}

#[test]
fn removing_a_referenced_node_needs_cascade() {
    let (_d, mut p) = load_basic();
    let e = apply_ops(
        &mut p,
        &ops(json!([{"op":"node.rm","screen":"login","id":"submit","cascade":false}])),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::Referenced);
    let details = e.details.unwrap();
    assert_eq!(details["opIndex"], 0);
    let refs = details["references"].to_string();
    assert!(refs.contains("flows.json links[0].from"));
    assert!(refs.contains("screens/login.json states.loading.overrides[0]"));
    assert!(refs.contains("screens/login.json annotations[0]"));
    assert!(p.screens["login"].root.find("submit").is_some());
    let (_d, mut p) = load_basic();
    apply_ops(
        &mut p,
        &ops(json!([{"op":"node.rm","screen":"login","id":"submit","cascade":true}])),
    )
    .unwrap();
    assert!(p.flows.links.is_empty());
    assert!(p.screens["login"].annotations.is_empty());
    assert!(p.screens["login"].states["loading"].overrides.is_empty());
    assert!(p.screens["login"].root.find("submit").is_none());
}

#[test]
fn renaming_a_node_updates_references() {
    let (_d, mut p) = load_basic();
    apply_ops(
        &mut p,
        &ops(json!([{"op":"node.set","screen":"login","id":"submit","set":{"id":"sign-in"}}])),
    )
    .unwrap();
    assert_eq!(p.flows.links[0].from.to_string(), "login/sign-in");
    assert!(
        p.screens["login"].states["loading"]
            .overrides
            .iter()
            .all(|o| o.target == "sign-in")
    );
    assert_eq!(p.screens["login"].annotations[0].target, "sign-in");
    assert!(p.screens["login"].root.find("sign-in").is_some());
}

#[test]
fn renaming_to_a_taken_id_fails_without_changes() {
    let (_d, mut p) = load_basic();
    let before = p.screens["login"].clone();
    let e = apply_ops(
        &mut p,
        &ops(json!([{"op":"node.set","screen":"login","id":"submit","set":{"id":"title","text":"x"}}])),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::DuplicateId);
    assert_eq!(p.screens["login"], before);
}

#[test]
fn duplicate_assigns_fresh_ids() {
    let (_d, mut p) = load_basic();
    let e = apply_ops(
        &mut p,
        &ops(json!([{"op":"node.dup","screen":"login","id":"root","newId":"root-copy"}])),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::InvalidValue);
    apply_ops(
        &mut p,
        &ops(json!([
            {"op":"node.add","screen":"home","parent":"greeting","node":{"id":"inner","type":"text"}},
            {"op":"node.dup","screen":"home","id":"greeting","newId":"greeting-two"},
            {"op":"node.dup","screen":"home","id":"greeting","newId":"greeting-three"}
        ])),
    )
    .unwrap();
    let root = &p.screens["home"].root;
    assert!(root.find("greeting-two").is_some());
    assert_eq!(root.children[1].id.as_str(), "greeting-three");
    assert_eq!(root.children[1].children[0].id.as_str(), "inner-3");
    assert_eq!(root.children[2].children[0].id.as_str(), "inner-2");
}

#[test]
fn moving_into_itself_is_rejected() {
    let (_d, mut p) = load_basic();
    apply_ops(
        &mut p,
        &ops(json!([{"op":"node.add","screen":"home","parent":"greeting","node":{"id":"inner","type":"text"}}])),
    )
    .unwrap();
    for (id, parent) in [
        ("greeting", "greeting"),
        ("greeting", "inner"),
        ("root", "greeting"),
    ] {
        let e = apply_ops(
            &mut p,
            &ops(json!([{"op":"node.mv","screen":"home","id":id,"parent":parent}])),
        )
        .unwrap_err();
        assert_eq!(e.code, ErrorCode::InvalidValue);
    }
    let e = apply_ops(
        &mut p,
        &ops(json!([{"op":"node.mv","screen":"home","id":"greeting","parent":"nope"}])),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::NodeNotFound);
}

#[test]
fn screens_add_from_and_rename() {
    let (_d, mut p) = load_basic();
    apply_ops(
        &mut p,
        &ops(json!([
            {"op":"screen.add","id":"signup","from":"login"},
            {"op":"screen.rename","id":"home","to":"dashboard"}
        ])),
    )
    .unwrap();
    assert!(p.screens["signup"].states.is_empty());
    assert!(p.screens["signup"].annotations.is_empty());
    assert_eq!(p.screens["signup"].id.as_str(), "signup");
    assert_eq!(p.flows.links[0].to.as_deref(), Some("dashboard"));
    assert_eq!(p.screens["dashboard"].id.as_str(), "dashboard");
    assert!(!p.screens.contains_key("home"));
    let files = p.files();
    assert!(!files.contains_key("screens/home.json"));
    let written: serde_json::Value =
        serde_json::from_slice(&files["screens/dashboard.json"]).unwrap();
    assert_eq!(written["id"], "dashboard");
}

#[test]
fn screen_add_from_inherits_name_mode_notes_and_device() {
    let (_d, mut p) = load_basic();
    apply_ops(
        &mut p,
        &ops(json!([{"op":"screen.add","id":"copy","from":"login"}])),
    )
    .unwrap();
    let (src, copy) = (&p.screens["login"], &p.screens["copy"]);
    assert_eq!(
        (&copy.name, &copy.mode, &copy.notes, &copy.device),
        (&src.name, &src.mode, &src.notes, &src.device)
    );
    assert!(copy.name.is_some() && copy.mode.is_some() && copy.notes.is_some());
}

#[test]
fn descendant_references_block_and_cascade_parent_removal() {
    let (_d, mut p) = load_basic();
    apply_ops(
        &mut p,
        &ops(json!([
            {"op":"node.add","screen":"home","parent":"root","node":{"id":"card","type":"frame","children":[{"id":"badge","type":"text"}]}},
            {"op":"annotation.add","screen":"home","target":"badge","text":"note"},
            {"op":"state.add","screen":"home","state":"busy","overrides":[{"target":"badge","set":{"text":"x"}}]}
        ])),
    )
    .unwrap();
    let e = apply_ops(
        &mut p,
        &ops(json!([{"op":"node.rm","screen":"home","id":"card","cascade":false}])),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::Referenced);
    let refs = e.details.unwrap()["references"].to_string();
    assert!(refs.contains("screens/home.json annotations[0]"));
    assert!(refs.contains("screens/home.json states.busy.overrides[0]"));
    assert!(p.screens["home"].root.find("badge").is_some());
    apply_ops(
        &mut p,
        &ops(json!([{"op":"node.rm","screen":"home","id":"card","cascade":true}])),
    )
    .unwrap();
    let home = &p.screens["home"];
    assert!(home.root.find("card").is_none());
    assert!(home.annotations.is_empty());
    assert!(home.states["busy"].overrides.is_empty());
}

#[test]
fn deep_duplicate_skips_taken_ids() {
    let (_d, mut p) = load_basic();
    apply_ops(
        &mut p,
        &ops(json!([
            {"op":"node.add","screen":"home","parent":"root","node":{"id":"x","type":"frame","children":[{"id":"y","type":"frame","children":[{"id":"z","type":"text"}]}]}},
            {"op":"node.add","screen":"home","parent":"root","node":{"id":"y-2","type":"text"}},
            {"op":"node.add","screen":"home","parent":"root","node":{"id":"z-2","type":"text"}},
            {"op":"node.dup","screen":"home","id":"x","newId":"x-copy"}
        ])),
    )
    .unwrap();
    let root = &p.screens["home"].root;
    let ids: Vec<&str> = root.walk().map(|n| n.id.as_str()).collect();
    let unique: std::collections::HashSet<&str> = ids.iter().copied().collect();
    assert_eq!(ids.len(), unique.len());
    let copy = root.find("x-copy").unwrap();
    assert_eq!(copy.children[0].id.as_str(), "y-3");
    assert_eq!(copy.children[0].children[0].id.as_str(), "z-3");
}

#[test]
fn renaming_a_screen_updates_start_and_from() {
    let (_d, mut p) = load_basic();
    apply_ops(
        &mut p,
        &ops(json!([{"op":"screen.rename","id":"login","to":"welcome"}])),
    )
    .unwrap();
    assert_eq!(p.flows.start.as_deref(), Some("welcome"));
    assert_eq!(p.flows.links[0].from.to_string(), "welcome/submit");
}

#[test]
fn new_screen_gets_defaults() {
    let (_d, mut p) = load_basic();
    apply_ops(
        &mut p,
        &ops(json!([{"op":"screen.add","id":"blank","name":"Blank"}])),
    )
    .unwrap();
    let screen = &p.screens["blank"];
    assert_eq!(screen.device.as_deref(), Some("pixel-8"));
    assert_eq!(screen.name.as_deref(), Some("Blank"));
    assert_eq!(screen.root.id.as_str(), "root");
    assert!(screen.root.children.is_empty());
    let e = apply_ops(&mut p, &ops(json!([{"op":"screen.add","id":"blank"}]))).unwrap_err();
    assert_eq!(e.code, ErrorCode::DuplicateId);
    let e = apply_ops(
        &mut p,
        &ops(json!([{"op":"screen.add","id":"other","from":"missing"}])),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::ScreenNotFound);
}

#[test]
fn removing_a_referenced_screen_needs_cascade() {
    let (_d, mut p) = load_basic();
    let e = apply_ops(
        &mut p,
        &ops(json!([{"op":"screen.rm","id":"home","cascade":false}])),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::Referenced);
    assert!(
        e.details.unwrap()["references"]
            .to_string()
            .contains("flows.json links[0].to")
    );
    apply_ops(
        &mut p,
        &ops(json!([{"op":"screen.rm","id":"login","cascade":true}])),
    )
    .unwrap();
    assert!(p.flows.links.is_empty());
    assert!(p.flows.start.is_none());
    assert!(!p.screens.contains_key("login"));
}

#[test]
fn state_and_annotation_ops() {
    let (_d, mut p) = load_basic();
    apply_ops(
        &mut p,
        &ops(json!([
            {"op":"state.add","screen":"login","state":"empty"},
            {"op":"state.set","screen":"login","state":"empty","overrides":[{"target":"title","set":{"text":"Hi"}}]},
            {"op":"annotation.add","screen":"login","target":"title","text":"Heading"},
            {"op":"state.rm","screen":"login","state":"error"}
        ])),
    )
    .unwrap();
    let login = &p.screens["login"];
    assert_eq!(login.states["empty"].overrides.len(), 1);
    assert!(!login.states.contains_key("error"));
    assert_eq!(login.annotations.len(), 2);

    let e = apply_ops(
        &mut p,
        &ops(json!([{"op":"state.add","screen":"login","state":"bad","overrides":[{"target":"ghost","set":{}}]}])),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::NodeNotFound);
    let e = apply_ops(
        &mut p,
        &ops(json!([{"op":"state.rm","screen":"login","state":"ghost"}])),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::StateNotFound);

    apply_ops(
        &mut p,
        &ops(json!([{"op":"annotation.rm","screen":"login","target":"submit"}])),
    )
    .unwrap();
    let e = apply_ops(
        &mut p,
        &ops(json!([{"op":"annotation.rm","screen":"login","target":"submit"}])),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::NodeNotFound);
}

#[test]
fn unset_removes_a_property() {
    let (_d, mut p) = load_basic();
    apply_ops(
        &mut p,
        &ops(json!([{"op":"node.unset","screen":"login","id":"title","keys":["role"]}])),
    )
    .unwrap();
    assert!(
        p.screens["login"]
            .root
            .find("title")
            .unwrap()
            .role
            .is_none()
    );
    let e = apply_ops(
        &mut p,
        &ops(json!([{"op":"node.unset","screen":"login","id":"title","keys":["type"]}])),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::InvalidValue);
}

#[test]
fn screen_set_changes_mode_and_notes() {
    let (_d, mut p) = load_basic();
    apply_ops(
        &mut p,
        &ops(json!([{"op":"screen.set","screen":"home","set":{"mode":"dark","notes":"Landing"}}])),
    )
    .unwrap();
    let home = &p.screens["home"];
    assert_eq!(home.mode.as_deref(), Some("dark"));
    assert_eq!(home.notes.as_deref(), Some("Landing"));
}

#[test]
fn screen_set_rejects_structural_keys_without_changes() {
    let cases = [
        ("id", "screen rename"),
        ("root.fill", "node set"),
        ("states.error", "state"),
        ("annotations", "annotation"),
        ("schema", "screen rename"),
    ];
    for (key, command) in cases {
        let (_d, mut p) = load_basic();
        let before = p.screens["home"].clone();
        let e = apply_ops(
            &mut p,
            &ops(json!([{"op":"screen.set","screen":"home","set":{"notes":"x", key:"y"}}])),
        )
        .unwrap_err();
        assert_eq!(e.code, ErrorCode::InvalidValue, "{key}");
        assert!(e.hint.unwrap().contains(command), "{key}");
        assert_eq!(p.screens["home"], before, "{key}");
    }
}

#[test]
fn screen_set_typo_suggests_field() {
    let (_d, mut p) = load_basic();
    let e = apply_ops(
        &mut p,
        &ops(json!([{"op":"screen.set","screen":"home","set":{"nots":"x"}}])),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::InvalidProperty);
    assert!(e.hint.unwrap().contains("notes"));
}

#[test]
fn referenced_hint_names_both_cascade_forms() {
    let (_d, mut p) = load_basic();
    let e = apply_ops(
        &mut p,
        &ops(json!([{"op":"node.rm","screen":"login","id":"submit"}])),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::Referenced);
    let hint = e.hint.unwrap();
    assert!(hint.contains("--cascade"));
    assert!(hint.contains("\"cascade\": true"));
}

#[test]
fn missing_node_hint_suggests_the_closest_id() {
    let (_d, mut p) = load_basic();
    let e = apply_ops(
        &mut p,
        &ops(json!([{"op":"node.set","screen":"home","id":"greetin","set":{"text":"x"}}])),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::NodeNotFound);
    assert!(e.hint.unwrap().contains("\"greeting\""));
}

#[test]
fn unset_rejects_unknown_fields_but_not_absent_valid_ones() {
    let (_d, mut p) = load_basic();
    let e = apply_ops(
        &mut p,
        &ops(json!([{"op":"node.unset","screen":"home","id":"greeting","keys":["fil"]}])),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::InvalidProperty);
    assert!(e.hint.unwrap().contains("\"fill\""));
    apply_ops(
        &mut p,
        &ops(json!([{"op":"node.unset","screen":"home","id":"greeting","keys":["opacity"]}])),
    )
    .unwrap();
}

#[test]
fn screen_add_with_root_tree_uses_that_tree() {
    let (_d, mut p) = load_basic();
    apply_ops(
        &mut p,
        &ops(json!([{
            "op": "screen.add", "id": "imported",
            "root": {"id": "page", "type": "frame", "children": [
                {"id": "heading", "type": "text", "text": "Hello"}
            ]}
        }])),
    )
    .unwrap();
    let screen = &p.screens["imported"];
    assert_eq!(screen.root.id.as_str(), "page");
    assert_eq!(screen.root.children[0].id.as_str(), "heading");
    assert_eq!(screen.device.as_deref(), Some("pixel-8"));
}

#[test]
fn screen_add_root_with_from_is_rejected() {
    let (_d, mut p) = load_basic();
    let e = apply_ops(
        &mut p,
        &ops(json!([{
            "op": "screen.add", "id": "both", "from": "login",
            "root": {"id": "page", "type": "frame"}
        }])),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::InvalidValue);
    assert!(!p.screens.contains_key("both"));
}

#[test]
fn screen_add_root_with_invalid_ids_is_rejected() {
    let bad: Result<Vec<protodactyl_ops::Op>, _> = serde_json::from_value(json!([{
        "op": "screen.add", "id": "bad",
        "root": {"id": "Not Kebab", "type": "frame"}
    }]));
    assert!(bad.is_err());
    let (_d, mut p) = load_basic();
    let e = apply_ops(
        &mut p,
        &ops(json!([{
            "op": "screen.add", "id": "dupes",
            "root": {"id": "page", "type": "frame", "children": [
                {"id": "same", "type": "text", "text": "a"},
                {"id": "same", "type": "text", "text": "b"}
            ]}
        }])),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::DuplicateId);
    assert!(!p.screens.contains_key("dupes"));
}

#[test]
fn instance_cannot_be_a_parent() {
    let (_d, mut p) = load_basic();
    let err = apply_ops(
        &mut p,
        &ops(json!([{"op":"node.add","screen":"login","parent":"submit","node":{"id":"inner","type":"rect"}}])),
    )
    .unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidValue);
    assert_eq!(
        err.hint.as_deref(),
        Some("edit the component, or detach the instance")
    );
    let err = apply_ops(
        &mut p,
        &ops(json!([{"op":"node.mv","screen":"login","id":"title","parent":"submit"}])),
    )
    .unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidValue);
    assert_eq!(
        err.hint.as_deref(),
        Some("edit the component, or detach the instance")
    );
}
