//! The form of one command in the palette: what it needs, what is wrong, and how to type it.

use super::field::Field;
use super::menu::{Menu, choices};
use super::palette::Palette;
use super::properties::switch;
use super::theme::Look;
use super::widgets::{Button, mono};
use crate::logic::commands::{
    self, Behaviour, Command, Errors, Input, Plan, Values, behaviour_of, command_line, field_of,
    fields_for,
};
use crate::project::store::Failure;
use gpui::prelude::*;
use gpui::{AnyElement, ClipboardItem, Context, FontWeight, Role, SharedString, Window, div, px};
use protodactyl_model::ErrorCode;

const BUSY: &str = "The project is busy writing another change. Try again in a moment.";

pub struct CommandForm {
    command: &'static Command,
    values: Values,
    /// By field; the empty name holds what is about no field.
    errors: Errors,
    copied: bool,
    /// Counts the refusals, so that the field in question takes the keyboard each time.
    refusals: usize,
}

impl CommandForm {
    pub fn new(command: &'static Command) -> CommandForm {
        CommandForm {
            command,
            values: Values::new(),
            errors: Errors::new(),
            copied: false,
            refusals: 0,
        }
    }

    fn is_terminal(&self) -> bool {
        behaviour_of(&self.command.name) == Behaviour::Terminal
    }

    fn set(&mut self, name: &str, value: String) {
        self.values.insert(name.into(), value);
        self.errors.remove(name);
        self.errors.remove("");
        self.copied = false;
    }

    /// The change to make, unless something is missing or this belongs in a terminal.
    pub fn prepare(&mut self) -> Option<Plan> {
        if self.is_terminal() {
            return None;
        }
        self.errors.clear();
        match commands::prepare(self.command, &self.values) {
            Ok(plan) => Some(plan),
            Err(errors) => {
                self.errors = errors;
                self.refusals += 1;
                None
            }
        }
    }

    pub fn refused(&mut self, failure: &Failure) {
        let details = failure.details.as_ref();
        let reason = details.and_then(|details| details.get("reason")?.as_str());
        let busy = reason == Some("write_locked");
        let invalid = failure.code == Some(ErrorCode::InvalidValue);
        let field = field_of(self.command, &self.values, invalid, details).filter(|_| !busy);
        let text = if busy { BUSY.into() } else { failure.text() };
        self.errors = Errors::from([(field.unwrap_or_default(), text)]);
        self.refusals += 1;
    }

    pub fn render(&self, look: Look, cx: &mut Context<Palette>) -> AnyElement {
        let fields = fields_for(self.command);
        let first_bad = fields
            .iter()
            .position(|field| self.errors.contains_key(&field.name));
        let rows = fields.iter().enumerate().map(|(index, field)| {
            let asked = first_bad.unwrap_or(0) == index;
            let asked = if asked { self.refusals } else { 0 };
            self.render_field(field, index == 0, asked, look, cx)
        });
        let rows: Vec<_> = rows.collect();
        let note = |text: String| {
            div()
                .text_size(px(12.0))
                .text_color(look.text_2)
                .child(text)
        };
        let terminal = self.is_terminal().then(|| {
            let why = match commands::terminal_reason(&self.command.name) {
                Some(reason) => format!("This runs in a terminal because {reason}."),
                None => "This runs outside the editor.".into(),
            };
            note(format!(
                "{why} Fill what you need, then copy the command line."
            ))
        });
        div()
            .id("command-form")
            .role(Role::Form)
            .aria_label(self.command.name.clone())
            .flex()
            .flex_col()
            .min_h_0()
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .h(px(42.0))
                    .px(px(8.0))
                    .border_b_1()
                    .border_color(look.border)
                    .child(
                        Button::icon("form-back", "arrow-left", "Back to the list")
                            .on_click(act(cx, |palette, window, cx| palette.back(window, cx))),
                    )
                    .child(
                        mono(self.command.name.clone())
                            .flex_none()
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(
                        note(self.command.about.clone())
                            .flex_1()
                            .min_w_0()
                            .truncate(),
                    ),
            )
            .child(
                div()
                    .id("command-fields")
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .min_h_0()
                    .p(px(12.0))
                    .overflow_y_scroll()
                    .children(terminal)
                    .children(rows)
                    .children(self.render_error("", look))
                    .children(commands::note(&self.command.name).map(|text| note(text.into()))),
            )
            .child(self.render_foot(look, cx))
            .into_any_element()
    }

