use super::command_form::CommandForm;
use super::icons::icon;
use super::shell::{Panel, Shell};
use super::theme::{RADIUS, look};
use super::widgets::{floating, mono};
use crate::editor::{Editor, LeftTab, Tab, Tool};
use crate::logic::commands::{self, Behaviour, behaviour_of};
use crate::logic::search::{Searchable, rank};
use crate::project::settings::ThemeChoice;
use gpui::prelude::*;
use gpui::{
    Context, Entity, FocusHandle, Role, ScrollHandle, SharedString, Subscription, WeakEntity,
    Window, div, px,
};
use gpui_component::FocusTrapElement;
use gpui_component::input::{Escape, Input, InputEvent, InputState, MoveDown, MoveUp};
use std::rc::Rc;

type Run = Rc<dyn Fn(&mut Shell, &mut Window, &mut Context<Shell>)>;

#[derive(Clone)]
struct Entry {
    /// Stays the same between runs, for the list of recent commands.
    id: String,
    title: String,
    /// What a command does, in a few words.
    detail: String,
    shortcut: String,
    /// What kind of thing this is, at the end of the row.
    tag: &'static str,
    words: Vec<String>,
    /// Only listed once something is typed, or when it was used lately.
    quiet: bool,
    act: EntryAct,
}

#[derive(Clone)]
enum EntryAct {
    Run(Run),
    /// Opens the form of a command.
    Fill(&'static commands::Command),
}

impl Entry {
    fn words(mut self, words: &str) -> Entry {
        self.words.extend(words.split(' ').map(str::to_owned));
        self
    }

    fn key(mut self, shortcut: impl Into<String>) -> Entry {
        self.shortcut = shortcut.into();
        self
    }

    fn quiet(mut self) -> Entry {
        self.quiet = true;
        self
    }
}

impl Searchable for Entry {
    fn id(&self) -> &str {
        &self.id
    }

    fn title(&self) -> &str {
        &self.title
    }

