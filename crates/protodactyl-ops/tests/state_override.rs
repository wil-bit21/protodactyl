mod common;

use common::{load_basic, ops};
use protodactyl_model::validate::{DiagCode, Severity, validate};
use protodactyl_model::{ErrorCode, OverrideOp};
use protodactyl_ops::refs::{references_to_component, references_to_node, references_to_token};
use protodactyl_ops::{Op, apply_ops};
use serde_json::json;

fn promo_with_banner() -> serde_json::Value {
    json!({
        "op": "state.override", "screen": "login", "state": "promo",
        "override": {
            "op": "add", "target": "root", "index": 1,
            "node": {"id": "banner", "type": "rect", "fill": "{color.primary}"}
        }
    })
}

#[test]
fn state_override_appends_and_creates_the_state() {
    let (_d, mut p) = load_basic();
    assert!(!p.screens["login"].states.contains_key("promo"));
    apply_ops(&mut p, &ops(json!([promo_with_banner()]))).unwrap();
    let overrides = &p.screens["login"].states["promo"].overrides;
    assert_eq!(overrides.len(), 1);
    assert_eq!(overrides[0].op, OverrideOp::Add);
    assert_eq!(overrides[0].index, Some(1));
    apply_ops(
        &mut p,
        &ops(json!([{
            "op": "state.override", "screen": "login", "state": "promo",
            "override": {"op": "remove", "target": "spacer"}
        }])),
    )
    .unwrap();
    let overrides = &p.screens["login"].states["promo"].overrides;
    assert_eq!(overrides.len(), 2);
    assert_eq!(overrides[1].op, OverrideOp::Remove);
}

#[test]
fn state_override_keeps_the_existing_overrides_and_status_bar() {
    let (_d, mut p) = load_basic();
    apply_ops(
        &mut p,
        &ops(json!([{
            "op": "state.override", "screen": "login", "state": "loading",
            "override": {"op": "remove", "target": "spacer"}
        }])),
    )
    .unwrap();
    let overrides = &p.screens["login"].states["loading"].overrides;
    assert_eq!(overrides.len(), 2);
    assert_eq!(overrides[0].target, "submit");
}

#[test]
fn state_override_with_an_unknown_parent_suggests_the_closest_id() {
    let (_d, mut p) = load_basic();
    let e = apply_ops(
        &mut p,
        &ops(json!([{
            "op": "state.override", "screen": "login", "state": "promo",
            "override": {"op": "add", "target": "rooot", "node": {"id": "x", "type": "rect"}}
        }])),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::InvalidOverride);
    assert!(e.hint.unwrap().contains("\"root\""));
    assert!(!p.screens["login"].states.contains_key("promo"));
}

#[test]
fn state_override_rejects_a_duplicate_id_and_leaves_the_project_alone() {
    let (_d, mut p) = load_basic();
    let before = p.screens["login"].clone();
    let e = apply_ops(
        &mut p,
        &ops(json!([{
            "op": "state.override", "screen": "login", "state": "promo",
            "override": {"op": "add", "target": "root", "node": {"id": "email", "type": "rect"}}
        }])),
    )
    .unwrap_err();
    assert!(
        e.message
            .contains("\"email\" already exists in state promo")
    );
    assert!(e.hint.is_some());
    assert_eq!(p.screens["login"], before);
}

#[test]
fn state_override_rejects_unknown_state_names_that_are_not_ids() {
    let (_d, mut p) = load_basic();
    let e = apply_ops(
        &mut p,
        &ops(json!([{
            "op": "state.override", "screen": "login", "state": "Not An Id",
            "override": {"op": "remove", "target": "spacer"}
        }])),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::InvalidId);
}

fn promo_after(entries: Vec<serde_json::Value>) -> serde_json::Value {
    let (_d, mut p) = load_basic();
    for entry in entries {
        apply_ops(
            &mut p,
            &ops(json!([{
                "op": "state.override", "screen": "login", "state": "promo", "override": entry
            }])),
        )
        .unwrap();
    }
    serde_json::to_value(&p.screens["login"].states["promo"].overrides).unwrap()
}

