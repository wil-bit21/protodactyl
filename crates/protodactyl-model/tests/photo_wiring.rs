mod common;

use protodactyl_model::validate::{DiagCode, Diagnostic, Severity, validate};
use protodactyl_model::{
    Assets, Component, DiskAssets, ImageFit, NodeKind, PlaceholderStyle, Project, ResolvedNode,
    ResolvedPaint, Screen, ScreenRef, SrcKind, classify_src, resolve_component, resolve_screen,
};
use serde_json::{Value, json};

fn project_with(feed: Value, components: Vec<Value>) -> Project {
    let dir = common::copy_fixture("basic");
    let mut project = Project::load(dir.path()).unwrap();
    let mut screen = json!({
        "schema": "protodactyl/1",
        "id": "feed",
        "device": "iphone-15",
        "root": {
            "id": "root",
            "type": "frame",
            "layout": { "mode": "column", "gap": 8 },
            "size": { "w": "fill", "h": "fill" },
            "children": []
        }
    });
    for (key, value) in feed.as_object().unwrap() {
        if key == "children" {
            screen["root"]["children"] = value.clone();
        } else {
            screen[key] = value.clone();
        }
    }
    let screen: Screen = serde_json::from_value(screen).unwrap();
    project.screens.insert("feed".to_string(), screen);
    for component in components {
        let component: Component = serde_json::from_value(component).unwrap();
        project
            .components
            .insert(component.id.as_str().to_string(), component);
    }
    project
}

fn image(id: &str, src: &str) -> Value {
    json!({ "id": id, "type": "image", "src": src, "size": { "w": 100, "h": 75 } })
}

fn resolve(project: &Project, address: &str) -> ResolvedNode {
    resolve_screen(project, &ScreenRef::parse(address).unwrap(), None, None)
        .unwrap()
        .root
}

fn find<'a>(node: &'a ResolvedNode, id: &str) -> &'a ResolvedNode {
    find_opt(node, id).unwrap_or_else(|| panic!("node {id} not found"))
}

fn find_opt<'a>(node: &'a ResolvedNode, id: &str) -> Option<&'a ResolvedNode> {
    if node.id == id {
        return Some(node);
    }
    node.children.iter().find_map(|c| find_opt(c, id))
}

fn photo_of(node: &ResolvedNode, id: &str) -> (String, String, ImageFit) {
    match &find(node, id).fill {
        Some(ResolvedPaint::Photo { id, request, fit }) => (id.clone(), request.clone(), *fit),
        other => panic!("{id}: expected a photo, got {other:?}"),
    }
}

fn photo_id(node: &ResolvedNode, id: &str) -> String {
    photo_of(node, id).0
}

fn errors(project: &Project) -> Vec<Diagnostic> {
    validate(project)
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .collect()
}

fn walk<'a>(node: &'a ResolvedNode, out: &mut Vec<&'a ResolvedNode>) {
    out.push(node);
    for child in &node.children {
        walk(child, out);
    }
}

#[test]
fn classify_src_knows_photos() {
    assert_eq!(classify_src(NodeKind::Image, "photo:food"), SrcKind::Photo);
    assert_eq!(
        classify_src(NodeKind::Image, "photo:food/ramen"),
        SrcKind::Photo
    );
    assert_eq!(classify_src(NodeKind::Icon, "photo:food"), SrcKind::Photo);
    assert_eq!(classify_src(NodeKind::Image, "PHOTO:food"), SrcKind::Asset);
    assert_eq!(
        classify_src(NodeKind::Image, "photos/a.png"),
        SrcKind::Asset
    );
}

#[test]
fn placeholder_unchanged() {
    assert_eq!(
        classify_src(NodeKind::Image, "placeholder:burger"),
        SrcKind::Placeholder
    );
    let project = project_with(
        json!({ "children": [
            image("a", "placeholder:burger"),
            { "id": "b", "type": "frame", "size": { "w": 10, "h": 10 },
              "fill": { "type": "image", "src": "placeholder:soup" } }
        ] }),
        vec![],
    );
    let root = resolve(&project, "feed");
    assert_eq!(
        find(&root, "a").fill,
        Some(ResolvedPaint::Placeholder {
            seed: "burger".to_string(),
            label: None,
            style: PlaceholderStyle::Photo,
        })
    );
    assert_eq!(
        find(&root, "b").fill,
        Some(ResolvedPaint::Placeholder {
            seed: "soup".to_string(),
            label: None,
            style: PlaceholderStyle::Photo,
        })
    );
    assert!(errors(&project).iter().all(|d| !d.file.contains("feed")));
}

