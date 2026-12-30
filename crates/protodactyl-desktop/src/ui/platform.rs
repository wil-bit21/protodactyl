//! Values and layers that exist on one platform only.

use super::field::Field as TextField;
use super::menu::{Menu, choices};
use super::properties::{LABEL, Panel, labelled};
use super::shell::{Shell, on};
use super::theme::Look;
use super::widgets::Button;
use crate::logic::platform::{FORMS, form_label};
use crate::logic::properties::platform_value;
use crate::logic::target::plan_try;
use gpui::prelude::*;
use gpui::{AnyElement, Context, div, px};

/// Where a refused new value says why.
const NEW_VALUE: &str = "platformSet";

/// A value that is being given to one platform.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewValue {
    layer: String,
    form: String,
    path: String,
    value: String,
}

impl Shell {
    fn new_value(&mut self, layer: &str) -> &mut NewValue {
        if self
            .platform_value
            .as_ref()
            .is_none_or(|value| value.layer != layer)
        {
            self.platform_value = None;
        }
        self.platform_value.get_or_insert_with(|| NewValue {
            layer: layer.into(),
            form: "android".into(),
            path: String::new(),
            value: String::new(),
        })
    }

    pub(super) fn render_platform_form(
        &self,
        panel: &Panel,
        look: Look,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let known = self
            .platform_value
            .as_ref()
            .filter(|value| value.layer == panel.key);
        let form = known.map_or("android".to_owned(), |known| known.form.clone());
        let forms = FORMS.map(|(id, label)| (id.to_owned(), label.to_owned()));
        let (shell, layer) = (cx.weak_entity(), panel.key.clone());
        let picked = choices(&forms, &form, move |picked, _, cx| {
            let _ = shell.update(cx, |shell, cx| {
                shell.new_value(&layer).form = picked.into();
                cx.notify();
            });
        });
        let (layer, target) = (panel.key.clone(), panel.target.clone());
        let add = std::rc::Rc::new(on(cx, move |shell, window, cx| {
            let new = shell.new_value(&layer).clone();
            let NewValue {
                form, path, value, ..
            } = &new;
            let named = format!(
                "change {} {} of {}",
                form_label(form),
                path.trim(),
                target.node
            );
            let whole = target.component.is_some();
            let done = shell.write_at(NEW_VALUE, window, cx, |view| {
                plan_try(view, &target, Some(&named), |raw| {
                    platform_value(raw, form, path, value, whole)
                })
            });
            if done {
                shell.platform_value = None;
            }
        }));
        let text = |name: &'static str,
                    hint: &'static str,
                    value: String,
                    put: fn(&mut NewValue, String)| {
            let (shell, layer) = (cx.weak_entity(), panel.key.clone());
            let add = add.clone();
            labelled(name, false, look).child(
                TextField::new(
                    gpui::SharedString::from(format!("{}-platform-{name}", panel.key)),
                    name,
                    value,
                    move |text, _, cx| {
                        let _ = shell.update(cx, |shell, _| {
                            put(shell.new_value(&layer), text.to_owned());
                        });
                        Ok(())
                    },
                )
                .mono(true)
                .placeholder(hint)
                .in_form(move |window, cx| add(window, cx)),
            )
        };
        let path = known.map_or(String::new(), |known| known.path.clone());
        let value = known.map_or(String::new(), |known| known.value.clone());
        let submit = add.clone();
        div()
            .pt(px(10.0))
            .child(
                div()
                    .pb(px(4.0))
                    .text_size(px(12.0))
                    .text_color(look.text_2)
                    .child("Use another value on one platform"),
            )
            .child(labelled("Platform", false, look).child(
                Menu::picker("platform-form", "Platform", form_label(&form), picked).boxed(),
            ))
            .child(text("Property", "size.h", path, |new, text| {
                new.path = text;
            }))
            .child(text("Value", "64", value, |new, text| new.value = text))
            .child(
                div().flex().py(px(2.0)).pl(px(LABEL + 8.0)).child(
                    Button::new("platform-add", "Add")
                        .small()
                        .outline()
                        .on_click(move |window, cx| submit(window, cx)),
                ),
            )
            .children(self.refused(NEW_VALUE, look))
            .into_any_element()
    }
}
