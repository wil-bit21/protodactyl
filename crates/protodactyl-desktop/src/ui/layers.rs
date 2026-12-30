use super::field::Field;
use super::icons::{icon, of_kind};
use super::menu::Item;
use super::screens::row;
use super::shell::{Renaming, Shell, on};
use super::theme::{Look, ROW, look};
use super::widgets::{Button, floating, quiet};
use crate::editor::{Editor, Form, Place};
use crate::logic::drop::EDIT_THE_COMPONENT;
use crate::logic::ids::is_valid_id;
use crate::logic::plans::{RENAME_IN_BASE, plan_rename, plan_set_id, plan_visible};
use crate::logic::platform::{form_label, hidden_for, other_form, without_other};
use crate::logic::target::{View, screen_path};
use crate::logic::tree::{Arrow, Nav, Row, Zone, added_ids, navigate, visible_rows, zone_for};
use crate::logic::value::find;
use gpui::prelude::*;
use gpui::{
    AnyElement, App, Bounds, ClickEvent, Context, DragMoveEvent, KeyDownEvent, MouseButton, Pixels,
    Role, SharedString, Window, div, px,
};
use gpui_component::tooltip::Tooltip;

/// A layer being dragged in the list.
#[derive(Clone)]
pub struct DraggedLayer {
    id: String,
    label: SharedString,
}

impl Render for DraggedLayer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        floating(look(cx))
            .px(px(8.0))
            .py(px(4.0))
            .child(self.label.clone())
    }
}

/// Which platform the open screen is shown for, by its id in the files.
fn form_id(editor: &Editor) -> Option<&'static str> {
    Some(match editor.form()? {
        Form::Ios => "ios",
        Form::Android => "android",
    })
}

fn rows_of(editor: &Editor) -> Vec<Row> {
    let (Some(layers), tree) = (editor.layers(), editor.tree()) else {
        return Vec::new();
    };
    let layers = match (&tree, form_id(editor)) {
        (Some(tree), Some(form)) => without_other(&layers, tree, form),
        _ => layers,
    };
    let screen = editor.screen.as_deref().map(screen_path);
    let file = screen.and_then(|path| editor.store.file(&path));
    let added = added_ids(file, editor.state.as_deref());
    visible_rows(&layers, tree.as_ref(), &editor.collapsed, &added)
}

const ID_RULE: &str =
    "IDs are lowercase letters and digits separated by single hyphens, e.g. \"sign-in-button\"";
/// Where a refused id says why.
const LAYER_ID: &str = "layer-id";

impl Shell {
    /// Scrolls to the selected layer when the selection has moved.
    fn reveal(&mut self, rows: &[Row]) {
        let selected = self.editor().and_then(|editor| editor.node.clone());
        if self.revealed == selected {
            return;
        }
        if let Some(at) = rows
            .iter()
            .position(|row| Some(&row.id) == selected.as_ref())
        {
            self.layers_scroll.scroll_to_item(at);
        }
        self.revealed = selected;
    }