#[test]
fn photo_sources_resolve_for_nodes_and_fills() {
    let project = project_with(
        json!({ "children": [
            image("pinned", "photo:food-07"),
            image("seeded", "photo:food/ramen"),
            { "id": "bare", "type": "image", "src": "photo:place", "fit": "contain",
              "size": { "w": 10, "h": 10 } },
            { "id": "tile", "type": "frame", "size": { "w": 10, "h": 10 },
              "fill": { "type": "image", "src": "photo:nature/waterfall", "fit": "fill" } }
        ] }),
        vec![],
    );
    let root = resolve(&project, "feed");
    assert_eq!(
        photo_of(&root, "pinned"),
        (
            "food-07".to_string(),
            "photo:food-07".to_string(),
            ImageFit::Cover
        )
    );
    let (id, request, fit) = photo_of(&root, "seeded");
    assert!(["food-01", "food-02"].contains(&id.as_str()), "{id}");
    assert_eq!(request, "photo:food/ramen");
    assert_eq!(fit, ImageFit::Cover);
    assert_eq!(
        photo_of(&root, "bare"),
        (
            "place-01".to_string(),
            "photo:place".to_string(),
            ImageFit::Contain
        )
    );
    let (id, request, fit) = photo_of(&root, "tile");
    assert!(["nature-05", "nature-06"].contains(&id.as_str()), "{id}");
    assert_eq!(request, "photo:nature/waterfall");
    assert_eq!(fit, ImageFit::Fill);
    assert_eq!(
        find(&root, "seeded").src.as_deref(),
        Some("photo:food/ramen")
    );
}

#[test]
fn props_seed_in_component_resolves() {
    let project = project_with(
        json!({ "children": [
            { "id": "first", "type": "instance", "component": "dish",
              "props": { "seed": "tacos" } },
            { "id": "second", "type": "instance", "component": "dish" }
        ] }),
        vec![json!({
            "schema": "protodactyl/1",
            "id": "dish",
            "props": { "seed": { "type": "text", "default": "ramen" } },
            "base": {
                "id": "dish",
                "type": "frame",
                "children": [{
                    "id": "picture", "type": "image", "src": "photo:food/{props.seed}",
                    "size": { "w": 100, "h": 75 }
                }]
            }
        })],
    );
    let root = resolve(&project, "feed");
    let (id, request, _) = photo_of(&root, "first.picture");
    assert_eq!(request, "photo:food/tacos");
    assert!(["food-03", "food-04"].contains(&id.as_str()), "{id}");
    let (id, request, _) = photo_of(&root, "second.picture");
    assert_eq!(request, "photo:food/ramen");
    assert!(["food-01", "food-02"].contains(&id.as_str()), "{id}");
    assert!(errors(&project).is_empty(), "{:?}", errors(&project));
}

#[test]
fn fill_src_takes_props() {
    let project = project_with(
        json!({ "children": [
            { "id": "one", "type": "instance", "component": "tile",
              "props": { "seed": "croissant" } }
        ] }),
        vec![json!({
            "schema": "protodactyl/1",
            "id": "tile",
            "props": { "seed": { "type": "text", "default": "cake" } },
            "base": {
                "id": "tile",
                "type": "frame",
                "size": { "w": 120, "h": 90 },
                "fill": { "type": "image", "src": "photo:food/{props.seed}", "fit": "contain" }
            }
        })],
    );
    let root = resolve(&project, "feed");
    let (id, request, fit) = photo_of(&root, "one");
    assert_eq!(request, "photo:food/croissant");
    assert!(["food-07", "food-08"].contains(&id.as_str()), "{id}");
    assert_eq!(fit, ImageFit::Contain);
    let preview = resolve_component(
        &project,
        "tile",
        &Default::default(),
        &Default::default(),
        None,
    )
    .unwrap();
    assert_eq!(photo_id(&preview.root, "tile"), "food-09");
}

