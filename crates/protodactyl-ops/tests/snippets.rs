mod common;

use std::collections::{BTreeMap, BTreeSet};

use common::{load_basic, ops};
use protodactyl_model::validate::{Severity, validate};
use protodactyl_model::{Edge, ErrorCode, Node, Project, TokenType, TokenValue, Tokens};
use protodactyl_ops::apply_ops;
use protodactyl_ops::snippets::{self, ParamKind};
use serde_json::{Value, json};

const CONTRACT: [&str; 22] = [
    "color.surface",
    "color.on-surface",
    "color.on-surface-variant",
    "color.primary",
    "color.on-primary",
    "color.outline-variant",
    "color.surface-container",
    "space.xs",
    "space.sm",
    "space.md",
    "space.lg",
    "radius.sm",
    "radius.md",
    "radius.lg",
    "radius.full",
    "type.title",
    "type.body",
    "type.label",
    "type.caption",
    "elevation.sm",
    "elevation.md",
    "elevation.lg",
];

fn params(value: Value) -> BTreeMap<String, Value> {
    serde_json::from_value(value).unwrap()
}

fn expand(name: &str, id: &str, set: Value) -> protodactyl_model::Result<Node> {
    let snippet = snippets::get(name)?;
    snippets::expand(&snippet, id, &params(set))
}

fn paths(node: &Node) -> Vec<String> {
    node.walk().map(|n| n.id.to_string()).collect()
}

fn fill_of(node: &Node, id: &str) -> Value {
    serde_json::to_value(node.find(id).unwrap().fill.clone()).unwrap()
}

#[test]
fn tab_bar_expands_items_and_selected() {
    let node = expand(
        "tab-bar",
        "tabs",
        json!({
            "items": [
                {"icon": "house", "label": "Home"},
                {"icon": "search", "label": "Search"},
                {"icon": "user", "label": "Account"}
            ],
            "selected": 2
        }),
    )
    .unwrap();
    assert_eq!(node.id.as_str(), "tabs");
    assert_eq!(node.safe_area, vec![Edge::Bottom]);
    let children: Vec<&str> = node.children.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(children, ["tabs-divider", "tabs-row"]);
    let row = node.find("tabs-row").unwrap();
    let items: Vec<&str> = row.children.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(items, ["tabs-item-1", "tabs-item-2", "tabs-item-3"]);
    assert_eq!(
        node.find("tabs-item-2-icon").unwrap().src.as_deref(),
        Some("search")
    );
    assert_eq!(
        fill_of(&node, "tabs-item-2-label"),
        json!("{color.primary}")
    );
    assert_eq!(fill_of(&node, "tabs-item-2-icon"), json!("{color.primary}"));
    assert_eq!(
        fill_of(&node, "tabs-item-1-label"),
        json!("{color.on-surface-variant}")
    );
    assert_eq!(
        fill_of(&node, "tabs-item-3-icon"),
        json!("{color.on-surface-variant}")
    );
    assert_eq!(
        node.find("tabs-item-3-label").unwrap().text.as_deref(),
        Some("Account")
    );
}

#[test]
fn unknown_param_lists_params() {
    let error = expand("app-bar", "bar", json!({"titel": "Home"})).unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidValue);
    assert!(error.message.contains("titel"), "{}", error.message);
    let hint = error.hint.unwrap();
    for name in ["title", "leading", "action"] {
        assert!(hint.contains(name), "{hint}");
    }
    assert!(hint.contains("did you mean \"title\""), "{hint}");
}

#[test]
fn every_snippet_expands_with_defaults() {
    for name in snippets::names() {
        let snippet = snippets::get(name).unwrap();
        let node = snippets::expand(&snippet, name, &BTreeMap::new())
            .unwrap_or_else(|e| panic!("{name}: {} {:?}", e.message, e.hint));
        assert_eq!(node.id.as_str(), name);
        let text = serde_json::to_string(&node).unwrap();
        let back: Node = serde_json::from_str(&text).unwrap();
        assert_eq!(back, node, "{name}");
        let ids = paths(&node);
        let unique: BTreeSet<&String> = ids.iter().collect();
        assert_eq!(unique.len(), ids.len(), "{name} has duplicate ids");
        for id in &ids[1..] {
            assert!(id.starts_with(&format!("{name}-")), "{name}: {id}");
        }
        assert!(!snippet.description.is_empty(), "{name}");
        for (param, def) in &snippet.params {
            assert!(!def.description.is_empty(), "{name}.{param}");
        }
    }
}

