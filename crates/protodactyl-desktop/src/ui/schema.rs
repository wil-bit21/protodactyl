//! The panel of an open component: its own name, and the variants and props it has.

use super::field::Field;
use super::menu::{Menu, choices};
use super::notice::references;
use super::properties::section_box;
use super::screens::row;
use super::shell::{Shell, on};
use super::theme::Look;
use super::widgets::{Button, hairline, mono};
use crate::logic::components::{
    NAME_HINT, Noun, PROP_TYPES, is_name, parse_default, parse_values, plan_add, plan_remove,
};
use crate::logic::references::Notice;
use crate::logic::target::component_path;
use crate::logic::value::shown;
use gpui::prelude::*;
use gpui::{AnyElement, Context, FontWeight, Role, SharedString, Window, div, px};
use serde_json::{Value, json};

/// What is being typed in the two forms, and what was refused.
#[derive(Default)]
pub struct SchemaForms {
    variant: String,
    values: String,
    prop: String,
    kind: Option<&'static str>,
    default: String,
    refusal: Option<(&'static str, Notice)>,
}

const REMOVE: &str = "remove";

impl Shell {
    fn schema_refusal(&self, at: &str, look: Look) -> Option<AnyElement> {
        let (_, notice) = self
            .schema
            .refusal
            .as_ref()
            .filter(|(known, _)| *known == at)?;
        Some(
            div()
                .id("schema-refusal")
                .role(Role::Alert)
                .aria_label(notice.message.clone())
                .pt(px(4.0))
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
                .into_any_element(),
        )
    }

    pub(super) fn render_component_head(
        &self,
        id: &str,
        base_is_selected: bool,
        look: Look,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (removed, own) = (id.to_owned(), id.to_owned());
        let cell = self
            .editor()
            .and_then(|editor| editor.component.as_ref())
            .map_or(0, |focus| focus.cell);
        div()
            .flex_none()
            .px(px(12.0))
            .pt(px(8.0))
            .pb(px(6.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(id.to_owned()),
                    )
                    .child(
                        Button::new("component-remove", "Remove component")
                            .small()
                            .outline()
                            .hint("Remove this component")
                            .on_click(on(cx, move |shell, window, cx| {
                                let done = shell
                                    .edit(window, cx, |editor| editor.remove_component(&removed));
                                let refused = done.and_then(Result::err);
                                shell.schema.refusal = refused.map(|notice| (REMOVE, notice));
                            })),
                    ),
            )
            .children(self.schema_refusal(REMOVE, look))
            .when(!base_is_selected, |this| {
                this.child(
                    div().pt(px(4.0)).flex().child(
                        Button::new("component-select-base", "Select base")
                            .small()
                            .outline()
                            .on_click(on(cx, move |shell, window, cx| {
                                shell.edit(window, cx, |editor| {
                                    editor.focus_component(&own, None, cell);
                                });
                            })),
                    ),
                )
            })
            .into_any_element()
    }

    pub(super) fn render_schema(
        &self,
        id: &str,
        look: Look,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let Some(editor) = self.editor() else {
            return Vec::new();
        };
        let file = editor.store.files().get(&component_path(id));
        let known = |noun: Noun| -> Vec<(String, Value)> {
            let map = file.and_then(|file| file.get(noun.many())?.as_object());
            let entries = map.into_iter().flatten();
            entries
                .map(|(name, value)| (name.clone(), value.clone()))
                .collect()
        };
        let mut parts = Vec::new();
        let variants = known(Noun::Variant).into_iter().map(|(name, values)| {
            let values = values.as_array().into_iter().flatten().map(shown);
            (name, values.collect::<Vec<_>>().join(", "))
        });
        let props = known(Noun::Prop).into_iter().map(|(name, prop)| {
            let kind = prop.get("type").map(shown).unwrap_or_default();
            let default = prop.get("default").unwrap_or(&Value::Null).to_string();
            (name, format!("{kind} \u{b7} {default}"))
        });
        let variants: Vec<_> = variants.collect();
        let props: Vec<_> = props.collect();
        let variant_form = self.render_variant_form(cx);
        let prop_form = self.render_prop_form(cx);
        parts.push(self.render_entries(id, Noun::Variant, variants, variant_form, look, cx));
        parts.push(self.render_entries(id, Noun::Prop, props, prop_form, look, cx));
        parts.push(self.render_cells(id, look, cx));
        parts
    }