#[test]
fn state_changing_src_changes_photo() {
    let project = project_with(
        json!({
            "children": [image("hero", "photo:food/ramen")],
            "states": { "other": { "overrides": [
                { "target": "hero", "set": { "src": "photo:food/tacos" } }
            ] } }
        }),
        vec![],
    );
    let base = resolve(&project, "feed");
    let other = resolve(&project, "feed@other");
    let (id, request, _) = photo_of(&base, "hero");
    assert_eq!(request, "photo:food/ramen");
    assert!(["food-01", "food-02"].contains(&id.as_str()), "{id}");
    let (id, request, _) = photo_of(&other, "hero");
    assert_eq!(request, "photo:food/tacos");
    assert!(["food-03", "food-04"].contains(&id.as_str()), "{id}");
}

#[test]
fn replace_reusing_an_id_reallocates() {
    let project = project_with(
        json!({
            "children": [image("hero", "photo:food"), image("side", "photo:food")],
            "states": { "swap": { "overrides": [
                { "op": "replace", "target": "hero", "node": image("hero", "photo:food/cake") }
            ] } }
        }),
        vec![],
    );
    let base = resolve(&project, "feed");
    let swap = resolve(&project, "feed@swap");
    assert_eq!(photo_id(&base, "hero"), "food-01");
    assert_eq!(photo_id(&base, "side"), "food-02");
    assert_eq!(photo_id(&swap, "hero"), "food-09");
    assert_eq!(photo_id(&swap, "side"), "food-02");
}

#[test]
fn unchanged_base_node_keeps_its_photo_in_every_state() {
    let project = project_with(
        json!({
            "children": [
                image("a", "photo:food"),
                image("b", "photo:food"),
                image("c", "photo:food/ramen"),
                { "id": "d", "type": "frame", "size": { "w": 10, "h": 10 },
                  "fill": { "type": "image", "src": "photo:food" } }
            ],
            "states": {
                "more": { "overrides": [
                    { "op": "add", "target": "root", "index": 0, "node": image("n1", "photo:food") },
                    { "op": "add", "target": "root", "index": 1, "node": image("n2", "photo:food") }
                ] },
                "tint": { "overrides": [
                    { "target": "a", "set": { "opacity": 0.5 } }
                ] }
            }
        }),
        vec![],
    );
    let base = resolve(&project, "feed");
    let more = resolve(&project, "feed@more");
    let tint = resolve(&project, "feed@tint");
    for id in ["a", "b", "c", "d"] {
        assert_eq!(photo_of(&base, id), photo_of(&more, id), "{id} in more");
        assert_eq!(photo_of(&base, id), photo_of(&tint, id), "{id} in tint");
    }
    let (n1, n2) = (photo_id(&more, "n1"), photo_id(&more, "n2"));
    let base_ids: Vec<String> = ["a", "b", "c", "d"]
        .iter()
        .map(|id| photo_id(&base, id))
        .collect();
    assert_ne!(n1, n2);
    assert!(!base_ids.contains(&n1), "{n1} {base_ids:?}");
    assert!(!base_ids.contains(&n2), "{n2} {base_ids:?}");
}

#[test]
fn the_same_screen_always_gets_the_same_photos() {
    let project = project_with(
        json!({ "children": [
            image("a", "photo:food"),
            image("b", "photo:food/ramen"),
            image("c", "photo:people"),
            image("d", "photo:product/mug")
        ] }),
        vec![],
    );
    let first = resolve(&project, "feed");
    let second = resolve(&project, "feed");
    assert_eq!(first, second);
}

#[test]
fn a_request_that_does_not_parse_resolves_without_a_photo() {
    let project = project_with(
        json!({ "children": [
            image("bad", "photo:ramen"),
            image("good", "photo:food"),
            { "id": "tile", "type": "frame", "size": { "w": 10, "h": 10 },
              "fill": { "type": "image", "src": "photo:food/" } }
        ] }),
        vec![],
    );
    let root = resolve(&project, "feed");
    assert_eq!(find(&root, "bad").fill, None);
    assert_eq!(find(&root, "bad").src.as_deref(), Some("photo:ramen"));
    assert_eq!(photo_id(&root, "good"), "food-01");
    assert_eq!(
        find(&root, "tile").fill,
        Some(ResolvedPaint::Image {
            src: "photo:food/".to_string(),
            fit: ImageFit::Cover
        })
    );
}

