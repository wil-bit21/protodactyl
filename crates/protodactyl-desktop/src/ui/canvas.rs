use super::field::{Field, Lettering};
use super::icons::icon;
use super::pictures::Picture;
use super::shell::{Shell, on};
use super::theme::{Look, RADIUS_LARGE, look};
use super::widgets::{Button, centred_note, floating, mono};
use crate::editor::gesture::Pointer;
use crate::editor::{Alert, Overlay, Place, Tab, Tool, Typing};
use crate::logic::components::{cell_labels, label_size};
use crate::logic::geometry::{
    Box4, Camera, HANDLES, Handle, LayoutNode, Line, Pt, ZOOM_STEP, pt, spacing_lines,
};
use gpui::prelude::*;
use gpui::{
    AnyElement, BorderStyle, Bounds, Context, CursorStyle, Hsla, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, PinchEvent, Pixels, Point, Role, ScrollDelta, ScrollEvent,
    TextAlign, Window, canvas, div, fill, point, px, quad, size,
};
use std::time::{Duration, Instant};

const DOTS: f32 = 16.0;
const HANDLE_REACH: f64 = 6.0;
/// Drawing at the new sharpness waits until zooming has stopped for this long.
const SETTLED: Duration = Duration::from_millis(120);
const LINE_HEIGHT: f32 = 16.0;
/// Room for labels above and beside the cell of a component, in its own units.
const LABEL_ROOM: f64 = 30.0;
const LABEL_SPILL: f64 = 24.0;
/// The border and padding beside text that is typed on the canvas.
const EDGE: f32 = 5.0;

const TOOLS: [(Tool, &str, &str); 6] = [
    (Tool::Select, "mouse-pointer-2", "Select (V)"),
    (Tool::Frame, "frame", "Frame (F)"),
    (Tool::Rect, "square", "Rectangle (R)"),
    (Tool::Ellipse, "circle", "Ellipse (O)"),
    (Tool::Text, "type", "Text (T)"),
    (Tool::Component, "component", "Component (I)"),
];

/// The least room between two opposite handles, in pixels.
const GRIP: f64 = 18.0;

pub(super) fn dots(bounds: Bounds<Pixels>, look: Look, window: &mut Window) {
    let across = (f32::from(bounds.size.width) / DOTS) as usize + 1;
    let down = (f32::from(bounds.size.height) / DOTS) as usize + 1;
    for y in 0..down {
        for x in 0..across {
            let at = point(
                bounds.left() + px(DOTS / 2.0 + x as f32 * DOTS),
                bounds.top() + px(DOTS / 2.0 + y as f32 * DOTS),
            );
            window.paint_quad(fill(Bounds::new(at, size(px(1.0), px(1.0))), look.dot));
        }
    }
}

/// Places the drawing on the window.
#[derive(Clone, Copy)]
pub(super) struct Stage {
    pub origin: Point<Pixels>,
    pub camera: Camera,
}

impl Stage {
    fn at(&self, at: Pt) -> Point<Pixels> {
        let at = self.camera.to_view(at);
        point(
            self.origin.x + px(at.x as f32),
            self.origin.y + px(at.y as f32),
        )
    }

    pub(super) fn rect(&self, rect: &Box4) -> Bounds<Pixels> {
        let zoom = self.camera.zoom;
        Bounds::new(
            self.at(pt(rect[0], rect[1])),
            size(px((rect[2] * zoom) as f32), px((rect[3] * zoom) as f32)),
        )
    }

    pub(super) fn picture(&self, rect: &Box4, picture: &Picture, window: &mut Window) {
        let bounds = self.rect(rect);
        let image = picture.image.clone();
        let _ = window.paint_image(bounds, bounds, px(0.0).into(), image, 0, false);
    }

    pub(super) fn outline(&self, rect: &Box4, color: Hsla, width: f32, window: &mut Window) {
        window.paint_quad(quad(
            self.rect(rect),
            px(0.0),
            color.opacity(0.0),
            px(width),
            color,
            BorderStyle::Solid,
        ));
    }

    fn line(&self, line: &Line, color: Hsla, width: f32, window: &mut Window) {
        let (from, to) = (self.at(line.from), self.at(line.to));
        let origin = point(from.x.min(to.x), from.y.min(to.y));
        let extent = size(
            (to.x - from.x).abs().max(px(width)),
            (to.y - from.y).abs().max(px(width)),
        );
        window.paint_quad(fill(Bounds::new(origin, extent), color));
    }
}

