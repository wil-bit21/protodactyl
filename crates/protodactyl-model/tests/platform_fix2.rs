mod common;

use std::collections::BTreeMap;

use protodactyl_model::platform::{component_note, context_note, hidden_text_note};
use protodactyl_model::validate::{Diagnostic, Severity, validate};
use protodactyl_model::{
    Component, DeviceProfile, Node, Project, ResolvedNode, Screen, ScreenRef, SizeSpec,
    compare_note, resolve_component, resolve_screen, uses_platform_fields,
};
use serde_json::{Value, json};

const IPHONE: &str = "iphone-15";
const PIXEL: &str = "pixel-8";

fn shop(children: Value, states: Value) -> Value {
    json!({
        "schema": "protodactyl/1",
        "id": "shop",
        "device": IPHONE,
        "root": {
            "id": "root", "type": "frame",
            "layout": { "mode": "column", "gap": 8 },
            "size": { "w": "fill", "h": "fill" },
            "children": children
        },
        "states": states
    })
}

fn project_with(screen: Value, components: Vec<Value>) -> Project {
    let dir = common::copy_fixture("basic");
    let mut project = Project::load(dir.path()).unwrap();
    let screen: Screen = serde_json::from_value(screen).unwrap();
    project.screens.insert("shop".to_string(), screen);
    for component in components {
        let component: Component = serde_json::from_value(component).unwrap();
        project
            .components
            .insert(component.id.as_str().to_string(), component);
    }
    project
}

fn dot() -> Value {
    json!({
        "id": "dot", "type": "frame",
        "layout": { "mode": "row" },
        "size": { "w": 10, "h": 10 }
    })
}

fn component(id: &str, children: Value, rules: Value) -> Value {
    json!({
        "schema": "protodactyl/1",
        "id": id,
        "variants": { "kind": ["a", "b"], "tone": ["x", "y"] },
        "base": {
            "id": id, "type": "frame",
            "size": { "w": 100, "h": 40 },
            "children": children
        },
        "variantRules": rules
    })
}

fn chip(rules: Value) -> Value {
    component("chip", json!([dot()]), rules)
}

fn on_b(set: Value) -> Value {
    json!({ "when": { "kind": "b" }, "target": "dot", "set": set })
}

fn breaking_chip() -> Value {
    let mut dot = dot();
    dot["platformSet"] = json!({ "android": { "layout.gap": 4 } });
    component(
        "chip",
        json!([dot]),
        json!([on_b(json!({ "layout": null }))]),
    )
}

fn instance(id: &str, name: &str) -> Value {
    json!({ "id": id, "type": "instance", "component": name })
}

fn kind_b(id: &str, name: &str) -> Value {
    json!({ "id": id, "type": "instance", "component": name, "variant": { "kind": "b" } })
}

fn title() -> Value {
    json!({ "id": "title", "type": "text", "text": "Hi" })
}

fn state(overrides: Value) -> Value {
    json!({ "s": { "overrides": overrides } })
}

fn errors(project: &Project) -> Vec<Diagnostic> {
    validate(project)
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .collect()
}

fn device(project: &Project, id: &str) -> DeviceProfile {
    project.manifest.device(id).unwrap()
}

fn resolve_on(project: &Project, address: &str, device: &str) -> ResolvedNode {
    resolve_screen(
        project,
        &ScreenRef::parse(address).unwrap(),
        None,
        Some(device),
    )
    .unwrap_or_else(|e| panic!("{address} on {device}: {}", e.message))
    .root
}

fn find<'a>(node: &'a ResolvedNode, id: &str) -> Option<&'a ResolvedNode> {
    if node.id == id {
        return Some(node);
    }
    node.children.iter().find_map(|c| find(c, id))
}

fn height(node: &ResolvedNode, id: &str) -> f64 {
    match find(node, id).unwrap().size.h {
        SizeSpec::Px(px) => px,
        ref other => panic!("not a pixel height: {other:?}"),
    }
}

