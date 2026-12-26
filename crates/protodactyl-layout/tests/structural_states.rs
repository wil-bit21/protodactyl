use std::path::Path;

use protodactyl_layout::layout_screen;
use protodactyl_model::{Project, ScreenRef, State, resolve_screen};
use protodactyl_text::FontSet;
use serde_json::json;

fn basic_with_state(name: &str, overrides: serde_json::Value) -> Project {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/basic");
    let mut project = Project::load(&root).unwrap();
    let state: State = serde_json::from_value(json!({ "overrides": overrides })).unwrap();
    project
        .screens
        .get_mut("login")
        .unwrap()
        .states
        .insert(name.to_string(), state);
    project
}

fn boxes(project: &Project, reference: &str) -> protodactyl_layout::LayoutTree {
    let screen =
        resolve_screen(project, &ScreenRef::parse(reference).unwrap(), None, None).unwrap();
    layout_screen(&screen, &mut FontSet::new()).unwrap()
}

#[test]
fn state_remove_node_frees_space() {
    let project = basic_with_state("slim", json!([{"op": "remove", "target": "email"}]));
    let base = boxes(&project, "login");
    let slim = boxes(&project, "login@slim");
    assert!(slim.find("email").is_none());
    let email_y = base.find("email").unwrap().y;
    assert_eq!(slim.find("password").unwrap().y, email_y);
    assert!(base.find("password").unwrap().y > email_y);
}

#[test]
fn state_added_node_gets_a_box_between_its_neighbours() {
    let project = basic_with_state(
        "promo",
        json!([{
            "op": "add",
            "target": "root",
            "index": 1,
            "node": {"id": "banner", "type": "rect", "size": {"w": "fill", "h": 40}}
        }]),
    );
    let base = boxes(&project, "login");
    let promo = boxes(&project, "login@promo");
    let banner = promo.find("banner").unwrap();
    assert_eq!((banner.h, banner.w), (40.0, 364.0));
    let title = promo.find("title").unwrap();
    assert!(banner.y > title.y);
    assert!(promo.find("email").unwrap().y > banner.y);
    assert!(base.find("banner").is_none());
}
