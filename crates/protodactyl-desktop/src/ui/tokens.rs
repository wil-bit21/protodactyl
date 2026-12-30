//! Every token with its value in each mode, and the groups they are in.

use super::field::Field;
use super::menu::{Menu, choices};
use super::notice::references;
use super::properties::{design_color, swatch};
use super::screens::row;
use super::shell::{Renaming, Shell, on};
use super::theme::{Look, RADIUS, ROW, look};
use super::widgets::{Button, mono, quiet};
use crate::editor::Place;
use crate::logic::pickers::described;
use crate::logic::references::Notice;
use crate::logic::tokens::{
    TOKEN_KINDS, TokenRow, alias_of, edit_text, groups, has, layer_count, parse, plan_add,
    plan_add_layer, plan_remove, plan_rename, plan_set, resolve,
};
use gpui::prelude::*;
use gpui::{
    AnyElement, Context, FontWeight, KeyDownEvent, Role, ScrollHandle, SharedString, Window, div,
    px,
};
use serde_json::Value;

const ACTIONS: f32 = 56.0;
const KIND: f32 = 92.0;

/// What is being written in the table of tokens.
pub struct TokenView {
    path: String,
    kind: String,
    value: String,
    /// Path and mode of the open cell.
    editing: Option<(String, String)>,
    /// The last thing written in a field was refused, so the field stays open.
    refused: bool,
    /// Where something was refused, and why.
    notice: Option<(String, Notice)>,
    /// The token or group that was last scrolled to.
    revealed: Option<String>,
    scroll: ScrollHandle,
}

impl Default for TokenView {
    fn default() -> TokenView {
        TokenView {
            path: String::new(),
            kind: "color".into(),
            value: String::new(),
            editing: None,
            refused: false,
            notice: None,
            revealed: None,
            scroll: ScrollHandle::default(),
        }
    }
}

const ADD: &str = "add";

fn cell_id(path: &str, mode: &str) -> String {
    format!("cell:{path}-{mode}")
}

fn render_refusal(notice: &Notice, look: Look) -> AnyElement {
    div()
        .id("token-refusal")
        .role(Role::Alert)
        .aria_label(notice.message.clone())
        .py(px(4.0))
        .flex()
        .flex_col()
        .gap(px(2.0))
        .text_size(px(12.0))
        .child(div().text_color(look.error).child(notice.message.clone()))
        .when(!notice.references.is_empty(), |this| {
            this.child(references(&notice.references, look))
        })
        .children(
            notice
                .hint
                .clone()
                .map(|hint| div().text_color(look.text_2).child(hint)),
        )
        .into_any_element()
}

