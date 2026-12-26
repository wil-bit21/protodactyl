mod common;

use std::collections::BTreeMap;

use protodactyl_model::{
    Color, Component, ErrorCode, ImageFit, Node, NodeKind, PlaceholderStyle, Project,
    ResolvedEffect, ResolvedNode, ResolvedPaint, ScreenRef, SizeSpec, TextDecoration,
    resolve_component, resolve_screen,
};
use serde_json::json;

macro_rules! btreemap {
    ($($k:expr => $v:expr),* $(,)?) => {{
        let mut m = BTreeMap::new();
        $(m.insert($k.to_string(), $v);)*
        m
    }};
}

fn load_basic() -> Project {
    let dir = common::copy_fixture("basic");
    Project::load(dir.path()).unwrap()
}

fn find<'a>(node: &'a ResolvedNode, id: &str) -> &'a ResolvedNode {
    if node.id == id {
        return node;
    }
    node.children
        .iter()
        .find_map(|c| find_opt(c, id))
        .unwrap_or_else(|| panic!("node {id} not found"))
}

fn find_opt<'a>(node: &'a ResolvedNode, id: &str) -> Option<&'a ResolvedNode> {
    if node.id == id {
        return Some(node);
    }
    node.children.iter().find_map(|c| find_opt(c, id))
}

fn parent_of<'a>(node: &'a ResolvedNode, id: &str) -> &'a ResolvedNode {
    if node.children.iter().any(|c| c.id == id) {
        return node;
    }
    node.children
        .iter()
        .find_map(|c| {
            if find_opt(c, id).is_some() {
                Some(parent_of(c, id))
            } else {
                None
            }
        })
        .unwrap_or_else(|| panic!("parent of {id} not found"))
}

fn add_instance_to_home(project: &mut Project, instance: serde_json::Value) {
    let node: Node = serde_json::from_value(instance).unwrap();
    project
        .screens
        .get_mut("home")
        .unwrap()
        .root
        .children
        .push(node);
}

fn with_self_referencing_component(mut project: Project) -> Project {
    let component: Component = serde_json::from_value(json!({
        "schema": "protodactyl/1",
        "id": "loop",
        "base": {
            "id": "loop",
            "type": "frame",
            "children": [{ "id": "again", "type": "instance", "component": "loop" }]
        }
    }))
    .unwrap();
    project.components.insert("loop".to_string(), component);
    add_instance_to_home(
        &mut project,
        json!({ "id": "spin", "type": "instance", "component": "loop" }),
    );
    project
}

fn with_leading_slot_instance(mut project: Project) -> Project {
    let button = project.components.get_mut("button").unwrap();
    let leading: Node = serde_json::from_value(json!({
        "id": "leading", "type": "frame"
    }))
    .unwrap();
    button.base.children.insert(0, leading);
    button.slots = vec!["leading".to_string()];
    add_instance_to_home(
        &mut project,
        json!({
            "id": "cta",
            "type": "instance",
            "component": "button",
            "children": [{ "id": "star", "type": "icon", "src": "assets/icons/star.svg" }]
        }),
    );
    project
}

#[test]
fn instance_expands_with_props_and_dot_ids() {
    let p = load_basic();
    let r = resolve_screen(&p, &ScreenRef::parse("login").unwrap(), None, None).unwrap();
    let submit = find(&r.root, "submit");
    assert_eq!(submit.kind, NodeKind::Frame);
    let label = find(&r.root, "submit.label");
    assert_eq!(label.text.as_deref(), Some("Sign in"));
    assert_eq!(submit.tokens["fill"], "color.primary");
    assert_eq!(
        submit.fill,
        Some(ResolvedPaint::Color(Color::parse_hex("#2563EB").unwrap()))
    );
}

#[test]
fn state_then_instance_then_dark_tokens() {
    let p = load_basic();
    let r = resolve_screen(
        &p,
        &ScreenRef::parse("login@loading").unwrap(),
        Some("dark"),
        None,
    )
    .unwrap();
    let submit = find(&r.root, "submit");
    assert_eq!(submit.variant["loading"], json!(true));
    assert_eq!(
        submit.fill,
        Some(ResolvedPaint::Color(Color::parse_hex("#60A5FA").unwrap()))
    );
    assert_eq!(r.mode.as_deref(), Some("dark"));
}

#[test]
fn state_props_and_defaults_fill_in() {
    let p = load_basic();
    let r = resolve_screen(&p, &ScreenRef::parse("login@error").unwrap(), None, None).unwrap();
    assert_eq!(find(&r.root, "email").variant["error"], json!(true));
    assert_eq!(
        find(&r.root, "email.helper").text.as_deref(),
        Some("Enter a valid email")
    );
    assert_eq!(find(&r.root, "password.helper").text.as_deref(), Some(""));
    assert_eq!(r.root.size.w, SizeSpec::Fill);
    assert_eq!(
        find(&r.root, "title")
            .text_style
            .as_ref()
            .unwrap()
            .line_height,
        32.0
    );
}

