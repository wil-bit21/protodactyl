use super::field::Field;
use super::icons::icon;
use super::menu::Item;
use super::shell::{Shell, on};
use super::theme::{LEFT, Look, RADIUS, ROW, TOP_BAR, look};
use super::widgets::{Button, floating, hairline, panel_head, quiet};
use crate::editor::{LeftTab, Place};
use crate::logic::target::LayoutRequest;
use crate::project::store::Canvas;
use gpui::prelude::*;
use gpui::{
    AnyElement, Context, KeyDownEvent, MouseButton, Pixels, Point, Role, SharedString, Window, div,
    point, px,
};

const TABS: [(&str, &str, LeftTab); 3] = [
    ("left-layers", "Layers", LeftTab::Layers),
    ("left-components", "Components", LeftTab::Components),
    ("left-tokens", "Tokens", LeftTab::Tokens),
];

/// The size the small picture beside a pointed-at row fits into.
const THUMB: (f64, f64) = (148.0, 212.0);

/// A row of the list: a screen, or one of its states.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spot {
    pub screen: String,
    pub state: Option<String>,
}

impl Spot {
    fn reference(&self) -> String {
        match &self.state {
            Some(state) => format!("{}@{state}", self.screen),
            None => self.screen.clone(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    State,
    Rename,
}

/// The small form under the head of the list, for the row it was opened on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenForm {
    asked: Asked,
    at: Spot,
    draft: String,
}

/// One line of a list in the side panels.
pub fn row(id: impl Into<gpui::ElementId>, active: bool, look: Look) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.0))
        .h(ROW)
        .px(px(6.0))
        .rounded(RADIUS)
        .border_1()
        .border_color(look.app.opacity(0.0))
        .focus_visible(|style| style.border_color(look.ring))
        .cursor_pointer()
        .when(active, |this| this.bg(look.active))
        .when(!active, |this| this.hover(|style| style.bg(look.hover)))
}

