use std::path::Path;

use protodactyl_layout::{LayoutTree, layout_screen};
use protodactyl_model::{LayoutMode, Position, Project, ResolvedScreen, ScreenRef, resolve_screen};
use protodactyl_text::FontSet;

fn resolved_fixture_screen(project_name: &str, screen_name: &str) -> ResolvedScreen {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(project_name);
    let project = Project::load(&root).unwrap();
    resolve_screen(
        &project,
        &ScreenRef::parse(screen_name).unwrap(),
        None,
        None,
    )
    .unwrap()
}

fn layout_fixture_screen(project_name: &str, screen_name: &str) -> LayoutTree {
    let screen = resolved_fixture_screen(project_name, screen_name);
    layout_screen(&screen, &mut FontSet::new()).unwrap()
}

fn layout_basic(screen_name: &str) -> LayoutTree {
    layout_fixture_screen("render", screen_name)
}

#[test]
fn login_column_boxes() {
    let tree = layout_basic("login");
    assert_eq!((tree.width, tree.height), (412.0, 915.0));
    let title = tree.find("title").unwrap();
    assert_eq!((title.x, title.y), (24.0, 24.0));
    assert_eq!(title.w, 364.0);
    let submit = tree.find("submit").unwrap();
    assert_eq!((submit.w, submit.h), (364.0, 48.0));
    assert_eq!(submit.y + submit.h, 915.0 - 24.0);
}

#[test]
fn spacer_fill_takes_remaining_space() {
    let tree = layout_basic("login");
    let password = tree.find("password").unwrap();
    let spacer = tree.find("spacer").unwrap();
    let submit = tree.find("submit").unwrap();
    assert_eq!(spacer.y, password.y + password.h + 16.0);
    assert_eq!(spacer.y + spacer.h + 16.0, submit.y);
}

#[test]
fn row_justify_center_and_gap() {
    let tree = layout_fixture_screen("render", "row-cases");
    let a = tree.find("a").unwrap();
    let b = tree.find("b").unwrap();
    assert_eq!(b.x - (a.x + a.w), 8.0);
    assert_eq!(a.x, 412.0 - (b.x + b.w));
}

#[test]
fn hidden_nodes_take_no_space() {
    let tree = layout_fixture_screen("render", "row-cases");
    assert!(tree.find("hidden").is_none());
}

#[test]
fn layout_is_deterministic() {
    assert_eq!(
        format!("{:?}", layout_basic("login")),
        format!("{:?}", layout_basic("login"))
    );
}

#[test]
fn none_layout_positions_children() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/render");
    let project = Project::load(&root).unwrap();
    let mut screen = resolve_screen(
        &project,
        &ScreenRef::parse("row-cases").unwrap(),
        None,
        None,
    )
    .unwrap();
    screen.root.layout.as_mut().unwrap().mode = LayoutMode::None;
    let mut copy = screen.root.children[0].clone();
    copy.id = "row-copy".to_string();
    copy.position = Some(Position {
        x: 12.0,
        y: 8.0,
        absolute: false,
    });
    screen.root.children.push(copy);
    let tree = layout_screen(&screen, &mut FontSet::new()).unwrap();
    let row = tree.find("row").unwrap();
    let row_copy = tree.find("row-copy").unwrap();
    assert_eq!((row.x, row.y), (0.0, 0.0));
    assert_eq!((row_copy.x, row_copy.y), (12.0, 8.0));
}

#[test]
fn hug_text_uses_shaped_size_and_populates_text() {
    let tree = layout_fixture_screen("render", "text-cases");
    let layout_box = tree.find("hug-text").unwrap();
    let shaped = layout_box.text.as_ref().unwrap();
    assert_eq!(shaped.lines.len(), 1);
    assert!((layout_box.w - shaped.width).abs() <= 1.0 / 64.0);
    assert_eq!(layout_box.h, shaped.height);
}

#[test]
fn narrow_column_text_wraps_and_matches_box_height() {
    let tree = layout_fixture_screen("render", "text-cases");
    let layout_box = tree.find("wrapped-text").unwrap();
    let shaped = layout_box.text.as_ref().unwrap();
    assert!(shaped.lines.len() >= 2);
    assert_eq!(layout_box.h, shaped.height);
}

#[test]
fn hug_text_rounding_does_not_add_a_line() {
    let screen = resolved_fixture_screen("render", "text-cases");
    let node = screen
        .root
        .children
        .iter()
        .find(|node| node.id == "rounding-case")
        .unwrap();
    let mut fonts = FontSet::new();
    let natural = fonts.shape(
        node.text.as_deref().unwrap(),
        node.text_style.as_ref().unwrap(),
        None,
        node.max_lines,
        node.overflow,
        node.text_align,
    );
    let quantized_width = (natural.width * 64.0).round() / 64.0;
    assert!(natural.width > quantized_width);
    assert_eq!(natural.lines.len(), 1);
    let tree = layout_screen(&screen, &mut FontSet::new()).unwrap();
    let layout_box = tree.find("rounding-case").unwrap();
    let shaped = layout_box.text.as_ref().unwrap();
    assert_eq!(shaped.lines.len(), 1);
    assert_eq!(layout_box.h, shaped.height);
}