#[test]
fn variant_rules_apply_in_order() {
    let p = load_basic();
    let v = btreemap! { "kind" => json!("secondary"), "disabled" => json!(true) };
    let r = resolve_component(&p, "button", &v, &BTreeMap::new(), None).unwrap();
    let b = find(&r.root, "button");
    assert_eq!(b.tokens["fill"], "color.surface");
    assert_eq!(b.stroke.as_ref().unwrap().width, 1.0);
    assert_eq!(b.opacity, 0.4);
    assert_eq!(
        find(&r.root, "button.label").text.as_deref(),
        Some("Button")
    );
}

#[test]
fn unknown_state_and_cycles_are_errors() {
    let p = load_basic();
    assert_eq!(
        resolve_screen(&p, &ScreenRef::parse("login@nope").unwrap(), None, None)
            .unwrap_err()
            .code,
        ErrorCode::StateNotFound
    );
    let p = with_self_referencing_component(load_basic());
    assert_eq!(
        resolve_screen(&p, &ScreenRef::parse("home").unwrap(), None, None)
            .unwrap_err()
            .code,
        ErrorCode::InvalidValue
    );
}

#[test]
fn slot_children_land_in_named_slot() {
    let p = with_leading_slot_instance(load_basic());
    let r = resolve_screen(&p, &ScreenRef::parse("home").unwrap(), None, None).unwrap();
    assert_eq!(find(&r.root, "cta.star").kind, NodeKind::Icon);
    assert_eq!(parent_of(&r.root, "cta.star").id, "cta.leading");
}

#[test]
fn unknown_device_and_token_are_errors() {
    let p = load_basic();
    let e =
        resolve_screen(&p, &ScreenRef::parse("login").unwrap(), None, Some("nope")).unwrap_err();
    assert_eq!(e.code, ErrorCode::DeviceNotFound);
    let mut p = load_basic();
    p.screens.get_mut("home").unwrap().root.fill =
        Some(serde_json::from_value(json!("{color.missing}")).unwrap());
    let e = resolve_screen(&p, &ScreenRef::parse("home").unwrap(), None, None).unwrap_err();
    assert_eq!(e.code, ErrorCode::TokenNotFound);
}

#[test]
fn null_prop_hides_node_and_radius_gap_resolve() {
    let p = load_basic();
    let r = resolve_screen(&p, &ScreenRef::parse("login").unwrap(), None, None).unwrap();
    assert_eq!(find(&r.root, "submit").radius, [12.0; 4]);
    assert_eq!(r.root.layout.as_ref().unwrap().gap, 16.0);
    assert_eq!(r.root.tokens["layout.gap"], "space.md");
    let mut p = load_basic();
    p.components.get_mut("button").unwrap().base.children[0].text =
        Some("{props.icon}".to_string());
    let r = resolve_screen(&p, &ScreenRef::parse("login").unwrap(), None, None).unwrap();
    assert!(!find(&r.root, "submit.label").visible);
}

#[test]
fn instance_screen_root_defaults_to_fill() {
    let mut p = load_basic();
    let bare: Component = serde_json::from_value(json!({
        "schema": "protodactyl/1",
        "id": "bare",
        "base": { "id": "bare", "type": "frame" }
    }))
    .unwrap();
    p.components.insert("bare".to_string(), bare);
    p.screens.get_mut("home").unwrap().root =
        serde_json::from_value(json!({ "id": "root", "type": "instance", "component": "bare" }))
            .unwrap();
    let r = resolve_screen(&p, &ScreenRef::parse("home").unwrap(), None, None).unwrap();
    assert_eq!(r.root.size.w, SizeSpec::Fill);
    assert_eq!(r.root.size.h, SizeSpec::Fill);
}

#[test]
fn duplicate_full_id_from_a_slot_child_is_rejected() {
    let mut p = with_leading_slot_instance(load_basic());
    let home = p.screens.get_mut("home").unwrap();
    let cta = home
        .root
        .children
        .iter_mut()
        .find(|child| child.id.as_str() == "cta")
        .unwrap();
    cta.children[0] = serde_json::from_value(json!({ "id": "leading", "type": "frame" })).unwrap();
    let e = resolve_screen(&p, &ScreenRef::parse("home").unwrap(), None, None).unwrap_err();
    assert_eq!(e.code, ErrorCode::InvalidValue);
    assert!(e.message.contains("cta.leading"), "{}", e.message);
    assert!(e.message.contains("slot"), "{}", e.message);
}

