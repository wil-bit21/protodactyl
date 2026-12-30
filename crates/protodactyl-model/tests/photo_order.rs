use std::collections::{BTreeMap, BTreeSet};

use protodactyl_model::photos::allocate;
use protodactyl_model::{NodeKind, ResolvedNode, ResolvedSize, SizeSpec, TextAlign, TextOverflow};
use protodactyl_photos::all;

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

fn tags_of(id: &str) -> Vec<&'static str> {
    protodactyl_photos::get(id).unwrap().tags.to_vec()
}

fn picks(sources: &[&str]) -> Vec<String> {
    let children = sources
        .iter()
        .enumerate()
        .map(|(at, src)| node(&format!("n{at}"), NodeKind::Image, Some(src), Vec::new()))
        .collect();
    let root = node("root", NodeKind::Frame, None, children);
    let map = allocate(all(), &root, &[]);
    (0..sources.len())
        .map(|at| map[&format!("n{at}")].clone())
        .collect()
}

const FILLERS: [&str; 12] = [
    "kebab",
    "pizza",
    "pho",
    "curry",
    "waffle",
    "pancake",
    "noodlebar",
    "sushi",
    "burrito",
    "gyoza",
    "paella",
    "risotto",
];

#[test]
fn matching_requests_get_their_tag_before_unmatched_ones_take_anything() {
    for first in FILLERS {
        for second in FILLERS {
            let a = format!("photo:food/{first}");
            let b = format!("photo:food/{second}");
            let got = picks(&[
                a.as_str(),
                b.as_str(),
                "photo:food/ramen",
                "photo:food/tacos",
                "photo:food/salad",
                "photo:food/croissant",
            ]);
            for (at, tag) in [(2, "ramen"), (3, "tacos"), (4, "salad"), (5, "croissant")] {
                assert!(
                    tags_of(&got[at]).contains(&tag),
                    "{first}/{second}: {tag} got {} in {got:?}",
                    got[at]
                );
            }
        }
    }
}

#[test]
fn an_unmatched_request_before_a_matched_one_does_not_change_it() {
    let base = picks(&["photo:food/ramen", "photo:food/tacos", "photo:food/salad"]);
    for filler in FILLERS {
        let f = format!("photo:food/{filler}");
        let with = picks(&[
            f.as_str(),
            "photo:food/ramen",
            "photo:food/tacos",
            "photo:food/salad",
        ]);
        assert_eq!(&with[1..], &base[..], "{filler}");
    }
}

#[test]
fn pins_are_never_displaced() {
    for filler in FILLERS {
        let f = format!("photo:food/{filler}");
        let got = picks(&[
            f.as_str(),
            "photo:food/ramen",
            "photo:food-01",
            "photo:food/ramen",
            "photo:food-02",
            "photo:food/tacos",
            "photo:food-03",
        ]);
        assert_eq!(got[2], "food-01", "{filler}");
        assert_eq!(got[4], "food-02", "{filler}");
        assert_eq!(got[6], "food-03", "{filler}");
        assert_eq!(got[1], got[3], "{filler}");
        assert!(tags_of(&got[5]).contains(&"tacos"), "{filler}: {got:?}");
        for free in [0, 1, 5] {
            assert!(
                !["food-01", "food-02", "food-03"].contains(&got[free].as_str()),
                "{filler}: {got:?}"
            );
        }
    }
}

#[test]
fn the_same_seed_twice_gives_the_same_photo_and_runs_repeat() {
    let sources = [
        "photo:food/kebab",
        "photo:food/ramen",
        "photo:food/kebab",
        "photo:food/ramen",
        "photo:food/tacos",
    ];
    let first = picks(&sources);
    assert_eq!(first[0], first[2]);
    assert_eq!(first[1], first[3]);
    for _ in 0..5 {
        assert_eq!(picks(&sources), first);
    }
}

#[test]
fn bare_requests_still_cycle_after_the_matched_ones() {
    let mut sources = vec!["photo:food/ramen", "photo:food/tacos"];
    sources.extend(std::iter::repeat_n("photo:food", 14));
    let got = picks(&sources);
    assert!(tags_of(&got[0]).contains(&"ramen"));
    assert!(tags_of(&got[1]).contains(&"tacos"));
    let distinct: BTreeSet<_> = got.iter().collect();
    assert!(distinct.len() >= 12, "{got:?}");
}
