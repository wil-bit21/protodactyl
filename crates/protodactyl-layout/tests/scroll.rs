use std::path::Path;

use protodactyl_layout::{LayoutTree, layout_screen};
use protodactyl_model::{Project, ResolveOptions, ScreenRef, resolve_screen_with};
use protodactyl_text::FontSet;

fn fixture() -> Project {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/render");
    Project::load(&root).unwrap()
}

fn laid_out(screen: &str, opts: &ResolveOptions) -> LayoutTree {
    let project = fixture();
    let resolved = resolve_screen_with(
        &project,
        &ScreenRef::parse(screen).unwrap(),
        None,
        None,
        opts,
    )
    .unwrap();
    let mut fonts = FontSet::new();
    layout_screen(&resolved, &mut fonts).unwrap()
}

fn rect(tree: &LayoutTree, id: &str) -> (f64, f64, f64, f64) {
    let found = tree.find(id).unwrap();
    (found.x, found.y, found.w, found.h)
}

#[test]
fn safe_area_adds_device_insets() {
    let tree = laid_out("m10-scroll", &ResolveOptions::default());
    assert_eq!(rect(&tree, "header"), (0.0, 0.0, 393.0, 103.0));
    let feed = rect(&tree, "feed");
    assert_eq!(feed.1, 103.0);
    assert_eq!(feed.3, 650.0);
    let tabs = rect(&tree, "tabs");
    assert_eq!(tabs.1, 753.0);
    assert_eq!(tabs.3, 99.0);
}

#[test]
fn scroll_children_do_not_shrink() {
    let tree = laid_out("m10-scroll", &ResolveOptions::default());
    assert_eq!(tree.find("card-1").unwrap().y, 119.0);
    let card6 = tree.find("card-6").unwrap();
    assert_eq!(card6.y, 779.0);
    assert_eq!(card6.h, 120.0);
    assert!(card6.offscreen);
    assert!(!tree.find("card-5").unwrap().offscreen);
    let scroll = tree.find("feed").unwrap().scroll.unwrap();
    assert_eq!(scroll.content_h, 1076.0);
}

#[test]
fn scroll_offset_moves_content() {
    let tree = laid_out("m10-scroll@scrolled", &ResolveOptions::default());
    let card1 = tree.find("card-1").unwrap();
    assert_eq!(card1.y, -1.0);
    assert!(!card1.offscreen);
    assert_eq!(tree.find("card-2").unwrap().y, 131.0);
}

#[test]
fn scroll_offset_is_clamped() {
    let tree = laid_out("m10-scroll@end", &ResolveOptions::default());
    assert_eq!(tree.find("feed").unwrap().scroll.unwrap().y, 426.0);
    assert_eq!(tree.find("card-8").unwrap().y, 617.0);
    assert!(tree.find("card-1").unwrap().offscreen);
}

#[test]
fn zero_insets_for_capture() {
    let tree = laid_out(
        "m10-scroll",
        &ResolveOptions {
            insets: Some([0.0; 4]),
        },
    );
    assert_eq!(rect(&tree, "header").3, 44.0);
    let feed = rect(&tree, "feed");
    assert_eq!(feed.1, 44.0);
    assert_eq!(feed.3, 743.0);
    assert_eq!(rect(&tree, "tabs").3, 65.0);
}

fn inspected(screen: &str) -> (serde_json::Value, String) {
    let project = fixture();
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

fn find_json<'a>(value: &'a serde_json::Value, id: &str) -> Option<&'a serde_json::Value> {
    if value["id"] == id {
        return Some(value);
    }
    value["children"]
        .as_array()?
        .iter()
        .find_map(|child| find_json(child, id))
}

fn json_node<'a>(value: &'a serde_json::Value, id: &str) -> &'a serde_json::Value {
    find_json(value, id).unwrap_or_else(|| panic!("no node {id} in the inspect JSON"))
}

