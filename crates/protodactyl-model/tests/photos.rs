use std::collections::BTreeMap;

use protodactyl_model::photos::{
    PHOTO_PREFIX, PhotoAllocator, PhotoRequest, allocate, fnv1a64, parse_photo_src, photo_key,
    preferred,
};
use protodactyl_model::validate::DiagCode;
use protodactyl_model::{
    ImageFit, NodeKind, ResolvedNode, ResolvedPaint, ResolvedSize, SizeSpec, TextAlign,
    TextOverflow,
};
use protodactyl_photos::PhotoEntry;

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

fn index() -> Vec<PhotoEntry> {
    vec![
        entry("food-01", "food", &["ramen", "noodles", "bowl", "soup"]),
        entry("food-02", "food", &["ramen", "miso", "bowl"]),
        entry("food-03", "food", &["tacos", "tortilla", "plate"]),
        entry("food-04", "food", &["tacos", "street", "tray"]),
        entry("food-05", "food", &["salad", "bowl", "lunch"]),
        entry("food-06", "food", &["burger", "fries", "diner"]),
        entry("food-07", "food", &["pizza", "cheese", "oven"]),
        entry("food-08", "food", &["sushi", "rice", "fish"]),
        entry("food-09", "food", &["cake", "dessert", "plate"]),
        entry("food-10", "food", &["coffee", "cup", "cafe"]),
        entry("place-01", "place", &["street", "city", "alley"]),
        entry("place-02", "place", &["park", "path", "trees"]),
        entry("place-03", "place", &["station", "platform", "railway"]),
    ]
}

fn food_only() -> Vec<PhotoEntry> {
    index()
        .into_iter()
        .filter(|e| e.category == "food")
        .collect()
}

fn node(id: &str, kind: NodeKind, src: Option<&str>, children: Vec<ResolvedNode>) -> ResolvedNode {
    ResolvedNode {
        id: id.to_string(),
        kind,
        name: None,
        role: None,
        visible: true,
        opacity: 1.0,
        text: None,
        text_style: None,
        text_align: TextAlign::Left,
        max_lines: None,
        overflow: TextOverflow::Clip,
        text_decoration: None,
        fit: None,
        layout: None,
        size: ResolvedSize {
            w: SizeSpec::Hug,
            h: SizeSpec::Hug,
            min_w: None,
            max_w: None,
            min_h: None,
            max_h: None,
        },
        position: None,
        constraints: None,
        fill: None,
        stroke: None,
        radius: [0.0; 4],
        effects: Vec::new(),
        clip: false,
        scroll: None,
        src: src.map(str::to_string),
        component: None,
        variant: BTreeMap::new(),
        compare: None,
        motion: None,
        tokens: BTreeMap::new(),
        props: BTreeMap::new(),
        notes: None,
        platform: None,
        platform_set: Vec::new(),
        children,
    }
}

fn image(id: &str, src: &str) -> ResolvedNode {
    node(id, NodeKind::Image, Some(src), Vec::new())
}

fn frame(id: &str, children: Vec<ResolvedNode>) -> ResolvedNode {
    node(id, NodeKind::Frame, None, children)
}

fn pick(allocator: &mut PhotoAllocator, src: &str) -> String {
    let request = parse_photo_src(&index(), src).unwrap();
    allocator.pick(&request).unwrap().to_string()
}

#[test]
fn prefix_and_key() {
    assert_eq!(PHOTO_PREFIX, "photo:");
    assert_eq!(photo_key("food-03"), ".protodactyl/photos/food-03.webp");
}

#[test]
fn fnv1a64_matches_the_known_values() {
    assert_eq!(fnv1a64(b"burger"), 0x1d222149d5d78070);
    assert_eq!(fnv1a64(b"pizza"), 0x658f4765b35947c5);
    assert_eq!(fnv1a64(b""), 0xcbf29ce484222325);
}

