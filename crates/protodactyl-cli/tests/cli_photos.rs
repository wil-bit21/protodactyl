mod common;

use common::{copy_fixture, json_out, protodactyl};
use serde_json::{Value, json};

fn feed(children: Value) -> Value {
    json!({
        "schema": "protodactyl/1",
        "id": "feed",
        "device": "iphone-15",
        "root": {
            "id": "root",
            "type": "frame",
            "layout": { "mode": "column", "gap": 8, "padding": 16 },
            "size": { "w": "fill", "h": "fill" },
            "safeArea": ["top"],
            "children": children
        }
    })
}

fn project_with(children: Value) -> tempfile::TempDir {
    let dir = copy_fixture("basic");
    let screen = serde_json::to_string_pretty(&feed(children)).unwrap();
    std::fs::write(dir.path().join("design/screens/feed.json"), screen).unwrap();
    dir
}

fn valid_children() -> Value {
    json!([
        { "id": "hero", "type": "image", "src": "photo:food/ramen",
          "size": { "w": "fill", "h": 160 }, "radius": 12 },
        { "id": "second", "type": "image", "src": "photo:food",
          "size": { "w": "fill", "h": 160 } },
        { "id": "pinned", "type": "image", "src": "photo:nature-04",
          "size": { "w": "fill", "h": 160 } },
        { "id": "tile", "type": "frame", "size": { "w": "fill", "h": 120 },
          "fill": { "type": "image", "src": "photo:place/city", "fit": "contain" } }
    ])
}

fn broken_children() -> Value {
    json!([
        { "id": "hero", "type": "image", "src": "photo:ramen",
          "size": { "w": "fill", "h": 160 } },
        { "id": "tile", "type": "frame", "size": { "w": "fill", "h": 120 },
          "fill": { "type": "image", "src": "photo:food-99" } },
        { "id": "empty", "type": "frame", "size": { "w": "fill", "h": 120 },
          "fill": { "type": "image", "src": "photo:food/" } }
    ])
}

fn node<'a>(tree: &'a Value, id: &str) -> &'a Value {
    if tree["id"] == id {
        return tree;
    }
    tree["children"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|child| find(child, id))
        .unwrap_or_else(|| panic!("no node {id}"))
}

fn find<'a>(tree: &'a Value, id: &str) -> Option<&'a Value> {
    if tree["id"] == id {
        return Some(tree);
    }
    tree["children"]
        .as_array()?
        .iter()
        .find_map(|child| find(child, id))
}

#[test]
fn validate_refuses_an_unknown_photo_with_a_hint_and_the_node() {
    let d = project_with(broken_children());
    let o = protodactyl(d.path())
        .args(["validate", "--json"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2));
    let v = json_out(&o);
    assert_eq!(v["error"]["code"], "VALIDATION_FAILED");
    let found = v["error"]["details"]["diagnostics"].as_array().unwrap();
    assert_eq!(found.len(), 3, "{v}");
    let hero = found.iter().find(|f| f["at"] == "hero.src").unwrap();
    assert_eq!(hero["code"], "UNKNOWN_PHOTO");
    assert!(hero["hint"].as_str().unwrap().contains("photo:food/ramen"));
    assert_eq!(
        hero["details"],
        json!({ "node": "feed/hero", "field": "src", "request": "photo:ramen" })
    );
    let tile = found.iter().find(|f| f["at"] == "tile.fill.src").unwrap();
    assert_eq!(tile["code"], "UNKNOWN_PHOTO");
    assert!(
        tile["hint"]
            .as_str()
            .unwrap()
            .contains("photo list --category food")
    );
    assert_eq!(
        tile["details"],
        json!({ "node": "feed/tile", "field": "fill.src", "request": "photo:food-99" })
    );
    let empty = found.iter().find(|f| f["at"] == "empty.fill.src").unwrap();
    assert_eq!(empty["code"], "INVALID_VALUE");
}