#[test]
fn a_screen_without_photos_has_no_photo_paint() {
    let project = project_with(json!({ "children": [image("a", "placeholder:x")] }), vec![]);
    for address in ["home", "login", "feed"] {
        let root = resolve(&project, address);
        let mut nodes = Vec::new();
        walk(&root, &mut nodes);
        assert!(
            nodes
                .iter()
                .all(|n| !matches!(n.fill, Some(ResolvedPaint::Photo { .. })))
        );
    }
}

#[test]
fn photo_on_icon_is_invalid() {
    let project = project_with(
        json!({ "children": [
            { "id": "glyph", "type": "icon", "src": "photo:food" },
            { "id": "slot", "type": "instance", "component": "badge",
              "props": { "glyph": "photo:food/ramen" } }
        ] }),
        vec![json!({
            "schema": "protodactyl/1",
            "id": "badge",
            "props": { "glyph": { "type": "icon", "default": "search" } },
            "base": {
                "id": "badge",
                "type": "frame",
                "children": [{ "id": "mark", "type": "icon", "src": "{props.glyph}" }]
            }
        })],
    );
    let found = errors(&project);
    let on_node = found
        .iter()
        .find(|d| d.at.as_deref() == Some("glyph.src"))
        .unwrap_or_else(|| panic!("{found:?}"));
    assert_eq!(on_node.code, DiagCode::InvalidValue);
    assert_eq!(
        on_node.hint.as_deref(),
        Some("photos go on image nodes or in image fills")
    );
    let on_prop = found
        .iter()
        .find(|d| d.at.as_deref() == Some("slot.props.glyph"))
        .unwrap_or_else(|| panic!("{found:?}"));
    assert_eq!(on_prop.code, DiagCode::InvalidValue);
    assert_eq!(
        on_prop.hint.as_deref(),
        Some("photos go on image nodes or in image fills")
    );
}

