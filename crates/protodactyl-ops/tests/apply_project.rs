mod common;

use common::{load_basic, ops};
use protodactyl_model::{ErrorCode, TokenType, TokenValue};
use protodactyl_ops::apply_ops;
use protodactyl_ops::refs::{references_to_component, references_to_token};
use serde_json::json;

#[test]
fn token_set_infers_types_and_modes() {
    let (_d, mut p) = load_basic();
    apply_ops(
        &mut p,
        &ops(json!([
            {"op":"token.set","path":"color.accent","value":"#F97316"},
            {"op":"token.set","path":"space.xl","value":32},
            {"op":"token.set","path":"color.accent","value":"#FB923C","mode":"dark"}
        ])),
    )
    .unwrap();
    assert_eq!(p.tokens.get("color.accent").unwrap().kind, TokenType::Color);
    assert_eq!(p.tokens.get("space.xl").unwrap().kind, TokenType::Dimension);
    assert_eq!(
        p.tokens.resolve("color.accent", Some("light")).unwrap(),
        json!("#F97316")
    );
    assert_eq!(
        p.tokens.resolve("color.accent", Some("dark")).unwrap(),
        json!("#FB923C")
    );
}

#[test]
fn token_set_infers_typography_and_alias_types() {
    let (_d, mut p) = load_basic();
    apply_ops(
        &mut p,
        &ops(json!([
            {"op":"token.set","path":"type.huge","value":{"fontFamily":"Inter","fontSize":40,"fontWeight":700,"lineHeight":48}},
            {"op":"token.set","path":"color.brand","value":"{color.primary}"}
        ])),
    )
    .unwrap();
    assert_eq!(
        p.tokens.get("type.huge").unwrap().kind,
        TokenType::Typography
    );
    assert_eq!(p.tokens.get("color.brand").unwrap().kind, TokenType::Color);
}

#[test]
fn token_set_with_mode_creates_missing_token_per_mode() {
    let (_d, mut p) = load_basic();
    apply_ops(
        &mut p,
        &ops(json!([{"op":"token.set","path":"color.fresh","value":"#112233","mode":"dark"}])),
    )
    .unwrap();
    match &p.tokens.get("color.fresh").unwrap().value {
        TokenValue::PerMode(map) => assert_eq!(map.len(), 1),
        other => panic!("{other:?}"),
    }
}

#[test]
fn token_set_requires_type_when_it_cannot_infer() {
    let (_d, mut p) = load_basic();
    let e = apply_ops(
        &mut p,
        &ops(json!([{"op":"token.set","path":"font.sans","value":"Inter"}])),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::InvalidValue);
    assert!(p.tokens.get("font.sans").is_none());
    apply_ops(
        &mut p,
        &ops(json!([{"op":"token.set","path":"font.sans","value":"Inter","type":"fontFamily"}])),
    )
    .unwrap();
    assert_eq!(
        p.tokens.get("font.sans").unwrap().kind,
        TokenType::FontFamily
    );
}

#[test]
fn token_set_rejects_type_value_conflict() {
    let (_d, mut p) = load_basic();
    let e = apply_ops(
        &mut p,
        &ops(json!([{"op":"token.set","path":"color.bad","value":32,"type":"color"}])),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::InvalidValue);
    assert!(p.tokens.get("color.bad").is_none());
}

#[test]
fn removing_unused_token_works() {
    let (_d, mut p) = load_basic();
    apply_ops(
        &mut p,
        &ops(json!([
            {"op":"token.set","path":"space.xl","value":32},
            {"op":"token.rm","path":"space.xl"}
        ])),
    )
    .unwrap();
    assert!(p.tokens.get("space.xl").is_none());
    let e = apply_ops(&mut p, &ops(json!([{"op":"token.rm","path":"space.xl"}]))).unwrap_err();
    assert_eq!(e.code, ErrorCode::TokenNotFound);
}

#[test]
fn removing_used_token_lists_references() {
    let (_d, mut p) = load_basic();
    let e = apply_ops(
        &mut p,
        &ops(json!([{"op":"token.rm","path":"color.surface"}])),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::Referenced);
    assert!(
        e.details.unwrap()["references"]
            .to_string()
            .contains("screens/login.json root.fill")
    );
    assert!(p.tokens.get("color.surface").is_some());
}

#[test]
fn token_references_cover_components_aliases_and_overrides() {
    let (_d, mut p) = load_basic();
    apply_ops(
        &mut p,
        &ops(json!([
            {"op":"token.set","path":"color.brand","value":"{color.primary}"},
            {"op":"state.add","screen":"login","state":"busy","overrides":[{"target":"title","set":{"fill":"{color.primary}"}}]}
        ])),
    )
    .unwrap();
    let found = references_to_token(&p, "color.primary");
    assert!(found.contains(&"components/button.json button.fill".to_string()));
    assert!(found.contains(&"tokens.json color.brand".to_string()));
    assert!(found.contains(&"screens/login.json states.busy.overrides[0]".to_string()));
    assert!(!found.iter().any(|f| f.contains("props")));
}

