use protodactyl_icons::*;

const HEADER: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"24\" height=\"24\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"#000000\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\">";

#[test]
fn resolves_bare_prefixed_and_alias() {
    assert_eq!(resolve("search").unwrap().name, "search");
    assert_eq!(resolve("lucide:search").unwrap().name, "search");
    assert_eq!(resolve("home").unwrap().name, "house");
    assert!(resolve("nope-nope").is_none());
}

#[test]
fn search_ranks_exact_first() {
    assert_eq!(search("search", 5)[0], "search");
}

#[test]
fn search_finds_by_word_and_tag() {
    assert!(search("cart", 10).contains(&"shopping-cart"));
    let by_tag = search("pulse", 300);
    let activity = resolve("activity").unwrap();
    assert!(activity.tags.contains(&"pulse"));
    assert!(!activity.name.contains("pulse"));
    assert!(!activity.aliases.iter().any(|a| a.contains("pulse")));
    assert!(by_tag.contains(&"activity"));
}

#[test]
fn whole_word_ranks_above_prefix_and_prefix_above_tag() {
    let results = search("book", 400);
    let position = |name: &str| results.iter().position(|n| *n == name).unwrap();
    assert!(position("book-open") < position("bookmark"));
    let tag_only = results
        .iter()
        .position(|name| {
            let entry = resolve(name).unwrap();
            !entry.name.starts_with("book")
                && !entry.name.split('-').any(|w| w == "book")
                && entry.tags.contains(&"book")
        })
        .unwrap();
    assert!(position("bookmark") < tag_only);
}

#[test]
fn ties_are_alphabetical_within_a_rank() {
    let results = search("arrow", 400);
    let words: Vec<&str> = results
        .iter()
        .copied()
        .filter(|n| n.split('-').any(|w| w == "arrow"))
        .collect();
    assert!(words.len() > 10);
    assert!(words.windows(2).all(|w| w[0] < w[1]));
}

#[test]
fn non_exact_alias_hit_is_found() {
    assert!(search("alert", 400).contains(&"triangle-exclamation-point"));
}

#[test]
fn synonym_first_results_are_pinned() {
    let pins = [
        ("cart", "shopping-cart"),
        ("back", "chevron-left"),
        ("close", "x"),
        ("profile", "user"),
        ("notification", "bell"),
        ("login", "log-in"),
        ("email", "mail"),
        ("more", "ellipsis"),
        ("add", "plus"),
        ("home", "house"),
        ("search", "search"),
        ("settings", "settings"),
    ];
    for (query, first) in pins {
        assert_eq!(search(query, 5)[0], first, "{query}");
    }
}

fn synonym_rows() -> Vec<(&'static str, Vec<&'static str>)> {
    include_str!("../data/synonyms.tsv")
        .lines()
        .map(|line| {
            let (word, targets) = line.split_once('\t').unwrap();
            (word, targets.split(',').collect())
        })
        .collect()
}

#[test]
fn synonym_targets_all_exist() {
    let rows = synonym_rows();
    assert!(rows.len() > 40);
    for (word, targets) in rows {
        for target in targets {
            assert!(
                resolve(target).is_some_and(|e| e.name == target),
                "{word}: {target}"
            );
        }
    }
}

#[test]
fn synonym_words_are_not_aliases() {
    let rows = synonym_rows();
    assert!(rows.windows(2).all(|w| w[0].0 < w[1].0));
    for (word, _) in rows {
        let resolved = resolve(word);
        assert!(resolved.is_none_or(|entry| entry.name == word), "{word}");
    }
}

#[test]
fn exact_name_synonyms_list_name_then_targets() {
    assert_eq!(search("delete", 3)[..2], ["delete", "trash"]);
    assert_eq!(search("hamburger", 3)[..2], ["hamburger", "menu"]);
    assert_eq!(search("group", 3)[..2], ["group", "users"]);
    assert_eq!(
        search("forward", 4)[..3],
        ["forward", "chevron-right", "arrow-right"]
    );
    assert_eq!(search("person", 3)[..2], ["person", "user"]);
    assert_eq!(search("cog", 3)[..2], ["cog", "settings"]);
    assert_eq!(resolve("delete").unwrap().name, "delete");
    assert_eq!(closest("delete"), Some("delete"));
}

#[test]
fn synonyms_do_not_resolve() {
    assert!(resolve("close").is_none());
    assert!(resolve("lucide:close").is_none());
}

#[test]
fn no_icon_svg_contains_current_color() {
    for name in names() {
        assert!(
            !resolve(name).unwrap().svg().contains("currentColor"),
            "{name}"
        );
    }
}

#[test]
fn closest_suggests() {
    assert_eq!(closest("serch"), Some("search"));
    assert_eq!(closest("homee"), Some("house"));
    assert_eq!(closest("close"), Some("x"));
    assert_eq!(closest("Search"), Some("search"));
    assert_eq!(closest("lucide:serch"), Some("search"));
}

#[test]
fn closest_rejects_noise() {
    assert_eq!(closest(""), None);
    assert_eq!(closest("lucide:"), None);
    assert_eq!(closest("zz"), None);
    assert_eq!(closest("foo"), None);
}

#[test]
fn closest_limit_scales_with_length() {
    assert_eq!(closest("arxxx-down"), Some("arrow-down"));
    assert_eq!(closest("xyxxx-down"), None);
    assert_eq!(closest("sarch"), Some("search"));
    assert_eq!(closest("sxxch"), None);
    assert_eq!(closest("sxarch"), Some("search"));
}

