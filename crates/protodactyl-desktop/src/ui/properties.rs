use super::field::Field as TextField;
use super::icons::icon;
use super::menu::{Menu, choices};
use super::picker::{Kind, Request};
use super::shell::{Shell, on};
use super::theme::{Look, RADIUS, ROW, look};
use super::widgets::{Button, hairline, mono, quiet};
use crate::editor::Editor;
use crate::logic::details::details;
use crate::logic::pickers::described;
use crate::logic::plans::plan_swap;
use crate::logic::properties::{
    Apart, Control, EDGES, Field, Section, Shown, detached, edges_of, sections, toggled_edge,
    wrong_token,
};
use crate::logic::states::overridden;
use crate::logic::target::{
    EditTarget, FieldChange, Outcome, View, component_path, plan_changes, plan_of, plan_try,
    screen_path, unset,
};
use crate::logic::tokens::{alias_of, resolve};
use crate::logic::value::{shown, text_at, type_of};
use gpui::prelude::*;
use gpui::{AnyElement, Context, FontWeight, Hsla, Role, SharedString, Window, div, px};
use serde_json::{Value, json};

pub(super) const LABEL: f32 = 84.0;

/// A color of the design as a color of the window.
pub fn design_color(text: &str) -> Option<Hsla> {
    let digits = text.strip_prefix('#')?;
    let value = u32::from_str_radix(digits, 16).ok()?;
    let value = match digits.len() {
        3 => {
            let [r, g, b] = [8, 4, 0].map(|at| ((value >> at) & 0xf) * 0x11);
            (r << 24) | (g << 16) | (b << 8) | 0xff
        }
        6 => (value << 8) | 0xff,
        8 => value,
        _ => return None,
    };
    Some(gpui::rgba(value).into())
}

pub fn swatch(color: Hsla, look: Look) -> gpui::Div {
    div()
        .flex_none()
        .size(px(14.0))
        .rounded(px(3.0))
        .border_1()
        .border_color(look.border_strong)
        .bg(color)
}

pub(super) fn labelled(label: impl Into<SharedString>, marked: bool, look: Look) -> gpui::Div {
    div()
        .relative()
        .flex()
        .items_start()
        .gap(px(8.0))
        .py(px(2.0))
        .child(
            div()
                .flex_none()
                .w(px(LABEL))
                .min_h(ROW)
                .flex()
                .items_center()
                .gap(px(4.0))
                .text_size(px(12.0))
                .text_color(look.text_2)
                .child(div().min_w_0().line_height(px(15.0)).child(label.into()))
                .when(marked, |this| {
                    this.child(div().flex_none().size(px(5.0)).rounded_full().bg(look.text))
                }),
        )
}

pub(super) fn section_box(title: &str, open: bool, look: Look) -> gpui::Stateful<gpui::Div> {
    div()
        .id(SharedString::from(format!("section-{title}")))
        .role(Role::Button)
        .aria_label(title.to_owned())
        .aria_expanded(open)
        .tab_index(0)
        .flex()
        .items_center()
        .justify_between()
        .h(px(34.0))
        .pl(px(12.0))
        .pr(px(10.0))
        .cursor_pointer()
        .text_size(px(12.0))
        .font_weight(FontWeight::SEMIBOLD)
        .focus_visible(|style| style.bg(look.hover))
        .child(title.to_owned())
        .child(icon(
            if open {
                "chevron-down"
            } else {
                "chevron-right"
            },
            14.0,
            look.text_2,
        ))
}

/// The layer the panel is about.
pub(super) struct Panel {
    pub target: EditTarget,
    /// Tells this layer from every other, so that each has its own fields.
    pub key: String,
    /// The bundled photo the layer shows.
    pub photo: Option<String>,
    pub look: Look,
}

impl Panel {
    fn field_id(&self, field: &Field) -> String {
        format!("{}-{}-{}", self.key, field.path, field.label)
    }
}

/// Where a refused swap says why.
const SWAP: &str = "swap";

