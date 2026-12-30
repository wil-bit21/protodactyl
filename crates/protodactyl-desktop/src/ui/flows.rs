use super::menu::Item;
use super::shell::{Shell, on};
use super::theme::{Look, look};
use super::widgets::{Button, centred_note};
use crate::editor::Tab;
use crate::editor::play::Play;
use crate::logic::flows::{
    BORDER, Card, LABEL_H, board_size, columns, edge_point, label_point, name_of, place_cards,
    screen_part, start_ref, state_part, target_of,
};
use crate::logic::geometry::{LayoutResult, Pt, centre, pt};
use crate::logic::target::LayoutRequest;
use crate::logic::tree::Zone;
use crate::project::store::Canvas;
use crate::ui::preview::Preview;
use gpui::prelude::*;
use gpui::{
    AnyElement, Bounds, Context, KeyDownEvent, MouseButton, MouseDownEvent, PathBuilder, Pixels,
    Point, Role, ScrollHandle, SharedString, Window, canvas, div, fill, img, point, px, size,
};
use gpui_component::tooltip::Tooltip;
use protodactyl_model::{Action, FlowLink};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Pictures drawn before the board is shown; the others follow one frame at a time.
const DRAW_FOR: Duration = Duration::from_millis(24);

#[derive(Default)]
pub struct Board {
    /// Where a dragged layer would land in the layers list.
    pub drop_mark: Option<(String, Zone)>,
    fit: bool,
    scroll: ScrollHandle,
    room: Rc<Cell<Bounds<Pixels>>>,
}

/// A link on the board, from the layer it starts at.
struct Arrow {
    from: Pt,
    /// Nothing when the link leads to no other card.
    to: Option<Pt>,
    label: String,
    at: Pt,
}

fn end_label(link: &FlowLink) -> String {
    match link.action {
        Action::SetState => {
            let state = link.state.as_deref().unwrap_or_default();
            format!("set-state {state}").trim_end().to_owned()
        }
        Action::OpenUrl => "url".into(),
        action => match link.to.as_deref().and_then(state_part) {
            Some(state) => format!("@{state}"),
            None => name_of(action),
        },
    }
}

fn arrows(
    cards: &[Card],
    links: &[FlowLink],
    layouts: &BTreeMap<String, Rc<LayoutResult>>,
) -> Vec<Arrow> {
    let card = |id: &str| cards.iter().find(|card| card.id == id);
    let arrow = |link: &FlowLink| {
        let source = card(link.from.screen.as_str())?;
        let full = link.from.to_string();
        let node = full.split_once('/').map_or("", |(_, node)| node);
        let origin = match layouts.get(&source.id) {
            Some(layout) => {
                let at = match layout.root.find(node) {
                    Some(node) => centre(&node.rect),
                    None => pt(layout.width / 2.0, layout.height / 2.0),
                };
                pt(
                    source.rect[0] + BORDER + at.x.clamp(0.0, layout.width) * source.scale,
                    source.rect[1]
                        + BORDER
                        + LABEL_H
                        + at.y.clamp(0.0, layout.height) * source.scale,
                )
            }
            None => centre(&source.rect),
        };
        let on = name_of(link.on);
        let target = target_of(link)
            .and_then(card)
            .filter(|target| target.id != source.id);
        Some(match target {
            Some(target) => {
                let end = edge_point(&source.rect, &target.rect);
                let state = link.to.as_deref().and_then(state_part);
                Arrow {
                    from: origin,
                    to: Some(end),
                    label: state.map_or(on.clone(), |state| format!("{on} @{state}")),
                    at: label_point(&source.rect, origin, end),
                }
            }
            None => Arrow {
                from: origin,
                to: None,
                label: format!("{on} {}", end_label(link)),
                at: pt(origin.x + 6.0, origin.y),
            },
        })
    };
    links.iter().filter_map(arrow).collect()
}

fn paint_dot(at: Point<Pixels>, look: Look, window: &mut Window) {
    let radius = px(2.0);
    let dot = Bounds::centered_at(at, size(radius * 2.0, radius * 2.0));
    window.paint_quad(fill(dot, look.text_3).corner_radii(radius));
}