#[test]
fn validate_accepts_every_valid_form() {
    let project = project_with(
        json!({ "children": [
            image("a", "photo:food-03"),
            image("b", "photo:food/smash-burger"),
            image("c", "photo:place"),
            { "id": "d", "type": "frame", "size": { "w": 10, "h": 10 },
              "fill": { "type": "image", "src": "photo:interior/kitchen" } },
            { "id": "e", "type": "instance", "component": "dish" }
        ] }),
        vec![json!({
            "schema": "protodactyl/1",
            "id": "dish",
            "props": { "seed": { "type": "text", "default": "ramen" } },
            "base": {
                "id": "dish",
                "type": "frame",
                "children": [{
                    "id": "picture", "type": "image", "src": "photo:food/{props.seed}"
                }]
            }
        })],
    );
    let found: Vec<Diagnostic> = validate(&project)
        .into_iter()
        .filter(|d| d.file.contains("feed") || d.file.contains("dish"))
        .collect();
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn unknown_photo_names_the_node_the_field_and_the_request() {
    let project = project_with(
        json!({ "children": [
            image("hero", "photo:ramen"),
            { "id": "tile", "type": "frame", "size": { "w": 10, "h": 10 },
              "fill": { "type": "image", "src": "photo:food-99" } },
            image("empty", "photo:food/")
        ] }),
        vec![],
    );
    let found: Vec<Diagnostic> = errors(&project)
        .into_iter()
        .filter(|d| d.file.contains("feed"))
        .collect();
    assert_eq!(found.len(), 3, "{found:?}");
    let hero = found
        .iter()
        .find(|d| d.at.as_deref() == Some("hero.src"))
        .unwrap();
    assert_eq!(hero.code, DiagCode::UnknownPhoto);
    assert!(hero.hint.as_deref().unwrap().contains("photo:food/ramen"));
    assert_eq!(
        hero.details,
        Some(json!({ "node": "feed/hero", "field": "src", "request": "photo:ramen" }))
    );
    let tile = found
        .iter()
        .find(|d| d.at.as_deref() == Some("tile.fill.src"))
        .unwrap();
    assert_eq!(tile.code, DiagCode::UnknownPhoto);
    assert!(
        tile.hint
            .as_deref()
            .unwrap()
            .contains("photo list --category food")
    );
    assert_eq!(
        tile.details,
        Some(json!({ "node": "feed/tile", "field": "fill.src", "request": "photo:food-99" }))
    );
    let empty = found
        .iter()
        .find(|d| d.at.as_deref() == Some("empty.src"))
        .unwrap();
    assert_eq!(empty.code, DiagCode::InvalidValue);
    assert_eq!(
        empty.details,
        Some(json!({ "node": "feed/empty", "field": "src", "request": "photo:food/" }))
    );
}

#[test]
fn disk_assets_serve_bundled_key_only() {
    let dir = tempfile::tempdir().unwrap();
    let photos = dir.path().join(".protodactyl/photos");
    std::fs::create_dir_all(&photos).unwrap();
    std::fs::write(photos.join("food-01.webp"), b"decoy bytes").unwrap();
    std::fs::write(photos.join("food-99.webp"), b"decoy bytes").unwrap();
    std::fs::write(photos.join("food-01.png"), b"decoy bytes").unwrap();
    std::fs::create_dir_all(dir.path().join("assets")).unwrap();
    std::fs::write(dir.path().join("assets/a.png"), b"real").unwrap();
    let assets = DiskAssets::new(dir.path().to_path_buf());
    let key = protodactyl_model::photos::photo_key("food-01");
    assert_eq!(key, ".protodactyl/photos/food-01.webp");
    let read = assets.read(&key);
    assert_ne!(read.as_deref(), Some(&b"decoy bytes"[..]));
    assert_eq!(
        read,
        protodactyl_photos::bytes("food-01").map(<[u8]>::to_vec)
    );
    assert_eq!(assets.read(".protodactyl/photos/food-99.webp"), None);
    assert_eq!(assets.read(".protodactyl/photos/food-01.png"), None);
    assert_eq!(assets.read(".protodactyl/photos/food-01"), None);
    assert_eq!(assets.read(".protodactyl/photos/"), None);
    assert_eq!(assets.read("assets/a.png").as_deref(), Some(&b"real"[..]));
    let empty = tempfile::tempdir().unwrap();
    let assets = DiskAssets::new(empty.path().to_path_buf());
    assert_eq!(
        assets.read(&key),
        protodactyl_photos::bytes("food-01").map(<[u8]>::to_vec)
    );
}

fn fill_frame(id: &str, src: &str) -> Value {
    json!({ "id": id, "type": "frame", "size": { "w": 10, "h": 10 },
            "fill": { "type": "image", "src": src } })
}

fn has_photo(node: &ResolvedNode, id: &str) -> bool {
    matches!(find(node, id).fill, Some(ResolvedPaint::Photo { .. }))
}

#[test]
fn a_state_that_makes_a_request_invalid_drops_the_base_photo() {
    let project = project_with(
        json!({
            "children": [
                image("a", "photo:food"),
                fill_frame("f", "photo:food/ramen"),
                image("keep", "photo:food/tacos")
            ],
            "states": { "s": { "overrides": [
                { "target": "a", "set": { "src": "photo:food-99" } },
                { "target": "f", "set": { "fill": { "type": "image", "src": "photo:food/" } } }
            ] } }
        }),
        vec![],
    );
    let base = resolve(&project, "feed");
    assert!(has_photo(&base, "a"));
    assert!(has_photo(&base, "f"));
    let state = resolve(&project, "feed@s");
    assert!(!has_photo(&state, "a"));
    assert!(!has_photo(&state, "f"));
    assert_eq!(photo_id(&state, "keep"), photo_id(&base, "keep"));
}

#[test]
fn a_state_that_turns_a_request_into_a_bare_word_drops_the_base_photo() {
    let project = project_with(
        json!({
            "children": [image("a", "photo:food/ramen")],
            "states": { "s": { "overrides": [
                { "target": "a", "set": { "src": "photo:ramen" } }
            ] } }
        }),
        vec![],
    );
    assert!(has_photo(&resolve(&project, "feed"), "a"));
    assert!(!has_photo(&resolve(&project, "feed@s"), "a"));
}

#[test]
fn a_dead_fill_on_an_image_with_a_source_takes_no_photo() {
    let both = json!({ "id": "x", "type": "image", "src": "photo:food",
        "size": { "w": 10, "h": 10 },
        "fill": { "type": "image", "src": "photo:food/ramen" } });
    let with_fill = project_with(
        json!({ "children": [both, image("y", "photo:food")] }),
        vec![],
    );
    let without = project_with(
        json!({ "children": [image("x", "photo:food"), image("y", "photo:food")] }),
        vec![],
    );
    let a = resolve(&with_fill, "feed");
    let b = resolve(&without, "feed");
    assert_eq!(photo_id(&a, "x"), photo_id(&b, "x"));
    assert_eq!(photo_id(&a, "y"), photo_id(&b, "y"));
}

#[test]
fn a_photo_fill_on_an_image_with_an_asset_source_is_not_a_photo() {
    let node = json!({ "id": "x", "type": "image", "src": "assets/a.png",
        "size": { "w": 10, "h": 10 },
        "fill": { "type": "image", "src": "photo:food" } });
    let project = project_with(json!({ "children": [node] }), vec![]);
    let root = resolve(&project, "feed");
    assert!(!has_photo(&root, "x"));
}

fn prop_component(id: &str, default: &str, base: Value) -> Value {
    json!({
        "schema": "protodactyl/1",
        "id": id,
        "props": { "pic": { "type": "text", "default": default } },
        "base": base
    })
}

fn prop_errors(project: &Project) -> Vec<(String, DiagCode, Value)> {
    errors(project)
        .into_iter()
        .filter(|d| d.file.starts_with("screens/"))
        .map(|d| {
            (
                d.at.unwrap_or_default(),
                d.code,
                d.details.unwrap_or_default(),
            )
        })
        .collect()
}

#[test]
fn validate_follows_a_bad_request_through_nested_components_and_defaults() {
    let inner = prop_component(
        "inner",
        "photo:food",
        json!({ "id": "inner", "type": "frame", "size": { "w": 50, "h": 50 },
                "children": [{ "id": "pic", "type": "image", "src": "{props.pic}",
                              "size": { "w": 10, "h": 10 } }] }),
    );
    let outer = prop_component(
        "outer",
        "photo:food",
        json!({ "id": "outer", "type": "frame", "size": { "w": 50, "h": 50 },
                "children": [{ "id": "in", "type": "instance", "component": "inner",
                               "props": { "pic": "{props.pic}" } }] }),
    );
    let broken_default = prop_component(
        "broken",
        "photo:food-99",
        json!({ "id": "broken", "type": "frame", "size": { "w": 50, "h": 50 },
                "children": [{ "id": "pic", "type": "image", "src": "{props.pic}",
                              "size": { "w": 10, "h": 10 } }] }),
    );
    let project = project_with(
        json!({ "children": [
            { "id": "ok", "type": "instance", "component": "outer" },
            { "id": "deep", "type": "instance", "component": "outer",
              "props": { "pic": "photo:ramen" } },
            { "id": "dflt", "type": "instance", "component": "broken" }
        ] }),
        vec![inner, outer, broken_default],
    );
    let found = prop_errors(&project);
    let deep = found
        .iter()
        .find(|(at, _, _)| at == "deep.props.pic")
        .unwrap_or_else(|| panic!("{found:?}"));
    assert_eq!(deep.1, DiagCode::UnknownPhoto);
    assert_eq!(deep.2["node"], "feed/deep.in.pic");
    assert_eq!(deep.2["request"], "photo:ramen");
    assert_eq!(deep.2["prop"], "pic");
    let dflt = found
        .iter()
        .find(|(at, _, _)| at == "dflt.props.pic")
        .unwrap_or_else(|| panic!("{found:?}"));
    assert_eq!(dflt.2["request"], "photo:food-99");
    assert_eq!(found.len(), 2, "{found:?}");
}

#[test]
fn validate_reports_a_state_that_breaks_an_instance_prop_once_per_state() {
    let comp = prop_component(
        "dish",
        "photo:food",
        json!({ "id": "dish", "type": "frame", "size": { "w": 50, "h": 50 },
                "children": [{ "id": "pic", "type": "image", "src": "{props.pic}",
                              "size": { "w": 10, "h": 10 } }] }),
    );
    let project = project_with(
        json!({
            "children": [{ "id": "d", "type": "instance", "component": "dish" }],
            "states": { "bad": { "overrides": [
                { "target": "d", "set": { "props.pic": "photo:food-99" } }
            ] } }
        }),
        vec![comp],
    );
    let found = prop_errors(&project);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "states.bad.d.props.pic");
    assert_eq!(found[0].2["state"], "bad");
}

