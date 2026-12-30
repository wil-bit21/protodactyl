//! What an import was unsure about, beside the screen it made.

use super::compare::view_message;
use super::shell::Shell;
use super::theme::{Look, RADIUS, look};
use super::widgets::{centred_note, mono, panel_head, quiet};
use crate::project::reports::finding_value;
use gpui::prelude::*;
use gpui::{AnyElement, Context, ElementId, FontWeight, Hsla, Role, SharedString, Window, div, px};

fn head(text: String, tone: Hsla) -> AnyElement {
    div()
        .px(px(12.0))
        .pt(px(12.0))
        .pb(px(4.0))
        .text_size(px(12.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(tone)
        .child(text)
        .into_any_element()
}

fn detail(text: String, look: Look) -> gpui::Div {
    div()
        .w_full()
        .text_size(px(12.0))
        .text_color(look.text_2)
        .child(text)
}

impl Shell {
    pub(super) fn render_import(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = look(cx);
        let read = self
            .editor()
            .and_then(|editor| editor.imports.first())
            .map(|listed| listed.read.as_ref().map(|_| ()).map_err(Clone::clone));
        match read {
            None => centred_note(
                "No import reports yet",
                "Run protodactyl import web <screen> --capture <dir> to create one.",
                look,
            )
            .into_any_element(),
            Some(Err(reason)) => div()
                .size_full()
                .relative()
                .child(view_message(reason, true, look))
                .into_any_element(),
            Some(Ok(())) => self.render_canvas(window, cx),
        }
    }

    /// One line about a layer, which selects it.
    fn import_row(
        &self,
        id: impl Into<ElementId>,
        node: &str,
        look: Look,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let active = self.editor().and_then(|editor| editor.node.as_deref()) == Some(node);
        let to = node.to_owned();
        div()
            .id(id)
            .role(Role::ListItem)
            .aria_label(SharedString::from(node.to_owned()))
            .aria_selected(active)
            .tab_index(0)
            .mx(px(6.0))
            .px(px(6.0))
            .py(px(4.0))
            .rounded(RADIUS)
            .border_1()
            .border_color(look.app.opacity(0.0))
            .focus_visible(|style| style.border_color(look.ring))
            .cursor_pointer()
            .when(active, |this| this.bg(look.active))
            .when(!active, |this| this.hover(|style| style.bg(look.hover)))
            .on_click(cx.listener(move |shell, _, _, cx| {
                shell.change(cx, |editor| editor.select(Some(&to)));
            }))
            .child(mono(node.to_owned()).w_full().truncate())
    }

    pub(super) fn render_import_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let look = look(cx);
        let editor = self.editor();
        let Some(import) = editor.and_then(|editor| editor.imported()).cloned() else {
            let listed = editor.is_some_and(|editor| !editor.imports.is_empty());
            let text = if listed {
                "Report unavailable"
            } else {
                "No report"
            };
            return div()
                .child(panel_head("Import", Vec::new(), look))
                .child(quiet(text, look))
                .into_any_element();
        };
        let mut rows = Vec::new();
        let none = |rows: &mut Vec<AnyElement>, count: usize| {
            if count == 0 {
                rows.push(quiet("None.", look).into_any_element());
            }
        };
        let low: Vec<_> = import.unsure().collect();
        rows.push(head(
            format!("Low-confidence containers ({})", low.len()),
            look.warn,
        ));
        none(&mut rows, low.len());
        for (index, container) in low.into_iter().enumerate() {
            let row = self.import_row(("import-low", index), &container.node, look, cx);
            let note = container.note.clone();
            rows.push(
                row.children(note.map(|note| detail(note, look)))
                    .into_any_element(),
            );
        }
        let generated = &import.generated_ids;
        rows.push(head(
            format!("Generated ids ({})", generated.len()),
            look.text,
        ));
        none(&mut rows, generated.len());
        for (index, made) in generated.iter().enumerate() {
            let row = self.import_row(("import-generated", index), &made.id, look, cx);
            rows.push(row.child(detail(made.origin(), look)).into_any_element());
        }
        let tokens = &import.tokens;
        rows.push(head(
            format!(
                "Tokens ({} matched, {} unmatched, {} inferred)",
                tokens.matched,
                tokens.unmatched.len(),
                tokens.inferred.len()
            ),
            look.text,
        ));
        for (index, token) in tokens.unmatched.iter().enumerate() {
            rows.push(
                self.import_row(("import-unmatched", index), &token.node, look, cx)
                    .child(mono(token.text()).w_full())
                    .child(detail("unmatched".into(), look))
                    .into_any_element(),
            );
        }
        let still = || div().px(px(12.0)).py(px(4.0));
        for token in &tokens.inferred {
            rows.push(
                still()
                    .child(mono(token.path.clone()))
                    .child(mono(finding_value(&token.value, None)))
                    .child(detail(format!("inferred, {} uses", token.uses), look))
                    .into_any_element(),
            );
        }
        rows.push(head(
            format!("Component candidates ({})", import.candidates.len()),
            look.text,
        ));
        none(&mut rows, import.candidates.len());
        for (at, candidate) in import.candidates.iter().enumerate() {
            rows.push(
                still()
                    .child(mono(candidate.signature.clone()))
                    .child(detail(format!("{} uses", candidate.count), look))
                    .into_any_element(),
            );
            for (index, node) in candidate.nodes.iter().enumerate() {
                let id = SharedString::from(format!("import-candidate-{at}-{index}"));
                rows.push(
                    self.import_row(id, node, look, cx)
                        .ml(px(18.0))
                        .into_any_element(),
                );
            }
        }
        if !import.notes.is_empty() {
            rows.push(head("Notes".into(), look.text));
            let notes = import.notes.iter();
            rows.extend(notes.map(|note| quiet(note.clone(), look).into_any_element()));
        }
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(panel_head("Import", Vec::new(), look))
            .child(
                div()
                    .px(px(12.0))
                    .pb(px(6.0))
                    .text_size(px(12.0))
                    .text_color(look.text_2)
                    .child(import.origin()),
            )
            .child(
                div()
                    .id("import-list")
                    .role(Role::List)
                    .aria_label("Import")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .pb(px(16.0))
                    .children(rows),
            )
            .into_any_element()
    }
}
