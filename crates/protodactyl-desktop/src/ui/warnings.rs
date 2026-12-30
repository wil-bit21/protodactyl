//! What the drawing had to make up, listed over the canvas.

use super::shell::{Shell, on};
use super::theme::Look;
use super::widgets::{Button, floating};
use crate::logic::warnings::Warning;
use gpui::prelude::*;
use gpui::{AnyElement, Context, Role, div, px};

impl Shell {
    pub(super) fn render_warnings(
        &self,
        warnings: Vec<Warning>,
        look: Look,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if warnings.is_empty() {
            return None;
        }
        // Folding lasts until the drawing has something else to say.
        let open = self.canvas.folded.as_ref() != Some(&warnings);
        let count = match warnings.len() {
            1 => "1 warning".to_owned(),
            count => format!("{count} warnings"),
        };
        let folded = open.then(|| warnings.clone());
        let row = |(index, warning): (usize, Warning)| {
            div()
                .flex()
                .flex_col()
                .items_start()
                .gap(px(2.0))
                .px(px(8.0))
                .py(px(4.0))
                .text_size(px(12.0))
                .child(div().w_full().child(warning.message))
                .children(
                    warning
                        .hint
                        .map(|hint| div().w_full().text_color(look.text_2).child(hint)),
                )
                .children(warning.node.map(|node| {
                    Button::new(("warning-select", index), format!("Select {node}"))
                        .small()
                        .outline()
                        .on_click(on(cx, move |shell, window, cx| {
                            shell.edit(window, cx, |editor| editor.select(Some(&node)));
                        }))
                }))
        };
        Some(
            floating(look)
                .id("render-warnings")
                .role(Role::Status)
                .aria_label("Warnings about this drawing")
                .absolute()
                .top(px(10.0))
                .right(px(10.0))
                .w(px(if open { 280.0 } else { 124.0 }))
                .max_h(px(320.0))
                .overflow_y_scroll()
                .p(px(3.0))
                .child(
                    Button::new("render-warnings-toggle", count)
                        .small()
                        .with_icon(if open {
                            "chevron-down"
                        } else {
                            "chevron-right"
                        })
                        .hint(if open { "Fold" } else { "Show" })
                        .on_click(on(cx, move |shell, _, _| {
                            shell.canvas.folded = folded.clone();
                        })),
                )
                .when(open, |this| {
                    this.children(warnings.into_iter().enumerate().map(row))
                })
                .into_any_element(),
        )
    }
}