    fn keywords(&self) -> &[String] {
        &self.words
    }
}

pub struct Palette {
    shell: WeakEntity<Shell>,
    entries: Vec<Entry>,
    input: Entity<InputState>,
    at: usize,
    scroll: ScrollHandle,
    recent: Vec<String>,
    before: Option<FocusHandle>,
    /// Keeps the Tab key inside.
    trap: FocusHandle,
    pub(super) form: Option<CommandForm>,
    _heard: Subscription,
}

impl Palette {
    fn new(
        shell: WeakEntity<Shell>,
        entries: Vec<Entry>,
        recent: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Palette {
        let before = window.focused(cx);
        let input = cx.new(|cx| {
            let mut input = InputState::new(window, cx);
            input.set_placeholder("Type a command or an action", window, cx);
            input.focus(window, cx);
            input
        });
        let heard = cx.subscribe_in(
            &input,
            window,
            |palette, _, event, window, cx| match event {
                InputEvent::Change => {
                    palette.at = 0;
                    palette.scroll.scroll_to_item(0);
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => palette.choose(palette.at, window, cx),
                _ => {}
            },
        );
        Palette {
            shell,
            entries,
            input,
            at: 0,
            scroll: ScrollHandle::new(),
            recent,
            before,
            trap: cx.focus_handle(),
            form: None,
            _heard: heard,
        }
    }

    fn rows(&self, cx: &Context<Self>) -> Vec<Entry> {
        let query = self.input.read(cx).value().to_string();
        let blank = query.trim().is_empty();
        let mut entries = self.entries.clone();
        entries.retain(|entry| !blank || !entry.quiet || self.recent.contains(&entry.id));
        rank(entries, &query, &self.recent)
    }

    /// One row on, from the last to the first and back.
    fn step(&mut self, down: bool, cx: &mut Context<Self>) {
        let count = self.rows(cx).len().max(1);
        self.at = (self.at + if down { 1 } else { count - 1 }) % count;
        self.scroll.scroll_to_item(self.at);
        cx.notify();
    }

    /// From a form back to the list.
    pub(super) fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.form = None;
        self.input.update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    pub(super) fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(before) = self.before.take() {
            window.focus(&before, cx);
        }
        let shell = self.shell.clone();
        window.defer(cx, move |_, cx| {
            let _ = shell.update(cx, |shell, cx| {
                shell.palette = None;
                cx.notify();
            });
        });
    }

    fn choose(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self.rows(cx).into_iter().nth(at) else {
            return;
        };
        let shell = self.shell.clone();
        let run = match entry.act {
            EntryAct::Fill(command) => {
                self.form = Some(CommandForm::new(command));
                cx.notify();
                None
            }
            EntryAct::Run(run) => {
                self.close(window, cx);
                Some(run)
            }
        };
        window.defer(cx, move |window, cx| {
            let _ = shell.update(cx, |shell, cx| {
                shell.settings.ran(&entry.id);
                if let Some(run) = run {
                    run(shell, window, cx);
                }
                cx.notify();
            });
        });
    }

    /// Applies the filled form, and closes once it is written.
    pub(super) fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(plan) = self.form.as_mut().and_then(CommandForm::prepare) else {
            return cx.notify();
        };
        let (shell, palette) = (self.shell.clone(), cx.weak_entity());
        window.defer(cx, move |window, cx| {
            let done = shell.update(cx, |shell, cx| {
                shell.edit(window, cx, |editor| editor.perform(|view| plan(view)))
            });
            let failure = done.ok().flatten().and_then(Result::err);
            let _ = palette.update(cx, |palette, cx| match (failure, &mut palette.form) {
                (Some(failure), Some(form)) => {
                    form.refused(&failure);
                    cx.notify();
                }
                _ => palette.close(window, cx),
            });
        });
    }
}

impl Render for Palette {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx);
        let rows = self.rows(cx);
        let empty = rows.is_empty();
        let at = self.at;
        let mut lines = Vec::new();
        for (index, row) in rows.into_iter().enumerate() {
            let is_command = row.id.starts_with("cli:");
            let title = match is_command {
                true => mono(row.title.clone()).flex_none(),
                false => div().min_w_0().truncate().child(row.title.clone()),
            };
            let small = |text: String| {
                div()
                    .text_size(px(12.0))
                    .text_color(look.text_2)
                    .child(text)
            };
            lines.push(
                div()
                    .id(("palette-row", index))
                    .role(Role::ListBoxOption)
                    .aria_label(format!("{} {}", row.title, row.detail))
                    .aria_selected(index == at)
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(10.0))
                    .h(px(32.0))
                    .px(px(8.0))
                    .rounded(RADIUS)
                    .cursor_pointer()
                    .when(index == at, |this| this.bg(look.active))
                    .on_mouse_move(cx.listener(move |palette, _, _, cx| {
                        if palette.at != index {
                            palette.at = index;
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |palette, _, window, cx| {
                        palette.choose(index, window, cx);
                    }))
                    .child(title)
                    .child(small(row.detail).flex_1().min_w_0().truncate())
                    .when(!row.shortcut.is_empty(), |this| {
                        this.child(small(row.shortcut).flex_none())
                    })
                    .child(small(row.tag.into()).flex_none()),
            );
        }
        let box_ = floating(look)
            .id("palette")
            .role(Role::Dialog)
            .aria_label("Command palette")
            .w(px(640.0))
            .max_h(gpui::relative(0.7))
            .flex()
            .flex_col()
            .overflow_hidden()
            .capture_action(cx.listener(|palette, _: &MoveDown, _, cx| {
                cx.stop_propagation();
                palette.step(true, cx);
            }))
            .capture_action(cx.listener(|palette, _: &MoveUp, _, cx| {
                cx.stop_propagation();
                palette.step(false, cx);
            }))
            .capture_action(cx.listener(|palette, _: &Escape, window, cx| {
                cx.stop_propagation();
                palette.close(window, cx);
            }))
            .occlude();
        let box_ = match &self.form {
            Some(form) => box_.child(form.render(look, cx)),
            None => box_
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .h(px(42.0))
                        .pl(px(12.0))
                        .pr(px(8.0))
                        .border_b_1()
                        .border_color(look.border)
                        .child(icon("search", 14.0, look.text_2))
                        .child(
                            Input::new(&self.input)
                                .appearance(false)
                                .text_size(px(14.0)),
                        ),
                )
                .when(empty, |this| {
                    this.child(
                        div()
                            .p(px(12.0))
                            .text_color(look.text_2)
                            .child(SharedString::from("No command matches")),
                    )
                })
                .when(!empty, |this| {
                    this.child(
                        div()
                            .id("palette-list")
                            .role(Role::ListBox)
                            .aria_label("Results")
                            .flex()
                            .flex_col()
                            .min_h_0()
                            .p(px(6.0))
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .children(lines),
                    )
                }),
        };
        div()
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|palette, _, window, cx| palette.close(window, cx)),
            )
            .bg(look.scrim)
            .flex()
            .justify_center()
            .items_start()
            .pt(gpui::relative(0.08))
            .child(box_.focus_trap("palette", &self.trap))
    }
}