#[test]
fn unknown_photo_code_serializes() {
    assert_eq!(
        serde_json::to_value(DiagCode::UnknownPhoto).unwrap(),
        "UNKNOWN_PHOTO"
    );
}

#[test]
fn parse_forms() {
    let index = index();
    assert_eq!(
        parse_photo_src(&index, "photo:food-03").unwrap(),
        PhotoRequest::Id("food-03".into())
    );
    assert_eq!(
        parse_photo_src(&index, "photo:food").unwrap(),
        PhotoRequest::Category("food".into())
    );
    assert_eq!(
        parse_photo_src(&index, "photo:food/smash-burger").unwrap(),
        PhotoRequest::Seeded {
            category: "food".into(),
            seed: "smash-burger".into()
        }
    );
    assert_eq!(
        parse_photo_src(&index, "photo:place/a/b c").unwrap(),
        PhotoRequest::Seeded {
            category: "place".into(),
            seed: "a/b c".into()
        }
    );

    let error = parse_photo_src(&index, "photo:ramen").unwrap_err();
    assert_eq!(error.code, DiagCode::UnknownPhoto);
    let hint = error.hint.unwrap();
    assert!(hint.contains("photo:food/ramen"), "{hint}");
    assert!(hint.contains("photo search ramen"), "{hint}");
    assert!(hint.contains("food") && hint.contains("place"), "{hint}");
    assert!(hint.contains("photo:<id>"), "{hint}");

    let error = parse_photo_src(&index, "photo:food-99").unwrap_err();
    assert_eq!(error.code, DiagCode::UnknownPhoto);
    let hint = error.hint.unwrap();
    assert!(hint.contains("photo list --category food"), "{hint}");

    let error = parse_photo_src(&index, "photo:Food").unwrap_err();
    assert_eq!(error.code, DiagCode::UnknownPhoto);
    assert!(error.hint.unwrap().contains("photo:food"));

    let error = parse_photo_src(&index, "photo:zzz/x").unwrap_err();
    assert_eq!(error.code, DiagCode::UnknownPhoto);
    assert!(!error.hint.unwrap().contains("did you mean"));

    let error = parse_photo_src(&index, "photo:").unwrap_err();
    assert_eq!(error.code, DiagCode::UnknownPhoto);

    let error = parse_photo_src(&index, "placeholder:x").unwrap_err();
    assert_eq!(error.code, DiagCode::InvalidValue);
}

#[test]
fn category_without_photos_in_this_build() {
    let index = food_only();
    for src in ["photo:place", "photo:place/cafe", "photo:place-01"] {
        let error = parse_photo_src(&index, src).unwrap_err();
        assert_eq!(error.code, DiagCode::UnknownPhoto, "{src}");
        assert_eq!(
            error.hint.as_deref(),
            Some("this build has no place photos; use placeholder:<seed>"),
            "{src}"
        );
    }
    let error = parse_photo_src(&index, "photo:people/x").unwrap_err();
    assert!(
        error
            .hint
            .unwrap()
            .contains("this build has no people photos")
    );
}

#[test]
fn seed_length_and_content_limits() {
    let index = index();
    for src in ["photo:food/", "photo:food/ ", "photo:food/\t"] {
        let error = parse_photo_src(&index, src).unwrap_err();
        assert_eq!(error.code, DiagCode::InvalidValue, "{src:?}");
    }
    let long = format!("photo:food/{}", "a".repeat(65));
    assert_eq!(
        parse_photo_src(&index, &long).unwrap_err().code,
        DiagCode::InvalidValue
    );
    let ok = format!("photo:food/{}", "a".repeat(64));
    assert!(parse_photo_src(&index, &ok).is_ok());
    let wide = format!("photo:food/{}", "\u{e9}".repeat(64));
    assert!(parse_photo_src(&index, &wide).is_ok());
    let wide = format!("photo:food/{}", "\u{e9}".repeat(65));
    assert!(parse_photo_src(&index, &wide).is_err());
    assert_eq!(
        parse_photo_src(&index, "photo:food/a\nb").unwrap_err().code,
        DiagCode::InvalidValue
    );
}

