use super::field;
use super::menu::{Item, MenuState};
use super::palette::Palette;
use super::pictures::Pictures;
use super::preview::Preview;
use super::theme::{self, look};
use crate::editor::{Editor, now_ms};
use crate::logic::geometry::{Camera, LayoutNode, Pt};
use crate::project::create::{self, Kit};
use crate::project::problems;
use crate::project::settings::{Settings, ThemeChoice};
use crate::project::system;
use crate::project::watch::{self, Change};
use gpui::prelude::*;
use gpui::{
    App, Bounds, Context, Entity, FocusHandle, PathPromptOptions, Pixels, Point, Render,
    Subscription, Task, Window, anchored, deferred, div, px,
};
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    Problems,
    Activity,
}

/// What is being renamed in one of the lists.
#[derive(Clone, PartialEq, Eq)]
pub enum Renaming {
    LayerName(String),
    LayerId(String),
    Token(String),
}

pub struct Message {
    pub text: String,
    pub at_ms: u64,
}

pub struct ContextMenu {
    pub at: Point<Pixels>,
    pub items: Vec<Item>,
    pub state: Entity<MenuState>,
}

pub struct OpenProject {
    pub editor: Editor,
    pub pictures: Pictures,
    _watch: Option<watch::Watch>,
    _heard: Task<()>,
    pub live: bool,
}

/// The one window of the app.
pub struct Shell {
    pub settings: Settings,
    pub open: Option<OpenProject>,
    /// A folder without a project that the person picked.
    pub empty_folder: Option<PathBuf>,
    pub problem: Option<String>,
    pub focus: FocusHandle,
    pub canvas_focus: FocusHandle,
    pub layers_focus: FocusHandle,
    pub layers_scroll: gpui::ScrollHandle,
    pub revealed: Option<String>,
    pub message: Option<Message>,
    /// A refusal that stays until it is dismissed.
    pub held: Option<String>,
    pub left_tabs: [FocusHandle; 3],
    pub screens_focus: FocusHandle,
    pub screen_form: Option<super::screens::ScreenForm>,
    /// The row of the screens list under the pointer, and where that is.
    pub pointed_screen: Option<(super::screens::Spot, Point<Pixels>)>,
    /// The list of layers for the other platform is unfolded.
    pub hidden_open: bool,
    pub panel: Option<Panel>,
    pub renaming: Option<Renaming>,
    pub context: Option<ContextMenu>,
    pub palette: Option<Entity<Palette>>,
    pub picker: Option<Entity<super::picker::Picker>>,
    pub preview: Option<Entity<Preview>>,
    pub canvas: CanvasState,
    pub flows: super::flows::Board,
    pub compare: super::compare::CompareState,
    pub insert: super::insert::Insert,
    pub link: Option<(String, crate::logic::flows::LinkForm)>,
    pub tokens: super::tokens::TokenView,
    pub schema: super::schema::SchemaForms,
    /// Which control a change was refused at, and why.
    pub refusal: Option<(String, String)>,
    /// Sides, corners and picture sources that are shown apart, by layer.
    pub apart: std::collections::HashMap<String, crate::logic::properties::Apart>,
    pub platform_value: Option<super::platform::NewValue>,
    /// A note that is being typed.
    pub note: String,
    /// The id that was just copied.
    pub copied: Option<String>,
    pub collapsed_sections: std::collections::BTreeSet<&'static str>,
    /// The system asks for less motion.
    pub calm_system: bool,
    /// When the last thing in the status bar happened, and how that age was written.
    pub shown_age: Option<(u64, String)>,
    _clock: gpui::Task<()>,
    _appearance: Subscription,
    _activation: Subscription,
}

pub struct CanvasState {
    pub view: Rc<Cell<Bounds<Pixels>>>,
    /// Nothing until the person moves it; the drawing is fitted to the room until then.
    pub camera: Option<Camera>,
    /// What the camera was set up for.
    pub shown: Option<String>,
    pub hover: Option<String>,
    pub space: bool,
    pub panning: Option<(Point<Pixels>, Pt)>,
    pub measuring: bool,
    /// The scale the drawing should have once zooming stops.
    pub zoomed_at: Option<Instant>,
    /// The warnings that were folded away.
    pub folded: Option<Vec<crate::logic::warnings::Warning>>,
}

impl Default for CanvasState {
    fn default() -> CanvasState {
        CanvasState {
            view: Rc::new(Cell::new(Bounds::default())),
            camera: None,
            shown: None,
            hover: None,
            space: false,
            panning: None,
            measuring: false,
            zoomed_at: None,
            folded: None,
        }
    }
}