/// The handles around a layer; around a small one they keep their distance.
fn handle_spots(rect: &Box4, zoom: f64) -> impl Iterator<Item = (Handle, Pt)> {
    let spare = |side: f64| ((GRIP / zoom - side) / 2.0).max(0.0);
    let (x, y) = (spare(rect[2]), spare(rect[3]));
    let rect = [
        rect[0] - x,
        rect[1] - y,
        rect[2] + x * 2.0,
        rect[3] + y * 2.0,
    ];
    HANDLES.into_iter().map(move |handle| {
        let along = |at: f64, size: f64, side: i8| at + size * f64::from(side + 1) / 2.0;
        (
            handle,
            pt(
                along(rect[0], rect[2], handle.x),
                along(rect[1], rect[3], handle.y),
            ),
        )
    })
}

fn cursor_of(handle: Handle) -> CursorStyle {
    match (handle.x, handle.y) {
        (0, _) => CursorStyle::ResizeUpDown,
        (_, 0) => CursorStyle::ResizeLeftRight,
        (x, y) if x == y => CursorStyle::ResizeUpLeftDownRight,
        _ => CursorStyle::ResizeUpRightDownLeft,
    }
}

impl Shell {
    fn view_size(&self) -> (f64, f64) {
        let view = self.canvas.view.get();
        (
            f64::from(f32::from(view.size.width)),
            f64::from(f32::from(view.size.height)),
        )
    }

    fn extent(&self) -> Option<(f64, f64)> {
        if self.editor()?.tab == Tab::Compare {
            return Some(self.compare.extent);
        }
        let layout = self.editor()?.root()?;
        Some((layout.width, layout.height))
    }

    /// Where the drawing stands, which is fitted to the room until it is moved.
    pub fn camera(&self) -> Camera {
        self.canvas.camera.unwrap_or_else(|| {
            let content = self.extent().unwrap_or((1.0, 1.0));
            Camera::fit_within(content, self.view_size(), 56.0)
        })
    }

    /// Fits the camera anew whenever it is about to show something else.
    pub(super) fn look_at(&mut self, what: String) {
        if self.canvas.shown.as_ref() != Some(&what) {
            self.canvas.shown = Some(what);
            self.canvas.camera = None;
            self.canvas.hover = None;
        }
    }

    /// Moves the view along while it is being dragged; says whether it is.
    pub(super) fn pan_to(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let Some((from, pan)) = self.canvas.panning else {
            return false;
        };
        let mut camera = self.camera();
        camera.pan = pt(
            pan.x + f64::from(f32::from(at.x - from.x)),
            pan.y + f64::from(f32::from(at.y - from.y)),
        );
        self.canvas.camera = Some(camera);
        cx.notify();
        true
    }

    /// A drawing area that tells the camera how much room there is.
    pub(super) fn measured(
        &self,
        cx: &Context<Self>,
        paint: impl 'static + FnOnce(Bounds<Pixels>, &mut Window),
    ) -> AnyElement {
        let view = self.canvas.view.clone();
        let shell = cx.weak_entity();
        canvas(
            move |bounds, _, cx| {
                if view.get() != bounds {
                    view.set(bounds);
                    cx.defer(move |cx| {
                        let _ = shell.update(cx, |_, cx| cx.notify());
                    });
                }
            },
            move |bounds, (), window, _| paint(bounds, window),
        )
        .absolute()
        .size_full()
        .into_any_element()
    }

    fn pointer(&self, at: Point<Pixels>, modifiers: gpui::Modifiers, cx: &gpui::App) -> Pointer {
        let view = self.canvas.view.get();
        let camera = self.camera();
        let inside = pt(
            f64::from(f32::from(at.x - view.left())),
            f64::from(f32::from(at.y - view.top())),
        );
        Pointer {
            client: pt(f64::from(f32::from(at.x)), f64::from(f32::from(at.y))),
            point: camera.to_content(inside),
            zoom: camera.zoom,
            shift: modifiers.shift,
            free: modifiers.secondary(cx) || modifiers.control,
        }
    }

    fn handle_at(&self, pointer: &Pointer) -> Option<Handle> {
        let editor = self.editor()?;
        if editor.tool != Tool::Select || editor.component.is_some() || editor.tab != Tab::Design {
            return None;
        }
        let id = editor.node.as_deref().filter(|id| !id.contains('.'))?;
        let rect = editor.root()?.root.find(id)?.rect;
        handle_spots(&rect, pointer.zoom)
            .find(|(_, spot)| spot.distance(pointer.point) * pointer.zoom <= HANDLE_REACH)
            .map(|(handle, _)| handle)
    }