fn preferred_id(seed: &str) -> &'static str {
    let index: &'static Vec<PhotoEntry> = Box::leak(Box::new(index()));
    preferred(index, "food", seed).unwrap().id
}

#[test]
fn preferred_prefers_tag_matches() {
    assert_eq!(preferred_id("smash-burger"), "food-06");
    assert_eq!(preferred_id("Burgers"), "food-06");
    assert_eq!(preferred_id("BURGER"), "food-06");
    assert_eq!(preferred_id("cups of coffee"), "food-10");
    assert!(["food-03", "food-04"].contains(&preferred_id("taco")));
    assert!(["food-03", "food-04"].contains(&preferred_id("tacos")));
    let both = preferred_id("miso ramen bowl");
    assert_eq!(both, "food-02");
    let tie = preferred_id("ramen");
    assert!(tie == "food-01" || tie == "food-02");
    let index = index();
    assert_eq!(
        preferred(&index, "food", "ramen").unwrap().id,
        ["food-01", "food-02"][(fnv1a64(b"ramen") % 2) as usize]
    );
}

#[test]
fn preferred_hash_when_no_tag() {
    let index = index();
    let expected = format!("food-{:02}", fnv1a64(b"brisket") % 10 + 1);
    assert_eq!(preferred(&index, "food", "brisket").unwrap().id, expected);
    let expected = format!("food-{:02}", fnv1a64(b"brisket") % 10 + 1);
    assert_eq!(preferred(&index, "food", "BRISKET").unwrap().id, expected);
    assert_eq!(preferred(&index, "nature", "x"), None);
    let place = preferred(&index, "place", "anything").unwrap();
    assert!(place.id.starts_with("place-"));
}

#[test]
fn feed_spreads_then_repeats() {
    let index = index();
    let mut allocator = PhotoAllocator::new(&index);
    let mut seen = Vec::new();
    for n in 0..10 {
        seen.push(pick(&mut allocator, &format!("photo:food/zzz-{n}")));
    }
    let mut sorted = seen.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted.len(), 10, "{seen:?}");
    let eleventh = pick(&mut allocator, "photo:food/zzz-10");
    let preferred = preferred(&index, "food", "zzz-10").unwrap().id;
    assert_eq!(eleventh, preferred);
    let bare = pick(&mut allocator, "photo:food");
    assert_eq!(bare, "food-01");
    assert_eq!(pick(&mut allocator, "photo:food"), "food-02");
}

#[test]
fn colliding_seed_takes_the_next_tag_match_then_the_next_free_photo() {
    let index = index();
    let first = preferred(&index, "food", "ramen").unwrap().id;
    let other = if first == "food-01" {
        "food-02"
    } else {
        "food-01"
    };

    let mut allocator = PhotoAllocator::new(&index);
    allocator.pin(first);
    assert_eq!(pick(&mut allocator, "photo:food/ramen"), other);

    let mut allocator = PhotoAllocator::new(&index);
    allocator.pin("food-01");
    allocator.pin("food-02");
    assert_eq!(pick(&mut allocator, "photo:food/ramen"), "food-03");

    let mut allocator = PhotoAllocator::new(&index);
    allocator.pin("food-06");
    allocator.pin("food-07");
    assert_eq!(pick(&mut allocator, "photo:food/burger"), "food-08");

    let mut allocator = PhotoAllocator::new(&index);
    allocator.pin("food-10");
    allocator.pin("food-01");
    assert_eq!(pick(&mut allocator, "photo:food/coffee"), "food-02");
}