/// A callback for a control that changes the shell.
pub fn on(
    cx: &Context<Shell>,
    act: impl Fn(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
) -> impl Fn(&mut Window, &mut App) + 'static {
    let shell = cx.weak_entity();
    move |window, cx| {
        let _ = shell.update(cx, |shell, cx| {
            act(shell, window, cx);
            cx.notify();
        });
    }
}

impl Shell {
    pub fn new(
        root: Option<PathBuf>,
        settings: Settings,
        window: &mut Window,
        cx: &mut Context<Shell>,
    ) -> Shell {
        theme::apply(settings.theme, window, cx);
        let appearance = cx.observe_window_appearance(window, |shell: &mut Shell, window, cx| {
            theme::apply(shell.settings.theme, window, cx);
            cx.notify();
        });
        let activation = cx.observe_window_activation(window, |shell: &mut Shell, window, cx| {
            if !window.is_window_active() {
                return shell.let_go(window, cx);
            }
            let calm = system::reduces_motion();
            if shell.calm_system != calm {
                shell.calm_system = calm;
                shell.motion_changed(cx);
            }
        });
        // The age in the status bar grows while nothing else happens.
        let clock = cx.spawn(async move |shell, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let ticked = shell.update(cx, |shell: &mut Shell, cx| {
                    let age = shell.shown_age.as_ref();
                    if age.is_some_and(|(at, text)| super::status::ago(*at) != *text) {
                        cx.notify();
                    }
                });
                if ticked.is_err() {
                    return;
                }
            }
        });
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let mut shell = Shell {
            settings,
            open: None,
            empty_folder: None,
            problem: None,
            canvas_focus: cx.focus_handle(),
            layers_focus: cx.focus_handle(),
            layers_scroll: Default::default(),
            revealed: None,
            focus,
            message: None,
            held: None,
            left_tabs: std::array::from_fn(|_| cx.focus_handle()),
            screens_focus: cx.focus_handle(),
            screen_form: None,
            pointed_screen: None,
            hidden_open: false,
            panel: None,
            renaming: None,
            context: None,
            palette: None,
            picker: None,
            refusal: None,
            apart: Default::default(),
            platform_value: None,
            note: String::new(),
            copied: None,
            preview: None,
            canvas: CanvasState::default(),
            flows: Default::default(),
            compare: super::compare::CompareState::new(cx),
            insert: Default::default(),
            link: None,
            tokens: Default::default(),
            schema: Default::default(),
            collapsed_sections: Default::default(),
            calm_system: system::reduces_motion(),
            shown_age: None,
            _clock: clock,
            _appearance: appearance,
            _activation: activation,
        };
        shell.motion_changed(cx);
        if let Some(root) = root {
            shell.open_folder(&root, window, cx);
        }
        shell
    }

    /// The window lost the pointer and the keys, so nothing may go on that needs them.
    fn let_go(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.canvas.panning = None;
        self.canvas.space = false;
        self.canvas.measuring = false;
        cx.stop_active_drag(window);
        if self.editor().is_some_and(|editor| editor.has_gesture()) {
            self.change(cx, Editor::cancel);
        }
        cx.notify();
    }

    pub fn editor(&self) -> Option<&Editor> {
        self.open.as_ref().map(|open| &open.editor)
    }

    /// Changes the open project, writing any half-typed value first.
    pub fn edit<T>(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        act: impl FnOnce(&mut Editor) -> T,
    ) -> Option<T> {
        // Text on the canvas is written here and now: the next step could take it away.
        let typing = self.editor().is_some_and(|editor| editor.typing.is_some());
        if typing && let Some(text) = field::hand_over(cx) {
            self.change(cx, |editor| editor.finish_typing(&text));
        }
        field::settle(window, cx);
        self.change(cx, act)
    }

    pub fn change<T>(
        &mut self,
        cx: &mut Context<Self>,
        act: impl FnOnce(&mut Editor) -> T,
    ) -> Option<T> {
        let open = self.open.as_mut()?;
        let revision = open.editor.store.revision();
        let done = act(&mut open.editor);
        if open.editor.store.revision() != revision {
            open.editor.problems = None;
        }
        cx.notify();
        Some(done)
    }

    pub fn say(&mut self, text: impl Into<String>, is_error: bool) {
        if is_error {
            self.held = Some(text.into());
        } else {
            self.message = Some(Message {
                text: text.into(),
                at_ms: now_ms(),
            });
        }
    }

    pub fn pick_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Open project".into()),
        });
        cx.spawn_in(window, async move |shell, cx| {
            let Ok(picked) = picked.await else { return };
            let _ = shell.update_in(cx, |shell, window, cx| match picked {
                Ok(Some(paths)) => {
                    if let Some(path) = paths.first() {
                        shell.open_folder(path, window, cx);
                    }
                }
                Ok(None) => {}
                Err(error) => {
                    shell.problem = Some(format!("The folder window did not open: {error}"));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn open_folder(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        self.empty_folder = None;
        self.problem = None;
        let path = if path.file_name().is_some_and(|name| name == "design") {
            path.parent().unwrap_or(path)
        } else {
            path
        };
        let path = std::path::absolute(path).unwrap_or_else(|_| path.into());
        if path.is_dir() && !path.join("design/protodactyl.json").is_file() {
            self.close_project();
            self.empty_folder = Some(path);
            return cx.notify();
        }
        match Editor::open(&path) {
            Ok(editor) => self.adopt(editor, window, cx),
            Err(error) => {
                self.close_project();
                self.problem = Some(match error.hint {
                    Some(hint) => format!("{}. {hint}", error.message),
                    None => error.message,
                });
            }
        }
        cx.notify();
    }

    pub fn close_project(&mut self) {
        self.preview = None;
        self.palette = None;
        self.picker = None;
        self.refusal = None;
        self.apart.clear();
        self.platform_value = None;
        self.note.clear();
        self.panel = None;
        self.renaming = None;
        self.link = None;
        self.tokens = Default::default();
        self.schema = Default::default();
        self.message = None;
        self.held = None;
        self.screen_form = None;
        self.pointed_screen = None;
        self.open = None;
        self.canvas = CanvasState::default();
        self.flows = Default::default();
        self.compare.reset();
        self.insert = Default::default();
    }

    pub fn create_here(&mut self, kit: Kit, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = self.empty_folder.clone() else {
            return;
        };
        match create::create(&folder, kit) {
            Ok(()) => self.open_folder(&folder, window, cx),
            Err(error) => {
                self.problem = Some(error.message);
                cx.notify();
            }
        }
    }

    fn adopt(&mut self, editor: Editor, window: &mut Window, cx: &mut Context<Self>) {
        self.close_project();
        let root = editor.store.root.clone();
        // Tests run on their own clock, which a thread of its own would upset.
        let watching = (!cfg!(test)).then(|| watch::watch(&editor.store.design()));
        let (watch, batches) = watching.and_then(Result::ok).unzip();
        let live = watch.is_some();
        let (sender, receiver) = futures::channel::mpsc::unbounded();
        if let Some(batches) = batches {
            std::thread::spawn(move || {
                while let Some(batch) = batches.next() {
                    if sender.unbounded_send(batch).is_err() {
                        break;
                    }
                }
            });
        }
        let heard = cx.spawn_in(window, async move |shell, cx| {
            let mut receiver = receiver;
            while let Some(batch) = futures::StreamExt::next(&mut receiver).await {
                let done = shell.update_in(cx, |shell, window, cx| shell.heard(&batch, window, cx));
                if done.is_err() {
                    break;
                }
            }
        });
        theme::add_project_fonts(&editor.store.manifest(), &editor.store.design(), cx);
        let name = editor.store.manifest().name.clone();
        window.set_window_title(&format!("{name} - Protodactyl"));
        self.open = Some(OpenProject {
            editor,
            pictures: Pictures::default(),
            _watch: watch,
            _heard: heard,
            live,
        });
        self.settings.opened(&root);
    }

    fn heard(&mut self, batch: &[Change], window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = &mut self.open else { return };
        for change in batch {
            if let Change::Asset(key) = change {
                open.editor.store.asset_changed(key);
            }
        }
        let revision = open.editor.store.revision();
        if batch.iter().any(|change| *change != Change::Report) {
            open.editor.reload();
        }
        if batch.contains(&Change::Report) {
            open.editor.reload_reports();
        }
        let changed = open.editor.store.revision() != revision;
        let news = open.editor.news.take();
        if changed {
            open.editor.problems = None;
        }
        if let Some(news) = news {
            self.say(news, false);
        }
        if changed && let Some(preview) = &self.preview {
            preview.update(cx, |preview, cx| preview.reload(cx));
        }
        let _ = window;
        cx.notify();
    }

    pub fn choose_theme(
        &mut self,
        theme: ThemeChoice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.settings.theme = theme;
        self.settings.save();
        theme::apply(theme, window, cx);
        cx.notify();
    }

    pub fn show_menu(
        &mut self,
        at: Point<Pixels>,
        items: Vec<Item>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let state = cx.new(|cx| MenuState::new(cx));
        cx.observe(&state, |shell, state, cx| {
            if !state.read(cx).open {
                shell.context = None;
            }
            cx.notify();
        })
        .detach();
        super::menu::open(&state, 0, window, cx);
        self.context = Some(ContextMenu { at, items, state });
        cx.notify();
    }

    pub fn list_problems(&mut self) {
        if let Some(open) = &mut self.open
            && open.editor.problems.is_none()
            && !open.editor.has_gesture()
        {
            let found = problems::collect(&open.editor.store.project());
            open.editor.problems = Some(found);
        }
    }

    pub fn undo(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let done = self.edit(
            window,
            cx,
            |editor| {
                if back { editor.undo() } else { editor.redo() }
            },
        );
        match done {
            Some(Ok(done)) => self.say(done, false),
            Some(Err(reason)) => self.say(reason, true),
            None => {}
        }
    }

    pub fn layers(&self) -> Option<LayoutNode> {
        self.editor()?.layers()
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx);
        self.list_problems();
        if let Some(open) = &mut self.open {
            open.pictures.sweep(window);
            if open.editor.is_pulsing() {
                window.request_animation_frame();
            }
        }
        let body = if self.open.is_some() {
            self.render_workspace(window, cx).into_any_element()
        } else {
            self.render_welcome(window, cx).into_any_element()
        };
        let context = self.context.as_ref().map(|menu| {
            deferred(
                anchored()
                    .position(menu.at)
                    .snap_to_window_with_margin(px(8.0))
                    .child(super::menu::list(
                        &menu.state,
                        menu.items.clone(),
                        px(180.0),
                        look,
                        cx,
                    )),
            )
            .with_priority(3)
        });
        div()
            .id("shell")
            .key_context("Shell")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_key_up(cx.listener(Self::on_key_up))
            .on_modifiers_changed(cx.listener(Self::on_modifiers))
            .on_action(
                cx.listener(|shell, _: &super::app::OpenFolder, window, cx| {
                    shell.pick_folder(window, cx);
                }),
            )
            .on_action(cx.listener(|shell, _: &super::app::Undo, window, cx| {
                shell.undo(true, window, cx);
            }))
            .on_action(cx.listener(|shell, _: &super::app::Redo, window, cx| {
                shell.undo(false, window, cx);
            }))
            .size_full()
            .flex()
            .flex_col()
            .bg(look.app)
            .text_color(look.text)
            .font_family(theme::UI_FONT)
            .text_size(px(13.0))
            .line_height(px(18.0))
            .child(self.render_top_bar(window, cx))
            .child(body)
            .children(context)
            .children(self.render_thumb(window, cx))
            .when_some(self.palette.clone(), |this, palette| this.child(palette))
            .when_some(self.picker.clone(), |this, picker| this.child(picker))
    }
}

impl Shell {
    fn render_workspace(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let right_w = if window.viewport_size().width < px(1200.0) {
            theme::RIGHT_NARROW
        } else {
            theme::RIGHT
        };
        use crate::editor::Tab;
        let look = look(cx);
        let tab = self.editor().map_or(Tab::Design, |editor| editor.tab);
        let centre = match (&self.preview, tab) {
            (Some(preview), Tab::Flows) => preview.clone().into_any_element(),
            (_, Tab::Flows) => self.render_flows(window, cx).into_any_element(),
            (_, Tab::Compare) => self.render_compare(window, cx).into_any_element(),
            (_, Tab::Import) => self.render_import(window, cx).into_any_element(),
            _ if self.editor().is_some_and(Editor::shows_tokens) => self.render_tokens(window, cx),
            _ => self.render_canvas(window, cx).into_any_element(),
        };
        let previewing = self.preview.is_some() && tab == Tab::Flows;
        let left = (!previewing).then(|| self.render_left(window, cx).into_any_element());
        let right = match tab {
            Tab::Design => Some(self.render_properties(window, cx).into_any_element()),
            Tab::Compare => Some(self.render_findings(window, cx).into_any_element()),
            Tab::Import => Some(self.render_import_panel(cx).into_any_element()),
            Tab::Flows if previewing => None,
            Tab::Flows => Some(self.render_properties(window, cx).into_any_element()),
        };
        let alert = self.render_alert(cx);
        let status = self.render_status(window, cx);
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .when_some(left, |this, left| {
                        this.child(div().flex_none().w(theme::LEFT).h_full().child(left))
                    })
                    .when(previewing, |this| this.pl(px(8.0)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .relative()
                            .overflow_hidden()
                            .rounded(theme::RADIUS_LARGE)
                            .border_1()
                            .border_color(look.border)
                            .bg(look.canvas)
                            .child(centre)
                            .children(alert),
                    )
                    .when(right.is_none(), |this| this.pr(px(8.0)))
                    .when_some(right, |this, right| {
                        this.child(div().flex_none().w(right_w).h_full().child(right))
                    }),
            )
            .child(status)
    }
}