#[test]
fn disk_assets_never_read_a_decoy_under_a_lookalike_of_the_reserved_prefix() {
    let dir = tempfile::tempdir().unwrap();
    for folder in [
        ".PROTODACTYL/photos",
        ".protodactyl/PHOTOS",
        ".Protodactyl/Photos",
        ".protodactyl/photos.",
        ".protodactyl./photos",
    ] {
        let path = dir.path().join(folder);
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(path.join("food-01.webp"), b"decoy bytes").unwrap();
    }
    let assets = DiskAssets::new(dir.path().to_path_buf());
    let bundled = protodactyl_photos::bytes("food-01").map(<[u8]>::to_vec);
    for key in [
        ".PROTODACTYL/photos/food-01.webp",
        ".protodactyl/PHOTOS/food-01.webp",
        ".Protodactyl/Photos/food-01.webp",
        ".protodactyl/photos./food-01.webp",
        ".protodactyl./photos/food-01.webp",
        ".protodactyl /photos/food-01.webp",
    ] {
        let read = assets.read(key);
        assert_ne!(read.as_deref(), Some(&b"decoy bytes"[..]), "{key}");
        assert!(read.is_none() || read == bundled, "{key}");
    }
    assert_eq!(assets.read(".protodactyl/photos/food-01.webp"), bundled);
}