    pub fn zoom_to(&mut self, zoom: f64, cx: &mut Context<Self>) {
        let (w, h) = self.view_size();
        self.zoom_about(zoom, pt(w / 2.0, h / 2.0), cx);
    }

    fn zoom_about(&mut self, zoom: f64, about: Pt, cx: &mut Context<Self>) {
        self.canvas.camera = Some(self.camera().zoomed(zoom, about));
        self.canvas.zoomed_at = Some(Instant::now());
        cx.spawn(async move |shell, cx| {
            cx.background_executor().timer(SETTLED).await;
            let _ = shell.update(cx, |_, cx| cx.notify());
        })
        .detach();
        cx.notify();
    }

    pub fn step_zoom(&mut self, closer: bool, cx: &mut Context<Self>) {
        let zoom = self.camera().zoom;
        let by = if closer { ZOOM_STEP } else { 1.0 / ZOOM_STEP };
        self.zoom_to(zoom * by, cx);
    }

    pub fn fit_canvas(&mut self, cx: &mut Context<Self>) {
        self.canvas.camera = None;
        cx.notify();
    }

    pub(super) fn on_wheel(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let delta = match event.delta {
            ScrollDelta::Pixels(delta) => delta,
            ScrollDelta::Lines(lines) => point(
                px(lines.x * LINE_HEIGHT * 3.0),
                px(lines.y * LINE_HEIGHT * 3.0),
            ),
        };
        let (dx, dy) = (f64::from(f32::from(delta.x)), f64::from(f32::from(delta.y)));
        if event.modifiers.secondary(cx) || event.modifiers.control {
            let about = self.pointer_in_view(event.position);
            let zoom = self.camera().zoom * (dy * 0.0025).exp();
            return self.zoom_about(zoom, about, cx);
        }
        let mut camera = self.camera();
        let (dx, dy) = if event.modifiers.shift && dx == 0.0 {
            (dy, 0.0)
        } else {
            (dx, dy)
        };
        camera.pan = pt(camera.pan.x + dx, camera.pan.y + dy);
        self.canvas.camera = Some(camera);
        cx.notify();
    }

    pub(super) fn pointer_in_view(&self, at: Point<Pixels>) -> Pt {
        let view = self.canvas.view.get();
        pt(
            f64::from(f32::from(at.x - view.left())),
            f64::from(f32::from(at.y - view.top())),
        )
    }

    pub(super) fn on_pinch(&mut self, event: &PinchEvent, _: &mut Window, cx: &mut Context<Self>) {
        let zoom = self.camera().zoom * (1.0 + f64::from(event.delta));
        self.zoom_about(zoom, self.pointer_in_view(event.position), cx);
    }