#[test]
fn there_are_fifteen_snippets_with_the_spec_names() {
    assert_eq!(
        snippets::names(),
        [
            "app-bar",
            "card",
            "chip-row",
            "keyboard",
            "large-title",
            "list-row",
            "search-bar",
            "sheet",
            "skeleton",
            "skeleton-list",
            "spinner",
            "status-pad",
            "tab-bar",
            "text-field",
            "toast"
        ]
    );
}

#[test]
fn snippets_declare_exactly_the_contract_tokens_they_use() {
    for name in snippets::names() {
        let snippet = snippets::get(name).unwrap();
        let used = snippet.template_tokens();
        let declared: BTreeSet<String> = snippet.tokens.iter().cloned().collect();
        assert_eq!(used, declared, "{name}: declared tokens differ from used");
        for token in &used {
            assert!(
                CONTRACT.contains(&token.as_str()),
                "{name} uses {token}, which is not in the contract"
            );
        }
    }
}

#[test]
fn contract_tokens_file_has_every_contract_token() {
    let mut project = load_basic().1;
    project.tokens = Tokens::from_json(&json!({"$modes": ["light", "dark"]})).unwrap();
    let mut all = BTreeSet::new();
    for name in snippets::names() {
        let snippet = snippets::get(name).unwrap();
        for (path, _) in snippets::missing_tokens(&project.tokens, &snippet) {
            all.insert(path);
        }
    }
    for token in CONTRACT {
        let wanted = BTreeSet::from([token.to_string()]);
        let any_snippet_uses = snippets::names()
            .into_iter()
            .any(|n| snippets::get(n).unwrap().tokens.iter().any(|t| t == token));
        assert!(
            !any_snippet_uses || all.is_superset(&wanted),
            "{token} is used but cannot be added"
        );
    }
}

#[test]
fn bad_params_say_what_to_change() {
    let selected_text = expand("tab-bar", "t", json!({"selected": "two"})).unwrap_err();
    assert_eq!(selected_text.code, ErrorCode::InvalidValue);
    assert!(selected_text.message.contains("selected"));
    assert!(selected_text.message.contains("number"));

    let out_of_range = expand("tab-bar", "t", json!({"selected": 9})).unwrap_err();
    assert!(out_of_range.message.contains("selected"));
    assert!(
        out_of_range.message.contains("4"),
        "{}",
        out_of_range.message
    );

    let zero = expand("tab-bar", "t", json!({"selected": 0})).unwrap_err();
    assert!(zero.message.contains("selected"));

    let not_list = expand("tab-bar", "t", json!({"items": "Home,Search"})).unwrap_err();
    assert!(not_list.message.contains("items"));
    assert!(not_list.message.contains("list"));

    let empty = expand("tab-bar", "t", json!({"items": []})).unwrap_err();
    assert!(empty.message.contains("items"));
    assert!(empty.message.contains("at least 1"), "{}", empty.message);

    let six: Vec<Value> = (1..=6)
        .map(|n| json!({"icon": "house", "label": format!("Tab {n}")}))
        .collect();
    let too_many = expand("tab-bar", "t", json!({"items": six})).unwrap_err();
    assert!(
        too_many.message.contains("at most 5"),
        "{}",
        too_many.message
    );
    assert!(too_many.hint.unwrap().contains("More"));

    let missing_label = expand(
        "tab-bar",
        "t",
        json!({"items": [{"icon": "house"}], "selected": 1}),
    )
    .unwrap_err();
    assert!(missing_label.message.contains("items[1]"));
    assert!(missing_label.message.contains("label"));

    let bad_icon = expand(
        "tab-bar",
        "t",
        json!({"items": [{"icon": "hous", "label": "Home"}]}),
    )
    .unwrap_err();
    assert!(
        bad_icon.message.contains("items[1].icon"),
        "{}",
        bad_icon.message
    );
    assert!(bad_icon.hint.unwrap().contains("\"house\""));

    let icon_param = expand("app-bar", "bar", json!({"leading": "back"})).unwrap_err();
    assert!(icon_param.message.contains("leading"));
    assert!(icon_param.hint.unwrap().contains("chevron-left"));

    let choice = expand("keyboard", "k", json!({"platform": "iso"})).unwrap_err();
    assert!(choice.message.contains("platform"));
    assert!(choice.hint.unwrap().contains("ios"));

    let bad_id = expand("card", "Card One", json!({})).unwrap_err();
    assert_eq!(bad_id.code, ErrorCode::InvalidId);
}

