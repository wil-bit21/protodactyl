//! Why something was refused, shown in the panel where it was asked for.

use super::icons::icon;
use super::shell::{Shell, on};
use super::theme::{Look, RADIUS};
use super::widgets::Button;
use crate::editor::{Alert, Place};
use crate::logic::references::Reference;
use gpui::prelude::*;
use gpui::{AnyElement, Context, Role, div, px};
use gpui_component::tooltip::Tooltip;

/// Each place that still uses something.
pub fn references(list: &[Reference], look: Look) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .children(list.iter().enumerate().map(|(index, reference)| {
            let file = reference.file.clone();
            div()
                .id(("reference", index))
                .text_color(look.text)
                .child(reference.text.clone())
                .tooltip(move |window, cx| Tooltip::new(file.clone()).build(window, cx))
        }))
}

impl Shell {
    pub(super) fn render_notice(
        &self,
        place: Place,
        look: Look,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let alert = self.editor()?.alert.as_ref()?;
        let Alert {
            message,
            hint,
            references: list,
            is_error,
            remedy,
            ..
        } = alert.clone();
        if alert.place != place {
            return None;
        }
        let (name, tone) = if is_error {
            ("triangle-alert", look.error)
        } else {
            ("info", look.text_2)
        };
        Some(
            div()
                .id("notice")
                .role(if is_error { Role::Alert } else { Role::Status })
                .aria_label(message.clone())
                .flex()
                .flex_none()
                .gap(px(6.0))
                .mx(px(8.0))
                .mb(px(6.0))
                .pl(px(8.0))
                .pr(px(2.0))
                .py(px(4.0))
                .rounded(RADIUS)
                .bg(look.hover)
                .text_size(px(12.0))
                .child(div().pt(px(3.0)).child(icon(name, 13.0, tone)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .py(px(2.0))
                        .flex()
                        .flex_col()
                        .items_start()
                        .gap(px(4.0))
                        .child(message)
                        .when(!list.is_empty(), |this| this.child(references(&list, look)))
                        .children(hint.map(|hint| div().text_color(look.text_2).child(hint)))
                        .children(remedy.map(|remedy| {
                            Button::new("notice-remedy", remedy.label())
                                .small()
                                .outline()
                                .on_click(on(cx, |shell, window, cx| {
                                    shell.edit(window, cx, |editor| editor.take_remedy());
                                }))
                        })),
                )
                .child(
                    Button::icon("notice-dismiss", "x", "Dismiss")
                        .small()
                        .on_click(on(cx, |shell, _, cx| {
                            shell.change(cx, |editor| editor.alert = None);
                        })),
                )
                .into_any_element(),
        )
    }
}
