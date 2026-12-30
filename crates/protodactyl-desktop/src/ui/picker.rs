//! A window over the others to pick one thing: a token, an icon, a photo or a component.

use super::icons::icon;
use super::menu::{Menu, choices};
use super::pictures::Pictures;
use super::properties::{design_color, swatch};
use super::shell::Shell;
use super::theme::{Look, RADIUS, look};
use super::widgets::{Button, floating, mono};
use crate::logic::pickers::{self, Choice};
use gpui::prelude::*;
use gpui::{
    AnyElement, Context, Entity, FocusHandle, ObjectFit, Role, ScrollStrategy, SharedString,
    StyledImage, Subscription, UniformListScrollHandle, WeakEntity, Window, div, img, px,
    uniform_list,
};
use gpui_component::FocusTrapElement;
use gpui_component::input::{
    Escape, Input, InputEvent, InputState, MoveDown, MoveLeft, MoveRight, MoveUp,
};
use protodactyl_photos::PhotoEntry;
use serde_json::Value;
use std::rc::Rc;

const COLUMNS: usize = 4;
/// Photos are unpacked a few at a time, so that the window does not wait for them.
const PER_FRAME: usize = 3;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Token(&'static [&'static str]),
    Icon,
    Photo,
    Component,
}

type Pick = Rc<dyn Fn(&mut Shell, Value, &mut Window, &mut Context<Shell>)>;

/// What to pick, and what to do with it.
pub struct Request {
    pub kind: Kind,
    /// What is picked now, as the value that would be written.
    pub current: Option<Value>,
    /// The value a token stands for, to write instead of it.
    pub detach: Option<(String, Value)>,
    pub pick: Pick,
}

impl Request {
    pub fn new(
        kind: Kind,
        current: Option<Value>,
        pick: impl Fn(&mut Shell, Value, &mut Window, &mut Context<Shell>) + 'static,
    ) -> Request {
        Request {
            kind,
            current,
            detach: None,
            pick: Rc::new(pick),
        }
    }
}

pub struct Picker {
    shell: WeakEntity<Shell>,
    request: Request,
    input: Entity<InputState>,
    category: Option<String>,
    at: usize,
    /// The arrow keys move among the photos, not in the text.
    in_grid: bool,
    scroll: UniformListScrollHandle,
    before: Option<FocusHandle>,
    /// Keeps the Tab key inside.
    trap: FocusHandle,
    thumbs: Pictures,
    _heard: Subscription,
}

