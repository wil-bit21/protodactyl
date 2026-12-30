//! What can be put on a screen without drawing it: snippets, icons, photos and components.

use super::menu::{Menu, choices};
use super::picker::{Kind, Request};
use super::shell::{Shell, on};
use super::theme::{Look, RADIUS, look};
use super::widgets::{Button, floating, mono};
use crate::logic::plans::{icon_node, image_node, photo_node};
use gpui::prelude::*;
use gpui::{AnyElement, Bounds, Context, FontWeight, Pixels, Role, Window, canvas, div, px};
use protodactyl_ops::snippets::{self, ParamDef, ParamKind, Snippet};
use serde_json::Value;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;

/// The Insert list, or the options of one snippet from it.
#[derive(Default)]
pub struct Insert {
    pub open: bool,
    options: Option<Options>,
    button: Rc<Cell<Bounds<Pixels>>>,
}

struct Options {
    snippet: Snippet,
    chosen: BTreeMap<String, String>,
}

fn choice_params(snippet: &Snippet) -> impl Iterator<Item = (&String, &ParamDef)> {
    let params = snippet.params.iter();
    params.filter(|(_, param)| param.kind == ParamKind::Choice)
}

fn default_of(param: &ParamDef) -> &str {
    param.default.as_str().unwrap_or_default()
}

impl Options {
    /// Only what differs from the snippet's own choice is written.
    fn changed(&self) -> BTreeMap<String, Value> {
        let differs = |(name, param): (&String, &ParamDef)| {
            let chosen = self.chosen.get(name)?;
            (chosen != default_of(param)).then(|| (name.clone(), Value::from(chosen.as_str())))
        };
        choice_params(&self.snippet).filter_map(differs).collect()
    }
}

fn shown(choice: &str) -> String {
    match choice {
        "adaptive" => "Adaptive".into(),
        "ios" => "iOS".into(),
        "android" => "Android".into(),
        other => other.into(),
    }
}

fn capitalised(name: &str) -> String {
    let mut letters = name.chars();
    let first = letters.next().map(char::to_uppercase);
    first.into_iter().flatten().chain(letters).collect()
}

impl Shell {
    pub(super) fn close_insert(&mut self) {
        self.insert.open = false;
        self.insert.options = None;
    }

    pub(super) fn choose_component_to_place(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let request = Request::new(Kind::Component, None, |shell, id, window, cx| {
            if let Some(id) = id.as_str() {
                shell.edit(window, cx, |editor| editor.pick_component(id));
                window.focus(&shell.canvas_focus, cx);
            }
        });
        self.pick(request, window, cx);
    }

    pub(super) fn render_insert(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let bounds = self.insert.button.clone();
        div()
            .relative()
            .child(
                canvas(move |at, _, _| bounds.set(at), |_, (), _, _| {})
                    .absolute()
                    .size_full(),
            )
            .child(
                Button::new("insert", "Insert")
                    .with_icon("plus")
                    .hint("Insert a snippet, an icon, a photo or an image placeholder")
                    .active(self.insert.open)
                    .on_click(on(cx, |shell, window, cx| {
                        let open = !shell.insert.open;
                        shell.close_insert();
                        shell.insert.open = open;
                        window.focus(&shell.canvas_focus, cx);
                    })),
            )
    }

    /// The list under the Insert button, drawn over everything else on the canvas.
    pub(super) fn render_insert_list(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.insert.open {
            return None;
        }
        let look = look(cx);
        let left = self.insert.button.get().left() - self.canvas.view.get().left();
        let place = floating(look)
            .absolute()
            .top(px(52.0))
            .left(left.max(px(10.0)))
            .w(px(300.0))
            .max_h(px(460.0))
            .p(px(4.0))
            .flex()
            .flex_col();
        Some(match &self.insert.options {
            Some(options) => place
                .id("snippet-form")
                .overflow_y_scroll()
                .role(Role::Form)
                .aria_label(format!("Options of {}", options.snippet.name))
                .children(self.render_options(options, look, cx))
                .into_any_element(),
            None => place
                .id("insert-list")
                .overflow_y_scroll()
                .role(Role::Menu)
                .aria_label("Insert")
                .on_mouse_down_out(cx.listener(|shell, event: &gpui::MouseDownEvent, _, cx| {
                    if !shell.insert.button.get().contains(&event.position) {
                        shell.close_insert();
                        cx.notify();
                    }
                }))
                .children(self.render_kinds(look, cx))
                .into_any_element(),
        })
    }

