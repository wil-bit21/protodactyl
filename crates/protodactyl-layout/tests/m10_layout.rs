use std::path::Path;

use protodactyl_layout::{LayoutTree, layout_screen, layout_warnings};
use protodactyl_model::{Node, NodeKind, Project, ResolvedScreen, ScreenRef, Size, resolve_screen};
use protodactyl_text::FontSet;
use serde_json::json;

fn fixture(name: &str) -> Project {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(name);
    Project::load(&root).unwrap()
}

fn resolved(project: &Project, screen: &str) -> ResolvedScreen {
    resolve_screen(project, &ScreenRef::parse(screen).unwrap(), None, None).unwrap()
}

fn m10_layout() -> (ResolvedScreen, LayoutTree, FontSet) {
    let project = fixture("render");
    let screen = resolved(&project, "m10-layout");
    let mut fonts = FontSet::new();
    let tree = layout_screen(&screen, &mut fonts).unwrap();
    (screen, tree, fonts)
}

fn rect(tree: &LayoutTree, id: &str) -> (f64, f64, f64, f64) {
    let found = tree.find(id).unwrap();
    (found.x, found.y, found.w, found.h)
}

#[test]
fn fixed_child_overflows_instead_of_shrinking() {
    let (_, tree, _) = m10_layout();
    assert_eq!(rect(&tree, "pad"), (0.0, 0.0, 412.0, 54.0));
    let body = rect(&tree, "body");
    assert_eq!((body.1, body.3), (54.0, 180.0));
    let bar = rect(&tree, "bar");
    assert_eq!((bar.1, bar.3), (234.0, 40.0));
}

#[test]
fn hug_chip_does_not_break_inside_a_word() {
    let (screen, tree, mut fonts) = m10_layout();
    let label_style = {
        fn find<'a>(
            node: &'a protodactyl_model::ResolvedNode,
            id: &str,
        ) -> Option<&'a protodactyl_model::ResolvedNode> {
            if node.id == id {
                return Some(node);
            }
            node.children.iter().find_map(|child| find(child, id))
        }
        find(&screen.root, "chip-1-label")
            .unwrap()
            .text_style
            .clone()
            .unwrap()
    };
    for n in 1..=3 {
        let label = tree.find(&format!("chip-{n}-label")).unwrap();
        assert_eq!(label.h, 20.0, "chip-{n}-label should be one line");
    }
    let word = fonts.min_content_width("Burgers", &label_style);
    let first = tree.find("chip-1").unwrap();
    assert!(
        first.w >= word + 24.0 - 1.0 / 64.0,
        "chip-1 width {} word {word}",
        first.w
    );
    let second = tree.find("chip-2").unwrap();
    assert_eq!(second.x, first.x + first.w + 8.0);
}

#[test]
fn absolute_fill_spans_to_the_far_edge() {
    let (_, tree, _) = m10_layout();
    let left = rect(&tree, "abs-left");
    assert_eq!((left.0, left.2), (16.0, 396.0));
    let right = rect(&tree, "abs-right");
    assert_eq!((right.0, right.2), (0.0, 396.0));
    let center = rect(&tree, "abs-center");
    assert_eq!((center.0, center.2), (0.0, 412.0));
    let bottom = rect(&tree, "abs-bottom");
    assert_eq!(bottom.1, 240.0 + 120.0 - 8.0 - 20.0);
}

#[test]
fn bottom_offset_warning_suggests_value() {
    let (screen, tree, _) = m10_layout();
    assert_eq!(rect(&tree, "tabbar").1, 360.0 + 200.0 - 150.0 - 40.0);
    let warnings = layout_warnings(&screen, &tree);
    assert_eq!(
        warnings,
        vec![
            "tabbar: constraints.v is bottom, so position.y (150) is the distance from the parent's bottom edge; did you mean y=10?"
                .to_string()
        ]
    );
}

fn find_mut<'a>(node: &'a mut Node, id: &str) -> Option<&'a mut Node> {
    if node.id.as_str() == id {
        return Some(node);
    }
    node.children
        .iter_mut()
        .find_map(|child| find_mut(child, id))
}

