//! The Properties panel while no layer is selected: it is about the screen.

use super::field::Field as TextField;
use super::menu::{Menu, choices};
use super::properties::{labelled, switch};
use super::shell::{Shell, on};
use super::theme::Look;
use super::widgets::{mono, quiet};
use crate::logic::screens::{BarEdit, plan_set, plan_status_bar};
use crate::logic::target::{View, screen_path};
use crate::logic::value::{num, shown, text_at};
use gpui::prelude::*;
use gpui::{AnyElement, Context, FontWeight, Role, SharedString, div, px};
use protodactyl_model::DeviceProfile;
use serde_json::{Value, json};

const STYLES: [(&str, &str); 3] = [
    ("auto", "Auto"),
    ("light-content", "Light content"),
    ("dark-content", "Dark content"),
];

fn owned(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(id, label)| (id.to_string(), label.to_string()))
        .collect()
}

fn size_of(device: &DeviceProfile) -> String {
    let side = |side: f64| num(side).to_string();
    format!("{}\u{d7}{}", side(device.width), side(device.height))
}

/// A device in one line: its size, density, platform and what it keeps for itself.
fn facts_of(device: &DeviceProfile) -> String {
    let own = serde_json::to_value(device).unwrap_or_default();
    let mut parts = vec![size_of(device)];
    let mut named = |before: &str, value: Option<Value>, after: &str| {
        let text = value.as_ref().map(shown).unwrap_or_default();
        if !matches!(text.as_str(), "" | "0" | "none" | "false") {
            parts.push(format!("{before}{text}{after}"));
        }
    };
    named("", own.get("density").cloned(), "x");
    named("", own.get("platform").cloned(), "");
    named("status bar ", own.get("statusBar").cloned(), "");
    named("nav bar ", own.get("navBar").cloned(), "");
    named(
        "cutout ",
        serde_json::to_value(device.effective_cutout()).ok(),
        "",
    );
    named(
        "nav ",
        serde_json::to_value(device.effective_nav_style()).ok(),
        "",
    );
    parts.join(" \u{b7} ")
}

impl Shell {
    /// A picker that writes one property of the screen.
    fn screen_choice(
        &self,
        label: &'static str,
        options: Vec<(String, String)>,
        value: &str,
        look: Look,
        cx: &mut Context<Self>,
        pick: impl Fn(&mut Shell, &str, &mut gpui::Window, &mut Context<Shell>) + 'static,
    ) -> gpui::Div {
        let text = options
            .iter()
            .find(|(id, _)| id == value)
            .map_or(value.to_owned(), |(_, label)| label.clone());
        let shell = cx.weak_entity();
        let items = choices(&options, value, move |picked, window, cx| {
            let _ = shell.update(cx, |shell, cx| pick(shell, picked, window, cx));
        });
        labelled(label, false, look).child(
            Menu::picker(
                SharedString::from(format!("screen-{label}")),
                label,
                text,
                items,
            )
            .boxed()
            .faint(value.is_empty()),
        )
    }

