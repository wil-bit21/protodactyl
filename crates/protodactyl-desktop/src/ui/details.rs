//! What the panel says about a layer besides its fields: the facts, the notes and the tag.

use super::field::Field as TextField;
use super::icons::icon;
use super::properties::{design_color, swatch};
use super::shell::{Shell, on};
use super::theme::{Look, ROW};
use super::widgets::{Button, hairline, mono};
use crate::logic::details::{
    Fact, inner_facts, notes, plan_note, plan_remove_notes, remove_notes_label,
};
use crate::logic::geometry::LayoutNode;
use crate::logic::target::{View, screen_path};
use gpui::prelude::*;
use gpui::{AnyElement, ClipboardItem, Context, FontWeight, Role, SharedString, div, px};
use gpui_component::tooltip::Tooltip;
use std::time::Duration;

const NOTE: &str = "note";
const SCROLLED_OUT: &str = "Scrolled out of view inside its scrolling parent at this offset. Not expected in a build when comparing.";

/// Says that a layer is not in view at this scroll offset.
pub(super) fn scrolled_out(
    id: impl Into<gpui::ElementId>,
    look: Look,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex_none()
        .px(px(5.0))
        .rounded(px(4.0))
        .border_1()
        .border_color(look.border_strong)
        .text_size(px(11.0))
        .text_color(look.text_2)
        .child("scrolled out")
        .tooltip(|window, cx| Tooltip::new(SCROLLED_OUT).build(window, cx))
}

fn block(title: impl Into<SharedString>, look: Look) -> gpui::Div {
    let title = title.into();
    div().flex_none().child(hairline(look)).child(
        div()
            .flex()
            .items_center()
            .h(px(34.0))
            .px(px(12.0))
            .text_size(px(12.0))
            .font_weight(FontWeight::SEMIBOLD)
            .child(title),
    )
}