#[test]
fn same_seed_same_photo() {
    let index = index();
    let mut allocator = PhotoAllocator::new(&index);
    let a = pick(&mut allocator, "photo:food/smash-burger");
    let b = pick(&mut allocator, "photo:food/smash-burger");
    let c = pick(&mut allocator, "photo:food/Smash-Burger");
    assert_eq!(a, b);
    assert_eq!(a, c);
    let mut again = PhotoAllocator::new(&index);
    assert_eq!(pick(&mut again, "photo:food/smash-burger"), a);
}

#[test]
fn pins_are_allocated_first() {
    let index = index();
    let tree = frame(
        "root",
        vec![
            image("a", "photo:food/burger"),
            image("b", "photo:food-06"),
            image("c", "photo:food-06"),
        ],
    );
    let map = allocate(&index, &tree, &[]);
    assert_eq!(map["b"], "food-06");
    assert_eq!(map["c"], "food-06");
    assert_ne!(map["a"], "food-06");
    assert!(map["a"].starts_with("food-"));
}

#[test]
fn bare_category_takes_lowest_unused() {
    let index = index();
    let tree = frame(
        "root",
        vec![
            image("a", "photo:food-01"),
            image("b", "photo:food"),
            image("c", "photo:food"),
            image("d", "photo:place"),
        ],
    );
    let map = allocate(&index, &tree, &[]);
    assert_eq!(map["b"], "food-02");
    assert_eq!(map["c"], "food-03");
    assert_eq!(map["d"], "place-01");

    let mut allocator = PhotoAllocator::new(&index);
    for n in 1..=10 {
        assert_eq!(pick(&mut allocator, "photo:food"), format!("food-{n:02}"));
    }
    assert_eq!(pick(&mut allocator, "photo:food"), "food-01");
    assert_eq!(pick(&mut allocator, "photo:food"), "food-02");
}

#[test]
fn state_added_nodes_do_not_shift_base() {
    let index = index();
    let base = frame(
        "root",
        vec![
            image("a", "photo:food"),
            image("b", "photo:food/burger"),
            image("c", "photo:food"),
        ],
    );
    let alone = allocate(&index, &base, &[]);
    let extra_first = image("extra1", "photo:food");
    let extra_second = image("extra2", "photo:food/burger");
    let with_state = allocate(&index, &base, &[&extra_first, &extra_second]);
    for id in ["a", "b", "c"] {
        assert_eq!(alone[id], with_state[id], "{id}");
    }
    assert_eq!(with_state["extra1"], "food-03");
    assert_eq!(with_state["extra2"], "food-06");
    assert_eq!(alone["a"], "food-01");
    assert_eq!(alone["c"], "food-02");

    let nested = frame("wrap", vec![image("deep", "photo:food")]);
    let map = allocate(&index, &base, &[&nested]);
    assert_eq!(map["deep"], "food-03");
}

#[test]
fn fills_are_requests_too() {
    let index = index();
    let mut hero = node("hero", NodeKind::Frame, None, Vec::new());
    hero.fill = Some(ResolvedPaint::Image {
        src: "photo:food".into(),
        fit: ImageFit::Cover,
    });
    let tree = frame("root", vec![image("a", "photo:food"), hero]);
    let map = allocate(&index, &tree, &[]);
    assert_eq!(map["a"], "food-01");
    assert_eq!(map["hero#fill"], "food-02");
}

#[test]
fn other_nodes_and_bad_requests_are_skipped() {
    let index = index();
    let mut icon = node("icon", NodeKind::Icon, Some("photo:food"), Vec::new());
    icon.fill = None;
    let tree = frame(
        "root",
        vec![
            icon,
            image("asset", "assets/pic.png"),
            image("ph", "placeholder:burger"),
            image("bad", "photo:ramen"),
            image("none", "photo:food"),
        ],
    );
    let map = allocate(&index, &tree, &[]);
    assert_eq!(map.len(), 1);
    assert_eq!(map["none"], "food-01");
}