#[test]
fn text_params_accept_numbers_as_text() {
    let node = expand("app-bar", "bar", json!({"title": 2024})).unwrap();
    assert_eq!(
        node.find("bar-title").unwrap().text.as_deref(),
        Some("2024")
    );
}

#[test]
fn chip_row_takes_plain_strings_and_selects() {
    let node = expand(
        "chip-row",
        "chips",
        json!({"items": ["All", "Pizza", "Sushi"], "selected": 3}),
    )
    .unwrap();
    assert_eq!(
        node.find("chips-chip-2-label").unwrap().text.as_deref(),
        Some("Pizza")
    );
    assert_eq!(fill_of(&node, "chips-chip-3"), json!("{color.primary}"));
    assert_eq!(fill_of(&node, "chips-chip-1"), json!("{color.surface}"));
    assert!(node.scroll.is_some());
}

#[test]
fn keyboard_height_depends_on_platform() {
    let height = |platform: &str| {
        let node = expand("keyboard", "kb", json!({"platform": platform})).unwrap();
        serde_json::to_value(&node.size).unwrap()["h"].clone()
    };
    assert_eq!(height("ios"), json!(291));
    assert_eq!(height("android"), json!(280));
    let node = expand("keyboard", "kb", json!({})).unwrap();
    assert_eq!(node.safe_area, vec![Edge::Bottom]);
}

#[test]
fn skeleton_lines_follow_the_param() {
    let count = |lines: u32| {
        let node = expand("skeleton", "sk", json!({"lines": lines})).unwrap();
        node.walk()
            .filter(|n| n.id.as_str().starts_with("sk-line-"))
            .count()
    };
    assert_eq!(count(1), 1);
    assert_eq!(count(3), 3);
    assert!(expand("skeleton", "sk", json!({"lines": 0})).is_err());
}

#[test]
fn get_unknown_snippet_names_closest_and_lists_all() {
    let error = snippets::get("tabbar").unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidValue);
    assert!(error.message.contains("tab-bar"), "{}", error.message);
    let hint = error.hint.unwrap();
    assert!(hint.starts_with("snippets: "), "{hint}");
    assert!(hint.contains("app-bar"));
    assert!(hint.ends_with("run protodactyl snippet list"));
}

#[test]
fn param_defs_describe_kinds() {
    let tab_bar = snippets::get("tab-bar").unwrap();
    assert_eq!(tab_bar.params["items"].kind, ParamKind::List);
    assert_eq!(tab_bar.params["selected"].kind, ParamKind::Number);
    assert_eq!(tab_bar.params["items"].default.as_array().unwrap().len(), 4);
    assert_eq!(tab_bar.params["selected"].default, json!(1));
    let app_bar = snippets::get("app-bar").unwrap();
    assert_eq!(app_bar.params["leading"].kind, ParamKind::Icon);
    assert_eq!(app_bar.params["leading"].default, json!("auto"));
    assert_eq!(app_bar.params["action"].default, json!("auto"));
    assert_eq!(app_bar.params["title"].default, json!("Title"));
}

fn bare_tokens(project: &mut Project) {
    project.tokens = Tokens::from_json(&json!({
        "$modes": ["light", "dark"],
        "color": {"primary": {"$type": "color", "$value": {"light": "#2563EB", "dark": "#60A5FA"}}}
    }))
    .unwrap();
}