impl Shell {
    /// The list on the left: one line for every group.
    pub fn render_token_groups(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx);
        let Some(editor) = self.editor() else {
            return div().into_any_element();
        };
        let marked = editor.token.clone();
        let rows: Vec<AnyElement> = groups(&editor.store.tokens)
            .into_iter()
            .map(|group| {
                let active = marked.as_ref() == Some(&group.path);
                let to = group.path.clone();
                row(
                    SharedString::from(format!("token-group-{}", group.path)),
                    active,
                    look,
                )
                .role(Role::ListItem)
                .aria_label(group.path)
                .pl(px(8.0 + group.depth as f32 * 12.0))
                .pr(px(8.0))
                .child(mono(group.name).flex_1().min_w_0().truncate())
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(look.text_2)
                        .child(group.count.to_string()),
                )
                .on_click(cx.listener(move |shell, _, window, cx| {
                    shell.tokens.revealed = None;
                    shell.edit(window, cx, |editor| editor.token = Some(to.clone()));
                }))
                .into_any_element()
            })
            .collect();
        div()
            .id("token-groups")
            .role(Role::List)
            .aria_label("Token groups")
            .size_full()
            .overflow_y_scroll()
            .px(px(6.0))
            .pb(px(12.0))
            .when(rows.is_empty(), |this| {
                this.child(quiet("No tokens", look).px(px(6.0)))
            })
            .children(rows)
            .into_any_element()
    }

    pub fn render_tokens(&mut self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let look = look(cx);
        let Some(editor) = self.editor() else {
            return div().into_any_element();
        };
        let table = editor.store.tokens.clone();
        let marked = editor.token.clone();
        let modes = if table.modes.is_empty() {
            vec![String::new()]
        } else {
            table.modes.clone()
        };
        let mut rows: Vec<AnyElement> = Vec::new();
        let mut group = None;
        let mut target = None;
        for token in &table.rows {
            if group != Some(&token.group) {
                group = Some(&token.group);
                let is_marked = marked.as_ref() == Some(&token.group);
                if is_marked && target.is_none() {
                    target = Some(rows.len());
                }
                let name = if token.group.is_empty() {
                    "(root)"
                } else {
                    &token.group
                };
                rows.push(
                    div()
                        .flex_none()
                        .px(px(8.0))
                        .pt(px(12.0))
                        .pb(px(4.0))
                        .rounded(RADIUS)
                        .when(is_marked, |this| this.bg(look.selected))
                        .text_size(px(12.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(name.to_owned())
                        .into_any_element(),
                );
            }
            let is_marked = marked.as_ref() == Some(&token.path);
            if is_marked {
                target = Some(rows.len());
            }
            rows.push(self.render_token(token, &modes, is_marked, look, cx));
        }
        if marked.is_some() && self.tokens.revealed != marked {
            if let Some(at) = target {
                self.tokens.scroll.scroll_to_item(at);
            }
            self.tokens.revealed = marked;
        }
        let column = |text: &str| div().flex_1().min_w_0().truncate().child(text.to_owned());
        let head = div()
            .flex()
            .flex_none()
            .gap(px(8.0))
            .px(px(16.0))
            .py(px(6.0))
            .border_b_1()
            .border_color(look.border)
            .text_size(px(12.0))
            .text_color(look.text_2)
            .child(column("Token"))
            .child(div().flex_none().w(px(KIND)).child("Type"))
            .children(
                modes
                    .iter()
                    .map(|mode| column(if mode.is_empty() { "value" } else { mode })),
            )
            .child(div().flex_none().w(px(ACTIONS)));
        let empty = rows.is_empty();
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(look.app)
            .child(self.render_new_token(look, cx))
            .children(self.render_notice(Place::Tokens, look, cx))
            .when(empty, |this| {
                this.child(quiet("No tokens yet. Add one above.", look).px(px(16.0)))
            })
            .when(!empty, |this| {
                this.child(head).child(
                    div()
                        .id("tokens")
                        .role(Role::List)
                        .aria_label("Tokens")
                        .track_scroll(&self.tokens.scroll)
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .px(px(8.0))
                        .pb(px(16.0))
                        .children(rows),
                )
            })
            .into_any_element()
    }

    /// Writes one change to the tokens; a refusal stays at `at`.
    fn write_token(
        &mut self,
        at: String,
        window: &mut Window,
        cx: &mut Context<Self>,
        plan: impl Fn(&dyn crate::logic::target::View) -> crate::logic::target::Outcome,
    ) -> bool {
        self.tokens.notice = None;
        match self.edit(window, cx, |editor| editor.perform(&plan)) {
            Some(Err(failure)) => {
                self.tokens.notice = Some((at, failure.notice()));
                false
            }
            done => done.is_some(),
        }
    }

    fn refusal_at(&self, at: &str, look: Look) -> Option<AnyElement> {
        let (known, notice) = self.tokens.notice.as_ref()?;
        (known == at).then(|| render_refusal(notice, look))
    }

    fn render_token(
        &self,
        token: &TokenRow,
        modes: &[String],
        marked: bool,
        look: Look,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let path = &token.path;
        let name = if self.renaming == Some(Renaming::Token(path.clone())) {
            self.render_token_rename(path, cx)
        } else {
            mono(path.clone())
                .h(ROW)
                .pt(px(5.0))
                .truncate()
                .into_any_element()
        };
        let row_at = format!("row:{path}");
        let (renamed, removed, at) = (path.clone(), path.clone(), row_at.clone());
        let actions = div()
            .flex()
            .flex_none()
            .w(px(ACTIONS))
            .child(
                Button::icon(
                    SharedString::from(format!("token-rename-{path}")),
                    "pencil",
                    format!("Rename {path}"),
                )
                .on_click(on(cx, move |shell, _, _| {
                    shell.tokens.notice = None;
                    shell.renaming = Some(Renaming::Token(renamed.clone()));
                })),
            )
            .child(
                Button::icon(
                    SharedString::from(format!("token-delete-{path}")),
                    "trash",
                    format!("Delete {path}"),
                )
                .on_click(on(cx, move |shell, window, cx| {
                    shell.write_token(at.clone(), window, cx, |_| Ok(plan_remove(&removed)));
                })),
            );
        let cells = div()
            .flex()
            .items_start()
            .gap(px(8.0))
            .child(div().flex_1().min_w_0().child(name))
            .child(
                div()
                    .flex_none()
                    .w(px(KIND))
                    .pt(px(5.0))
                    .text_size(px(12.0))
                    .text_color(look.text_2)
                    .child(token.kind.clone()),
            )
            .children(
                modes
                    .iter()
                    .map(|mode| self.render_token_cell(token, mode, look, cx)),
            )
            .child(actions);
        div()
            .id(SharedString::from(format!("token-row-{path}")))
            .role(Role::ListItem)
            .aria_label(path.clone())
            .aria_selected(marked)
            .flex_none()
            .px(px(8.0))
            .py(px(2.0))
            .rounded(RADIUS)
            .when(marked, |this| this.bg(look.selected))
            .when(!marked, |this| this.hover(|style| style.bg(look.hover)))
            .child(cells)
            .children(self.refusal_at(&row_at, look))
            .into_any_element()
    }

    fn render_token_rename(&self, path: &str, cx: &mut Context<Self>) -> AnyElement {
        let (shell, from) = (cx.weak_entity(), path.to_owned());
        let write = move |to: &str, _: &mut Window, cx: &mut gpui::App| {
            let to = to.trim().to_owned();
            let done = shell.update(cx, |shell, cx| {
                shell.tokens.refused = false;
                if to.is_empty() || to == from {
                    return Ok(());
                }
                let done = shell.change(cx, |editor| {
                    let done = editor.perform(|view| plan_rename(view, &from, &to));
                    if done.is_ok() {
                        editor.token = Some(to.clone());
                    }
                    done.map_err(|failure| failure.text())
                });
                shell.tokens.refused = matches!(done, Some(Err(_)));
                done.unwrap_or(Ok(()))
            });
            done.unwrap_or(Ok(()))
        };
        Field::new(
            SharedString::from(format!("token-rename-field-{path}")),
            format!("Rename {path}"),
            path,
            write,
        )
        .mono(true)
        .focused()
        .leaving(on(cx, |shell, _, _| shell.renaming = None))
        .done(on(cx, |shell, _, _| {
            if !std::mem::take(&mut shell.tokens.refused) {
                shell.renaming = None;
            }
        }))
        .into_any_element()
    }

    fn render_token_cell(
        &self,
        token: &TokenRow,
        mode: &str,
        look: Look,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let path = token.path.as_str();
        let value = token
            .values
            .iter()
            .find(|(known, _)| known == mode)
            .map_or(Value::Null, |(_, value)| value.clone());
        let key = (token.path.clone(), mode.to_owned());
        let cell = div().flex_1().min_w_0();
        if self.tokens.editing.as_ref() == Some(&key) {
            return cell
                .child(self.render_token_input(token, mode, &value, cx))
                .into_any_element();
        }
        let id = cell_id(path, mode);
        let alias = value.as_str().and_then(alias_of).is_some();
        let table = self.editor().map(|editor| &editor.store.tokens);
        let color = table
            .filter(|_| token.kind == "color")
            .and_then(|table| resolve(table, path, mode))
            .and_then(|value| design_color(value.as_str()?));
        let layers = (token.kind == "shadow" && !alias).then(|| layer_count(&value));
        let shown = match layers {
            Some(1) => div().text_size(px(12.0)).child("1 layer"),
            Some(count) => div().text_size(px(12.0)).child(format!("{count} layers")),
            None if alias => mono(edit_text(&value))
                .px(px(4.0))
                .rounded(px(4.0))
                .bg(look.hover),
            None => mono(described(&value, &token.kind)),
        };
        let label = if mode.is_empty() {
            format!("Edit {path}")
        } else {
            format!("Edit {path} in {mode}")
        };
        let start = move |shell: &mut Shell, cx: &mut Context<Shell>| {
            shell.tokens.notice = None;
            shell.tokens.refused = false;
            shell.tokens.editing = Some(key.clone());
            cx.notify();
        };
        let start_by_key = start.clone();
        let written = Some(mode.to_owned()).filter(|mode| !mode.is_empty());
        let (layered, at) = (path.to_owned(), id.clone());
        cell.child(
            div()
                .flex()
                .items_center()
                .child(
                    div()
                        .id(SharedString::from(id.clone()))
                        .role(Role::Button)
                        .aria_label(label)
                        .tab_index(0)
                        .flex()
                        .flex_1()
                        .min_w_0()
                        .items_center()
                        .gap(px(6.0))
                        .h(ROW)
                        .px(px(6.0))
                        .rounded(RADIUS)
                        .border_1()
                        .border_color(look.app.opacity(0.0))
                        .cursor_text()
                        .hover(|style| style.border_color(look.border_strong))
                        .focus_visible(|style| style.border_color(look.ring))
                        .on_click(cx.listener(move |shell, _, _, cx| start(shell, cx)))
                        .on_key_down(cx.listener(move |shell, event: &KeyDownEvent, _, cx| {
                            if event.keystroke.key == "f2" {
                                start_by_key(shell, cx);
                                cx.stop_propagation();
                            }
                        }))
                        .children(color.map(|color| swatch(color, look)))
                        .child(shown.min_w_0().truncate()),
                )
                .when(layers.is_some(), |this| {
                    this.child(
                        Button::icon(
                            SharedString::from(format!("token-layer-{id}")),
                            "plus",
                            format!("Add a layer to {path}"),
                        )
                        .hint("Add a shadow layer")
                        .on_click(on(cx, move |shell, window, cx| {
                            shell.write_token(at.clone(), window, cx, |view| {
                                plan_add_layer(view, &layered, written.as_deref())
                            });
                        })),
                    )
                }),
        )
        .children(self.refusal_at(&id, look))
        .into_any_element()
    }

    fn render_token_input(
        &self,
        token: &TokenRow,
        mode: &str,
        value: &Value,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let text = edit_text(value);
        let several = matches!(token.kind.as_str(), "typography" | "shadow");
        let lines = text.lines().count().clamp(3, 12);
        let (shell, kind, path) = (cx.weak_entity(), token.kind.clone(), token.path.clone());
        let written = Some(mode.to_owned()).filter(|mode| !mode.is_empty());
        let label = format!("{path} {}", written.as_deref().unwrap_or("value"));
        let write = move |text: &str, _: &mut Window, cx: &mut gpui::App| {
            let done = shell.update(cx, |shell, cx| {
                let value = parse(&kind, text).map_err(str::to_owned);
                let done = value.and_then(|value| {
                    let done = shell.change(cx, |editor| {
                        let done = editor.perform(|view| {
                            plan_set(view, &path, written.as_deref(), value.clone())
                        });
                        done.map_err(|failure| {
                            // The row may be gone, and its field with it.
                            if !has(&editor.store, &path) {
                                editor.refuse_in(Place::Tokens, failure.notice(), None);
                            }
                            failure.text()
                        })
                    });
                    done.unwrap_or(Ok(()))
                });
                shell.tokens.refused = done.is_err();
                done
            });
            done.unwrap_or(Ok(()))
        };
        Field::new(
            SharedString::from(format!("token-input-{}-{mode}", token.path)),
            label,
            text,
            write,
        )
        .mono(true)
        .rows(if several { lines } else { 1 })
        .focused()
        .leaving(on(cx, |shell, _, _| shell.tokens.editing = None))
        .done(on(cx, |shell, _, _| {
            if !std::mem::take(&mut shell.tokens.refused) {
                shell.tokens.editing = None;
            }
        }))
        .into_any_element()
    }

    fn render_new_token(&self, look: Look, cx: &mut Context<Self>) -> AnyElement {
        let field = |id: &'static str,
                     name: &'static str,
                     value: &str,
                     hint: &'static str,
                     put: fn(&mut TokenView, String)| {
            let shell = cx.weak_entity();
            Field::new(id, name, value, move |text, _, cx| {
                let _ = shell.update(cx, |shell, cx| {
                    put(&mut shell.tokens, text.to_owned());
                    if shell
                        .tokens
                        .notice
                        .as_ref()
                        .is_some_and(|(at, _)| at == ADD)
                    {
                        shell.tokens.notice = None;
                    }
                    cx.notify();
                });
                Ok(())
            })
            .mono(true)
            .placeholder(hint)
            .in_form(on(cx, |shell, window, cx| shell.add_token(window, cx)))
        };
        let kinds: Vec<(String, String)> = TOKEN_KINDS
            .iter()
            .map(|kind| (kind.to_string(), kind.to_string()))
            .collect();
        let shell = cx.weak_entity();
        let items = choices(&kinds, &self.tokens.kind, move |kind, _, cx| {
            let _ = shell.update(cx, |shell, cx| {
                shell.tokens.kind = kind.to_owned();
                cx.notify();
            });
        });
        let kind = self.tokens.kind.clone();
        div()
            .flex_none()
            .px(px(16.0))
            .pt(px(12.0))
            .pb(px(8.0))
            .child(
                div()
                    .pb(px(8.0))
                    .text_size(px(12.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Tokens"),
            )
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(6.0))
                    .max_w(px(620.0))
                    .child(field(
                        "token-path",
                        "New token name",
                        &self.tokens.path,
                        "color.brand",
                        |tokens, text| tokens.path = text,
                    ))
                    .child(
                        div().flex().flex_none().w(px(124.0)).child(
                            Menu::picker("token-kind", "New token type", kind, items).boxed(),
                        ),
                    )
                    .child(field(
                        "token-value",
                        "New token value",
                        &self.tokens.value,
                        "value",
                        |tokens, text| tokens.value = text,
                    ))
                    .child(
                        Button::new("token-add", "Add token")
                            .outline()
                            .on_click(on(cx, |shell, window, cx| shell.add_token(window, cx))),
                    ),
            )
            .children(self.refusal_at(ADD, look))
            .into_any_element()
    }

    fn add_token(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let path = self.tokens.path.trim().to_owned();
        let kind = self.tokens.kind.clone();
        let refuse = |shell: &mut Shell, why: &str| {
            shell.tokens.notice = Some((ADD.into(), Notice::new(why)));
        };
        if path.is_empty() {
            return refuse(self, "Enter a name like color.brand.");
        }
        let value = match parse(&kind, &self.tokens.value) {
            Ok(value) => value,
            Err(problem) => return refuse(self, problem),
        };
        let plan =
            |view: &dyn crate::logic::target::View| plan_add(view, &path, &kind, value.clone());
        if self.write_token(ADD.into(), window, cx, plan) {
            self.tokens.path.clear();
            self.tokens.value.clear();
            self.change(cx, |editor| editor.token = Some(path.clone()));
        }
        cx.notify();
    }
}
