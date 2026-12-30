use super::gesture::Pointer;
use super::*;
use crate::logic::geometry::{Handle, pt};
use crate::logic::plans::plan_text;
use crate::logic::tree::Zone;
use crate::logic::value::{find, number_at};
use std::path::PathBuf;

fn copy_folder(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            if entry.file_name() != ".protodactyl" {
                copy_folder(&entry.path(), &target);
            }
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

pub(crate) fn example(name: &str) -> (tempfile::TempDir, PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let from = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/showcase")
        .join(name);
    copy_folder(&from.join("design"), &folder.path().join("design"));
    let root = folder.path().to_owned();
    (folder, root)
}

const SCREEN: &str = r##"{"schema": "protodactyl/1", "id": "home", "root": {
    "id": "root", "type": "frame", "layout": {"mode": "none"}, "size": {"w": "fill", "h": "fill"}, "fill": "#FFFFFF",
    "children": [
        {"id": "a", "type": "rect", "size": {"w": 60, "h": 60}, "position": {"x": 40, "y": 100}, "fill": "#112233"},
        {"id": "list", "type": "frame", "layout": {"mode": "column"}, "position": {"x": 40, "y": 300}, "size": {"w": 200, "h": 200},
         "children": [
            {"id": "one", "type": "rect", "size": {"w": 100, "h": 40}, "fill": "#112233"},
            {"id": "two", "type": "text", "text": "Hello"}
        ]}
    ]}, "states": {"empty": {"overrides": []}}}"##;

fn editor() -> (tempfile::TempDir, Editor) {
    let folder = tempfile::tempdir().unwrap();
    crate::project::create::create(folder.path(), crate::project::create::Kit::Blank).unwrap();
    std::fs::write(folder.path().join("design/screens/home.json"), SCREEN).unwrap();
    let editor = Editor::open(folder.path()).unwrap();
    (folder, editor)
}

fn at_point(x: f64, y: f64) -> Pointer {
    Pointer {
        client: pt(x, y),
        point: pt(x, y),
        zoom: 1.0,
        ..Pointer::default()
    }
}

fn number(editor: &Editor, node: &str, field: &str) -> Option<f64> {
    number_at(find(&editor.tree()?, node)?, field)
}

#[test]
fn dragging_a_layer_shows_it_and_writes_it_once() {
    let (_folder, mut editor) = editor();
    editor.press(at_point(60.0, 120.0));
    assert_eq!(editor.node.as_deref(), Some("a"));
    assert!(!editor.drag(at_point(61.0, 120.0)), "a click is not a drag");
    assert!(editor.drag(at_point(93.0, 133.0)));
    let shown = editor.root().unwrap();
    assert_eq!(shown.root.find("a").unwrap().rect[0], 73.0);
    assert_eq!(
        number(&editor, "a", "position.x"),
        Some(40.0),
        "not written yet"
    );
    editor.release(at_point(93.0, 133.0));
    assert_eq!(number(&editor, "a", "position.x"), Some(73.0));
    assert_eq!(editor.store.history.undo.last().unwrap().label, "move a");
    assert_eq!(editor.undo().as_deref(), Ok("Undo: move a"));
    assert_eq!(number(&editor, "a", "position.x"), Some(40.0));
    assert_eq!(editor.redo().as_deref(), Ok("Redo: move a"));
    assert_eq!(number(&editor, "a", "position.x"), Some(73.0));
}

/// Another program changing the project through the shared history.
fn outside(editor: &Editor, ops: Value) {
    use protodactyl_ops::run::{HistorySource, Record, WriteOpts, run_ops};
    let options = WriteOpts {
        dry_run: false,
        expect_rev: None,
        replace_assets_prefixes: Vec::new(),
        restore: false,
        record: Some(Record {
            label: "from outside".into(),
            source: HistorySource::Cli,
        }),
    };
    let ops = serde_json::from_value(ops).unwrap();
    run_ops(&editor.store.root, ops, &options, &Default::default()).unwrap();
}

fn put(node: &str, field: &str, value: Value) -> Value {
    serde_json::json!([{"op": "node.set", "screen": "home", "id": node, "set": {field: value}}])
}

