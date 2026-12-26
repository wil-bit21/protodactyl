mod common;

use common::copy_fixture;
use protodactyl_model::validate::{DiagCode, Diagnostic, Severity, validate};
use protodactyl_model::{Node, Override, OverrideOp, Project, State, Token, TokenType, TokenValue};
use serde_json::{Value, json};

fn extra_tokens(project: &mut Project) {
    let set = |project: &mut Project, path: &str, kind: TokenType, value: TokenValue| {
        project.tokens.set(path, Token { kind, value }).unwrap();
    };
    set(
        project,
        "num.half",
        TokenType::Number,
        TokenValue::Single(json!(0.5)),
    );
    set(
        project,
        "weight.bold",
        TokenType::FontWeight,
        TokenValue::Single(json!(700)),
    );
    set(
        project,
        "motion.fast",
        TokenType::Duration,
        TokenValue::Single(json!(200)),
    );
    set(
        project,
        "elevation.md",
        TokenType::Shadow,
        TokenValue::Single(
            json!({"color": "#0000001F", "offsetX": 0, "offsetY": 2, "blur": 8, "spread": 0}),
        ),
    );
    set(
        project,
        "alias.fill",
        TokenType::Color,
        TokenValue::Single(json!("{space.md}")),
    );
    set(
        project,
        "alias.good",
        TokenType::Color,
        TokenValue::Single(json!("{color.primary}")),
    );
    set(
        project,
        "alias.chain",
        TokenType::Color,
        TokenValue::Single(json!("{alias.fill}")),
    );
    set(
        project,
        "alias.space",
        TokenType::Dimension,
        TokenValue::Single(json!("{space.sm}")),
    );
    set(
        project,
        "alias.dim-to-color",
        TokenType::Dimension,
        TokenValue::Single(json!("{color.primary}")),
    );
    let mixed = [
        ("light".to_string(), json!("{color.primary}")),
        ("dark".to_string(), json!("{space.md}")),
    ]
    .into_iter()
    .collect();
    set(
        project,
        "alias.mixed",
        TokenType::Color,
        TokenValue::PerMode(mixed),
    );
}

fn merge(node: &mut Node, patch: Value) {
    let mut value = serde_json::to_value(&*node).unwrap();
    for (key, field) in patch.as_object().unwrap() {
        value[key] = field.clone();
    }
    *node = serde_json::from_value(value).unwrap();
}

fn on_screen(target: &str, patch: Value) -> Vec<Diagnostic> {
    let dir = copy_fixture("basic");
    let mut project = Project::load(dir.path()).unwrap();
    extra_tokens(&mut project);
    let root = &mut project.screens.get_mut("login").unwrap().root;
    merge(root.find_mut(target).unwrap(), patch);
    validate(&project)
}

fn title(patch: Value) -> Vec<Diagnostic> {
    on_screen("title", patch)
}

fn spacer(patch: Value) -> Vec<Diagnostic> {
    on_screen("spacer", patch)
}

fn errors(d: &[Diagnostic]) -> Vec<&Diagnostic> {
    d.iter().filter(|x| x.severity == Severity::Error).collect()
}

fn only_error(d: &[Diagnostic]) -> &Diagnostic {
    let found = errors(d);
    assert_eq!(found.len(), 1, "{d:#?}");
    assert_eq!(found[0].code, DiagCode::InvalidValue, "{d:#?}");
    found[0]
}

fn clean(d: &[Diagnostic]) {
    assert!(errors(d).is_empty(), "{d:#?}");
}

