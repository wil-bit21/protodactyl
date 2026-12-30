pub use super::pictures::draw_frame;
use super::shell::Shell;
use super::theme::look;
use super::widgets::{Button, floating};
use crate::editor::play::{BEZEL, Play};
use crate::logic::geometry::{Pt, pt};
use gpui::prelude::*;
use gpui::{
    AnyElement, Bounds, Context, FocusHandle, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, RenderImage, Role, ScrollDelta, ScrollEvent, Task, WeakEntity,
    Window, canvas, div, point, px, size,
};
use protodactyl_motion::Compositor;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

const LINE: f32 = 16.0;

/// How long the last frames took to draw, for `PROTODACTYL_FRAME_TIMES`.
#[derive(Default)]
struct Timing {
    frames: Vec<f64>,
}

impl Timing {
    fn report(&mut self) {
        if self.frames.len() < 5 {
            return self.frames.clear();
        }
        self.frames.sort_by(f64::total_cmp);
        let at = |share: f64| self.frames[((self.frames.len() - 1) as f64 * share) as usize];
        eprintln!(
            "{} frames, {:.1} ms median, {:.1} ms 95th percentile, {:.1} ms longest",
            self.frames.len(),
            at(0.5),
            at(0.95),
            at(1.0)
        );
        self.frames.clear();
    }
}

/// The mockup running like the app it describes.
pub struct Preview {
    shell: WeakEntity<Shell>,
    play: Play,
    compositor: Compositor,
    image: Option<Arc<RenderImage>>,
    clock: Instant,
    room: Rc<Cell<Bounds<Pixels>>>,
    /// Pixels in each unit of the window.
    sharp: f64,
    focus: FocusHandle,
    alarm: Option<(f64, Task<()>)>,
    moving: bool,
    /// The rounding of the screen.
    corner: f64,
    timing: Option<Timing>,
}

impl Preview {
    pub fn new(shell: WeakEntity<Shell>, play: Play, cx: &mut Context<Self>) -> Preview {
        Preview {
            shell,
            play,
            compositor: Compositor::default(),
            image: None,
            clock: Instant::now(),
            room: Rc::default(),
            sharp: 1.0,
            focus: cx.focus_handle(),
            alarm: None,
            moving: true,
            corner: 0.0,
            timing: std::env::var_os("PROTODACTYL_FRAME_TIMES").map(|_| Timing::default()),
        }
    }

    /// Frees the last frame.
    pub fn close(&mut self, window: &mut Window) {
        if let Some(image) = self.image.take() {
            let _ = window.drop_image(image);
        }
    }

    pub fn focus(&self) -> &FocusHandle {
        &self.focus
    }

    fn now(&self) -> f64 {
        self.clock.elapsed().as_secs_f64() * 1000.0
    }