#[test]
fn inspect_json_reports_scroll_safe_area_and_offscreen() {
    let (data, _) = inspected("m10-scroll@scrolled");
    assert_eq!(data["insets"], serde_json::json!([59, 0, 34, 0]));
    assert_eq!(data["root"]["insets"], serde_json::json!([59, 0, 34, 0]));
    let feed = json_node(&data["root"], "feed");
    assert_eq!(
        feed["scroll"],
        serde_json::json!({"axis": "y", "x": 0, "y": 120, "contentW": 393, "contentH": 1076})
    );
    assert!(feed.get("safeArea").is_none());
    assert_eq!(
        json_node(&data["root"], "header")["safeArea"],
        serde_json::json!(["top"])
    );
    assert_eq!(
        json_node(&data["root"], "tabs")["safeArea"],
        serde_json::json!(["bottom"])
    );
    assert_eq!(
        json_node(&data["root"], "header")["resolved"]["layout"]["padding"],
        serde_json::json!([8, 16, 8, 16])
    );
    assert_eq!(json_node(&data["root"], "card-7")["offscreen"], true);
    assert!(
        json_node(&data["root"], "card-2")
            .get("offscreen")
            .is_none()
    );
    assert!(json_node(&data["root"], "header").get("scroll").is_none());
}

#[test]
fn inspect_tree_shows_scroll_safe_area_and_offscreen_at_a_glance() {
    let (_, tree) = inspected("m10-scroll@scrolled");
    let line = |id: &str| {
        tree.lines()
            .find(|line| line.trim_start().starts_with(&format!("{id} ")))
            .unwrap()
            .to_string()
    };
    assert!(
        line("feed").ends_with(" scroll y 120/426"),
        "{}",
        line("feed")
    );
    assert!(
        line("header").ends_with(" safe top+59"),
        "{}",
        line("header")
    );
    assert!(
        line("tabs").ends_with(" safe bottom+34"),
        "{}",
        line("tabs")
    );
    assert!(line("card-7").ends_with(" offscreen"), "{}", line("card-7"));
    assert!(!line("card-2").contains("offscreen"), "{}", line("card-2"));
}

fn custom(
    children: serde_json::Value,
    device: &str,
    root_extra: serde_json::Value,
) -> (protodactyl_model::ResolvedScreen, LayoutTree) {
    use protodactyl_model::{DeviceProfile, Platform};
    let mut project = fixture();
    project.manifest.devices.push(DeviceProfile {
        id: "side".to_string(),
        width: 400.0,
        height: 800.0,
        density: 2.0,
        platform: Platform::Ios,
        safe_area: [10.0, 59.0, 21.0, 59.0],
        status_bar: 0.0,
        nav_bar: 0.0,
        frame_radius: None,
        cutout: None,
        nav_style: None,
    });
    let mut root = serde_json::json!({
        "id": "root",
        "type": "frame",
        "layout": {"mode": "column"},
        "size": {"w": "fill", "h": "fill"},
        "children": children
    });
    for (key, value) in root_extra.as_object().unwrap() {
        root[key] = value.clone();
    }
    let screen: protodactyl_model::Screen = serde_json::from_value(serde_json::json!({
        "schema": "protodactyl/1",
        "id": "custom",
        "device": device,
        "root": root
    }))
    .unwrap();
    project.screens.insert("custom".to_string(), screen);
    let resolved = resolve_screen_with(
        &project,
        &ScreenRef::parse("custom").unwrap(),
        None,
        None,
        &ResolveOptions::default(),
    )
    .unwrap();
    let tree = layout_screen(&resolved, &mut FontSet::new()).unwrap();
    (resolved, tree)
}

fn block(id: &str, w: serde_json::Value, h: f64) -> serde_json::Value {
    serde_json::json!({"id": id, "type": "frame", "size": {"w": w, "h": h}})
}