#[test]
fn valid_photo_requests_validate_clean_and_inspect_names_each_photo() {
    let d = project_with(valid_children());
    let o = protodactyl(d.path())
        .args(["validate", "--json"])
        .output()
        .unwrap();
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stdout)
    );
    let v = json_out(&o);
    assert_eq!(v["data"]["diagnostics"], json!([]));
    assert_eq!(v["warnings"], json!([]));

    let run = || {
        let o = protodactyl(d.path())
            .args(["inspect", "feed", "--json"])
            .output()
            .unwrap();
        assert_eq!(o.status.code(), Some(0));
        o.stdout
    };
    let first = run();
    assert_eq!(first, run());
    let v: Value = serde_json::from_slice(&first).unwrap();
    let root = &v["data"]["root"];
    let hero = &node(root, "hero")["photo"];
    assert!(["food-01", "food-02"].contains(&hero["id"].as_str().unwrap()));
    assert_eq!(hero["request"], "photo:food/ramen");
    assert_eq!(hero["category"], "food");
    assert!(hero["title"].as_str().unwrap().contains("ramen"));
    let second = &node(root, "second")["photo"];
    assert_ne!(second["id"], hero["id"]);
    assert_eq!(second["request"], "photo:food");
    assert_eq!(second["category"], "food");
    let pinned = &node(root, "pinned")["photo"];
    assert_eq!(pinned["id"], "nature-04");
    assert_eq!(pinned["category"], "nature");
    let tile = &node(root, "tile")["photo"];
    assert_eq!(tile["request"], "photo:place/city");
    assert_eq!(tile["category"], "place");
    assert!(tile["id"].as_str().unwrap().starts_with("place-"));
    assert_eq!(
        node(root, "tile")["resolved"]["fill"]["photo"]["fit"],
        "contain"
    );
}

#[test]
fn context_says_which_photograph_each_node_got() {
    let d = project_with(valid_children());
    let o = protodactyl(d.path())
        .args(["context", "feed"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0));
    let text = String::from_utf8_lossy(&o.stdout);
    let inspected = protodactyl(d.path())
        .args(["inspect", "feed", "--json"])
        .output()
        .unwrap();
    let v: Value = serde_json::from_slice(&inspected.stdout).unwrap();
    let hero = &node(&v["data"]["root"], "hero")["photo"];
    let line = format!(
        "image photo {} {:?} (from photo:food/ramen): use a real image of this subject; size and radius matter; protodactyl photo show {} --out <path> exports it (public domain, see protodactyl photo license)",
        hero["id"].as_str().unwrap(),
        hero["title"].as_str().unwrap(),
        hero["id"].as_str().unwrap()
    );
    assert!(text.contains(&line), "{text}");
    assert!(!text.contains("src photo:food/ramen"), "{text}");
    assert!(text.contains("(from photo:nature-04)"), "{text}");
    assert!(text.contains("(from photo:place/city)"), "{text}");
}

#[test]
fn render_draws_nothing_for_photos_yet_and_never_fails() {
    let d = project_with(valid_children());
    let o = protodactyl(d.path())
        .args(["render", "feed", "--scale", "1", "--json"])
        .output()
        .unwrap();
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stdout)
    );
    assert_eq!(json_out(&o)["warnings"], json!([]));
    let o = protodactyl(d.path())
        .args([
            "render", "feed", "--scale", "1", "--format", "svg", "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stdout)
    );
    assert_eq!(json_out(&o)["warnings"], json!([]));
}