    fn on_canvas_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.canvas_focus, cx);
        self.close_insert();
        if self.canvas.space || event.button == MouseButton::Middle {
            self.canvas.panning = Some((event.position, self.camera().pan));
            return cx.notify();
        }
        if event.button != MouseButton::Left {
            return;
        }
        let pointer = self.pointer(event.position, event.modifiers, cx);
        let handle = self.handle_at(&pointer);
        let twice = event.click_count == 2;
        if self
            .editor()
            .is_some_and(|editor| editor.tab == Tab::Import)
        {
            self.change(cx, |editor| {
                let root = editor.root();
                let hit = root.and_then(|root| Some(root.root.hit(pointer.point)?.id.clone()));
                editor.select(hit.as_deref());
            });
            return;
        }
        self.edit(window, cx, |editor| {
            if let Some(handle) = handle {
                editor.press_handle(handle, pointer.point);
            } else if twice && editor.tool == Tool::Select {
                editor.cancel();
                editor.begin_text_edit(pointer.point);
            } else {
                editor.press(pointer);
            }
        });
    }

    fn on_canvas_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.pan_to(event.position, cx) {
            return;
        }
        let pointer = self.pointer(event.position, event.modifiers, cx);
        if self.editor().is_some_and(|editor| editor.has_gesture()) {
            if event.pressed_button.is_none() {
                self.change(cx, |editor| editor.cancel());
                return;
            }
            // Keep the drawing still while the layer on it moves.
            self.canvas.camera = Some(self.camera());
            self.change(cx, |editor| editor.drag(pointer));
            return;
        }
        let inside = self.canvas.view.get().contains(&event.position);
        let hover = self
            .editor()
            .filter(|editor| inside && editor.tool == Tool::Select)
            .and_then(|editor| Some(editor.root()?.root.hit(pointer.point)?.id.clone()));
        if self.canvas.hover != hover {
            self.canvas.hover = hover;
            cx.notify();
        }
    }

    fn on_canvas_up(&mut self, event: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.canvas.panning.take().is_some() {
            return cx.notify();
        }
        let pointer = self.pointer(event.position, event.modifiers, cx);
        if self.editor().is_some_and(|editor| editor.has_gesture()) {
            self.change(cx, |editor| editor.release(pointer));
        }
    }

    pub fn render_canvas(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let look = look(cx);
        let about = self.editor().map(|editor| {
            let component = editor.component.as_ref().map(|focus| &focus.id);
            let (screen, state, device) = (&editor.screen, &editor.state, &editor.device);
            format!(
                "{component:?} {screen:?} {state:?} {device:?} {}",
                editor.framed
            )
        });
        if let Some(about) = about {
            self.look_at(about);
        }
        let camera = self.camera();
        let settled = self
            .canvas
            .zoomed_at
            .is_none_or(|at| at.elapsed() >= SETTLED);
        let sharp = f64::from(window.scale_factor());
        let Some(open) = &mut self.open else {
            return div().into_any_element();
        };
        let editor = &open.editor;
        let Some(on_canvas) = editor.canvas() else {
            return div()
                .size_full()
                .child(centred_note(
                    "No screens yet",
                    "Add a screen from the list on the left, or let an agent draw one.",
                    look,
                ))
                .into_any_element();
        };
        let framed = editor.framed && editor.component.is_none();
        let last = open.pictures.last("canvas");
        let scale = match &last {
            Some(last) if !settled || editor.is_dragging() => last.scale,
            _ => camera.zoom * sharp,
        };
        let picture = open
            .pictures
            .draw(&editor.store, "canvas", &on_canvas, scale, framed);
        let layout = editor.root();
        let (picture, problem) = match picture {
            Ok(picture) => (Some(picture), None),
            Err(problem) => (last, Some(problem)),
        };
        let selected = editor.selected_box_id();
        let find = |id: &str| -> Option<Box4> { Some(layout.as_ref()?.root.find(id)?.rect) };
        let selected_box = selected.as_deref().and_then(&find);
        let hover_box = self
            .canvas
            .hover
            .as_deref()
            .filter(|id| Some(*id) != selected.as_deref())
            .and_then(&find);
        let editable = editor.tab == Tab::Design;
        let handles = editable
            && editor.component.is_none()
            && editor.tool == Tool::Select
            && selected.as_ref().is_some_and(|id| !id.contains('.'));
        let measured = if self.canvas.measuring {
            let around = layout.as_ref().map(|layout| {
                let id = selected.as_deref().unwrap_or_default();
                layout.root.parent_of(id).unwrap_or(&layout.root).rect
            });
            selected_box
                .zip(hover_box.or(around))
                .map(|(a, b)| spacing_lines(&a, &b))
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let pulses: Vec<(Box4, f32)> = editor
            .pulsing()
            .into_iter()
            .filter_map(|(id, left)| Some((find(&id)?, left)))
            .collect();
        let unsure = editor.imported().filter(|_| !editable);
        let marks: Vec<Box4> = unsure
            .into_iter()
            .flat_map(|import| import.unsure())
            .filter_map(|container| find(&container.node))
            .collect();
        let warnings = match &layout {
            Some(layout) => {
                let texts = picture
                    .as_ref()
                    .map_or(&[][..], |picture| &picture.warnings);
                crate::logic::warnings::read(texts, &layout.root)
            }
            None => Vec::new(),
        };
        let overlay = editor.overlay.clone();
        let typing = editor.typing.clone();
        let dragging = editor.is_dragging();
        let has_component = editor.component.is_some();
        let content = layout.as_ref().map(|layout| (layout.width, layout.height));
        let handle = window_handle_cursor(self, window, cx);
        let cursor = if self.canvas.panning.is_some() {
            CursorStyle::ClosedHand
        } else if self.canvas.space {
            CursorStyle::OpenHand
        } else if self
            .editor()
            .is_some_and(|editor| editor.tool != Tool::Select && !has_component)
        {
            CursorStyle::Crosshair
        } else {
            handle.unwrap_or(CursorStyle::Arrow)
        };
        let labels = self.variant_labels(layout.as_ref().map(|layout| &layout.root), camera, look);
        let distances = distances(&measured, camera, look);
        let painted = self.measured(cx, move |bounds, window| {
            dots(bounds, look, window);
            let stage = Stage {
                origin: bounds.origin,
                camera,
            };
            if let (Some(picture), Some(content)) = (&picture, content) {
                paint_picture(&stage, picture, content, look, window);
            }
            for rect in &marks {
                stage.outline(rect, look.warn, 1.0, window);
            }
            for (rect, left) in &pulses {
                stage.outline(
                    rect,
                    look.accent.opacity((left * 2.0).min(1.0)),
                    2.0,
                    window,
                );
            }
            if let Some(rect) = hover_box.filter(|_| !dragging) {
                stage.outline(&rect, look.text_3, 1.0, window);
            }
            if let Some(rect) = selected_box {
                stage.outline(&rect, look.accent, 1.0, window);
                if handles && !dragging {
                    paint_handles(&stage, &rect, look, window);
                }
            }
            paint_overlay(&stage, &overlay, look, window);
            for line in &measured {
                stage.line(line, look.error, 1.0, window);
            }
        });
        div()
            .id("canvas")
            .role(Role::Canvas)
            .aria_label("Canvas")
            .track_focus(&self.canvas_focus)
            .relative()
            .size_full()
            .overflow_hidden()
            .cursor(cursor)
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_canvas_down))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::on_canvas_down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::on_canvas_menu))
            .on_mouse_move(cx.listener(Self::on_canvas_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_canvas_up))
            .on_mouse_up(MouseButton::Middle, cx.listener(Self::on_canvas_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_canvas_up))
            .on_mouse_up_out(MouseButton::Middle, cx.listener(Self::on_canvas_up))
            .on_hover(cx.listener(|shell, over: &bool, _, cx| {
                if !over && shell.canvas.hover.take().is_some() {
                    cx.notify();
                }
            }))
            .on_scroll(cx.listener(Self::on_wheel))
            .on_pinch(cx.listener(Self::on_pinch))
            .child(painted)
            .children(labels)
            .children(distances)
            .children(typing.map(|typing| self.render_typing(typing, camera, cx)))
            .child(self.render_toolbar(cx))
            .children(self.render_warnings(warnings, look, cx))
            .child(self.render_zoom(camera, cx))
            .children(self.render_insert_list(cx))
            .children(problem.and_then(|problem| self.render_problem(problem, cx)))
            .into_any_element()
    }

    fn on_canvas_menu(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let pointer = self.pointer(event.position, event.modifiers, cx);
        let hit = self.edit(window, cx, |editor| {
            if editor.component.is_some() || editor.tab != Tab::Design {
                return None;
            }
            let layout = editor.root()?;
            let hit = layout.root.hit(pointer.point)?.id.clone();
            editor.select(Some(&hit));
            Some(hit)
        });
        if let Some(hit) = hit.flatten() {
            let items = self.layer_menu(&hit, cx);
            if !items.is_empty() {
                self.show_menu(event.position, items, window, cx);
            }
        }
    }

    fn render_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx);
        let Some(editor) = self.editor() else {
            return div().into_any_element();
        };
        let drawing = editor.component.is_none();
        let editable = editor.tab == Tab::Design && editor.screen.is_some();
        let has_modes = editor.modes().len() > 1;
        let facts = self.component_facts();
        let separator = || {
            div()
                .flex_none()
                .w(px(1.0))
                .h(px(16.0))
                .mx(px(3.0))
                .bg(look.border)
        };
        let tools = TOOLS
            .into_iter()
            .map(|(tool, drawing, name)| {
                Button::icon(name, drawing, name)
                    .armed(editor.tool == tool)
                    .on_click(on(cx, move |shell, window, cx| {
                        shell.set_tool(tool, window, cx)
                    }))
            })
            .collect::<Vec<_>>();
        div()
            .id("toolbar-place")
            .absolute()
            .top(px(10.0))
            .left(px(10.0))
            .child(
                div()
                    .id("toolbar")
                    .role(Role::Toolbar)
                    .aria_label("Tools")
                    .occlude()
                    .flex()
                    .items_center()
                    .gap(px(2.0))
                    .p(px(3.0))
                    .bg(look.raised)
                    .border_1()
                    .border_color(look.border)
                    .rounded(RADIUS_LARGE)
                    .shadow(vec![gpui::BoxShadow {
                        color: look.shadow.opacity(0.4),
                        offset: point(px(0.0), px(1.0)),
                        blur_radius: px(3.0),
                        spread_radius: px(0.0),
                        inset: false,
                    }])
                    .when(drawing, |this| {
                        this.when(editable, |this| {
                            this.children(tools)
                                .child(separator())
                                .child(self.render_insert(cx))
                                .child(separator())
                        })
                        .child(
                            Button::icon("frame-toggle", "smartphone", "Device frame (Shift+F)")
                                .active(editor.framed)
                                .on_click(on(cx, |shell, _, cx| {
                                    shell.change(cx, |editor| editor.framed = !editor.framed);
                                })),
                        )
                    })
                    .when_some(facts, |this, (id, facts)| {
                        this.child(
                            Button::new("back-to-screen", "Screens")
                                .with_icon("arrow-left")
                                .hint("Back to screens")
                                .on_click(on(cx, |shell, window, cx| {
                                    shell.edit(window, cx, |editor| {
                                        editor.show_left(crate::editor::LeftTab::Layers);
                                    });
                                })),
                        )
                        .child(
                            Button::icon("component-mode", "contrast", "Light and dark (M)")
                                .disabled(!has_modes)
                                .on_click(on(cx, |shell, window, cx| {
                                    shell.next_mode(window, cx);
                                })),
                        )
                        .child(
                            div()
                                .flex_none()
                                .px(px(6.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child(id),
                        )
                        .children(facts.into_iter().map(|fact| {
                            div()
                                .min_w_0()
                                .truncate()
                                .px(px(6.0))
                                .text_size(px(12.0))
                                .text_color(look.text_2)
                                .child(fact)
                        }))
                    }),
            )
            .into_any_element()
    }

    pub fn set_tool(&mut self, tool: Tool, window: &mut Window, cx: &mut Context<Self>) {
        self.edit(window, cx, |editor| {
            if editor.component.is_some() {
                return;
            }
            editor.cancel();
            editor.pending_component = None;
            editor.tool = if tool == Tool::Component {
                Tool::Select
            } else {
                tool
            };
        });
        window.focus(&self.canvas_focus, cx);
        let on_a_screen = self
            .editor()
            .is_some_and(|editor| editor.component.is_none() && editor.screen.is_some());
        if tool == Tool::Component && on_a_screen {
            self.choose_component_to_place(window, cx);
        }
    }

    pub(super) fn render_zoom(
        &self,
        camera: Camera,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let look = look(cx);
        let percent = format!("{}%", (camera.zoom * 100.0).round());
        div().absolute().right(px(10.0)).bottom(px(10.0)).child(
            div()
                .id("zoom")
                .occlude()
                .flex()
                .items_center()
                .p(px(3.0))
                .bg(look.raised)
                .border_1()
                .border_color(look.border)
                .rounded(RADIUS_LARGE)
                .child(
                    Button::icon("zoom-out", "minus", "Zoom out (-)")
                        .small()
                        .on_click(on(cx, |shell, _, cx| shell.step_zoom(false, cx))),
                )
                .child(
                    div().w(px(52.0)).child(
                        Button::new("zoom-reset", percent)
                            .small()
                            .wide()
                            .hint("Fit to the window (0)")
                            .on_click(on(cx, |shell, _, cx| shell.fit_canvas(cx))),
                    ),
                )
                .child(
                    Button::icon("zoom-in", "plus", "Zoom in (+)")
                        .small()
                        .on_click(on(cx, |shell, _, cx| shell.step_zoom(true, cx))),
                ),
        )
    }

    /// Why the drawing could not be made, unless something else has to be said first.
    fn render_problem(&self, problem: String, cx: &mut Context<Self>) -> Option<AnyElement> {
        let alert = self.editor()?.alert.as_ref();
        if alert.is_some_and(|alert| alert.place == Place::Canvas) {
            return None;
        }
        let alert = Alert {
            message: problem,
            is_error: true,
            ..Alert::default()
        };
        self.render_message(alert, false, cx)
    }

    /// A refusal or a note over the bottom of whichever view is open.
    pub(super) fn render_alert(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let alert = self.editor()?.alert.clone();
        let alert = alert.filter(|alert| alert.place == Place::Canvas)?;
        self.render_message(alert, true, cx)
    }

    fn render_message(
        &self,
        alert: Alert,
        has_alert: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let look = look(cx);
        let Alert {
            message,
            hint,
            references,
            is_error,
            remedy,
            ..
        } = alert;
        Some(
            div()
                .absolute()
                .left(px(10.0))
                .right(px(150.0))
                .bottom(px(10.0))
                .flex()
                .child(
                    floating(look)
                        .id("canvas-alert")
                        .role(if is_error { Role::Alert } else { Role::Status })
                        .aria_label(message.clone())
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .min_h(px(36.0))
                        .max_w_full()
                        .pl(px(12.0))
                        .pr(px(6.0))
                        .py(px(4.0))
                        .child(icon(
                            if is_error { "triangle-alert" } else { "info" },
                            14.0,
                            if is_error { look.error } else { look.text_2 },
                        ))
                        .child(
                            div()
                                .min_w_0()
                                .child(message)
                                .when(!references.is_empty(), |this| {
                                    this.child(super::notice::references(&references, look))
                                })
                                .children(
                                    hint.map(|hint| div().text_color(look.text_2).child(hint)),
                                ),
                        )
                        .when_some(remedy, |this, remedy| {
                            this.child(
                                Button::new("alert-remedy", remedy.label())
                                    .small()
                                    .outline()
                                    .on_click(on(cx, |shell, window, cx| {
                                        shell.edit(window, cx, |editor| editor.take_remedy());
                                    })),
                            )
                        })
                        .when(has_alert, |this| {
                            this.child(
                                Button::icon("alert-dismiss", "x", "Dismiss")
                                    .small()
                                    .on_click(on(cx, |shell, _, cx| {
                                        shell.change(cx, |editor| editor.alert = None);
                                    })),
                            )
                        }),
                )
                .into_any_element(),
        )
    }

    fn render_typing(&self, typing: Typing, camera: Camera, cx: &mut Context<Self>) -> AnyElement {
        let look = look(cx);
        let zoom = camera.zoom;
        let plain = |size: f64| Lettering {
            family: "Inter".into(),
            size: (size * zoom) as f32,
            line: (size * 1.2 * zoom) as f32,
            weight: 400.0,
            align: TextAlign::Left,
        };
        let (point_at, text, width, height, letters) = match typing {
            Typing::New { point, .. } => (point, String::new(), 180.0, 20.0, plain(14.0)),
            Typing::Existing {
                rect, text, look, ..
            } => (
                pt(rect[0], rect[1]),
                text,
                (look.max_width * zoom).max(24.0),
                (rect[3] * zoom).max(12.0),
                Lettering {
                    size: (look.size * zoom) as f32,
                    line: (look.line * zoom) as f32,
                    weight: look.weight as f32,
                    align: match look.align.as_deref() {
                        Some("center") => TextAlign::Center,
                        Some("right" | "end") => TextAlign::Right,
                        _ => TextAlign::Left,
                    },
                    family: look.family.into(),
                },
            ),
        };
        let at = camera.to_view(point_at);
        let shell = cx.weak_entity();
        div()
            .absolute()
            // The letters stand right on the drawn ones, inside the padding of the field.
            .left(px(at.x as f32 - EDGE))
            .top(px(at.y as f32 - 1.0))
            .w(px(width as f32 + 2.0 * EDGE + 1.0))
            .occlude()
            .bg(look.raised)
            .border_1()
            .border_color(look.accent)
            .child(
                Field::new("canvas-text", "Edit text", text, move |text, _, cx| {
                    shell
                        .update(cx, |shell, cx| {
                            shell.change(cx, |editor| editor.finish_typing(text));
                        })
                        .map_err(|error| error.to_string())
                })
                .lettering(letters, height as f32)
                .placeholder("Type the text")
                .focused()
                .done(on(cx, |shell, _, cx| {
                    shell.change(cx, |editor| editor.stop_typing());
                })),
            )
            .into_any_element()
    }

    /// What sets each variant of the open component apart, above its cell.
    fn variant_labels(
        &self,
        root: Option<&LayoutNode>,
        camera: Camera,
        look: Look,
    ) -> Vec<AnyElement> {
        let editor = self.editor();
        let focus = editor.and_then(|editor| editor.component.as_ref());
        let (Some(root), Some(editor), Some(focus)) = (root, editor, focus) else {
            return Vec::new();
        };
        let (labels, _) = cell_labels(&editor.component_cells(&focus.id));
        let most = labels.iter().map(Vec::len).max().unwrap_or(1);
        let rects: Vec<Option<Box4>> = (0..labels.len())
            .map(|index| Some(root.find(&format!("v{index}"))?.rect))
            .collect();
        let narrowest = rects.iter().flatten().map(|rect| rect[2]).reduce(f64::min);
        let width = narrowest.unwrap_or(0.0) + LABEL_SPILL;
        // The labels belong to the drawing: they grow and shrink with it.
        let (letters, line) = label_size(&labels, width, LABEL_ROOM);
        rects
            .into_iter()
            .zip(labels)
            .filter_map(|(rect, lines)| {
                let rect = rect?;
                let top = (rect[1] - line * most as f64).max(0.0);
                let at = camera.to_view(pt(rect[0], top));
                Some(
                    div()
                        .absolute()
                        .left(px(at.x as f32))
                        .top(px(at.y as f32))
                        .w(px(((rect[2] + LABEL_SPILL) * camera.zoom) as f32))
                        .text_color(look.text_2)
                        .children(lines.into_iter().map(|text| {
                            mono(text)
                                .truncate()
                                .text_size(px((letters * camera.zoom) as f32))
                                .line_height(px((line * camera.zoom) as f32))
                        }))
                        .into_any_element(),
                )
            })
            .collect()
    }

    /// What the toolbar says while a component is open.
    fn component_facts(&self) -> Option<(String, Vec<String>)> {
        let editor = self.editor()?;
        let id = editor.component.as_ref()?.id.clone();
        let cells = editor.component_cells(&id);
        let (_, constants) = cell_labels(&cells);
        let total = editor.root().map_or(0, |layout| layout.total);
        let mut facts = Vec::new();
        if !constants.is_empty() {
            facts.push(format!("Same in every cell: {constants}"));
        }
        if total > cells.len() {
            facts.push(format!("Showing {} of {total} variants", cells.len()));
        }
        Some((id, facts))
    }
}