    fn render_foot(&self, look: Look, cx: &mut Context<Palette>) -> AnyElement {
        let foot = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(10.0))
            .p(px(12.0))
            .border_t_1()
            .border_color(look.border);
        if !self.is_terminal() {
            let hint = format!(
                "Enter applies; in a text area, {}",
                super::keys::shortcut("Enter")
            );
            return foot
                .child(
                    Button::new("form-apply", "Apply")
                        .primary()
                        .on_click(act(cx, |palette, window, cx| palette.submit(window, cx))),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(look.text_2)
                        .child(hint),
                )
                .into_any_element();
        }
        let line = command_line(self.command, &self.values);
        let copy = if self.copied { "Copied" } else { "Copy" };
        foot.child(
            mono(line.clone())
                .flex_1()
                .min_w_0()
                .px(px(8.0))
                .py(px(6.0))
                .rounded(px(6.0))
                .bg(look.canvas),
        )
        .child(
            Button::new("form-copy", copy)
                .outline()
                .on_click(act(cx, move |palette, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(line.clone()));
                    if let Some(form) = &mut palette.form {
                        form.copied = true;
                    }
                    cx.notify();
                })),
        )
        .into_any_element()
    }

    fn render_error(&self, name: &str, look: Look) -> Option<AnyElement> {
        let text = self.errors.get(name)?.clone();
        let id = SharedString::from(format!("form-error-{name}"));
        Some(
            div()
                .id(id)
                .role(Role::Alert)
                .aria_label(text.clone())
                .text_size(px(12.0))
                .text_color(look.error)
                .child(text)
                .into_any_element(),
        )
    }

    fn render_field(
        &self,
        field: &commands::Field,
        first: bool,
        asked: usize,
        look: Look,
        cx: &mut Context<Palette>,
    ) -> AnyElement {
        let value = self.values.get(&field.name).cloned().unwrap_or_default();
        let id = SharedString::from(format!("form-{}-{}", self.command.name, field.name));
        let palette = cx.weak_entity();
        let name = field.name.clone();
        let put = move |text: &str, cx: &mut gpui::App| {
            let _ = palette.update(cx, |palette, cx| {
                if let Some(form) = &mut palette.form {
                    form.set(&name, text.to_owned());
                }
                cx.notify();
            });
        };
        let label = || {
            let mark = if field.required { " *" } else { "" };
            div()
                .flex()
                .text_size(px(12.0))
                .font_weight(FontWeight::MEDIUM)
                .child(field.label.clone())
                .child(div().text_color(look.error).child(mark))
        };
        let is_check = field.input == Input::Check;
        let control = match &field.input {
            Input::Check => {
                let on = value == "true";
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        switch(id, field.label.clone(), on, look).on_click(move |_, _, cx| {
                            put(if on { "" } else { "true" }, cx);
                        }),
                    )
                    .child(label())
                    .into_any_element()
            }
            Input::Select(known) => {
                let none = if field.required { "Choose" } else { "None" };
                let own = known.iter().map(|value| (value.clone(), value.clone()));
                let options: Vec<_> = [(String::new(), none.to_owned())]
                    .into_iter()
                    .chain(own)
                    .collect();
                let text = if value.is_empty() {
                    none.into()
                } else {
                    value.clone()
                };
                let items = choices(&options, &value, move |picked, _, cx| put(picked, cx));
                div()
                    .flex()
                    .child(Menu::picker(id, field.label.clone(), text, items).boxed())
                    .into_any_element()
            }
            Input::Text | Input::Lines => {
                let input = Field::new(id, field.label.clone(), value, move |text, _, cx| {
                    put(text, cx);
                    Ok(())
                })
                .mono(true)
                .placeholder(field.placeholder)
                .rows(if field.input == Input::Lines { 4 } else { 1 })
                .asked(asked)
                .in_form(act(cx, |palette, window, cx| palette.submit(window, cx)))
                .leaving(act(cx, |palette, window, cx| palette.close(window, cx)));
                let input = if first { input.focused() } else { input };
                div().flex().child(input).into_any_element()
            }
        };
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .when(!is_check, |this| this.child(label()))
            .child(control)
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(look.text_2)
                    .child(field.help.clone()),
            )
            .children(self.render_error(&field.name, look))
            .into_any_element()
    }
}

/// A handler that acts on the palette.
fn act(
    cx: &mut Context<Palette>,
    act: impl Fn(&mut Palette, &mut Window, &mut Context<Palette>) + 'static,
) -> impl Fn(&mut Window, &mut gpui::App) + 'static {
    let palette = cx.weak_entity();
    move |window, cx| {
        let _ = palette.update(cx, |palette, cx| act(palette, window, cx));
    }
}