#[test]
fn repeated_sets_of_one_node_stay_one_entry() {
    let mut moves = vec![json!({"target": "title", "set": {"position": {"x": 0, "y": 4}}})];
    moves.extend((1..=15).map(|x| json!({"target": "title", "set": {"position.x": x}})));
    assert_eq!(
        promo_after(moves),
        json!([{"target": "title", "set": {"position": {"x": 0, "y": 4}, "position.x": 15}}])
    );
    assert_eq!(
        promo_after(vec![
            json!({"target": "title", "set": {"text": "A", "opacity": 0.5}}),
            json!({"target": "submit", "set": {"visible": false}}),
            json!({"target": "title", "set": {"text": "B"}}),
        ]),
        json!([
            {"target": "title", "set": {"text": "B", "opacity": 0.5}},
            {"target": "submit", "set": {"visible": false}}
        ])
    );
}

#[test]
fn a_wider_set_takes_the_place_of_the_keys_below_it() {
    assert_eq!(
        promo_after(vec![
            json!({"target": "title", "set": {"size.w": 100, "size.h": 20, "text": "A"}}),
            json!({"target": "title", "set": {"size": {"w": 50}}}),
        ]),
        json!([{"target": "title", "set": {"size": {"w": 50}, "text": "A"}}])
    );
    assert_eq!(
        promo_after(vec![
            json!({"target": "title", "set": {"size": {"w": 50}}}),
            json!({"target": "title", "set": {"size.w": 100}}),
        ]),
        json!([{"target": "title", "set": {"size": {"w": 50}, "size.w": 100}}])
    );
    assert_eq!(
        promo_after(vec![
            json!({"target": "title", "set": {"size.w": 100}}),
            json!({"target": "title", "set": {"size": null}}),
        ]),
        json!([{"target": "title", "set": {"size": null}}])
    );
}

#[test]
fn a_set_after_a_structural_entry_starts_a_new_entry_and_later_sets_join_it() {
    let added = json!({"op": "add", "target": "root", "node": {"id": "banner", "type": "rect"}});
    assert_eq!(
        promo_after(vec![
            json!({"target": "title", "set": {"text": "A"}}),
            added.clone(),
            json!({"target": "title", "set": {"text": "B"}}),
            json!({"target": "title", "set": {"opacity": 0.5}}),
        ]),
        json!([
            {"target": "title", "set": {"text": "A"}},
            added,
            {"target": "title", "set": {"text": "B", "opacity": 0.5}}
        ])
    );
}

#[test]
fn a_set_joins_the_last_of_several_old_entries_for_its_node() {
    let (_d, mut p) = load_basic();
    apply_ops(
        &mut p,
        &ops(json!([
            {"op": "state.add", "screen": "login", "state": "promo", "overrides": [
                {"target": "title", "set": {"text": "A"}},
                {"target": "title", "set": {"text": "B"}}
            ]},
            {"op": "state.override", "screen": "login", "state": "promo",
             "override": {"target": "title", "set": {"text": "C"}}}
        ])),
    )
    .unwrap();
    assert_eq!(
        serde_json::to_value(&p.screens["login"].states["promo"].overrides).unwrap(),
        json!([
            {"target": "title", "set": {"text": "A"}},
            {"target": "title", "set": {"text": "C"}}
        ])
    );
}

#[test]
fn a_set_that_would_change_meaning_in_the_old_place_is_a_new_entry() {
    let children = json!({"target": "root", "set": {
        "children": [{"id": "title", "type": "text", "text": "Rebuilt"}]
    }});
    let again = json!({"target": "title", "set": {"text": "Mine"}});
    assert_eq!(
        promo_after(vec![
            json!({"target": "title", "set": {"opacity": 0.5}}),
            children.clone(),
            again.clone(),
        ]),
        json!([{"target": "title", "set": {"opacity": 0.5}}, children, again])
    );
}

#[test]
fn a_set_with_no_property_is_still_refused_beside_an_entry_for_its_node() {
    let (_d, mut p) = load_basic();
    let e = apply_ops(
        &mut p,
        &ops(json!([
            {"op": "state.override", "screen": "login", "state": "promo",
             "override": {"target": "title", "set": {"text": "A"}}},
            {"op": "state.override", "screen": "login", "state": "promo",
             "override": {"target": "title", "set": {}}}
        ])),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::InvalidOverride);
}

#[test]
fn hand_written_unknown_op_lists_the_choices() {
    let error = serde_json::from_value::<Op>(json!({
        "op": "state.override", "screen": "login", "state": "promo",
        "override": {"op": "delete", "target": "spacer"}
    }))
    .unwrap_err()
    .to_string();
    for choice in ["set", "add", "remove", "replace"] {
        assert!(error.contains(choice), "{error}");
    }
}