    fn render_entries(
        &self,
        id: &str,
        noun: Noun,
        entries: Vec<(String, String)>,
        form: AnyElement,
        look: Look,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let title = match noun {
            Noun::Variant => "Variants",
            Noun::Prop => "Props",
        };
        let open = !self.collapsed_sections.contains(title);
        let empty = entries.is_empty();
        let rows = entries.into_iter().map(|(name, text)| {
            let (owner, gone) = (id.to_owned(), name.clone());
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .text_size(px(12.0))
                .child(div().flex_none().w(px(84.0)).truncate().child(name.clone()))
                .child(
                    mono(text)
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(look.text_2),
                )
                .child(
                    Button::new(
                        SharedString::from(format!("{}-remove-{name}", noun.one())),
                        "Remove",
                    )
                    .small()
                    .hint(format!("Remove {} {name}", noun.one()))
                    .on_click(on(cx, move |shell, window, cx| {
                        let plan = |view: &dyn crate::logic::target::View| {
                            plan_remove(view, &owner, noun, &gone)
                        };
                        let done = shell.edit(window, cx, |editor| editor.perform(plan));
                        let refused = done.and_then(Result::err);
                        shell.schema.refusal =
                            refused.map(|failure| (noun.one(), failure.notice()));
                    })),
                )
        });
        let rows: Vec<_> = rows.collect();
        div()
            .flex_none()
            .child(hairline(look))
            .child(
                section_box(title, open, look).on_click(cx.listener(move |shell, _, _, cx| {
                    if !shell.collapsed_sections.remove(title) {
                        shell.collapsed_sections.insert(title);
                    }
                    cx.notify();
                })),
            )
            .when(open, |this| {
                this.child(
                    div()
                        .px(px(12.0))
                        .pb(px(12.0))
                        .when(empty, |this| {
                            this.child(
                                div()
                                    .pb(px(6.0))
                                    .text_size(px(12.0))
                                    .text_color(look.text_2)
                                    .child(format!("No {}", noun.many())),
                            )
                        })
                        .children(rows)
                        .child(form)
                        .children(self.schema_refusal(noun.one(), look)),
                )
            })
            .into_any_element()
    }

    fn schema_field(
        &self,
        id: &'static str,
        name: &'static str,
        value: &str,
        noun: Noun,
        put: fn(&mut SchemaForms, String),
        cx: &mut Context<Self>,
    ) -> Field {
        let shell = cx.weak_entity();
        Field::new(id, name, value, move |text, _, cx| {
            let _ = shell.update(cx, |shell, cx| {
                put(&mut shell.schema, text.to_owned());
                shell.schema.refusal = None;
                cx.notify();
            });
            Ok(())
        })
        .mono(true)
        .in_form(on(cx, move |shell, window, cx| {
            shell.add_entry(noun, window, cx)
        }))
    }

    fn render_variant_form(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .pt(px(4.0))
            .flex()
            .flex_col()
            .items_start()
            .gap(px(6.0))
            .child(
                div()
                    .w_full()
                    .flex()
                    .gap(px(6.0))
                    .child(
                        div().w(px(96.0)).flex_none().child(
                            self.schema_field(
                                "variant-name",
                                "New variant name",
                                &self.schema.variant,
                                Noun::Variant,
                                |forms, text| forms.variant = text,
                                cx,
                            )
                            .placeholder("kind"),
                        ),
                    )
                    .child(
                        self.schema_field(
                            "variant-values",
                            "New variant values",
                            &self.schema.values,
                            Noun::Variant,
                            |forms, text| forms.values = text,
                            cx,
                        )
                        .placeholder("primary, secondary"),
                    ),
            )
            .child(
                Button::new("variant-add", "Add variant")
                    .small()
                    .outline()
                    .on_click(on(cx, |shell, window, cx| {
                        shell.add_entry(Noun::Variant, window, cx);
                    })),
            )
            .into_any_element()
    }