impl Shell {
    pub fn render_properties(
        &mut self,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let look = look(cx);
        let content = match self.editor().map(|editor| editor.selected()) {
            Some(Some(target)) => self.render_layer_properties(target, look, cx),
            Some(None) => self.render_screen_properties(look, cx),
            None => Vec::new(),
        };
        div()
            .id("properties")
            .role(Role::Group)
            .aria_label("Properties")
            .size_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .children(content)
    }

    fn render_layer_properties(
        &self,
        target: EditTarget,
        look: Look,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let Some(editor) = self.editor() else {
            return Vec::new();
        };
        let id = target.node.clone();
        let boxed = editor.selected_box_id().and_then(|id| {
            let root = editor.root()?;
            root.root.find(&id).cloned()
        });
        let Some(raw) = editor.store.node(&target) else {
            let component = editor.component_of(&id);
            return self.render_inside(&id, component, look, cx);
        };
        let Some(node) = boxed.or_else(|| editor.layers()?.find(&id).cloned()) else {
            return vec![quiet("This layer is not shown on this device.", look).into_any_element()];
        };
        let kind = type_of(&raw).to_owned();
        let component = text_at(&raw, "component").map(str::to_owned);
        let file = component
            .as_deref()
            .and_then(|id| editor.store.file(&component_path(id)))
            .cloned();
        let is_root = match &target.component {
            Some(_) => editor
                .store
                .tree(&target)
                .is_some_and(|tree| text_at(&tree, "id") == Some(&id)),
            None => editor
                .tree()
                .is_some_and(|tree| text_at(&tree, "id") == Some(&id)),
        };
        let panel = Panel {
            key: format!(
                "{}#{}@{}",
                target.path(),
                target.node,
                target.state.as_deref().unwrap_or_default()
            ),
            target: target.clone(),
            photo: node.photo.as_ref().map(|photo| photo.id.clone()),
            look,
        };
        let kind = match &component {
            Some(component) => format!("{kind} \u{b7} {component}"),
            None => kind,
        };
        let title = text_at(&raw, "name").map(str::to_owned);
        let mut parts = Vec::new();
        if let Some(component) = &target.component {
            parts.push(self.render_component_head(component, is_root, look, cx));
        }
        parts.push(self.render_head(&id, title, &kind, &node, look, cx));
        if let Some(state) = &target.state {
            parts.push(
                quiet(
                    format!("Changes here apply to @{state} only. A dot marks what it changes."),
                    look,
                )
                .pb(px(8.0))
                .into_any_element(),
            );
        }
        if let Some(current) = component {
            parts.push(self.render_swap(&panel, &current, cx));
        }
        let insets = editor
            .root()
            .map(|layout| layout.insets.clone())
            .unwrap_or_default();
        let photo_problem = editor.photo_problem(&target, &raw);
        let shown = Shown {
            raw: &raw,
            node: &node,
            component: file.as_ref(),
            is_root,
            in_state: target.state.is_some(),
            in_component: target.component.is_some(),
            tolerances: editor
                .store
                .file("protodactyl.json")
                .and_then(|manifest| manifest.get("tolerances")),
            apart: self.apart.get(&panel.key).copied().unwrap_or_default(),
            insets: &insets,
            photo_problem: photo_problem.as_deref(),
        };
        for Section { title, fields } in sections(&shown) {
            let open = !self.collapsed_sections.contains(title);
            let rows = if open {
                self.render_fields(&panel, &raw, fields, cx)
            } else {
                Vec::new()
            };
            parts.push(
                div()
                    .flex_none()
                    .child(hairline(look))
                    .child(section_box(title, open, look).on_click(cx.listener(
                        move |shell, _, _, cx| {
                            if !shell.collapsed_sections.remove(title) {
                                shell.collapsed_sections.insert(title);
                            }
                            cx.notify();
                        },
                    )))
                    .when(open, |this| {
                        this.child(div().px(px(12.0)).pb(px(12.0)).children(rows))
                    })
                    .into_any_element(),
            );
        }
        match &target.component {
            None => parts.push(self.render_interaction(&panel, cx)),
            Some(component) => parts.extend(self.render_schema(component, look, cx)),
        }
        if target.component.is_none() {
            parts.push(
                self.render_details(details(&node, &insets, type_of(&raw) == "instance"), look),
            );
            parts.push(self.render_notes(&target.screen, Some(&id), look, cx));
            parts.extend(self.render_tag(&target.screen, Some(&id), look));
        }
        parts
    }

