use super::icons::{icon, mark};
use super::menu::{Item, Menu, choices};
use super::shell::{Shell, on};
use super::theme::{RADIUS, RADIUS_SMALL, TOP_BAR, look};
use super::widgets::Button;
use crate::editor::{Form, Tab};
use crate::project::settings::ThemeChoice;
use gpui::prelude::*;
use gpui::{
    AnyElement, Context, FontWeight, MouseButton, Role, Window, WindowControlArea, div, px,
};
use gpui_component::tooltip::Tooltip;

pub const PALETTE_KEYS: &str = if cfg!(target_os = "macos") {
    "\u{2318}K"
} else {
    "Ctrl K"
};

/// Room for the window buttons macOS draws itself.
const TRAFFIC_LIGHTS: f32 = 76.0;

impl Shell {
    pub fn render_top_bar(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let look = look(cx);
        let narrow = window.viewport_size().width < px(1180.0);
        let mac = cfg!(target_os = "macos") && !window.is_fullscreen();
        div()
            .id("top-bar")
            .flex()
            .flex_none()
            .items_center()
            .h(TOP_BAR)
            .pl(px(if mac { TRAFFIC_LIGHTS } else { 14.0 }))
            .bg(look.app)
            .window_control_area(WindowControlArea::Drag)
            .when(!cfg!(target_os = "windows"), |this| {
                this.on_mouse_down(MouseButton::Left, |event, window, _| {
                    if event.click_count == 2 {
                        window.zoom_window();
                    } else {
                        window.start_window_move();
                    }
                })
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(mark(18.0, look.text))
                    .children(self.render_place(cx)),
            )
            .children(self.render_views(narrow, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap(px(4.0))
                    .pr(px(if cfg!(target_os = "macos") { 10.0 } else { 6.0 }))
                    .children(self.render_mockup_choices(narrow, cx))
                    .child(self.render_theme_button(cx))
                    .when(self.open.is_some(), |this| {
                        this.child(self.render_palette_button(cx))
                    }),
            )
            .children(self.render_window_buttons(window, cx))
    }

    /// Project, screen and state.
    fn render_place(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let look = look(cx);
        let Some(editor) = self.editor() else {
            return vec![
                div()
                    .pl(px(2.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Protodactyl")
                    .into_any_element(),
            ];
        };
        let name = editor.store.manifest().name.clone();
        let recent: Vec<Item> = self
            .settings
            .recent
            .iter()
            .filter(|root| **root != editor.store.root)
            .take(5)
            .map(|root| {
                let label = root.file_name().map_or_else(
                    || root.display().to_string(),
                    |name| name.to_string_lossy().into(),
                );
                let root = root.clone();
                Item::new(
                    label,
                    on(cx, move |shell, window, cx| {
                        shell.open_folder(&root, window, cx)
                    }),
                )
                .icon("history")
            })
            .collect();
        let mut project = vec![
            Item::new(
                "Open project",
                on(cx, |shell, window, cx| shell.pick_folder(window, cx)),
            )
            .icon("folder-open"),
            Item::new(
                "Show in file manager",
                on(cx, |shell, _, cx| {
                    if let Some(editor) = shell.editor() {
                        cx.reveal_path(&editor.store.design());
                    }
                }),
            )
            .icon("folder"),
            Item::new(
                "Close project",
                on(cx, |shell, window, _| {
                    shell.close_project();
                    window.set_window_title("Protodactyl");
                }),
            )
            .icon("x"),
        ];
        project.extend(recent);
        let mut parts = vec![
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .child(Menu::picker("project-menu", "Project", name, project))
                .into_any_element(),
            div()
                .flex_none()
                .w(px(1.0))
                .h(px(14.0))
                .mx(px(2.0))
                .bg(look.border_strong)
                .into_any_element(),
        ];
        let screens: Vec<(String, String)> = editor
            .store
            .screens()
            .into_iter()
            .map(|id| (id.clone(), id))
            .collect();
        let screen = editor.screen.clone().unwrap_or_default();
        let shell = cx.weak_entity();
        let pick = choices(&screens, &screen, move |id, window, cx| {
            let _ = shell.update(cx, |shell, cx| {
                shell.edit(window, cx, |editor| editor.open_screen(id, None));
            });
        });
        let shown = if screen.is_empty() {
            "No screens".to_owned()
        } else {
            screen.clone()
        };
        parts.push(Menu::picker("screen-picker", "Screen", shown, pick).into_any_element());
        {
            let mut states = vec![(String::new(), "@default".to_owned())];
            states.extend(
                editor
                    .store
                    .states(&screen)
                    .into_iter()
                    .map(|id| (id.clone(), format!("@{id}"))),
            );
            let state = editor.state.clone().unwrap_or_default();
            let shown = if state.is_empty() {
                "@default".to_owned()
            } else {
                format!("@{state}")
            };
            let shell = cx.weak_entity();
            let pick = choices(&states, &state, move |id, window, cx| {
                let state = Some(id).filter(|id| !id.is_empty());
                let _ = shell.update(cx, |shell, cx| {
                    shell.edit(window, cx, |editor| {
                        let screen = editor.screen.clone().unwrap_or_default();
                        editor.open_screen(&screen, state);
                    });
                });
            });
            parts.push(
                Menu::picker("state-picker", "State", shown, pick)
                    .disabled(states.len() < 2)
                    .into_any_element(),
            );
        }
        parts
    }

    fn render_views(&self, narrow: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let current = self.editor()?.tab;
        let tab = |id: &'static str, text: &'static str, icon: &'static str, tab: Tab| {
            Button::tab(id, text, current == tab)
                .icon_only(narrow && current != tab)
                .with_icon(icon)
                .on_click(on(cx, move |shell, window, cx| {
                    // Pressing the open view again goes back to the mockup.
                    let open = shell.editor().is_some_and(|editor| editor.tab == tab);
                    let tab = if open { Tab::Design } else { tab };
                    shell.show_tab(tab, window, cx)
                }))
        };
        Some(
            div()
                .id("views")
                .role(Role::TabList)
                .aria_label("Views")
                .flex()
                .flex_none()
                .gap(px(2.0))
                .child(tab("view-design", "Design", "frame", Tab::Design))
                .child(tab("view-flows", "Flows", "workflow", Tab::Flows))
                .child(tab("view-compare", "Compare", "git-compare", Tab::Compare))
                .child(tab("view-import", "Import", "import", Tab::Import))
                .into_any_element(),
        )
    }

    /// Which form, device and mode the mockup is shown in.
    fn render_mockup_choices(&self, narrow: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let look = look(cx);
        let Some(editor) = self.editor() else {
            return Vec::new();
        };
        let mut parts = Vec::new();
        {
            let form = editor.form().filter(|_| editor.screen.is_some());
            let able = form.is_some() && editor.component.is_none();
            let choice = |id: &'static str, text: &'static str, value: Form| {
                let chosen = Some(value) == form;
                let hint = format!("Preview the {text} form of this screen");
                div()
                    .id(id)
                    .role(Role::RadioButton)
                    .aria_label(text)
                    .aria_selected(chosen)
                    .flex()
                    .items_center()
                    .h(px(22.0))
                    .px(px(8.0))
                    .rounded(RADIUS_SMALL)
                    .border_1()
                    .border_color(look.app.opacity(0.0))
                    .text_size(px(12.0))
                    .text_color(match (able, chosen) {
                        (false, _) => look.text_3,
                        (true, true) => look.text,
                        (true, false) => look.text_2,
                    })
                    .when(chosen, |this| this.bg(look.selected))
                    .child(text)
                    .tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx))
                    .when(able, |this| {
                        this.tab_index(0)
                            .cursor_pointer()
                            .focus_visible(|style| style.border_color(look.ring))
                            .on_click(cx.listener(move |shell, _, window, cx| {
                                shell.edit(window, cx, |editor| editor.show_form(value));
                                shell.replay(cx);
                            }))
                    })
            };
            parts.push(
                div()
                    .id("platform-switch")
                    .role(Role::RadioGroup)
                    .aria_label("Platform")
                    .flex()
                    .flex_none()
                    .gap(px(2.0))
                    .p(px(2.0))
                    .rounded(RADIUS)
                    .bg(look.hover)
                    .child(choice("platform-ios", "iOS", Form::Ios))
                    .child(choice("platform-android", "Android", Form::Android))
                    .into_any_element(),
            );
        }
        let device = editor.shown_device().unwrap_or_default();
        let devices: Vec<(String, String)> = editor
            .devices()
            .into_iter()
            .map(|id| (id.clone(), id))
            .collect();
        let shell = cx.weak_entity();
        let pick = choices(&devices, &device, move |id, window, cx| {
            let _ = shell.update(cx, |shell, cx| {
                shell.edit(window, cx, |editor| {
                    editor.device =
                        Some(id.to_owned()).filter(|id| editor.own_device().as_ref() != Some(id));
                });
                shell.replay(cx);
            });
        });
        parts.push(if narrow {
            Menu::icon(
                "device-picker",
                format!("Device: {device}"),
                "smartphone",
                pick,
            )
            .disabled(editor.screen.is_none())
            .into_any_element()
        } else {
            Menu::picker("device-picker", "Device", device, pick)
                .disabled(editor.screen.is_none())
                .into_any_element()
        });
        let switches = editor.modes().len() > 1;
        let mode = editor.shown_mode().unwrap_or_default();
        let hint = if switches {
            format!("Mockup mode: {mode} (M)")
        } else {
            "This mockup has no modes".into()
        };
        parts.push(
            Button::icon("mode-toggle", "contrast", hint)
                .disabled(!switches)
                .on_click(on(cx, |shell, window, cx| shell.next_mode(window, cx)))
                .into_any_element(),
        );
        parts.push(
            div()
                .flex_none()
                .w(px(1.0))
                .h(px(16.0))
                .mx(px(2.0))
                .bg(look.border)
                .into_any_element(),
        );
        parts
    }

    fn render_theme_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (drawing, name) = match self.settings.theme {
            ThemeChoice::System => ("monitor", "Editor theme: follows the system"),
            ThemeChoice::Light => ("sun", "Editor theme: light"),
            ThemeChoice::Dark => ("moon", "Editor theme: dark"),
        };
        Button::icon("theme-toggle", drawing, name).on_click(on(cx, |shell, window, cx| {
            shell.choose_theme(shell.settings.theme.next(), window, cx);
        }))
    }