#[test]
fn duplicate_sibling_ids_on_a_screen_are_rejected() {
    let mut p = load_basic();
    let root = &mut p.screens.get_mut("home").unwrap().root;
    let copy = root.children[0].clone();
    let id = copy.id.as_str().to_string();
    root.children.push(copy);
    let e = resolve_screen(&p, &ScreenRef::parse("home").unwrap(), None, None).unwrap_err();
    assert_eq!(e.code, ErrorCode::InvalidValue);
    assert!(e.message.contains(&id), "{}", e.message);
}

fn with_nested_prop_forwarding(mut project: Project) -> Project {
    let icon_button: Component = serde_json::from_value(json!({
        "schema": "protodactyl/1",
        "id": "icon-button",
        "props": { "icon": { "type": "icon", "default": null } },
        "base": {
            "id": "icon-button",
            "type": "frame",
            "children": [{ "id": "glyph", "type": "icon", "src": "{props.icon}" }]
        }
    }))
    .unwrap();
    let list_item: Component = serde_json::from_value(json!({
        "schema": "protodactyl/1",
        "id": "list-item",
        "props": {
            "leading": { "type": "icon", "default": null },
            "headline": { "type": "text", "default": "Item" }
        },
        "base": {
            "id": "list-item",
            "type": "frame",
            "children": [
                {
                    "id": "lead",
                    "type": "instance",
                    "component": "icon-button",
                    "props": { "icon": "{props.leading}" }
                },
                { "id": "text", "type": "text", "text": "{props.headline}" }
            ]
        }
    }))
    .unwrap();
    project
        .components
        .insert("icon-button".to_string(), icon_button);
    project
        .components
        .insert("list-item".to_string(), list_item);
    project
}

#[test]
fn outer_props_are_substituted_into_nested_instance_props() {
    let p = with_nested_prop_forwarding(load_basic());
    let r = resolve_component(
        &p,
        "list-item",
        &BTreeMap::new(),
        &btreemap!("leading" => json!("icons/star.svg")),
        None,
    )
    .unwrap();
    let glyph = find(&r.root, "list-item.lead.glyph");
    assert_eq!(glyph.src.as_deref(), Some("icons/star.svg"));
    assert!(glyph.visible);
    let r = resolve_component(&p, "list-item", &BTreeMap::new(), &BTreeMap::new(), None).unwrap();
    let glyph = find(&r.root, "list-item.lead.glyph");
    assert_eq!(glyph.src, None);
    assert!(!glyph.visible);
}

fn with_typed_forwarding(mut project: Project) -> Project {
    let chip: Component = serde_json::from_value(json!({
        "schema": "protodactyl/1",
        "id": "chip",
        "props": { "label": { "type": "text", "default": "Chip" } },
        "variants": { "on": [false, true], "level": [1, 2, 3] },
        "base": {
            "id": "chip",
            "type": "frame",
            "children": [{ "id": "caption", "type": "text", "text": "{props.label}" }]
        }
    }))
    .unwrap();
    let toolbar: Component = serde_json::from_value(json!({
        "schema": "protodactyl/1",
        "id": "toolbar",
        "props": {
            "active": { "type": "boolean", "default": false },
            "depth": { "type": "number", "default": 1 },
            "name": { "type": "text", "default": "x" }
        },
        "base": {
            "id": "toolbar",
            "type": "frame",
            "children": [{
                "id": "chip",
                "type": "instance",
                "component": "chip",
                "variant": { "on": "{props.active}", "level": "{props.depth}" },
                "props": { "label": "a {props.name}" }
            }]
        }
    }))
    .unwrap();
    project.components.insert("chip".to_string(), chip);
    project.components.insert("toolbar".to_string(), toolbar);
    project
}

#[test]
fn exact_prop_forwarding_keeps_bool_and_number_types_in_nested_variants() {
    let p = with_typed_forwarding(load_basic());
    let r = resolve_component(
        &p,
        "toolbar",
        &BTreeMap::new(),
        &btreemap!("active" => json!(true), "depth" => json!(3), "name" => json!("Bob")),
        None,
    )
    .unwrap();
    let chip = find(&r.root, "toolbar.chip");
    assert_eq!(chip.variant["on"], json!(true));
    assert_eq!(chip.variant["level"], json!(3));
    assert!(chip.variant["on"].is_boolean());
    assert!(chip.variant["level"].is_number());
}

#[test]
fn defaults_forward_with_their_types_too() {
    let p = with_typed_forwarding(load_basic());
    let r = resolve_component(&p, "toolbar", &BTreeMap::new(), &BTreeMap::new(), None).unwrap();
    let chip = find(&r.root, "toolbar.chip");
    assert_eq!(chip.variant["on"], json!(false));
    assert_eq!(chip.variant["level"], json!(1));
}

#[test]
fn embedded_prop_references_are_substituted_as_text() {
    let p = with_typed_forwarding(load_basic());
    let r = resolve_component(
        &p,
        "toolbar",
        &BTreeMap::new(),
        &btreemap!("name" => json!("Bob")),
        None,
    )
    .unwrap();
    let caption = find(&r.root, "toolbar.chip.caption");
    assert_eq!(caption.text.as_deref(), Some("a Bob"));
}