fn one(project: &Project) -> Diagnostic {
    let found = errors(project);
    assert_eq!(found.len(), 1, "{found:#?}");
    found.into_iter().next().unwrap()
}

fn at(d: &Diagnostic) -> (&str, &str) {
    (d.file.as_str(), d.at.as_deref().unwrap())
}

const CHIP_FILE: &str = "components/chip.json";
const SHOP_FILE: &str = "screens/shop.json";

fn rule_case(set: Value) -> Project {
    project_with(
        shop(json!([kind_b("c", "chip")]), json!({})),
        vec![chip(json!([on_b(set)]))],
    )
}

#[test]
fn a_bad_set_in_a_variant_rule_is_reported_at_the_rule() {
    for (set, word) in [
        (json!({ "platformSet.android.size.h": "banana" }), "size.h"),
        (
            json!({ "platformSet.android.fill": "{color.nope}" }),
            "color.nope",
        ),
        (json!({ "platformSet.android.type": "rect" }), "type"),
        (json!({ "platformSet.web.size.h": 4 }), "web"),
        (
            json!({ "platformSet": { "android": { "size.h": "banana" } } }),
            "size.h",
        ),
        (
            json!({ "children": [{
                "id": "in", "type": "frame",
                "platformSet": { "android": { "size.h": "banana" } }
            }] }),
            "size.h",
        ),
    ] {
        let found = one(&rule_case(set.clone()));
        assert_eq!(at(&found), (CHIP_FILE, "variantRules[0]"), "{set}");
        assert!(found.message.contains(word), "{set}: {}", found.message);
    }
}

#[test]
fn a_platform_on_the_component_root_from_a_rule_is_reported() {
    let rule = json!({ "when": { "kind": "b" }, "target": "chip", "set": { "platform": "ios" } });
    let project = project_with(
        shop(json!([kind_b("c", "chip")]), json!({})),
        vec![chip(json!([rule]))],
    );
    assert_eq!(at(&one(&project)), (CHIP_FILE, "variantRules[0]"));
}

#[test]
fn rules_that_fit_together_are_accepted() {
    let project = project_with(
        shop(json!([kind_b("c", "chip")]), json!({})),
        vec![chip(json!([
            on_b(json!({ "scroll": { "axis": "y" } })),
            on_b(json!({ "platformSet.android.scroll.x": 3, "platformSet.android.size.h": 56 })),
            on_b(json!({ "platform": "android" })),
        ]))],
    );
    assert_eq!(errors(&project), []);
    assert_eq!(height(&resolve_on(&project, "shop", PIXEL), "c.dot"), 56.0);
    assert!(find(&resolve_on(&project, "shop", IPHONE), "c.dot").is_none());
}

#[test]
fn a_bad_set_is_reported_wherever_a_screen_can_write_it() {
    let bad = json!({ "android": { "size.h": "banana" } });
    let mut plain = dot();
    plain["platformSet"] = bad.clone();
    let mut own = instance("c", "chip");
    own["platformSet"] = bad.clone();
    let mut slotted = instance("c", "chip");
    slotted["children"] = json!([plain.clone()]);
    slotted["children"][0]["id"] = json!("extra");
    let mut chip = chip(json!([]));
    chip["slots"] = json!(["dot"]);
    let add = |op: &str, target: &str| {
        state(json!([{ "op": op, "target": target, "node": plain.clone() }]))
    };
    for (name, children, states, place) in [
        (
            "node",
            json!([plain]),
            json!({}),
            "dot.platformSet.android.size.h",
        ),
        (
            "instance",
            json!([own]),
            json!({}),
            "c.platformSet.android.size.h",
        ),
        (
            "slot",
            json!([slotted]),
            json!({}),
            "extra.platformSet.android.size.h",
        ),
        (
            "add",
            json!([title()]),
            add("add", "root"),
            "states.s.overrides[0]",
        ),
        (
            "replace",
            json!([title()]),
            add("replace", "title"),
            "states.s.overrides[0]",
        ),
    ] {
        let project = project_with(shop(children, states), vec![chip.clone()]);
        let found = one(&project);
        assert_eq!(at(&found), (SHOP_FILE, place), "{name}");
    }
}