#[test]
fn removing_used_component_fails() {
    let (_d, mut p) = load_basic();
    let e = apply_ops(&mut p, &ops(json!([{"op":"component.rm","id":"button"}]))).unwrap_err();
    assert_eq!(e.code, ErrorCode::Referenced);
    assert!(!references_to_component(&p, "button").is_empty());
}

#[test]
fn component_add_set_and_remove() {
    let (_d, mut p) = load_basic();
    let component =
        json!({"schema":"protodactyl/1","id":"chip","base":{"id":"chip","type":"frame"}});
    apply_ops(
        &mut p,
        &ops(json!([
            {"op":"component.add","component":component.clone()},
            {"op":"component.set","id":"chip","set":{"base.opacity":0.5}}
        ])),
    )
    .unwrap();
    assert_eq!(p.components["chip"].base.opacity, Some(0.5));
    let dup = apply_ops(
        &mut p,
        &ops(json!([{"op":"component.add","component":component}])),
    )
    .unwrap_err();
    assert_eq!(dup.code, ErrorCode::DuplicateId);
    let rename = apply_ops(
        &mut p,
        &ops(json!([{"op":"component.set","id":"chip","set":{"id":"pill"}}])),
    )
    .unwrap_err();
    assert_eq!(rename.code, ErrorCode::InvalidValue);
    let missing = apply_ops(
        &mut p,
        &ops(json!([{"op":"component.set","id":"nope","set":{}}])),
    )
    .unwrap_err();
    assert_eq!(missing.code, ErrorCode::ComponentNotFound);
    apply_ops(&mut p, &ops(json!([{"op":"component.rm","id":"chip"}]))).unwrap();
    assert!(!p.components.contains_key("chip"));
}

#[test]
fn flow_link_is_idempotent() {
    let (_d, mut p) = load_basic();
    let link =
        json!({"op":"flow.link","from":"login/submit","on":"tap","action":"navigate","to":"home"});
    apply_ops(&mut p, &ops(json!([link.clone(), link]))).unwrap();
    assert_eq!(p.flows.links.len(), 1);
    assert!(p.flows.links[0].transition.is_none());
}

#[test]
fn flow_unlink_and_start() {
    let (_d, mut p) = load_basic();
    apply_ops(
        &mut p,
        &ops(json!([
            {"op":"flow.unlink","from":"login/submit","on":"tap"},
            {"op":"flow.start","screen":"home"}
        ])),
    )
    .unwrap();
    assert!(p.flows.links.is_empty());
    assert_eq!(p.flows.start.as_deref(), Some("home"));
    let e = apply_ops(
        &mut p,
        &ops(json!([{"op":"flow.unlink","from":"login/submit","on":"tap"}])),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::NodeNotFound);
    let e = apply_ops(&mut p, &ops(json!([{"op":"flow.start","screen":"nope"}]))).unwrap_err();
    assert_eq!(e.code, ErrorCode::ScreenNotFound);
}

#[test]
fn device_add_rejects_builtin_ids() {
    let (_d, mut p) = load_basic();
    let e = apply_ops(
        &mut p,
        &ops(json!([{"op":"device.add","device":{"id":"pixel-8","width":1,"height":1,"density":1,"platform":"android"}}])),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::DuplicateId);
}

#[test]
fn device_add_registers_and_rejects_project_duplicates() {
    let (_d, mut p) = load_basic();
    let device = json!({"op":"device.add","device":{"id":"kiosk","width":800,"height":1280,"density":1,"platform":"web"}});
    apply_ops(&mut p, &ops(json!([device.clone()]))).unwrap();
    assert!(p.manifest.device("kiosk").is_some());
    let e = apply_ops(&mut p, &ops(json!([device]))).unwrap_err();
    assert_eq!(e.code, ErrorCode::DuplicateId);
}

#[test]
fn screen_add_differing_only_in_case_is_duplicate() {
    let (d, _) = load_basic();
    let home = d.path().join("design/screens/home.json");
    std::fs::rename(&home, d.path().join("design/screens/About.json")).unwrap();
    let mut project = protodactyl_model::Project::load(d.path()).unwrap();
    let err = apply_ops(
        &mut project,
        &ops(json!([{"op":"screen.add","id":"about"}])),
    )
    .unwrap_err();
    assert_eq!(err.code, ErrorCode::DuplicateId);
    let err = apply_ops(
        &mut project,
        &ops(json!([{"op":"screen.rename","id":"login","to":"about"}])),
    )
    .unwrap_err();
    assert_eq!(err.code, ErrorCode::DuplicateId);
    apply_ops(
        &mut project,
        &ops(json!([{"op":"screen.rename","id":"About","to":"about"}])),
    )
    .unwrap();
    assert!(project.screens.contains_key("about"));
    assert!(!project.screens.contains_key("About"));
}

