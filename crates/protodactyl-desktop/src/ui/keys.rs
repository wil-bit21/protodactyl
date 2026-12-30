use super::shell::{Panel, Shell};
use crate::editor::keys::{Command, Stroke, command_of};
use crate::editor::{Editor, Tab, Tool};
use gpui::{Context, KeyDownEvent, KeyUpEvent, ModifiersChangedEvent, Window};
use gpui_component::WindowExt;

/// A shortcut with the command key, as this system writes it.
pub fn shortcut(key: &str) -> String {
    if cfg!(target_os = "macos") {
        format!("\u{2318}{key}")
    } else {
        format!("Ctrl {key}")
    }
}

impl Shell {
    pub fn on_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.open.is_none() || self.palette.is_some() || self.picker.is_some() {
            return;
        }
        let keystroke = &event.keystroke;
        let held = keystroke.modifiers;
        let stroke = Stroke {
            key: &keystroke.key,
            command: held.secondary(cx),
            shift: held.shift,
            alt: held.alt,
            held: event.is_held,
        };
        let typing = window.has_focused_input(cx);
        if keystroke.key == "space" && !typing {
            if !held.modified() && !self.canvas.space {
                self.canvas.space = true;
                cx.notify();
            }
            return;
        }
        let Some(command) = command_of(stroke) else {
            return;
        };
        if typing && command != Command::Palette {
            return;
        }
        if self.run_command(command, window, cx) {
            cx.stop_propagation();
            cx.notify();
        }
    }

    pub fn on_key_up(&mut self, event: &KeyUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key == "space" && self.canvas.space {
            self.canvas.space = false;
            cx.notify();
        }
    }

    pub fn on_modifiers(
        &mut self,
        event: &ModifiersChangedEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.canvas.measuring != event.modifiers.alt {
            self.canvas.measuring = event.modifiers.alt;
            cx.notify();
        }
    }

    fn run_command(
        &mut self,
        command: Command,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let tab = self.editor().map_or(Tab::Design, |editor| editor.tab);
        let on_tokens = self.editor().is_some_and(Editor::shows_tokens);
        match command {
            Command::Palette => self.open_palette(window, cx),
            Command::Undo => self.undo(true, window, cx),
            Command::Redo => self.undo(false, window, cx),
            Command::Mode if matches!(tab, Tab::Design | Tab::Flows) && !on_tokens => {
                self.next_mode(window, cx)
            }
            Command::Cancel => return self.escape(window, cx),
            Command::Play if tab == Tab::Flows => self.toggle_preview(window, cx),
            _ if tab == Tab::Flows || on_tokens => return false,
            Command::Closer => self.step_zoom(true, cx),
            Command::Further => self.step_zoom(false, cx),
            Command::Fit => self.fit_canvas(cx),
            Command::FullSize => self.zoom_to(1.0, cx),
            _ if tab != Tab::Design => return false,
            Command::Pick(tool) => self.set_tool(tool, window, cx),
            Command::Frame => {
                self.change(cx, |editor| editor.framed = !editor.framed);
            }
            Command::Play | Command::Mode => return false,
            // Elsewhere these keys belong to whatever has the keyboard.
            Command::Duplicate | Command::Remove | Command::Nudge(..)
                if !self.canvas_focus.is_focused(window) && !self.focus.is_focused(window) =>
            {
                return false;
            }
            Command::Duplicate | Command::Remove | Command::Nudge(..) => {
                let Some(node) = self.editor().and_then(selected_id) else {
                    return false;
                };
                self.edit(window, cx, |editor| match command {
                    Command::Duplicate => editor.duplicate_node(&node),
                    Command::Remove => editor.remove_node(&node, false),
                    Command::Nudge(dx, dy) => editor.nudge(dx, dy),
                    _ => {}
                });
            }
        }
        true
    }

    /// Leaves the innermost thing that is going on.
    fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.insert.open {
            self.close_insert();
            return true;
        }
        if self.preview.is_some() {
            self.stop_preview(window, cx);
            return true;
        }
        // The activity list stays until its button closes it.
        if self.panel == Some(Panel::Problems) {
            self.panel = None;
            return true;
        }
        self.change(cx, |editor| {
            if editor.has_gesture() {
                editor.cancel();
            } else if editor.typing.is_some() {
                editor.typing = None;
            } else if editor.tool != Tool::Select {
                editor.tool = Tool::Select;
                editor.pending_component = None;
                editor.alert = None;
            } else if editor.alert.is_some() {
                editor.alert = None;
            } else if editor.node.is_some() {
                editor.select(None);
            } else {
                return false;
            }
            true
        })
        .unwrap_or(false)
    }
}

fn selected_id(editor: &Editor) -> Option<String> {
    match &editor.component {
        Some(focus) => focus.node.clone(),
        None => editor.node.clone(),
    }
}
