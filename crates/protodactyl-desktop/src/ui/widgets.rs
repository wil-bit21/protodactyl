use super::icons::icon;
use super::theme::{Look, MONO_FONT, RADIUS, ROW, look};
use gpui::prelude::*;
use gpui::{
    AnyElement, App, ClickEvent, ElementId, FontWeight, Hsla, Pixels, Role, SharedString, Window,
    div, px,
};
use gpui_component::tooltip::Tooltip;
use std::rc::Rc;

pub type Act = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Ghost,
    Outline,
    Primary,
    Tab,
}

/// Every button of the app: text, an icon, or both.
#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    name: SharedString,
    text: bool,
    icon: Option<&'static str>,
    kind: Kind,
    height: Pixels,
    active: bool,
    disabled: bool,
    wide: bool,
    shy: bool,
    tone: Option<Hsla>,
    hint: Option<SharedString>,
    act: Option<Act>,
}

impl Button {
    pub fn new(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Button {
        Button {
            id: id.into(),
            name: text.into(),
            text: true,
            icon: None,
            kind: Kind::Ghost,
            height: ROW,
            active: false,
            disabled: false,
            wide: false,
            shy: false,
            tone: None,
            hint: None,
            act: None,
        }
    }

    /// Only an icon; the name is read out and shown as a tooltip.
    pub fn icon(
        id: impl Into<ElementId>,
        icon: &'static str,
        name: impl Into<SharedString>,
    ) -> Button {
        Button {
            text: false,
            icon: Some(icon),
            ..Button::new(id, name)
        }
    }

    pub fn tab(id: impl Into<ElementId>, text: impl Into<SharedString>, active: bool) -> Button {
        Button {
            kind: Kind::Tab,
            height: px(26.0),
            active,
            ..Button::new(id, text)
        }
    }

    /// Leaves only the icon; the name stays as a hint.
    pub fn icon_only(mut self, icon_only: bool) -> Button {
        self.text = !icon_only;
        self
    }

    pub fn with_icon(mut self, icon: &'static str) -> Button {
        self.icon = Some(icon);
        self
    }

    pub fn primary(mut self) -> Button {
        self.kind = Kind::Primary;
        self
    }

    pub fn outline(mut self) -> Button {
        self.kind = Kind::Outline;
        self
    }

    pub fn small(mut self) -> Button {
        self.height = px(24.0);
        self
    }

    pub fn active(mut self, active: bool) -> Button {
        self.active = active;
        self
    }

    /// A tool that is in hand.
    pub fn armed(mut self, armed: bool) -> Button {
        if armed {
            self.kind = Kind::Primary;
        }
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Button {
        self.disabled = disabled;
        self
    }

    pub fn wide(mut self) -> Button {
        self.wide = true;
        self
    }

    /// Only seen while its row is pointed at or it has the keyboard.
    pub fn shy(mut self) -> Button {
        self.shy = true;
        self
    }

    pub fn tone(mut self, tone: Hsla) -> Button {
        self.tone = Some(tone);
        self
    }

    pub fn hint(mut self, hint: impl Into<SharedString>) -> Button {
        self.hint = Some(hint.into());
        self
    }

    pub fn on_click(mut self, act: impl Fn(&mut Window, &mut App) + 'static) -> Button {
        self.act = Some(Rc::new(act));
        self
    }
}

impl RenderOnce for Button {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let look = look(cx);
        let (fill, over, pressed, ink, line) = match self.kind {
            Kind::Primary => (
                look.primary,
                look.primary.opacity(0.88),
                look.primary.opacity(0.78),
                look.primary_text,
                look.primary,
            ),
            Kind::Outline => (
                look.raised,
                look.hover,
                look.active,
                look.text,
                look.border_strong,
            ),
            Kind::Ghost | Kind::Tab => {
                let ink = if self.active { look.text } else { look.text_2 };
                let clear = look.app.opacity(0.0);
                let fill = match (self.active, self.shy) {
                    (true, _) => look.active,
                    // It lies over what the row says.
                    (false, true) => look.raised,
                    (false, false) => clear,
                };
                (fill, look.hover, look.active, ink, clear)
            }
        };
        let ink = if self.disabled {
            look.text_3
        } else {
            self.tone.unwrap_or(ink)
        };
        let hint = self.hint.or((!self.text).then(|| self.name.clone()));
        let square = !self.text;
        let is_tab = self.kind == Kind::Tab;
        let selected = self.active;
        div()
            .id(self.id)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .h(self.height)
            .when(square, |this| this.w(self.height))
            .when(!square, |this| this.px(px(8.0)))
            .when(self.wide, |this| this.w_full())
            .when(self.shy, |this| {
                this.opacity(0.0)
                    .group_hover("field", |style| style.opacity(1.0))
            })
            .rounded(RADIUS)
            .border_1()
            .border_color(line)
            .bg(fill)
            .text_size(px(13.0))
            .text_color(ink)
            .whitespace_nowrap()
            .when(is_tab || self.kind == Kind::Primary, |this| {
                this.font_weight(FontWeight::MEDIUM)
            })
            .role(if is_tab { Role::Tab } else { Role::Button })
            .aria_label(self.name.clone())
            .when(is_tab, |this| this.aria_selected(selected))
            .when_some(hint, |this, hint| {
                this.tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx))
            })
            .when(!self.disabled, |this| {
                this.tab_index(0)
                    .cursor_pointer()
                    .focus_visible(|style| style.border_color(look.ring).opacity(1.0))
                    .when(!selected || self.kind != Kind::Ghost && !is_tab, |this| {
                        this.hover(|style| style.bg(over))
                    })
                    .active(|style| style.bg(pressed))
            })
            .when_some(self.act.filter(|_| !self.disabled), |this, act| {
                this.on_click(move |_: &ClickEvent, window, cx| act(window, cx))
            })
            .when_some(self.icon, |this, name| {
                this.child(icon(name, if self.text { 14.0 } else { 16.0 }, ink))
            })
            .when(self.text, |this| {
                this.child(div().truncate().child(self.name.clone()))
            })
    }
}