#[test]
fn a_bad_set_inside_a_component_is_reported_there() {
    let bad = json!({ "android": { "size.h": "banana" } });
    let mut plain = dot();
    plain["platformSet"] = bad.clone();
    let mut nested = instance("in", "chip");
    nested["platformSet"] = bad.clone();
    let mut slotted = instance("in", "chip");
    slotted["children"] = json!([{ "id": "extra", "type": "frame", "platformSet": bad }]);
    for (child, place) in [
        (plain, "dot.platformSet.android.size.h"),
        (nested, "in.platformSet.android.size.h"),
        (slotted, "extra.platformSet.android.size.h"),
    ] {
        let mut chip = chip(json!([]));
        chip["slots"] = json!(["dot"]);
        let card = component("card", json!([child]), json!([]));
        let project = project_with(
            shop(json!([instance("c", "card")]), json!({})),
            vec![chip, card],
        );
        assert_eq!(at(&one(&project)), ("components/card.json", place));
    }
}

#[test]
fn a_state_may_not_carry_platform_fields_at_any_depth() {
    let base = json!([{ "id": "box", "type": "frame", "children": [dot()] }]);
    let mut only = dot();
    only["platform"] = json!("android");
    let mut set = dot();
    set["platformSet"] = json!({ "android": { "size.h": 4 } });
    for change in [
        json!({ "children.0.platform": "android" }),
        json!({ "children.0.platformSet.android.size.h": 4 }),
        json!({ "children.0.platformSet": { "android": { "size.h": 4 } } }),
        json!({ "children": [only] }),
        json!({ "children": [{ "id": "deep", "type": "frame", "children": [set.clone()] }] }),
        json!({ "children.0": set }),
    ] {
        let project = project_with(
            shop(
                base.clone(),
                state(json!([{ "target": "box", "set": change.clone() }])),
            ),
            vec![],
        );
        let found = one(&project);
        assert_eq!(at(&found), (SHOP_FILE, "states.s.overrides[0]"), "{change}");
        assert!(found.message.contains("a state cannot change"), "{change}");
    }
}

#[test]
fn a_component_that_a_state_or_a_rule_swaps_in_is_seen() {
    let mut fixed = instance("in", "plain");
    fixed["children"] = json!([]);
    let plain = component("plain", json!([dot()]), json!([]));
    let mut ripple = dot();
    ripple["platform"] = json!("android");
    let mut fancy = component("fancy", json!([ripple]), json!([]));
    fancy["slots"] = json!(["dot"]);
    let mut slotted = plain.clone();
    slotted["slots"] = json!(["dot"]);
    let mut with_child = instance("c", "plain");
    with_child["children"] = json!([title()]);
    let swap = state(json!([{ "target": "c", "set": { "component": "fancy" } }]));
    let project = project_with(
        shop(json!([with_child]), swap),
        vec![slotted, fancy.clone()],
    );
    assert!(uses_platform_fields(&project, &project.screens["shop"]));
    let found = one(&project);
    assert_eq!(at(&found), (SHOP_FILE, "states.s.overrides[0]"));
    assert!(found.message.contains("on iOS"), "{}", found.message);
    let hint = found.hint.unwrap();
    assert!(!hint.contains("platformSet"), "{hint}");

    let rule = json!({ "when": { "kind": "b" }, "target": "in", "set": { "component": "fancy" } });
    let card = component("card", json!([fixed]), json!([rule]));
    let project = project_with(
        shop(json!([kind_b("c", "card")]), json!({})),
        vec![plain, card, fancy],
    );
    assert!(uses_platform_fields(&project, &project.screens["shop"]));
    assert_eq!(errors(&project), []);
}