#[test]
fn component_add_differing_only_in_case_is_duplicate() {
    let (d, _) = load_basic();
    std::fs::rename(
        d.path().join("design/components/button.json"),
        d.path().join("design/components/Button.json"),
    )
    .unwrap();
    let mut project = protodactyl_model::Project::load(d.path()).unwrap();
    let component = project.components["Button"].clone();
    let err = apply_ops(
        &mut project,
        &[protodactyl_ops::Op::ComponentAdd { component }],
    )
    .unwrap_err();
    assert_eq!(err.code, ErrorCode::DuplicateId);
}

#[test]
fn state_rm_reports_and_cascades_flow_references() {
    let (_d, mut p) = load_basic();
    apply_ops(
        &mut p,
        &ops(json!([
            {"op":"flow.link","from":"home/greeting","on":"tap","action":"navigate","to":"login@loading"},
            {"op":"flow.link","from":"login/submit","on":"long-press","action":"set-state","state":"loading"}
        ])),
    )
    .unwrap();
    p.flows.start = Some("login@loading".into());
    let err = apply_ops(
        &mut p,
        &ops(json!([{"op":"state.rm","screen":"login","state":"loading"}])),
    )
    .unwrap_err();
    assert_eq!(err.code, ErrorCode::Referenced);
    let refs: Vec<String> =
        serde_json::from_value(err.details.unwrap()["references"].clone()).unwrap();
    assert_eq!(
        refs,
        vec![
            "flows.json links[1].to".to_string(),
            "flows.json links[2].state".to_string(),
            "flows.json start".to_string(),
        ]
    );
    assert!(p.screens["login"].states.contains_key("loading"));
    apply_ops(
        &mut p,
        &ops(json!([{"op":"state.rm","screen":"login","state":"loading","cascade":true}])),
    )
    .unwrap();
    assert!(!p.screens["login"].states.contains_key("loading"));
    assert_eq!(p.flows.links.len(), 1);
    assert_eq!(p.flows.start, None);
}

#[test]
fn component_references_use_the_component_field_location() {
    let (_d, p) = load_basic();
    assert!(
        references_to_component(&p, "button")
            .contains(&"screens/login.json submit.component".to_string())
    );
}

#[test]
fn flow_start_accepts_an_existing_state_reference() {
    let (_d, mut p) = load_basic();
    apply_ops(
        &mut p,
        &ops(json!([{"op":"flow.start","screen":"login@loading"}])),
    )
    .unwrap();
    assert_eq!(p.flows.start.as_deref(), Some("login@loading"));
    let e = apply_ops(
        &mut p,
        &ops(json!([{"op":"flow.start","screen":"login@ghost"}])),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::StateNotFound);
}

#[test]
fn manifest_set_adds_capture_urls() {
    let (_d, mut p) = load_basic();
    apply_ops(
        &mut p,
        &ops(json!([
            {"op":"manifest.set","set":{
                "capture.web.login":"examples/web/index.html",
                "capture.web.login@error":"http://localhost:5173/login?mock=error",
                "capture.rn.devServer":"http://localhost:8081",
                "capture.rn.routes.login":"/login"
            }}
        ])),
    )
    .unwrap();
    assert_eq!(p.manifest.capture.web["login"], "examples/web/index.html");
    assert_eq!(
        p.manifest.capture.web["login@error"],
        "http://localhost:5173/login?mock=error"
    );
    assert_eq!(
        p.manifest.capture.rn.dev_server.as_deref(),
        Some("http://localhost:8081")
    );
    assert_eq!(p.manifest.capture.rn.routes["login"], "/login");
}

#[test]
fn manifest_set_rejects_schema_key() {
    let (_d, mut p) = load_basic();
    let e = apply_ops(
        &mut p,
        &ops(json!([{"op":"manifest.set","set":{"schema":"protodactyl/2"}}])),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::InvalidValue);
    assert_eq!(p.manifest.schema, "protodactyl/1");
}

#[test]
fn manifest_set_rejects_unknown_property() {
    let (_d, mut p) = load_basic();
    let e = apply_ops(
        &mut p,
        &ops(json!([{"op":"manifest.set","set":{"captur.web.x":"y"}}])),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::InvalidProperty);
}