    pub fn render_layers(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx);
        let rows = self.editor().map(rows_of).unwrap_or_default();
        let empty = rows.is_empty();
        self.reveal(&rows);
        let note = match self.editor() {
            Some(editor) if editor.screen.is_some() => "This screen cannot be shown.",
            _ => "Add a screen to see its layers.",
        };
        let rows: Vec<AnyElement> = rows
            .into_iter()
            .map(|row| self.render_layer(row, look, cx))
            .collect();
        let hidden = self.render_hidden_layers(look, cx);
        div()
            .id("layers")
            .role(Role::Tree)
            .aria_label("Layers")
            .track_focus(&self.layers_focus)
            .tab_index(0)
            .on_key_down(cx.listener(Self::on_layers_key))
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.layers_scroll)
            .flex()
            .flex_col()
            .px(px(6.0))
            .pb(px(8.0))
            .when(empty, |this| this.child(quiet(note, look).px(px(6.0))))
            .children(rows)
            .children(hidden)
    }

    /// The layers that only the other platform has, and the way to see them.
    fn render_hidden_layers(&self, look: Look, cx: &mut Context<Self>) -> Option<AnyElement> {
        let editor = self.editor()?;
        let form = form_id(editor)?;
        let hidden = hidden_for(&editor.tree()?, form);
        if hidden.is_empty() {
            return None;
        }
        let label = form_label(other_form(form));
        let text = match hidden.len() {
            1 => format!("1 node for {label} is hidden on this device"),
            count => format!("{count} nodes for {label} are hidden on this device"),
        };
        let open = self.hidden_open;
        let other = match editor.form()? {
            Form::Ios => Form::Android,
            Form::Android => Form::Ios,
        };
        let rows = hidden.into_iter().filter(|_| open).map(|layer| {
            let id = layer.id.clone();
            let hint = format!("Show it on a device with {label}");
            row(SharedString::from(format!("hidden-{id}")), false, look)
                .role(Role::Button)
                .aria_label(format!("{hint}: {id}"))
                .tab_index(0)
                .text_color(look.text_2)
                .child(icon(of_kind(&layer.kind), 14.0, look.text_2))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .child(layer.name.unwrap_or(layer.id)),
                )
                .tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx))
                .on_click(cx.listener(move |shell, _, window, cx| {
                    shell.edit(window, cx, |editor| {
                        editor.show_form(other);
                        editor.select_layer(&id);
                    });
                }))
        });
        Some(
            div()
                .flex()
                .flex_col()
                .flex_none()
                .mt(px(6.0))
                .pt(px(6.0))
                .border_t_1()
                .border_color(look.border)
                .child(
                    div()
                        .id("hidden-layers")
                        .role(Role::Button)
                        .aria_expanded(open)
                        .aria_label(text.clone())
                        .tab_index(0)
                        .flex()
                        .gap(px(6.0))
                        .px(px(6.0))
                        .py(px(5.0))
                        .rounded(super::theme::RADIUS)
                        .text_size(px(12.0))
                        .text_color(look.text_2)
                        .cursor_pointer()
                        .hover(|style| style.bg(look.hover))
                        .focus_visible(|style| style.bg(look.hover))
                        .child(div().pt(px(2.0)).child(icon(
                            if open {
                                "chevron-down"
                            } else {
                                "chevron-right"
                            },
                            14.0,
                            look.text_2,
                        )))
                        .child(div().flex_1().min_w_0().child(text))
                        .on_click(cx.listener(|shell, _, _, cx| {
                            shell.hidden_open = !shell.hidden_open;
                            cx.notify();
                        })),
                )
                .children(rows)
                .into_any_element(),
        )
    }

    fn render_layer(&self, layer: Row, look: Look, cx: &mut Context<Self>) -> AnyElement {
        let Some(editor) = self.editor() else {
            return div().into_any_element();
        };
        let id = layer.id.clone();
        let indent = px(4.0 + layer.depth as f32 * 14.0);
        let renaming = match &self.renaming {
            Some(Renaming::LayerName(renamed)) if *renamed == id => Some(false),
            Some(Renaming::LayerId(renamed)) if *renamed == id => Some(true),
            _ => None,
        };
        if let Some(by_id) = renaming {
            return self.render_layer_rename(&layer, by_id, indent, cx);
        }
        let active = editor.node.as_ref() == Some(&id);
        let inside = id.contains('.');
        let named = layer.name.clone().filter(|name| !name.is_empty());
        let label: SharedString = named.clone().unwrap_or_else(|| id.clone()).into();
        let pulse = editor.pulse(&id);
        let shown_hidden = layer.hidden;
        let ink = if shown_hidden || inside {
            look.text_2
        } else {
            look.text
        };
        let (click, twist, menu, onto, over, eye) = (
            id.clone(),
            id.clone(),
            id.clone(),
            id.clone(),
            id.clone(),
            id.clone(),
        );
        let raw = editor.tree();
        let accepts = raw.as_ref().and_then(|raw| find(raw, &id)).cloned();
        let group: SharedString = format!("layer-{id}").into();
        let dragged = DraggedLayer {
            id: id.clone(),
            label: label.clone(),
        };
        let mark = self.flows.drop_mark.as_ref().filter(|(at, _)| *at == id);
        let mark = mark.map(|(_, zone)| *zone);
        row(group.clone(), active, look)
            .group(group.clone())
            .relative()
            .role(Role::TreeItem)
            .aria_label(label.clone())
            .aria_selected(active)
            .aria_level(layer.depth + 1)
            .when(layer.has_children, |this| {
                this.aria_expanded(layer.expanded)
            })
            .when_some(pulse, |this, left| this.bg(look.accent.opacity(0.4 * left)))
            .pl(indent)
            .text_color(ink)
            .when(mark == Some(Zone::Into), |this| {
                this.border_color(look.text_2)
            })
            .child(
                div()
                    .id(SharedString::from(format!("twist-{id}")))
                    .flex_none()
                    .size(px(14.0))
                    .when(layer.has_children, |this| {
                        let name = if layer.expanded {
                            "chevron-down"
                        } else {
                            "chevron-right"
                        };
                        this.child(icon(name, 14.0, look.text_2))
                            .on_click(cx.listener(move |shell, _, _, cx| {
                                shell.change(cx, |editor| {
                                    if !editor.collapsed.remove(&twist) {
                                        editor.collapsed.insert(twist.clone());
                                    }
                                });
                                cx.stop_propagation();
                            }))
                    }),
            )
            .child(icon(
                of_kind(&layer.kind),
                14.0,
                if ink == look.text { look.text_2 } else { ink },
            ))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(6.0))
                    .child(div().min_w_0().truncate().child(label))
                    .when(named.is_some(), |this| {
                        this.child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(px(12.0))
                                .text_color(look.text_2)
                                .child(id.clone()),
                        )
                    }),
            )
            .when(layer.added, |this| {
                this.child(
                    div()
                        .id(SharedString::from(format!("added-{id}")))
                        .flex_none()
                        .text_color(look.text_2)
                        .child("+")
                        .tooltip(|window, cx| Tooltip::new("Only in this state").build(window, cx)),
                )
            })
            .when_some(layer.platform.as_deref(), |this, platform| {
                let label = form_label(platform);
                let hint = format!("Exists only on {label}");
                this.child(
                    div()
                        .id(SharedString::from(format!("platform-{id}")))
                        .flex_none()
                        .px(px(4.0))
                        .rounded(px(4.0))
                        .border_1()
                        .border_color(look.border_strong)
                        .text_size(px(11.0))
                        .line_height(px(14.0))
                        .text_color(look.text_2)
                        .child(label)
                        .tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx)),
                )
            })
            .when(layer.offscreen, |this| {
                this.child(super::details::scrolled_out(
                    SharedString::from(format!("away-{id}")),
                    look,
                ))
            })
            .when(!inside && layer.depth > 0, |this| {
                let (name, title) = if shown_hidden {
                    ("eye-off", "Show")
                } else {
                    ("eye", "Hide")
                };
                this.child(
                    div()
                        .when(!shown_hidden, |this| {
                            this.absolute()
                                .right(px(4.0))
                                .rounded(px(6.0))
                                .bg(if active { look.active } else { look.hover })
                                .invisible()
                                .group_hover(group, |style| style.visible())
                        })
                        .child(
                            Button::icon(SharedString::from(format!("eye-{id}")), name, title)
                                .small()
                                .on_click(on(cx, move |shell, window, cx| {
                                    cx.stop_propagation();
                                    shell.edit(window, cx, |editor| {
                                        editor.at(Place::Layers, |editor| {
                                            editor.show_layer(&eye, shown_hidden);
                                        });
                                    });
                                })),
                        ),
                )
            })
            .on_click(cx.listener(move |shell, event: &ClickEvent, window, cx| {
                window.focus(&shell.layers_focus, cx);
                shell.edit(window, cx, |editor| editor.select_layer(&click));
                if event.click_count() == 2 {
                    shell.rename_layer(&click, event.modifiers().alt, cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |shell, event: &gpui::MouseDownEvent, window, cx| {
                    shell.edit(window, cx, |editor| editor.select_layer(&menu));
                    let items = shell.layer_menu(&menu, cx);
                    shell.show_menu(event.position, items, window, cx);
                }),
            )
            .when(layer.depth > 0, |this| {
                this.on_drag(dragged, |dragged, _, _, cx: &mut App| {
                    cx.new(|_| dragged.clone())
                })
            })
            .on_drag_move(
                cx.listener(move |shell, event: &DragMoveEvent<DraggedLayer>, _, cx| {
                    let bounds: Bounds<Pixels> = event.bounds;
                    if !bounds.contains(&event.event.position) {
                        return;
                    }
                    let along = (event.event.position.y - bounds.top()) / bounds.size.height;
                    let zone = zone_for(f64::from(along), accepts.as_ref());
                    let mark = Some((over.clone(), zone));
                    if shell.flows.drop_mark != mark {
                        shell.flows.drop_mark = mark;
                        cx.notify();
                    }
                }),
            )
            .on_drop(
                cx.listener(move |shell, dragged: &DraggedLayer, window, cx| {
                    let zone = shell
                        .flows
                        .drop_mark
                        .take()
                        .map_or(Zone::After, |(_, zone)| zone);
                    shell.edit(window, cx, |editor| {
                        editor.at(Place::Layers, |editor| {
                            if editor.may_change(&dragged.id) {
                                editor.move_row(&dragged.id, &onto, zone);
                            }
                        });
                    });
                }),
            )
            .when_some(mark.filter(|zone| *zone != Zone::Into), |this, zone| {
                this.child(
                    div()
                        .absolute()
                        .left(indent)
                        .right(px(4.0))
                        .h(px(2.0))
                        .bg(look.text_2)
                        .when(zone == Zone::Before, |this| this.top(px(-1.0)))
                        .when(zone == Zone::After, |this| this.bottom(px(-1.0))),
                )
            })
            .into_any_element()
    }

    fn render_layer_rename(
        &self,
        layer: &Row,
        by_id: bool,
        indent: Pixels,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let shell = cx.weak_entity();
        let id = layer.id.clone();
        let value = if by_id {
            id.clone()
        } else {
            layer.name.clone().unwrap_or_default()
        };
        div()
            .flex()
            .flex_none()
            .min_h(ROW)
            .pl(indent)
            .child(
                Field::new(
                    SharedString::from(format!("rename-layer-{id}")),
                    if by_id { "Layer id" } else { "Layer name" },
                    value,
                    move |to, _, cx| {
                        let done = shell.update(cx, |shell, cx| {
                            shell.refusal = None;
                            let done = shell.change(cx, |editor| {
                                editor.at(Place::Layers, |editor| editor.name_layer(&id, to, by_id))
                            });
                            if let Some(Err(reason)) = &done {
                                shell.refusal = Some((LAYER_ID.into(), reason.clone()));
                            }
                            done
                        });
                        done.ok().flatten().unwrap_or(Ok(()))
                    },
                )
                .placeholder(layer.id.clone())
                .mono(by_id)
                .focused()
                .leaving(on(cx, |shell, window, cx| {
                    shell.renaming = None;
                    shell.refusal = None;
                    window.focus(&shell.layers_focus, cx);
                }))
                .done(on(cx, |shell, _, _| {
                    // A refused id stays open to be put right.
                    let refused = shell.refusal.as_ref().is_some_and(|(at, _)| at == LAYER_ID);
                    if !refused {
                        shell.renaming = None;
                    }
                })),
            )
            .into_any_element()
    }

    /// Opens the field for the name or id of a layer, or says why it cannot be changed.
    fn rename_layer(&mut self, id: &str, by_id: bool, cx: &mut Context<Self>) {
        self.refusal = None;
        let may = self.change(cx, |editor| {
            editor.at(Place::Layers, |editor| {
                if by_id && editor.state.is_some() && !id.contains('.') {
                    editor.refuse(RENAME_IN_BASE, None);
                    return false;
                }
                editor.may_change(id)
            })
        });
        self.renaming = may.unwrap_or(false).then(|| {
            if by_id {
                Renaming::LayerId(id.into())
            } else {
                Renaming::LayerName(id.into())
            }
        });
    }

    pub fn layer_menu(&self, id: &str, cx: &mut Context<Self>) -> Vec<Item> {
        let Some(editor) = self.editor() else {
            return Vec::new();
        };
        if let Some(component) = editor.component_of(id) {
            let open = Item::new(
                "Open component",
                on(cx, move |shell, window, cx| {
                    shell.edit(window, cx, |editor| {
                        editor.focus_component(&component, None, 0)
                    });
                }),
            )
            .icon("component");
            if id.contains('.') {
                return vec![open];
            }
            let mut items = self.common_layer_items(id, cx);
            items.insert(0, open);
            return items;
        }
        let mut items = self.common_layer_items(id, cx);
        if editor.state.is_none() {
            let id = id.to_owned();
            let at = items.len().saturating_sub(1);
            items.insert(
                at,
                Item::new(
                    "Make component",
                    on(cx, move |shell, window, cx| {
                        shell.edit(window, cx, |editor| editor.make_component(&id));
                    }),
                )
                .icon("component"),
            );
        }
        items
    }

    fn common_layer_items(&self, id: &str, cx: &mut Context<Self>) -> Vec<Item> {
        let own = || id.to_owned();
        let (copy, name, new_id, earlier, later, gone) = (own(), own(), own(), own(), own(), own());
        vec![
            Item::new(
                "Duplicate",
                on(cx, move |shell, window, cx| {
                    shell.edit(window, cx, |editor| editor.duplicate_node(&copy));
                }),
            )
            .icon("copy")
            .hint(super::keys::shortcut("D")),
            Item::new(
                "Rename",
                on(cx, move |shell, _, cx| shell.rename_layer(&name, false, cx)),
            )
            .icon("pencil")
            .hint("F2"),
            Item::new(
                "Change id",
                on(cx, move |shell, _, cx| {
                    shell.rename_layer(&new_id, true, cx)
                }),
            )
            .icon("hash"),
            Item::new(
                "Move earlier",
                on(cx, move |shell, window, cx| {
                    shell.edit(window, cx, |editor| editor.step_order(&earlier, false));
                }),
            )
            .icon("arrow-up"),
            Item::new(
                "Move later",
                on(cx, move |shell, window, cx| {
                    shell.edit(window, cx, |editor| editor.step_order(&later, true));
                }),
            )
            .icon("arrow-down"),
            Item::new(
                "Delete",
                on(cx, move |shell, window, cx| {
                    shell.edit(window, cx, |editor| editor.remove_node(&gone, false));
                }),
            )
            .icon("trash")
            .hint("Del")
            .danger()
            .apart(),
        ]
    }

    fn on_layers_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.renaming.is_some() || !self.layers_focus.is_focused(window) {
            return;
        }
        let key = match event.keystroke.key.as_str() {
            "up" => Arrow::Up,
            "down" => Arrow::Down,
            "left" => Arrow::Left,
            "right" => Arrow::Right,
            "enter" | "f2" => {
                if let Some(node) = self.editor().and_then(|editor| editor.node.clone()) {
                    self.rename_layer(&node, false, cx);
                    cx.stop_propagation();
                    cx.notify();
                }
                return;
            }
            _ => return,
        };
        if event.keystroke.modifiers.modified() {
            return;
        }
        cx.stop_propagation();
        self.change(cx, |editor| {
            match navigate(&rows_of(editor), editor.node.as_deref(), key) {
                Nav::Select(id) => editor.select_layer(&id),
                Nav::Expand(id) => drop(editor.collapsed.remove(&id)),
                Nav::Collapse(id) => drop(editor.collapsed.insert(id)),
                Nav::Stay => {}
            }
        });
    }
}

