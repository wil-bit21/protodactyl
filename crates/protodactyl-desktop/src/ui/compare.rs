use super::canvas::{Stage, dots};
use super::shell::{Shell, on};
use super::theme::{Look, RADIUS, RADIUS_LARGE, look};
use super::widgets::{Button, centred_note, mono, panel_head, quiet};
use crate::logic::geometry::{LayoutResult, pt};
use crate::logic::target::LayoutRequest;
use crate::project::reports::{Finding, Report, date_text, finding_value};
use crate::project::store::Canvas;
use crate::ui::menu::{Menu, choices};
use crate::ui::pictures::Picture;
use gpui::prelude::*;
use gpui::{
    AnyElement, Context, CursorStyle, Entity, FontWeight, Hsla, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Role, Window, canvas, div, px,
};
use gpui_component::slider::{Slider, SliderEvent, SliderState};
use std::rc::Rc;

/// The room between the mockup and the app, in pixels of the pictures.
const GUTTER: f64 = 16.0;

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Arrange {
    #[default]
    Side,
    Overlay,
    Heatmap,
}

pub struct CompareState {
    pub arrange: Arrange,
    /// How much of the app shows over the mockup, from 0 to 100.
    opacity: Entity<SliderState>,
    pub finding: Option<usize>,
    /// Size of what is compared, in layout units.
    pub extent: (f64, f64),
}

impl CompareState {
    pub fn new(cx: &mut Context<Shell>) -> CompareState {
        let state = cx.new(|_| {
            SliderState::new()
                .min(0.0)
                .max(100.0)
                .step(1.0)
                .default_value(50.0)
        });
        cx.subscribe(&state, |_, _, _: &SliderEvent, cx| cx.notify())
            .detach();
        CompareState {
            arrange: Arrange::Side,
            opacity: state,
            finding: None,
            extent: (1.0, 1.0),
        }
    }

    /// Forgets the project that was open.
    pub fn reset(&mut self) {
        self.arrange = Arrange::Side;
        self.finding = None;
    }
}

fn tone(severity: &str, look: Look) -> Hsla {
    match severity {
        "error" => look.error,
        "warn" => look.warn,
        "info" => look.info,
        _ => look.accent,
    }
}

/// A sentence at the top of a view that has nothing else to show.
pub(super) fn view_message(text: String, is_error: bool, look: Look) -> AnyElement {
    div()
        .id("view-message")
        .role(if is_error { Role::Alert } else { Role::Status })
        .aria_label(text.clone())
        .absolute()
        .top(px(12.0))
        .left(px(12.0))
        .right(px(12.0))
        .text_color(if is_error { look.error } else { look.text_2 })
        .child(text)
        .into_any_element()
}

/// The finding to show for a layer: the one that was picked, or its first.
fn active_finding<'a>(
    report: &'a Report,
    picked: Option<usize>,
    node: Option<&str>,
) -> Option<&'a Finding> {
    let of = |finding: &&Finding| node.is_some() && finding.node.as_deref() == node;
    let picked = picked.and_then(|at| report.findings.get(at)).filter(of);
    picked.or_else(|| report.findings.iter().find(of))
}

impl Shell {
    fn compared_layout(&self) -> Option<Result<Rc<LayoutResult>, String>> {
        let editor = self.editor()?;
        let report = editor.compared()?;
        let request = LayoutRequest {
            screen: report.screen.clone(),
            state: report.state().map(str::to_owned),
            mode: report.mode.clone(),
            device: Some(report.device.clone()),
        };
        Some(editor.store.layout(&Canvas::Screen(request)))
    }

    pub fn open_report(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.preview = None;
        self.compare.finding = None;
        self.edit(window, cx, |editor| editor.open_report(at));
    }

    /// Shows a layer on both pictures, with what was found about it.
    fn choose_compared(&mut self, node: Option<String>, cx: &mut Context<Self>) {
        let of = |finding: &Finding| node.is_some() && finding.node == node;
        self.compare.finding = self
            .editor()
            .and_then(|editor| editor.compared()?.findings.iter().position(of));
        self.change(cx, |editor| editor.select(node.as_deref()));
    }