#[test]
fn undo_only_takes_back_what_this_window_did() {
    let (folder, mut editor) = editor();
    outside(&editor, put("a", "position.y", 111.into()));
    editor.reload();
    assert_eq!(editor.undo().as_deref(), Ok("Nothing to undo"));
    assert_eq!(number(&editor, "a", "position.y"), Some(111.0));

    editor.select(Some("a"));
    editor.nudge(5.0, 0.0);
    outside(&editor, put("two", "text", "Bye".into()));
    editor.reload();
    assert!(editor.undo().is_ok());
    assert_eq!(number(&editor, "a", "position.x"), Some(40.0));
    let text = |editor: &Editor| find(&editor.tree().unwrap(), "two").unwrap()["text"].clone();
    assert_eq!(text(&editor), "Bye", "the other change stays");
    assert!(editor.redo().is_ok());
    assert_eq!(number(&editor, "a", "position.x"), Some(45.0));
    assert_eq!(text(&editor), "Bye");

    let mut again = Editor::open(folder.path()).unwrap();
    assert_eq!(again.undo().as_deref(), Ok("Nothing to undo"));
    assert_eq!(number(&again, "a", "position.x"), Some(45.0));
}

#[test]
fn undoing_a_new_id_keeps_the_layer_selected() {
    let (_folder, mut editor) = editor();
    editor.select(Some("one"));
    let rename = serde_json::json!({"op": "node.set", "screen": "home", "id": "one", "set": {"id": "first"}});
    editor.apply(|_| {
        Ok(Edit {
            batch: vec![rename.clone()],
            label: "rename one".into(),
        })
    });
    editor.select(Some("first"));
    editor.undo().unwrap();
    assert_eq!(editor.node.as_deref(), Some("one"));
}

#[test]
fn undo_refuses_when_the_same_value_was_changed_elsewhere() {
    let (_folder, mut editor) = editor();
    editor.select(Some("a"));
    editor.nudge(5.0, 0.0);
    outside(&editor, put("a", "position.x", 99.into()));
    editor.reload();
    let refused = editor.undo().unwrap_err();
    assert!(
        refused.starts_with("can't undo: screens/home.json changed since"),
        "{refused}"
    );
    assert_eq!(number(&editor, "a", "position.x"), Some(99.0));
}

#[test]
fn cancelling_a_drag_puts_the_layer_back() {
    let (_folder, mut editor) = editor();
    editor.press(at_point(60.0, 120.0));
    editor.drag(at_point(160.0, 220.0));
    editor.cancel();
    assert_eq!(editor.root().unwrap().root.find("a").unwrap().rect[0], 40.0);
    editor.release(at_point(160.0, 220.0));
    assert!(editor.store.history.undo.is_empty());
}

#[test]
fn a_layer_in_auto_layout_reorders() {
    let (_folder, mut editor) = editor();
    editor.press(at_point(60.0, 320.0));
    assert_eq!(editor.node.as_deref(), Some("one"));
    editor.drag(at_point(60.0, 480.0));
    assert!(editor.overlay.line.is_some());
    editor.release(at_point(60.0, 480.0));
    let layers = editor.layers().unwrap();
    let ids: Vec<_> = layers
        .find("list")
        .unwrap()
        .children
        .iter()
        .map(|c| c.id.clone())
        .collect();
    assert_eq!(ids, ["two", "one"]);
    editor.move_row("one", "two", Zone::Before);
    let layers = editor.layers().unwrap();
    assert_eq!(layers.find("list").unwrap().children[0].id, "one");
}

#[test]
fn a_handle_resizes_the_selected_layer() {
    let (_folder, mut editor) = editor();
    editor.select(Some("a"));
    editor.press_handle(Handle { x: 1, y: 1 }, pt(100.0, 160.0));
    editor.drag(at_point(120.0, 170.0));
    editor.release(at_point(120.0, 170.0));
    assert_eq!(number(&editor, "a", "size.w"), Some(80.0));
    assert_eq!(number(&editor, "a", "size.h"), Some(70.0));
}