#[test]
fn missing_tokens_follow_the_project_modes() {
    let snippet = snippets::get("card").unwrap();
    let (_d, mut project) = load_basic();
    bare_tokens(&mut project);
    let missing = snippets::missing_tokens(&project.tokens, &snippet);
    let names: Vec<&str> = missing.iter().map(|(p, _)| p.as_str()).collect();
    assert!(names.contains(&"elevation.md"));
    assert!(names.contains(&"color.surface"));
    assert!(!names.contains(&"color.primary") || snippet.tokens.contains(&"color.primary".into()));
    let surface = &missing
        .iter()
        .find(|(p, _)| p == "color.surface")
        .unwrap()
        .1;
    assert_eq!(surface.kind, TokenType::Color);
    assert!(matches!(&surface.value, TokenValue::PerMode(map) if map.len() == 2));

    project.tokens = Tokens::from_json(&json!({"$modes": ["day", "night"]})).unwrap();
    let missing = snippets::missing_tokens(&project.tokens, &snippet);
    let surface = &missing
        .iter()
        .find(|(p, _)| p == "color.surface")
        .unwrap()
        .1;
    assert!(
        matches!(&surface.value, TokenValue::Single(Value::String(s)) if s == "#FFFFFF"),
        "{surface:?}"
    );
    let space = missing.iter().find(|(p, _)| p == "radius.lg").unwrap();
    assert!(matches!(space.1.value, TokenValue::Single(_)));
    for (path, token) in &missing {
        let mut copy = project.tokens.clone();
        copy.set(path, token.clone()).unwrap();
    }

    project.tokens = Tokens::from_json(&json!({"$modes": ["light"]})).unwrap();
    let missing = snippets::missing_tokens(&project.tokens, &snippet);
    let surface = &missing
        .iter()
        .find(|(p, _)| p == "color.surface")
        .unwrap()
        .1;
    assert!(matches!(&surface.value, TokenValue::PerMode(map) if map.len() == 1));
}

#[test]
fn missing_tokens_is_empty_when_the_project_has_them() {
    let (_d, project) = load_basic();
    let snippet = snippets::get("app-bar").unwrap();
    let missing = snippets::missing_tokens(&project.tokens, &snippet);
    let names: Vec<&str> = missing.iter().map(|(p, _)| p.as_str()).collect();
    for existing in ["color.surface", "color.on-surface", "type.label"] {
        assert!(!names.contains(&existing), "{existing}");
    }
}

#[test]
fn snippet_insert_op_adds_tokens_then_the_node() {
    let (_d, mut project) = load_basic();
    bare_tokens(&mut project);
    apply_ops(
        &mut project,
        &ops(json!([{
            "op": "snippet.insert", "screen": "login", "parent": "root",
            "snippet": "card", "id": "promo", "index": 0,
            "params": {"title": "Pad Thai"}
        }])),
    )
    .unwrap();
    let screen = project.screen("login").unwrap();
    assert_eq!(screen.root.children[0].id.as_str(), "promo");
    assert_eq!(
        screen.root.find("promo-title").unwrap().text.as_deref(),
        Some("Pad Thai")
    );
    assert!(project.tokens.get("elevation.md").is_some());
    assert!(project.tokens.get("radius.lg").is_some());
    let errors: Vec<_> = validate(&project)
        .into_iter()
        .filter(|d| {
            d.severity == Severity::Error
                && d.file == "screens/login.json"
                && d.at.as_deref().is_some_and(|at| at.starts_with("promo"))
        })
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn second_insert_needs_another_id() {
    let (_d, mut project) = load_basic();
    let first = ops(json!([{
        "op": "snippet.insert", "screen": "login", "parent": "root", "snippet": "search-bar"
    }]));
    apply_ops(&mut project, &first).unwrap();
    let error = apply_ops(&mut project, &first).unwrap_err();
    assert_eq!(error.code, ErrorCode::DuplicateId);
    assert!(error.message.contains("search-bar"), "{}", error.message);
    assert!(error.hint.unwrap().contains("--id"));

    apply_ops(
        &mut project,
        &ops(json!([{
            "op": "snippet.insert", "screen": "login", "parent": "root",
            "snippet": "search-bar", "id": "search-two"
        }])),
    )
    .unwrap();
    let root = &project.screen("login").unwrap().root;
    assert!(root.find("search-bar").is_some());
    assert!(root.find("search-two-icon").is_some());
}

#[test]
fn a_clash_on_a_generated_id_is_refused_too() {
    let (_d, mut project) = load_basic();
    apply_ops(
        &mut project,
        &ops(json!([{
            "op": "node.add", "screen": "login", "parent": "root",
            "node": {"id": "tabs-row", "type": "frame"}
        }])),
    )
    .unwrap();
    let error = apply_ops(
        &mut project,
        &ops(json!([{
            "op": "snippet.insert", "screen": "login", "parent": "root",
            "snippet": "tab-bar", "id": "tabs"
        }])),
    )
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::DuplicateId);
    assert!(error.message.contains("tabs-row"), "{}", error.message);
    assert!(error.hint.unwrap().contains("--id"));
}