#[test]
fn horizontal_and_both_axes_scroll() {
    let row = serde_json::json!({
        "id": "sx", "type": "frame",
        "layout": {"mode": "row", "padding": 10},
        "scroll": {"axis": "x", "x": 30, "y": 40},
        "size": {"w": 100, "h": 50},
        "children": [block("a", 60.into(), 20.0), block("b", 60.into(), 20.0), block("c", 60.into(), 20.0)]
    });
    let both = serde_json::json!({
        "id": "sb", "type": "frame",
        "scroll": {"axis": "both", "x": 999, "y": 20},
        "size": {"w": 100, "h": 100},
        "children": [block("big", 150.into(), 150.0)]
    });
    let (_, tree) = custom(
        serde_json::json!([row, both]),
        "pixel-8",
        serde_json::json!({}),
    );
    let sx = tree.find("sx").unwrap().scroll.unwrap();
    assert_eq!(
        (sx.x, sx.y, sx.content_w, sx.content_h),
        (30.0, 0.0, 200.0, 50.0)
    );
    assert_eq!(tree.find("a").unwrap().x, -20.0);
    assert_eq!(tree.find("a").unwrap().y, 10.0);
    assert!(!tree.find("a").unwrap().offscreen);
    assert!(!tree.find("b").unwrap().offscreen);
    assert_eq!(tree.find("c").unwrap().x, 100.0);
    assert!(tree.find("c").unwrap().offscreen);
    let sb = tree.find("sb").unwrap().scroll.unwrap();
    assert_eq!(
        (sb.x, sb.y, sb.content_w, sb.content_h),
        (50.0, 20.0, 150.0, 150.0)
    );
    let big = tree.find("big").unwrap();
    assert_eq!((big.x, big.y), (-50.0, 50.0 - 20.0));
}

#[test]
fn content_shorter_than_the_frame_clamps_to_zero() {
    let frame = serde_json::json!({
        "id": "short", "type": "frame",
        "scroll": {"axis": "y", "y": 50},
        "size": {"w": "fill", "h": 300},
        "children": [block("one", "fill".into(), 100.0)]
    });
    let (_, tree) = custom(serde_json::json!([frame]), "pixel-8", serde_json::json!({}));
    let extent = tree.find("short").unwrap().scroll.unwrap();
    assert_eq!((extent.y, extent.content_h), (0.0, 300.0));
    assert_eq!(tree.find("one").unwrap().y, 0.0);
}

#[test]
fn scroll_frame_inside_a_scroll_frame() {
    let inner = serde_json::json!({
        "id": "inner", "type": "frame",
        "layout": {"mode": "column"},
        "scroll": {"axis": "y", "y": 60},
        "size": {"w": "fill", "h": 100},
        "children": [
            block("i0", "fill".into(), 50.0), block("i1", "fill".into(), 50.0),
            block("i2", "fill".into(), 50.0), block("i3", "fill".into(), 50.0)
        ]
    });
    let outer = serde_json::json!({
        "id": "outer", "type": "frame",
        "layout": {"mode": "column"},
        "scroll": {"axis": "y", "y": 50},
        "size": {"w": "fill", "h": 200},
        "children": [inner, block("pad", "fill".into(), 300.0), block("tail", "fill".into(), 50.0)]
    });
    let (_, tree) = custom(serde_json::json!([outer]), "pixel-8", serde_json::json!({}));
    let outer_extent = tree.find("outer").unwrap().scroll.unwrap();
    assert_eq!((outer_extent.y, outer_extent.content_h), (50.0, 450.0));
    let inner_extent = tree.find("inner").unwrap().scroll.unwrap();
    assert_eq!((inner_extent.y, inner_extent.content_h), (60.0, 200.0));
    assert_eq!(tree.find("inner").unwrap().y, -50.0);
    assert!(!tree.find("inner").unwrap().offscreen);
    assert_eq!(tree.find("i0").unwrap().y, -110.0);
    assert!(tree.find("i0").unwrap().offscreen);
    assert_eq!(tree.find("i2").unwrap().y, -10.0);
    assert!(!tree.find("i2").unwrap().offscreen);
    assert!(tree.find("i3").unwrap().y > 0.0);
    assert!(!tree.find("pad").unwrap().offscreen);
    assert!(tree.find("tail").unwrap().offscreen);
}