    fn render_palette_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx);
        div()
            .id("palette-button")
            .role(Role::Button)
            .aria_label("Command palette")
            .aria_keyshortcuts("Control+K")
            .tab_index(0)
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.0))
            .h(px(28.0))
            .px(px(8.0))
            .rounded(RADIUS)
            .border_1()
            .border_color(look.border_strong)
            .bg(look.raised)
            .text_color(look.text_2)
            .text_size(px(12.0))
            .cursor_pointer()
            .hover(|style| style.bg(look.hover))
            .focus_visible(|style| style.border_color(look.ring))
            .child(icon("search", 14.0, look.text_2))
            .child(PALETTE_KEYS)
            .on_click(cx.listener(|shell, _, window, cx| shell.open_palette(window, cx)))
    }

    /// Minimise, maximise and close, where the system does not draw them.
    fn render_window_buttons(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if cfg!(target_os = "macos") {
            return None;
        }
        let look = look(cx);
        let full = window.is_maximized();
        let button = |id: &'static str, name: &'static str, drawing: &'static str, area| {
            let closes = area == WindowControlArea::Close;
            div()
                .id(id)
                .role(Role::Button)
                .aria_label(name)
                .flex()
                .items_center()
                .justify_center()
                .w(px(44.0))
                .h_full()
                .hover(|style| style.bg(if closes { look.error } else { look.hover }))
                .active(|style| style.bg(if closes { look.error } else { look.active }))
                .window_control_area(area)
                .child(icon(drawing, 14.0, look.text_2))
                .when(!cfg!(target_os = "windows"), |this| {
                    this.on_click(move |_, window, _| match area {
                        WindowControlArea::Min => window.minimize_window(),
                        WindowControlArea::Max => window.zoom_window(),
                        _ => window.remove_window(),
                    })
                })
        };
        Some(
            div()
                .flex()
                .flex_none()
                .h_full()
                .child(button(
                    "window-min",
                    "Minimise",
                    "minus",
                    WindowControlArea::Min,
                ))
                .child(button(
                    "window-max",
                    if full { "Restore" } else { "Maximise" },
                    if full { "copy" } else { "square" },
                    WindowControlArea::Max,
                ))
                .child(button(
                    "window-close",
                    "Close",
                    "x",
                    WindowControlArea::Close,
                ))
                .into_any_element(),
        )
    }

    pub fn show_tab(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        if tab != Tab::Flows {
            self.preview = None;
        }
        self.edit(window, cx, |editor| editor.show_tab(tab));
        window.focus(&self.focus, cx);
    }

    pub fn next_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.edit(window, cx, |editor| editor.next_mode());
        self.replay(cx);
    }

    /// Shows the running preview in the newly chosen device or mode.
    pub fn replay(&mut self, cx: &mut Context<Self>) {
        if let Some(preview) = self.preview.clone() {
            let shown = self
                .editor()
                .map(|editor| (editor.shown_mode(), editor.device.clone()));
            preview.update(cx, |preview, cx| {
                if let Some((mode, device)) = shown {
                    preview.restyle(mode, device);
                }
                preview.reload(cx);
            });
        }
        cx.notify();
    }
}
