use super::icons::{icon, of_kind};
use super::menu::Item;
use super::screens::row;
use super::shell::{Shell, on};
use super::theme::{Look, look};
use super::widgets::{Button, quiet};
use crate::editor::{Place, Tab};
use crate::project::store::Canvas;
use gpui::prelude::*;
use gpui::{
    AnyElement, Context, MouseButton, ObjectFit, Role, SharedString, StyledImage, Window, div, img,
    px,
};
use serde_json::Value;

const PICTURE_H: f64 = 72.0;
const PICTURE_W: f64 = 206.0;

impl Shell {
    pub fn render_components(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let look = look(cx);
        let ids = self
            .editor()
            .map(|editor| editor.store.components())
            .unwrap_or_default();
        let empty = ids.is_empty();
        let selected = self
            .editor()
            .filter(|editor| editor.component.is_none())
            .and_then(|editor| editor.node.clone())
            .filter(|node| !node.contains('.'));
        let mut rows = Vec::new();
        for id in ids {
            rows.push(self.render_component(&id, look, window, cx));
            let open = self
                .editor()
                .and_then(|editor| editor.component.as_ref())
                .is_some_and(|focus| focus.id == id);
            if open {
                rows.extend(self.render_component_layers(look, cx));
            }
        }
        let has_selection = selected.is_some();
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .gap(px(6.0))
                    .px(px(8.0))
                    .pb(px(8.0))
                    .child(
                        Button::new("component-new", "New")
                            .small()
                            .outline()
                            .hint("New component")
                            .on_click(on(cx, |shell, window, cx| {
                                shell.edit(window, cx, |editor| editor.add_component());
                            })),
                    )
                    .child(
                        Button::new("component-from", "From selection")
                            .small()
                            .outline()
                            .disabled(!has_selection)
                            .hint(if has_selection {
                                "Make a component from the selected layer"
                            } else {
                                "Select a layer on a screen first"
                            })
                            .on_click(on(cx, move |shell, window, cx| {
                                if let Some(node) = &selected {
                                    shell.edit(window, cx, |editor| editor.make_component(node));
                                }
                            })),
                    ),
            )
            .children(self.render_notice(Place::Components, look, cx))
            .child(
                div()
                    .id("components")
                    .role(Role::List)
                    .aria_label("Components")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .px(px(6.0))
                    .pb(px(12.0))
                    .when(empty, |this| {
                        this.child(quiet("No components yet", look).px(px(6.0)))
                    })
                    .children(rows),
            )
    }

    fn render_component(
        &mut self,
        id: &str,
        look: Look,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(open) = &mut self.open else {
            return div().into_any_element();
        };
        let editor = &open.editor;
        let mode = editor.mode.clone();
        let focus = editor.component.as_ref();
        let active = focus.is_some_and(|focus| focus.id == id);
        let has_screen = editor.screen.is_some();
        let canvas = Canvas::Component {
            id: id.into(),
            mode: mode.clone(),
            all: false,
        };
        let slot = format!("component-thumb:{id}:{mode:?}");
        let fit = editor.store.layout(&canvas).map_or(1.0, |layout| {
            (PICTURE_W / layout.width)
                .min(PICTURE_H / layout.height)
                .min(1.0)
        });
        let scale = fit * f64::from(window.scale_factor());
        let picture = open
            .pictures
            .draw(&open.editor.store, &slot, &canvas, scale, false)
            .ok();
        let file = open
            .editor
            .store
            .files()
            .get(&crate::logic::target::component_path(id));
        let count = file
            .and_then(|file| file.get("variants"))
            .and_then(Value::as_object)
            .map_or(0, serde_json::Map::len);
        let (opened, menu, inserted) = (id.to_owned(), id.to_owned(), id.to_owned());
        div()
            .id(SharedString::from(format!("component-{id}")))
            .group("component")
            .role(Role::ListItem)
            .aria_label(format!("Component {id}"))
            .aria_selected(active)
            .tab_index(0)
            .relative()
            .flex()
            .flex_none()
            .flex_col()
            .gap(px(4.0))
            .p(px(6.0))
            .rounded(px(6.0))
            .border_1()
            .border_color(look.app.opacity(0.0))
            .cursor_pointer()
            .when(active, |this| this.bg(look.active))
            .when(!active, |this| this.hover(|style| style.bg(look.hover)))
            .focus_visible(|style| style.border_color(look.ring))
            .on_click(cx.listener(move |shell, _, window, cx| {
                shell.edit(window, cx, |editor| {
                    editor.focus_component(&opened, None, 0)
                });
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |shell, event: &gpui::MouseDownEvent, window, cx| {
                    let id = menu.clone();
                    let items = vec![
                        Item::new(
                            "Delete component",
                            on(cx, move |shell, window, cx| {
                                shell.edit(window, cx, |editor| {
                                    if let Err(notice) = editor.remove_component(&id) {
                                        editor.refuse_in(Place::Components, notice, None);
                                    }
                                });
                            }),
                        )
                        .icon("trash")
                        .danger(),
                    ];
                    shell.show_menu(event.position, items, window, cx);
                }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .h(px(PICTURE_H as f32 + 8.0))
                    .rounded(px(4.0))
                    .bg(look.canvas)
                    .border_1()
                    .border_color(look.border)
                    .child(match picture {
                        Some(picture) => img(picture.image)
                            .w(px((picture.width * fit) as f32))
                            .h(px((picture.height * fit) as f32))
                            .object_fit(ObjectFit::Contain)
                            .into_any_element(),
                        None => quiet("Cannot be drawn", look).into_any_element(),
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .h(px(20.0))
                    .gap(px(6.0))
                    .child(div().flex_1().min_w_0().truncate().child(id.to_owned()))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(look.text_2)
                            .child(match count {
                                1 => "1 variant".to_owned(),
                                count => format!("{count} variants"),
                            }),
                    )
                    .child(
                        Button::icon(
                            SharedString::from(format!("insert-{id}")),
                            "plus",
                            format!("Insert {id} on the screen"),
                        )
                        .small()
                        .disabled(!has_screen)
                        .on_click(on(cx, move |shell, window, cx| {
                            cx.stop_propagation();
                            shell.show_tab(Tab::Design, window, cx);
                            shell.change(cx, |editor| {
                                editor.show_canvas();
                                editor.pick_component(&inserted);
                            });
                        })),
                    ),
            )
            .into_any_element()
    }

    fn render_component_layers(&self, look: Look, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(editor) = self.editor() else {
            return Vec::new();
        };
        let Some(focus) = editor.component.clone() else {
            return Vec::new();
        };
        editor
            .component_layers()
            .into_iter()
            .map(|(id, kind, depth)| {
                let active = focus.node.as_ref() == Some(&id);
                let (component, cell, node) = (focus.id.clone(), focus.cell, id.clone());
                row(SharedString::from(format!("part-{id}")), active, look)
                    .role(Role::ListItem)
                    .aria_label(id.clone())
                    .aria_selected(active)
                    .tab_index(0)
                    .pl(px(14.0 + depth as f32 * 14.0))
                    .child(icon(of_kind(&kind), 14.0, look.text_2))
                    .child(div().flex_1().min_w_0().truncate().child(id))
                    .on_click(cx.listener(move |shell, _, window, cx| {
                        let node = Some(node.clone());
                        shell.edit(window, cx, |editor| {
                            editor.focus_component(&component, node, cell);
                        });
                    }))
                    .into_any_element()
            })
            .collect()
    }
}