    fn render_swap(&self, panel: &Panel, current: &str, cx: &mut Context<Self>) -> AnyElement {
        let ids: Vec<(String, String)> = self
            .editor()
            .map(|editor| editor.store.components())
            .unwrap_or_default()
            .into_iter()
            .filter(|id| panel.target.component.as_ref() != Some(id))
            .map(|id| (id.clone(), id))
            .collect();
        let shell = cx.weak_entity();
        let target = panel.target.clone();
        let items = choices(&ids, current, move |id, window, cx| {
            let _ = shell.update(cx, |shell, cx| {
                shell.write_at(SWAP, window, cx, |view| plan_swap(view, &target, id));
            });
        });
        let open = current.to_owned();
        let refused = self.refused(SWAP, panel.look);
        let row = labelled("Component", false, panel.look)
            .child(Menu::picker("swap", "Component", current.to_owned(), items).boxed())
            .child(
                Button::icon("edit-component", "pencil", "Open component").on_click(on(
                    cx,
                    move |shell, window, cx| {
                        shell.edit(window, cx, |editor| editor.focus_component(&open, None, 0));
                    },
                )),
            );
        div()
            .px(px(12.0))
            .pb(px(10.0))
            .child(row)
            .children(refused)
            .into_any_element()
    }

    fn render_fields(
        &self,
        panel: &Panel,
        raw: &Value,
        fields: Vec<Field>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut rows = Vec::new();
        let mut small = Vec::new();
        for field in fields {
            if field.short.is_some() {
                small.push(field);
                continue;
            }
            self.flush_small(panel, raw, &mut small, &mut rows, cx);
            rows.push(self.render_field(panel, raw, field, cx));
        }
        self.flush_small(panel, raw, &mut small, &mut rows, cx);
        rows
    }

    /// Small fields stand two in a row, in line with the other values.
    fn flush_small(
        &self,
        panel: &Panel,
        raw: &Value,
        small: &mut Vec<Field>,
        rows: &mut Vec<AnyElement>,
        cx: &mut Context<Self>,
    ) {
        let fields = std::mem::take(small);
        for pair in fields.chunks(2) {
            let cells: Vec<AnyElement> = pair
                .iter()
                .map(|field| self.render_small(panel, raw, field.clone(), cx))
                .collect();
            let refused = pair
                .iter()
                .find_map(|field| self.refused(&panel.field_id(field), panel.look));
            rows.push(
                div()
                    .flex()
                    .gap(px(6.0))
                    .py(px(2.0))
                    .pl(px(LABEL + 8.0))
                    .children(cells)
                    .into_any_element(),
            );
            rows.extend(refused);
        }
    }

    fn override_of(&self, panel: &Panel, field: &Field) -> Option<(bool, bool)> {
        let state = panel.target.state.as_ref()?;
        let file = self
            .editor()?
            .store
            .file(&screen_path(&panel.target.screen))?;
        let found = overridden(file, state, &panel.target.node, &field.path);
        Some((found.shown, found.resettable))
    }

    /// How a state changes the field, and what would take that back.
    fn reset_of(&self, panel: &Panel, field: &Field) -> (bool, Option<Vec<FieldChange>>) {
        match self.override_of(panel, field) {
            None => (false, field.clear.clone()),
            Some((marked, false)) => (marked, None),
            Some((marked, true)) => {
                let whole = field.path.strip_suffix(".kind").unwrap_or(&field.path);
                let clear = field.clear.clone().unwrap_or_else(|| vec![unset(whole)]);
                (marked, Some(clear))
            }
        }
    }

    fn reset_button(
        &self,
        panel: &Panel,
        field: &Field,
        cx: &mut Context<Self>,
    ) -> (bool, Option<Button>) {
        let (marked, clear) = self.reset_of(panel, field);
        let button = clear.map(|changes| {
            let target = panel.target.clone();
            let (at, named) = (panel.field_id(field), field.named.clone());
            Button::icon(
                SharedString::from(format!("{at}-reset")),
                "rotate-ccw",
                format!("Reset {}", field.label.to_lowercase()),
            )
            .small()
            .shy()
            .on_click(on(cx, move |shell, window, cx| {
                shell.write_at(&at, window, cx, |view| {
                    plan_changes(view, &target, changes.clone(), named.as_deref())
                });
            }))
        });
        (marked, button)
    }

