use super::theme::{MONO_FONT, ROW, look};
use gpui::prelude::*;
use gpui::{
    App, ElementId, Entity, Focusable, FontWeight, Global, SharedString, Subscription, TextAlign,
    WeakEntity, Window, div, px,
};
use gpui_component::input::{
    Enter, Escape, Input, InputEvent, InputState, MoveDown, MoveUp, Textarea, TextareaState,
};
use gpui_component::{Sizable, Size};
use std::rc::Rc;

/// Writes the text, or says why it cannot be written.
pub type Commit = Rc<dyn Fn(&str, &mut Window, &mut App) -> Result<(), String>>;
/// The next text for up or down, and whether the step is a big one.
type Step = Rc<dyn Fn(&str, bool, bool) -> Option<String>>;
/// Shows a text without writing it, or takes that back.
type TryOut = Rc<dyn Fn(Option<&str>, &mut Window, &mut App)>;

/// How long the arrow keys may pause before their steps are written as one change.
const STEP_PAUSE: std::time::Duration = std::time::Duration::from_millis(300);

enum Typed {
    Line(Entity<InputState>),
    Lines(Entity<TextareaState>),
}

pub struct FieldState {
    input: Typed,
    /// The value the field was last given.
    given: String,
    error: Option<String>,
    commit: Commit,
    done: Option<super::widgets::Act>,
    live: bool,
    submit: Option<super::widgets::Act>,
    try_out: Option<TryOut>,
    trying: bool,
    stepping: Option<gpui::Task<()>>,
    asked: usize,
    _heard: Subscription,
}

/// The field being typed in, so that its text is not lost when the selection moves.
#[derive(Default)]
struct Typing(Option<WeakEntity<FieldState>>);

impl Global for Typing {}

/// Writes what is being typed before something else takes over.
pub fn settle(window: &mut Window, cx: &mut App) {
    let typing = cx
        .try_global::<Typing>()
        .and_then(|typing| typing.0.as_ref()?.upgrade());
    if let Some(field) = typing {
        cx.default_global::<Typing>().0 = None;
        commit(&field, window, cx);
    }
}

/// The text being typed, which whoever asks now has to write.
pub fn hand_over(cx: &mut App) -> Option<String> {
    let field = cx.default_global::<Typing>().0.take()?.upgrade()?;
    let text = text_of(&field, cx);
    field.update(cx, |field, _| field.given = text.clone());
    Some(text)
}

fn text_of(field: &Entity<FieldState>, cx: &App) -> String {
    match &field.read(cx).input {
        Typed::Line(input) => input.read(cx).value().to_string(),
        Typed::Lines(input) => input.read(cx).value().to_string(),
    }
}

fn put(field: &Entity<FieldState>, text: &str, window: &mut Window, cx: &mut App) {
    let text = SharedString::from(text.to_owned());
    match &field.read(cx).input {
        Typed::Line(input) => input
            .clone()
            .update(cx, |input, cx| input.set_value(text, window, cx)),
        Typed::Lines(input) => input
            .clone()
            .update(cx, |input, cx| input.set_value(text, window, cx)),
    }
}

/// Shows what the text would do, once the views above are free.
fn try_out(field: &Entity<FieldState>, window: &mut Window, cx: &mut App) {
    let Some(show) = field.read(cx).try_out.clone() else {
        return;
    };
    let field = field.clone();
    window.defer(cx, move |window, cx| {
        let text = text_of(&field, cx);
        let differs = text != field.read(cx).given;
        if differs || field.read(cx).trying {
            field.update(cx, |field, _| field.trying = differs);
            show(differs.then_some(text.as_str()), window, cx);
        }
    });
}

/// Writing touches the views above, so it waits until they are free.
fn commit(field: &Entity<FieldState>, window: &mut Window, cx: &mut App) {
    field.update(cx, |field, _| field.stepping = None);
    let text = text_of(field, cx);
    if text == field.read(cx).given {
        try_out(field, window, cx);
        field.update(cx, |field, cx| {
            field.error = None;
            cx.notify();
        });
        return;
    }
    let write = field.read(cx).commit.clone();
    let field = field.clone();
    window.defer(cx, move |window, cx| {
        let done = write(&text, window, cx);
        let shown = field.update(cx, |field, _| {
            let trying = std::mem::take(&mut field.trying);
            field.try_out.clone().filter(|_| trying)
        });
        if let Some(show) = shown.filter(|_| done.is_err()) {
            show(None, window, cx);
        }
        field.update(cx, |field, cx| {
            match done {
                Ok(()) => {
                    field.given = text;
                    field.error = None;
                }
                Err(reason) => field.error = Some(reason),
            }
            cx.notify();
        });
    });
}