/// The cursor for the resize handle under the pointer.
fn window_handle_cursor(shell: &Shell, window: &Window, cx: &gpui::App) -> Option<CursorStyle> {
    let pointer = shell.pointer(window.mouse_position(), window.modifiers(), cx);
    shell.handle_at(&pointer).map(cursor_of)
}

fn paint_picture(
    stage: &Stage,
    picture: &Picture,
    content: (f64, f64),
    look: Look,
    window: &mut Window,
) {
    let bezel = (
        (picture.width - content.0) / 2.0,
        (picture.height - content.1) / 2.0,
    );
    let rect = [-bezel.0, -bezel.1, picture.width, picture.height];
    let bounds = stage.rect(&rect);
    stage.picture(&rect, picture, window);
    if let Some(corner) = picture.corner {
        let corner = (corner + bezel.0) * stage.camera.zoom;
        paint_rim(bounds, corner, look, window);
    }
}

/// The hairline that keeps a dark device apart from the dark canvas.
pub fn paint_rim(bounds: Bounds<Pixels>, corner: f64, look: Look, window: &mut Window) {
    if look.dark {
        window.paint_quad(quad(
            bounds,
            px(corner as f32),
            look.app.opacity(0.0),
            px(1.0 / window.scale_factor()),
            look.border_strong,
            BorderStyle::Solid,
        ));
    }
}

