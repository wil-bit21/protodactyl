use std::path::Path;

use protodactyl_layout::layout_screen;
use protodactyl_model::{Project, ResolveOptions, ScreenRef, resolve_screen_with};
use protodactyl_text::FontSet;

fn inspected(screen: &str) -> (serde_json::Value, String) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/render");
    let project = Project::load(&root).unwrap();
    let resolved = resolve_screen_with(
        &project,
        &ScreenRef::parse(screen).unwrap(),
        None,
        None,
        &ResolveOptions::default(),
    )
    .unwrap();
    let mut fonts = FontSet::new();
    let tree = layout_screen(&resolved, &mut fonts).unwrap();
    (
        protodactyl_layout::inspect_json(&resolved, &tree, None).unwrap(),
        protodactyl_layout::inspect_tree(&resolved, &tree, None).unwrap(),
    )
}

fn find<'a>(value: &'a serde_json::Value, id: &str) -> Option<&'a serde_json::Value> {
    if value["id"] == id {
        return Some(value);
    }
    value["children"]
        .as_array()?
        .iter()
        .find_map(|child| find(child, id))
}

#[test]
fn inspect_reports_src_for_icons_and_leaves_it_out_elsewhere() {
    let (json, tree) = inspected("m10-icons");
    let root = &json["root"];
    assert_eq!(find(root, "i03").unwrap()["src"], "search");
    assert_eq!(find(root, "alias").unwrap()["src"], "home");
    assert_eq!(find(root, "prefixed").unwrap()["src"], "lucide:bell");
    assert!(find(root, "grid").unwrap().get("src").is_none());
    assert!(
        tree.lines()
            .any(|line| line.contains("i03 icon") && line.contains("search")),
        "{tree}"
    );
}

#[test]
fn inspect_reports_src_for_images_and_vectors() {
    let (json, _) = inspected("effects-cases");
    let root = &json["root"];
    fn collect<'a>(value: &'a serde_json::Value, out: &mut Vec<&'a serde_json::Value>) {
        out.push(value);
        for child in value["children"].as_array().into_iter().flatten() {
            collect(child, out);
        }
    }
    let mut all = Vec::new();
    collect(root, &mut all);
    let image = all.iter().find(|node| node["type"] == "image").unwrap();
    assert_eq!(image["src"], "images/photo.png");
    let vector = all.iter().find(|node| node["type"] == "vector").unwrap();
    assert!(vector["src"].as_str().unwrap().starts_with('M'));
}

#[test]
fn inspect_reports_fit_decoration_and_placeholders() {
    let (json, _) = inspected("m10-images");
    let root = &json["root"];
    let hero = find(root, "hero").unwrap();
    assert_eq!(hero["fit"], "contain");
    assert_eq!(hero["src"], "placeholder:hero");
    assert_eq!(hero["placeholder"]["seed"], "hero");
    assert_eq!(hero["placeholder"]["style"], "photo");
    assert!(hero["placeholder"].get("label").is_none());
    let burger = find(root, "burger").unwrap();
    assert_eq!(burger["placeholder"]["seed"], "burger");
    assert_eq!(burger["placeholder"]["label"], "Smash Burger");
    assert!(burger.get("fit").is_none());
    assert_eq!(find(root, "sam").unwrap()["placeholder"]["style"], "avatar");
    assert_eq!(find(root, "was").unwrap()["textDecoration"], "line-through");
    assert_eq!(find(root, "all").unwrap()["textDecoration"], "underline");
    assert!(find(root, "now").unwrap().get("textDecoration").is_none());
    assert_eq!(find(root, "photo").unwrap()["fit"], "contain");
    assert!(find(root, "thumb").unwrap().get("fit").is_none());
    assert!(find(root, "cards").unwrap().get("placeholder").is_none());
}

#[test]
fn inspect_names_the_token_behind_expanded_shadow_effects() {
    use protodactyl_model::{Node, Token, TokenType, TokenValue};
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/render");
    let mut project = Project::load(&root).unwrap();
    project
        .tokens
        .set(
            "elevation.md",
            Token {
                kind: TokenType::Shadow,
                value: TokenValue::Single(serde_json::json!([
                    { "color": "#0000001F", "offsetX": 0, "offsetY": 2, "blur": 8, "spread": 0 },
                    { "color": "#0000000F", "offsetX": 0, "offsetY": 1, "blur": 2, "spread": 0 }
                ])),
            },
        )
        .unwrap();
    let card: Node = serde_json::from_value(serde_json::json!({
        "id": "lifted", "type": "frame", "size": { "w": 40, "h": 40 },
        "position": { "absolute": true, "x": 4, "y": 4 },
        "effects": ["{elevation.md}"]
    }))
    .unwrap();
    project
        .screens
        .get_mut("effects-cases")
        .unwrap()
        .root
        .children
        .push(card);
    let resolved = resolve_screen_with(
        &project,
        &ScreenRef::parse("effects-cases").unwrap(),
        None,
        None,
        &ResolveOptions::default(),
    )
    .unwrap();
    let mut fonts = FontSet::new();
    let tree = layout_screen(&resolved, &mut fonts).unwrap();
    let json = protodactyl_layout::inspect_json(&resolved, &tree, None).unwrap();
    let lifted = find(&json["root"], "lifted").unwrap();
    assert_eq!(lifted["resolved"]["effects"].as_array().unwrap().len(), 2);
    assert!(lifted["resolved"]["effects"][0].get("dropShadow").is_some());
    assert_eq!(lifted["tokens"]["effects[0]"], "elevation.md");
    assert_eq!(lifted["tokens"]["effects[1]"], "elevation.md");
    let text = protodactyl_layout::inspect_tree(&resolved, &tree, None).unwrap();
    let line = text.lines().find(|l| l.contains("lifted")).unwrap();
    assert!(
        line.contains("effects[0]=elevation.md") && line.contains("effects[1]=elevation.md"),
        "{line}"
    );
}

fn inspected_in(screen: &str, mode: &str) -> (serde_json::Value, String) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/render");
    let project = Project::load(&root).unwrap();
    let resolved = resolve_screen_with(
        &project,
        &ScreenRef::parse(screen).unwrap(),
        Some(mode),
        None,
        &ResolveOptions::default(),
    )
    .unwrap();
    let mut fonts = FontSet::new();
    let tree = layout_screen(&resolved, &mut fonts).unwrap();
    (
        protodactyl_layout::inspect_json(&resolved, &tree, None).unwrap(),
        protodactyl_layout::inspect_tree(&resolved, &tree, None).unwrap(),
    )
}

#[test]
fn inspect_reports_the_resolved_status_bar_style() {
    let (json, tree) = inspected_in("frame-ios", "light");
    assert_eq!(json["statusBar"], "light-content");
    assert!(
        tree.lines()
            .next()
            .unwrap()
            .ends_with(" statusBar=light-content"),
        "{tree}"
    );
    let (json, tree) = inspected_in("frame-android", "light");
    assert_eq!(json["statusBar"], "dark-content");
    assert!(
        tree.lines()
            .next()
            .unwrap()
            .contains("statusBar=dark-content")
    );
    let (json, _) = inspected_in("frame-android", "dark");
    assert_eq!(json["statusBar"], "light-content");
}

#[test]
fn inspect_leaves_auto_off_the_tree_and_names_it_in_json() {
    let (json, tree) = inspected_in("frame-buttons", "light");
    assert_eq!(json["statusBar"], "auto");
    assert!(!tree.contains("statusBar"), "{tree}");
}