#[test]
fn drawing_adds_and_selects_a_layer() {
    let (_folder, mut editor) = editor();
    editor.tool = Tool::Rect;
    editor.press(at_point(200.0, 100.0));
    editor.drag(at_point(240.0, 130.0));
    editor.release(at_point(240.0, 130.0));
    assert_eq!(editor.node.as_deref(), Some("rect-1"));
    assert_eq!(editor.tool, Tool::Select);
    assert_eq!(number(&editor, "rect-1", "size.w"), Some(40.0));
    editor.tool = Tool::Text;
    editor.press(at_point(200.0, 200.0));
    editor.release(at_point(200.0, 200.0));
    editor.finish_typing("Hi there");
    assert_eq!(editor.node.as_deref(), Some("text-1"));
}

#[test]
fn an_edit_in_a_state_leaves_the_base_alone() {
    let (_folder, mut editor) = editor();
    editor.open_screen("home", Some("empty"));
    let target = editor.target("two").unwrap();
    assert!(editor.apply(|view| plan_text(view, &target, "Nothing here")));
    let base = editor.store.base_node("home", "two").unwrap();
    assert_eq!(base["text"], "Hello");
    assert_eq!(
        find(&editor.tree().unwrap(), "two").unwrap()["text"],
        "Nothing here"
    );
    editor.duplicate_node("two");
    assert!(editor.alert.as_ref().unwrap().is_error);
}

#[test]
fn a_change_on_disk_shows_and_a_broken_file_keeps_the_last_good_one() {
    let (folder, mut editor) = editor();
    editor.select(Some("a"));
    let path = folder.path().join("design/screens/home.json");
    std::fs::write(&path, SCREEN.replace("\"id\": \"a\"", "\"id\": \"b\"")).unwrap();
    assert!(editor.reload());
    assert_eq!(editor.node, None, "the selected layer is gone");
    assert!(editor.has_node("b"));
    std::fs::write(&path, "{").unwrap();
    editor.reload();
    assert!(editor.store.broken.is_some());
    assert!(editor.has_node("b"));
    std::fs::write(&path, SCREEN).unwrap();
    editor.reload();
    assert!(editor.store.broken.is_none() && editor.has_node("a"));
}

#[test]
fn an_edit_after_an_outside_write_lands_on_the_newest_file() {
    let (folder, mut editor) = editor();
    let path = folder.path().join("design/screens/home.json");
    std::fs::write(&path, SCREEN.replace("Hello", "Bye")).unwrap();
    editor.select(Some("a"));
    editor.nudge(1.0, 0.0);
    assert_eq!(editor.alert, None);
    assert_eq!(number(&editor, "a", "position.x"), Some(41.0));
    assert_eq!(find(&editor.tree().unwrap(), "two").unwrap()["text"], "Bye");
}

#[test]
fn removing_a_used_screen_asks_first() {
    let (_folder, mut editor) = editor();
    editor.add_screen();
    assert_eq!(editor.screen.as_deref(), Some("screen-1"));
    let form = crate::logic::flows::LinkForm {
        to: "screen-1".into(),
        ..crate::logic::flows::LinkForm::of(None, "tap")
    };
    assert!(editor.apply(|view| crate::logic::flows::plan_link(view, "home/a", &form)));
    editor.remove_screen("screen-1", false);
    let alert = editor.alert.clone().unwrap();
    assert_eq!(
        alert.message,
        "Screen screen-1 is still used by the tap link from home/a."
    );
    editor.take_remedy();
    assert_eq!(editor.store.screens(), ["home"]);
    assert_eq!(editor.screen.as_deref(), Some("home"));
}

#[test]
fn a_deleted_screen_gives_way_to_the_one_beside_it() {
    let (_folder, mut editor) = editor();
    for _ in 0..3 {
        editor.add_screen();
    }
    editor.open_screen("screen-2", None);
    editor.remove_screen("screen-2", false);
    assert_eq!(editor.screen.as_deref(), Some("screen-3"));
    editor.remove_screen("screen-3", false);
    assert_eq!(editor.screen.as_deref(), Some("screen-1"));
}