fn paint_arrow(from: Point<Pixels>, to: Point<Pixels>, look: Look, window: &mut Window) {
    let mut line = PathBuilder::stroke(px(1.5));
    line.move_to(from);
    line.line_to(to);
    if let Ok(path) = line.build() {
        window.paint_path(path, look.text_3);
    }
    let (dx, dy) = (f32::from(to.x - from.x), f32::from(to.y - from.y));
    let length = dx.hypot(dy).max(1.0);
    let (dx, dy) = (dx / length * 7.0, dy / length * 7.0);
    let side = |turn: f32| point(to.x - px(dx + dy * turn), to.y - px(dy - dx * turn));
    let mut head = PathBuilder::fill();
    head.move_to(to);
    head.line_to(side(0.6));
    head.line_to(side(-0.6));
    head.close();
    if let Ok(path) = head.build() {
        window.paint_path(path, look.text_3);
    }
}

impl Shell {
    fn board(&self) -> Option<(Vec<Card>, Vec<Arrow>)> {
        let editor = self.editor()?;
        let screens = editor.store.screens();
        let flows = editor.store.flows();
        let layouts: BTreeMap<String, Rc<LayoutResult>> = screens
            .iter()
            .filter_map(|id| {
                let layout = editor.store.layout(&self.card_canvas(id)?).ok()?;
                Some((id.clone(), layout))
            })
            .collect();
        let sizes = layouts
            .iter()
            .map(|(id, layout)| (id.clone(), (layout.width, layout.height)))
            .collect();
        let cards = place_cards(&columns(&screens, &flows), &sizes);
        let arrows = arrows(&cards, &flows.links, &layouts);
        Some((cards, arrows))
    }

    fn card_canvas(&self, id: &str) -> Option<Canvas> {
        let editor = self.editor()?;
        Some(Canvas::Screen(LayoutRequest {
            screen: id.into(),
            state: None,
            mode: editor.mode.clone(),
            device: editor.device.clone(),
        }))
    }

