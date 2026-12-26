use std::collections::BTreeMap;
use std::path::PathBuf;

use protodactyl_photos::{
    CATEGORIES, PhotoEntry, all, bytes, categories, get, guess_category, notices, search, search_in,
};
use sha2::{Digest, Sha256};

fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data")
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn photo_file(id: &str) -> Vec<u8> {
    std::fs::read(data_dir().join("photos").join(format!("{id}.webp"))).unwrap()
}

#[test]
fn index_matches_files() {
    assert!(!all().is_empty());
    for entry in all() {
        let file = photo_file(entry.id);
        assert_eq!(hex(&Sha256::digest(&file)), entry.sha256, "{}", entry.id);
        assert_eq!((entry.width, entry.height), (512, 384), "{}", entry.id);
    }
    let on_disk = std::fs::read_dir(data_dir().join("photos"))
        .unwrap()
        .count();
    assert_eq!(on_disk, all().len());
}

#[test]
fn index_is_sorted_and_get_finds_entries() {
    let ids: Vec<&str> = all().iter().map(|e| e.id).collect();
    let mut sorted = ids.clone();
    sorted.sort();
    assert_eq!(ids, sorted);
    assert_eq!(get("food-03").unwrap().category, "food");
    assert!(get("food-99").is_none());
    assert!(get("").is_none());
}

#[test]
fn set_fits_size_budget() {
    let mut total = 0usize;
    for entry in all() {
        let size = photo_file(entry.id).len();
        assert!(size <= 57_344, "{} is {size} bytes", entry.id);
        total += size;
    }
    assert!(total <= 3_145_728, "set is {total} bytes");
}

#[test]
fn ids_are_contiguous_per_category() {
    let mut by_category: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for entry in all() {
        by_category
            .entry(entry.category)
            .or_default()
            .push(entry.id);
    }
    for (category, ids) in by_category {
        let expected: Vec<String> = (1..=ids.len())
            .map(|n| format!("{category}-{n:02}"))
            .collect();
        assert_eq!(ids, expected, "{category}");
    }
}

#[test]
fn categories_are_known_and_non_empty() {
    for entry in all() {
        assert!(CATEGORIES.contains(&entry.category), "{}", entry.id);
        assert!((3..=8).contains(&entry.tags.len()), "{}", entry.id);
        for tag in &entry.tags {
            assert_eq!(*tag, tag.to_lowercase(), "{}", entry.id);
        }
        assert!(!entry.title.is_empty());
    }
    let listed = categories();
    assert!(!listed.is_empty());
    for category in &listed {
        assert!(all().iter().any(|e| e.category == *category), "{category}");
    }
    let order: Vec<&str> = CATEGORIES
        .iter()
        .copied()
        .filter(|c| listed.contains(c))
        .collect();
    assert_eq!(listed, order);
}

#[test]
fn notices_cover_every_photo() {
    let text = notices();
    for banned in [["fig", "ma"].concat(), ["mock", "ee"].concat()] {
        assert!(!text.to_lowercase().contains(&banned));
    }
    let blocks: Vec<&str> = text.split("\n\n").collect();
    for entry in all() {
        let block = blocks
            .iter()
            .find(|block| block.starts_with(&format!("{}  ", entry.id)))
            .unwrap_or_else(|| panic!("{} has no notice", entry.id));
        assert!(block.contains(entry.title), "{}", entry.id);
        for label in ["Author: ", "Source: ", "Licence: ", "Retrieved: "] {
            let value = block
                .lines()
                .find_map(|line| line.strip_prefix(label))
                .unwrap_or_else(|| panic!("{} lacks {label}", entry.id));
            assert!(!value.trim().is_empty(), "{} {label}", entry.id);
        }
    }
}