#[test]
fn a_state_takes_the_typed_name_and_a_refused_name_says_so() {
    let (_folder, mut editor) = editor();
    assert!(editor.add_state("home", "loading"));
    assert_eq!(editor.state.as_deref(), Some("loading"));
    assert!(!editor.add_state("home", "loading"), "it is there already");
    assert_eq!(editor.alert.as_ref().unwrap().place, Place::Screens);
    editor.add_screen();
    assert!(!editor.rename_screen("screen-1", "home"));
    assert!(editor.store.screens().contains(&"screen-1".to_owned()));
}

#[test]
fn a_project_with_broken_files_opens_and_counts_them() {
    let (folder, _) = editor();
    let screens = folder.path().join("design/screens");
    std::fs::write(screens.join("bad.json"), "{").unwrap();
    std::fs::write(screens.join("worse.json"), "[").unwrap();
    let editor = Editor::open(folder.path()).unwrap();
    let broken = editor.store.broken.clone().unwrap();
    assert!(broken.contains("screens/bad.json is invalid"), "{broken}");
    assert!(broken.ends_with("(+1 more)"), "{broken}");
    assert!(editor.has_node("a"), "the good screen still opens");
}

#[test]
fn an_outside_write_is_listed_as_made_on_disk() {
    let (folder, mut editor) = editor();
    let path = folder.path().join("design/screens/home.json");
    std::fs::write(&path, SCREEN.replace("Hello", "Bye")).unwrap();
    editor.reload();
    let row = editor.activity().into_iter().next().unwrap();
    assert_eq!((row.who, row.files.as_str()), ("disk", "screens/home.json"));
}

#[test]
fn the_token_table_gives_way_to_the_canvas() {
    let (_folder, mut editor) = editor();
    editor.go_to(&crate::project::store::Spot::Tokens(Some(
        "color.primary".into(),
    )));
    assert!(editor.shows_tokens());
    assert_eq!(editor.token.as_deref(), Some("color.primary"));
    editor.show_canvas();
    assert!(!editor.shows_tokens() && editor.screen.is_some());
}

#[test]
fn a_component_opens_with_every_variant() {
    let (_folder, root) = example("food");
    let mut editor = Editor::open(&root).unwrap();
    let id = editor.store.components().first().cloned().unwrap();
    editor.focus_component(&id, None, 0);
    let layout = editor.root().unwrap();
    assert!(layout.root.find("v0").is_some());
    assert!(!editor.component_variants().is_empty());
    assert!(editor.selected().unwrap().component.is_some());
    let child = editor.component_layers().last().cloned();
    if let Some((node, ..)) = child {
        editor.select(Some(&format!("v0.{node}")));
        assert_eq!(editor.selected().unwrap().node, node);
        let shown = editor.selected_box_id().unwrap();
        assert!(layout.root.find(&shown).is_some(), "{shown}");
    }
}

#[test]
fn every_example_screen_lays_out_and_draws() {
    for name in ["food", "store"] {
        let (_folder, root) = example(name);
        let editor = Editor::open(&root).unwrap();
        assert!(!editor.store.screens().is_empty());
        for screen in editor.store.screens() {
            let canvas = Canvas::Screen(LayoutRequest {
                screen,
                state: None,
                mode: None,
                device: None,
            });
            editor.store.layout(&canvas).unwrap();
        }
        let image = editor
            .store
            .render(&editor.canvas().unwrap(), 0.5, true)
            .unwrap();
        assert!(image.width > 100);
    }
}

#[test]
fn a_project_opens_where_the_mockup_starts() {
    let (folder, _) = editor();
    let flows = folder.path().join("design/flows.json");
    for (start, state) in [("home@empty", Some("empty")), ("home@gone", None)] {
        let text = format!(r#"{{"schema": "protodactyl/1", "start": "{start}", "links": []}}"#);
        std::fs::write(&flows, text).unwrap();
        let editor = Editor::open(folder.path()).unwrap();
        assert_eq!(editor.screen.as_deref(), Some("home"));
        assert_eq!(editor.state.as_deref(), state);
    }
}
