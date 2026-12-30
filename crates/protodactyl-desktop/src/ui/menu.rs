use super::icons::icon;
use super::theme::{Look, RADIUS, RADIUS_SMALL, ROW, look};
use super::widgets::{Act, floating};
use gpui::prelude::*;
use gpui::{
    Anchor, AnyElement, App, Bounds, ElementId, Entity, FocusHandle, KeyDownEvent, Pixels, Role,
    ScrollHandle, SharedString, Window, anchored, canvas, deferred, div, point, px,
};
use std::rc::Rc;

#[derive(Clone)]
pub struct Item {
    pub label: SharedString,
    pub icon: Option<&'static str>,
    pub hint: Option<SharedString>,
    pub checked: bool,
    pub danger: bool,
    /// Starts a new group.
    pub apart: bool,
    pub act: Act,
}

impl Item {
    pub fn new(
        label: impl Into<SharedString>,
        act: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Item {
        Item {
            label: label.into(),
            icon: None,
            hint: None,
            checked: false,
            danger: false,
            apart: false,
            act: Rc::new(act),
        }
    }

    pub fn icon(mut self, icon: &'static str) -> Item {
        self.icon = Some(icon);
        self
    }

    pub fn hint(mut self, hint: impl Into<SharedString>) -> Item {
        self.hint = Some(hint.into());
        self
    }

    pub fn checked(mut self, checked: bool) -> Item {
        self.checked = checked;
        self
    }

    pub fn danger(mut self) -> Item {
        self.danger = true;
        self
    }

    pub fn apart(mut self) -> Item {
        self.apart = true;
        self
    }
}

/// Which row of an open menu is lit, and whether the menu is open.
pub struct MenuState {
    pub open: bool,
    pub at: usize,
    pub focus: FocusHandle,
    pub scroll: ScrollHandle,
    pub before: Option<FocusHandle>,
    pub trigger: Bounds<Pixels>,
}

impl MenuState {
    pub fn new(cx: &mut App) -> MenuState {
        MenuState {
            open: false,
            at: 0,
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            before: None,
            trigger: Bounds::default(),
        }
    }
}

pub fn open(state: &Entity<MenuState>, at: usize, window: &mut Window, cx: &mut App) {
    let before = window.focused(cx);
    state.update(cx, |state, cx| {
        state.open = true;
        state.at = at;
        state.before = before;
        state.scroll.scroll_to_item(at);
        cx.notify();
    });
    let focus = state.read(cx).focus.clone();
    window.focus(&focus, cx);
}

pub fn close(state: &Entity<MenuState>, window: &mut Window, cx: &mut App) {
    let before = state.update(cx, |state, cx| {
        state.open = false;
        cx.notify();
        state.before.take()
    });
    if let Some(before) = before {
        window.focus(&before, cx);
    }
}

/// The rows of an open menu, driven by mouse and keyboard.
pub fn list(
    state: &Entity<MenuState>,
    items: Vec<Item>,
    width: Pixels,
    look: Look,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let at = state.read(cx).at;
    let focus = state.read(cx).focus.clone();
    let scroll = state.read(cx).scroll.clone();
    let acts: Vec<Act> = items.iter().map(|item| item.act.clone()).collect();
    let checks = items.iter().any(|item| item.checked);
    let on_key = {
        let state = state.clone();
        move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
            let last = acts.len().saturating_sub(1);
            let at = state.read(cx).at;
            let to = match event.keystroke.key.as_str() {
                "down" => (at + 1).min(last),
                "up" => at.saturating_sub(1),
                "home" => 0,
                "end" => last,
                "enter" | "space" => {
                    close(&state, window, cx);
                    if let Some(act) = acts.get(at) {
                        act(window, cx);
                    }
                    cx.stop_propagation();
                    return;
                }
                "escape" | "tab" => {
                    close(&state, window, cx);
                    cx.stop_propagation();
                    return;
                }
                _ => return cx.stop_propagation(),
            };
            cx.stop_propagation();
            state.update(cx, |state, cx| {
                state.at = to;
                state.scroll.scroll_to_item(to);
                cx.notify();
            });
        }
    };
    let rows = items.into_iter().enumerate().map(|(index, item)| {
        let ink = if item.danger { look.error } else { look.text };
        let state_over = state.clone();
        let state_click = state.clone();
        div()
            .id(("menu-item", index))
            .role(Role::MenuItem)
            .aria_label(item.label.clone())
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .h(ROW)
            .px(px(8.0))
            .rounded(RADIUS_SMALL)
            .when(item.apart, |this| this.mt(px(5.0)))
            .cursor_pointer()
            .text_color(ink)
            .when(index == at, |this| this.bg(look.hover))
            .on_mouse_move(move |_, _, cx| {
                state_over.update(cx, |state, cx| {
                    if state.at != index {
                        state.at = index;
                        cx.notify();
                    }
                });
            })
            .on_click(move |_, window, cx| {
                close(&state_click, window, cx);
                (item.act)(window, cx);
            })
            .when_some(item.icon, |this, name| {
                let ink = if item.danger { look.error } else { look.text_2 };
                this.child(icon(name, 14.0, ink))
            })
            .child(div().flex_1().truncate().child(item.label.clone()))
            .when_some(item.hint.clone(), |this, hint| {
                this.child(
                    div()
                        .text_size(px(12.0))
                        .text_color(look.text_2)
                        .child(hint),
                )
            })
            .when(checks, |this| {
                this.child(div().w(px(14.0)).when(item.checked, |this| {
                    this.child(icon("check", 14.0, look.text_2))
                }))
            })
    });
    let outside = state.clone();
    floating(look)
        .id("menu")
        .role(Role::Menu)
        .track_focus(&focus)
        .on_key_down(on_key)
        .on_mouse_down_out(move |_, window, cx| close(&outside, window, cx))
        .flex()
        .flex_col()
        .p(px(4.0))
        .min_w(width)
        .max_w(px(320.0))
        .max_h(px(320.0))
        .overflow_y_scroll()
        .track_scroll(&scroll)
        .children(rows)
}

