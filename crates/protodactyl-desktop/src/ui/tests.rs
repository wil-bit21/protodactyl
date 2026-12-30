use super::app::set_up;
use super::shell::Shell;
use crate::editor::tests::example;
use crate::editor::{Tab, Tool};
use crate::logic::geometry::pt;
use crate::logic::value::number_at;
use crate::project::settings::Settings;
use gpui::prelude::*;
use gpui::{
    Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point, TestAppContext,
    VisualTestContext, point, px,
};
use gpui_component::Root;
use std::path::PathBuf;

fn open(root: Option<PathBuf>, cx: &mut TestAppContext) -> (Entity<Shell>, &mut VisualTestContext) {
    cx.update(set_up);
    let mut shell = None;
    let window = cx.add_window(|window, cx| {
        let made = cx.new(|cx| Shell::new(root, Settings::default(), window, cx));
        shell = Some(made.clone());
        Root::new(made, window, cx)
    });
    let cx = VisualTestContext::from_window(window.into(), cx).into_mut();
    cx.run_until_parked();
    (shell.unwrap(), cx)
}

fn redraw(cx: &mut VisualTestContext) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

#[gpui::test]
fn every_view_of_a_project_can_be_drawn(cx: &mut TestAppContext) {
    for name in ["food", "store"] {
        draw_everything(name, cx);
    }
}

fn draw_everything(name: &str, cx: &mut TestAppContext) {
    let (_folder, root) = example(name);
    let (shell, cx) = open(Some(root), cx);
    for tab in [Tab::Design, Tab::Flows, Tab::Compare, Tab::Import] {
        shell.update_in(cx, |shell, window, cx| shell.show_tab(tab, window, cx));
        redraw(cx);
    }
    shell.update(cx, |shell, cx| {
        shell.change(cx, |editor| {
            editor.show_left(crate::editor::LeftTab::Tokens)
        });
        shell.panel = Some(super::shell::Panel::Problems);
    });
    redraw(cx);
    shell.update(cx, |shell, cx| {
        shell.change(cx, |editor| {
            editor.show_tab(Tab::Design);
            editor.show_left(crate::editor::LeftTab::Components);
            if let Some(id) = editor.store.components().first() {
                editor.focus_component(&id.clone(), None, 0);
            }
        });
    });
    redraw(cx);
    let problem = shell.read_with(cx, |shell, _| shell.problem.clone());
    assert_eq!(problem, None);
}

#[gpui::test]
fn the_welcome_screen_needs_no_project(cx: &mut TestAppContext) {
    let (shell, cx) = open(None, cx);
    redraw(cx);
    assert!(shell.read_with(cx, |shell, _| shell.open.is_none()));
}

const HOME: &str = r##"{"schema": "protodactyl/1", "id": "home", "root": {
    "id": "root", "type": "frame", "layout": {"mode": "none"}, "size": {"w": "fill", "h": "fill"},
    "children": [
        {"id": "a", "type": "rect", "size": {"w": 60, "h": 60}, "position": {"x": 40, "y": 100}, "fill": "#112233"},
        {"id": "words", "type": "text", "text": "Hello", "position": {"x": 40, "y": 300}}]}}"##;

fn home() -> (tempfile::TempDir, PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    crate::project::create::create(folder.path(), crate::project::create::Kit::Blank).unwrap();
    let root = folder.path().to_owned();
    std::fs::write(root.join("design/screens/home.json"), HOME).unwrap();
    (folder, root)
}

/// A layer of the home screen as it is on disk.
fn on_disk(root: &std::path::Path, layer: &str) -> serde_json::Value {
    let bytes = std::fs::read(root.join("design/screens/home.json")).unwrap();
    let screen: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    crate::logic::value::find(&screen["root"], layer)
        .cloned()
        .unwrap_or_default()
}

/// Where a point of the design is in the window.
fn in_window(shell: &Entity<Shell>, x: f64, y: f64, cx: &VisualTestContext) -> Point<Pixels> {
    shell.read_with(cx, |shell, _| {
        let at = shell.camera().to_view(pt(x, y));
        shell.canvas.view.get().origin + point(px(at.x as f32), px(at.y as f32))
    })
}

