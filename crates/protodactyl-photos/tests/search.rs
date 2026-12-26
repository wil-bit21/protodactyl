use protodactyl_photos::{PhotoEntry, all, notice, notice_in, search, search_in};

fn mk(
    id: &'static str,
    category: &'static str,
    tags: &[&'static str],
    title: &'static str,
) -> PhotoEntry {
    PhotoEntry {
        id,
        category,
        tags: tags.to_vec(),
        title,
        width: 512,
        height: 384,
        sha256: "",
    }
}

fn ids(index: &[PhotoEntry], query: &str, category: Option<&str>) -> Vec<&'static str> {
    search_in(index, query, category, 10)
        .iter()
        .map(|entry| entry.id)
        .collect()
}

fn synthetic() -> Vec<PhotoEntry> {
    vec![
        mk("food-01", "food", &["ramen", "bowl"], "Noodle soup"),
        mk("food-02", "food", &["salad", "plate"], "A ramen shop menu"),
        mk("food-03", "food", &["salad", "bowl"], "Greens"),
        mk("place-01", "place", &["street", "food"], "Crossing"),
    ]
}

#[test]
fn photo_prefix_and_exact_id_rank_first() {
    let index = synthetic();
    assert_eq!(ids(&index, "photo:food-03", None)[0], "food-03");
    assert_eq!(ids(&index, "PHOTO:Food-03", None)[0], "food-03");
    assert_eq!(ids(&index, "  photo:place-01 ", None), vec!["place-01"]);
    assert_eq!(ids(&index, "photo:food-03 ramen", None)[0], "food-03");
    assert_eq!(search("photo:food-03", None, 3)[0].id, "food-03");
}

#[test]
fn category_slash_words_searches_within_the_category() {
    let index = synthetic();
    assert_eq!(ids(&index, "food/salad", None), vec!["food-02", "food-03"]);
    assert_eq!(
        ids(&index, "photo:food/salad", None),
        vec!["food-02", "food-03"]
    );
    assert_eq!(ids(&index, "place/food", None), vec!["place-01"]);
    assert_eq!(
        ids(&index, "food/salad bowl", None),
        vec!["food-03", "food-01", "food-02"]
    );
    assert_eq!(
        ids(&index, "food/salad", Some("food")),
        vec!["food-02", "food-03"]
    );
    assert!(ids(&index, "food/salad", Some("place")).is_empty());
    assert_eq!(
        ids(&index, "food/", None),
        vec!["food-01", "food-02", "food-03"]
    );
    assert!(
        search("food/ramen", None, 10)
            .iter()
            .all(|entry| entry.category == "food")
    );
    assert!(!search("food/ramen", None, 10).is_empty());
}

#[test]
fn plural_tag_ranks_as_a_tag() {
    let index = vec![
        mk("food-01", "food", &["tray"], "Burgers on a tray"),
        mk("food-02", "food", &["burger"], "Lunch"),
    ];
    assert_eq!(ids(&index, "burgers", None), vec!["food-02", "food-01"]);
    assert_eq!(ids(&index, "burger", None), vec!["food-02"]);
}

#[test]
fn plural_synonym_reaches_its_category() {
    let index = synthetic();
    assert_eq!(
        ids(&index, "burgers", None),
        vec!["food-01", "food-02", "food-03"]
    );
    let real = search("burgers", None, 10);
    assert!(!real.is_empty());
    assert!(real.iter().any(|entry| entry.category == "food"));
}

fn people_ids() -> Vec<&'static str> {
    let mut ids: Vec<&str> = all()
        .iter()
        .filter(|entry| entry.category == "people")
        .map(|entry| entry.id)
        .collect();
    ids.sort();
    ids
}

#[test]
fn avatar_words_list_exactly_the_people_photos_at_any_limit() {
    let expected = people_ids();
    assert!(expected.len() >= 4);
    for word in [
        "avatar", "user", "face", "portrait", "headshot", "profile", "avatars",
    ] {
        let found: Vec<&str> = search(word, None, 500).iter().map(|e| e.id).collect();
        assert_eq!(found, expected, "{word}");
        let few: Vec<&str> = search(word, None, 3).iter().map(|e| e.id).collect();
        assert_eq!(few, expected[..3], "{word}");
    }
}

#[test]
fn woman_and_man_list_only_photos_with_that_tag() {
    let index = vec![
        mk(
            "people-01",
            "people",
            &["hand", "coffee"],
            "Hand with a cup",
        ),
        mk(
            "people-02",
            "people",
            &["portrait", "woman"],
            "Smiling woman",
        ),
        mk("people-03", "people", &["portrait", "man"], "Bearded man"),
        mk(
            "people-04",
            "people",
            &["portrait", "woman"],
            "Woman reading",
        ),
    ];
    assert_eq!(ids(&index, "woman", None), vec!["people-02", "people-04"]);
    assert_eq!(ids(&index, "man", None), vec!["people-03"]);
    for tag in ["woman", "man"] {
        assert!(
            search(tag, None, 500).iter().all(|e| e.tags.contains(&tag)),
            "{tag}"
        );
    }
}

#[test]
fn team_staff_and_adult_list_the_people_photos() {
    let expected = people_ids();
    for word in ["team", "staff", "adult"] {
        let found: Vec<&str> = search(word, None, 500).iter().map(|e| e.id).collect();
        assert_eq!(found, expected, "{word}");
    }
}

#[test]
fn more_matched_words_rank_first_then_id() {
    let index = synthetic();
    assert_eq!(
        ids(&index, "salad bowl", None),
        vec!["food-03", "food-01", "food-02"]
    );
    assert_eq!(
        ids(&index, "ramen bowl plate", None),
        vec!["food-01", "food-02", "food-03"]
    );
}

#[test]
fn notice_parses_every_photo() {
    for entry in all() {
        let found = notice(entry.id).unwrap_or_else(|| panic!("no notice for {}", entry.id));
        assert!(!found.author.is_empty(), "{}", entry.id);
        assert!(!found.source.is_empty(), "{}", entry.id);
        assert!(!found.licence.is_empty(), "{}", entry.id);
        assert!(!found.retrieved.is_empty(), "{}", entry.id);
    }
    assert!(notice("food-9999").is_none());
    assert!(notice("").is_none());
}

#[test]
fn notice_parser_does_not_assume_a_url_source() {
    let text = "food-01  First\r\nAuthor: A One\r\nSource: generated with a model, prompt on file\r\nLicence: CC0 1.0\r\nRetrieved: 2026-12-25\r\n\r\nfood-02  Second (generated)\nAuthor: B\nSource: n/a\nLicence: CC0\nRetrieved: 2026-12-26\n";
    let first = notice_in(text, "food-01").unwrap();
    assert_eq!(first.author, "A One");
    assert_eq!(first.source, "generated with a model, prompt on file");
    assert_eq!(first.licence, "CC0 1.0");
    assert_eq!(first.retrieved, "2026-12-25");
    let second = notice_in(text, "food-02").unwrap();
    assert_eq!(second.author, "B");
    assert_eq!(second.retrieved, "2026-12-26");
    assert!(notice_in(text, "food-0").is_none());
    assert!(notice_in(text, "food-03").is_none());
}