impl Shell {
    /// The id, which a click copies, and what kind of layer it is.
    pub(super) fn render_head(
        &self,
        id: &str,
        name: Option<String>,
        kind: &str,
        node: &LayoutNode,
        look: Look,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let copied = self.copied.as_deref() == Some(id);
        let own = id.to_owned();
        let role = node.role.as_ref().map(|role| format!(" \u{b7} {role}"));
        div()
            .flex_none()
            .px(px(12.0))
            .pt(px(8.0))
            .pb(px(10.0))
            .children(name.map(|name| {
                div()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(name)
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .id("copy-id")
                            .role(Role::Button)
                            .aria_label(format!("Copy id {id}"))
                            .tab_index(0)
                            .min_w_0()
                            .cursor_pointer()
                            .rounded(px(4.0))
                            .hover(|style| style.bg(look.hover))
                            .focus_visible(|style| style.bg(look.hover))
                            .child(mono(id.to_owned()).truncate())
                            .tooltip(|window, cx| Tooltip::new("Copy id").build(window, cx))
                            .on_click(cx.listener(move |shell, _, _, cx| {
                                shell.copy_id(own.clone(), cx);
                            })),
                    )
                    .when(copied, |this| {
                        this.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(4.0))
                                .text_size(px(12.0))
                                .text_color(look.text_2)
                                .child(icon("check", 12.0, look.text_2))
                                .child("copied"),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .text_size(px(12.0))
                    .text_color(look.text_2)
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .child(format!("{kind}{}", role.unwrap_or_default())),
                    )
                    .when(node.offscreen, |this| {
                        this.child(scrolled_out("scrolled-out", look))
                    }),
            )
            .into_any_element()
    }

    fn copy_id(&mut self, id: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(id.clone()));
        self.copied = Some(id);
        cx.notify();
        cx.spawn(async move |shell, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1200))
                .await;
            let _ = shell.update(cx, |shell, cx| {
                shell.copied = None;
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn render_details(&self, facts: Vec<Fact>, look: Look) -> AnyElement {
        block("Details", look)
            .child(self.render_facts(facts, look))
            .into_any_element()
    }

    fn render_facts(&self, facts: Vec<Fact>, look: Look) -> gpui::Div {
        div()
            .px(px(12.0))
            .pb(px(12.0))
            .flex()
            .flex_col()
            .gap(px(4.0))
            .children(facts.into_iter().map(|fact| {
                let color = fact.color.as_deref().and_then(design_color);
                div()
                    .flex()
                    .gap(px(8.0))
                    .text_size(px(12.0))
                    .child(
                        div()
                            .flex_none()
                            .w(px(super::properties::LABEL))
                            .text_color(look.text_2)
                            .child(fact.label),
                    )
                    .children(color.map(|color| swatch(color, look)))
                    .child(mono(fact.text).flex_1().min_w_0())
            }))
    }

    /// A layer that only its component's file holds: what it is drawn with, and the way there.
    pub(super) fn render_inside(
        &self,
        id: &str,
        component: Option<String>,
        look: Look,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let Some(editor) = self.editor() else {
            return Vec::new();
        };
        let layout = editor.root();
        let node = layout.as_ref().and_then(|layout| layout.root.find(id));
        let Some((layout, node)) = layout.as_ref().zip(node) else {
            return Vec::new();
        };
        let screen = editor.screen.clone().unwrap_or_default();
        let owner = id.split('.').next().unwrap_or_default();
        let inside = component.clone().unwrap_or_default();
        let facts = inner_facts(node, &layout.insets, &format!("{owner} \u{b7} {inside}"));
        let mut parts = vec![
            self.render_head(id, None, &node.kind, node, look, cx),
            self.render_facts(facts, look).into_any_element(),
        ];
        parts.extend(component.map(|component| {
            let open = component.clone();
            div()
                .flex()
                .flex_col()
                .items_start()
                .gap(px(8.0))
                .px(px(12.0))
                .pb(px(12.0))
                .child(div().text_color(look.text_2).child(format!(
                    "This layer belongs to the component {component}. Edit it there to change it everywhere."
                )))
                .child(Button::new("open-component", "Open component").outline().on_click(on(
                    cx,
                    move |shell, window, cx| {
                        shell.edit(window, cx, |editor| editor.focus_component(&open, None, 0));
                    },
                )))
                .into_any_element()
        }));
        parts.push(self.render_notes(&screen, Some(id), look, cx));
        parts.extend(self.render_tag(&screen, Some(id), look));
        parts
    }

    /// The notes on a layer with a way to add one, or every note of the screen.
    pub(super) fn render_notes(
        &self,
        screen: &str,
        node: Option<&str>,
        look: Look,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let file = self
            .editor()
            .and_then(|editor| editor.store.file(&screen_path(screen)));
        let list = file.map(|file| notes(file, node)).unwrap_or_default();
        let count = list.len();
        let rows = list.into_iter().map(|(target, text)| {
            div()
                .flex()
                .flex_col()
                .text_size(px(12.0))
                .child(mono(target).text_color(look.text_2))
                .child(text)
        });
        let form = node.map(|node| {
            let (at, layer) = (screen.to_owned(), node.to_owned());
            let add = std::rc::Rc::new(on(cx, move |shell, window, cx| {
                let text = shell.note.trim().to_owned();
                if text.is_empty() {
                    return;
                }
                let done = shell.write_at(NOTE, window, cx, |_| Ok(plan_note(&at, &layer, &text)));
                if done {
                    shell.note = String::new();
                }
            }));
            let shell = cx.weak_entity();
            let submit = add.clone();
            div()
                .flex()
                .gap(px(6.0))
                .child(
                    TextField::new(
                        SharedString::from(format!("note-{screen}-{node}")),
                        "Annotation text",
                        self.note.clone(),
                        move |text, _, cx| {
                            let _ = shell.update(cx, |shell, cx| {
                                shell.note = text.to_owned();
                                cx.notify();
                            });
                            Ok(())
                        },
                    )
                    .placeholder("Note for this node")
                    .in_form(move |window, cx| submit(window, cx)),
                )
                .child(
                    Button::new("add-note", "Add")
                        .outline()
                        .disabled(self.note.trim().is_empty())
                        .on_click(move |window, cx| add(window, cx)),
                )
        });
        let remove = node.filter(|_| count > 0).map(|node| {
            let (at, layer) = (screen.to_owned(), node.to_owned());
            div().flex().child(
                Button::new("remove-notes", remove_notes_label(count))
                    .small()
                    .outline()
                    .hint("Removes every note on this node")
                    .on_click(on(cx, move |shell, window, cx| {
                        shell.write_at(NOTE, window, cx, |_| Ok(plan_remove_notes(&at, &layer)));
                    })),
            )
        });
        block("Annotations", look)
            .child(
                div()
                    .px(px(12.0))
                    .pb(px(12.0))
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .when(count == 0, |this| {
                        this.child(
                            div()
                                .text_size(px(12.0))
                                .text_color(look.text_2)
                                .child("None"),
                        )
                    })
                    .children(rows)
                    .children(remove)
                    .children(form)
                    .children(self.refused(NOTE, look)),
            )
            .into_any_element()
    }

    /// How the project's own code names this layer.
    pub(super) fn render_tag(
        &self,
        screen: &str,
        node: Option<&str>,
        look: Look,
    ) -> Option<AnyElement> {
        let editor = self.editor()?;
        let literal = |text: String| {
            div()
                .px(px(8.0))
                .py(px(5.0))
                .min_h(ROW)
                .rounded(px(6.0))
                .bg(look.hover)
                .child(mono(text))
        };
        let body = div()
            .px(px(12.0))
            .pb(px(16.0))
            .flex()
            .flex_col()
            .gap(px(6.0));
        if editor.store.manifest().targets.is_empty() {
            return Some(
                block("No target framework", look)
                    .child(
                        body.child(
                            div()
                                .text_size(px(12.0))
                                .text_color(look.text_2)
                                .child("Set one to see how to tag this layer in your code: flutter, compose, rn or web."),
                        )
                        .child(literal("protodactyl config set targets=[\"web\"]".into())),
                    )
                    .into_any_element(),
            );
        }
        let tagging = editor.store.tagging(screen)?;
        let filled = |text: &str| match node {
            Some(node) => text.replacen("<id>", node, 1),
            None => text.to_owned(),
        };
        let target = &tagging.target;
        Some(
            block(format!("Tag in {target}"), look)
                .child(
                    body.child(literal(filled(&tagging.pattern))).children(
                        tagging
                            .alternative
                            .as_deref()
                            .map(|other| literal(filled(other))),
                    ),
                )
                .into_any_element(),
        )
    }
}