    /// Something about the project changed; the next frame shows it.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.moving = true;
        cx.notify();
    }

    pub fn restyle(&mut self, mode: Option<String>, device: Option<String>) {
        self.play.mode = mode;
        self.play.device = device;
    }

    pub fn reduce_motion(&mut self, reduced: bool, cx: &mut Context<Self>) {
        self.play.reduced = reduced;
        self.reload(cx);
    }

    pub fn screen(&self) -> &str {
        self.play.state.screen()
    }

    pub fn is_moving(&self) -> bool {
        self.moving
    }

    pub fn play_mut(&mut self) -> &mut Play {
        &mut self.play
    }

    fn room_size(&self) -> (f64, f64) {
        let room = self.room.get().size;
        (
            f64::from(f32::from(room.width)),
            f64::from(f32::from(room.height)),
        )
    }

    fn zoom(&self) -> f64 {
        self.play.zoom(self.room_size(), self.sharp)
    }

    /// Where the phone stands in the window, bezel included: as many pixels as its picture has.
    fn device(&self, zoom: f64) -> Bounds<Pixels> {
        let room = self.room.get();
        let sharp = self.sharp as f32;
        let edge = (BEZEL * zoom * self.sharp).round() * 2.0;
        let side = |length: f64| px(((length * zoom * self.sharp).round() + edge) as f32 / sharp);
        let snap = |at: Pixels| px((f32::from(at) * sharp).round() / sharp);
        let outer = size(side(self.play.size.0), side(self.play.size.1));
        Bounds::new(
            point(
                snap(room.left() + (room.size.width - outer.width) / 2.0),
                snap(room.top() + (room.size.height - outer.height) / 2.0),
            ),
            outer,
        )
    }

    fn on_stage(&self, at: Point<Pixels>, zoom: f64) -> Pt {
        let device = self.device(zoom);
        pt(
            f64::from(f32::from(at.x - device.left())) / zoom - BEZEL,
            f64::from(f32::from(at.y - device.top())) / zoom - BEZEL,
        )
    }

    /// Runs one touch against the project the shell has open.
    fn touch(
        &mut self,
        cx: &mut Context<Self>,
        act: impl FnOnce(&mut Play, &crate::project::store::Store, f64, f64),
    ) {
        let zoom = self.zoom();
        let now = self.now();
        let Some(shell) = self.shell.upgrade() else {
            return;
        };
        if let Some(editor) = shell.read(cx).editor() {
            act(&mut self.play, &editor.store, zoom, now);
        }
        self.moving = true;
        cx.notify();
    }

    fn on_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let client = client(event.position);
        let at = self.on_stage(event.position, self.zoom());
        self.touch(cx, |play, store, _, now| play.press(store, at, client, now));
    }

    fn on_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.pressed_button != Some(MouseButton::Left) {
            return;
        }
        let client = client(event.position);
        let at = self.on_stage(event.position, self.zoom());
        self.touch(cx, |play, store, zoom, now| {
            play.drag(store, at, client, zoom, now);
        });
    }

    fn on_up(&mut self, event: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        let client = client(event.position);
        let at = self.on_stage(event.position, self.zoom());
        self.touch(cx, |play, store, zoom, now| {
            play.release(store, at, client, zoom, now);
        });
    }

    fn on_wheel(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let by = match event.delta {
            ScrollDelta::Pixels(by) => by,
            ScrollDelta::Lines(by) => point(px(by.x * LINE * 3.0), px(by.y * LINE * 3.0)),
        };
        let (mut dx, mut dy) = (-f64::from(f32::from(by.x)), -f64::from(f32::from(by.y)));
        if event.modifiers.shift && dx == 0.0 {
            (dx, dy) = (dy, 0.0);
        }
        let at = self.on_stage(event.position, self.zoom());
        self.touch(cx, |play, store, zoom, now| {
            play.wheel(store, at, (dx / zoom, dy / zoom), now);
        });
    }

    /// Draws the next frame if anything moves, and asks for another while it does.
    fn advance(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(shell) = self.shell.upgrade() else {
            return;
        };
        let started = Instant::now();
        let now = self.now();
        let shell = shell.read(cx);
        let Some(editor) = shell.editor() else { return };
        let store = &editor.store;
        self.play.tick(now);
        self.play.measure(store);
        let room = self.room_size();
        if room.0 < 1.0 {
            return;
        }
        let scale = self.zoom() * self.sharp;
        self.play.show(store, scale, now);
        let Some(frame) = self.play.frame(store, now) else {
            self.moving = false;
            return;
        };
        self.moving = frame.active;
        self.corner = frame.corner;
        let image = draw_frame(&mut self.compositor, &frame, scale);
        if let Some(image) = image
            && let Some(old) = self.image.replace(image)
        {
            let _ = window.drop_image(old);
        }
        if let Some(timing) = &mut self.timing {
            timing.frames.push(started.elapsed().as_secs_f64() * 1000.0);
            if !self.moving {
                timing.report();
            }
        }
    }

    /// Wakes the preview when a delayed link or a long press is due.
    fn set_alarm(&mut self, cx: &mut Context<Self>) {
        let Some(due) = self.play.next_due() else {
            self.alarm = None;
            return;
        };
        if self.alarm.as_ref().is_some_and(|(at, _)| *at == due) {
            return;
        }
        let wait = Duration::from_secs_f64((due - self.now()).max(0.0) / 1000.0);
        let task = cx.spawn(async move |preview, cx| {
            cx.background_executor().timer(wait).await;
            let _ = preview.update(cx, |preview, cx| {
                preview.alarm = None;
                preview.reload(cx);
            });
        });
        self.alarm = Some((due, task));
    }

    fn leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shell = self.shell.clone();
        window.defer(cx, move |window, cx| {
            let _ = shell.update(cx, |shell, cx| shell.stop_preview(window, cx));
        });
    }

    fn toggle_motion(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shell = self.shell.clone();
        window.defer(cx, move |_, cx| {
            let _ = shell.update(cx, |shell, cx| shell.toggle_motion(cx));
        });
    }

    fn back(&mut self, cx: &mut Context<Self>) {
        self.play.back();
        self.reload(cx);
    }
}

