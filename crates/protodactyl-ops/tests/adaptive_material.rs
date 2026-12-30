use std::collections::BTreeMap;

use protodactyl_model::photos::index as photo_index;
use protodactyl_model::{ErrorCode, Node};
use protodactyl_ops::snippets;
use serde_json::{Value, json};

fn params(value: Value) -> BTreeMap<String, Value> {
    serde_json::from_value(value).unwrap()
}

fn image_src(set: Value) -> String {
    let card = snippets::get("card").unwrap();
    let node: Node = snippets::expand(&card, "card", &params(set)).unwrap();
    node.find("card-image").unwrap().src.clone().unwrap()
}

#[test]
fn slug_lookup_rules() {
    for (title, slug) in [
        ("Smash Burger", "smash-burger"),
        ("  Ramen -- Bowl!  ", "ramen-bowl"),
        ("Ça va?", "a-va"),
        ("No. 5 & Co", "no-5-co"),
        ("{slug.meta}", "slug-meta"),
    ] {
        assert_eq!(
            image_src(json!({ "title": title })),
            format!("photo:food/{slug}"),
            "{title}"
        );
    }
    let long = image_src(json!({ "title": "ab ".repeat(40) }));
    let seed = long.strip_prefix("photo:food/").unwrap();
    assert!(seed.len() <= 64 && !seed.ends_with('-'), "{seed}");
    assert!(seed.len() >= 62, "{seed}");
    let given = image_src(json!({ "title": "", "seed": "{slug.title}" }));
    assert_eq!(given, "photo:food/{slug.title}");
}

#[test]
fn a_title_without_letters_or_digits_needs_a_seed() {
    let card = snippets::get("card").unwrap();
    for title in ["", "寿司", "!?"] {
        let error =
            snippets::expand(&card, "card", &params(json!({ "title": title }))).unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidValue);
        assert!(error.message.contains("\"title\""), "{}", error.message);
        let hint = error.hint.unwrap();
        assert!(hint.contains("seed="), "{hint}");
        assert_eq!(
            image_src(json!({ "title": title, "seed": "sushi" })),
            "photo:food/sushi"
        );
    }
}

#[test]
fn all_snippets_offer_adaptive() {
    let mut offered = 0;
    for name in snippets::names() {
        let snippet = snippets::get(name).unwrap();
        if ["skeleton", "skeleton-list", "status-pad"].contains(&name) {
            assert!(!snippet.params.contains_key("platform"), "{name}");
            continue;
        }
        let def = &snippet.params["platform"];
        assert_eq!(def.default, json!("adaptive"), "{name}");
        assert_eq!(def.choices, ["adaptive", "ios", "android"], "{name}");
        offered += 1;
    }
    assert_eq!(offered, 12);
}

#[test]
fn card_category_lists_every_photo_category() {
    let card = snippets::get("card").unwrap();
    let mut expected: Vec<String> = photo_index::categories()
        .into_iter()
        .map(str::to_string)
        .collect();
    expected.push("none".to_string());
    let def = &card.params["category"];
    assert_eq!(def.choices, expected);
    assert_eq!(def.default, json!("food"));
    for category in &def.choices {
        let src = image_src(json!({ "category": category }));
        let wanted = match category.as_str() {
            "none" => "placeholder:miso-ramen".to_string(),
            other => format!("photo:{other}/miso-ramen"),
        };
        assert_eq!(src, wanted);
    }
}

#[test]
fn a_placeholder_card_takes_any_title_as_its_seed() {
    let src = |title: &str| image_src(json!({ "title": title, "category": "none" }));
    assert_eq!(src("寿司"), "placeholder:寿司");
    assert_eq!(src("Smash Burger"), "placeholder:smash-burger");
    let long = src(&"寿".repeat(80));
    assert_eq!(long, format!("placeholder:{}", "寿".repeat(64)));
    let card = snippets::get("card").unwrap();
    let empty = params(json!({ "title": "", "category": "none" }));
    let error = snippets::expand(&card, "card", &empty).unwrap_err();
    assert!(error.message.contains("\"title\""), "{}", error.message);
}