#[test]
fn instance_size_override_merges() {
    let mut project = fixture("basic");
    project.components.get_mut("button").unwrap().base.size =
        Some(serde_json::from_value::<Size>(json!({"h": 56})).unwrap());
    let login = project.screens.get_mut("login").unwrap();
    let submit = find_mut(&mut login.root, "submit").unwrap();
    assert_eq!(submit.r#type, NodeKind::Instance);
    submit.size = Some(serde_json::from_value::<Size>(json!({"w": 200})).unwrap());
    let screen = resolved(&project, "login");
    let tree = layout_screen(&screen, &mut FontSet::new()).unwrap();
    let submit = rect(&tree, "submit");
    assert_eq!((submit.2, submit.3), (200.0, 56.0));
}

fn screen_with_children(
    children: serde_json::Value,
    layout_mode: &str,
) -> (ResolvedScreen, LayoutTree) {
    let mut project = fixture("render");
    let screen: protodactyl_model::Screen = serde_json::from_value(json!({
        "schema": "protodactyl/1",
        "id": "edge",
        "device": "pixel-8",
        "root": {
            "id": "root",
            "type": "frame",
            "layout": {"mode": "column"},
            "size": {"w": "fill", "h": "fill"},
            "children": [{
                "id": "holder",
                "type": "frame",
                "layout": {"mode": layout_mode},
                "size": {"w": 200, "h": 200},
                "children": children
            }]
        }
    }))
    .unwrap();
    project.screens.insert("edge".to_string(), screen);
    let resolved =
        resolve_screen(&project, &ScreenRef::parse("edge").unwrap(), None, None).unwrap();
    let tree = layout_screen(&resolved, &mut FontSet::new()).unwrap();
    (resolved, tree)
}

#[test]
fn fixed_width_children_keep_their_width_in_an_overflowing_row() {
    let boxes = json!([
        {"id": "a", "type": "frame", "size": {"w": 100, "h": 20}},
        {"id": "b", "type": "frame", "size": {"w": 100, "h": 20}},
        {"id": "c", "type": "frame", "size": {"w": 100, "h": 20}}
    ]);
    let (_, tree) = screen_with_children(boxes, "row");
    for id in ["a", "b", "c"] {
        assert_eq!(rect(&tree, id).2, 100.0, "{id}");
    }
}

#[test]
fn absolute_fill_on_height_spans_to_the_far_edge() {
    let children = json!([
        {"id": "top-fill", "type": "frame", "position": {"x": 5, "y": 10}, "size": {"w": 50, "h": "fill"}},
        {"id": "bottom-fill", "type": "frame", "position": {"x": 5, "y": 10}, "constraints": {"h": "left", "v": "bottom"}, "size": {"w": 50, "h": "fill"}},
        {"id": "center-fill", "type": "frame", "position": {"x": 0, "y": 0}, "constraints": {"h": "left", "v": "center"}, "size": {"w": 50, "h": "fill"}}
    ]);
    let (_, tree) = screen_with_children(children, "none");
    let holder = rect(&tree, "holder");
    let top = rect(&tree, "top-fill");
    assert_eq!((top.1 - holder.1, top.3, top.2), (10.0, 190.0, 50.0));
    let bottom = rect(&tree, "bottom-fill");
    assert_eq!((bottom.1 - holder.1, bottom.3), (0.0, 190.0));
    let center = rect(&tree, "center-fill");
    assert_eq!((center.1 - holder.1, center.3), (0.0, 200.0));
}

#[test]
fn absolute_fill_on_both_axes_covers_the_parent_from_the_offset() {
    let children = json!([
        {"id": "both", "type": "frame", "position": {"x": 5, "y": 10}, "size": {"w": "fill", "h": "fill"}},
        {"id": "cover", "type": "frame", "position": {"x": 0, "y": 0}, "constraints": {"h": "center", "v": "center"}, "size": {"w": "fill", "h": "fill"}}
    ]);
    let (_, tree) = screen_with_children(children, "none");
    let holder = rect(&tree, "holder");
    let both = rect(&tree, "both");
    assert_eq!(
        (both.0 - holder.0, both.1 - holder.1, both.2, both.3),
        (5.0, 10.0, 195.0, 190.0)
    );
    let cover = rect(&tree, "cover");
    assert_eq!(
        (cover.0 - holder.0, cover.1 - holder.1, cover.2, cover.3),
        (0.0, 0.0, 200.0, 200.0)
    );
}