#[test]
fn a_component_failure_is_reported_once_and_never_at_a_state() {
    let unrelated = state(json!([{ "target": "title", "set": { "text": "Yo" } }]));
    let to_b = state(json!([{ "target": "c", "set": { "variant.kind": "b" } }]));
    for (children, states) in [
        (json!([title(), kind_b("c", "chip")]), unrelated),
        (json!([title(), instance("c", "chip")]), to_b),
    ] {
        let project = project_with(shop(children, states), vec![breaking_chip()]);
        let found = one(&project);
        assert_eq!(at(&found), (CHIP_FILE, "variantRules[0]"));
        assert!(found.message.contains("on Android"), "{}", found.message);
        assert!(found.message.contains("\"dot\""), "{}", found.message);
        let hint = found.hint.unwrap();
        assert!(hint.contains("variant rule"), "{hint}");
        assert!(!hint.contains("run protodactyl validate"), "{hint}");
    }
}

fn slot_project(states: Value) -> Project {
    let mut hole = dot();
    hole["platform"] = json!("android");
    let mut chip = component("chip", json!([hole]), json!([]));
    chip["slots"] = json!(["dot"]);
    let mut filled = instance("c", "chip");
    filled["children"] = json!([{ "id": "extra", "type": "frame" }]);
    project_with(shop(json!([title(), filled]), states), vec![chip])
}

#[test]
fn a_base_screen_that_fails_is_not_blamed_on_its_states() {
    let unrelated = state(json!([{ "target": "title", "set": { "text": "Yo" } }]));
    for states in [json!({}), unrelated] {
        let found = one(&slot_project(states));
        assert_eq!(at(&found), (SHOP_FILE, "root"));
        for part in ["on iOS", "\"c\"", "\"dot\"", "only on Android"] {
            assert!(found.message.contains(part), "{part}: {}", found.message);
        }
        let hint = found.hint.unwrap();
        assert!(hint.contains("\"platform\": \"android\""), "{hint}");
    }
}

#[test]
fn the_override_that_fails_is_named_also_when_it_is_not_the_first() {
    let list = json!({
        "id": "list", "type": "frame", "size": { "w": "fill", "h": 200 },
        "scroll": { "axis": "y" }, "platformSet": { "android": { "scroll": null } }
    });
    let states = state(json!([
        { "target": "title", "set": { "text": "Yo" } },
        { "target": "list", "set": { "scroll.y": 10 } },
        { "target": "title", "set": { "text": "Ya" } }
    ]));
    let found = one(&project_with(shop(json!([title(), list]), states), vec![]));
    assert_eq!(at(&found), (SHOP_FILE, "states.s.overrides[1]"));
    let hint = found.hint.unwrap();
    assert!(hint.contains("platformSet.android.scroll"), "{hint}");
}

#[test]
fn an_unused_variant_is_checked_on_both_platforms() {
    let project = project_with(shop(json!([title()]), json!({})), vec![breaking_chip()]);
    let found = one(&project);
    assert_eq!(at(&found), (CHIP_FILE, "variantRules[0]"));
    assert!(found.message.contains("kind"), "{}", found.message);

    let mut dot = dot();
    dot["platformSet"] = json!({ "ios": { "size.h": 12 } });
    let tone = json!({ "when": { "tone": "y" }, "target": "dot", "set": { "layout": null } });
    let gap = on_b(json!({ "platformSet.android.layout.gap": 4 }));
    let project = project_with(
        shop(json!([title()]), json!({})),
        vec![component("chip", json!([dot]), json!([gap, tone]))],
    );
    let found = one(&project);
    assert_eq!(at(&found), (CHIP_FILE, "variantRules[1]"));
    for part in ["kind", "tone", "on Android"] {
        assert!(found.message.contains(part), "{}", found.message);
    }
}