enum Found {
    Rows(Vec<Choice>),
    Photos(Vec<&'static PhotoEntry>),
}

impl Found {
    fn len(&self) -> usize {
        match self {
            Found::Rows(rows) => rows.len(),
            Found::Photos(photos) => photos.len(),
        }
    }
}

impl Picker {
    fn new(
        shell: WeakEntity<Shell>,
        request: Request,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Picker {
        let before = window.focused(cx);
        let prompt = match request.kind {
            Kind::Token(_) => "Filter tokens",
            Kind::Icon => "Search icons",
            Kind::Photo => "Search photos",
            Kind::Component => "Filter components",
        };
        let input = cx.new(|cx| {
            let mut input = InputState::new(window, cx);
            input.set_placeholder(prompt, window, cx);
            input.focus(window, cx);
            input
        });
        let heard = cx.subscribe_in(&input, window, |picker, _, event, window, cx| match event {
            InputEvent::Change => {
                picker.at = 0;
                picker.in_grid = false;
                picker.scroll.scroll_to_item(0, ScrollStrategy::Top);
                cx.notify();
            }
            InputEvent::PressEnter { .. } => picker.choose(picker.at, window, cx),
            _ => {}
        });
        Picker {
            shell,
            request,
            input,
            category: None,
            at: 0,
            in_grid: false,
            scroll: UniformListScrollHandle::new(),
            before,
            trap: cx.focus_handle(),
            thumbs: Pictures::default(),
            _heard: heard,
        }
    }

    fn query(&self, cx: &Context<Self>) -> String {
        self.input.read(cx).value().trim().to_owned()
    }

    fn found(&self, cx: &Context<Self>) -> Found {
        let query = self.query(cx);
        let shell = self.shell.upgrade();
        let editor = shell.as_ref().and_then(|shell| shell.read(cx).editor());
        Found::Rows(match self.request.kind {
            Kind::Photo => {
                return Found::Photos(pickers::photos(&query, self.category.as_deref()));
            }
            Kind::Icon => pickers::icons(&query),
            Kind::Token(kinds) => editor.map_or_else(Vec::new, |editor| {
                let mode = editor.shown_mode().unwrap_or_default();
                pickers::tokens(&editor.store.tokens, kinds, &mode, &query)
            }),
            Kind::Component => editor.map_or_else(Vec::new, |editor| {
                pickers::components(&editor.store.components(), &query)
            }),
        })
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.thumbs.clear();
        self.thumbs.sweep(window);
        if let Some(before) = self.before.take() {
            window.focus(&before, cx);
        }
        let shell = self.shell.clone();
        window.defer(cx, move |_, cx| {
            let _ = shell.update(cx, |shell, cx| {
                shell.picker = None;
                cx.notify();
            });
        });
    }

    fn give(&mut self, value: Value, window: &mut Window, cx: &mut Context<Self>) {
        self.close(window, cx);
        let (shell, pick) = (self.shell.clone(), self.request.pick.clone());
        window.defer(cx, move |window, cx| {
            let _ = shell.update(cx, |shell, cx| {
                pick(shell, value, window, cx);
                cx.notify();
            });
        });
    }

    fn choose(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let value = match self.found(cx) {
            Found::Rows(rows) => rows.get(at).map(|row| row.value.clone()),
            Found::Photos(photos) => photos.get(at).map(|photo| {
                Value::from(format!("{}{}", protodactyl_model::PHOTO_PREFIX, photo.id))
            }),
        };
        if let Some(value) = value {
            self.give(value, window, cx);
        }
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        let last = self.found(cx).len().saturating_sub(1);
        let grid = self.request.kind == Kind::Photo;
        if grid && !self.in_grid {
            self.in_grid = by > 0;
        } else {
            match self.at.checked_add_signed(by) {
                Some(at) => self.at = at.min(last),
                None if grid && by < -1 => self.in_grid = false,
                None => self.at = 0,
            }
        }
        let row = if grid { self.at / COLUMNS } else { self.at };
        self.scroll.scroll_to_item(row, ScrollStrategy::Nearest);
        cx.notify();
    }

    fn row(&self, index: usize, choice: &Choice, look: Look, cx: &mut Context<Self>) -> AnyElement {
        let lit = index == self.at;
        let current = self.request.current.as_ref() == Some(&choice.value);
        let lead = match self.request.kind {
            Kind::Icon => Some(icon(&choice.title, 18.0, look.text).into_any_element()),
            _ => {
                let color = choice.color.as_deref().and_then(design_color);
                color.map(|color| swatch(color, look).into_any_element())
            }
        };
        div()
            .id(("picker-row", index))
            .role(Role::ListBoxOption)
            .aria_label(choice.title.clone())
            .aria_selected(lit)
            .flex()
            .items_center()
            .gap(px(10.0))
            .h(px(32.0))
            .w_full()
            .px(px(8.0))
            .rounded(RADIUS)
            .cursor_pointer()
            .when(lit, |this| this.bg(look.active))
            .on_mouse_move(cx.listener(move |picker, _, _, cx| {
                if picker.at != index {
                    picker.at = index;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |picker, _, window, cx| picker.choose(index, window, cx)))
            .children(lead)
            .child(
                mono(choice.title.clone())
                    .flex_none()
                    .max_w(px(280.0))
                    .truncate(),
            )
            .child(
                mono(choice.detail.clone())
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_right()
                    .text_color(look.text_2),
            )
            .when(current, |this| this.child(icon("check", 14.0, look.text_2)))
            .into_any_element()
    }

    fn tiles(
        &mut self,
        row: usize,
        photos: &[&'static PhotoEntry],
        budget: &mut usize,
        look: Look,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let current = self.request.current.as_ref().and_then(Value::as_str);
        let current = current
            .and_then(|src| src.strip_prefix(protodactyl_model::PHOTO_PREFIX))
            .map(str::to_owned);
        let first = row * COLUMNS;
        let tiles = photos.iter().skip(first).take(COLUMNS).enumerate();
        let tiles: Vec<AnyElement> = tiles
            .map(|(column, photo)| {
                let index = first + column;
                let lit = self.at == index && self.in_grid;
                let is_current = current.as_deref() == Some(photo.id);
                let known = self.thumbs.known_bytes(photo.id);
                let picture = known.or_else(|| {
                    *budget = budget.checked_sub(1)?;
                    let bytes = || protodactyl_photos::bytes(photo.id).map(<[u8]>::to_vec);
                    self.thumbs.bytes(photo.id, bytes)
                });
                div()
                    .id(("photo", index))
                    .role(Role::Button)
                    .aria_label(photo.title)
                    .aria_selected(is_current)
                    .relative()
                    .flex_1()
                    .h(px(108.0))
                    .rounded(RADIUS)
                    .overflow_hidden()
                    .bg(look.hover)
                    .cursor_pointer()
                    .border_2()
                    .border_color(if lit {
                        look.ring
                    } else if is_current {
                        look.text
                    } else {
                        look.app.opacity(0.0)
                    })
                    .on_mouse_move(cx.listener(move |picker, _, _, cx| {
                        if picker.at != index || !picker.in_grid {
                            picker.at = index;
                            picker.in_grid = true;
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |picker, _, window, cx| {
                        picker.choose(index, window, cx);
                    }))
                    .children(picture.map(|picture| {
                        img(picture.image)
                            .size_full()
                            .rounded(px(4.0))
                            .object_fit(ObjectFit::Cover)
                    }))
                    .when(is_current, |this| {
                        this.child(
                            div()
                                .absolute()
                                .top(px(4.0))
                                .right(px(4.0))
                                .p(px(2.0))
                                .rounded_full()
                                .bg(look.primary)
                                .child(icon("check", 12.0, look.primary_text)),
                        )
                    })
                    .into_any_element()
            })
            .collect();
        let empty = COLUMNS - tiles.len();
        div()
            .w_full()
            .flex()
            .gap(px(8.0))
            .pb(px(8.0))
            .children(tiles)
            .children((0..empty).map(|_| div().flex_1()))
            .into_any_element()
    }

    fn list(&self, found: Found, look: Look, cx: &mut Context<Self>) -> AnyElement {
        let rows = match &found {
            Found::Rows(rows) => rows.len(),
            Found::Photos(photos) => photos.len().div_ceil(COLUMNS),
        };
        let grid = matches!(found, Found::Photos(_));
        let tall = if grid { 116.0 } else { 32.0 };
        let found = Rc::new(found);
        let list = uniform_list(
            "picker-list",
            rows,
            cx.processor(
                move |picker: &mut Picker, range: std::ops::Range<usize>, window, cx| {
                    let mut budget = PER_FRAME;
                    let items: Vec<AnyElement> = range
                        .map(|row| match &*found {
                            Found::Rows(rows) => picker.row(row, &rows[row], look, cx),
                            Found::Photos(photos) => {
                                picker.tiles(row, photos, &mut budget, look, cx)
                            }
                        })
                        .collect();
                    if budget == 0 {
                        let this = cx.entity();
                        window.on_next_frame(move |_, cx| this.update(cx, |_, cx| cx.notify()));
                    }
                    items
                },
            ),
        )
        .track_scroll(&self.scroll)
        .h(px((rows as f32 * tall).min(if grid {
            464.0
        } else {
            384.0
        })));
        div()
            .id("picker-results")
            .role(Role::ListBox)
            .aria_label(if grid { "Photos" } else { "Results" })
            .child(list)
            .into_any_element()
    }
}

impl Render for Picker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx);
        let query = self.query(cx);
        let found = self.found(cx);
        let count = found.len();
        self.at = self.at.min(count.saturating_sub(1));
        let kind = self.request.kind;
        let status = match kind {
            Kind::Icon => Some(pickers::icon_status(&query, count)),
            Kind::Photo => Some(pickers::photo_status(
                &query,
                self.category.as_deref(),
                count,
            )),
            Kind::Token(kinds) if count == 0 => Some(pickers::no_tokens(kinds[0], &query)),
            Kind::Component if count == 0 && query.is_empty() => {
                Some("This project has no components yet".into())
            }
            Kind::Component if count == 0 => Some("No component matches".into()),
            _ => None,
        };
        let credit = match &found {
            Found::Photos(photos) => Some(
                photos
                    .get(self.at)
                    .filter(|_| self.in_grid)
                    .map_or("Point at a photo to see its author".into(), |photo| {
                        pickers::photo_credit(photo)
                    }),
            ),
            Found::Rows(_) => None,
        };
        let categories = (kind == Kind::Photo).then(|| {
            let list = pickers::photo_categories();
            let chosen = self.category.clone().unwrap_or_default();
            let text = list.iter().find(|(id, _)| *id == chosen);
            let text = text.map_or(chosen.clone(), |(_, label)| label.clone());
            let this = cx.weak_entity();
            let items = choices(&list, &chosen, move |id, _, cx| {
                let category = Some(id.to_owned()).filter(|id| !id.is_empty());
                let _ = this.update(cx, |picker, cx| {
                    picker.category = category;
                    picker.at = 0;
                    picker.scroll.scroll_to_item(0, ScrollStrategy::Top);
                    cx.notify();
                });
            });
            Menu::picker("photo-category", "Category", text, items).roomy()
        });
        let detach = self.request.detach.clone().map(|(text, value)| {
            div()
                .flex()
                .p(px(6.0))
                .border_t_1()
                .border_color(look.border)
                .child(
                    Button::new("detach", format!("Detach: write {text}")).on_click({
                        let this = cx.weak_entity();
                        move |window, cx| {
                            let value = value.clone();
                            let _ = this.update(cx, |picker, cx| picker.give(value, window, cx));
                        }
                    }),
                )
        });
        let name = match kind {
            Kind::Token(_) => "Bind to a token",
            Kind::Icon => "Choose an icon",
            Kind::Photo => "Choose a photo",
            Kind::Component => "Choose a component",
        };
        let width = if kind == Kind::Photo { 680.0 } else { 480.0 };
        let list = (count > 0).then(|| self.list(found, look, cx));
        let window_box = floating(look)
            .id("picker")
            .role(Role::Dialog)
            .aria_label(name)
            .w(px(width))
            .flex()
            .flex_col()
            .overflow_hidden()
            .capture_action(cx.listener(move |picker, _: &MoveDown, _, cx| {
                cx.stop_propagation();
                picker.step(
                    if kind == Kind::Photo {
                        COLUMNS as isize
                    } else {
                        1
                    },
                    cx,
                );
            }))
            .capture_action(cx.listener(move |picker, _: &MoveUp, _, cx| {
                cx.stop_propagation();
                picker.step(
                    if kind == Kind::Photo {
                        -(COLUMNS as isize)
                    } else {
                        -1
                    },
                    cx,
                );
            }))
            .capture_action(cx.listener(|picker, _: &MoveRight, _, cx| {
                if picker.in_grid {
                    cx.stop_propagation();
                    picker.step(1, cx);
                }
            }))
            .capture_action(cx.listener(|picker, _: &MoveLeft, _, cx| {
                if picker.in_grid {
                    cx.stop_propagation();
                    picker.step(-1, cx);
                }
            }))
            .capture_action(cx.listener(|picker, _: &Escape, window, cx| {
                cx.stop_propagation();
                picker.close(window, cx);
            }))
            .on_mouse_down_out(cx.listener(|picker, _, window, cx| picker.close(window, cx)))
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
                    )
                    .children(categories),
            )
            .children(status.map(|status| {
                div()
                    .px(px(14.0))
                    .pt(px(8.0))
                    .text_size(px(12.0))
                    .text_color(look.text_2)
                    .child(SharedString::from(status))
            }))
            .children(list.map(|list| {
                div()
                    .p(px(if kind == Kind::Photo { 12.0 } else { 6.0 }))
                    .child(list)
            }))
            .when(count == 0, |this| this.pb(px(12.0)))
            .children(detach)
            .children(credit.map(|credit| {
                div()
                    .flex()
                    .justify_between()
                    .gap(px(12.0))
                    .px(px(14.0))
                    .py(px(8.0))
                    .border_t_1()
                    .border_color(look.border)
                    .text_size(px(12.0))
                    .text_color(look.text_2)
                    .child(div().min_w_0().truncate().child(credit))
                    .child(
                        div()
                            .flex_none()
                            .child("All photos are public domain (CC0)"),
                    )
            }));
        div()
            .absolute()
            .inset_0()
            .occlude()
            .bg(look.scrim)
            .flex()
            .justify_center()
            .items_start()
            .pt(gpui::relative(0.08))
            .child(window_box.focus_trap("picker", &self.trap))
    }
}

impl Shell {
    pub fn pick(&mut self, request: Request, window: &mut Window, cx: &mut Context<Self>) {
        super::field::settle(window, cx);
        let shell = cx.weak_entity();
        self.picker = Some(cx.new(|cx| Picker::new(shell, request, window, cx)));
        cx.notify();
    }
}