#[test]
fn sources_record_is_complete() {
    let raw = std::fs::read_to_string(data_dir().join("sources.json")).unwrap();
    let records: Vec<serde_json::Value> = serde_json::from_str(&raw).unwrap();
    assert_eq!(records.len(), all().len());
    let licences = ["CC0-1.0", "PD-self", "PD-USGov"];
    let mut page_prefixes: Vec<String> = [
        "commons.wikimedia.org",
        "collections.si.edu",
        "www.si.edu",
        "collection.cooperhewitt.org",
        "www.metmuseum.org",
        "www.artic.edu",
        "www.rijksmuseum.nl",
        "www.usda.gov",
        "www.nps.gov",
        "npgallery.nps.gov",
        "digitalmedia.fws.gov",
        "www.noaa.gov",
        "images.nasa.gov",
    ]
    .iter()
    .map(|host| format!("https://{host}/"))
    .collect();
    page_prefixes.push("https://www.flickr.com/photos/usdagov/".to_string());
    let mut file_prefixes = page_prefixes.clone();
    file_prefixes.push("https://upload.wikimedia.org/wikipedia/commons/".to_string());
    let mut seen = std::collections::BTreeSet::new();
    let checks = [
        "no-logos",
        "no-text",
        "no-flags",
        "no-sensitive",
        "no-faces",
        "no-children",
        "no-landmark",
        "technical",
    ];
    for record in &records {
        let id = record["id"].as_str().unwrap();
        assert!(seen.insert(id.to_string()), "{id} appears twice");
        let entry = get(id).unwrap_or_else(|| panic!("{id} not in the index"));
        assert_eq!(record["category"], entry.category, "{id}");
        assert_eq!(record["title"], entry.title, "{id}");
        let tags: Vec<&str> = record["tags"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t.as_str().unwrap())
            .collect();
        assert_eq!(tags, entry.tags, "{id}");
        let licence = record["licence"].as_str().unwrap();
        assert!(licences.contains(&licence), "{id}: {licence}");
        for (field, prefixes) in [("sourcePage", &page_prefixes), ("fileUrl", &file_prefixes)] {
            let url = record[field].as_str().unwrap();
            assert!(
                prefixes
                    .iter()
                    .any(|prefix| url.starts_with(prefix.as_str())),
                "{id}: {field} {url}"
            );
        }
        assert_eq!(record["bundledSha256"], entry.sha256, "{id}");
        for field in ["author", "licenceEvidence", "retrieved", "originalSha256"] {
            assert!(
                !record[field].as_str().unwrap_or("").is_empty(),
                "{id}: {field}"
            );
        }
        let listed: Vec<&str> = record["review"]["checks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c.as_str().unwrap())
            .collect();
        assert_eq!(listed, checks, "{id}");
        if let Some(remarks) = record["review"].get("remarks") {
            for remark in remarks.as_array().unwrap() {
                assert!(!remark.as_str().unwrap_or("").trim().is_empty(), "{id}");
            }
        }
    }
    let index_ids: std::collections::BTreeSet<String> =
        all().iter().map(|e| e.id.to_string()).collect();
    assert_eq!(seen, index_ids);
}

fn synthetic() -> Vec<PhotoEntry> {
    let mk = |id: &'static str, category: &'static str, tags: &[&'static str], title| PhotoEntry {
        id,
        category,
        tags: tags.to_vec(),
        title,
        width: 512,
        height: 384,
        sha256: "",
    };
    vec![
        mk("food-01", "food", &["ramen", "bowl"], "Noodle soup"),
        mk("food-02", "food", &["salad", "plate"], "A ramen shop menu"),
        mk("food-03", "food", &["salad", "bowl"], "Greens"),
        mk("place-01", "place", &["street", "food"], "Crossing"),
    ]
}

#[test]
fn search_ranks_exact_tag_first() {
    let index = synthetic();
    let ids = |q: &str| -> Vec<&str> {
        search_in(&index, q, None, 10)
            .iter()
            .map(|e| e.id)
            .collect()
    };
    assert_eq!(ids("ramen"), vec!["food-01", "food-02"]);
    assert_eq!(
        ids("food-03 salad"),
        vec!["food-03", "food-02", "place-01", "food-01"]
    );
    assert_eq!(
        ids("food"),
        vec!["place-01", "food-01", "food-02", "food-03"]
    );
    assert_eq!(ids("bowl salad"), vec!["food-03", "food-01", "food-02"]);
    assert_eq!(ids("greens"), vec!["food-03"]);
    assert!(ids("").is_empty());
    assert!(ids("zzz").is_empty());
    let limited = search_in(&index, "food", None, 2);
    assert_eq!(limited.len(), 2);
    let filtered: Vec<&str> = search_in(&index, "food", Some("place"), 10)
        .iter()
        .map(|e| e.id)
        .collect();
    assert_eq!(filtered, vec!["place-01"]);

    let real = search("ramen", None, 10);
    assert_eq!(real[0].id, "food-01");
    assert_eq!(real[1].id, "food-02");
    assert_eq!(search("food-03", None, 3)[0].id, "food-03");
    assert_eq!(search("noodle", None, 3)[0].category, "food");
    assert!(search("sofa", Some("food"), 10).is_empty());
}

#[test]
fn guess_category_uses_synonyms() {
    assert_eq!(guess_category("noodle"), Some("food"));
    assert_eq!(guess_category("sofa"), Some("interior"));
    assert_eq!(guess_category("Burger"), Some("food"));
    assert_eq!(guess_category("ramen"), Some("food"));
    assert_eq!(guess_category("food"), Some("food"));
    assert_eq!(guess_category("waterfalls"), Some("nature"));
    assert_eq!(guess_category("xyzzy"), None);
    assert_eq!(guess_category(""), None);
}

#[cfg(feature = "bytes")]
#[test]
fn bytes_present_with_feature() {
    for entry in all() {
        let served = bytes(entry.id).unwrap_or_else(|| panic!("{} has no bytes", entry.id));
        assert_eq!(served, photo_file(entry.id).as_slice(), "{}", entry.id);
        assert_eq!(hex(&Sha256::digest(served)), entry.sha256, "{}", entry.id);
    }
    assert!(bytes("food-99").is_none());
    assert!(bytes("").is_none());
}

#[cfg(not(feature = "bytes"))]
#[test]
fn bytes_absent_without_feature() {
    for entry in all() {
        assert!(bytes(entry.id).is_none());
    }
}

#[test]
fn plural_rule_works_both_ways_and_guards_short_words() {
    use protodactyl_photos::word_matches_tag;
    for (word, tag) in [
        ("eggs", "egg"),
        ("egg", "eggs"),
        ("cups", "cup"),
        ("cup", "cups"),
        ("burgers", "burger"),
        ("burger", "burgers"),
        ("tacos", "tacos"),
    ] {
        assert!(word_matches_tag(word, tag), "{word} {tag}");
    }
    for (word, tag) in [
        ("bus", "bu"),
        ("bu", "bus"),
        ("gas", "ga"),
        ("as", "a"),
        ("a", "as"),
        ("cat", "dog"),
        ("eggs", "eg"),
        ("eggss", "egg"),
    ] {
        assert!(!word_matches_tag(word, tag), "{word} {tag}");
    }
}