    pub(super) fn render_screen_properties(
        &self,
        look: Look,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let Some(editor) = self.editor() else {
            return Vec::new();
        };
        let Some(screen) = editor.screen.clone() else {
            return vec![
                quiet("Nothing selected", look)
                    .pt(px(12.0))
                    .into_any_element(),
            ];
        };
        let file = editor
            .store
            .file(&screen_path(&screen))
            .cloned()
            .unwrap_or_default();
        let state = editor.state.clone();
        let own = |key: &str| text_at(&file, key).unwrap_or_default().to_owned();
        let holder = match &state {
            Some(state) => file.get("states").and_then(|states| states.get(state)),
            None => Some(&file),
        };
        let bar = holder.and_then(|holder| holder.get("statusBar")).cloned();
        let by_mode = bar.as_ref().and_then(Value::as_object).cloned();
        let mut modes = editor.modes().to_vec();
        if modes.is_empty() {
            modes = vec!["light".into(), "dark".into()];
        }
        let extra = by_mode.iter().flat_map(|bars| bars.keys().cloned());
        for mode in std::iter::once(own("mode")).chain(extra) {
            if !mode.is_empty() && !modes.contains(&mode) {
                modes.push(mode);
            }
        }
        let refused = |at: &str| self.refused(at, look);
        let mut rows: Vec<AnyElement> = vec![
            div()
                .pt(px(8.0))
                .pb(px(8.0))
                .child(mono(screen.clone()).font_weight(FontWeight::SEMIBOLD))
                .children(text_at(&file, "name").map(|name| {
                    div()
                        .text_size(px(12.0))
                        .text_color(look.text_2)
                        .child(name.to_owned())
                }))
                .into_any_element(),
        ];
        if let Some(gone) = editor.gone.as_ref() {
            rows.push(
                div()
                    .id("refused")
                    .role(Role::Alert)
                    .aria_label(gone.clone())
                    .pb(px(8.0))
                    .text_size(px(12.0))
                    .text_color(look.error)
                    .child(gone.clone())
                    .into_any_element(),
            );
        }
        if let Some(state) = &state {
            rows.push(
                div()
                    .pb(px(8.0))
                    .text_size(px(12.0))
                    .text_color(look.text_2)
                    .child(format!(
                        "Editing state @{state}: its status bar is kept with the state. Select a layer to change it in this state."
                    ))
                    .into_any_element(),
            );
        } else {
            rows.extend(self.render_base_properties(&screen, &file, &modes, look, cx));
        }
        let write_bar = {
            let (screen, state, modes) = (screen.clone(), state.clone(), modes.clone());
            move |shell: &mut Shell,
                  edit: BarEdit,
                  window: &mut gpui::Window,
                  cx: &mut Context<Shell>| {
                shell.write_at("screen-statusBar", window, cx, |view| {
                    plan_status_bar(view, &screen, state.as_deref(), &edit, &modes)
                });
            }
        };
        match &by_mode {
            Some(bars) => {
                rows.push(
                    div()
                        .pt(px(4.0))
                        .text_size(px(12.0))
                        .text_color(look.text_2)
                        .child("Status bar")
                        .into_any_element(),
                );
                for mode in &modes {
                    let value = bars.get(mode).and_then(Value::as_str).unwrap_or("auto");
                    let (write, to) = (write_bar.clone(), mode.clone());
                    let shell = cx.weak_entity();
                    let styles = owned(&STYLES);
                    let text = styles.iter().find(|(id, _)| id == value);
                    let text = text.map_or(value.to_owned(), |(_, label)| label.clone());
                    let items = choices(&styles, value, move |picked, window, cx| {
                        let edit = BarEdit::Mode(to.clone(), picked.to_owned());
                        let _ = shell.update(cx, |shell, cx| write(shell, edit, window, cx));
                    });
                    let id = SharedString::from(format!("screen-bar-{mode}"));
                    let name = format!("Status bar in {mode}");
                    rows.push(
                        labelled(mode.clone(), false, look)
                            .child(Menu::picker(id, name, text, items).boxed())
                            .into_any_element(),
                    );
                }
            }
            None => {
                let mut styles = vec![(String::new(), "Not set".to_owned())];
                styles.extend(owned(&STYLES));
                let value = bar.as_ref().and_then(Value::as_str).unwrap_or_default();
                let write = write_bar.clone();
                rows.push(
                    self.screen_choice(
                        "Status bar",
                        styles,
                        value,
                        look,
                        cx,
                        move |shell, picked, window, cx| {
                            let style = Some(picked.to_owned()).filter(|style| !style.is_empty());
                            write(shell, BarEdit::Style(style), window, cx);
                        },
                    )
                    .into_any_element(),
                );
            }
        }
        let is_by_mode = by_mode.is_some();
        let toggle = on(cx, move |shell, window, cx| {
            write_bar(shell, BarEdit::PerMode(!is_by_mode), window, cx);
        });
        rows.push(
            labelled("Per mode", false, look)
                .child(
                    div().flex().items_center().h(super::theme::ROW).child(
                        switch(
                            "screen-bar-per-mode".into(),
                            "Status bar per mode".into(),
                            is_by_mode,
                            look,
                        )
                        .on_click(move |_, window, cx| toggle(window, cx)),
                    ),
                )
                .into_any_element(),
        );
        rows.extend(refused("screen-statusBar"));
        let drawn = editor.root().and_then(|layout| layout.status_bar.clone());
        rows.extend(drawn.map(|drawn| {
            labelled("Shown", false, look)
                .items_center()
                .child(mono(drawn))
                .into_any_element()
        }));
        rows.push(
            div()
                .pt(px(8.0))
                .pb(px(12.0))
                .text_size(px(12.0))
                .text_color(look.text_2)
                .child("Select a layer or click the canvas")
                .into_any_element(),
        );
        let mut parts = vec![
            div()
                .flex_none()
                .px(px(12.0))
                .children(rows)
                .into_any_element(),
        ];
        parts.push(self.render_notes(&screen, None, look, cx));
        parts.extend(self.render_tag(&screen, None, look));
        parts
    }