/// Something that opens a menu below itself.
#[derive(IntoElement)]
pub struct Menu {
    id: ElementId,
    name: SharedString,
    text: Option<SharedString>,
    icon: Option<&'static str>,
    items: Vec<Item>,
    boxed: bool,
    wide: bool,
    roomy: bool,
    faint: bool,
    disabled: bool,
}

impl Menu {
    /// Shows `text` and opens on click, like a picker.
    pub fn picker(
        id: impl Into<ElementId>,
        name: impl Into<SharedString>,
        text: impl Into<SharedString>,
        items: Vec<Item>,
    ) -> Menu {
        Menu {
            id: id.into(),
            name: name.into(),
            text: Some(text.into()),
            icon: None,
            disabled: items.is_empty(),
            items,
            boxed: false,
            wide: false,
            roomy: false,
            faint: false,
        }
    }

    pub fn icon(
        id: impl Into<ElementId>,
        name: impl Into<SharedString>,
        icon: &'static str,
        items: Vec<Item>,
    ) -> Menu {
        Menu {
            text: None,
            icon: Some(icon),
            ..Menu::picker(id, name, "", items)
        }
    }

    /// Fills its row and has the look of an input.
    pub fn boxed(mut self) -> Menu {
        self.boxed = true;
        self.wide = true;
        self
    }

    /// Shows longer texts in full.
    pub fn roomy(mut self) -> Menu {
        self.roomy = true;
        self
    }

    /// Shows the text as a value nobody chose.
    pub fn faint(mut self, faint: bool) -> Menu {
        self.faint = faint;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Menu {
        self.disabled |= disabled;
        self
    }
}

impl RenderOnce for Menu {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let look = look(cx);
        let state = window.use_keyed_state(self.id.clone(), cx, |_, cx| MenuState::new(cx));
        let is_open = state.read(cx).open;
        let trigger = state.read(cx).trigger;
        let checked = self.items.iter().position(|item| item.checked).unwrap_or(0);
        let ink = if self.disabled {
            look.text_3
        } else if self.faint {
            look.text_2
        } else if self.text.is_some() {
            look.text
        } else {
            look.text_2
        };
        let height = ROW;
        let on_press = state.clone();
        let measured = state.clone();
        let popup: Option<AnyElement> = is_open.then(|| {
            let width = trigger.size.width.max(px(160.0));
            let menu = list(&state, self.items, width, look, cx);
            deferred(
                anchored()
                    .anchor(Anchor::TopLeft)
                    .position(point(trigger.left(), trigger.bottom() + px(4.0)))
                    .snap_to_window_with_margin(px(8.0))
                    .child(menu),
            )
            .with_priority(2)
            .into_any_element()
        });
        let clear = look.app.opacity(0.0);
        div()
            .id(self.id)
            .relative()
            .flex()
            .items_center()
            .gap(px(4.0))
            .h(height)
            .min_w_0()
            .when(self.wide, |this| this.flex_1())
            .when(!self.wide, |this| {
                this.flex_none()
                    .max_w(px(if self.roomy { 320.0 } else { 168.0 }))
            })
            .when(self.text.is_some(), |this| this.pl(px(8.0)).pr(px(6.0)))
            .when(self.text.is_none(), |this| this.w(height).justify_center())
            .rounded(RADIUS)
            .border_1()
            .border_color(if self.boxed { look.border } else { clear })
            .bg(if is_open {
                look.active
            } else if self.boxed {
                look.raised
            } else {
                clear
            })
            .text_color(ink)
            .text_size(px(if self.boxed { 12.0 } else { 13.0 }))
            .role(if self.text.is_some() {
                Role::ComboBox
            } else {
                Role::Button
            })
            .aria_label(self.name.clone())
            .aria_expanded(is_open)
            .when_some(self.text.clone(), |this, text| this.aria_value(text))
            .when(!self.disabled, |this| {
                this.tab_index(0)
                    .cursor_pointer()
                    .focus_visible(|style| style.border_color(look.ring).opacity(1.0))
                    .when(!is_open, |this| this.hover(|style| style.bg(look.hover)))
                    .on_click(move |_, window, cx| {
                        if !on_press.read(cx).open {
                            open(&on_press, checked, window, cx);
                        }
                    })
            })
            .when(self.text.is_none() && !is_open, |this| {
                let name = self.name.clone();
                this.tooltip(move |window, cx| {
                    gpui_component::tooltip::Tooltip::new(name.clone()).build(window, cx)
                })
            })
            .child(
                canvas(
                    move |bounds, _, cx| {
                        measured.update(cx, |state, _| state.trigger = bounds);
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .when_some(self.icon, |this, name| this.child(icon(name, 16.0, ink)))
            .when_some(self.text, |this, text| {
                this.child(div().flex_1().min_w_0().truncate().child(text))
                    .child(icon("chevron-down", 12.0, look.text_2))
            })
            .children(popup)
    }
}

/// A picker over fixed choices.
pub fn choices(
    options: &[(String, String)],
    chosen: &str,
    pick: impl Fn(&str, &mut Window, &mut App) + 'static,
) -> Vec<Item> {
    let pick = Rc::new(pick);
    options
        .iter()
        .map(|(id, label)| {
            let (pick, value) = (pick.clone(), id.clone());
            Item::new(label.clone(), move |window, cx| pick(&value, window, cx))
                .checked(id == chosen)
        })
        .collect()
}