#[test]
fn insert_earlier_moves_only_bare_and_colliding_requests() {
    let index = index();
    let tree = |extra_bare: bool| {
        let mut children = vec![
            image("ramen", "photo:food/ramen soup"),
            image("pizza", "photo:food/pizza"),
            image("pinned", "photo:food-10"),
        ];
        if extra_bare {
            children.push(image("new", "photo:food"));
        }
        for n in 0..5 {
            children.push(image(&format!("b{n}"), "photo:food"));
        }
        children.push(image("sushi", "photo:food/sushi"));
        children.push(image("cake", "photo:food/cake"));
        frame("root", children)
    };
    let before = allocate(&index, &tree(false), &[]);
    let after = allocate(&index, &tree(true), &[]);

    let expected_before = [
        ("ramen", "food-01"),
        ("pizza", "food-07"),
        ("pinned", "food-10"),
        ("b0", "food-02"),
        ("b1", "food-03"),
        ("b2", "food-04"),
        ("b3", "food-05"),
        ("b4", "food-06"),
        ("sushi", "food-08"),
        ("cake", "food-09"),
    ];
    for (id, photo) in expected_before {
        assert_eq!(before[id], photo, "before {id}");
    }

    for id in ["ramen", "pizza", "pinned"] {
        assert_eq!(after[id], before[id], "{id} must not move");
    }
    assert_eq!(after["new"], "food-02");
    assert_eq!(after["b0"], "food-03");
    assert_eq!(after["b1"], "food-04");
    assert_eq!(after["b2"], "food-05");
    assert_eq!(after["b3"], "food-06");
    assert_eq!(after["b4"], "food-01");
    assert_eq!(after["sushi"], "food-08");
    assert_eq!(after["cake"], "food-09");
}

fn plural_case(tag: &'static str, word: &str, matches: bool) {
    let index = vec![
        entry("food-01", "food", &["ham"]),
        entry("food-02", "food", &[tag]),
    ];
    let mut separating = 0;
    for suffix in ["", " k", " l", " m", " n", " o", " p", " q", " r", " t"] {
        let seed = format!("{word}{suffix}");
        let got = preferred(&index, "food", &seed).unwrap().id;
        let by_hash =
            ["food-01", "food-02"][(fnv1a64(seed.to_lowercase().as_bytes()) % 2) as usize];
        if by_hash == "food-01" {
            separating += 1;
        }
        let expected = if matches { "food-02" } else { by_hash };
        assert_eq!(got, expected, "{tag} {seed:?}");
    }
    assert!(
        separating > 0,
        "{tag} {word}: the hash never separated the two photos"
    );
}

#[test]
fn plural_rule_works_both_ways_and_guards_short_words() {
    plural_case("egg", "eggs", true);
    plural_case("eggs", "egg", true);
    plural_case("cup", "cups", true);
    plural_case("cups", "cup", true);
    plural_case("bu", "bus", false);
    plural_case("bus", "bu", false);
    plural_case("ga", "gas", false);
    plural_case("a", "as", false);
}

#[test]
fn collision_takes_the_best_matching_free_photo() {
    let index = index();
    let mut allocator = PhotoAllocator::new(&index);
    allocator.pin("food-02");
    assert_eq!(
        pick(&mut allocator, "photo:food/miso ramen bowl"),
        "food-01"
    );

    let mut allocator = PhotoAllocator::new(&index);
    allocator.pin("food-02");
    allocator.pin("food-01");
    assert_eq!(
        pick(&mut allocator, "photo:food/miso ramen bowl"),
        "food-05"
    );

    let mut allocator = PhotoAllocator::new(&index);
    for id in ["food-01", "food-02", "food-05"] {
        allocator.pin(id);
    }
    assert_eq!(
        pick(&mut allocator, "photo:food/miso ramen bowl"),
        "food-03"
    );
}