#[test]
fn placeholder_props_substitute() {
    let mut p = load_basic();
    let tile: Component = serde_json::from_value(json!({
        "schema": "protodactyl/1",
        "id": "tile",
        "props": {
            "seed": { "type": "text", "default": "burger" },
            "caption": { "type": "text", "default": "Burger" }
        },
        "base": {
            "id": "tile",
            "type": "frame",
            "size": { "w": 160, "h": 120 },
            "fill": { "type": "placeholder", "seed": "{props.seed}", "label": "{props.caption}!" }
        }
    }))
    .unwrap();
    p.components.insert("tile".to_string(), tile);
    let r = resolve_component(
        &p,
        "tile",
        &BTreeMap::new(),
        &btreemap!("seed" => json!("pizza"), "caption" => json!("Pizza")),
        None,
    )
    .unwrap();
    assert_eq!(
        find(&r.root, "tile").fill.clone(),
        Some(ResolvedPaint::Placeholder {
            seed: "pizza".to_string(),
            label: Some("Pizza!".to_string()),
            style: PlaceholderStyle::Photo,
        })
    );
    let d = resolve_component(&p, "tile", &BTreeMap::new(), &BTreeMap::new(), None).unwrap();
    assert_eq!(
        find(&d.root, "tile").fill.clone(),
        Some(ResolvedPaint::Placeholder {
            seed: "burger".to_string(),
            label: Some("Burger!".to_string()),
            style: PlaceholderStyle::Photo,
        })
    );
}

#[test]
fn image_node_placeholder_src_resolves_to_fill() {
    let mut p = load_basic();
    let node: Node = serde_json::from_value(json!({
        "id": "hero", "type": "image", "src": "placeholder:smash-burger", "fit": "contain"
    }))
    .unwrap();
    p.screens.get_mut("home").unwrap().root.children.push(node);
    let r = resolve_screen(&p, &ScreenRef::parse("home").unwrap(), None, None).unwrap();
    let hero = find(&r.root, "hero");
    assert_eq!(
        hero.fill,
        Some(ResolvedPaint::Placeholder {
            seed: "smash-burger".to_string(),
            label: None,
            style: PlaceholderStyle::Photo,
        })
    );
    assert_eq!(hero.fit, Some(ImageFit::Contain));
}

#[test]
fn text_decoration_resolves() {
    let mut p = load_basic();
    let node: Node = serde_json::from_value(json!({
        "id": "price", "type": "text", "text": "$1", "textDecoration": "line-through"
    }))
    .unwrap();
    p.screens.get_mut("home").unwrap().root.children.push(node);
    let r = resolve_screen(&p, &ScreenRef::parse("home").unwrap(), None, None).unwrap();
    assert_eq!(
        find(&r.root, "price").text_decoration,
        Some(TextDecoration::LineThrough)
    );
}

fn add_elevation(p: &mut Project) {
    let extra: Vec<(&str, protodactyl_model::Token)> = vec![
        (
            "color.shade",
            protodactyl_model::Token {
                kind: protodactyl_model::TokenType::Color,
                value: protodactyl_model::TokenValue::PerMode(btreemap! {
                    "light" => json!("#112233"),
                    "dark" => json!("#445566"),
                }),
            },
        ),
        (
            "elevation.md",
            protodactyl_model::Token {
                kind: protodactyl_model::TokenType::Shadow,
                value: protodactyl_model::TokenValue::PerMode(btreemap! {
                    "light" => json!([
                        { "color": "#0000001F", "offsetX": 0, "offsetY": 2, "blur": 8, "spread": 0 },
                        { "color": "#0000000F", "offsetX": 0, "offsetY": 1, "blur": 2, "spread": 0 }
                    ]),
                    "dark" => json!([
                        { "color": "#00000066", "offsetX": 0, "offsetY": 2, "blur": 10, "spread": 0 }
                    ]),
                }),
            },
        ),
        (
            "elevation.tint",
            protodactyl_model::Token {
                kind: protodactyl_model::TokenType::Shadow,
                value: protodactyl_model::TokenValue::Single(json!({
                    "color": "{color.shade}", "offsetX": 0, "offsetY": 1, "blur": 3, "spread": -1
                })),
            },
        ),
        (
            "elevation.well",
            protodactyl_model::Token {
                kind: protodactyl_model::TokenType::Shadow,
                value: protodactyl_model::TokenValue::Single(json!({
                    "color": "#00000033", "offsetX": 0, "offsetY": 1, "blur": 3, "spread": 0, "inset": true
                })),
            },
        ),
    ];
    for (path, token) in extra {
        p.tokens.set(path, token).unwrap();
    }
}

