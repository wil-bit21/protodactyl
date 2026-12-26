use std::collections::{BTreeMap, BTreeSet};

use protodactyl_model::{Node, PlatformForm, REFUSED_PATHS};
use protodactyl_ops::snippets::{self, Snippet};
use serde_json::{Value, json};

const DESCRIPTION: &str = "adaptive draws the iOS form on iOS and web devices and the Material 3 form on Android devices, decided when rendering; ios or android fix one form";

fn params(value: Value) -> BTreeMap<String, Value> {
    serde_json::from_value(value).unwrap()
}

fn expand(name: &str, id: &str, set: Value) -> Node {
    let snippet = snippets::get(name).unwrap();
    snippets::expand(&snippet, id, &params(set))
        .unwrap_or_else(|e| panic!("{name}: {} {:?}", e.message, e.hint))
}

fn adaptive() -> Vec<Snippet> {
    let found: Vec<Snippet> = snippets::names()
        .into_iter()
        .map(|name| snippets::get(name).unwrap())
        .filter(|snippet| {
            snippet
                .params
                .get("platform")
                .is_some_and(|def| def.choices.iter().any(|c| c == "adaptive"))
        })
        .collect();
    for name in ["tab-bar", "app-bar", "search-bar", "chip-row"] {
        assert!(found.iter().any(|s| s.name == name), "{name}");
    }
    found
}

fn child_ids(node: &Node, parent: &str) -> Vec<String> {
    node.find(parent)
        .unwrap()
        .children
        .iter()
        .map(|c| c.id.to_string())
        .collect()
}

#[test]
fn adaptive_snippets_describe_the_platform_param() {
    for snippet in adaptive() {
        let def = &snippet.params["platform"];
        assert_eq!(def.default, json!("adaptive"), "{}", snippet.name);
        assert_eq!(def.choices, ["adaptive", "ios", "android"]);
        assert_eq!(def.description, DESCRIPTION);
    }
}

#[test]
fn adaptive_ids_are_unique_per_file() {
    for snippet in adaptive() {
        let node = snippets::expand(&snippet, "it", &BTreeMap::new()).unwrap();
        let ids: Vec<String> = node.walk().map(|n| n.id.to_string()).collect();
        let unique: BTreeSet<&String> = ids.iter().collect();
        assert_eq!(unique.len(), ids.len(), "{}: {ids:?}", snippet.name);
        assert!(
            node.walk()
                .any(|n| n.platform.is_some() || !n.platform_set.is_empty()),
            "{} is the same on both platforms",
            snippet.name
        );
        for form in ["ios", "android"] {
            for n in expand(snippet.name, "it", json!({ "platform": form })).walk() {
                assert!(ids.contains(&n.id.to_string()), "{form} {}", n.id);
            }
        }
    }
}

#[test]
fn merge_is_order_stable() {
    for snippet in adaptive() {
        let text = || {
            let node = snippets::expand(&snippet, "it", &BTreeMap::new()).unwrap();
            serde_json::to_string(&node).unwrap()
        };
        assert_eq!(text(), text(), "{}", snippet.name);
    }
    let tabs = expand("tab-bar", "tabs", json!({}));
    assert_eq!(child_ids(&tabs, "tabs"), ["tabs-divider", "tabs-row"]);
    assert_eq!(
        tabs.find("tabs-divider").unwrap().platform,
        Some(PlatformForm::Ios)
    );
    assert_eq!(
        child_ids(&tabs, "tabs-item-2"),
        [
            "tabs-item-2-indicator",
            "tabs-item-2-icon",
            "tabs-item-2-label"
        ]
    );
    assert_eq!(
        tabs.find("tabs-item-2-indicator").unwrap().platform,
        Some(PlatformForm::Android)
    );
}

#[test]
fn shared_nodes_carry_only_the_paths_that_differ() {
    let tabs = expand("tab-bar", "tabs", json!({}));
    let row = tabs.find("tabs-row").unwrap();
    let set = row.platform_set_for(PlatformForm::Android).unwrap();
    assert_eq!(set.keys().collect::<Vec<_>>(), ["size.h"]);
    assert_eq!(set["size.h"], json!(80));
    assert!(row.platform_set_for(PlatformForm::Ios).is_none());
    for snippet in adaptive() {
        for node in snippets::expand(&snippet, "it", &BTreeMap::new())
            .unwrap()
            .walk()
        {
            for path in node.platform_set.values().flat_map(|set| set.keys()) {
                let first = path.split('.').next().unwrap();
                assert!(!REFUSED_PATHS.contains(&first), "{} {path}", node.id);
            }
        }
    }
}

#[test]
fn auto_icons_follow_the_form() {
    let icon = |set: Value, id: &str| {
        let bar = expand("app-bar", "bar", set);
        let node = bar.find(id).unwrap();
        let android = node
            .platform_set_for(PlatformForm::Android)
            .and_then(|set| set.get("src").cloned());
        (node.src.clone().unwrap(), android)
    };
    let both = |ios: &str, android: &str| (ios.to_string(), Some(json!(android)));
    assert_eq!(
        icon(json!({}), "bar-leading-icon"),
        both("chevron-left", "arrow-left")
    );
    assert_eq!(
        icon(json!({}), "bar-action-icon"),
        both("ellipsis", "ellipsis-vertical")
    );
    let one = |form: &str, id: &str| icon(json!({ "platform": form }), id);
    assert_eq!(one("ios", "bar-leading-icon").0, "chevron-left");
    assert_eq!(one("android", "bar-leading-icon").0, "arrow-left");
    assert_eq!(one("android", "bar-action-icon").0, "ellipsis-vertical");
    assert_eq!(
        icon(json!({ "leading": "x" }), "bar-leading-icon"),
        ("x".to_string(), None)
    );
    let snippet = snippets::get("list-row").unwrap();
    let error = snippets::expand(&snippet, "r", &params(json!({ "leading": "auto" }))).unwrap_err();
    assert!(error.message.contains("leading"), "{}", error.message);
}

#[test]
fn ios_and_android_params_expand_to_plain_nodes() {
    for snippet in adaptive() {
        for form in ["ios", "android"] {
            let node = expand(snippet.name, "it", json!({ "platform": form }));
            let text = serde_json::to_string(&node).unwrap();
            assert!(!text.contains("\"platform"), "{} {form}", snippet.name);
        }
    }
}