    /// One of four small fields, with its own token and reset buttons.
    fn render_small(
        &self,
        panel: &Panel,
        raw: &Value,
        field: Field,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (_, reset) = self.reset_button(panel, &field, cx);
        let token = self.render_token_button(panel, &field, cx);
        div()
            .group("field")
            .relative()
            .flex()
            .flex_1()
            .min_w_0()
            .child(self.render_value(panel, raw, field, cx))
            .child(
                div()
                    .absolute()
                    .right(px(2.0))
                    .top(px(2.0))
                    .flex()
                    .children(token)
                    .children(reset),
            )
            .into_any_element()
    }

    fn render_field(
        &self,
        panel: &Panel,
        raw: &Value,
        field: Field,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = panel.look;
        let at = panel.field_id(&field);
        let refused = self.refused(&at, look);
        let stands_alone = match &field.control {
            Control::Note => Some(
                div()
                    .py(px(4.0))
                    .text_size(px(12.0))
                    .text_color(look.text_2)
                    .when(field.literal, |this| {
                        this.font_family(super::theme::MONO_FONT)
                    })
                    .child(field.label.clone()),
            ),
            Control::Heading => Some(
                div()
                    .pt(px(10.0))
                    .pb(px(4.0))
                    .text_size(px(12.0))
                    .text_color(look.text_2)
                    .child(field.label.clone()),
            ),
            Control::Button => Some(
                div().flex().py(px(2.0)).pl(px(LABEL + 8.0)).child(
                    Button::new(SharedString::from(at.clone()), field.label.clone())
                        .small()
                        .outline()
                        .on_click(self.writing(panel, &field, Value::Null, cx)),
                ),
            ),
            Control::Reset => {
                let (_, clear) = self.reset_of(panel, &field);
                let clear = clear.filter(|_| panel.target.state.is_some());
                let field = Field {
                    control: Control::Button,
                    write: std::rc::Rc::new(move |_, _| Ok(clear.clone().unwrap_or_default())),
                    ..field.clone()
                };
                let (_, resettable) = self.override_of(panel, &field).unwrap_or_default();
                if !resettable {
                    return div().into_any_element();
                }
                return self.render_field(panel, raw, field, cx);
            }
            Control::AddPlatformValue => {
                return self.render_platform_form(panel, look, cx);
            }
            _ => None,
        };
        if let Some(row) = stands_alone {
            return div().child(row).children(refused).into_any_element();
        }
        let (marked, reset) = self.reset_button(panel, &field, cx);
        // The button says it already.
        let label = match field.control {
            Control::Photo => String::new(),
            _ => field.label.clone(),
        };
        let row = labelled(label, marked, look)
            .group("field")
            .child(self.render_value(panel, raw, field, cx))
            .when_some(reset, |this, reset| {
                this.child(
                    div()
                        .absolute()
                        .left(px(LABEL - 18.0))
                        .top(px(4.0))
                        .child(reset),
                )
            });
        div().child(row).children(refused).into_any_element()
    }

    /// Why the last change of this field was not written.
    pub(super) fn refused(&self, at: &str, look: Look) -> Option<AnyElement> {
        let (_, reason) = self.refusal.as_ref().filter(|(known, _)| known == at)?;
        Some(
            div()
                .id("refused")
                .role(Role::Alert)
                .aria_label(reason.clone())
                .pl(px(LABEL + 8.0))
                .py(px(2.0))
                .text_size(px(12.0))
                .text_color(look.error)
                .child(reason.clone())
                .into_any_element(),
        )
    }

    pub(super) fn keep_refusal(
        &mut self,
        at: &str,
        done: Option<Result<(), crate::project::store::Failure>>,
    ) {
        self.refusal = match done {
            Some(Err(failure)) => {
                let field = at.rsplit_once('-').map_or(at, |(at, _)| at);
                let field = field.rsplit_once('-').map_or(field, |(_, field)| field);
                Some((at.to_owned(), failure.at_field(field)))
            }
            _ => None,
        };
    }