fn paint_handles(stage: &Stage, rect: &Box4, look: Look, window: &mut Window) {
    for (_, spot) in handle_spots(rect, stage.camera.zoom) {
        let at = stage.at(spot);
        let side = px(7.0);
        window.paint_quad(quad(
            Bounds::new(
                point(at.x - side / 2.0, at.y - side / 2.0),
                size(side, side),
            ),
            px(1.5),
            gpui::white(),
            px(1.0),
            look.accent,
            BorderStyle::Solid,
        ));
    }
}

fn paint_overlay(stage: &Stage, overlay: &Overlay, look: Look, window: &mut Window) {
    if let Some(rect) = &overlay.container {
        stage.outline(rect, look.accent.opacity(0.5), 1.0, window);
    }
    if let Some(rect) = &overlay.drawn {
        window.paint_quad(fill(stage.rect(rect), look.accent.opacity(0.08)));
        stage.outline(rect, look.accent, 1.0, window);
    }
    if let Some(line) = &overlay.line {
        stage.line(line, look.accent, 2.0, window);
    }
    for guide in &overlay.guides {
        stage.line(&guide.line(), look.accent, 1.0, window);
    }
}

fn distances(lines: &[Line], camera: Camera, look: Look) -> Vec<AnyElement> {
    lines
        .iter()
        .filter(|line| line.length() > 0.0)
        .map(|line| {
            let middle = pt(
                (line.from.x + line.to.x) / 2.0,
                (line.from.y + line.to.y) / 2.0,
            );
            let at = camera.to_view(middle);
            mono(crate::logic::value::trim_number(line.length()))
                .absolute()
                .left(px(at.x as f32 + 4.0))
                .top(px(at.y as f32 + 2.0))
                .px(px(3.0))
                .rounded(px(3.0))
                .text_size(px(11.0))
                .line_height(px(14.0))
                .bg(look.raised)
                .text_color(look.error)
                .into_any_element()
        })
        .collect()
}