    fn on_compare_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.canvas_focus, cx);
        if self.canvas.space || event.button == MouseButton::Middle {
            self.canvas.panning = Some((event.position, self.camera().pan));
            return cx.notify();
        }
        let at = self
            .camera()
            .to_content(self.pointer_in_view(event.position));
        let layout = self.compared_layout().and_then(Result::ok);
        let hit = layout.and_then(|layout| Some(layout.root.hit(at)?.id.clone()));
        self.choose_compared(hit, cx);
    }

    pub fn render_compare(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let look = look(cx);
        let Some(listed) = self
            .editor()
            .and_then(|editor| editor.reports.get(editor.report).cloned())
        else {
            return centred_note(
                "No compare reports yet",
                "Run protodactyl compare <screen> --capture <dir> to create one.",
                look,
            )
            .into_any_element();
        };
        let name = listed.name;
        let bar = |shell: &Self, arrange, has, cx: &mut Context<Self>| {
            shell.render_compare_bar(arrange, has, look, cx)
        };
        let report = match listed.read {
            Ok(report) => report,
            Err(reason) => return self.compare_failed(reason, look, cx),
        };
        let layout = self.compared_layout();
        let Some(open) = &mut self.open else {
            return div().into_any_element();
        };
        let mut picture = |name: &str| {
            let path = report.picture(name)?;
            open.pictures.file(&path).ok()
        };
        let (mockup, capture, heatmap) = (
            picture("mockup.png"),
            picture("capture.png"),
            picture("heatmap.png"),
        );
        let Some(mockup) = mockup else {
            let reason = format!("Compare report \"{name}\" has no readable mockup.png.");
            return self.compare_failed(reason, look, cx);
        };
        let (layout, problem) = match layout {
            Some(Ok(layout)) => (Some(layout), None),
            Some(Err(problem)) => (None, Some(problem)),
            None => (None, None),
        };
        let of_layout = layout.as_ref().map(|layout| mockup.width / layout.width);
        let density = report
            .capture_density()
            .or(of_layout)
            .unwrap_or(1.0)
            .max(0.1);
        let arrange = match self.compare.arrange {
            Arrange::Overlay if capture.is_none() => Arrange::Side,
            Arrange::Heatmap if heatmap.is_none() => Arrange::Side,
            arrange => arrange,
        };
        let units = |picture: &Picture| (picture.width / density, picture.height / density);
        let size = units(&mockup);
        let app_left = match arrange {
            Arrange::Side => size.0 + GUTTER / density,
            _ => 0.0,
        };
        let app = capture
            .filter(|_| arrange != Arrange::Heatmap)
            .map(|capture| {
                let (width, height) = units(&capture);
                ([app_left, 0.0, width, height], capture)
            });
        self.compare.extent = match &app {
            Some((rect, _)) if arrange == Arrange::Side => (rect[0] + rect[2], size.1.max(rect[3])),
            _ => size,
        };
        self.look_at(format!("compare {name} {arrange:?}"));
        let camera = self.camera();
        let node = self.editor().and_then(|editor| editor.node.clone());
        let target = layout
            .as_ref()
            .and_then(|layout| Some(layout.root.find(node.as_deref()?)?.rect));
        let finding = active_finding(&report, self.compare.finding, node.as_deref());
        let ink = tone(finding.map_or("", |finding| &finding.severity), look);
        let has = (report.picture("capture.png").is_some(), heatmap.is_some());
        let base = match arrange {
            Arrange::Heatmap => heatmap.unwrap_or(mockup),
            _ => mockup,
        };
        let opacity = if arrange == Arrange::Overlay {
            self.compare.opacity.read(cx).value().end() / 100.0
        } else {
            1.0
        };
        let label = |text: &'static str, x: f64, y: f64| {
            let at = camera.to_view(pt(x, y));
            div()
                .absolute()
                .left(px(at.x as f32))
                .top(px(at.y as f32 + 2.0))
                .text_size(px(11.0))
                .text_color(look.text_2)
                .child(text)
        };
        let mut labels = vec![label(
            match arrange {
                Arrange::Side => "Mockup",
                Arrange::Overlay => "App over mockup",
                Arrange::Heatmap => "Differences",
            },
            0.0,
            size.1,
        )];
        if let Some((rect, _)) = app.as_ref().filter(|_| arrange == Arrange::Side) {
            labels.push(label("App", rect[0], rect[3]));
        }
        let faded = app
            .as_ref()
            .filter(|_| opacity < 1.0)
            .map(|(rect, capture)| {
                // The painter has no opacity for pictures, so this one is an element.
                let at = camera.to_view(pt(rect[0], rect[1]));
                gpui::img(capture.image.clone())
                    .absolute()
                    .left(px(at.x as f32))
                    .top(px(at.y as f32))
                    .w(px((rect[2] * camera.zoom) as f32))
                    .h(px((rect[3] * camera.zoom) as f32))
                    .opacity(opacity)
            });
        let solid = app.clone().filter(|_| faded.is_none());
        let base_rect = [0.0, 0.0, size.0, size.1];
        let pictures = self.measured(cx, move |bounds, window| {
            dots(bounds, look, window);
            let stage = Stage {
                origin: bounds.origin,
                camera,
            };
            stage.picture(&base_rect, &base, window);
            if let Some((rect, capture)) = &solid {
                stage.picture(rect, capture, window);
            }
        });
        let app_rect = app.map(|(rect, _)| rect);
        let marks = canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                let Some(target) = target else { return };
                let stage = Stage {
                    origin: bounds.origin,
                    camera,
                };
                stage.outline(&target, ink, 2.0, window);
                if let Some([left, ..]) = app_rect.filter(|rect| rect[0] > 0.0) {
                    let [x, y, w, h] = target;
                    stage.outline(&[x + left, y, w, h], ink, 2.0, window);
                }
            },
        )
        .absolute()
        .size_full();
        let _ = window;
        let bar = bar(self, arrange, has, cx);
        let zoom = self.render_zoom(camera, cx).into_any_element();
        let cursor = if self.canvas.panning.is_some() {
            CursorStyle::ClosedHand
        } else if self.canvas.space {
            CursorStyle::OpenHand
        } else {
            CursorStyle::Arrow
        };
        let note = (!has.0)
            .then_some("This report has no capture image (structural capture).".to_owned())
            .or(problem);
        div()
            .id("compare-stage")
            .role(Role::Canvas)
            .aria_label(format!("Compare report for {}", report.title()))
            .track_focus(&self.canvas_focus)
            .relative()
            .size_full()
            .overflow_hidden()
            .cursor(cursor)
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_compare_down))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::on_compare_down))
            .on_mouse_move(cx.listener(|shell, event: &MouseMoveEvent, _, cx| {
                shell.pan_to(event.position, cx);
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::end_pan))
            .on_mouse_up(MouseButton::Middle, cx.listener(Self::end_pan))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::end_pan))
            .on_mouse_up_out(MouseButton::Middle, cx.listener(Self::end_pan))
            .on_scroll(cx.listener(Self::on_wheel))
            .on_pinch(cx.listener(Self::on_pinch))
            .child(pictures)
            .children(faded)
            .child(marks)
            .children(labels)
            .child(bar)
            .child(zoom)
            .children(note.map(|note| {
                div()
                    .absolute()
                    .left(px(12.0))
                    .bottom(px(12.0))
                    .text_size(px(12.0))
                    .text_color(look.text_2)
                    .child(note)
            }))
            .into_any_element()
    }

    /// A report that cannot be shown; the others can still be chosen.
    fn compare_failed(&mut self, reason: String, look: Look, cx: &mut Context<Self>) -> AnyElement {
        div()
            .size_full()
            .relative()
            .child(
                div()
                    .absolute()
                    .top(px(48.0))
                    .left(px(0.0))
                    .right(px(0.0))
                    .child(
                        div()
                            .relative()
                            .h(px(60.0))
                            .child(view_message(reason, true, look)),
                    ),
            )
            .child(self.render_compare_bar(Arrange::Side, (false, false), look, cx))
            .into_any_element()
    }

    fn end_pan(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.canvas.panning.take().is_some() {
            cx.notify();
        }
    }

    fn render_compare_bar(
        &self,
        arrange: Arrange,
        has: (bool, bool),
        look: Look,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let reports: Vec<(String, String)> = self
            .editor()
            .map(|editor| {
                let named = |(at, listed): (usize, &crate::project::reports::Listed<Report>)| {
                    let name = listed.read.as_ref().map(Report::name);
                    (at.to_string(), name.unwrap_or(listed.name.clone()))
                };
                editor.reports.iter().enumerate().map(named).collect()
            })
            .unwrap_or_default();
        let at = self.editor().map_or(0, |editor| editor.report);
        let shell = cx.weak_entity();
        let items = choices(&reports, &at.to_string(), move |at, window, cx| {
            let at = at.parse().unwrap_or(0);
            let _ = shell.update(cx, |shell, cx| shell.open_report(at, window, cx));
        });
        let text = reports.get(at).map(|(_, label)| label.clone());
        let arranged = |id: &'static str, text: &'static str, to: Arrange, able: bool| {
            Button::tab(id, text, arrange == to)
                .disabled(!able)
                .on_click(on(cx, move |shell, _, _| shell.compare.arrange = to))
        };
        let share = self.compare.opacity.read(cx).value().end();
        div()
            .id("compare-bar")
            .role(Role::Toolbar)
            .aria_label("Compare mode")
            .occlude()
            .absolute()
            .top(px(10.0))
            .left(px(10.0))
            .flex()
            .items_center()
            .gap(px(2.0))
            .p(px(3.0))
            .bg(look.raised)
            .border_1()
            .border_color(look.border)
            .rounded(RADIUS_LARGE)
            .child(
                Menu::picker("compare-report", "Report", text.unwrap_or_default(), items).roomy(),
            )
            .child(arranged(
                "compare-side",
                "Side by side",
                Arrange::Side,
                true,
            ))
            .child(arranged("compare-over", "Overlay", Arrange::Overlay, has.0))
            .child(arranged("compare-heat", "Heatmap", Arrange::Heatmap, has.1))
            .when(arrange == Arrange::Overlay, |this| {
                this.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .pl(px(8.0))
                        .pr(px(12.0))
                        .child(
                            div()
                                .w(px(34.0))
                                .text_size(px(12.0))
                                .text_color(look.text_2)
                                .child(format!("{share:.0}%")),
                        )
                        .child(
                            div().w(px(120.0)).child(
                                Slider::new(&self.compare.opacity)
                                    .accessibility_label("Capture opacity"),
                            ),
                        ),
                )
            })
    }

    pub fn render_findings(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx);
        let editor = self.editor();
        let Some(report) = editor.and_then(|editor| editor.compared()) else {
            let listed = editor.is_some_and(|editor| !editor.reports.is_empty());
            let text = if listed {
                "Report unavailable"
            } else {
                "No report"
            };
            return div()
                .child(panel_head("Findings", Vec::new(), look))
                .child(quiet(text, look))
                .into_any_element();
        };
        let node = editor.and_then(|editor| editor.node.as_ref());
        let head = |text: String| {
            div()
                .px(px(12.0))
                .pt(px(12.0))
                .pb(px(4.0))
                .text_size(px(12.0))
                .font_weight(FontWeight::SEMIBOLD)
                .child(text)
                .into_any_element()
        };
        let mut rows = Vec::new();
        for (severity, title) in [("error", "Errors"), ("warn", "Warnings"), ("info", "Info")] {
            let found: Vec<(usize, &Finding)> = report
                .findings
                .iter()
                .enumerate()
                .filter(|(_, finding)| finding.severity == severity)
                .collect();
            if found.is_empty() {
                continue;
            }
            rows.push(head(format!("{title} ({})", found.len())));
            for (index, finding) in found {
                let active = match self.compare.finding {
                    Some(picked) => picked == index,
                    None => node.is_some() && finding.node.as_ref() == node,
                };
                rows.push(render_finding(index, finding, active, look, cx));
            }
        }
        if report.findings.is_empty() {
            rows.push(quiet("No findings.", look).into_any_element());
        }
        if !report.notes.is_empty() {
            rows.push(head("Notes".into()));
            rows.extend(
                report
                    .notes
                    .iter()
                    .map(|note| quiet(note.clone(), look).into_any_element()),
            );
        }
        let tone = if report.summary.pass {
            look.pass
        } else {
            look.error
        };
        let state = Some(report.state.as_str()).filter(|state| !state.is_empty());
        let mut about = vec![
            format!("{}@{}", report.screen, state.unwrap_or("default")),
            report.device.clone(),
        ];
        about.extend(report.created.as_deref().map(date_text));
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(panel_head("Findings", Vec::new(), look))
            .child(
                div()
                    .px(px(12.0))
                    .pb(px(6.0))
                    .text_size(px(12.0))
                    .child(
                        div()
                            .text_color(tone)
                            .font_weight(FontWeight::MEDIUM)
                            .child(report.summary_line()),
                    )
                    .child(div().text_color(look.text_2).child(about.join(" \u{b7} "))),
            )
            .child(
                div()
                    .id("findings")
                    .role(Role::List)
                    .aria_label("Findings")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .pb(px(16.0))
                    .children(rows),
            )
            .into_any_element()
    }
}