#[test]
fn a_clean_component_resolves_in_every_variant_on_both_platforms() {
    let mut project = project_with(
        shop(json!([title()]), json!({})),
        vec![chip(json!([
            on_b(json!({ "platformSet.android.size.h": 56 })),
            { "when": { "tone": "y" }, "target": "dot", "set": { "platform": "ios" } }
        ]))],
    );
    assert_eq!(errors(&project), []);
    for device in [IPHONE, PIXEL] {
        project.manifest.default_device = device.to_string();
        for kind in ["a", "b"] {
            for tone in ["x", "y"] {
                let variant = BTreeMap::from([
                    ("kind".to_string(), json!(kind)),
                    ("tone".to_string(), json!(tone)),
                ]);
                resolve_component(&project, "chip", &variant, &BTreeMap::new(), None).unwrap();
            }
        }
    }
}

#[test]
fn a_nested_component_failure_is_reported_only_where_it_is() {
    let card = component("card", json!([kind_b("in", "chip")]), json!([]));
    let project = project_with(
        shop(json!([instance("c", "card")]), json!({})),
        vec![card, breaking_chip()],
    );
    assert_eq!(at(&one(&project)), (CHIP_FILE, "variantRules[0]"));
}

#[test]
fn a_broken_component_hides_only_the_screens_that_reach_it() {
    let mut list = json!({
        "id": "list", "type": "frame", "size": { "w": "fill", "h": 200 },
        "scroll": { "axis": "y" }, "platformSet": { "android": { "scroll": null } }
    });
    let scrolled = state(json!([{ "target": "list", "set": { "scroll.y": 10 } }]));
    let mut broken = component("broken", json!([dot()]), json!([]));
    broken["base"]["children"][0]["fill"] = json!("{color.nope}");
    let project = project_with(
        shop(json!([list.clone()]), scrolled.clone()),
        vec![broken.clone()],
    );
    let found = errors(&project);
    let places: Vec<&str> = found.iter().map(|d| d.file.as_str()).collect();
    assert_eq!(places, ["components/broken.json", SHOP_FILE], "{found:#?}");

    list["id"] = json!("list");
    let project = project_with(
        shop(json!([list, instance("c", "broken")]), scrolled),
        vec![broken],
    );
    assert_eq!(one(&project).file, "components/broken.json");
}

#[test]
fn notes_see_platform_fields_written_by_rules() {
    let project = rule_case(json!({ "platformSet.android.size.h": 56 }));
    let screen = &project.screens["shop"];
    let phone = device(&project, IPHONE);
    assert!(uses_platform_fields(&project, screen));
    let note = context_note(&project, screen, &phone, None).unwrap();
    assert!(note.contains("1 node differs"), "{note}");
    let note = component_note(&project, "chip", &phone).unwrap();
    assert!(note.contains("1 node differs"), "{note}");
    assert!(compare_note(&project, "shop", &phone, None).is_some());

    let quiet = project_with(
        shop(json!([instance("c", "chip")]), json!({})),
        vec![chip(json!([on_b(
            json!({ "platformSet.android.size.h": 56 })
        )]))],
    );
    let screen = &quiet.screens["shop"];
    assert_eq!(context_note(&quiet, screen, &phone, None), None);
}

#[test]
fn a_variant_named_platform_is_not_a_platform_field() {
    let mut chip = chip(json!([
        { "when": { "platform": "web" }, "target": "dot", "set": { "size.h": 4 } }
    ]));
    chip["variants"]["platform"] = json!(["app", "web"]);
    let mut used = instance("c", "chip");
    used["variant"] = json!({ "platform": "web" });
    let turn = state(json!([{ "target": "c", "set": { "variant.platform": "app" } }]));
    let project = project_with(shop(json!([used]), turn), vec![chip]);
    assert_eq!(errors(&project), []);
    assert!(!uses_platform_fields(&project, &project.screens["shop"]));
}

#[test]
fn a_state_that_needs_a_field_from_the_sets_is_told_so() {
    let list = json!({
        "id": "list", "type": "frame", "size": { "w": "fill", "h": 200 },
        "platformSet": {
            "ios": { "scroll": { "axis": "y" } }, "android": { "scroll": { "axis": "y" } }
        }
    });
    let scrolled = state(json!([{ "target": "list", "set": { "scroll.y": 10 } }]));
    let found = one(&project_with(shop(json!([list]), scrolled), vec![]));
    let hint = found.hint.unwrap();
    assert!(hint.contains("platformSet"), "{hint}");
}