#[test]
fn token_in_an_added_node_blocks_token_rm_and_shows_in_usage() {
    let (_d, mut p) = load_basic();
    apply_ops(&mut p, &ops(json!([promo_with_banner()]))).unwrap();
    let usage = references_to_token(&p, "color.primary");
    assert!(
        usage
            .iter()
            .any(|u| u.contains("states.promo.overrides[0]") && u.contains("banner.fill")),
        "{usage:?}"
    );
    let e = apply_ops(
        &mut p,
        &ops(json!([{"op": "token.rm", "path": "color.primary"}])),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::Referenced);
}

#[test]
fn token_rename_rewrites_inside_added_and_replacing_nodes() {
    let (_d, mut p) = load_basic();
    apply_ops(
        &mut p,
        &ops(json!([
            promo_with_banner(),
            {
                "op": "state.override", "screen": "login", "state": "promo",
                "override": {
                    "op": "replace", "target": "title",
                    "node": {"id": "title-2", "type": "text", "fill": "{color.primary}"}
                }
            },
            {"op": "token.rename", "from": "color.primary", "to": "color.brand"}
        ])),
    )
    .unwrap();
    let overrides = &p.screens["login"].states["promo"].overrides;
    let fills: Vec<String> = overrides
        .iter()
        .map(|o| {
            serde_json::to_value(o.node.as_ref().unwrap().fill.as_ref().unwrap())
                .unwrap()
                .to_string()
        })
        .collect();
    assert_eq!(fills, vec!["\"{color.brand}\"", "\"{color.brand}\""]);
    assert!(references_to_token(&p, "color.primary").is_empty());
}

#[test]
fn component_in_an_added_node_blocks_component_rm() {
    let (_d, mut p) = load_basic();
    apply_ops(
        &mut p,
        &ops(json!([{
            "op": "state.override", "screen": "login", "state": "promo",
            "override": {
                "op": "add", "target": "root",
                "node": {"id": "extra", "type": "instance", "component": "button"}
            }
        }])),
    )
    .unwrap();
    let found = references_to_component(&p, "button");
    assert!(
        found
            .iter()
            .any(|f| f.contains("states.promo.overrides[0]") && f.contains("extra")),
        "{found:?}"
    );
    let e = apply_ops(
        &mut p,
        &ops(json!([{"op": "component.rm", "id": "button"}])),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::Referenced);
}

#[test]
fn node_rm_drops_every_kind_of_override_it_makes_dangling() {
    let (_d, mut p) = load_basic();
    apply_ops(
        &mut p,
        &ops(json!([
            {
                "op": "state.override", "screen": "login", "state": "promo",
                "override": {"op": "add", "target": "spacer", "node": {"id": "inner", "type": "rect"}}
            },
            {
                "op": "state.override", "screen": "login", "state": "promo",
                "override": {"target": "inner", "set": {"fill": "#ff0000"}}
            },
            {
                "op": "state.override", "screen": "login", "state": "promo",
                "override": {"op": "replace", "target": "spacer", "node": {"id": "spacer", "type": "frame"}}
            },
            {
                "op": "state.override", "screen": "login", "state": "promo",
                "override": {"op": "remove", "target": "title"}
            }
        ])),
    )
    .unwrap();
    let refs = references_to_node(&p, "login", "spacer");
    assert!(refs.iter().any(|r| r.contains("states.promo.overrides[0]")));
    assert!(refs.iter().any(|r| r.contains("states.promo.overrides[2]")));
    let e = apply_ops(
        &mut p,
        &ops(json!([{"op": "node.rm", "screen": "login", "id": "spacer"}])),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::Referenced);
    apply_ops(
        &mut p,
        &ops(json!([{"op": "node.rm", "screen": "login", "id": "spacer", "cascade": true}])),
    )
    .unwrap();
    let overrides = &p.screens["login"].states["promo"].overrides;
    assert_eq!(overrides.len(), 1);
    assert_eq!(overrides[0].op, OverrideOp::Remove);
    assert_eq!(overrides[0].target, "title");
    assert!(
        validate(&p).iter().all(|d| d.severity != Severity::Error),
        "{:?}",
        validate(&p)
    );
}