fn heard(
    field: &mut FieldState,
    event: &InputEvent,
    window: &mut Window,
    cx: &mut gpui::Context<FieldState>,
) {
    let this = cx.entity();
    match event {
        InputEvent::Change if field.live => {
            window.defer(cx, move |window, cx| commit(&this, window, cx));
        }
        InputEvent::Change => window.defer(cx, move |window, cx| try_out(&this, window, cx)),
        InputEvent::Focus => cx.default_global::<Typing>().0 = Some(this.downgrade()),
        InputEvent::PressEnter { .. } if matches!(field.input, Typed::Line(_)) => {
            leave(
                this,
                field.submit.clone().or(field.done.clone()),
                window,
                cx,
            );
        }
        InputEvent::Blur => leave(this, field.done.clone(), window, cx),
        _ => {}
    }
}

/// Writes the text, then does what comes after it.
fn leave(
    field: Entity<FieldState>,
    after: Option<super::widgets::Act>,
    window: &mut Window,
    cx: &mut App,
) {
    window.defer(cx, move |window, cx| {
        commit(&field, window, cx);
        if let Some(after) = after {
            window.defer(cx, move |window, cx| after(window, cx));
        }
    });
}

/// How text typed right on the canvas looks, in pixels of the window.
pub struct Lettering {
    pub family: SharedString,
    pub size: f32,
    pub line: f32,
    pub weight: f32,
    pub align: TextAlign,
}

#[derive(IntoElement)]
pub struct Field {
    id: ElementId,
    name: SharedString,
    value: String,
    placeholder: SharedString,
    lines: bool,
    rows: usize,
    /// Set for text on the canvas, with the least height of the field.
    lettering: Option<(Lettering, f32)>,
    mono: bool,
    focused: bool,
    asked: usize,
    prefix: Option<SharedString>,
    step: Option<Step>,
    commit: Commit,
    done: Option<super::widgets::Act>,
    live: bool,
    submit: Option<super::widgets::Act>,
    try_out: Option<TryOut>,
    leaving: Option<super::widgets::Act>,
}

impl Field {
    pub fn new(
        id: impl Into<ElementId>,
        name: impl Into<SharedString>,
        value: impl Into<String>,
        commit: impl Fn(&str, &mut Window, &mut App) -> Result<(), String> + 'static,
    ) -> Field {
        Field {
            id: id.into(),
            name: name.into(),
            value: value.into(),
            placeholder: SharedString::default(),
            lines: false,
            rows: 1,
            lettering: None,
            mono: false,
            focused: false,
            asked: 0,
            prefix: None,
            step: None,
            commit: Rc::new(commit),
            done: None,
            live: false,
            submit: None,
            try_out: None,
            leaving: None,
        }
    }

    /// Shows the text elsewhere while it is typed, and takes that back when nothing is written.
    pub fn trying(mut self, show: impl Fn(Option<&str>, &mut Window, &mut App) + 'static) -> Field {
        self.try_out = Some(Rc::new(show));
        self
    }

    pub fn placeholder(mut self, text: impl Into<SharedString>) -> Field {
        self.placeholder = text.into();
        self
    }

    pub fn lines(mut self, lines: bool) -> Field {
        self.lines = lines;
        self
    }

    /// A long value over several lines, which Enter writes; Shift+Enter starts a new line.
    pub fn rows(mut self, rows: usize) -> Field {
        self.rows = rows;
        self.lines = rows > 1;
        self
    }

    /// Text typed right on the canvas: it wraps like the drawing, and Enter writes it.
    pub fn lettering(mut self, lettering: Lettering, height: f32) -> Field {
        self.lettering = Some((lettering, height));
        self.lines = true;
        self
    }

    pub fn mono(mut self, mono: bool) -> Field {
        self.mono = mono;
        self
    }

    /// Takes the keyboard as soon as it appears, with all of its text selected.
    pub fn focused(mut self) -> Field {
        self.focused = true;
        self
    }

    /// Takes the keyboard again each time this number changes.
    pub fn asked(mut self, asked: usize) -> Field {
        self.asked = asked;
        self
    }

    pub fn prefix(mut self, prefix: impl Into<SharedString>) -> Field {
        self.prefix = Some(prefix.into());
        self
    }