#[test]
fn fill_bound_to_a_dimension_token_is_an_error_with_message_hint_and_details() {
    let d = title(json!({"fill": "{space.md}"}));
    let found = only_error(&d);
    assert_eq!(found.at.as_deref(), Some("title.fill"));
    assert_eq!(
        found.message,
        "fill of login/title is bound to {space.md}, a dimension token; fill takes a color token"
    );
    let hint = found.hint.as_deref().unwrap();
    assert!(hint.contains("protodactyl token list"), "{hint}");
    assert!(
        hint.contains("{color.") || hint.contains("{alias.good}"),
        "{hint}"
    );
    assert_eq!(
        found.details,
        Some(json!({
            "node": "login/title",
            "field": "fill",
            "token": "space.md",
            "tokenType": "dimension",
            "expected": ["color"]
        }))
    );
}

#[test]
fn colour_fields_take_only_colour_tokens() {
    clean(&title(json!({"fill": "{color.primary}"})));
    for wrong in ["{space.md}", "{type.body}", "{num.half}", "{elevation.md}"] {
        let d = title(json!({"fill": wrong}));
        assert_eq!(only_error(&d).at.as_deref(), Some("title.fill"), "{wrong}");
    }
}

#[test]
fn gradient_stops_stroke_and_effect_colours_are_checked() {
    clean(&title(json!({"fill": {
        "type": "linear", "angle": 90,
        "stops": [{"at": 0, "color": "{color.primary}"}, {"at": 1, "color": "{color.surface}"}]
    }})));
    let d = title(json!({"fill": {
        "type": "linear", "angle": 90,
        "stops": [{"at": 0, "color": "{color.primary}"}, {"at": 1, "color": "{space.md}"}]
    }}));
    let found = only_error(&d);
    assert_eq!(found.at.as_deref(), Some("title.fill.stops[1].color"));
    assert_eq!(
        found.details.as_ref().unwrap()["field"],
        "fill.stops[1].color"
    );

    clean(&spacer(
        json!({"stroke": {"color": "{color.primary}", "width": 1}}),
    ));
    let d = spacer(json!({"stroke": {"color": "{space.md}", "width": 1}}));
    assert_eq!(only_error(&d).at.as_deref(), Some("spacer.stroke.color"));

    clean(&spacer(json!({"effects": [
        {"type": "drop-shadow", "x": 0, "y": 2, "blur": 4, "spread": 0, "color": "{color.primary}"}
    ]})));
    let d = spacer(json!({"effects": [
        {"type": "drop-shadow", "x": 0, "y": 2, "blur": 4, "spread": 0, "color": "{space.md}"}
    ]}));
    assert_eq!(
        only_error(&d).at.as_deref(),
        Some("spacer.effects[0].color")
    );
}

#[test]
fn effect_entries_take_only_shadow_tokens() {
    clean(&spacer(json!({"effects": ["{elevation.md}"]})));
    let d = spacer(json!({"effects": ["{space.md}"]}));
    let found = only_error(&d);
    assert!(found.message.contains("not a shadow"), "{}", found.message);
    assert_eq!(
        found.details,
        Some(json!({
            "node": "login/spacer",
            "field": "effects[0]",
            "token": "space.md",
            "tokenType": "dimension",
            "expected": ["shadow"]
        }))
    );
}

#[test]
fn dimension_fields_take_dimension_and_number_tokens() {
    for good in ["{space.md}", "{num.half}", "{alias.space}"] {
        clean(&spacer(json!({"radius": good})));
        clean(&spacer(json!({"layout": {"mode": "row", "gap": good}})));
        clean(&spacer(json!({"layout": {"mode": "row", "padding": good}})));
        clean(&spacer(json!({"size": {"w": good, "h": good}})));
    }
    for bad in ["{color.primary}", "{type.body}", "{elevation.md}"] {
        let d = spacer(json!({"radius": bad}));
        let found = only_error(&d);
        assert_eq!(found.at.as_deref(), Some("spacer.radius"), "{bad}");
        let details = found.details.as_ref().unwrap();
        assert_eq!(details["field"], "radius");
        assert!(
            details["expected"]
                .as_array()
                .unwrap()
                .contains(&json!("dimension"))
        );
        assert!(
            details["expected"]
                .as_array()
                .unwrap()
                .contains(&json!("number"))
        );
    }
}