#[test]
fn node_rm_of_a_parent_drops_the_add_that_targeted_it() {
    let (_d, mut p) = load_basic();
    apply_ops(
        &mut p,
        &ops(json!([
            {"op": "node.add", "screen": "login", "parent": "root",
             "node": {"id": "feed", "type": "frame"}},
            {"op": "state.override", "screen": "login", "state": "loading",
             "override": {"op": "add", "target": "feed", "node": {"id": "skeleton", "type": "rect"}}},
            {"op": "node.rm", "screen": "login", "id": "feed", "cascade": true}
        ])),
    )
    .unwrap();
    let overrides = &p.screens["login"].states["loading"].overrides;
    assert_eq!(overrides.len(), 1);
    assert_eq!(overrides[0].target, "submit");
}

#[test]
fn node_rename_updates_the_target_of_every_override_kind() {
    let (_d, mut p) = load_basic();
    apply_ops(
        &mut p,
        &ops(json!([
            {"op": "state.override", "screen": "login", "state": "promo",
             "override": {"op": "add", "target": "spacer", "node": {"id": "inner", "type": "rect"}}},
            {"op": "state.override", "screen": "login", "state": "promo",
             "override": {"op": "remove", "target": "title"}},
            {"op": "state.override", "screen": "login", "state": "promo",
             "override": {"op": "replace", "target": "password", "node": {"id": "password-2", "type": "rect"}}},
            {"op": "node.set", "screen": "login", "id": "spacer", "set": {"id": "filler"}},
            {"op": "node.set", "screen": "login", "id": "title", "set": {"id": "headline"}},
            {"op": "node.set", "screen": "login", "id": "password", "set": {"id": "secret"}}
        ])),
    )
    .unwrap();
    let overrides = &p.screens["login"].states["promo"].overrides;
    assert_eq!(overrides[0].target, "filler");
    assert_eq!(overrides[1].target, "headline");
    assert_eq!(overrides[2].target, "secret");
    assert!(
        validate(&p).iter().all(|d| d.severity != Severity::Error),
        "{:?}",
        validate(&p)
    );
}

#[test]
fn rename_does_not_touch_later_targets_of_a_node_that_reuses_the_old_id() {
    let (_d, mut p) = load_basic();
    apply_ops(
        &mut p,
        &ops(json!([
            {"op": "state.override", "screen": "login", "state": "promo",
             "override": {"op": "replace", "target": "title",
                          "node": {"id": "title", "type": "text", "text": "New"}}},
            {"op": "state.override", "screen": "login", "state": "promo",
             "override": {"target": "title", "set": {"text": "Newer"}}},
            {"op": "node.set", "screen": "login", "id": "title", "set": {"id": "headline"}}
        ])),
    )
    .unwrap();
    let overrides = &p.screens["login"].states["promo"].overrides;
    assert_eq!(overrides[0].target, "headline");
    assert_eq!(overrides[1].target, "title");
    assert!(
        validate(&p).iter().all(|d| d.severity != Severity::Error),
        "{:?}",
        validate(&p)
    );
}

#[test]
fn renaming_an_id_inside_an_override_node_is_refused_with_the_state_to_edit() {
    let (_d, mut p) = load_basic();
    apply_ops(&mut p, &ops(json!([promo_with_banner()]))).unwrap();
    let e = apply_ops(
        &mut p,
        &ops(json!([{"op": "node.set", "screen": "login", "id": "banner", "set": {"id": "hero"}}])),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::NodeNotFound);
    let hint = e.hint.unwrap();
    assert!(hint.contains("added by state \"promo\""), "{hint}");
    assert!(hint.contains("replace-node"), "{hint}");
}

#[test]
fn base_node_add_that_collides_with_a_state_added_id_is_invalid_override() {
    let (_d, mut p) = load_basic();
    apply_ops(&mut p, &ops(json!([promo_with_banner()]))).unwrap();
    apply_ops(
        &mut p,
        &ops(
            json!([{"op": "node.add", "screen": "login", "parent": "root",
                     "node": {"id": "banner", "type": "rect"}}]),
        ),
    )
    .unwrap();
    let found: Vec<_> = validate(&p)
        .into_iter()
        .filter(|d| d.code == DiagCode::InvalidOverride)
        .collect();
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0]
            .message
            .contains("\"banner\" already exists in state promo")
    );
    assert_eq!(found[0].at.as_deref(), Some("states.promo.overrides[0]"));
}