impl Editor {
    /// Selecting in the list always means the open screen, not a component.
    fn select_layer(&mut self, id: &str) {
        self.component = None;
        self.select(Some(id));
    }

    /// Whether the screen's own file holds the layer; the message says where to go if not.
    fn may_change(&mut self, id: &str) -> bool {
        if id.contains('.') {
            let reason = format!("This node is inside an instance: {EDIT_THE_COMPONENT}");
            self.refuse_at(&reason, id);
            return false;
        }
        true
    }

    fn show_layer(&mut self, id: &str, visible: bool) {
        if let Some(target) = self.target(id) {
            self.apply(|view| plan_visible(view, &target, visible));
        }
    }

    /// Gives a layer a name, or another id; only a refused id is answered at the field.
    fn name_layer(&mut self, id: &str, to: &str, by_id: bool) -> Result<(), String> {
        let (Some(target), to) = (self.target(id), to.trim()) else {
            return Ok(());
        };
        if !by_id {
            self.apply(|view| plan_rename(view, &target, to));
            return Ok(());
        }
        if !is_valid_id(to) {
            return Err(ID_RULE.into());
        }
        self.perform(|view| plan_set_id(view, &target, to))
            .map_err(|failure| failure.at_field("id"))?;
        self.select(Some(to));
        Ok(())
    }
}