fn rooted(change: Value, states: Value) -> Project {
    let mut screen = shop(json!([title()]), states);
    for (key, value) in change.as_object().unwrap() {
        screen["root"][key] = value.clone();
    }
    project_with(screen, vec![])
}

#[test]
fn a_hidden_screen_root_is_an_error_that_names_the_screen_and_the_platform() {
    let hide = state(json!([
        { "target": "title", "set": { "text": "Yo" } },
        { "target": "root", "set": { "visible": false } }
    ]));
    let quiet = state(json!([{ "target": "title", "set": { "text": "Yo" } }]));
    for (change, states, place, on) in [
        (
            json!({ "visible": false }),
            quiet.clone(),
            "root.visible",
            "on iOS and Android",
        ),
        (
            json!({ "platformSet": { "android": { "visible": false } } }),
            quiet.clone(),
            "root.platformSet.android.visible",
            "on Android",
        ),
        (
            json!({ "platformSet": { "ios": { "visible": false } } }),
            quiet,
            "root.platformSet.ios.visible",
            "on iOS",
        ),
        (
            json!({}),
            hide,
            "states.s.overrides[1]",
            "on iOS and Android",
        ),
    ] {
        let found = one(&rooted(change.clone(), states));
        assert_eq!(at(&found), (SHOP_FILE, place), "{change}");
        let message = &found.message;
        assert!(message.contains("screen \"shop"), "{message}");
        assert!(message.contains(&format!("{on},")), "{message}");
        assert!(found.hint.is_some());
    }
}

#[test]
fn a_root_that_is_shown_in_the_end_is_accepted() {
    let back = json!({ "visible": false, "platformSet": {
        "ios": { "visible": true }, "android": { "visible": true }
    } });
    assert_eq!(errors(&rooted(back, json!({}))), []);
}

#[test]
fn a_root_hidden_by_its_component_is_reported() {
    let mut hidden = component("page", json!([dot()]), json!([]));
    hidden["variantRules"] = json!([
        { "when": { "kind": "b" }, "target": "page", "set": { "visible": false } }
    ]);
    let mut screen = shop(json!([]), json!({}));
    screen["root"] = kind_b("root", "page");
    let found = one(&project_with(screen, vec![hidden]));
    assert_eq!(at(&found), (SHOP_FILE, "root"));
}

fn many_axes(axes: usize, rule_sets: impl Fn(usize) -> Value) -> Value {
    let mut chip = chip(json!([]));
    let mut ripple = dot();
    ripple["id"] = json!("ripple");
    ripple["platform"] = json!("android");
    chip["base"]["children"] = json!([dot(), ripple]);
    chip["variants"] = json!({});
    let mut rules = Vec::new();
    for axis in 0..axes {
        let name = format!("axis{axis}");
        chip["variants"][&name] = json!(["a", "b", "c", "d"]);
        for value in ["b", "c", "d"] {
            let mut when = json!({});
            when[&name] = json!(value);
            rules.push(json!({ "when": when, "target": "dot", "set": rule_sets(axis) }));
        }
    }
    chip["variantRules"] = json!(rules);
    chip
}

fn found_in(component: Value) -> Vec<Diagnostic> {
    let project = project_with(shop(json!([title()]), json!({})), vec![component]);
    validate(&project)
        .into_iter()
        .filter(|d| d.file == CHIP_FILE)
        .collect()
}