    fn render_prop_form(&self, cx: &mut Context<Self>) -> AnyElement {
        let kinds: Vec<(String, String)> = PROP_TYPES
            .iter()
            .map(|kind| (kind.to_string(), kind.to_string()))
            .collect();
        let kind = self.schema.kind.unwrap_or(PROP_TYPES[0]);
        let shell = cx.weak_entity();
        let items = choices(&kinds, kind, move |picked, _, cx| {
            let _ = shell.update(cx, |shell, cx| {
                shell.schema.kind = PROP_TYPES.into_iter().find(|kind| *kind == picked);
                cx.notify();
            });
        });
        div()
            .pt(px(4.0))
            .flex()
            .flex_col()
            .items_start()
            .gap(px(6.0))
            .child(
                div()
                    .w_full()
                    .flex()
                    .gap(px(6.0))
                    .child(
                        self.schema_field(
                            "prop-name",
                            "New prop name",
                            &self.schema.prop,
                            Noun::Prop,
                            |forms, text| forms.prop = text,
                            cx,
                        )
                        .placeholder("label"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .w(px(90.0))
                            .child(Menu::picker("prop-type", "New prop type", kind, items).boxed()),
                    )
                    .child(
                        self.schema_field(
                            "prop-default",
                            "New prop default",
                            &self.schema.default,
                            Noun::Prop,
                            |forms, text| forms.default = text,
                            cx,
                        )
                        .placeholder("default"),
                    ),
            )
            .child(
                Button::new("prop-add", "Add prop")
                    .small()
                    .outline()
                    .on_click(on(cx, |shell, window, cx| {
                        shell.add_entry(Noun::Prop, window, cx);
                    })),
            )
            .into_any_element()
    }

    /// What the form of `noun` would write, or why it cannot be written.
    fn new_entry(&self, noun: Noun) -> Result<(String, Value), Notice> {
        let forms = &self.schema;
        let name = match noun {
            Noun::Variant => forms.variant.trim(),
            Noun::Prop => forms.prop.trim(),
        };
        if !is_name(name) {
            let message = format!("That is not a usable {} name.", noun.one());
            return Err(Notice::hinting(message, NAME_HINT));
        }
        let value = match noun {
            Noun::Variant => {
                let values = parse_values(&forms.values);
                if values.is_empty() {
                    return Err(Notice::hinting(
                        "Enter at least one value, separated by commas.",
                        "The first one is the default.",
                    ));
                }
                Value::Array(values)
            }
            Noun::Prop => {
                let kind = forms.kind.unwrap_or(PROP_TYPES[0]);
                let default = parse_default(kind, &forms.default).map_err(Notice::new)?;
                json!({"type": kind, "default": default})
            }
        };
        Ok((name.to_owned(), value))
    }

    fn add_entry(&mut self, noun: Noun, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.editor().and_then(|editor| editor.component.clone());
        let Some(id) = open.map(|focus| focus.id) else {
            return;
        };
        self.schema.refusal = None;
        let done = self.new_entry(noun).and_then(|(name, value)| {
            let plan = |view: &dyn crate::logic::target::View| {
                plan_add(view, &id, noun, &name, value.clone())
            };
            match self.edit(window, cx, |editor| editor.perform(plan)) {
                Some(Err(failure)) => Err(failure.notice()),
                _ => Ok(()),
            }
        });
        match (done, noun) {
            (Err(notice), _) => self.schema.refusal = Some((noun.one(), notice)),
            (Ok(()), Noun::Variant) => {
                self.schema.variant.clear();
                self.schema.values.clear();
            }
            (Ok(()), Noun::Prop) => {
                self.schema.prop.clear();
                self.schema.default.clear();
            }
        }
        cx.notify();
    }

    /// The cells of the canvas as a list, for the keyboard.
    fn render_cells(&self, id: &str, look: Look, cx: &mut Context<Self>) -> AnyElement {
        let editor = self.editor();
        let names = editor
            .map(|editor| editor.component_variants())
            .unwrap_or_default();
        let cell = editor
            .and_then(|editor| editor.component.as_ref())
            .map_or(0, |focus| focus.cell);
        let rows = names.into_iter().enumerate().map(|(index, name)| {
            let id = id.to_owned();
            row(("variant", index), index == cell, look)
                .role(Role::ListItem)
                .aria_label(name.clone())
                .tab_index(0)
                .text_size(px(12.0))
                .child(div().min_w_0().truncate().child(name))
                .on_click(cx.listener(move |shell, _, window, cx| {
                    shell.edit(window, cx, |editor| {
                        editor.focus_component(&id, None, index)
                    });
                }))
        });
        let rows: Vec<_> = rows.collect();
        div()
            .flex_none()
            .child(hairline(look))
            .child(
                div()
                    .px(px(12.0))
                    .py(px(8.0))
                    .text_size(px(12.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("On the canvas"),
            )
            .child(div().px(px(6.0)).pb(px(12.0)).children(rows))
            .into_any_element()
    }
}