    /// Writes one change; when it is refused, the reason stands under `at`.
    pub(super) fn write_at(
        &mut self,
        at: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
        plan: impl Fn(&dyn View) -> Outcome,
    ) -> bool {
        let done = self.edit(window, cx, |editor| editor.perform(&plan));
        let written = matches!(done, Some(Ok(())));
        self.keep_refusal(at, done);
        written
    }

    /// A click that writes `value` through the field.
    fn writing(
        &self,
        panel: &Panel,
        field: &Field,
        value: Value,
        cx: &Context<Self>,
    ) -> impl Fn(&mut Window, &mut gpui::App) + 'static {
        let (target, field, at) = (panel.target.clone(), field.clone(), panel.field_id(field));
        on(cx, move |shell, window, cx| {
            let named = field.named.as_deref();
            shell.write_at(&at, window, cx, |view| {
                plan_try(view, &target, named, |raw| {
                    (field.write)(raw, value.clone())
                })
            });
        })
    }

    fn render_value(
        &self,
        panel: &Panel,
        raw: &Value,
        field: Field,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = panel.look;
        let at = panel.field_id(&field);
        let id = SharedString::from(at.clone());
        if field.is_bound() {
            return self.render_bound(panel, &field, cx);
        }
        match &field.control {
            Control::Choice(options) => {
                let value = field.value.as_ref().map(shown).unwrap_or_default();
                let known = options.iter().find(|(id, _)| *id == value);
                let text = known.map_or(value.clone(), |(_, label)| label.clone());
                let (target, write) = (panel.target.clone(), field.write.clone());
                let (shell, key) = (cx.weak_entity(), panel.key.clone());
                let becomes_file = field.path == "src.kind" || field.path == "fill.src.kind";
                let items = choices(options, &value, move |picked, window, cx| {
                    let _ = shell.update(cx, |shell, cx| {
                        if becomes_file {
                            shell.apart.entry(key.clone()).or_default().asset = picked == "asset";
                        }
                        shell.write_at(&at, window, cx, |view| {
                            plan_try(view, &target, None, |raw| write(raw, json!(picked)))
                        });
                    });
                });
                Menu::picker(id, field.label, text, items)
                    .boxed()
                    .faint(value.is_empty())
                    .into_any_element()
            }
            Control::Check => {
                let fallback = field.fallback == "true";
                let checked = field
                    .value
                    .as_ref()
                    .map_or(fallback, |value| value == &Value::Bool(true));
                let write = self.writing(panel, &field, json!(!checked), cx);
                div()
                    .flex()
                    .flex_1()
                    .items_center()
                    .h(ROW)
                    .child(
                        switch(id, field.label, checked, look)
                            .on_click(move |_, window, cx| write(window, cx)),
                    )
                    .into_any_element()
            }
            Control::Edges => {
                let chosen = edges_of(raw);
                div()
                    .flex()
                    .flex_1()
                    .gap(px(4.0))
                    .children(EDGES.into_iter().map(|(edge, label)| {
                        let (target, at) = (panel.target.clone(), at.clone());
                        Button::new(SharedString::from(format!("{id}-{edge}")), &label[..1])
                            .hint(format!("Keep clear of the {} edge", label.to_lowercase()))
                            .small()
                            .active(chosen.iter().any(|known| known == edge))
                            .on_click(on(cx, move |shell, window, cx| {
                                shell.write_at(&at, window, cx, |view| {
                                    plan_of(view, &target, None, |raw| toggled_edge(raw, edge))
                                });
                            }))
                    }))
                    .into_any_element()
            }
            Control::Token if field.path == "effects.token" => div()
                .flex()
                .flex_1()
                .child(
                    Button::new(id, field.fallback.clone())
                        .small()
                        .outline()
                        .on_click(self.picking(Kind::Token(field.tokens), panel, &field, cx)),
                )
                .into_any_element(),
            Control::Token => div()
                .flex()
                .flex_1()
                .items_center()
                .justify_between()
                .h(ROW)
                .text_size(px(12.0))
                .text_color(look.text_2)
                .child(field.fallback.clone())
                .children(self.render_token_button(panel, &field, cx))
                .into_any_element(),
            Control::Split(apart) => {
                let (apart, key) = (*apart, panel.key.clone());
                let padding = field.path == "layout.padding";
                let (text, active) = match (padding, apart) {
                    (true, true) => ("Link sides", false),
                    (true, false) => ("Linked", true),
                    (false, apart) => ("Per corner", apart),
                };
                div()
                    .flex()
                    .flex_1()
                    .child(
                        Button::new(id, text)
                            .small()
                            .outline()
                            .active(active)
                            .on_click(on(cx, move |shell, window, cx| {
                                super::field::settle(window, cx);
                                let known: &mut Apart = shell.apart.entry(key.clone()).or_default();
                                if padding {
                                    known.padding = Some(!apart);
                                } else {
                                    known.radius = Some(!apart);
                                }
                            })),
                    )
                    .into_any_element()
            }
            Control::Photo => div()
                .flex()
                .flex_1()
                .child(
                    Button::new(id, field.label.clone())
                        .small()
                        .outline()
                        .on_click(self.picking(Kind::Photo, panel, &field, cx)),
                )
                .into_any_element(),
            _ => self.render_typed(id, panel, field, cx),
        }
    }

    /// Fields that are typed: numbers, text, colors, icons and picture sources.
    fn render_typed(
        &self,
        id: SharedString,
        panel: &Panel,
        field: Field,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = panel.look;
        let value = field.value.as_ref().map(shown).unwrap_or_default();
        let shell = cx.weak_entity();
        let (target, typed) = (panel.target.clone(), field.clone());
        let input = TextField::new(
            id,
            field.label.clone(),
            value.clone(),
            move |text, _, cx| {
                let changes = if text.trim().is_empty()
                    && typed.clear.is_some()
                    && typed.parse(text).is_err()
                {
                    None
                } else {
                    Some(typed.parse(text)?)
                };
                shell
                    .update(cx, |shell, cx| {
                        shell.refusal = None;
                        shell.change(cx, |editor| match changes {
                            Some(value) => editor.write_field(&target, &typed, value),
                            None => editor.clear_field(&target, &typed),
                        })
                    })
                    .ok()
                    .flatten()
                    .unwrap_or(Ok(()))
            },
        )
        .placeholder(field.fallback.clone())
        .mono(field.literal);
        let (shell, target, tried) = (cx.weak_entity(), panel.target.clone(), field.clone());
        let input = input.trying(move |text, _, cx| {
            let value = text.and_then(|text| tried.parse(text).ok());
            let _ = shell.update(cx, |shell, cx| {
                shell.change(cx, |editor| editor.try_field(&target, &tried, value));
            });
        });
        let input = match &field.control {
            Control::Number(numbers) => {
                let (numbers, fallback) = (numbers.clone(), field.fallback.clone());
                input.step(move |text, up, big| numbers.stepped(text, &fallback, up, big))
            }
            Control::Text { lines, .. } => input.lines(*lines),
            _ => input.mono(true),
        };
        let input = match field.short {
            Some(short) => input.prefix(short),
            None => input,
        };
        let lead: Option<AnyElement> = match &field.control {
            Control::Color => design_color(&value).map(|color| {
                div()
                    .h(ROW)
                    .flex()
                    .items_center()
                    .child(swatch(color, look))
                    .into_any_element()
            }),
            Control::Icon => protodactyl_icons::resolve(&value).map(|entry| {
                div()
                    .h(ROW)
                    .flex()
                    .items_center()
                    .child(
                        gpui::svg()
                            .data(entry.svg().as_bytes())
                            .size(px(16.0))
                            .text_color(look.text),
                    )
                    .into_any_element()
            }),
            _ => None,
        };
        let browse = (field.control == Control::Icon).then(|| {
            Button::icon(
                SharedString::from(format!("{}-browse", panel.field_id(&field))),
                "search",
                "Choose an icon",
            )
            .on_click(self.picking(Kind::Icon, panel, &field, cx))
        });
        let token = field
            .short
            .is_none()
            .then(|| self.render_token_button(panel, &field, cx))
            .flatten();
        div()
            .flex()
            .flex_1()
            .min_w_0()
            .gap(px(6.0))
            .children(lead)
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .child(input)
                    .children(token.map(|token| div().absolute().top_0().right_0().child(token))),
            )
            .children(browse)
            .into_any_element()
    }

    /// Opens a picker for the field and writes what is picked.
    fn picking(
        &self,
        kind: Kind,
        panel: &Panel,
        field: &Field,
        cx: &Context<Self>,
    ) -> impl Fn(&mut Window, &mut gpui::App) + 'static {
        let (target, field, at) = (panel.target.clone(), field.clone(), panel.field_id(field));
        let shown = panel.photo.as_ref().filter(|_| kind == Kind::Photo);
        let current = match shown {
            Some(id) => Some(json!(format!("{}{id}", protodactyl_model::PHOTO_PREFIX))),
            None => field.value.clone(),
        };
        on(cx, move |shell, window, cx| {
            let (target, picked, at) = (target.clone(), field.clone(), at.clone());
            let detach = match kind {
                Kind::Token(_) => shell.token_value(&field),
                _ => None,
            };
            let mut request =
                Request::new(kind, current.clone(), move |shell, value, window, cx| {
                    let (named, write) = (picked.named.as_deref(), &picked.write);
                    shell.write_at(&at, window, cx, |view| {
                        plan_try(view, &target, named, |raw| write(raw, value.clone()))
                    });
                });
            request.detach = detach;
            shell.pick(request, window, cx);
        })
    }

    /// What the token a field is bound to stands for, in words and as a value to write.
    fn token_value(&self, field: &Field) -> Option<(String, Value)> {
        let editor = self.editor()?;
        let reference = field.value.as_ref().filter(|_| field.is_bound())?;
        let path = alias_of(reference.as_str()?)?;
        let mode = editor.shown_mode().unwrap_or_default();
        let kind = field.tokens.first().unwrap_or(&"");
        let value = resolve(&editor.store.tokens, path, &mode).filter(|value| !value.is_null())?;
        let text = described(&value, kind);
        Some((text, detached(kind, value)?))
    }

    /// Opens the tokens that fit a field.
    fn render_token_button(
        &self,
        panel: &Panel,
        field: &Field,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if field.tokens.is_empty() {
            return None;
        }
        let name = format!("Bind {} to a token", field.label.to_lowercase());
        Some(
            Button::icon(
                SharedString::from(format!("{}-token", panel.field_id(field))),
                "swatch-book",
                name,
            )
            .small()
            .shy()
            .on_click(self.picking(Kind::Token(field.tokens), panel, field, cx))
            .into_any_element(),
        )
    }

    /// A value that comes from a token: its name, what it stands for, and a way out.
    fn render_bound(&self, panel: &Panel, field: &Field, cx: &mut Context<Self>) -> AnyElement {
        let look = panel.look;
        let reference = field.value.as_ref().map(shown).unwrap_or_default();
        let path = alias_of(&reference).unwrap_or_default().to_owned();
        let stands_for = self.token_value(field);
        let missing = stands_for.is_none();
        let color = stands_for.as_ref().and_then(|(text, _)| design_color(text));
        if let Some(short) = field.short {
            let last = path.rsplit('.').next().unwrap_or_default().to_owned();
            return div()
                .flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .gap(px(6.0))
                .h(ROW)
                .px(px(8.0))
                .rounded(RADIUS)
                .bg(look.hover)
                .text_size(px(12.0))
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(look.text_2)
                        .child(short),
                )
                .child(div().min_w_0().truncate().child(last))
                .into_any_element();
        }
        let detail = stands_for
            .as_ref()
            .map_or("missing".to_owned(), |(text, _)| text.clone());
        let detach = stands_for.map(|(_, value)| {
            Button::icon(
                SharedString::from(format!("{}-detach-{}", panel.key, field.path)),
                "unlink",
                "Detach from the token",
            )
            .small()
            .shy()
            .on_click(self.writing(panel, field, value, cx))
        });
        let tooltip = format!("{path}: {detail}");
        div()
            .relative()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(px(4.0))
            .h(ROW)
            .child(
                div()
                    .id(SharedString::from(format!(
                        "{}-bound-{}",
                        panel.key, field.path
                    )))
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(px(6.0))
                    .h(ROW)
                    .px(px(7.0))
                    .rounded(RADIUS)
                    .bg(look.hover)
                    .when_some(color, |this, color| this.child(swatch(color, look)))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(px(12.0))
                            .text_color(if missing { look.error } else { look.text })
                            .child(mono(path).truncate()),
                    )
                    .when(color.is_none(), |this| {
                        this.child(
                            mono(detail)
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_right()
                                .text_color(look.text_2),
                        )
                    })
                    .tooltip(move |window, cx| {
                        gpui_component::tooltip::Tooltip::new(tooltip.clone()).build(window, cx)
                    }),
            )
            .child(
                div()
                    .absolute()
                    .right_0()
                    .flex()
                    .items_center()
                    .children(self.render_token_button(panel, field, cx))
                    .children(detach),
            )
            .into_any_element()
    }
}