fn render_finding(
    index: usize,
    finding: &Finding,
    active: bool,
    look: Look,
    cx: &mut Context<Shell>,
) -> AnyElement {
    let expected = finding_value(&finding.expected, finding.token_expected.as_deref());
    let actual = finding_value(&finding.actual, finding.token_actual.as_deref());
    let line = |name: &'static str, value: String| {
        div()
            .flex()
            .gap(px(6.0))
            .child(
                div()
                    .flex_none()
                    .w(px(48.0))
                    .text_color(look.text_2)
                    .child(name),
            )
            .child(mono(value).flex_1().min_w_0())
    };
    let node = finding.node.clone();
    let about = node.clone();
    div()
        .id(("finding", index))
        .role(Role::ListItem)
        .aria_label(format!(
            "{} {}",
            finding.kind,
            node.clone().unwrap_or_default()
        ))
        .aria_selected(active)
        .tab_index(0)
        .mx(px(6.0))
        .p(px(6.0))
        .rounded(RADIUS)
        .border_1()
        .border_color(look.app.opacity(0.0))
        .focus_visible(|style| style.border_color(look.ring))
        .cursor_pointer()
        .text_size(px(12.0))
        .when(active, |this| this.bg(look.active))
        .when(!active, |this| this.hover(|style| style.bg(look.hover)))
        .on_click(cx.listener(move |shell, _, _, cx| {
            shell.change(cx, |editor| editor.select(about.as_deref()));
            shell.compare.finding = Some(index);
        }))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(
                    div()
                        .flex_none()
                        .size(px(6.0))
                        .rounded_full()
                        .bg(tone(&finding.severity, look)),
                )
                .child(
                    div()
                        .flex_none()
                        .font_weight(FontWeight::MEDIUM)
                        .child(finding.kind.clone()),
                )
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_color(look.text_2)
                        .child(mono(node.unwrap_or_default())),
                ),
        )
        .child(line("Mockup", expected))
        .child(line("App", actual))
        .when(!finding.hint.is_empty(), |this| {
            this.child(
                div()
                    .w_full()
                    .min_w_0()
                    .pt(px(2.0))
                    .text_color(look.text_2)
                    .child(finding.hint.clone()),
            )
        })
        .into_any_element()
}