fn type_on_canvas(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    cx.update(|window, _| window.activate_window());
    redraw(cx);
    let words = in_window(shell, 50.0, 308.0, cx);
    cx.simulate_event(MouseDownEvent {
        position: words,
        button: MouseButton::Left,
        click_count: 2,
        ..Default::default()
    });
    cx.simulate_event(MouseUpEvent {
        position: words,
        button: MouseButton::Left,
        click_count: 2,
        ..Default::default()
    });
    redraw(cx);
    shell.read_with(cx, |shell, _| {
        assert!(shell.editor().unwrap().typing.is_some())
    });
}

#[gpui::test]
fn leaving_a_text_unchanged_writes_nothing(cx: &mut TestAppContext) {
    let (_folder, root) = home();
    let (shell, cx) = open(Some(root.clone()), cx);
    type_on_canvas(&shell, cx);
    // Enter would also type a line break here, which only the test platform does.
    cx.simulate_keystrokes("escape");
    redraw(cx);
    assert_eq!(on_disk(&root, "words")["text"], "Hello");
    shell.read_with(cx, |shell, _| {
        assert!(shell.editor().unwrap().typing.is_none())
    });
}

#[gpui::test]
fn clicking_the_canvas_keeps_the_typed_text(cx: &mut TestAppContext) {
    let (_folder, root) = home();
    let (shell, cx) = open(Some(root.clone()), cx);
    type_on_canvas(&shell, cx);
    cx.simulate_input("Bye");
    let empty = in_window(&shell, 250.0, 500.0, cx);
    cx.simulate_click(empty, Modifiers::default());
    redraw(cx);
    assert_eq!(on_disk(&root, "words")["text"], "Bye");
}

#[gpui::test]
fn leaving_the_window_ends_a_drag_without_writing_it(cx: &mut TestAppContext) {
    let (_folder, root) = home();
    let (shell, cx) = open(Some(root.clone()), cx);
    cx.update(|window, _| window.activate_window());
    redraw(cx);
    let (from, to) = (
        in_window(&shell, 60.0, 120.0, cx),
        in_window(&shell, 160.0, 220.0, cx),
    );
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    assert!(shell.read_with(cx, |shell, _| shell.editor().unwrap().is_dragging()));
    cx.deactivate_window();
    cx.simulate_mouse_move(to, None, Modifiers::default());
    redraw(cx);
    assert_eq!(on_disk(&root, "a")["position"]["x"], 40);
    assert!(shell.read_with(cx, |shell, _| !shell.editor().unwrap().has_gesture()));
}

#[gpui::test]
fn keys_edit_the_selected_layer_and_undo_brings_it_back(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    crate::project::create::create(folder.path(), crate::project::create::Kit::Blank).unwrap();
    let file = folder.path().join("design/screens/home.json");
    let screen = r##"{"schema": "protodactyl/1", "id": "home", "root": {
        "id": "root", "type": "frame", "layout": {"mode": "none"}, "size": {"w": "fill", "h": "fill"},
        "children": [{"id": "a", "type": "rect", "size": {"w": 60, "h": 60}, "position": {"x": 40, "y": 100}, "fill": "#112233"}]}}"##;
    std::fs::write(&file, screen).unwrap();
    let (shell, cx) = open(Some(folder.path().into()), cx);
    let x = || {
        let bytes = std::fs::read(&file).unwrap();
        let screen: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let node = screen["root"]["children"].get(0).cloned();
        node.and_then(|node| number_at(&node, "position.x"))
    };
    shell.update(cx, |shell, cx| {
        shell.change(cx, |editor| {
            editor.open_screen("home", None);
            editor.select(Some("a"));
        });
    });
    redraw(cx);
    cx.simulate_keystrokes("shift-right");
    assert_eq!(x(), Some(48.0));
    cx.simulate_keystrokes("ctrl-z");
    assert_eq!(x(), Some(40.0));
    cx.simulate_keystrokes("ctrl-shift-z");
    assert_eq!(x(), Some(48.0));
    cx.simulate_keystrokes("delete");
    assert_eq!(x(), None);
    cx.simulate_keystrokes("ctrl-z r");
    assert_eq!(x(), Some(48.0));
    shell.read_with(cx, |shell, _| {
        assert_eq!(shell.editor().unwrap().tool, Tool::Rect);
    });
}