fn add_card(p: &mut Project, effects: serde_json::Value) {
    let node: Node = serde_json::from_value(json!({
        "id": "card", "type": "frame", "size": { "w": 100, "h": 60 },
        "fill": "#FFFFFF", "effects": effects
    }))
    .unwrap();
    p.screens.get_mut("home").unwrap().root.children.push(node);
}

fn resolved_card(p: &Project, mode: &str) -> ResolvedNode {
    let r = resolve_screen(p, &ScreenRef::parse("home").unwrap(), Some(mode), None).unwrap();
    find(&r.root, "card").clone()
}

#[test]
fn shadow_token_expands_per_mode() {
    let mut p = load_basic();
    add_elevation(&mut p);
    add_card(&mut p, json!(["{elevation.md}"]));
    let light = resolved_card(&p, "light");
    assert_eq!(light.effects.len(), 2);
    match (&light.effects[0], &light.effects[1]) {
        (
            ResolvedEffect::DropShadow {
                y: y0, color: c0, ..
            },
            ResolvedEffect::DropShadow {
                y: y1, color: c1, ..
            },
        ) => {
            assert_eq!((*y0, *y1), (2.0, 1.0));
            assert_eq!(c0.to_hex(), "#0000001F");
            assert_eq!(c1.to_hex(), "#0000000F");
        }
        other => panic!("unexpected effects {other:?}"),
    }
    assert_eq!(light.tokens["effects[0]"], "elevation.md");
    assert_eq!(light.tokens["effects[1]"], "elevation.md");
    let dark = resolved_card(&p, "dark");
    assert_eq!(dark.effects.len(), 1);
    match &dark.effects[0] {
        ResolvedEffect::DropShadow { blur, color, .. } => {
            assert_eq!(*blur, 10.0);
            assert_eq!(color.to_hex(), "#00000066");
        }
        other => panic!("unexpected effect {other:?}"),
    }
    assert_eq!(dark.tokens["effects[0]"], "elevation.md");
    assert!(!dark.tokens.contains_key("effects[1]"));
}

#[test]
fn shadow_token_indexes_follow_expanded_layers() {
    let mut p = load_basic();
    add_elevation(&mut p);
    add_card(
        &mut p,
        json!([
            "{elevation.md}",
            { "type": "drop-shadow", "x": 0, "y": 9, "blur": 9, "spread": 0, "color": "{color.on-surface}" },
            { "type": "layer-blur", "radius": 2 }
        ]),
    );
    let card = resolved_card(&p, "light");
    assert_eq!(card.effects.len(), 4);
    assert_eq!(card.tokens["effects[0]"], "elevation.md");
    assert_eq!(card.tokens["effects[1]"], "elevation.md");
    assert!(!card.tokens.contains_key("effects[2]"));
    assert_eq!(card.tokens["effects[2].color"], "color.on-surface");
    assert!(!card.tokens.contains_key("effects[3]"));
}

#[test]
fn shadow_token_inset_expands_to_inner_shadow() {
    let mut p = load_basic();
    add_elevation(&mut p);
    add_card(&mut p, json!(["{elevation.well}"]));
    let card = resolved_card(&p, "light");
    assert!(matches!(
        card.effects[0],
        ResolvedEffect::InnerShadow { .. }
    ));
}

#[test]
fn shadow_color_token_resolves_per_mode_and_is_recorded() {
    let mut p = load_basic();
    add_elevation(&mut p);
    add_card(&mut p, json!(["{elevation.tint}"]));
    for (mode, hex) in [("light", "#112233"), ("dark", "#445566")] {
        let card = resolved_card(&p, mode);
        match &card.effects[0] {
            ResolvedEffect::DropShadow { color, spread, .. } => {
                assert_eq!(color.to_hex(), hex);
                assert_eq!(*spread, -1.0);
            }
            other => panic!("unexpected effect {other:?}"),
        }
        assert_eq!(card.tokens["effects[0]"], "elevation.tint");
        assert_eq!(card.tokens["effects[0].color"], "color.shade");
    }
}

#[test]
fn effects_entry_naming_a_color_token_is_an_error_naming_both_types() {
    let mut p = load_basic();
    add_elevation(&mut p);
    add_card(&mut p, json!(["{color.on-surface}"]));
    let error = resolve_screen(&p, &ScreenRef::parse("home").unwrap(), None, None).unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidValue);
    assert!(error.message.contains("card"));
    assert!(error.message.contains("color.on-surface"));
    assert!(error.message.contains("color token, not a shadow"));
}