#[test]
fn closest_two_edit_band_for_six_letters() {
    assert_eq!(closest("sxxrch"), Some("search"));
    assert_eq!(closest("sxxxch"), None);
}

#[test]
fn closest_counts_transposition_as_one_edit() {
    assert_eq!(closest("colse"), Some("x"));
    assert_eq!(closest("serach"), Some("search"));
}

#[test]
fn closest_matches_synonym_word_typos() {
    assert_eq!(closest("warnin"), Some("triangle-exclamation-point"));
    assert_eq!(closest("mesage"), Some("message-circle"));
    assert_eq!(closest("serch"), Some("search"));
}

#[test]
fn closest_tie_break_prefers_names_then_aliases_then_synonyms() {
    assert_eq!(closest("optios"), Some("option"));
    assert_eq!(closest("code2"), Some("code"));
}

#[test]
fn count_is_plausible() {
    assert!(count() >= 1400);
    assert_eq!(count(), names().len());
    assert!(!version().is_empty());
    assert!(license_text().contains("ISC"));
}

#[test]
fn count_matches_pinned_release() {
    assert_eq!(count(), 2199);
}

#[test]
fn version_and_hash_match_pin() {
    assert_eq!(version(), "1.94.0");
    assert_eq!(
        source_sha256(),
        "258a61148cc222e91aa882a40dbfd73016c9b582a25a70f5724fcc8d5a3c9184"
    );
}

#[test]
fn exact_alias_ranks_first() {
    assert_eq!(search("home", 5)[0], "house");
}

#[test]
fn search_limit_and_empty_query() {
    assert_eq!(search("a", 3).len(), 3);
    assert!(search("", 5).is_empty());
    assert!(search("zzzzqqq", 5).is_empty());
}

#[test]
fn search_is_case_insensitive_and_multi_word() {
    assert_eq!(search("Shopping Cart", 5)[0], "shopping-cart");
}

#[test]
fn names_are_sorted_and_unique() {
    let names = names();
    assert!(!names.is_empty());
    assert!(names.windows(2).all(|w| w[0] < w[1]));
}

#[test]
fn svg_wraps_body_with_black_stroke() {
    let svg = resolve("search").unwrap().svg();
    assert!(svg.starts_with(HEADER));
    assert!(svg.ends_with("</svg>"));
    assert!(!svg.contains("currentColor"));
}

#[test]
fn resolve_rejects_other_prefixes() {
    assert!(resolve("material:search").is_none());
    assert!(resolve("lucide:").is_none());
    assert!(resolve("").is_none());
    assert!(resolve("Search").is_none());
    assert_eq!(closest("Search"), Some("search"));
}

#[test]
fn license_has_both_texts() {
    assert!(license_text().contains("ISC"));
    assert!(license_text().contains("MIT"));
}

fn has_event_attribute(text: &str) -> bool {
    let bytes = text.as_bytes();
    (0..bytes.len()).any(|start| {
        if !bytes[start].is_ascii_whitespace() || !text[start + 1..].starts_with("on") {
            return false;
        }
        let rest = &text[start + 3..];
        let letters = rest.bytes().take_while(u8::is_ascii_alphabetic).count();
        rest[letters..].starts_with('=') || rest[letters..].trim_start().starts_with('=')
    })
}

#[test]
fn data_has_no_active_content() {
    let banned = [
        "<script",
        "<image",
        "<use",
        "<foreignobject",
        "<style",
        "href",
        "url(",
        "javascript:",
    ];
    let names = names();
    assert!(!names.is_empty());
    for name in names {
        let svg = resolve(name).unwrap().svg();
        let body = &svg[HEADER.len()..svg.len() - "</svg>".len()];
        let lowered = body.to_ascii_lowercase();
        for needle in banned {
            assert!(!lowered.contains(needle), "{name}: {needle}");
        }
        assert!(!has_event_attribute(&lowered), "{name}: event attribute");
    }
}

#[test]
fn event_attribute_detector_catches_handlers() {
    assert!(has_event_attribute("<path d=\"M0 0\" onload=\"x()\"/>"));
    assert!(has_event_attribute("<rect\nonclick = \"x\"/>"));
    assert!(!has_event_attribute(
        "<path d=\"M0 0\" stroke-linecap=\"round\"/>"
    ));
    assert!(!has_event_attribute("<circle cx=\"1\" r=\"2\"/>"));
}

#[test]
fn search_matches_report_the_match_kind() {
    let cart = search_matches("cart", 3);
    assert_eq!(cart[0], ("shopping-cart", Match::Synonym));
    let home = search_matches("home", 3);
    assert_eq!(home[0], ("house", Match::Alias));
    let exact = search_matches("search", 3);
    assert_eq!(exact[0], ("search", Match::Name));
    let pulse = search_matches("pulse", 300);
    assert!(pulse.contains(&("activity", Match::Tag)));
    let book = search_matches("book", 400);
    assert!(book.contains(&("book-open", Match::Word)));
    assert!(book.contains(&("bookmark", Match::Prefix)));
    let names: Vec<_> = search_matches("cart", 10)
        .into_iter()
        .map(|(n, _)| n)
        .collect();
    assert_eq!(names, search("cart", 10));
}