    /// Device, mode and notes, which only the screen itself has.
    fn render_base_properties(
        &self,
        screen: &str,
        file: &Value,
        modes: &[String],
        look: Look,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let Some(editor) = self.editor() else {
            return Vec::new();
        };
        let own = |key: &str| text_at(file, key).unwrap_or_default().to_owned();
        let usual = editor.store.manifest().default_device.clone();
        let mut devices = vec![(String::new(), format!("Project default ({usual})"))];
        let known: Vec<(DeviceProfile, bool)> = editor.known_devices();
        for (device, is_own) in &known {
            let custom = if *is_own { " \u{b7} custom" } else { "" };
            let label = format!("{} \u{b7} {}{custom}", device.id, size_of(device));
            devices.push((device.id.clone(), label));
        }
        let mut named = vec![(String::new(), "Not set".to_owned())];
        named.extend(modes.iter().map(|mode| (mode.clone(), mode.clone())));
        let device = own("device");
        let shown_on = if device.is_empty() { &usual } else { &device };
        let facts = known.iter().find(|(known, _)| known.id == *shown_on);
        let facts = facts.map(|(device, _)| facts_of(device));
        let set = |field: &'static str| {
            let screen = screen.to_owned();
            move |shell: &mut Shell,
                  picked: &str,
                  window: &mut gpui::Window,
                  cx: &mut Context<Shell>| {
                let value = if picked.is_empty() {
                    Value::Null
                } else {
                    json!(picked)
                };
                shell.write_at(&format!("screen-{field}"), window, cx, |_| {
                    Ok(plan_set(&screen, field, value.clone()))
                });
            }
        };
        let mut rows: Vec<AnyElement> = Vec::new();
        rows.push(
            self.screen_choice("Device", devices, &device, look, cx, set("device"))
                .into_any_element(),
        );
        rows.extend(self.refused("screen-device", look));
        rows.extend(facts.map(|facts| {
            div()
                .pl(px(super::properties::LABEL + 8.0))
                .pb(px(4.0))
                .text_size(px(12.0))
                .text_color(look.text_2)
                .child(facts)
                .into_any_element()
        }));
        rows.push(
            self.screen_choice("Mode", named, &own("mode"), look, cx, set("mode"))
                .into_any_element(),
        );
        rows.extend(self.refused("screen-mode", look));
        let (shell, at) = (cx.weak_entity(), screen.to_owned());
        rows.push(
            labelled("Notes", false, look)
                .child(
                    TextField::new(
                        SharedString::from(format!("screen-notes-{screen}")),
                        "Notes",
                        own("notes"),
                        move |text, _, cx| {
                            let value = if text.is_empty() {
                                Value::Null
                            } else {
                                json!(text)
                            };
                            let done = shell.update(cx, |shell, cx| {
                                shell.change(cx, |editor| {
                                    editor.perform(|_| Ok(plan_set(&at, "notes", value.clone())))
                                })
                            });
                            match done.ok().flatten() {
                                Some(Err(failure)) => Err(failure.text()),
                                _ => Ok(()),
                            }
                        },
                    )
                    .lines(true)
                    .placeholder("What this screen is for"),
                )
                .into_any_element(),
        );
        rows
    }
}