impl Editor {
    fn write_field(
        &mut self,
        target: &EditTarget,
        field: &Field,
        value: Value,
    ) -> Result<(), String> {
        if let Some(path) = value.as_str().and_then(alias_of)
            && let Some(row) = self.store.tokens.rows.iter().find(|row| row.path == path)
            && let Some(wrong) = wrong_token(field.tokens, path, &row.kind)
        {
            self.store.cancel_preview();
            return Err(wrong);
        }
        self.perform(|view| self::plan_field(view, target, field, &value))
            .map_err(|failure| failure.at_field(&field.path))
    }

    fn clear_field(&mut self, target: &EditTarget, field: &Field) -> Result<(), String> {
        let Some(changes) = field.clear.clone() else {
            return Ok(());
        };
        self.perform(|view| plan_changes(view, target, changes.clone(), None))
            .map_err(|failure| failure.at_field(&field.path))
    }

    /// Shows a value on the canvas without writing it; without one, shows the file again.
    fn try_field(&mut self, target: &EditTarget, field: &Field, value: Option<Value>) {
        match value {
            Some(value) => self.try_out(plan_field(&self.store, target, field, &value)),
            None => self.store.cancel_preview(),
        }
    }

    /// Why the bundled photo of a layer is not shown.
    fn photo_problem(&self, target: &EditTarget, raw: &Value) -> Option<String> {
        let own = ["src", "fill.src"].iter().find_map(|at| text_at(raw, at))?;
        let src = Some(own).filter(|src| src.starts_with(protodactyl_model::PHOTO_PREFIX))?;
        let quoted = format!("\"{src}\"");
        let found = self.problems.iter().flatten().find(|problem| {
            problem.code == protodactyl_model::validate::DiagCode::UnknownPhoto
                && problem.file == target.path()
                && problem.message.contains(&quoted)
        })?;
        Some(match &found.hint {
            Some(hint) => format!("{}. {hint}", found.message),
            None => found.message.clone(),
        })
    }
}

fn plan_field(view: &dyn View, target: &EditTarget, field: &Field, value: &Value) -> Outcome {
    plan_try(view, target, field.named.as_deref(), |raw| {
        (field.write)(raw, value.clone())
    })
}

/// An on or off control.
pub fn switch(id: SharedString, name: String, on: bool, look: Look) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .role(Role::Switch)
        .aria_label(name)
        .aria_toggled(if on {
            gpui::Toggled::True
        } else {
            gpui::Toggled::False
        })
        .tab_index(0)
        .flex()
        .items_center()
        .w(px(28.0))
        .h(px(16.0))
        .p(px(2.0))
        .rounded_full()
        .border_1()
        .border_color(look.app.opacity(0.0))
        .focus_visible(|style| style.border_color(look.ring))
        .cursor_pointer()
        .bg(if on { look.primary } else { look.border_strong })
        .when(on, |this| this.justify_end())
        .child(div().size(px(11.0)).rounded_full().bg(if on {
            look.primary_text
        } else {
            look.raised
        }))
}
