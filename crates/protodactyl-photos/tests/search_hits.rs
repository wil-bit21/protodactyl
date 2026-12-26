use protodactyl_photos::{MatchKind, PhotoEntry, lead_tag, search_hits_in, search_in};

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

fn people() -> Vec<PhotoEntry> {
    vec![
        mk(
            "people-01",
            "people",
            &["hand", "coffee"],
            "Hand with a cup",
        ),
        mk(
            "people-02",
            "people",
            &["portrait", "user"],
            "Smiling woman",
        ),
        mk("people-03", "people", &["silhouette"], "Figure at sunset"),
        mk("people-04", "people", &["portrait", "face"], "Bearded man"),
    ]
}

fn ids(index: &[PhotoEntry], query: &str) -> Vec<&'static str> {
    search_in(index, query, None, 10)
        .iter()
        .map(|entry| entry.id)
        .collect()
}

#[test]
fn a_synonym_is_a_stand_in_only_when_no_photo_carries_the_word_as_a_tag() {
    let index = people();
    assert_eq!(ids(&index, "user"), vec!["people-02"]);
    assert_eq!(ids(&index, "face"), vec!["people-04"]);
    assert_eq!(
        ids(&index, "customer"),
        vec!["people-02", "people-04", "people-01", "people-03"]
    );
}

#[test]
fn a_category_stand_in_lists_the_lead_tag_photos_first() {
    assert_eq!(lead_tag("people"), Some("portrait"));
    assert_eq!(lead_tag("food"), None);
    let index = people();
    assert_eq!(
        ids(&index, "team"),
        vec!["people-02", "people-04", "people-01", "people-03"]
    );
}

#[test]
fn hits_say_how_each_photo_matched() {
    let index = vec![
        mk("food-01", "food", &["ramen", "bowl"], "Noodle soup"),
        mk("food-02", "food", &["salad"], "A ramen shop menu"),
        mk("food-03", "food", &["salad"], "Greens"),
        mk("place-01", "place", &["street", "food"], "Crossing"),
    ];
    let kinds = |query: &str| -> Vec<(&str, MatchKind)> {
        search_hits_in(&index, query, None)
            .iter()
            .map(|hit| (hit.entry.id, hit.kind))
            .collect()
    };
    assert_eq!(
        kinds("ramen"),
        vec![("food-01", MatchKind::Tag), ("food-02", MatchKind::Title)]
    );
    assert_eq!(
        kinds("food"),
        vec![
            ("place-01", MatchKind::Tag),
            ("food-01", MatchKind::Category),
            ("food-02", MatchKind::Category),
            ("food-03", MatchKind::Category),
        ]
    );
    assert_eq!(kinds("photo:food-03")[0], ("food-03", MatchKind::Id));
    assert_eq!(
        kinds("pizza"),
        vec![
            ("food-01", MatchKind::Category),
            ("food-02", MatchKind::Category),
            ("food-03", MatchKind::Category),
        ]
    );
    assert!(kinds("zzzq").is_empty());
    assert_eq!(MatchKind::Id.as_str(), "id");
    assert_eq!(MatchKind::Tag.as_str(), "tag");
    assert_eq!(MatchKind::Title.as_str(), "title");
    assert_eq!(MatchKind::Category.as_str(), "category");
    assert_eq!(search_hits_in(&index, "food", None).len(), 4);
}