#[test]
fn shadow_token_as_a_fill_is_an_error() {
    let mut p = load_basic();
    add_elevation(&mut p);
    let node: Node = serde_json::from_value(json!({
        "id": "card", "type": "frame", "size": { "w": 10, "h": 10 }, "fill": "{elevation.md}"
    }))
    .unwrap();
    p.screens.get_mut("home").unwrap().root.children.push(node);
    let error = resolve_screen(&p, &ScreenRef::parse("home").unwrap(), None, None).unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidValue);
    assert!(error.message.contains("shadow token, not a color"));
}

#[test]
fn missing_shadow_token_suggests_the_closest_shadow() {
    let mut p = load_basic();
    add_elevation(&mut p);
    add_card(&mut p, json!(["{elevation.mdd}"]));
    let error = resolve_screen(&p, &ScreenRef::parse("home").unwrap(), None, None).unwrap_err();
    assert_eq!(error.code, ErrorCode::TokenNotFound);
    assert!(error.hint.unwrap().contains("{elevation.md}"));
}

#[test]
fn override_effects_replace_the_whole_list() {
    let mut p = load_basic();
    add_elevation(&mut p);
    add_card(&mut p, json!(["{elevation.md}"]));
    let screen = p.screens.get_mut("home").unwrap();
    let state: protodactyl_model::State = serde_json::from_value(json!({
        "overrides": [{ "target": "card", "set": { "effects": ["{elevation.well}"] } }]
    }))
    .unwrap();
    screen.states.insert("pressed".to_string(), state);
    let r = resolve_screen(&p, &ScreenRef::parse("home@pressed").unwrap(), None, None).unwrap();
    let card = find(&r.root, "card");
    assert_eq!(card.effects.len(), 1);
    assert!(matches!(
        card.effects[0],
        ResolvedEffect::InnerShadow { .. }
    ));
}

fn screen_with_status_bar(
    p: &mut Project,
    screen_value: Option<serde_json::Value>,
    state_value: Option<serde_json::Value>,
) {
    let screen = p.screens.get_mut("home").unwrap();
    screen.status_bar = screen_value.map(|v| serde_json::from_value(v).unwrap());
    let mut state = json!({ "overrides": [] });
    if let Some(v) = state_value {
        state["statusBar"] = v;
    }
    screen
        .states
        .insert("sheet".to_string(), serde_json::from_value(state).unwrap());
}

#[test]
fn state_status_bar_overrides_screen() {
    use protodactyl_model::StatusBarStyle;
    let mut p = load_basic();
    screen_with_status_bar(
        &mut p,
        Some(json!("dark-content")),
        Some(json!("light-content")),
    );
    let on_screen = resolve_screen(&p, &ScreenRef::parse("home").unwrap(), None, None).unwrap();
    assert_eq!(on_screen.status_bar, StatusBarStyle::DarkContent);
    let in_state =
        resolve_screen(&p, &ScreenRef::parse("home@sheet").unwrap(), None, None).unwrap();
    assert_eq!(in_state.status_bar, StatusBarStyle::LightContent);
    screen_with_status_bar(&mut p, Some(json!("dark-content")), None);
    let inherited =
        resolve_screen(&p, &ScreenRef::parse("home@sheet").unwrap(), None, None).unwrap();
    assert_eq!(inherited.status_bar, StatusBarStyle::DarkContent);
    screen_with_status_bar(&mut p, None, None);
    let none = resolve_screen(&p, &ScreenRef::parse("home").unwrap(), None, None).unwrap();
    assert_eq!(none.status_bar, StatusBarStyle::Auto);
}

#[test]
fn status_bar_map_resolves_by_mode_and_missing_mode_is_auto() {
    use protodactyl_model::StatusBarStyle;
    let mut p = load_basic();
    screen_with_status_bar(
        &mut p,
        Some(json!({ "light": "dark-content" })),
        Some(json!({ "dark": "light-content" })),
    );
    let at = |reference: &str, mode: &str| {
        resolve_screen(&p, &ScreenRef::parse(reference).unwrap(), Some(mode), None)
            .unwrap()
            .status_bar
    };
    assert_eq!(at("home", "light"), StatusBarStyle::DarkContent);
    assert_eq!(at("home", "dark"), StatusBarStyle::Auto);
    assert_eq!(at("home@sheet", "light"), StatusBarStyle::Auto);
    assert_eq!(at("home@sheet", "dark"), StatusBarStyle::LightContent);
}

#[test]
fn status_bar_serialises_in_both_forms_and_is_omitted_when_absent() {
    let mut p = load_basic();
    screen_with_status_bar(&mut p, Some(json!({ "light": "dark-content" })), None);
    let screen = p.screens.get("home").unwrap();
    let value = serde_json::to_value(screen).unwrap();
    assert_eq!(value["statusBar"], json!({ "light": "dark-content" }));
    assert!(value["states"]["sheet"].get("statusBar").is_none());
    screen_with_status_bar(&mut p, Some(json!("light-content")), None);
    let value = serde_json::to_value(p.screens.get("home").unwrap()).unwrap();
    assert_eq!(value["statusBar"], json!("light-content"));
    screen_with_status_bar(&mut p, None, None);
    let value = serde_json::to_value(p.screens.get("home").unwrap()).unwrap();
    assert!(value.get("statusBar").is_none());
}