#[test]
fn too_many_variant_combinations_are_sampled_and_reported() {
    let plain = |axis: usize| json!({ "size.w": 10 + axis });
    assert_eq!(found_in(many_axes(4, plain)), []);
    for (axes, count) in [(5, "1024"), (12, "16777216")] {
        let found = found_in(many_axes(axes, plain));
        assert_eq!(found.len(), 1, "{found:#?}");
        assert_eq!(found[0].severity, Severity::Warning);
        assert_eq!(found[0].at.as_deref(), Some("variants"));
        for part in ["\"chip\"", count, "sample"] {
            assert!(found[0].message.contains(part), "{}", found[0].message);
        }
        assert_eq!(found, found_in(many_axes(axes, plain)));
    }
}

#[test]
fn the_sample_covers_every_value_and_pairs_of_rules() {
    for axis in [0, 5, 11] {
        let mut lone = many_axes(12, |_| json!({ "size.w": 12 }));
        lone["base"]["children"][0]["platformSet"] = json!({ "android": { "layout.gap": 4 } });
        lone["variantRules"][axis * 3 + 2]["set"] = json!({ "layout": null });
        let found = found_in(lone);
        let place = format!("variantRules[{}]", axis * 3 + 2);
        assert_eq!(found[0].at.as_deref(), Some(place.as_str()), "{found:#?}");
        assert!(found[0].message.contains("on Android"));
        assert_eq!(found.len(), 2, "{found:#?}");
    }
    let mut pair = many_axes(5, |_| json!({ "size.w": 12 }));
    pair["variantRules"][0]["set"] = json!({ "platformSet.android.layout.gap": 4 });
    pair["variantRules"][14]["set"] = json!({ "layout": null });
    let found = found_in(pair);
    let failed = found
        .iter()
        .find(|d| d.severity == Severity::Error)
        .unwrap();
    assert_eq!(failed.at.as_deref(), Some("variantRules[14]"));
}

fn sweep_sets() -> Vec<Value> {
    vec![
        json!({ "size.w": 20 }),
        json!({ "layout": null }),
        json!({ "scroll": { "axis": "y" } }),
        json!({ "platform": "android" }),
        json!({ "platformSet.android.layout.gap": 4 }),
        json!({ "platformSet.ios.scroll.y": 4 }),
        json!({ "platformSet.android": { "layout": null } }),
        json!({ "platformSet": null }),
        json!({ "platformSet.android.size.h": "banana" }),
        json!({ "children": [{ "id": "in", "type": "frame", "platform": "ios" }] }),
    ]
}

fn sweep_states() -> Vec<Value> {
    vec![
        json!({}),
        state(json!([{ "target": "c", "set": { "variant.kind": "b" } }])),
        state(json!([{ "target": "c", "set": { "component": "fancy" } }])),
        state(json!([{ "target": "c", "set": { "children": [] } }])),
        state(json!([{ "target": "box", "set": { "layout.gap": 2 } }])),
        state(json!([{ "op": "replace", "target": "box", "node": kind_b("box", "chip") }])),
    ]
}