fn entry(
    tag: &'static str,
    id: impl Into<String>,
    title: impl Into<String>,
    run: impl Fn(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
) -> Entry {
    Entry {
        id: id.into(),
        title: title.into(),
        detail: String::new(),
        shortcut: String::new(),
        tag,
        words: vec![tag.into()],
        quiet: false,
        act: EntryAct::Run(Rc::new(run)),
    }
}

/// A command of the command line tool.
fn command(command: &'static commands::Command) -> Entry {
    let behaviour = behaviour_of(&command.name);
    let act = match (behaviour, command.name.as_str()) {
        (Behaviour::Form | Behaviour::Terminal, _) => EntryAct::Fill(command),
        (Behaviour::History, name) => {
            let back = name == "undo";
            EntryAct::Run(Rc::new(move |shell, window, cx| {
                shell.undo(back, window, cx);
            }))
        }
        (Behaviour::Editor, name) => {
            let panel = match name {
                "history" => Panel::Activity,
                _ => Panel::Problems,
            };
            EntryAct::Run(Rc::new(move |shell, _, _| shell.panel = Some(panel)))
        }
    };
    Entry {
        id: format!("cli:{}", command.name),
        title: command.name.clone(),
        detail: command.about.clone(),
        shortcut: match command.name.as_str() {
            "undo" => super::keys::shortcut("Z"),
            "redo" => super::keys::shortcut("Shift Z"),
            _ => String::new(),
        },
        tag: behaviour.tag(),
        words: commands::keywords_of(command),
        quiet: false,
        act,
    }
}

fn editor_tab(shell: &Shell) -> Option<Tab> {
    shell.editor().map(|editor| editor.tab)
}

impl Shell {
    pub fn open_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        super::field::settle(window, cx);
        let entries = self.commands();
        let shell = cx.weak_entity();
        let recent = self.settings.recent_commands.clone();
        self.palette = Some(cx.new(|cx| Palette::new(shell, entries, recent, window, cx)));
        cx.notify();
    }

    /// Everything that can be done right now, by name.
    fn commands(&self) -> Vec<Entry> {
        let mut list = vec![
            entry("go", "open-project", "Open project", |shell, window, cx| {
                shell.pick_folder(window, cx);
            })
            .key(super::keys::shortcut("O"))
            .words("folder"),
        ];
        let known = usize::from(self.open.is_some());
        for path in self.settings.recent.iter().skip(known) {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let (id, title) = (
                format!("open:{}", path.display()),
                format!("Open recent project: {name}"),
            );
            let path = path.clone();
            let act = move |shell: &mut Shell, window: &mut Window, cx: &mut Context<Shell>| {
                shell.open_folder(&path, window, cx);
            };
            list.push(entry("go", id, title, act).words("folder"));
        }
        for (theme, title) in [
            (ThemeChoice::System, "Editor theme: follow the system"),
            (ThemeChoice::Light, "Editor theme: light"),
            (ThemeChoice::Dark, "Editor theme: dark"),
        ] {
            if self.settings.theme != theme {
                let act = move |shell: &mut Shell, window: &mut Window, cx: &mut Context<Shell>| {
                    shell.choose_theme(theme, window, cx);
                };
                list.push(entry("view", title, title, act).words("appearance colors mode"));
            }
        }
        let motion = if self.reduces_motion() {
            "Play animations in the preview"
        } else {
            "Reduce motion in the preview"
        };
        list.push(
            entry("view", "reduce-motion", motion, |shell, _, cx| {
                shell.toggle_motion(cx);
            })
            .words("animation motion accessibility"),
        );
        let Some(editor) = self.editor() else {
            return list;
        };
        self.view_entries(editor, &mut list);
        self.canvas_entries(editor, &mut list);
        for id in editor.store.screens() {
            let to = id.clone();
            let title = format!("Go to screen: {id}");
            let act = move |shell: &mut Shell, window: &mut Window, cx: &mut Context<Shell>| {
                shell.edit(window, cx, |editor| {
                    editor.show_canvas();
                    editor.open_screen(&to, None);
                });
            };
            list.push(entry("go", format!("go:screen:{id}"), title, act).words("open screen"));
        }
        for path in editor.store.tokens.rows.iter().map(|row| &row.path) {
            let to = path.clone();
            let title = format!("Go to token: {path}");
            let act = move |shell: &mut Shell, window: &mut Window, cx: &mut Context<Shell>| {
                shell.show_tab(Tab::Design, window, cx);
                shell.edit(window, cx, |editor| {
                    editor.show_left(LeftTab::Tokens);
                    editor.token = Some(to.clone());
                });
            };
            let row = entry("go", format!("go:token:{path}"), title, act);
            list.push(row.words("open token").quiet());
        }
        for id in editor.store.components() {
            let to = id.clone();
            let title = format!("Go to component: {id}");
            let act = move |shell: &mut Shell, window: &mut Window, cx: &mut Context<Shell>| {
                shell.edit(window, cx, |editor| editor.focus_component(&to, None, 0));
            };
            let row = entry("go", format!("go:component:{id}"), title, act);
            list.push(row.words("open component").quiet());
        }
        list.extend(commands::all().iter().map(command));
        list
    }

    fn view_entries(&self, editor: &Editor, list: &mut Vec<Entry>) {
        if editor.modes().len() > 1 {
            let title = "Switch between light and dark mode";
            let act = |shell: &mut Shell, window: &mut Window, cx: &mut Context<Shell>| {
                shell.next_mode(window, cx);
            };
            list.push(
                entry("view", "switch-mode", title, act)
                    .key("M")
                    .words("theme mode"),
            );
        }
        if !editor.store.screens().is_empty() {
            let words = "preview prototype run simulate";
            let play = entry("view", "play", "Play the mockup", |shell, window, cx| {
                shell.toggle_preview(window, cx);
            });
            list.push(play.words(words));
            if let Some(screen) = editor.screen.clone() {
                let from = match &editor.state {
                    Some(state) => format!("{screen}@{state}"),
                    None => screen,
                };
                let title = "Play from this screen";
                let act = move |shell: &mut Shell, window: &mut Window, cx: &mut Context<Shell>| {
                    shell.play(&from, window, cx);
                };
                list.push(entry("view", "play-here", title, act).words(words));
            }
        }
        let on_canvas =
            editor.tab == Tab::Design && !editor.shows_tokens() && editor.component.is_none();
        for (tab, id, title, words, useful) in [
            (
                Tab::Design,
                "open-canvas",
                "Back to the screen canvas",
                "screen canvas",
                !on_canvas,
            ),
            (
                Tab::Flows,
                "open-flows",
                "Open the flows preview",
                "flow prototype links",
                editor.tab != Tab::Flows,
            ),
            (
                Tab::Compare,
                "open-compare",
                "Open the newest compare report",
                "compare report diff",
                !editor.reports.is_empty(),
            ),
            (
                Tab::Import,
                "open-import",
                "Open the newest import report",
                "import report capture",
                !editor.imports.is_empty(),
            ),
        ] {
            if !useful {
                continue;
            }
            let act = move |shell: &mut Shell, window: &mut Window, cx: &mut Context<Shell>| {
                if editor_tab(shell) != Some(tab) {
                    shell.show_tab(tab, window, cx);
                }
                shell.edit(window, cx, |editor| match tab {
                    Tab::Design => editor.show_canvas(),
                    Tab::Compare => editor.open_report(0),
                    _ => {}
                });
            };
            list.push(entry("view", id, title, act).words(words));
        }
        for (left, title) in [
            (LeftTab::Layers, "Show layers"),
            (LeftTab::Components, "Show components"),
            (LeftTab::Tokens, "Show tokens"),
        ] {
            let act = move |shell: &mut Shell, window: &mut Window, cx: &mut Context<Shell>| {
                if editor_tab(shell) != Some(Tab::Design) {
                    shell.show_tab(Tab::Design, window, cx);
                }
                shell.edit(window, cx, |editor| editor.show_left(left));
            };
            list.push(entry("view", title, title, act).words("panel tab list"));
        }
    }

    /// What is drawn or added on the canvas.
    fn canvas_entries(&self, editor: &Editor, list: &mut Vec<Entry>) {
        if let Some(screen) = editor.screen.clone() {
            for (tool, title, key, words) in [
                (Tool::Select, "Tool: select and move", "V", "pointer arrow"),
                (Tool::Frame, "Tool: draw a frame", "F", "container box"),
                (Tool::Rect, "Tool: draw a rectangle", "R", "shape square"),
                (
                    Tool::Ellipse,
                    "Tool: draw an ellipse",
                    "O",
                    "shape circle oval",
                ),
                (Tool::Text, "Tool: add text", "T", "label type"),
                (
                    Tool::Component,
                    "Tool: place a component",
                    "I",
                    "instance insert",
                ),
            ] {
                let act = move |shell: &mut Shell, window: &mut Window, cx: &mut Context<Shell>| {
                    shell.edit(window, cx, |editor| editor.show_canvas());
                    shell.set_tool(tool, window, cx);
                };
                list.push(entry("tool", title, title, act).key(key).words(words));
            }
            let title = "Toggle device frame";
            let act = |shell: &mut Shell, window: &mut Window, cx: &mut Context<Shell>| {
                shell.edit(window, cx, |editor| {
                    editor.show_canvas();
                    editor.framed = !editor.framed;
                });
            };
            let row = entry("view", "device-frame", title, act);
            list.push(row.key("Shift F").words("bezel phone status bar"));
            let title = format!("Add state to {screen}");
            let act = move |shell: &mut Shell, window: &mut Window, cx: &mut Context<Shell>| {
                shell.edit(window, cx, |editor| editor.add_state(&screen, ""));
            };
            list.push(entry("edit", "add-state", title, act).words("new"));
        }
        if editor.tab != Tab::Flows && !editor.shows_tokens() {
            let fit = entry("view", "zoom-fit", "Zoom to fit", |shell, _, cx| {
                shell.fit_canvas(cx);
            });
            list.push(fit.key("0").words("canvas whole reset"));
            let full = entry("view", "zoom-100", "Zoom to 100%", |shell, _, cx| {
                shell.zoom_to(1.0, cx);
            });
            list.push(full.key("1").words("canvas actual size"));
        }
        let screen = entry("edit", "add-screen", "Add screen", |shell, window, cx| {
            shell.edit(window, cx, |editor| editor.add_screen());
        });
        list.push(screen.words("new"));
        let component = entry(
            "edit",
            "add-component",
            "New component",
            |shell, window, cx| {
                shell.edit(window, cx, |editor| editor.add_component());
            },
        );
        list.push(component.words("add"));
    }

    pub fn toggle_motion(&mut self, cx: &mut Context<Self>) {
        let reduced = !self.reduces_motion();
        self.settings.reduce_motion = Some(reduced).filter(|wanted| *wanted != self.calm_system);
        self.settings.save();
        self.motion_changed(cx);
    }

    pub fn reduces_motion(&self) -> bool {
        self.settings.reduce_motion.unwrap_or(self.calm_system)
    }

    pub fn motion_changed(&mut self, cx: &mut Context<Self>) {
        let reduced = self.reduces_motion();
        cx.set_reduce_motion(reduced);
        if let Some(preview) = &self.preview {
            preview.update(cx, |preview, cx| preview.reduce_motion(reduced, cx));
        }
    }
}