#[gpui::test]
fn the_preview_opens_plays_and_closes(cx: &mut TestAppContext) {
    let (_folder, root) = example("food");
    let (shell, cx) = open(Some(root), cx);
    shell.update_in(cx, |shell, window, cx| {
        shell.show_tab(Tab::Flows, window, cx)
    });
    redraw(cx);
    cx.simulate_keystrokes("p");
    redraw(cx);
    let preview = shell
        .read_with(cx, |shell, _| shell.preview.clone())
        .unwrap();
    assert!(!preview.read_with(cx, |preview, _| preview.screen().is_empty()));
    cx.simulate_keystrokes("escape");
    redraw(cx);
    assert!(shell.read_with(cx, |shell, _| shell.preview.is_none()));
}

#[gpui::test]
fn the_palette_finds_a_screen_and_goes_there(cx: &mut TestAppContext) {
    let (_folder, root) = example("store");
    let (shell, cx) = open(Some(root), cx);
    let last = shell.read_with(cx, |shell, _| {
        shell
            .editor()
            .unwrap()
            .store
            .screens()
            .last()
            .cloned()
            .unwrap()
    });
    cx.simulate_keystrokes("ctrl-k");
    redraw(cx);
    assert!(shell.read_with(cx, |shell, _| shell.palette.is_some()));
    cx.simulate_input(&format!("Go to screen: {last}"));
    cx.simulate_keystrokes("enter");
    redraw(cx);
    shell.read_with(cx, |shell, _| {
        assert!(shell.palette.is_none());
        assert_eq!(shell.editor().unwrap().screen, Some(last));
    });
}

#[gpui::test]
fn a_command_form_says_what_is_missing_and_writes_when_filled(cx: &mut TestAppContext) {
    let (_folder, root) = example("store");
    let (shell, cx) = open(Some(root), cx);
    let screens = |cx: &mut VisualTestContext| {
        shell.read_with(cx, |shell, _| shell.editor().unwrap().store.screens())
    };
    let before = screens(cx).len();
    cx.simulate_keystrokes("ctrl-k");
    redraw(cx);
    cx.simulate_input("add screen");
    cx.simulate_keystrokes("up down down enter");
    redraw(cx);
    let palette = shell.read_with(cx, |shell, _| shell.palette.clone().unwrap());
    let has_form =
        |cx: &mut VisualTestContext| palette.read_with(cx, |palette, _| palette.form.is_some());
    assert!(has_form(cx), "the second match is the command");
    cx.simulate_keystrokes("enter");
    redraw(cx);
    assert!(has_form(cx), "nothing is written while the id is missing");
    assert_eq!(screens(cx).len(), before);
    cx.simulate_input("extra");
    cx.simulate_keystrokes("enter");
    redraw(cx);
    assert!(shell.read_with(cx, |shell, _| shell.palette.is_none()));
    assert!(screens(cx).contains(&"extra".to_owned()));
}

#[gpui::test]
fn the_canvas_draws_the_screen_and_mode_that_are_chosen(cx: &mut TestAppContext) {
    let (_folder, root) = example("food");
    let (shell, cx) = open(Some(root), cx);
    let picture = |cx: &mut VisualTestContext| {
        redraw(cx);
        shell.update(cx, |shell, _| {
            let open = shell.open.as_mut().unwrap();
            open.pictures.last("canvas").unwrap().image
        })
    };
    let home = picture(cx);
    assert_eq!(picture(cx).id, home.id);
    shell.update(cx, |shell, cx| {
        shell.change(cx, |editor| editor.open_screen("dish", None))
    });
    let dish = picture(cx);
    assert_ne!(dish.id, home.id);
    shell.update(cx, |shell, cx| {
        shell.change(cx, |editor| editor.next_mode())
    });
    assert_ne!(picture(cx).id, dish.id);
}