fn client(at: Point<Pixels>) -> Pt {
    pt(f64::from(f32::from(at.x)), f64::from(f32::from(at.y)))
}

impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx);
        let sharp = f64::from(window.scale_factor());
        if self.sharp != sharp {
            self.sharp = sharp;
            self.moving = true;
        }
        if self.moving || self.image.is_none() {
            self.advance(window, cx);
        }
        if self.moving {
            window.request_animation_frame();
        }
        self.set_alarm(cx);
        let zoom = self.zoom();
        let device = self.device(zoom);
        let image = self.image.clone();
        let corner = (self.corner + BEZEL) * zoom;
        let room = self.room.clone();
        let on_link = {
            let at = self.on_stage(window.mouse_position(), zoom);
            self.play.spot_at(at).is_some()
        };
        let inner = point(
            device.left() - self.room.get().left() + px((BEZEL * zoom) as f32),
            device.top() - self.room.get().top() + px((BEZEL * zoom) as f32),
        );
        let hints: Vec<AnyElement> = self
            .play
            .hinting()
            .iter()
            .map(|spot| {
                let [x, y, w, h] = spot.rect.map(|side| px((side * zoom) as f32));
                div()
                    .absolute()
                    .left(inner.x + x)
                    .top(inner.y + y)
                    .w(w)
                    .h(h)
                    .border_2()
                    .border_color(look.accent)
                    .rounded(px(4.0))
                    .into_any_element()
            })
            .collect();
        let weak = cx.weak_entity();
        // The places that lead somewhere, for the keyboard and for screen readers.
        let places: Vec<AnyElement> = self
            .play
            .spots()
            .iter()
            .map(|spot| {
                let [x, y, w, h] = spot.rect.map(|side| px((side * zoom) as f32));
                let chosen = spot.clone();
                let act = cx.listener(move |preview, _: &(), _, cx| {
                    let spot = chosen.clone();
                    preview.touch(cx, |play, _, _, now| play.choose(&spot, now));
                });
                let act = Rc::new(act);
                let read_out = act.clone();
                div()
                    .id(gpui::SharedString::from(format!(
                        "spot-{}-{}",
                        spot.screen, spot.id
                    )))
                    .role(Role::Button)
                    .aria_label(format!("{} {}", spot.screen, spot.id))
                    .tab_index(0)
                    .absolute()
                    .left(inner.x + x)
                    .top(inner.y + y)
                    .w(w)
                    .h(h)
                    .rounded(px(4.0))
                    .focus_visible(|style| style.border_2().border_color(look.accent))
                    .on_key_down(move |event, window, cx| {
                        if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                            cx.stop_propagation();
                            act(&(), window, cx);
                        }
                    })
                    .on_a11y_action(gpui::accesskit::Action::Click, move |_, window, cx| {
                        read_out(&(), window, cx);
                    })
                    .into_any_element()
            })
            .collect();
        let stage = canvas(
            move |bounds, _, cx| {
                if room.get() != bounds {
                    room.set(bounds);
                    cx.defer(move |cx| {
                        let _ = weak.update(cx, |preview, cx| preview.reload(cx));
                    });
                }
            },
            move |_, (), window, _| {
                if let Some(image) = image {
                    let _ = window.paint_image(device, device, px(0.0).into(), image, 0, false);
                    super::canvas::paint_rim(device, corner, look, window);
                }
            },
        )
        .absolute()
        .size_full();
        let notice = |id: &'static str, text: String, warn: bool| {
            div()
                .absolute()
                .left_0()
                .right_0()
                .when(warn, |this| this.top(px(12.0)))
                .when(!warn, |this| this.bottom(px(32.0)))
                .flex()
                .justify_center()
                .child(
                    floating(look)
                        .id(id)
                        .role(Role::Status)
                        .aria_label(text.clone())
                        .px(px(12.0))
                        .py(px(6.0))
                        .text_size(px(12.0))
                        .when(warn, |this| this.text_color(look.warn))
                        .child(text),
                )
        };
        let toast = self.play.state.toast.clone();
        let message = self
            .play
            .problem
            .clone()
            .or(self.play.state.message.clone());
        div()
            .id("preview")
            .key_context("Preview")
            .track_focus(&self.focus)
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
                        Button::new("preview-back", "Back")
                            .with_icon("arrow-left")
                            .disabled(!self.play.state.can_go_back())
                            .on_click(on(cx, |preview, _, cx| preview.back(cx))),
                    )
                    .child(
                        Button::icon("preview-restart", "rotate-ccw", "Restart preview").on_click(
                            on(cx, |preview, _, cx| {
                                preview.touch(cx, |play, store, _, _| play.restart(store));
                            }),
                        ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .pl(px(4.0))
                            .text_size(px(12.0))
                            .text_color(look.text_2)
                            .child(self.play.path()),
                    )
                    .child(
                        Button::icon("preview-motion", "activity", "Reduce motion")
                            .active(self.play.reduced)
                            .hint(if self.play.reduced {
                                "Motion is reduced. Click to play animations in full."
                            } else {
                                "Reduce motion"
                            })
                            .on_click(on(cx, |preview, window, cx| {
                                preview.toggle_motion(window, cx);
                            })),
                    )
                    .child(
                        Button::new("preview-exit", "Exit preview")
                            .hint("Exit preview (Esc)")
                            .on_click(on(cx, |preview, window, cx| preview.leave(window, cx))),
                    ),
            )
            .child(
                div()
                    .id("preview-stage")
                    .role(Role::Canvas)
                    .aria_label(format!(
                        "Running mockup, screen {}",
                        self.play.state.screen()
                    ))
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .overflow_hidden()
                    .when(on_link, |this| this.cursor_pointer())
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::on_down))
                    .on_mouse_move(cx.listener(Self::on_move))
                    .on_mouse_up(MouseButton::Left, cx.listener(Self::on_up))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_up))
                    .on_scroll(cx.listener(Self::on_wheel))
                    .child(stage)
                    .children(hints)
                    .children(places)
                    .when_some(toast, |this, url| {
                        this.child(notice("preview-toast", format!("Open URL: {url}"), false))
                    })
                    .when_some(message, |this, text| {
                        this.child(notice("preview-message", text, true))
                    }),
            )
    }
}

fn on(
    cx: &Context<Preview>,
    act: impl Fn(&mut Preview, &mut Window, &mut Context<Preview>) + 'static,
) -> impl Fn(&mut Window, &mut gpui::App) + 'static {
    let preview = cx.weak_entity();
    move |window, cx| {
        let _ = preview.update(cx, |preview, cx| act(preview, window, cx));
    }
}
