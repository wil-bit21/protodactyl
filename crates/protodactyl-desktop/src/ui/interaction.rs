use super::field::Field as TextField;
use super::menu::{Menu, choices};
use super::properties::{LABEL, Panel, labelled, section_box};
use super::shell::{Shell, on};
use super::theme::{Look, ROW};
use super::widgets::{Button, hairline};
use crate::logic::flows::{
    ACTIONS, CUSTOM, DIRECTIONS, EASINGS, LinkForm, POSITIONS, TRANSITIONS, TRIGGERS, directed,
    links_from, moves, plan_link, plan_unlink, summary,
};
use crate::logic::value::text_at;
use gpui::prelude::*;
use gpui::{AnyElement, Context, SharedString, div, px};

/// Where a refused link says why.
const LINK: &str = "interaction";

impl Shell {
    /// What touching the layer does.
    pub(super) fn render_interaction(&self, panel: &Panel, cx: &mut Context<Self>) -> AnyElement {
        let look = panel.look;
        let from = format!("{}/{}", panel.target.screen, panel.target.node);
        let links = self
            .editor()
            .map(|editor| links_from(&editor.store, &from))
            .unwrap_or_default();
        let open = !self.collapsed_sections.contains("Interaction");
        let editing = self
            .link
            .as_ref()
            .filter(|(at, _)| *at == from)
            .map(|(_, form)| form.clone());
        let used: Vec<String> = links
            .iter()
            .filter_map(|link| text_at(link, "on").map(str::to_owned))
            .collect();
        let free = TRIGGERS
            .iter()
            .find(|(on, _)| !used.iter().any(|used| used == on));
        let rows = links.iter().enumerate().map(|(index, link)| {
            let form = LinkForm::of(Some(link), text_at(link, "on").unwrap_or("tap"));
            let on_trigger = form.on.clone();
            let (at, source) = (from.clone(), from.clone());
            div()
                .flex()
                .items_center()
                .gap(px(2.0))
                .min_h(ROW)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(12.0))
                        .child(summary(link)),
                )
                .child(
                    Button::icon(("edit-link", index), "pencil", "Edit link")
                        .small()
                        .on_click(on(cx, move |shell, _, _| {
                            shell.link = Some((at.clone(), form.clone()));
                        })),
                )
                .child(
                    Button::icon(("remove-link", index), "trash", "Remove link")
                        .small()
                        .on_click(on(cx, move |shell, window, cx| {
                            shell.link = None;
                            let done = shell.edit(window, cx, |editor| {
                                editor.perform(|view| plan_unlink(view, &source, &on_trigger))
                            });
                            shell.keep_refusal(LINK, done);
                        })),
                )
        });
        let rows: Vec<AnyElement> = rows.map(IntoElement::into_any_element).collect();
        let add = free.filter(|_| editing.is_none()).map(|(on_trigger, _)| {
            let at = from.clone();
            Button::new("add-link", "Add link")
                .small()
                .outline()
                .on_click(on(cx, move |shell, _, _| {
                    shell.link = Some((at.clone(), LinkForm::of(None, on_trigger)));
                }))
        });
        div()
            .flex_none()
            .child(hairline(look))
            .child(section_box("Interaction", open, look).on_click(cx.listener(
                |shell, _, _, cx| {
                    if !shell.collapsed_sections.remove("Interaction") {
                        shell.collapsed_sections.insert("Interaction");
                    }
                    cx.notify();
                },
            )))
            .when(open, |this| {
                this.child(
                    div()
                        .px(px(12.0))
                        .pb(px(24.0))
                        .children(self.refused(LINK, look))
                        .children(rows)
                        .children(editing.map(|form| self.render_link_form(&from, form, look, cx)))
                        .children(add.map(|add| div().flex().pt(px(4.0)).child(add))),
                )
            })
            .into_any_element()
    }

    fn render_link_form(
        &self,
        from: &str,
        form: LinkForm,
        look: Look,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let links = self
            .editor()
            .map(|editor| links_from(&editor.store, from))
            .unwrap_or_default();
        let choice = |label: &'static str,
                      first: Option<&'static str>,
                      list: Vec<(String, String)>,
                      value: String,
                      put: fn(&mut LinkForm, String)| {
            let mut all: Vec<(String, String)> = first
                .map(|first| (String::new(), first.to_owned()))
                .into_iter()
                .collect();
            all.extend(list);
            let text = all
                .iter()
                .find(|(id, _)| *id == value)
                .map_or(value.clone(), |(_, label)| label.clone());
            let shell = cx.weak_entity();
            let links = links.clone();
            let items = choices(&all, &value, move |picked, _, cx| {
                let _ = shell.update(cx, |shell, cx| {
                    if let Some((_, form)) = &mut shell.link {
                        if label == "When" {
                            form.switch(&links, picked);
                        } else {
                            put(form, picked.to_owned());
                        }
                    }
                    cx.notify();
                });
            });
            labelled(label, false, look).child(
                Menu::picker(
                    SharedString::from(format!("link-{label}")),
                    label,
                    text,
                    items,
                )
                .boxed()
                .faint(value.is_empty()),
            )
        };
        let text = |label: &'static str,
                    value: String,
                    hint: &'static str,
                    put: fn(&mut LinkForm, String)| {
            let shell = cx.weak_entity();
            labelled(label, false, look).child(
                TextField::new(
                    SharedString::from(format!("link-{label}")),
                    label,
                    value,
                    move |text, _, cx| {
                        let _ = shell.update(cx, |shell, cx| {
                            if let Some((_, form)) = &mut shell.link {
                                put(form, text.to_owned());
                            }
                            cx.notify();
                        });
                        Ok(())
                    },
                )
                .placeholder(hint),
            )
        };
        let owned = |list: &[(&str, &str)]| -> Vec<(String, String)> {
            list.iter()
                .map(|(id, label)| (id.to_string(), label.to_string()))
                .collect()
        };
        let plain = |list: Vec<String>| -> Vec<(String, String)> {
            list.into_iter().map(|id| (id.clone(), id)).collect()
        };
        let store = self.editor().map(|editor| &editor.store);
        // A screen can be opened in one of its states.
        let mut screens: Vec<String> = Vec::new();
        for screen in store.map(|store| store.screens()).unwrap_or_default() {
            let states = store.map(|store| store.states(&screen)).unwrap_or_default();
            screens.push(screen.clone());
            screens.extend(states.iter().map(|state| format!("{screen}@{state}")));
        }
        let own_screen = from.split('/').next().unwrap_or_default();
        let states = store
            .map(|store| store.states(own_screen))
            .unwrap_or_default();
        let mut easings = owned(EASINGS);
        if form.easing == CUSTOM {
            easings.push((CUSTOM.into(), "Custom".into()));
        }
        let animated =
            moves(&form.action) && !form.transition.is_empty() && form.transition != "instant";
        let mut rows = vec![choice(
            "When",
            None,
            owned(TRIGGERS),
            form.on.clone(),
            |_, _| {},
        )];
        if form.on == "after-delay" {
            rows.push(text(
                "Delay",
                form.delay.clone(),
                "1000 ms",
                |form, value| form.delay = value,
            ));
        }
        rows.push(choice(
            "Do",
            None,
            owned(ACTIONS),
            form.action.clone(),
            |form, value| form.action = value,
        ));
        match form.action.as_str() {
            "navigate" | "overlay" => {
                rows.push(choice(
                    "Screen",
                    Some("Choose a screen"),
                    plain(screens),
                    form.to.clone(),
                    |form, value| form.to = value,
                ));
                if form.action == "overlay" {
                    rows.push(choice(
                        "Place",
                        Some("Center"),
                        owned(POSITIONS),
                        form.position.clone(),
                        |form, value| form.position = value,
                    ));
                }
            }
            "open-url" => rows.push(text(
                "Address",
                form.url.clone(),
                "https://",
                |form, value| form.url = value,
            )),
            "set-state" => rows.push(choice(
                "State",
                Some("Choose a state"),
                plain(states),
                form.state.clone(),
                |form, value| form.state = value,
            )),
            _ => {}
        }
        if moves(&form.action) {
            rows.push(choice(
                "Transition",
                Some("Platform default"),
                owned(TRANSITIONS),
                form.transition.clone(),
                |form, value| form.transition = value,
            ));
        }
        if animated {
            rows.push(text(
                "Time",
                form.duration.clone(),
                "250 ms",
                |form, value| form.duration = value,
            ));
            rows.push(choice(
                "Curve",
                Some("Default curve"),
                easings,
                form.easing.clone(),
                |form, value| form.easing = value,
            ));
            if directed(&form.transition) {
                rows.push(choice(
                    "Direction",
                    Some("Default"),
                    owned(DIRECTIONS),
                    form.direction.clone(),
                    |form, value| form.direction = value,
                ));
            }
        }
        let at = from.to_owned();
        div()
            .mt(px(4.0))
            .children(rows)
            .child(
                div()
                    .flex()
                    .gap(px(6.0))
                    .pt(px(6.0))
                    .pl(px(LABEL + 8.0))
                    .child(
                        Button::new("save-link", "Save")
                            .small()
                            .primary()
                            .on_click(on(cx, move |_, window, cx| {
                                super::field::settle(window, cx);
                                let at = at.clone();
                                let shell_later = cx.weak_entity();
                                // The field above may still be handing over its text.
                                window.defer(cx, move |_, cx| {
                                    let _ = shell_later.update(cx, |shell, cx| {
                                        let Some((_, form)) = shell.link.clone() else {
                                            return;
                                        };
                                        let done = shell.change(cx, |editor| {
                                            editor.perform(|view| plan_link(view, &at, &form))
                                        });
                                        match done {
                                            Some(Err(failure)) => {
                                                shell.refusal = Some((LINK.into(), failure.text()));
                                            }
                                            Some(Ok(())) => {
                                                shell.link = None;
                                                shell.refusal = None;
                                            }
                                            None => {}
                                        }
                                    });
                                });
                            })),
                    )
                    .child(
                        Button::new("cancel-link", "Cancel")
                            .small()
                            .on_click(on(cx, |shell, _, _| shell.link = None)),
                    ),
            )
            .into_any_element()
    }
}
