use super::shell::{Panel, Shell, on};
use super::theme::{Look, STATUS_BAR, look};
use super::widgets::{Button, floating, quiet};
use crate::editor::now_ms;
use crate::project::problems;
use gpui::prelude::*;
use gpui::{Context, FontWeight, Role, Window, deferred, div, px};
use gpui_component::tooltip::Tooltip;
use protodactyl_model::validate::Severity;

/// How long ago something happened, in as few letters as possible.
pub fn ago(at_ms: u64) -> String {
    let seconds = now_ms().saturating_sub(at_ms) / 1000;
    match seconds {
        0..5 => "now".into(),
        5..60 => format!("{seconds}s ago"),
        60..3600 => format!("{}m ago", seconds / 60),
        3600..86_400 => format!("{}h ago", seconds / 3600),
        _ => format!("{}d ago", seconds / 86_400),
    }
}

/// The last folders of a path, which say more than the first.
fn short_path(path: &std::path::Path) -> String {
    let parts: Vec<_> = path
        .components()
        .map(|part| part.as_os_str().to_string_lossy())
        .collect();
    match parts.as_slice() {
        [.., above, folder] if parts.len() > 3 => {
            format!("{above}{}{folder}", std::path::MAIN_SEPARATOR)
        }
        _ => path.display().to_string(),
    }
}

fn bar_line(look: Look) -> gpui::Div {
    div()
        .flex_none()
        .w(px(1.0))
        .h(px(12.0))
        .bg(look.border_strong)
}