    /// What the up and down keys do to the text.
    pub fn step(mut self, step: impl Fn(&str, bool, bool) -> Option<String> + 'static) -> Field {
        self.step = Some(Rc::new(step));
        self
    }

    /// Runs once the field is left, whether or not it was changed.
    pub fn done(mut self, done: impl Fn(&mut Window, &mut App) + 'static) -> Field {
        self.done = Some(Rc::new(done));
        self
    }

    /// One field of a form: every letter is handed over, and Enter sends the form.
    pub fn in_form(mut self, submit: impl Fn(&mut Window, &mut App) + 'static) -> Field {
        self.live = true;
        self.submit = Some(Rc::new(submit));
        self
    }

    /// Runs when Escape gives up on what was typed.
    pub fn leaving(mut self, leaving: impl Fn(&mut Window, &mut App) + 'static) -> Field {
        self.leaving = Some(Rc::new(leaving));
        self
    }
}

impl RenderOnce for Field {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let look = look(cx);
        let state = window.use_keyed_state(self.id.clone(), cx, |window, cx| {
            let (input, subscription) = if self.lines {
                let input = cx.new(|cx| TextareaState::new(window, cx));
                let subscription =
                    cx.subscribe_in(&input, window, |field, _, event, window, cx| {
                        heard(field, event, window, cx);
                    });
                (Typed::Lines(input), subscription)
            } else {
                let input = cx.new(|cx| InputState::new(window, cx));
                let subscription =
                    cx.subscribe_in(&input, window, |field, _, event, window, cx| {
                        heard(field, event, window, cx);
                    });
                (Typed::Line(input), subscription)
            };
            let mut field = FieldState {
                input,
                given: "\0".into(),
                error: None,
                commit: self.commit.clone(),
                done: None,
                live: self.live,
                submit: None,
                try_out: None,
                trying: false,
                stepping: None,
                asked: self.asked,
                _heard: subscription,
            };
            if self.focused {
                focus(&mut field, window, cx);
                // The input does not say so itself when it starts with the keyboard.
                let this = cx.weak_entity();
                cx.default_global::<Typing>().0 = Some(this);
            }
            field
        });
        state.update(cx, |state, _| {
            state.commit = self.commit;
            state.done = self.done;
            state.submit = self.submit;
            state.try_out = self.try_out;
        });
        if state.read(cx).asked != self.asked {
            state.update(cx, |state, cx| {
                state.asked = self.asked;
                focus(state, window, cx);
            });
        }
        if state.read(cx).given != self.value {
            put(&state, &self.value, window, cx);
            state.update(cx, |state, _| {
                state.given = self.value.clone();
                state.error = None;
            });
            if self.focused {
                window.dispatch_action(Box::new(gpui_component::input::SelectAll), cx);
            }
        }
        match &state.read(cx).input {
            Typed::Line(input) => {
                let text = self.placeholder.clone();
                if input.read(cx).presentation().placeholder() != &text {
                    input
                        .clone()
                        .update(cx, |input, cx| input.set_placeholder(text, window, cx));
                }
            }
            Typed::Lines(_) => {}
        }
        let error = state.read(cx).error.clone();
        let escaped = state.clone();
        let leaving = self.leaving.clone();
        let step_by = |up: bool| {
            let (state, step) = (state.clone(), self.step.clone());
            move |window: &mut Window, cx: &mut App| {
                let Some(step) = &step else { return };
                let big = window.modifiers().shift;
                if let Some(next) = step(&text_of(&state, cx), up, big) {
                    put(&state, &next, window, cx);
                    try_out(&state, window, cx);
                    let later = state.downgrade();
                    let pause = window.spawn(cx, async move |cx| {
                        cx.background_executor().timer(STEP_PAUSE).await;
                        let _ = cx.update(|window, cx| {
                            if let Some(field) = later.upgrade() {
                                commit(&field, window, cx);
                            }
                        });
                    });
                    state.update(cx, |state, _| state.stepping = Some(pause));
                }
                cx.stop_propagation();
            }
        };
        let (up, down) = (step_by(true), step_by(false));
        let has_step = self.step.is_some();
        let bad = error.is_some();
        let focused = match &state.read(cx).input {
            Typed::Line(input) => input.focus_handle(cx).is_focused(window),
            Typed::Lines(input) => input.focus_handle(cx).is_focused(window),
        };
        let size = px(self
            .lettering
            .as_ref()
            .map_or(12.0, |(letters, _)| letters.size));
        let on_canvas = self.lettering.is_some();
        let enter_writes = on_canvas || self.rows > 1;
        let tall = if self.rows > 1 {
            self.rows as f32 * 18.0 + 10.0
        } else {
            58.0
        };
        let entered = state.clone();
        let sends = self.lines && self.live;
        // Fields of several lines have no hint of their own.
        let several = matches!(state.read(cx).input, Typed::Lines(_));
        let hint = (several && !focused && text_of(&state, cx).is_empty())
            .then(|| self.placeholder.clone())
            .filter(|hint| !hint.is_empty());
        let shown = match &state.read(cx).input {
            // `Input::h` only counts for several lines; the style's own height is meant.
            Typed::Line(input) => Styled::h(Input::new(input).aria_label(self.name), ROW)
                .px(px(7.0))
                .py(px(0.0))
                .focus_bordered(false)
                .when(focused, |this| this.border_color(look.ring))
                .text_size(size)
                .when(self.mono, |this| this.font_family(MONO_FONT))
                .when(bad, |this| this.border_color(look.error))
                .when_some(self.prefix, |this, prefix| {
                    this.prefix(
                        div()
                            .text_size(px(11.0))
                            .text_color(look.text_2)
                            .child(prefix),
                    )
                })
                .into_any_element(),
            Typed::Lines(input) => Textarea::new(input)
                .aria_label(self.name)
                .h(px(self.lettering.as_ref().map_or(
                    tall,
                    |(letters, height)| {
                        // Room for one more line than there is.
                        height.max(letters.line) + letters.line
                    },
                )))
                .when(self.mono, |this| this.font_family(MONO_FONT))
                .when(bad, |this| this.border_color(look.error))
                .text_size(size)
                .when_some(self.lettering, |this, (letters, _)| {
                    this.appearance(false)
                        .with_size(Size::XSmall)
                        .font_family(letters.family)
                        .font_weight(FontWeight(letters.weight))
                        .line_height(px(letters.line))
                        .text_align(letters.align)
                })
                .into_any_element(),
        };
        div()
            .id(self.id)
            .relative()
            .flex_1()
            .min_w_0()
            .capture_action(move |_: &Escape, window, cx| {
                let given = escaped.read(cx).given.clone();
                put(&escaped, &given, window, cx);
                try_out(&escaped, window, cx);
                escaped.update(cx, |field, cx| {
                    field.stepping = None;
                    field.error = None;
                    cx.notify();
                });
                window.blur(cx);
                if let Some(leaving) = leaving.clone() {
                    window.defer(cx, move |window, cx| leaving(window, cx));
                }
                cx.stop_propagation();
            })
            .when(enter_writes, |this| {
                this.capture_action(move |enter: &Enter, window, cx| {
                    if enter.shift && !on_canvas {
                        return;
                    }
                    let done = entered.read(cx).done.clone();
                    leave(entered.clone(), done, window, cx);
                    cx.stop_propagation();
                })
            })
            .when(sends, |this| {
                let state = state.clone();
                this.capture_action(move |enter: &Enter, window, cx| {
                    if !enter.secondary {
                        return;
                    }
                    let submit = state.read(cx).submit.clone();
                    leave(state.clone(), submit, window, cx);
                    cx.stop_propagation();
                })
            })
            .when(has_step, |this| {
                this.capture_action(move |_: &MoveUp, window, cx| up(window, cx))
                    .capture_action(move |_: &MoveDown, window, cx| down(window, cx))
            })
            .child(shown)
            .when_some(hint, |this, hint| {
                this.child(
                    div()
                        .absolute()
                        .left(px(if on_canvas { 4.0 } else { 8.0 }))
                        .top(px(if on_canvas { 0.0 } else { 5.0 }))
                        .text_size(size)
                        .text_color(look.text_2)
                        .child(hint),
                )
            })
            .when_some(error, |this, error| {
                this.child(
                    div()
                        .pt(px(4.0))
                        .text_size(px(12.0))
                        .text_color(look.error)
                        .child(error),
                )
            })
    }
}

fn focus(field: &mut FieldState, window: &mut Window, cx: &mut App) {
    match &field.input {
        Typed::Line(input) => input
            .clone()
            .update(cx, |input, cx| input.focus(window, cx)),
        Typed::Lines(input) => input
            .clone()
            .update(cx, |input, cx| input.focus(window, cx)),
    }
}