    pub fn render_flows(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let look = look(cx);
        let (cards, arrows) = self.board().unwrap_or_default();
        let empty = cards.is_empty();
        let board = board_size(&cards);
        let room = self.flows.room.get().size;
        let zoom = if self.flows.fit && !empty && f32::from(room.width) > 1.0 {
            (f64::from(f32::from(room.width)) / board.0)
                .min(f64::from(f32::from(room.height)) / board.1)
                .min(1.0)
        } else {
            1.0
        };
        let at = move |value: f64| px((value * zoom) as f32);
        let labels: Vec<AnyElement> = arrows
            .iter()
            .map(|arrow| {
                div()
                    .absolute()
                    .left(at(arrow.at.x))
                    .top(at(arrow.at.y))
                    .child(
                        div()
                            .relative()
                            .when(arrow.to.is_some(), |this| this.left(gpui::relative(-0.5)))
                            .top(px(-9.0))
                            .px(px(6.0))
                            .rounded_full()
                            .bg(look.raised)
                            .border_1()
                            .border_color(look.border)
                            .text_size(px(11.0))
                            .line_height(px(16.0))
                            .text_color(look.text_2)
                            .whitespace_nowrap()
                            .child(arrow.label.clone()),
                    )
                    .into_any_element()
            })
            .collect();
        let started = Instant::now();
        let mut waiting = false;
        let mut boxes = Vec::new();
        for card in &cards {
            let late = started.elapsed() > DRAW_FOR;
            boxes.push(self.render_card(card, zoom, late, &mut waiting, window, cx));
        }
        if waiting {
            window.request_animation_frame();
        }
        let lines = canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                let place = |spot: Pt| bounds.origin + point(at(spot.x), at(spot.y));
                for arrow in &arrows {
                    match arrow.to {
                        Some(to) => paint_arrow(place(arrow.from), place(to), look, window),
                        None => paint_dot(place(arrow.from), look, window),
                    }
                }
            },
        )
        .absolute()
        .size_full();
        let room = self.flows.room.clone();
        let measured = canvas(
            move |bounds, window, _| {
                if room.replace(bounds) != bounds {
                    window.request_animation_frame();
                }
            },
            |_, (), _, _| {},
        )
        .absolute()
        .size_full();
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(4.0))
                    .h(px(44.0))
                    .px(px(8.0))
                    .bg(look.app)
                    .border_b_1()
                    .border_color(look.border)
                    .child(
                        div()
                            .flex_1()
                            .pl(px(4.0))
                            .text_size(px(12.0))
                            .text_color(look.text_2)
                            .child(match cards.len() {
                                1 => "1 screen".to_owned(),
                                count => format!("{count} screens"),
                            }),
                    )
                    .child(
                        Button::new("flows-fit", "Fit")
                            .hint("Show every screen at once")
                            .active(self.flows.fit)
                            .disabled(empty)
                            .on_click(on(cx, |shell, _, _| shell.flows.fit = !shell.flows.fit)),
                    )
                    .child(
                        Button::new("flows-play", "Preview")
                            .with_icon("play")
                            .primary()
                            .hint("Play the mockup (P)")
                            .disabled(empty)
                            .on_click(on(cx, |shell, window, cx| shell.toggle_preview(window, cx))),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .child(measured)
                    .when(empty, |this| {
                        this.child(centred_note(
                            "No screens yet",
                            "Screens and the links between them appear here.",
                            look,
                        ))
                    })
                    .child(
                        div()
                            .id("flows-board")
                            .role(Role::List)
                            .aria_label("Screens and the links between them")
                            .size_full()
                            .overflow_scroll()
                            .track_scroll(&self.flows.scroll)
                            .child(
                                div()
                                    .relative()
                                    .w(at(board.0))
                                    .h(at(board.1))
                                    .child(lines)
                                    .children(boxes)
                                    .children(labels),
                            ),
                    ),
            )
    }

    fn render_card(
        &mut self,
        card: &Card,
        zoom: f64,
        late: bool,
        waiting: &mut bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = look(cx);
        let slot = format!("flow:{}", card.id);
        let scale = card.scale * zoom * f64::from(window.scale_factor());
        let request = self.card_canvas(&card.id);
        let editor = self.editor();
        let start = editor
            .and_then(|editor| editor.store.flows().start)
            .filter(|start| screen_part(start) == card.id)
            .map(|start| match state_part(&start) {
                Some(state) => format!("start @{state}"),
                None => "start".into(),
            });
        let active = editor.is_some_and(|editor| editor.screen.as_ref() == Some(&card.id));
        let picture = match (&mut self.open, request) {
            (Some(open), Some(request)) => {
                // The device and mode are part of what is drawn.
                let slot = format!("{slot}:{request:?}");
                match open.pictures.ready(&open.editor.store, &slot) {
                    Some(known) if known.scale == scale => Some(known),
                    known if late => {
                        *waiting = true;
                        known.or_else(|| open.pictures.last(&slot))
                    }
                    _ => open
                        .pictures
                        .draw(&open.editor.store, &slot, &request, scale, false)
                        .ok(),
                }
            }
            _ => None,
        };
        let at = |value: f64| px((value * zoom) as f32);
        let (id, played) = (card.id.clone(), card.id.clone());
        let [x, y, w, h] = card.rect;
        let label = at(LABEL_H);
        div()
            .id(SharedString::from(format!("card-{}", card.id)))
            .role(Role::ListItem)
            .aria_label(format!("Open screen {}", card.id))
            .tab_index(0)
            .absolute()
            .left(at(x))
            .top(at(y))
            .w(at(w))
            .h(at(h))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(8.0))
            .bg(look.raised)
            .border_1()
            .border_color(if active {
                look.text_3
            } else {
                look.border_strong
            })
            .hover(|style| style.border_color(look.text_3))
            .focus_visible(|style| style.border_color(look.ring))
            .cursor_pointer()
            .on_click(cx.listener(move |shell, _, window, cx| {
                shell.show_tab(Tab::Design, window, cx);
                shell.change(cx, |editor| editor.open_screen(&id, None));
            }))
            .on_key_down(cx.listener({
                let id = card.id.clone();
                move |shell, event: &KeyDownEvent, window, cx| {
                    let key = &event.keystroke;
                    if key.key == "p" && !key.modifiers.modified() && !event.is_held {
                        cx.stop_propagation();
                        shell.play(&id, window, cx);
                    }
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener({
                    let id = card.id.clone();
                    move |shell, event: &MouseDownEvent, window, cx| {
                        let (played, opened) = (id.clone(), id.clone());
                        let items = vec![
                            Item::new(
                                "Play from here",
                                on(cx, move |shell, window, cx| shell.play(&played, window, cx)),
                            )
                            .icon("play"),
                            Item::new(
                                "Open screen",
                                on(cx, move |shell, window, cx| {
                                    shell.show_tab(Tab::Design, window, cx);
                                    shell.change(cx, |editor| editor.open_screen(&opened, None));
                                }),
                            )
                            .icon("frame"),
                        ];
                        cx.stop_propagation();
                        shell.show_menu(event.position, items, window, cx);
                    }
                }),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(6.0))
                    .h(label)
                    .px(at(10.0))
                    .text_size(px((12.0 * zoom.max(0.75)) as f32))
                    .child(div().flex_1().min_w_0().truncate().child(card.id.clone()))
                    .children(start.map(|start| {
                        div()
                            .id("start")
                            .flex_none()
                            .text_color(look.text_2)
                            .tooltip(|window, cx| {
                                Tooltip::new("The flow starts here").build(window, cx)
                            })
                            .child(start)
                    }))
                    .when(zoom > 0.7, |this| {
                        this.child(
                            div().mr(px(-6.0)).child(
                                Button::icon(
                                    SharedString::from(format!("play-{played}")),
                                    "play",
                                    format!("Play from {played}"),
                                )
                                .small()
                                .on_click(on(
                                    cx,
                                    move |shell, window, cx| {
                                        cx.stop_propagation();
                                        shell.play(&played, window, cx);
                                    },
                                )),
                            ),
                        )
                    }),
            )
            .child(match picture {
                Some(picture) => img(picture.image)
                    .rounded_b(px(7.0))
                    .w(at(w - BORDER * 2.0))
                    .h(at(h - LABEL_H - BORDER * 2.0))
                    .into_any_element(),
                None => div()
                    .p(px(10.0))
                    .text_size(px(11.0))
                    .text_color(look.text_2)
                    .child(if late {
                        ""
                    } else {
                        "This screen cannot be drawn"
                    })
                    .into_any_element(),
            })
            .into_any_element()
    }

    pub fn play(&mut self, screen: &str, window: &mut Window, cx: &mut Context<Self>) {
        super::field::settle(window, cx);
        let reduced = self.reduces_motion();
        let Some(editor) = self.open.as_mut().map(|open| &mut open.editor) else {
            return;
        };
        editor.show_tab(Tab::Flows);
        editor.store.engine().stage.close();
        let play = Play::new(screen, editor.shown_mode(), editor.device.clone(), reduced);
        let shell = cx.weak_entity();
        let preview = cx.new(|cx| Preview::new(shell, play, cx));
        let focus = preview.read(cx).focus().clone();
        window.focus(&focus, cx);
        self.preview = Some(preview);
        cx.notify();
    }

    pub fn toggle_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.preview.is_some() {
            return self.stop_preview(window, cx);
        }
        let start = self.editor().and_then(|editor| {
            let screens = editor.store.screens();
            start_ref(&screens, &editor.store.flows(), editor.screen.as_deref())
        });
        if let Some(start) = start {
            self.play(&start, window, cx);
        }
    }

    pub fn stop_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(preview) = self.preview.take() {
            preview.update(cx, |preview, _| preview.close(window));
        }
        if let Some(editor) = self.editor() {
            editor.store.engine().stage.close();
        }
        window.focus(&self.focus, cx);
        cx.notify();
    }
}