impl Shell {
    pub fn render_status(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx);
        let Some(open) = &self.open else {
            return div().into_any_element();
        };
        let editor = &open.editor;
        let (dot, live) = if open.live {
            (look.pass, "Live")
        } else {
            (look.warn, "Not watching for changes")
        };
        let recorded = editor
            .activity()
            .into_iter()
            .find(|row| !row.undone && row.who != "disk");
        let recorded = recorded.map(|row| (format!("{}: {}", row.who, row.what), row.at_ms));
        let said = self
            .message
            .as_ref()
            .map(|said| (said.text.clone(), said.at_ms));
        let activity = [recorded, said]
            .into_iter()
            .flatten()
            .max_by_key(|(_, at)| *at);
        self.shown_age = activity.as_ref().map(|(_, at)| (*at, ago(*at)));
        let broken = editor.store.broken.clone();
        let held = self.held.is_some();
        let error = self.held.clone().or(broken);
        let compared = editor.reports.first();
        let compared = compared.and_then(|listed| Some(listed.read.as_ref().ok()?.brief()));
        let found = editor.problems.as_deref().unwrap_or_default();
        let errors = found.iter().any(|found| found.severity == Severity::Error);
        let tone = if errors {
            look.error
        } else if !found.is_empty() {
            look.warn
        } else {
            look.text_2
        };
        let toggle = |panel: Panel| {
            on(cx, move |shell, _, _| {
                shell.panel = Some(panel).filter(|panel| shell.panel != Some(*panel));
            })
        };
        let bar = div()
            .id("status-bar")
            .role(Role::Status)
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .h(STATUS_BAR)
            .px(px(12.0))
            .text_size(px(12.0))
            .text_color(look.text_2)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(6.0))
                    .child(div().size(px(6.0)).rounded_full().bg(dot))
                    .child(live),
            )
            .child(bar_line(look))
            .child(
                div()
                    .id("project-folder")
                    .max_w(px(280.0))
                    .truncate()
                    .child(short_path(&editor.store.root))
                    .tooltip({
                        let path = editor.store.root.display().to_string();
                        move |window, cx| Tooltip::new(path.clone()).build(window, cx)
                    }),
            )
            .when_some(error, |this, error| {
                this.child(bar_line(look))
                    .child(
                        div()
                            .id("status-error")
                            .role(Role::Alert)
                            .aria_label(error.clone())
                            .min_w_0()
                            .truncate()
                            .text_color(look.error)
                            .child(error.clone())
                            .tooltip(move |window, cx| {
                                Tooltip::new(error.clone()).build(window, cx)
                            }),
                    )
                    .when(held, |this| {
                        this.child(
                            Button::icon("status-dismiss", "x", "Dismiss this message")
                                .small()
                                .on_click(on(cx, |shell, _, _| shell.held = None)),
                        )
                    })
            })
            .when_some(activity, |this, (text, at)| {
                this.child(bar_line(look)).child(
                    div()
                        .flex()
                        .min_w_0()
                        .gap(px(6.0))
                        .child(div().min_w_0().truncate().child(text))
                        .child(div().flex_none().child(ago(at))),
                )
            })
            .when_some(compared, |this, compared| {
                this.child(bar_line(look)).child(
                    Button::new("compare-summary", format!("last compare: {compared}"))
                        .small()
                        .hint("Open the newest compare report")
                        .on_click(on(cx, |shell, window, cx| {
                            shell.open_report(0, window, cx);
                        })),
                )
            })
            .child(div().flex_1())
            .child(
                Button::new("problems-toggle", problems::summary(found))
                    .small()
                    .tone(tone)
                    .active(self.panel == Some(Panel::Problems))
                    .on_click(toggle(Panel::Problems)),
            )
            .child(
                Button::new("activity-toggle", "Activity")
                    .small()
                    .active(self.panel == Some(Panel::Activity))
                    .on_click(toggle(Panel::Activity)),
            );
        let panel = match self.panel {
            Some(Panel::Problems) => Some(self.render_problems(cx).into_any_element()),
            Some(Panel::Activity) => Some(self.render_activity(cx).into_any_element()),
            None => None,
        };
        bar.when_some(panel, |this, panel| {
            this.child(deferred(
                div()
                    .absolute()
                    .right(px(8.0))
                    .bottom(STATUS_BAR + px(4.0))
                    .child(panel),
            ))
        })
        .into_any_element()
    }

    fn render_problems(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx);
        let found = self
            .editor()
            .and_then(|editor| editor.problems.clone())
            .unwrap_or_default();
        floating(look)
            .id("problems")
            .role(Role::List)
            .aria_label("Problems")
            .w(px(480.0))
            .max_h(px(320.0))
            .overflow_y_scroll()
            .py(px(4.0))
            .when(found.is_empty(), |this| {
                this.child(quiet("No problems", look))
            })
            .children(found.into_iter().enumerate().map(|(index, found)| {
                let (word, tone) = match found.severity {
                    Severity::Error => ("Error", look.error),
                    Severity::Warning => ("Warning", look.warn),
                };
                let place = match &found.at {
                    Some(at) => format!("{} at {at}", found.file),
                    None => found.file.clone(),
                };
                let spot = self
                    .editor()
                    .and_then(|editor| editor.store.spot(&found.file, found.at.as_deref()));
                let hint = match &spot {
                    Some(_) => "Go to it",
                    None => "Nothing to open for this file",
                };
                div()
                    .id(("problem", index))
                    .role(Role::Button)
                    .aria_label(format!("{word}: {}", found.message))
                    .tooltip(move |window, cx| Tooltip::new(hint).build(window, cx))
                    .flex()
                    .gap(px(8.0))
                    .px(px(12.0))
                    .py(px(6.0))
                    .child(
                        div()
                            .flex_none()
                            .w(px(56.0))
                            .text_size(px(12.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(tone)
                            .child(word),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(found.message)
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(look.text_2)
                                    .child(place),
                            )
                            .when_some(found.hint, |this, hint| {
                                this.child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(look.text_2)
                                        .child(hint),
                                )
                            }),
                    )
                    .when_some(spot, |this, spot| {
                        this.tab_index(0)
                            .cursor_pointer()
                            .hover(|style| style.bg(look.hover))
                            .focus_visible(|style| style.bg(look.hover))
                            .on_click(cx.listener(move |shell, _, window, cx| {
                                shell.preview = None;
                                shell.edit(window, cx, |editor| editor.go_to(&spot));
                                shell.panel = None;
                            }))
                    })
            }))
    }

    fn render_activity(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx);
        let rows = self
            .editor()
            .map(|editor| editor.activity())
            .unwrap_or_default();
        let empty = rows.is_empty();
        let rows = rows.into_iter().enumerate().map(|(index, row)| {
            let files = row.files;
            div()
                .id(("activity", index))
                .role(Role::ListItem)
                .aria_label(format!("{}: {}", row.who, row.what))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(8.0))
                .h(px(28.0))
                .px(px(12.0))
                .child(
                    div()
                        .flex_none()
                        .w(px(48.0))
                        .text_color(look.text_2)
                        .child(row.who),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .when(row.undone, |this| {
                            this.line_through().text_color(look.text_2)
                        })
                        .child(row.what),
                )
                .when(row.undone, |this| {
                    this.child(div().text_color(look.text_2).child("undone"))
                })
                .child(
                    div()
                        .flex_none()
                        .text_color(look.text_2)
                        .child(ago(row.at_ms)),
                )
                .when(!files.is_empty(), |this| {
                    this.tooltip(move |window, cx| Tooltip::new(files.clone()).build(window, cx))
                })
        });
        floating(look)
            .id("activity")
            .role(Role::List)
            .aria_label("Activity")
            .w(px(420.0))
            .max_h(px(320.0))
            .overflow_y_scroll()
            .py(px(4.0))
            .text_size(px(12.0))
            .when(empty, |this| this.child(quiet("No edits yet", look)))
            .children(rows)
    }
}
