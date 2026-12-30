use super::icons::{icon, mark};
use super::shell::{Shell, on};
use super::theme::{RADIUS, RADIUS_LARGE, look};
use super::widgets::Button;
use crate::project::create::KITS;
use gpui::prelude::*;
use gpui::{Context, FontWeight, Role, Window, div, px};

impl Shell {
    pub fn render_welcome(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx);
        let content = match &self.empty_folder {
            Some(folder) => {
                let name = folder.file_name().map_or_else(
                    || folder.display().to_string(),
                    |name| name.to_string_lossy().into(),
                );
                self.render_new_project(name, folder.display().to_string(), cx)
                    .into_any_element()
            }
            None => self.render_start(cx).into_any_element(),
        };
        div().flex_1().min_h_0().p(px(8.0)).pt_0().child(
            div()
                .id("welcome")
                .size_full()
                .overflow_y_scroll()
                .rounded(RADIUS_LARGE)
                .border_1()
                .border_color(look.border)
                .bg(look.canvas)
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .w(px(440.0))
                        .py(px(24.0))
                        .flex()
                        .flex_col()
                        .gap(px(16.0))
                        .child(content)
                        .when_some(self.problem.clone(), |this, problem| {
                            this.child(
                                div()
                                    .id("welcome-problem")
                                    .role(Role::Alert)
                                    .text_size(px(12.0))
                                    .text_color(look.error)
                                    .child(problem),
                            )
                        }),
                ),
        )
    }

    fn render_start(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx);
        let recent = self.settings.recent.clone();
        div()
            .flex()
            .flex_col()
            .gap(px(20.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(mark(32.0, look.text))
                    .child(
                        div()
                            .pt(px(4.0))
                            .text_size(px(20.0))
                            .line_height(px(26.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Open a project"),
                    )
                    .child(
                        div()
                            .text_color(look.text_2)
                            .child("Choose your app's folder. Its designs are kept in a folder named design, as plain files."),
                    ),
            )
            .child(
                div().flex().child(
                    Button::new("open-folder", "Open folder")
                        .with_icon("folder-open")
                        .primary()
                        .on_click(on(cx, |shell, window, cx| shell.pick_folder(window, cx))),
                ),
            )
            .when(!recent.is_empty(), |this| {
                this.child(
                    div()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .pb(px(6.0))
                                .text_size(px(12.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child("Recent"),
                        )
                        .children(recent.into_iter().enumerate().map(|(index, root)| {
                            let name = root.file_name().map_or_else(
                                || root.display().to_string(),
                                |name| name.to_string_lossy().into(),
                            );
                            let missing = !root.is_dir();
                            let (path, gone) = (root.clone(), root.clone());
                            div()
                                .id(("recent", index))
                                .group("recent")
                                .role(Role::Button)
                                .aria_label(name.clone())
                                .tab_index(0)
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .h(px(34.0))
                                .px(px(8.0))
                                .mx(px(-8.0))
                                .rounded(RADIUS)
                                .border_1()
                                .border_color(look.app.opacity(0.0))
                                .focus_visible(|style| style.border_color(look.ring))
                                .hover(|style| style.bg(look.hover))
                                .cursor_pointer()
                                .on_click(cx.listener(move |shell, _, window, cx| {
                                    shell.open_folder(&path, window, cx);
                                }))
                                .child(icon("folder", 16.0, look.text_2))
                                .child(div().flex_none().child(name))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(px(12.0))
                                        .text_color(look.text_2)
                                        .child(if missing {
                                            "Not found".to_owned()
                                        } else {
                                            root.display().to_string()
                                        }),
                                )
                                .child(
                                    div().invisible().group_hover("recent", |style| style.visible()).child(
                                        Button::icon(("forget", index), "x", "Remove from this list")
                                            .small()
                                            .on_click(on(cx, move |shell, _, cx| {
                                                shell.settings.forget(&gone);
                                                cx.stop_propagation();
                                            })),
                                    ),
                                )
                        })),
                )
            })
    }

    fn render_new_project(
        &self,
        name: String,
        path: String,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let look = look(cx);
        div()
            .flex()
            .flex_col()
            .gap(px(20.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_size(px(20.0))
                            .line_height(px(26.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("Start a project in {name}")),
                    )
                    .child(
                        div()
                            .text_color(look.text_2)
                            .child("This folder has no designs yet. Choose what to start with; a folder named design is added to it."),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(12.0))
                            .text_color(look.text_2)
                            .child(path),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .children(KITS.into_iter().enumerate().map(|(index, (kit, name, about))| {
                        div()
                            .id(("kit", index))
                            .role(Role::Button)
                            .aria_label(name)
                            .tab_index(0)
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .px(px(12.0))
                            .h(px(52.0))
                            .rounded(RADIUS_LARGE)
                            .border_1()
                            .border_color(look.border)
                            .bg(look.raised)
                            .focus_visible(|style| style.border_color(look.ring))
                            .hover(|style| style.bg(look.hover))
                            .cursor_pointer()
                            .on_click(cx.listener(move |shell, _, window, cx| {
                                shell.create_here(kit, window, cx);
                            }))
                            .child(
                                div()
                                    .flex_1()
                                    .child(div().font_weight(FontWeight::MEDIUM).child(name))
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(look.text_2)
                                            .child(about),
                                    ),
                            )
                            .child(icon("chevron-right", 16.0, look.text_2))
                    })),
            )
            .child(
                div().flex().gap(px(6.0)).child(
                    Button::new("other-folder", "Choose another folder").on_click(on(
                        cx,
                        |shell, window, cx| shell.pick_folder(window, cx),
                    )),
                ).child(
                    Button::new("back-to-start", "Cancel").on_click(on(cx, |shell, _, _| {
                        shell.empty_folder = None;
                    })),
                ),
            )
    }
}