#[test]
fn whatever_validates_clean_resolves_on_both_platforms() {
    let mut project = project_with(shop(json!([]), json!({})), vec![]);
    let base = project.clone();
    let mut hole = dot();
    hole["platform"] = json!("android");
    let mut fancy = component("fancy", json!([hole]), json!([]));
    fancy["slots"] = json!(["dot"]);
    let mut clean = 0;
    let mut broken = 0;
    for first in sweep_sets() {
        for second in sweep_sets() {
            for states in sweep_states() {
                let tone = json!({ "when": { "tone": "y" }, "target": "dot", "set": second });
                let mut chip = chip(json!([on_b(first.clone()), tone]));
                chip["slots"] = json!(["dot"]);
                let mut filled = instance("c", "chip");
                filled["variant"] = json!({ "tone": "y" });
                filled["children"] = json!([{ "id": "extra", "type": "frame" }]);
                let boxed = json!({
                    "id": "box", "type": "frame", "layout": { "mode": "row" },
                    "platformSet": { "android": { "layout": null } }
                });
                project.clone_from(&base);
                for value in [chip, fancy.clone()] {
                    let component: Component = serde_json::from_value(value).unwrap();
                    let id = component.id.as_str().to_string();
                    project.components.insert(id, component);
                }
                let screen = shop(json!([filled, boxed]), states.clone());
                let screen = serde_json::from_value(screen).unwrap();
                project.screens.insert("shop".to_string(), screen);
                if !errors(&project).is_empty() {
                    broken += 1;
                    continue;
                }
                clean += 1;
                let case = format!("{first} then {second}, {states}");
                for device in [IPHONE, PIXEL] {
                    for address in ["shop", "shop@s"] {
                        if address == "shop" || states != json!({}) {
                            let sref = ScreenRef::parse(address).unwrap();
                            let found = resolve_screen(&project, &sref, None, Some(device));
                            assert!(found.is_ok(), "{case}: {address} {device}: {found:?}");
                        }
                    }
                    project.manifest.default_device = device.to_string();
                    for (kind, tone) in [("a", "x"), ("a", "y"), ("b", "x"), ("b", "y")] {
                        let variant = BTreeMap::from([
                            ("kind".to_string(), json!(kind)),
                            ("tone".to_string(), json!(tone)),
                        ]);
                        let props = BTreeMap::new();
                        let found = resolve_component(&project, "chip", &variant, &props, None);
                        assert!(found.is_ok(), "{case}: {kind} {tone} {device}: {found:?}");
                    }
                }
            }
        }
    }
    assert!(
        clean >= 50 && broken >= 50,
        "{clean} clean, {broken} broken"
    );
}

#[test]
fn a_text_set_on_a_hidden_node_says_what_to_set() {
    let note = |fields: Value, set: Value| {
        let mut node = json!({ "id": "sub", "type": "text" });
        node.as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        let node: Node = serde_json::from_value(node).unwrap();
        let set: BTreeMap<String, Value> = serde_json::from_value(set).unwrap();
        hidden_text_note(&node, &set)
    };
    let text = json!({ "text": "New" });
    let everywhere = "\"sub\" is hidden, so its text does not show; set visible=true too";
    let android = "\"sub\" is hidden on android, so its text does not show there; set platformSet.android.visible=true too";
    for (fields, expected) in [
        (json!({}), None),
        (json!({ "visible": true }), None),
        (json!({ "visible": false }), Some(everywhere)),
        (
            json!({ "platformSet": { "android": { "visible": false } } }),
            Some(android),
        ),
        (
            json!({ "visible": false, "platformSet": { "ios": { "visible": true } } }),
            Some(android),
        ),
        (
            json!({ "visible": false, "platformSet": { "android": { "visible": false } } }),
            Some(
                "\"sub\" is hidden, so its text does not show; set visible=true platformSet.android.visible=true too",
            ),
        ),
        (
            json!({ "platform": "ios", "platformSet": { "android": { "visible": false } } }),
            None,
        ),
    ] {
        assert_eq!(
            note(fields.clone(), text.clone()).as_deref(),
            expected,
            "{fields}"
        );
    }
    let hidden = json!({ "visible": false });
    for set in [
        json!({ "text": "New", "visible": true }),
        json!({ "text": "" }),
        json!({ "fill": "#fff" }),
    ] {
        assert_eq!(note(hidden.clone(), set.clone()), None, "{set}");
    }
    let half = json!({ "platformSet": { "android": { "visible": false } } });
    let set = json!({ "text": "New", "platformSet.android.visible": true });
    assert_eq!(note(half.clone(), set), None);
    let set = json!({ "text": "New", "visible": true });
    assert_eq!(note(half, set).as_deref(), Some(android));
}

#[test]
fn an_ios_set_changes_only_ios() {
    let mut row = dot();
    row["platformSet"] = json!({ "ios": { "size.h": 33 } });
    let project = project_with(shop(json!([row]), json!({})), vec![]);
    assert_eq!(errors(&project), []);
    assert_eq!(height(&resolve_on(&project, "shop", IPHONE), "dot"), 33.0);
    assert_eq!(height(&resolve_on(&project, "shop", PIXEL), "dot"), 10.0);
}