pub fn panel_head(
    title: impl Into<SharedString>,
    actions: Vec<AnyElement>,
    look: Look,
) -> gpui::Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_between()
        .h(px(36.0))
        .pl(px(12.0))
        .pr(px(8.0))
        .child(
            div()
                .text_size(px(12.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(look.text)
                .child(title.into()),
        )
        .child(div().flex().gap(px(2.0)).children(actions))
}

pub fn quiet(text: impl Into<SharedString>, look: Look) -> gpui::Div {
    div()
        .px(px(12.0))
        .py(px(4.0))
        .text_size(px(12.0))
        .text_color(look.text_2)
        .child(text.into())
}

/// A message in the middle of an empty area.
pub fn centred_note(
    title: impl Into<SharedString>,
    detail: impl Into<SharedString>,
    look: Look,
) -> gpui::Div {
    div()
        .absolute()
        .inset_0()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(4.0))
        .child(
            div()
                .font_weight(FontWeight::MEDIUM)
                .text_color(look.text)
                .child(title.into()),
        )
        .child(
            div()
                .max_w(px(420.0))
                .text_center()
                .text_size(px(12.0))
                .text_color(look.text_2)
                .child(detail.into()),
        )
}

pub fn hairline(look: Look) -> gpui::Div {
    div().flex_none().h(px(1.0)).w_full().bg(look.border)
}

/// The surface of menus, lists and the palette, which float over the rest.
pub fn floating(look: Look) -> gpui::Div {
    div()
        .bg(look.raised)
        .border_1()
        .border_color(look.border)
        .rounded(super::theme::RADIUS_LARGE)
        .shadow(vec![gpui::BoxShadow {
            color: look.shadow,
            offset: gpui::point(px(0.0), px(10.0)),
            blur_radius: px(24.0),
            spread_radius: px(0.0),
            inset: false,
        }])
        .text_color(look.text)
        .text_size(px(13.0))
        .occlude()
}

pub fn mono(text: impl Into<SharedString>) -> gpui::Div {
    div()
        .font_family(MONO_FONT)
        .text_size(px(12.0))
        .child(text.into())
}