#[test]
fn dimension_fields_keep_accepting_every_numeric_token_the_renderer_accepts() {
    for numeric in ["{weight.bold}", "{motion.fast}"] {
        clean(&spacer(json!({"radius": numeric})));
        clean(&spacer(json!({"layout": {"mode": "row", "gap": numeric}})));
    }
}

#[test]
fn every_dimension_field_kind_is_checked() {
    let cases = [
        (json!({"radius": ["{color.primary}", 1, 1, 1]}), "radius[0]"),
        (
            json!({"layout": {"mode": "row", "gap": "{color.primary}"}}),
            "layout.gap",
        ),
        (
            json!({"layout": {"mode": "row", "padding": "{color.primary}"}}),
            "layout.padding",
        ),
        (
            json!({"layout": {"mode": "row", "padding": [1, 2, "{color.primary}", 4]}}),
            "layout.padding[2]",
        ),
        (json!({"size": {"w": "{color.primary}"}}), "size.w"),
        (json!({"size": {"h": "{color.primary}"}}), "size.h"),
        (json!({"size": {"minW": "{color.primary}"}}), "size.minW"),
        (json!({"size": {"maxW": "{color.primary}"}}), "size.maxW"),
        (json!({"size": {"minH": "{color.primary}"}}), "size.minH"),
        (json!({"size": {"maxH": "{color.primary}"}}), "size.maxH"),
    ];
    for (patch, field) in cases {
        let d = spacer(patch.clone());
        let found = only_error(&d);
        assert_eq!(found.details.as_ref().unwrap()["field"], field, "{patch}");
        assert_eq!(
            found.at.as_deref(),
            Some(format!("spacer.{field}").as_str())
        );
    }
}

#[test]
fn text_style_takes_only_typography_tokens() {
    clean(&title(json!({"style": "{type.headline}"})));
    for wrong in ["{color.primary}", "{space.md}", "{num.half}"] {
        let d = title(json!({"style": wrong}));
        let found = only_error(&d);
        assert_eq!(found.at.as_deref(), Some("title.style"));
        assert!(found.message.contains("takes a typography token"));
    }
}

#[test]
fn a_token_that_does_not_exist_keeps_its_own_error() {
    let d = title(json!({"fill": "{space.nope}"}));
    let found = errors(&d);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].code, DiagCode::UnknownToken);
}

#[test]
fn aliases_are_followed_to_the_type_that_renders() {
    clean(&title(json!({"fill": "{alias.good}"})));
    clean(&title(json!({"fill": "{alias.dim-to-color}"})));
    let d = spacer(json!({"radius": "{alias.dim-to-color}"}));
    assert_eq!(
        only_error(&d).details.as_ref().unwrap()["tokenType"],
        "color"
    );
    let d = title(json!({"fill": "{alias.fill}"}));
    let found = only_error(&d);
    assert!(
        found.message.contains("{alias.fill}, a dimension token"),
        "{}",
        found.message
    );
    assert!(found.message.contains("{space.md}"), "{}", found.message);
    assert_eq!(found.details.as_ref().unwrap()["tokenType"], "dimension");
    assert_eq!(found.details.as_ref().unwrap()["token"], "alias.fill");

    let d = title(json!({"fill": "{alias.chain}"}));
    let found = only_error(&d);
    assert_eq!(found.details.as_ref().unwrap()["tokenType"], "dimension");
    assert!(found.message.contains("{alias.fill}"), "{}", found.message);
}

#[test]
fn a_token_whose_alias_type_differs_between_modes_is_checked_in_every_mode() {
    let d = title(json!({"fill": "{alias.mixed}"}));
    let found = only_error(&d);
    assert!(found.message.contains("mode \"dark\""), "{}", found.message);
    let details = found.details.as_ref().unwrap();
    assert_eq!(details["tokenType"], "dimension");
    assert_eq!(details["mode"], "dark");
}

