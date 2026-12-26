use std::path::Path;

use protodactyl_layout::{LayoutTree, layout_screen};
use protodactyl_model::{Project, ResolvedScreen, ScreenRef, resolve_screen};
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

#[test]
fn grid_three_columns() {
    let tree = layout_fixture_screen("render", "grid-cases");
    let cells: Vec<_> = ["c1", "c2", "c3", "c4"]
        .iter()
        .map(|id| tree.find(id).unwrap().clone())
        .collect();
    assert_eq!(cells[0].y, cells[2].y);
    assert_eq!(cells[3].x, cells[0].x);
    assert!(cells[3].y > cells[0].y);
    assert_eq!(cells[0].w, cells[1].w);
    assert_eq!(cells[1].x - cells[0].x - cells[0].w, 8.0);
    assert_eq!(cells[3].y - cells[0].y - cells[0].h, 8.0);
}

#[test]
fn constraints_place_children() {
    let tree = layout_fixture_screen("render", "absolute-cases");
    let stage = tree.find("stage").unwrap();
    let badge = tree.find("badge").unwrap();
    assert_eq!(badge.x + badge.w, stage.x + stage.w - 8.0);
    assert_eq!(badge.y, stage.y + 8.0);
    let bar = tree.find("bar").unwrap();
    assert_eq!((bar.x, bar.w), (stage.x + 16.0, stage.w - 32.0));
    let half = tree.find("half").unwrap();
    assert_eq!(half.w, stage.w * 0.5);
    let centered = tree.find("centered").unwrap();
    assert_eq!(
        centered.x + centered.w / 2.0,
        stage.x + stage.w / 2.0 + 10.0
    );
    assert_eq!(centered.y + centered.h / 2.0, stage.y + stage.h / 2.0 - 5.0);
    let bottom = tree.find("bottom-bar").unwrap();
    assert_eq!(bottom.y + bottom.h, stage.y + stage.h - 12.0);
    let vertical_half = tree.find("vertical-half").unwrap();
    assert_eq!(vertical_half.y, stage.y + stage.h * 0.1);
    assert_eq!(vertical_half.h, stage.h * 0.5);
    let stretched_height = tree.find("stretched-height").unwrap();
    assert_eq!(stretched_height.h, stage.h - 32.0);
    let root = tree.find("root").unwrap();
    let root_overlay = tree.find("root-overlay").unwrap();
    assert_eq!(root_overlay.x + root_overlay.w, root.x + root.w - 8.0);
    assert_eq!(root_overlay.y + root_overlay.h, root.y + root.h - 8.0);
}

#[test]
fn text_wraps_and_hugs() {
    let tree = layout_fixture_screen("render", "absolute-cases");
    let long = tree.find("long-text").unwrap();
    assert!(long.text.as_ref().unwrap().lines.len() >= 2);
    assert_eq!(long.h, long.text.as_ref().unwrap().height);
}