impl Shell {
    pub fn render_left(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx);
        let left = self.editor().map_or(LeftTab::Layers, |editor| editor.left);
        let tabs = TABS.map(|(id, text, tab)| {
            div()
                .track_focus(&self.left_tabs[tab as usize])
                .rounded(RADIUS)
                .child(Button::tab(id, text, left == tab).on_click(on(
                    cx,
                    move |shell, window, cx| {
                        shell.choose_left(tab, window, cx);
                    },
                )))
        });
        let tabs = div()
            .id("left-tabs")
            .role(Role::TabList)
            .aria_label("Layers, components and tokens")
            .on_key_down(cx.listener(move |shell, event: &KeyDownEvent, window, cx| {
                let step = match event.keystroke.key.as_str() {
                    "right" => 1,
                    "left" => TABS.len() - 1,
                    _ => return,
                };
                let next = TABS[(left as usize + step) % TABS.len()].2;
                shell.choose_left(next, window, cx);
                window.focus(&shell.left_tabs[next as usize], cx);
                cx.stop_propagation();
                cx.notify();
            }))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(2.0))
            .h(px(40.0))
            .px(px(8.0))
            .children(tabs);
        let place = match left {
            LeftTab::Layers => Place::Layers,
            LeftTab::Components => Place::Components,
            LeftTab::Tokens => Place::Tokens,
        };
        let body = match left {
            LeftTab::Layers => self.render_layers(window, cx).into_any_element(),
            LeftTab::Components => self.render_components(window, cx).into_any_element(),
            LeftTab::Tokens => self.render_token_groups(cx).into_any_element(),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_shrink(1.0)
                    .min_h(px(88.0))
                    .max_h(gpui::relative(0.4))
                    .child(self.render_screens(cx)),
            )
            .child(hairline(look))
            .child(tabs)
            .children(self.render_notice(place, look, cx))
            .child(div().flex_1().min_h_0().child(body))
    }

    pub fn choose_left(&mut self, tab: LeftTab, window: &mut Window, cx: &mut Context<Self>) {
        self.edit(window, cx, |editor| {
            if tab == LeftTab::Tokens {
                editor.show_tab(crate::editor::Tab::Design);
            }
            editor.show_left(tab);
        });
    }

    /// Every screen with its states below it.
    fn screen_rows(&self) -> Vec<Spot> {
        let Some(editor) = self.editor() else {
            return Vec::new();
        };
        let mut rows = Vec::new();
        for screen in editor.store.screens() {
            let states = editor.store.states(&screen);
            let of = |state| Spot {
                screen: screen.clone(),
                state,
            };
            rows.push(of(None));
            rows.extend(states.into_iter().map(|state| of(Some(state))));
        }
        rows
    }

    /// The row of what is open.
    fn open_spot(&self) -> Option<Spot> {
        let editor = self.editor()?;
        Some(Spot {
            screen: editor.screen.clone()?,
            state: editor.state.clone(),
        })
    }

    fn choose(&mut self, spot: &Spot, window: &mut Window, cx: &mut Context<Self>) {
        self.edit(window, cx, |editor| {
            editor.choose_screen(&spot.screen, spot.state.as_deref());
        });
    }

    fn ask(&mut self, asked: Asked, cx: &mut Context<Self>) {
        let Some(at) = self.open_spot() else { return };
        self.change(cx, |editor| editor.alert = None);
        let same = |form: &ScreenForm| form.asked == asked && form.at == at;
        self.screen_form = match self.screen_form.take() {
            Some(form) if same(&form) => None,
            _ => Some(ScreenForm {
                asked,
                draft: match asked {
                    Asked::State => String::new(),
                    Asked::Rename => at.screen.clone(),
                },
                at,
            }),
        };
    }

    fn send_screen_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.screen_form.clone() else {
            return;
        };
        let (screen, draft) = (form.at.screen, form.draft.trim().to_owned());
        let done = self.edit(window, cx, |editor| match form.asked {
            Asked::State => editor.add_state(&screen, &draft),
            Asked::Rename => editor.rename_screen(&screen, &draft),
        });
        if done == Some(true) {
            self.screen_form = None;
            window.focus(&self.screens_focus, cx);
        }
    }

    fn remove_spot(&mut self, spot: &Spot, window: &mut Window, cx: &mut Context<Self>) {
        self.edit(window, cx, |editor| match &spot.state {
            Some(state) => editor.remove_state(&spot.screen, state, false),
            None => editor.remove_screen(&spot.screen, false),
        });
    }

    fn render_screens(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx);
        let open = self.open_spot();
        // The form belongs to the row it was opened on.
        if self.screen_form.as_ref().map(|form| &form.at) != open.as_ref() {
            self.screen_form = None;
        }
        let asked = self.screen_form.as_ref().map(|form| form.asked);
        let start = self.editor().and_then(|editor| editor.store.flows().start);
        let rows: Vec<AnyElement> = self
            .screen_rows()
            .into_iter()
            .map(|spot| {
                let active = open.as_ref() == Some(&spot);
                let is_start = start.as_deref() == Some(&*spot.reference());
                self.render_spot(spot, active, is_start, look, cx)
            })
            .collect();
        let empty = rows.is_empty();
        let tool = |id: &'static str, icon: &'static str, name: String| {
            Button::icon(id, icon, name)
                .small()
                .disabled(open.is_none())
        };
        let gone = match open.as_ref().map(|spot| (&spot.screen, &spot.state)) {
            Some((_, Some(state))) => format!("Delete state {state}"),
            Some((screen, None)) => format!("Delete screen {screen}"),
            None => "Delete screen".into(),
        };
        let (started, removed) = (open.clone(), open.clone());
        let actions = vec![
            tool("screens-start", "flag", "Start the flow here".into())
                .on_click(on(cx, move |shell, window, cx| {
                    if let Some(Spot { screen, state }) = started.clone() {
                        shell.edit(window, cx, |editor| {
                            editor.start_at(&screen, state.as_deref());
                        });
                    }
                }))
                .into_any_element(),
            tool("screens-rename", "pencil", "Rename screen".into())
                .active(asked == Some(Asked::Rename))
                .on_click(on(cx, |shell, _, cx| shell.ask(Asked::Rename, cx)))
                .into_any_element(),
            tool("screens-delete", "trash", gone)
                .on_click(on(cx, move |shell, window, cx| {
                    if let Some(spot) = &removed {
                        shell.remove_spot(spot, window, cx);
                    }
                }))
                .into_any_element(),
            tool("add-state", "copy-plus", "Add state".into())
                .active(asked == Some(Asked::State))
                .on_click(on(cx, |shell, _, cx| shell.ask(Asked::State, cx)))
                .into_any_element(),
            Button::icon("add-screen", "plus", "Add screen")
                .small()
                .on_click(on(cx, |shell, window, cx| {
                    shell.edit(window, cx, |editor| editor.add_screen());
                }))
                .into_any_element(),
        ];
        div()
            .flex()
            .flex_col()
            .min_h_0()
            .child(panel_head("Screens", actions, look))
            .children(self.render_notice(Place::Screens, look, cx))
            .children(self.render_screen_form(cx))
            .child(
                div()
                    .id("screens")
                    .role(Role::ListBox)
                    .aria_label("Screens")
                    .track_focus(&self.screens_focus)
                    .tab_index(0)
                    .on_key_down(cx.listener(Self::on_screens_key))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|shell, _, window, cx| {
                            window.focus(&shell.screens_focus, cx);
                        }),
                    )
                    .flex()
                    .flex_col()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(6.0))
                    .pb(px(8.0))
                    .when(empty, |this| {
                        this.child(quiet("No screens", look).px(px(6.0)))
                    })
                    .children(rows),
            )
    }

    fn render_screen_form(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let form = self.screen_form.as_ref()?;
        let (id, name, hint, send) = match form.asked {
            Asked::State => (
                "state-name",
                "State name",
                "state name, empty for the next free one",
                "Add",
            ),
            Asked::Rename => ("screen-id", "New screen id", "screen id", "Rename"),
        };
        let shell = cx.weak_entity();
        Some(
            div()
                .id("screens-form")
                .flex()
                .flex_none()
                .gap(px(4.0))
                .px(px(8.0))
                .pb(px(6.0))
                .child(
                    Field::new(
                        SharedString::from(format!("{id}-{}", form.at.reference())),
                        name,
                        form.draft.clone(),
                        move |text, _, cx| {
                            let _ = shell.update(cx, |shell, _| {
                                if let Some(form) = &mut shell.screen_form {
                                    form.draft = text.to_owned();
                                }
                            });
                            Ok(())
                        },
                    )
                    .mono(true)
                    .placeholder(hint)
                    .focused()
                    .leaving(on(cx, |shell, window, cx| {
                        shell.screen_form = None;
                        window.focus(&shell.screens_focus, cx);
                    }))
                    .in_form(on(cx, |shell, window, cx| {
                        shell.send_screen_form(window, cx)
                    })),
                )
                .child(
                    Button::new("screens-form-send", send)
                        .outline()
                        .on_click(on(cx, |shell, window, cx| {
                            shell.send_screen_form(window, cx)
                        })),
                )
                .into_any_element(),
        )
    }

    fn render_spot(
        &self,
        spot: Spot,
        active: bool,
        is_start: bool,
        look: Look,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let is_latest = spot.state.is_none()
            && self
                .editor()
                .is_some_and(|editor| editor.latest.as_ref() == Some(&spot.screen));
        let (name, drawing) = match &spot.state {
            Some(state) => (format!("@{state}"), "layers"),
            None => (spot.screen.clone(), "smartphone"),
        };
        let nested = spot.state.is_some();
        let (opened, pointed, menu) = (spot.clone(), spot.clone(), spot.clone());
        row(
            SharedString::from(format!("screen-{}", spot.reference())),
            active,
            look,
        )
        .role(Role::ListBoxOption)
        .aria_label(spot.reference())
        .aria_selected(active)
        .when(nested, |this| {
            this.pl(px(22.0))
                .text_color(if active { look.text } else { look.text_2 })
        })
        .child(icon(drawing, 14.0, look.text_2))
        .child(div().flex_1().min_w_0().truncate().child(name))
        .when(is_latest, |this| {
            this.child(
                div()
                    .id("latest-dot")
                    .flex_none()
                    .size(px(6.0))
                    .rounded_full()
                    .bg(look.pass)
                    .tooltip(|window, cx| {
                        gpui_component::tooltip::Tooltip::new("Latest activity").build(window, cx)
                    }),
            )
        })
        .when(is_start, |this| {
            this.child(
                div()
                    .text_size(px(11.0))
                    .text_color(look.text_2)
                    .child("Start"),
            )
        })
        .on_click(
            cx.listener(move |shell, event: &gpui::ClickEvent, window, cx| {
                shell.choose(&opened, window, cx);
                if event.click_count() == 2 && opened.state.is_none() {
                    shell.screen_form = None;
                    shell.ask(Asked::Rename, cx);
                }
            }),
        )
        .on_hover(cx.listener(move |shell, over: &bool, window, cx| {
            shell.pointed_screen = over.then(|| (pointed.clone(), window.mouse_position()));
            cx.notify();
        }))
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |shell, event: &gpui::MouseDownEvent, window, cx| {
                shell.show_screen_menu(&menu, event.position, window, cx);
            }),
        )
        .into_any_element()
    }

    fn show_screen_menu(
        &mut self,
        spot: &Spot,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.pointed_screen = None;
        self.choose(spot, window, cx);
        let items = self.screen_menu(spot, cx);
        self.show_menu(at, items, window, cx);
    }

    fn screen_menu(&self, spot: &Spot, cx: &mut Context<Self>) -> Vec<Item> {
        let start = self.editor().and_then(|editor| editor.store.flows().start);
        let is_start = start.as_deref() == Some(&*spot.reference());
        let (played, started, removed) = (spot.reference(), spot.clone(), spot.clone());
        let mut items = vec![
            Item::new(
                "Play from here",
                on(cx, move |shell, window, cx| shell.play(&played, window, cx)),
            )
            .icon("play"),
            Item::new(
                "Add state",
                on(cx, |shell, _, cx| shell.ask(Asked::State, cx)),
            )
            .icon("copy-plus"),
        ];
        if spot.state.is_none() {
            items.push(
                Item::new(
                    "Rename",
                    on(cx, |shell, _, cx| shell.ask(Asked::Rename, cx)),
                )
                .icon("pencil")
                .hint("F2"),
            );
        }
        if !is_start {
            items.push(
                Item::new(
                    "Start here",
                    on(cx, move |shell, window, cx| {
                        shell.edit(window, cx, |editor| {
                            editor.start_at(&started.screen, started.state.as_deref());
                        });
                    }),
                )
                .icon("flag"),
            );
        }
        items.push(
            Item::new(
                "Delete",
                on(cx, move |shell, window, cx| {
                    shell.remove_spot(&removed, window, cx)
                }),
            )
            .icon("trash")
            .danger()
            .apart(),
        );
        items
    }

    fn on_screens_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = &event.keystroke;
        if !self.screens_focus.is_focused(window)
            || key.modifiers.secondary(cx)
            || key.modifiers.alt
        {
            return;
        }
        let open = self.open_spot();
        match key.key.as_str() {
            "f2" if open.as_ref().is_some_and(|spot| spot.state.is_none()) => {
                self.screen_form = None;
                self.ask(Asked::Rename, cx);
            }
            "f10" if key.modifiers.shift => return self.menu_by_key(window, cx),
            "menu" => return self.menu_by_key(window, cx),
            step @ ("up" | "down") => {
                let rows = self.screen_rows();
                let at = rows.iter().position(|row| Some(row) == open.as_ref());
                let next = match (at, step) {
                    (None, _) => 0,
                    (Some(at), "down") => (at + 1).min(rows.len() - 1),
                    (Some(at), _) => at.saturating_sub(1),
                };
                if let Some(next) = rows.get(next).cloned() {
                    self.choose(&next, window, cx);
                }
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn menu_by_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rows = self.screen_rows();
        let Some(open) = self.open_spot() else { return };
        let at = rows.iter().position(|row| *row == open).unwrap_or(0) as f32;
        let place = point(px(30.0), TOP_BAR + px(36.0) + ROW * (at + 1.0));
        self.show_screen_menu(&open, place, window, cx);
        cx.stop_propagation();
    }

    /// A small picture of the screen under the pointer, beside the list.
    pub(super) fn render_thumb(&mut self, window: &Window, cx: &gpui::App) -> Option<AnyElement> {
        let look = look(cx);
        let (spot, at) = self.pointed_screen.clone()?;
        let open = self.open.as_mut()?;
        let canvas = Canvas::Screen(LayoutRequest {
            screen: spot.screen.clone(),
            state: spot.state.clone(),
            mode: open.editor.mode.clone(),
            device: open.editor.device.clone(),
        });
        let layout = open.editor.store.layout(&canvas).ok()?;
        let scale = (THUMB.0 / layout.width).min(THUMB.1 / layout.height);
        let slot = format!("thumb:{canvas:?}");
        let sharp = scale * f64::from(window.scale_factor());
        let picture = open
            .pictures
            .draw(&open.editor.store, &slot, &canvas, sharp, false)
            .ok()?;
        let lowest = window.viewport_size().height - px(THUMB.1 as f32 + 48.0);
        let top = (at.y - px(20.0)).min(lowest).max(TOP_BAR);
        Some(
            gpui::deferred(
                floating(look)
                    .absolute()
                    .left(LEFT + px(6.0))
                    .top(top)
                    .p(px(6.0))
                    .child(
                        gpui::img(picture.image)
                            .w(px((layout.width * scale) as f32))
                            .h(px((layout.height * scale) as f32))
                            .rounded(px(4.0)),
                    ),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }
}