#[test]
fn a_reference_through_a_component_prop_is_not_a_token_type_error() {
    let dir = copy_fixture("basic");
    let mut project = Project::load(dir.path()).unwrap();
    let component = project.components.get_mut("button").unwrap();
    merge(
        component.base.find_mut("label").unwrap(),
        json!({"fill": "{props.label}"}),
    );
    let d = validate(&project);
    assert!(d.iter().all(|x| x.code != DiagCode::InvalidValue), "{d:#?}");
}

#[test]
fn component_base_and_variant_rules_are_checked() {
    let dir = copy_fixture("basic");
    let mut project = Project::load(dir.path()).unwrap();
    merge(
        project
            .components
            .get_mut("button")
            .unwrap()
            .base
            .find_mut("label")
            .unwrap(),
        json!({"fill": "{space.md}"}),
    );
    let d = validate(&project);
    let found = only_error(&d);
    assert_eq!(found.file, "components/button.json");
    assert_eq!(found.details.as_ref().unwrap()["node"], "button/label");

    let dir = copy_fixture("basic");
    let mut project = Project::load(dir.path()).unwrap();
    let rule = &mut project.components.get_mut("button").unwrap().variant_rules[1];
    rule.set.insert("fill".into(), json!("{space.md}"));
    let d = validate(&project);
    let found = only_error(&d);
    assert_eq!(found.file, "components/button.json");
    assert_eq!(found.details.as_ref().unwrap()["field"], "fill");
    assert_eq!(found.at.as_deref(), Some("variantRules[1]"));
}

#[test]
fn state_overrides_are_checked_and_right_ones_pass() {
    let override_of = |value: &str| {
        let dir = copy_fixture("basic");
        let mut project = Project::load(dir.path()).unwrap();
        extra_tokens(&mut project);
        let screen = project.screens.get_mut("login").unwrap();
        screen.states.insert(
            "tinted".into(),
            State {
                overrides: vec![Override {
                    op: OverrideOp::Set,
                    target: "title".into(),
                    index: None,
                    node: None,
                    set: [("fill".to_string(), json!(value))].into_iter().collect(),
                }],
                status_bar: None,
            },
        );
        validate(&project)
    };
    clean(&override_of("{color.primary}"));
    let d = override_of("{space.md}");
    let found = only_error(&d);
    assert_eq!(found.at.as_deref(), Some("states.tinted.overrides[0]"));
    assert_eq!(found.details.as_ref().unwrap()["token"], "space.md");
}

#[test]
fn hint_names_a_token_of_the_right_type_or_says_how_to_make_one() {
    let d = title(json!({"fill": "{space.md}"}));
    let hint = only_error(&d).hint.clone().unwrap();
    assert!(hint.contains("protodactyl token list"), "{hint}");
    assert!(
        hint.contains("{color.") || hint.contains("{alias.good}"),
        "{hint}"
    );
    for wrong in ["{alias.fill}", "{alias.chain}", "{alias.mixed}"] {
        assert!(!hint.contains(wrong), "{hint}");
    }

    let dir = copy_fixture("basic");
    let mut project = Project::load(dir.path()).unwrap();
    let colors: Vec<String> = project
        .tokens
        .entries()
        .iter()
        .filter(|(_, t)| t.kind == TokenType::Color)
        .map(|(p, _)| p.clone())
        .collect();
    for path in colors {
        project.tokens.remove(&path);
    }
    merge(
        project
            .screens
            .get_mut("login")
            .unwrap()
            .root
            .find_mut("title")
            .unwrap(),
        json!({"fill": "{space.md}"}),
    );
    let hint = errors(&validate(&project))
        .into_iter()
        .find(|x| x.at.as_deref() == Some("title.fill"))
        .unwrap()
        .hint
        .clone()
        .unwrap();
    assert!(hint.contains("no color token"), "{hint}");
    assert!(hint.contains("protodactyl token set"), "{hint}");
}