#[test]
fn render_survives_a_request_that_did_not_parse() {
    let d = project_with(broken_children());
    for args in [
        vec!["render", "feed", "--scale", "1", "--json"],
        vec![
            "render", "feed", "--scale", "1", "--format", "svg", "--json",
        ],
        vec!["inspect", "feed", "--json"],
        vec!["context", "feed"],
    ] {
        let o = protodactyl(d.path()).args(&args).output().unwrap();
        assert_eq!(
            o.status.code(),
            Some(0),
            "{args:?}: {}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
        if args[0] == "render" {
            let v = json_out(&o);
            let warnings = v["warnings"].as_array().unwrap();
            let mut at: Vec<&str> = warnings
                .iter()
                .filter(|w| w["code"] == "UNKNOWN_PHOTO")
                .map(|w| w["at"].as_str().unwrap())
                .collect();
            at.sort();
            assert_eq!(at, ["feed/empty", "feed/hero", "feed/tile"], "{args:?}");
            let validated = json_out(
                &protodactyl(d.path())
                    .args(["validate", "--json"])
                    .output()
                    .unwrap(),
            );
            let hints: std::collections::BTreeMap<String, String> =
                validated["error"]["details"]["diagnostics"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|f| {
                        (
                            f["details"]["node"].as_str().unwrap().to_string(),
                            f["hint"].as_str().unwrap().to_string(),
                        )
                    })
                    .collect();
            assert_eq!(hints.len(), 3, "{validated}");
            for w in warnings {
                assert_eq!(w["severity"], "warning");
                assert_eq!(
                    w["hint"].as_str().unwrap(),
                    hints[w["at"].as_str().unwrap()],
                    "{w}"
                );
                assert!(
                    w["message"]
                        .as_str()
                        .unwrap()
                        .ends_with("does not name a bundled photo, so nothing is drawn")
                );
            }
        }
    }
    let o = protodactyl(d.path())
        .args(["inspect", "feed", "--json"])
        .output()
        .unwrap();
    let v: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert!(node(&v["data"]["root"], "hero").get("photo").is_none());
}

fn dish() -> Value {
    json!({
        "schema": "protodactyl/1",
        "id": "dish",
        "props": {
            "src": { "type": "text", "default": "photo:food" },
            "seed": { "type": "text", "default": "ramen" }
        },
        "base": {
            "id": "dish",
            "type": "frame",
            "layout": { "mode": "column", "gap": 4 },
            "size": { "w": "fill", "h": 200 },
            "children": [
                { "id": "pic", "type": "image", "src": "{props.src}",
                  "size": { "w": "fill", "h": 80 } },
                { "id": "pic2", "type": "image", "src": "photo:food/{props.seed}",
                  "size": { "w": "fill", "h": 80 } }
            ]
        }
    })
}

fn with_dish(children: Value) -> tempfile::TempDir {
    let d = project_with(children);
    std::fs::write(
        d.path().join("design/components/dish.json"),
        serde_json::to_string_pretty(&dish()).unwrap(),
    )
    .unwrap();
    d
}

fn instance(id: &str, props: Value) -> Value {
    json!({ "id": id, "type": "instance", "component": "dish", "props": props })
}

fn diagnostics(d: &tempfile::TempDir) -> (Option<i32>, Vec<Value>) {
    let o = protodactyl(d.path())
        .args(["validate", "--json"])
        .output()
        .unwrap();
    let v = json_out(&o);
    let found = v["error"]["details"]["diagnostics"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    (o.status.code(), found)
}

#[test]
fn validate_reports_bad_requests_that_arrive_through_props() {
    let d = with_dish(json!([
        instance("good", json!({})),
        instance("bad1", json!({ "src": "photo:ramen", "seed": "" })),
        instance("bad2", json!({ "src": "photo:food-99", "seed": "x\u{1}" }))
    ]));
    let (code, found) = diagnostics(&d);
    assert_eq!(code, Some(2), "{found:?}");
    let at = |at: &str| found.iter().find(|f| f["at"] == at);
    let src = at("bad1.props.src").unwrap_or_else(|| panic!("{found:?}"));
    assert_eq!(src["code"], "UNKNOWN_PHOTO");
    assert!(src["hint"].as_str().unwrap().contains("photo:food/ramen"));
    assert_eq!(
        src["details"],
        json!({ "node": "feed/bad1.pic", "field": "src", "request": "photo:ramen", "prop": "src" })
    );
    let seed = at("bad1.props.seed").unwrap_or_else(|| panic!("{found:?}"));
    assert_eq!(seed["code"], "INVALID_VALUE");
    assert_eq!(
        seed["details"],
        json!({ "node": "feed/bad1.pic2", "field": "src", "request": "photo:food/", "prop": "seed" })
    );
    assert_eq!(at("bad2.props.src").unwrap()["code"], "UNKNOWN_PHOTO");
    assert!(at("bad2.props.seed").is_some(), "{found:?}");
    assert!(
        found
            .iter()
            .all(|f| !f["at"].as_str().unwrap_or("").starts_with("good")),
        "{found:?}"
    );
    assert_eq!(found.len(), 4, "{found:?}");
    assert!(
        found
            .iter()
            .all(|f| f["hint"].as_str().is_some_and(|h| !h.is_empty())),
        "{found:?}"
    );
}

#[test]
fn a_good_instance_of_the_same_component_validates_clean() {
    let d = with_dish(json!([
        instance("good", json!({})),
        instance(
            "other",
            json!({ "src": "photo:place/city", "seed": "tacos" })
        )
    ]));
    let (code, found) = diagnostics(&d);
    assert_eq!(code, Some(0), "{found:?}");
    assert!(found.is_empty());
}

#[test]
fn a_bad_request_is_reported_once_even_when_states_repeat_it() {
    let mut screen = feed(json!([instance("bad", json!({ "src": "photo:food-99" }))]));
    screen["states"] = json!({ "again": { "overrides": [
        { "target": "bad", "set": { "opacity": 0.5 } }
    ] } });
    let d = with_dish(json!([]));
    std::fs::write(
        d.path().join("design/screens/feed.json"),
        serde_json::to_string_pretty(&screen).unwrap(),
    )
    .unwrap();
    let (code, found) = diagnostics(&d);
    assert_eq!(code, Some(2), "{found:?}");
    assert_eq!(
        found.iter().filter(|f| f["at"] == "bad.props.src").count(),
        1,
        "{found:?}"
    );
    assert_eq!(found.len(), 1, "{found:?}");
}

fn add_node(d: &tempfile::TempDir, kind: &str, src: &str) -> (Option<i32>, Value) {
    let o = protodactyl(d.path())
        .args([
            "node",
            "add",
            "feed",
            "--parent",
            "root",
            "--type",
            kind,
            "--id",
            "probe",
            "--set",
            &format!("src={src}"),
            "--json",
        ])
        .output()
        .unwrap();
    (o.status.code(), json_out(&o))
}

#[test]
fn photo_src_on_a_non_image_node_is_refused_and_nothing_is_written() {
    let d = project_with(valid_children());
    let file = d.path().join("design/screens/feed.json");
    let before = std::fs::read(&file).unwrap();
    let sites = "photos go on image nodes or in image fills";
    for kind in ["frame", "rect"] {
        let (code, v) = add_node(&d, kind, "photo:food");
        assert_eq!(code, Some(2), "{kind}: {v}");
        let diag = &v["error"]["details"]["diagnostics"][0];
        assert_eq!(v["error"]["code"], "VALIDATION_FAILED", "{v}");
        assert_eq!(diag["code"], "INVALID_VALUE", "{v}");
        let hint = diag["hint"].as_str().unwrap();
        assert_eq!(
            hint,
            format!("{sites}; use \"fill\": {{\"type\": \"image\", \"src\": \"photo:food\"}}"),
            "{kind}"
        );
        assert_eq!(std::fs::read(&file).unwrap(), before, "{kind}");
    }
    for kind in ["text", "icon"] {
        let (code, v) = add_node(&d, kind, "photo:food");
        assert_eq!(code, Some(2), "{kind}: {v}");
        let diag = &v["error"]["details"]["diagnostics"][0];
        assert_eq!(diag["code"], "INVALID_VALUE", "{v}");
        assert_eq!(diag["hint"], sites, "{kind}");
        assert_eq!(std::fs::read(&file).unwrap(), before, "{kind}");
    }
    let (code, v) = add_node(&d, "image", "photo:food");
    assert_eq!(code, Some(0), "{v}");
    assert_ne!(std::fs::read(&file).unwrap(), before);
}