#[test]
fn wrong_status_bar_values_list_the_allowed_ones() {
    for bad in [json!("light"), json!({ "light": "dark" }), json!(3)] {
        let error = serde_json::from_value::<protodactyl_model::StatusBarSetting>(bad)
            .unwrap_err()
            .to_string();
        assert!(error.contains("auto"), "{error}");
        assert!(error.contains("light-content"), "{error}");
        assert!(error.contains("dark-content"), "{error}");
    }
}

fn add_state(p: &mut Project, screen: &str, name: &str, overrides: serde_json::Value) {
    let state: protodactyl_model::State =
        serde_json::from_value(json!({ "overrides": overrides })).unwrap();
    p.screens
        .get_mut(screen)
        .unwrap()
        .states
        .insert(name.to_string(), state);
}

fn banner_override() -> serde_json::Value {
    json!({
        "op": "add",
        "target": "root",
        "index": 1,
        "node": {"id": "banner", "type": "rect", "size": {"w": "fill", "h": 40}}
    })
}

fn resolve_login(
    p: &Project,
    state: &str,
) -> protodactyl_model::Result<protodactyl_model::ResolvedScreen> {
    resolve_screen(
        p,
        &ScreenRef::parse(&format!("login@{state}")).unwrap(),
        None,
        None,
    )
}

#[test]
fn state_add_node_appears_only_in_state() {
    let mut p = load_basic();
    add_state(&mut p, "login", "promo", json!([banner_override()]));
    let promo = resolve_login(&p, "promo").unwrap();
    assert_eq!(promo.root.children[1].id, "banner");
    assert_eq!(promo.root.children[0].id, "title");
    assert_eq!(promo.root.children[2].id, "email");
    let base = resolve_screen(&p, &ScreenRef::parse("login").unwrap(), None, None).unwrap();
    assert!(find_opt(&base.root, "banner").is_none());
}

#[test]
fn state_add_without_index_appends() {
    let mut p = load_basic();
    add_state(
        &mut p,
        "login",
        "promo",
        json!([{"op": "add", "target": "root", "node": {"id": "banner", "type": "rect"}}]),
    );
    let promo = resolve_login(&p, "promo").unwrap();
    assert_eq!(promo.root.children.last().unwrap().id, "banner");
}

#[test]
fn state_remove_node_drops_the_subtree() {
    let mut p = load_basic();
    add_state(
        &mut p,
        "login",
        "slim",
        json!([{"op": "remove", "target": "email"}]),
    );
    let slim = resolve_login(&p, "slim").unwrap();
    assert!(find_opt(&slim.root, "email").is_none());
    assert!(find_opt(&slim.root, "email.field").is_none());
    assert_eq!(slim.root.children[1].id, "password");
}

#[test]
fn state_replace_node_keeps_index() {
    let mut p = load_basic();
    add_state(
        &mut p,
        "login",
        "retitled",
        json!([{
            "op": "replace",
            "target": "title",
            "node": {"id": "title-2", "type": "text", "text": "Hello"}
        }]),
    );
    let retitled = resolve_login(&p, "retitled").unwrap();
    assert_eq!(retitled.root.children[0].id, "title-2");
    assert_eq!(retitled.root.children[0].text.as_deref(), Some("Hello"));
    assert_eq!(retitled.root.children.len(), 5);
}

#[test]
fn later_override_may_target_a_node_an_earlier_one_added() {
    let mut p = load_basic();
    add_state(
        &mut p,
        "login",
        "promo",
        json!([
            banner_override(),
            {"target": "banner", "set": {"fill": "#ff0000"}}
        ]),
    );
    let promo = resolve_login(&p, "promo").unwrap();
    assert!(find(&promo.root, "banner").fill.is_some());
}

#[test]
fn structural_state_keeps_its_status_bar() {
    use protodactyl_model::StatusBarStyle;
    let mut p = load_basic();
    let state: protodactyl_model::State = serde_json::from_value(json!({
        "statusBar": "light-content",
        "overrides": [banner_override()]
    }))
    .unwrap();
    p.screens
        .get_mut("login")
        .unwrap()
        .states
        .insert("promo".to_string(), state);
    let promo = resolve_login(&p, "promo").unwrap();
    assert_eq!(promo.status_bar, StatusBarStyle::LightContent);
    assert_eq!(promo.root.children[1].id, "banner");
}

#[test]
fn set_after_remove_names_the_earlier_override() {
    let mut p = load_basic();
    add_state(
        &mut p,
        "login",
        "slim",
        json!([
            {"op": "remove", "target": "email"},
            {"target": "email", "set": {"props.label": "Mail"}}
        ]),
    );
    let error = resolve_login(&p, "slim").unwrap_err();
    assert!(
        error
            .message
            .contains("target \"email\" was removed by an earlier override"),
        "{}",
        error.message
    );
}