#[test]
fn collision_ties_follow_id_order_after_the_preferred_photo() {
    let index = index();
    let tied = ["food-01", "food-02", "food-05"];
    let first = preferred(&index, "food", "bowl").unwrap().id;
    let at = tied.iter().position(|id| *id == first).unwrap();
    let mut allocator = PhotoAllocator::new(&index);
    allocator.pin(first);
    assert_eq!(pick(&mut allocator, "photo:food/bowl"), tied[(at + 1) % 3]);
    let mut again = PhotoAllocator::new(&index);
    again.pin(first);
    again.pin(tied[(at + 1) % 3]);
    assert_eq!(pick(&mut again, "photo:food/bowl"), tied[(at + 2) % 3]);
}

#[test]
fn bare_requests_past_the_end_cycle_through_the_category() {
    let people: Vec<PhotoEntry> = (1..=6)
        .map(|n| {
            let id: &'static str = Box::leak(format!("people-{n:02}").into_boxed_str());
            entry(id, "people", &["hand"])
        })
        .collect();
    let request = parse_photo_src(&people, "photo:people").unwrap();
    let mut allocator = PhotoAllocator::new(&people);
    let got: Vec<&str> = (0..20).map(|_| allocator.pick(&request).unwrap()).collect();
    let expected: Vec<String> = (0..20)
        .map(|k| format!("people-{:02}", k % 6 + 1))
        .collect();
    assert_eq!(got, expected);

    let mut allocator = PhotoAllocator::new(&people);
    allocator.pin("people-03");
    let got: Vec<&str> = (0..9).map(|_| allocator.pick(&request).unwrap()).collect();
    assert_eq!(
        got,
        [
            "people-01",
            "people-02",
            "people-04",
            "people-05",
            "people-06",
            "people-01",
            "people-02",
            "people-03",
            "people-04"
        ]
    );

    let mut allocator = PhotoAllocator::new(&people);
    for _ in 0..6 {
        allocator.pick(&request).unwrap();
    }
    let seeded = parse_photo_src(&people, "photo:people/zzz").unwrap();
    allocator.pick(&seeded).unwrap();
    allocator.pin("people-05");
    assert_eq!(allocator.pick(&request).unwrap(), "people-01");
}

#[test]
fn unusual_seeds_pick_pinned_photos() {
    let index = index();
    let long = "x123456789x123456789x123456789x123456789x123456789x123456789abcd";
    assert_eq!(long.chars().count(), 64);
    let cases = [
        ("Cr\u{e8}me Br\u{fb}l\u{e9}e", "food-01"),
        ("cr\u{e8}me br\u{fb}l\u{e9}e", "food-01"),
        ("\u{62c9}\u{9762}", "food-02"),
        ("\u{1f35c} bowl", "food-05"),
        ("---", "food-05"),
        ("SMASH-BURGER", "food-06"),
        ("smash-burger", "food-06"),
        (long, "food-04"),
    ];
    for (seed, id) in cases {
        let src = format!("photo:food/{seed}");
        let request = parse_photo_src(&index, &src).unwrap();
        assert_eq!(preferred(&index, "food", seed).unwrap().id, id, "{seed:?}");
        assert_eq!(
            PhotoAllocator::new(&index).pick(&request),
            Some(id),
            "{seed:?}"
        );
    }
}

#[test]
fn hints_are_clean_for_spacing_and_case() {
    let index = index();
    let cases = [
        ("photo: food", "did you mean photo:food"),
        ("photo:food ", "did you mean photo:food"),
        ("photo:FOOD-03", "did you mean photo:food-03"),
        ("photo:food-03/x", "did you mean photo:food-03"),
    ];
    for (src, wanted) in cases {
        let hint = parse_photo_src(&index, src).unwrap_err().hint.unwrap();
        assert!(hint.contains(wanted), "{src}: {hint}");
        assert!(!hint.contains("  "), "{src}: {hint:?}");
        assert!(!hint.ends_with(' '), "{src}: {hint:?}");
        assert!(!hint.contains("photo search food "), "{src}: {hint:?}");
    }
}

