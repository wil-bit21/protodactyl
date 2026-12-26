use std::collections::BTreeSet;

use protodactyl_model::photos::{
    PhotoAllocator, PhotoRequest, fnv1a64, parse_photo_src, preferred,
};
use protodactyl_photos::{PhotoEntry, all};

fn entry(id: &'static str, category: &'static str, tags: &[&'static str]) -> PhotoEntry {
    PhotoEntry {
        id,
        category,
        tags: tags.to_vec(),
        title: "Synthetic",
        width: 512,
        height: 384,
        sha256: "",
    }
}

const PORTRAIT_IDS: [&str; 12] = [
    "people-07",
    "people-08",
    "people-09",
    "people-10",
    "people-11",
    "people-12",
    "people-13",
    "people-14",
    "people-15",
    "people-16",
    "people-17",
    "people-18",
];

fn with_portraits() -> Vec<PhotoEntry> {
    let mut index = vec![
        entry("people-01", "people", &["hands", "coffee", "cup"]),
        entry("people-02", "people", &["hand", "keyboard"]),
        entry("people-03", "people", &["silhouette", "sunset"]),
        entry("people-04", "people", &["beach", "figure"]),
        entry("people-05", "people", &["hand", "pumpkin"]),
        entry("people-06", "people", &["hand", "flowers"]),
        entry("food-01", "food", &["ramen", "bowl"]),
        entry("food-02", "food", &["salad", "portrait"]),
    ];
    for (at, id) in PORTRAIT_IDS.iter().enumerate() {
        let tags: &[&'static str] = if at % 2 == 0 {
            &["portrait", "avatar", "woman"]
        } else {
            &["portrait", "avatar", "man"]
        };
        index.push(entry(id, "people", tags));
    }
    index
}

fn is_portrait(id: &str) -> bool {
    PORTRAIT_IDS.contains(&id)
}

fn hashed<'a>(index: &'a [PhotoEntry], category: &str, seed: &str) -> &'a str {
    let mut entries: Vec<&PhotoEntry> = index
        .iter()
        .filter(|entry| entry.category == category)
        .collect();
    entries.sort_by(|a, b| a.id.cmp(b.id));
    entries[(fnv1a64(seed.as_bytes()) % entries.len() as u64) as usize].id
}

#[test]
fn seeds_that_match_no_tag_reach_a_portrait() {
    let index = with_portraits();
    for seed in [
        "maria", "customer", "avatar1", "user1", "jo-smith", "team", "john", "sarah",
    ] {
        let entry = preferred(&index, "people", seed).unwrap();
        assert!(is_portrait(entry.id), "{seed} gave {}", entry.id);
    }
}

#[test]
fn without_a_portrait_in_the_set_an_unmatched_seed_hashes_over_the_whole_category() {
    assert!(
        all()
            .iter()
            .all(|entry| entry.category != "people" || !entry.tags.contains(&"portrait"))
    );
    for seed in ["maria", "customer", "avatar1", "user1", "jo-smith", "team"] {
        assert_eq!(
            preferred(all(), "people", seed).unwrap().id,
            hashed(all(), "people", seed),
            "{seed}"
        );
    }
    let no_portraits: Vec<PhotoEntry> = with_portraits()
        .into_iter()
        .filter(|entry| !is_portrait(entry.id))
        .collect();
    for seed in ["maria", "avatar1"] {
        assert_eq!(
            preferred(&no_portraits, "people", seed).unwrap().id,
            hashed(&no_portraits, "people", seed),
            "{seed}"
        );
    }
}

#[test]
fn matching_seeds_still_reach_what_they_matched() {
    let hands = preferred(all(), "people", "hands").unwrap();
    assert!(
        hands.tags.contains(&"hands") || hands.tags.contains(&"hand"),
        "{}",
        hands.id
    );
    assert_eq!(hands.id, "people-02");
    let coffee = preferred(all(), "people", "coffee").unwrap();
    assert!(coffee.tags.contains(&"coffee"), "{}", coffee.id);
    let index = with_portraits();
    assert_eq!(
        preferred(&index, "people", "hands").unwrap().id,
        "people-02"
    );
    assert_eq!(
        preferred(&index, "people", "coffee").unwrap().id,
        "people-01"
    );
    let avatar = preferred(&index, "people", "avatar-3").unwrap();
    assert!(is_portrait(avatar.id));
}

#[test]
fn other_categories_keep_hashing_over_the_whole_category() {
    for (category, seed) in [("food", "zzzqq"), ("place", "qqq"), ("nature", "xyzzy")] {
        assert_eq!(
            preferred(all(), category, seed).unwrap().id,
            hashed(all(), category, seed)
        );
    }
    let index = with_portraits();
    assert_eq!(
        preferred(&index, "food", "zzzqq").unwrap().id,
        hashed(&index, "food", "zzzqq")
    );
}

#[test]
fn twelve_unmatched_seeds_on_one_screen_get_twelve_portraits() {
    let seeds = [
        "maria", "customer", "avatar1", "user1", "jo-smith", "sam", "priya", "alex", "lee", "kim",
        "dana", "omar",
    ];
    let index = with_portraits();
    let mut allocator = PhotoAllocator::new(&index);
    let mut seen = BTreeSet::new();
    for seed in seeds {
        let id = allocator
            .pick(&PhotoRequest::Seeded {
                category: "people".to_string(),
                seed: seed.to_string(),
            })
            .unwrap();
        assert!(is_portrait(id), "{seed} gave {id}");
        seen.insert(id);
    }
    assert_eq!(seen.len(), 12);
}

#[test]
fn a_capitalised_numbered_word_still_gets_a_suggestion() {
    let hint = |src: &str| parse_photo_src(all(), src).unwrap_err().hint.unwrap();
    assert!(hint("photo:Avatar-2").contains("did you mean photo:people/avatar-2?"));
    assert!(hint("photo:Food-01").contains("did you mean photo:food-01?"));
}

#[test]
fn a_hint_without_a_suggestion_separates_the_search_command() {
    let hint = |src: &str| parse_photo_src(all(), src).unwrap_err().hint.unwrap();
    assert!(
        hint("photo:zzzz").ends_with("; or run protodactyl photo search zzzz"),
        "{}",
        hint("photo:zzzz")
    );
    assert!(hint("photo:ramen").ends_with("? or run protodactyl photo search ramen"));
}

#[test]
fn a_hint_keeps_the_seed_the_agent_wrote() {
    let hint = |src: &str| parse_photo_src(all(), src).unwrap_err().hint.unwrap();
    assert!(hint("photo:avatar-1").contains("did you mean photo:people/avatar-1?"));
    assert!(hint("photo:user-3").contains("did you mean photo:people/user-3?"));
    assert!(hint("photo:ramen").contains("did you mean photo:food/ramen?"));
    assert!(hint("photo:user/jo").contains("did you mean photo:people/user/jo?"));
}