#[test]
fn set_after_replace_with_new_id_names_the_new_id() {
    let mut p = load_basic();
    add_state(
        &mut p,
        "login",
        "retitled",
        json!([
            {"op": "replace", "target": "title", "node": {"id": "title-2", "type": "text"}},
            {"target": "title", "set": {"text": "x"}}
        ]),
    );
    let error = resolve_login(&p, "retitled").unwrap_err();
    assert!(
        error
            .message
            .contains("target \"title\" was replaced by \"title-2\" in an earlier override"),
        "{}",
        error.message
    );
}

#[test]
fn structural_errors_say_what_to_change() {
    let cases = [
        (json!({"op": "add", "target": "root"}), "add needs \"node\""),
        (
            json!({"op": "replace", "target": "title"}),
            "replace needs \"node\"",
        ),
        (
            json!({"op": "remove", "target": "title", "index": 1}),
            "\"index\" is only for add",
        ),
        (
            json!({"target": "title", "set": {}}),
            "set needs at least one property",
        ),
        (
            json!({"op": "add", "target": "root", "node": {"id": "email", "type": "rect"}}),
            "\"email\" already exists in state bad",
        ),
        (
            json!({"op": "add", "target": "root", "index": 99, "node": {"id": "x", "type": "rect"}}),
            "index 99 is past the end of \"root\", which has 5 children",
        ),
        (
            json!({"op": "remove", "target": "root"}),
            "the root node cannot be removed",
        ),
        (
            json!({"op": "replace", "target": "root", "node": {"id": "r2", "type": "frame"}}),
            "the root node cannot be replaced",
        ),
        (
            json!({"op": "add", "target": "title", "node": {"id": "x", "type": "rect"}}),
            "\"title\" is a text and cannot have children",
        ),
        (
            json!({"op": "remove", "target": "title", "set": {"text": "x"}}),
            "remove cannot carry \"set\"",
        ),
        (
            json!({"op": "remove", "target": "title", "node": {"id": "x", "type": "rect"}}),
            "remove cannot carry \"node\"",
        ),
        (
            json!({"target": "title", "set": {"text": "x"}, "node": {"id": "x", "type": "rect"}}),
            "set cannot carry \"node\"",
        ),
        (
            json!({"op": "add", "target": "root", "node": {"id": "x", "type": "frame", "children": [{"id": "x", "type": "rect"}]}}),
            "\"x\" is used twice inside the node",
        ),
        (
            json!({"op": "replace", "target": "title", "node": {"id": "title-2", "type": "text"}}),
            "",
        ),
    ];
    for (override_value, expected) in cases {
        let mut p = load_basic();
        add_state(&mut p, "login", "bad", json!([override_value.clone()]));
        let result = resolve_login(&p, "bad");
        if expected.is_empty() {
            assert!(result.is_ok());
            continue;
        }
        let error = result.unwrap_err();
        assert!(
            error.message.contains(expected),
            "{override_value}: {}",
            error.message
        );
        assert!(error.message.contains("state \"bad\""), "{}", error.message);
        assert!(error.hint.is_some(), "{override_value}: no hint");
    }
}

#[test]
fn override_inside_a_component_instance_points_at_props_and_variants() {
    let mut p = load_basic();
    add_state(
        &mut p,
        "login",
        "bad",
        json!([{"target": "button", "set": {"fill": "#fff"}}]),
    );
    let error = resolve_login(&p, "bad").unwrap_err();
    assert!(
        error
            .message
            .contains("instance children are changed through props and variants")
    );
    assert!(error.message.contains("\"submit\""));
}

#[test]
fn unknown_target_suggests_the_closest_node() {
    let mut p = load_basic();
    add_state(
        &mut p,
        "login",
        "bad",
        json!([{"op": "remove", "target": "emial"}]),
    );
    let error = resolve_login(&p, "bad").unwrap_err();
    assert_eq!(error.code, ErrorCode::NodeNotFound);
    assert!(error.hint.unwrap().contains("\"email\""));
}

#[test]
fn replaced_node_may_reuse_ids_of_the_node_it_replaces() {
    let mut p = load_basic();
    add_state(
        &mut p,
        "login",
        "swap",
        json!([{
            "op": "replace",
            "target": "title",
            "node": {"id": "title", "type": "frame", "children": [{"id": "inner", "type": "text", "text": "Hi"}]}
        }, {"target": "inner", "set": {"text": "Yo"}}]),
    );
    let swapped = resolve_login(&p, "swap").unwrap();
    assert_eq!(find(&swapped.root, "inner").text.as_deref(), Some("Yo"));
}
