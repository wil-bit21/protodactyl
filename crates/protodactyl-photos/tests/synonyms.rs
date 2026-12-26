use protodactyl_photos::{all, guess_category};

#[test]
fn person_and_clothing_words_reach_their_category() {
    let cases = [
        ("user", "people"),
        ("person", "people"),
        ("customer", "people"),
        ("member", "people"),
        ("contact", "people"),
        ("selfie", "people"),
        ("clothes", "product"),
        ("apparel", "product"),
        ("garment", "product"),
        ("jacket", "product"),
        ("coat", "product"),
        ("hoodie", "product"),
        ("sweatshirt", "product"),
        ("pullover", "product"),
        ("tshirt", "product"),
        ("dress", "product"),
        ("jeans", "product"),
        ("trousers", "product"),
        ("boot", "product"),
        ("earbuds", "product"),
    ];
    let wrong: Vec<String> = cases
        .iter()
        .filter(|(word, category)| guess_category(word) != Some(*category))
        .map(|(word, _)| format!("{word}: {:?}", guess_category(word)))
        .collect();
    assert_eq!(wrong, Vec::<String>::new());
}

#[test]
fn synonyms_are_sorted_unique_and_never_a_tag_of_another_category() {
    let raw = include_str!("../data/synonyms.tsv");
    let mut previous = "";
    for line in raw.lines() {
        let (word, category) = line.split_once('\t').unwrap();
        assert!(word > previous, "{word} after {previous}");
        previous = word;
        for entry in all() {
            assert!(
                entry.category == category || !entry.tags.contains(&word),
                "{word} is a tag of {}",
                entry.id
            );
        }
    }
}

#[test]
fn the_set_holds_no_generated_photo() {
    assert_eq!(all().len(), 54);
    for entry in all() {
        assert!(!entry.title.ends_with("(generated)"), "{}", entry.id);
    }
}