fn with_card_and_elevation() -> (tempfile::TempDir, protodactyl_model::Project) {
    let (dir, mut p) = load_basic();
    apply_ops(
        &mut p,
        &ops(json!([
            {"op":"token.set","path":"elevation.md","type":"shadow","mode":"light","value":[
                {"color":"{color.primary}","offsetX":0,"offsetY":2,"blur":8,"spread":0}
            ]},
            {"op":"token.set","path":"elevation.md","mode":"dark","value":[
                {"color":"#00000066","offsetX":0,"offsetY":2,"blur":10,"spread":0}
            ]},
            {"op":"node.add","screen":"home","parent":"root","node":{
                "id":"card","type":"frame","size":{"w":10,"h":10},"effects":["{elevation.md}"]
            }}
        ])),
    )
    .unwrap();
    (dir, p)
}

#[test]
fn shadow_token_set_infers_the_type_from_the_value() {
    let (_d, mut p) = load_basic();
    apply_ops(
        &mut p,
        &ops(json!([
            {"op":"token.set","path":"elevation.sm","value":[
                {"color":"#0000001A","offsetX":0,"offsetY":1,"blur":2,"spread":0}
            ]}
        ])),
    )
    .unwrap();
    assert_eq!(
        p.tokens.get("elevation.sm").unwrap().kind,
        TokenType::Shadow
    );
}

#[test]
fn shadow_token_set_rejects_string_lengths_with_the_shape_hint() {
    let (_d, mut p) = load_basic();
    let e = apply_ops(
        &mut p,
        &ops(json!([
            {"op":"token.set","path":"elevation.sm","type":"shadow","value":{
                "color":"#0000001A","offsetX":"0px","offsetY":1,"blur":2,"spread":0
            }}
        ])),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::InvalidValue);
    assert!(e.hint.unwrap().contains("numbers"));
    assert!(p.tokens.get("elevation.sm").is_none());
}

#[test]
fn token_usage_lists_effects_entries_and_shadow_colors() {
    let (_d, p) = with_card_and_elevation();
    let shadow = references_to_token(&p, "elevation.md");
    assert!(
        shadow
            .iter()
            .any(|r| r == "screens/home.json card.effects[0]"),
        "{shadow:?}"
    );
    let color = references_to_token(&p, "color.primary");
    assert!(
        color.iter().any(|r| r == "tokens.json elevation.md"),
        "{color:?}"
    );
}

#[test]
fn token_rename_follows_effects_entries() {
    let (_d, mut p) = with_card_and_elevation();
    apply_ops(
        &mut p,
        &ops(json!([{"op":"token.rename","from":"elevation.md","to":"elevation.card"}])),
    )
    .unwrap();
    let card = p.screens["home"].root.find("card").unwrap();
    assert_eq!(
        serde_json::to_value(&card.effects).unwrap(),
        json!(["{elevation.card}"])
    );
    assert!(references_to_token(&p, "elevation.md").is_empty());
}

#[test]
fn token_rename_follows_a_shadow_color_reference() {
    let (_d, mut p) = with_card_and_elevation();
    apply_ops(
        &mut p,
        &ops(json!([{"op":"token.rename","from":"color.primary","to":"color.brand"}])),
    )
    .unwrap();
    let value = p.tokens.resolve("elevation.md", Some("light")).unwrap();
    assert_eq!(value[0]["color"], json!("{color.brand}"));
}

#[test]
fn referenced_shadow_tokens_and_their_colors_cannot_be_deleted() {
    let (_d, mut p) = with_card_and_elevation();
    let e = apply_ops(
        &mut p,
        &ops(json!([{"op":"token.rm","path":"elevation.md"}])),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::Referenced);
    assert!(
        e.details.unwrap()["references"]
            .to_string()
            .contains("card.effects[0]")
    );
    let e = apply_ops(
        &mut p,
        &ops(json!([{"op":"token.rm","path":"color.primary"}])),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::Referenced);
    assert!(
        e.details.unwrap()["references"]
            .to_string()
            .contains("tokens.json elevation.md")
    );
}

#[test]
fn effects_override_sets_may_name_shadow_tokens_and_are_followed_on_rename() {
    let (_d, mut p) = with_card_and_elevation();
    apply_ops(
        &mut p,
        &ops(json!([
            {"op":"state.add","screen":"home","state":"lifted","overrides":[
                {"target":"card","set":{"effects":["{elevation.md}"]}}
            ]}
        ])),
    )
    .unwrap();
    let before = references_to_token(&p, "elevation.md");
    assert!(
        before
            .iter()
            .any(|r| r == "screens/home.json states.lifted.overrides[0]"),
        "{before:?}"
    );
    apply_ops(
        &mut p,
        &ops(json!([{"op":"token.rename","from":"elevation.md","to":"elevation.card"}])),
    )
    .unwrap();
    let after = references_to_token(&p, "elevation.card");
    assert_eq!(after.len(), before.len());
}