    fn render_kinds(&self, look: Look, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let head = |text: &'static str| {
            div()
                .px(px(8.0))
                .py(px(4.0))
                .text_size(px(12.0))
                .font_weight(FontWeight::SEMIBOLD)
                .child(text)
                .into_any_element()
        };
        let mut rows = vec![head("Snippets")];
        for (index, name) in snippets::names().into_iter().enumerate() {
            let Ok(snippet) = snippets::get(name) else {
                continue;
            };
            let has_options = choice_params(&snippet).next().is_some();
            rows.push(
                div()
                    .flex()
                    .items_start()
                    .child(
                        div()
                            .id(("insert-snippet", index))
                            .role(Role::MenuItem)
                            .aria_label(name)
                            .tab_index(0)
                            .flex_1()
                            .min_w_0()
                            .px(px(8.0))
                            .py(px(4.0))
                            .rounded(RADIUS)
                            .border_1()
                            .border_color(look.raised.opacity(0.0))
                            .focus_visible(|style| style.border_color(look.ring))
                            .cursor_pointer()
                            .hover(|style| style.bg(look.hover))
                            .child(mono(name))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .line_height(px(16.0))
                                    .text_color(look.text_2)
                                    .child(snippet.description.clone()),
                            )
                            .on_click(cx.listener(move |shell, _, window, cx| {
                                shell.close_insert();
                                shell.edit(window, cx, |editor| {
                                    editor.insert_snippet(name, &BTreeMap::new());
                                });
                            })),
                    )
                    .when(has_options, |this| {
                        this.child(
                            Button::icon(
                                ("snippet-options", index),
                                "ellipsis",
                                format!("Options of {name}"),
                            )
                            .hint("Choose its platform and options first")
                            .on_click(on(cx, move |shell, _, _| {
                                shell.insert.options = Some(Options {
                                    snippet: snippet.clone(),
                                    chosen: BTreeMap::new(),
                                });
                            })),
                        )
                    })
                    .into_any_element(),
            );
        }
        rows.push(head("Other"));
        let other = |id: &'static str,
                     drawing: &'static str,
                     text: &'static str,
                     act: fn(&mut Shell, &mut Window, &mut Context<Shell>)| {
            div()
                .flex()
                .child(Button::new(id, text).with_icon(drawing).on_click(on(
                    cx,
                    move |shell, window, cx| {
                        shell.close_insert();
                        act(shell, window, cx);
                    },
                )))
                .into_any_element()
        };
        rows.push(other("insert-icon", "star", "Icon", |shell, window, cx| {
            let request = Request::new(Kind::Icon, None, |shell, name, window, cx| {
                let name = name.as_str().unwrap_or_default().to_owned();
                shell.edit(window, cx, |editor| editor.insert(|| icon_node(&name)));
            });
            shell.pick(request, window, cx);
        }));
        rows.push(other(
            "insert-photo",
            "image",
            "Photo",
            |shell, window, cx| {
                let request = Request::new(Kind::Photo, None, |shell, src, window, cx| {
                    let src = src.as_str().unwrap_or_default().to_owned();
                    shell.edit(window, cx, |editor| editor.insert(|| photo_node(&src)));
                });
                shell.pick(request, window, cx);
            },
        ));
        rows.push(other(
            "insert-image",
            "square",
            "Image placeholder",
            |shell, window, cx| {
                shell.edit(window, cx, |editor| editor.insert(image_node));
            },
        ));
        rows
    }

    fn render_options(
        &self,
        options: &Options,
        look: Look,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut rows = vec![
            mono(options.snippet.name)
                .px(px(8.0))
                .py(px(4.0))
                .into_any_element(),
        ];
        for (index, (name, param)) in choice_params(&options.snippet).enumerate() {
            let chosen = options
                .chosen
                .get(name)
                .map_or(default_of(param), String::as_str);
            let known: Vec<(String, String)> = param
                .choices
                .iter()
                .map(|choice| (choice.clone(), shown(choice)))
                .collect();
            let (shell, key) = (cx.weak_entity(), name.clone());
            let items = choices(&known, chosen, move |choice, _, cx| {
                let _ = shell.update(cx, |shell, cx| {
                    if let Some(options) = &mut shell.insert.options {
                        options.chosen.insert(key.clone(), choice.to_owned());
                    }
                    cx.notify();
                });
            });
            let label = capitalised(name);
            rows.push(
                div()
                    .px(px(8.0))
                    .py(px(4.0))
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(div().text_size(px(12.0)).child(label.clone()))
                    .child(
                        Menu::picker(("snippet-param", index), label, shown(chosen), items).boxed(),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .line_height(px(16.0))
                            .text_color(look.text_2)
                            .child(param.description.clone()),
                    )
                    .into_any_element(),
            );
        }
        rows.push(
            div()
                .flex()
                .gap(px(6.0))
                .p(px(8.0))
                .child(
                    Button::new("snippet-insert", "Insert")
                        .primary()
                        .on_click(on(cx, |shell, window, cx| {
                            let Some(options) = shell.insert.options.take() else {
                                return;
                            };
                            shell.close_insert();
                            let changed = options.changed();
                            shell.edit(window, cx, |editor| {
                                editor.insert_snippet(options.snippet.name, &changed);
                            });
                        })),
                )
                .child(
                    Button::new("snippet-back", "Back")
                        .outline()
                        .on_click(on(cx, |shell, _, _| shell.insert.options = None)),
                )
                .into_any_element(),
        );
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_changed_options_are_written() {
        let snippet = snippets::get("card").unwrap();
        let mut options = Options {
            snippet,
            chosen: BTreeMap::new(),
        };
        assert!(options.changed().is_empty());
        let platform = choice_params(&options.snippet)
            .find(|(_, param)| param.choices.iter().any(|choice| choice == "ios"))
            .map(|(name, param)| (name.clone(), default_of(param).to_owned()))
            .unwrap();
        options.chosen.insert(platform.0.clone(), platform.1);
        assert!(options.changed().is_empty());
        options.chosen.insert(platform.0.clone(), "ios".into());
        assert_eq!(options.changed()[&platform.0], "ios");
    }
}