fn card_with_fill() -> Value {
    prop_component(
        "card",
        "photo:food/ramen",
        json!({ "id": "card", "type": "frame", "size": { "w": 50, "h": 50 },
                "fill": { "type": "image", "src": "{props.pic}" } }),
    )
}

#[test]
fn a_bad_fill_request_through_a_prop_is_an_unknown_photo_with_its_hint() {
    let project = project_with(
        json!({ "children": [
            { "id": "bad", "type": "instance", "component": "card",
              "props": { "pic": "photo:ramen" } },
            { "id": "good", "type": "instance", "component": "card",
              "props": { "pic": "photo:food/ramen" } }
        ] }),
        vec![card_with_fill()],
    );
    let found: Vec<Diagnostic> = errors(&project)
        .into_iter()
        .filter(|d| d.file.starts_with("screens/"))
        .collect();
    assert_eq!(found.len(), 1, "{found:?}");
    let diag = &found[0];
    assert_eq!(diag.code, DiagCode::UnknownPhoto);
    assert_eq!(diag.at.as_deref(), Some("bad.props.pic"));
    assert!(diag.hint.as_deref().unwrap().contains("photo:food/ramen"));
    let details = diag.details.as_ref().unwrap();
    assert_eq!(details["field"], "fill.src");
    assert_eq!(details["node"], "feed/bad");
}

#[test]
fn a_photo_request_in_a_frame_src_through_a_prop_is_still_invalid_value() {
    let comp = prop_component(
        "tile",
        "photo:food",
        json!({ "id": "tile", "type": "frame", "size": { "w": 50, "h": 50 },
                "src": "{props.pic}" }),
    );
    let project = project_with(
        json!({ "children": [
            { "id": "t", "type": "instance", "component": "tile",
              "props": { "pic": "photo:food" } }
        ] }),
        vec![comp],
    );
    let found = prop_errors(&project);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].1, DiagCode::InvalidValue);
    assert_eq!(found[0].2["field"], "src");
}

#[test]
fn a_bad_default_is_reported_when_it_is_the_only_photo_text_in_the_project() {
    let comp = prop_component(
        "dflt",
        "photo:food-99",
        json!({ "id": "dflt", "type": "frame", "size": { "w": 50, "h": 50 },
                "children": [{ "id": "pic", "type": "image", "src": "{props.pic}",
                              "size": { "w": 10, "h": 10 } }] }),
    );
    let project = project_with(
        json!({ "children": [{ "id": "d", "type": "instance", "component": "dflt" }] }),
        vec![comp],
    );
    let found = prop_errors(&project);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "d.props.pic");
    assert_eq!(found[0].1, DiagCode::UnknownPhoto);
}