#[test]
fn safe_area_on_nested_frame_and_side_edges() {
    let inner = serde_json::json!({
        "id": "inner", "type": "frame",
        "layout": {"mode": "column", "padding": 4},
        "safeArea": ["left"],
        "size": {"w": "fill", "h": 100},
        "children": [block("c", "fill".into(), 10.0)]
    });
    let (resolved, tree) = custom(
        serde_json::json!([inner]),
        "side",
        serde_json::json!({"safeArea": ["left", "right", "top"]}),
    );
    assert_eq!(resolved.insets, [10.0, 59.0, 21.0, 59.0]);
    let inner = tree.find("inner").unwrap();
    assert_eq!((inner.x, inner.y, inner.w), (59.0, 10.0, 282.0));
    let c = tree.find("c").unwrap();
    assert_eq!(
        (c.x, c.y, c.w),
        (59.0 + 63.0, 10.0 + 4.0, 282.0 - 63.0 - 4.0)
    );
}

#[test]
fn safe_area_and_scroll_on_the_same_frame() {
    let frame = serde_json::json!({
        "id": "f", "type": "frame",
        "layout": {"mode": "column"},
        "safeArea": ["bottom"],
        "scroll": {"axis": "y", "y": 10000},
        "size": {"w": "fill", "h": 300},
        "children": [block("tall", "fill".into(), 500.0)]
    });
    let (_, tree) = custom(
        serde_json::json!([frame]),
        "iphone-15",
        serde_json::json!({}),
    );
    let extent = tree.find("f").unwrap().scroll.unwrap();
    assert_eq!((extent.content_h, extent.y), (534.0, 234.0));
    assert_eq!(tree.find("tall").unwrap().y, -234.0);
}

#[test]
fn descendants_of_offscreen_nodes_are_offscreen() {
    let far = serde_json::json!({
        "id": "far", "type": "frame",
        "size": {"w": "fill", "h": 50},
        "children": [block("g", "fill".into(), 10.0)]
    });
    let frame = serde_json::json!({
        "id": "f", "type": "frame",
        "layout": {"mode": "column"},
        "scroll": {"axis": "y"},
        "size": {"w": "fill", "h": 100},
        "children": [block("near", "fill".into(), 200.0), far]
    });
    let (_, tree) = custom(serde_json::json!([frame]), "pixel-8", serde_json::json!({}));
    assert!(!tree.find("near").unwrap().offscreen);
    assert!(tree.find("far").unwrap().offscreen);
    assert!(tree.find("g").unwrap().offscreen);
    assert!(!tree.find("f").unwrap().offscreen);
    assert!(!tree.find("root").unwrap().offscreen);
}

#[test]
fn zero_height_box_on_the_frame_edge_is_not_offscreen() {
    let frame = serde_json::json!({
        "id": "f", "type": "frame",
        "layout": {"mode": "column"},
        "scroll": {"axis": "y", "y": 100},
        "size": {"w": "fill", "h": 100},
        "children": [block("one", "fill".into(), 100.0), block("divider", "fill".into(), 0.0), block("two", "fill".into(), 200.0)]
    });
    let (_, tree) = custom(serde_json::json!([frame]), "pixel-8", serde_json::json!({}));
    let divider = tree.find("divider").unwrap();
    assert_eq!((divider.y, divider.h), (0.0, 0.0));
    assert!(!divider.offscreen);
    assert!(tree.find("one").unwrap().offscreen);
}

#[test]
fn inspect_reports_the_requested_offset_only_when_it_was_clamped() {
    let (end, end_tree) = inspected("m10-scroll@end");
    let feed = json_node(&end["root"], "feed");
    assert_eq!(feed["scroll"]["y"], 426);
    assert_eq!(feed["scroll"]["requestedY"], 5000);
    assert!(feed["scroll"].get("requestedX").is_none());
    let line = end_tree
        .lines()
        .find(|l| l.trim_start().starts_with("feed "))
        .unwrap();
    assert!(
        line.ends_with(" scroll y 426/426 (requested 5000)"),
        "{line}"
    );
    let (scrolled, scrolled_tree) = inspected("m10-scroll@scrolled");
    assert!(
        json_node(&scrolled["root"], "feed")["scroll"]
            .get("requestedY")
            .is_none()
    );
    let line = scrolled_tree
        .lines()
        .find(|l| l.trim_start().starts_with("feed "))
        .unwrap();
    assert!(!line.contains("requested"), "{line}");
}