#[test]
fn snippet_insert_errors_name_screen_parent_and_snippet() {
    let (_d, mut project) = load_basic();
    let missing_parent = apply_ops(
        &mut project,
        &ops(json!([{
            "op": "snippet.insert", "screen": "login", "parent": "nope", "snippet": "toast"
        }])),
    )
    .unwrap_err();
    assert!(missing_parent.message.contains("nope"));
    let bad_snippet = apply_ops(
        &mut project,
        &ops(json!([{
            "op": "snippet.insert", "screen": "login", "parent": "root", "snippet": "nav"
        }])),
    )
    .unwrap_err();
    assert_eq!(bad_snippet.code, ErrorCode::InvalidValue);
    let bad_screen = apply_ops(
        &mut project,
        &ops(json!([{
            "op": "snippet.insert", "screen": "missing", "parent": "root", "snippet": "toast"
        }])),
    )
    .unwrap_err();
    assert!(bad_screen.message.contains("missing"));
}

#[test]
fn every_snippet_applies_validates_and_leaves_no_warning_in_basic() {
    let (_d, mut project) = load_basic();
    for name in snippets::names() {
        apply_ops(
            &mut project,
            &ops(json!([{
                "op": "snippet.insert", "screen": "login", "parent": "root", "snippet": name
            }])),
        )
        .unwrap_or_else(|e| panic!("{name}: {} {:?}", e.message, e.hint));
    }
    let snippet_findings: Vec<_> = validate(&project)
        .into_iter()
        .filter(|d| {
            snippets::names()
                .iter()
                .any(|n| d.at.as_deref().unwrap_or_default().contains(n))
        })
        .collect();
    assert!(snippet_findings.is_empty(), "{snippet_findings:#?}");
}

#[test]
fn parent_must_be_a_container() {
    let (_d, mut project) = load_basic();
    let error = apply_ops(
        &mut project,
        &ops(json!([{
            "op": "snippet.insert", "screen": "login", "parent": "title", "snippet": "toast"
        }])),
    )
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidValue);
    assert!(error.message.contains("title"), "{}", error.message);
    assert!(error.message.contains("text"), "{}", error.message);
    assert!(error.hint.unwrap().contains("frame"));
    assert!(
        project
            .screen("login")
            .unwrap()
            .root
            .find("toast")
            .is_none()
    );
}

#[test]
fn a_none_layout_parent_behaves_like_a_hand_written_node() {
    let (_d, mut project) = load_basic();
    apply_ops(
        &mut project,
        &ops(json!([
            {"op": "node.add", "screen": "login", "parent": "root",
             "node": {"id": "free", "type": "frame", "layout": {"mode": "none"}}},
            {"op": "snippet.insert", "screen": "login", "parent": "free", "snippet": "tab-bar"},
            {"op": "node.add", "screen": "login", "parent": "free",
             "node": {"id": "hand", "type": "frame", "layout": {"mode": "column"}, "safeArea": ["bottom"]}}
        ])),
    )
    .unwrap();
    let hand: Vec<_> = validate(&project)
        .into_iter()
        .filter(|d| d.at.as_deref().is_some_and(|at| at.starts_with("hand")))
        .collect();
    let snippet: Vec<_> = validate(&project)
        .into_iter()
        .filter(|d| d.at.as_deref().is_some_and(|at| at.starts_with("tab-bar")))
        .collect();
    assert_eq!(hand.len(), snippet.len());
}