#[test]
fn a_hint_never_suggests_a_refused_source() {
    let index = index();
    let long = "z".repeat(65);
    let refused = [
        "photo:Food/".to_string(),
        "photo:Food/   ".to_string(),
        "photo:Food/\u{1}x".to_string(),
        format!("photo:Food/{long}"),
    ];
    for src in &refused {
        let hint = parse_photo_src(&index, src).unwrap_err().hint.unwrap();
        assert!(hint.contains("did you mean photo:food?"), "{src:?}: {hint}");
        assert!(!hint.contains("photo:food/"), "{src:?}: {hint}");
        for suggestion in suggestions(&hint) {
            assert!(
                parse_photo_src(&index, &suggestion).is_ok(),
                "{src:?} suggests {suggestion:?}"
            );
        }
    }
    let hint = parse_photo_src(&index, "photo:FOOD/ ramen ")
        .unwrap_err()
        .hint
        .unwrap();
    assert!(hint.contains("did you mean photo:food/ramen?"), "{hint}");
    assert!(!hint.contains("/ ramen"), "{hint}");
    assert!(!hint.contains("ramen ?"), "{hint}");
    for suggestion in suggestions(&hint) {
        assert!(
            parse_photo_src(&index, &suggestion).is_ok(),
            "suggests {suggestion:?}"
        );
    }
}

fn suggestions(hint: &str) -> Vec<String> {
    hint.split("did you mean ")
        .skip(1)
        .map(|rest| rest.split('?').next().unwrap_or_default().to_string())
        .collect()
}

#[test]
fn seeds_that_look_like_ids_sources_or_padded_are_accepted_and_deterministic() {
    let index = index();
    for seed in ["food-03", "photo:food", "   x   ", "a/b/c"] {
        let src = format!("photo:food/{seed}");
        let request = parse_photo_src(&index, &src).unwrap();
        assert_eq!(
            request,
            PhotoRequest::Seeded {
                category: "food".to_string(),
                seed: seed.to_string()
            },
            "{seed:?}"
        );
        let first = PhotoAllocator::new(&index).pick(&request);
        let second = PhotoAllocator::new(&index).pick(&request);
        assert!(first.is_some(), "{seed:?}");
        assert_eq!(first, second, "{seed:?}");
        assert_eq!(
            first,
            Some(preferred(&index, "food", seed).unwrap().id),
            "{seed:?}"
        );
    }
    for seed in ["", " ", "   ", "\t"] {
        let src = format!("photo:food/{seed}");
        assert_eq!(
            parse_photo_src(&index, &src).unwrap_err().code,
            DiagCode::InvalidValue,
            "{seed:?}"
        );
    }
}

#[test]
fn plural_rule_counts_characters_not_bytes() {
    use protodactyl_photos::word_matches_tag;
    assert!(!word_matches_tag("\u{62c9}\u{9762}s", "\u{62c9}\u{9762}"));
    assert!(!word_matches_tag("\u{1f35c}s", "\u{1f35c}"));
    assert!(!word_matches_tag("\u{62c9}\u{9762}", "\u{62c9}\u{9762}s"));
    assert!(word_matches_tag(
        "\u{62c9}\u{9762}\u{9762}s",
        "\u{62c9}\u{9762}\u{9762}"
    ));
    assert!(word_matches_tag(
        "\u{1f35c}\u{1f35c}\u{1f35c}s",
        "\u{1f35c}\u{1f35c}\u{1f35c}"
    ));
    assert!(word_matches_tag(
        "\u{1f35c}\u{1f35c}\u{1f35c}",
        "\u{1f35c}\u{1f35c}\u{1f35c}s"
    ));
    assert!(!word_matches_tag(
        "\u{1f35c}\u{1f35c}s",
        "\u{1f35c}\u{1f35c}"
    ));
}
