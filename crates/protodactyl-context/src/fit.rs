use std::collections::HashMap;

use protodactyl_layout::{LayoutBox, layout_screen};
use protodactyl_model::validate::{DiagCode, Diagnostic, Severity};
use protodactyl_model::{
    Color, DiskAssets, NodeKind, Project, ResolvedNode, ResolvedPaint, ResolvedScreen, ScreenRef,
    ScrollAxis, TextOverflow, resolve_screen,
};
use protodactyl_text::FontSet;

const SLACK: f64 = 1.5;
const TOUCH: f64 = 2.0;
const MIN_CONTRAST: f64 = 2.5;
const OPAQUE: u8 = 230;
const ASCENT: f64 = 0.7;

#[derive(Debug, Clone, Copy, PartialEq)]
struct Rect {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

impl Rect {
    fn of(frame: &LayoutBox) -> Rect {
        Rect {
            left: frame.x,
            top: frame.y,
            right: frame.x + frame.w,
            bottom: frame.y + frame.h,
        }
    }

    fn meet(self, other: Rect) -> Rect {
        Rect {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        }
    }

    fn holds(self, other: Rect) -> bool {
        other.left >= self.left - SLACK
            && other.top >= self.top - SLACK
            && other.right <= self.right + SLACK
            && other.bottom <= self.bottom + SLACK
    }

    fn width(self) -> f64 {
        self.right - self.left
    }

    fn height(self) -> f64 {
        self.bottom - self.top
    }
}

struct Ink {
    id: String,
    text: String,
    rect: Rect,
    order: usize,
}

struct Paint {
    rect: Rect,
    order: usize,
}

#[derive(Clone, Copy)]
struct Around {
    clip: Rect,
    scrolls_x: bool,
    scrolls_y: bool,
    opacity: f64,
    backdrop: Option<Color>,
}

struct Walk<'a> {
    nodes: HashMap<&'a str, &'a ResolvedNode>,
    screen: Rect,
    inks: Vec<Ink>,
    paints: Vec<Paint>,
    order: usize,
    found: Vec<(DiagCode, String, String, &'static str)>,
    off_screen: bool,
}

fn index<'a>(node: &'a ResolvedNode, into: &mut HashMap<&'a str, &'a ResolvedNode>) {
    into.insert(node.id.as_str(), node);
    for child in &node.children {
        index(child, into);
    }
}

fn blend(over: Color, under: Color) -> Color {
    let part = f64::from(over.a) / 255.0;
    let mix = |a: u8, b: u8| (f64::from(a) * part + f64::from(b) * (1.0 - part)).round() as u8;
    Color {
        r: mix(over.r, under.r),
        g: mix(over.g, under.g),
        b: mix(over.b, under.b),
        a: 255,
    }
}

fn luminance(color: Color) -> f64 {
    let part = |value: u8| {
        let value = f64::from(value) / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * part(color.r) + 0.7152 * part(color.g) + 0.0722 * part(color.b)
}

fn contrast(a: Color, b: Color) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn short(text: &str) -> String {
    let head: String = text.chars().take(28).collect();
    if head.len() < text.len() {
        format!("{head}…")
    } else {
        head
    }
}

fn ink_of(frame: &LayoutBox, size: f64) -> Option<Rect> {
    let shaped = frame.text.as_ref()?;
    let lines: Vec<_> = shaped
        .lines
        .iter()
        .filter(|line| !line.glyphs.is_empty())
        .collect();
    let (first, last) = (lines.first()?, lines.last()?);
    let left = lines.iter().map(|l| l.ink_left).fold(f64::MAX, f64::min);
    let right = lines.iter().map(|l| l.ink_right).fold(f64::MIN, f64::max);
    Some(Rect {
        left: frame.x + left,
        top: frame.y + first.baseline - size * ASCENT,
        right: frame.x + right,
        bottom: frame.y + last.baseline,
    })
}

impl Walk<'_> {
    fn text(
        &mut self,
        frame: &LayoutBox,
        node: &ResolvedNode,
        around: Around,
        fonts: &mut FontSet,
    ) {
        let (Some(text), Some(style)) = (node.text.as_deref(), node.text_style.as_ref()) else {
            return;
        };
        let Some(rect) = ink_of(frame, style.font_size) else {
            return;
        };
        let id = frame.id.clone();
        let label = short(text);
        let shortened = node.max_lines.is_some()
            && fonts
                .shape(
                    text,
                    style,
                    Some(frame.w + SLACK),
                    None,
                    TextOverflow::Clip,
                    node.text_align,
                )
                .lines
                .len()
                > frame.text.as_ref().map_or(0, |shaped| shaped.lines.len());
        let beyond = rect.left < self.screen.left - SLACK && !around.scrolls_x
            || rect.right > self.screen.right + SLACK && !around.scrolls_x
            || rect.bottom > self.screen.bottom + SLACK && !around.scrolls_y;
        if beyond {
            if !self.off_screen {
                self.off_screen = true;
                self.found.push((
                    DiagCode::OffScreen,
                    id,
                    format!("\"{label}\" lies outside the screen and nothing scrolls to it"),
                    "put the content in a scroll, or make it smaller",
                ));
            }
            return;
        }
        let own = Rect {
            left: frame.x,
            right: frame.x + frame.w,
            top: f64::MIN,
            bottom: f64::MAX,
        };
        if shortened {
            self.found.push((
                DiagCode::TextCut,
                id.clone(),
                format!("\"{label}\" is cut: it needs more than the room it has"),
                "shorten the text, give it more width, or allow more lines",
            ));
        } else if !around.clip.holds(rect) || !own.holds(rect) {
            self.found.push((
                DiagCode::TextCut,
                id.clone(),
                format!("\"{label}\" does not fit the box around it"),
                "make the box larger, let it hug its content, or shorten the text",
            ));
        }
        if let (Some(ResolvedPaint::Color(color)), Some(backdrop)) = (&node.fill, around.backdrop)
            && around.opacity >= 0.99
        {
            let ratio = contrast(blend(*color, backdrop), backdrop);
            if ratio < MIN_CONTRAST {
                self.found.push((
                    DiagCode::LowContrast,
                    id.clone(),
                    format!("\"{label}\" is hard to read: contrast {ratio:.1} to 1"),
                    "change the color of the text or of what is behind it",
                ));
            }
        }
        self.inks.push(Ink {
            id,
            text: label,
            rect,
            order: self.order,
        });
    }

    fn visit(&mut self, frame: &LayoutBox, around: Around, fonts: &mut FontSet) {
        let Some(node) = self.nodes.get(frame.id.as_str()).copied() else {
            return;
        };
        if !node.visible || node.opacity == 0.0 || frame.offscreen {
            return;
        }
        self.order += 1;
        let mut around = Around {
            opacity: around.opacity * node.opacity,
            ..around
        };
        if node.kind == NodeKind::Text {
            self.text(frame, node, around, fonts);
            return;
        }
        let rect = Rect::of(frame);
        if let Some(fill) = &node.fill
            && node.kind != NodeKind::Icon
            && node.kind != NodeKind::Vector
        {
            match fill {
                ResolvedPaint::Color(color) => {
                    around.backdrop = around.backdrop.map(|under| blend(*color, under));
                    if color.a >= OPAQUE {
                        around.backdrop = Some(Color { a: 255, ..*color });
                        self.paints.push(Paint {
                            rect,
                            order: self.order,
                        });
                    }
                }
                _ => {
                    around.backdrop = None;
                    self.paints.push(Paint {
                        rect,
                        order: self.order,
                    });
                }
            }
        } else if node.kind == NodeKind::Image {
            around.backdrop = None;
            self.paints.push(Paint {
                rect,
                order: self.order,
            });
        }
        if let Some(scroll) = &node.scroll {
            let x = matches!(scroll.axis, ScrollAxis::X | ScrollAxis::Both);
            let y = matches!(scroll.axis, ScrollAxis::Y | ScrollAxis::Both);
            around.scrolls_x |= x;
            around.scrolls_y |= y;
            let mut clip = around.clip.meet(rect);
            if x {
                (clip.left, clip.right) = (f64::MIN, f64::MAX);
            }
            if y {
                (clip.top, clip.bottom) = (f64::MIN, f64::MAX);
            }
            around.clip = clip;
        } else if node.clip {
            around.clip = around.clip.meet(rect);
        }
        for child in &frame.children {
            self.visit(child, around, fonts);
        }
    }

    fn overlaps(&mut self) {
        for (at, later) in self.inks.iter().enumerate() {
            let hit = self.inks[..at].iter().find(|earlier| {
                let shared = earlier.rect.meet(later.rect);
                shared.width() > TOUCH
                    && shared.height() > TOUCH
                    && !self.paints.iter().any(|paint| {
                        paint.order > earlier.order
                            && paint.order < later.order
                            && paint.rect.holds(shared)
                    })
            });
            if let Some(earlier) = hit {
                self.found.push((
                    DiagCode::TextOverlap,
                    later.id.clone(),
                    format!(
                        "\"{}\" is drawn over \"{}\" ({})",
                        later.text, earlier.text, earlier.id
                    ),
                    "move one of them, or put them in a row or column",
                ));
            }
        }
    }
}

fn check(
    screen: &ResolvedScreen,
    fonts: &mut FontSet,
) -> Vec<(DiagCode, String, String, &'static str)> {
    let Ok(layout) = layout_screen(screen, fonts) else {
        return Vec::new();
    };
    let mut nodes = HashMap::new();
    index(&screen.root, &mut nodes);
    let everywhere = Rect {
        left: f64::MIN,
        top: f64::MIN,
        right: f64::MAX,
        bottom: f64::MAX,
    };
    let mut walk = Walk {
        nodes,
        screen: Rect {
            left: 0.0,
            top: f64::MIN,
            right: screen.device.width,
            bottom: screen.device.height,
        },
        inks: Vec::new(),
        paints: Vec::new(),
        order: 0,
        found: Vec::new(),
        off_screen: false,
    };
    let around = Around {
        clip: everywhere,
        scrolls_x: false,
        scrolls_y: false,
        opacity: 1.0,
        backdrop: None,
    };
    walk.visit(&layout.root, around, fonts);
    walk.overlaps();
    walk.found
}

pub fn fit_diagnostics(project: &Project, screens: &[ScreenRef]) -> Vec<Diagnostic> {
    let assets = DiskAssets::new(project.design_dir());
    let Ok(mut fonts) = FontSet::from_project(&project.manifest, &assets) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for screen in screens {
        let Ok(resolved) = resolve_screen(project, screen, None, None) else {
            continue;
        };
        for (code, id, message, hint) in check(&resolved, &mut fonts) {
            out.push(Diagnostic {
                severity: Severity::Warning,
                code,
                file: format!("screens/{}.json", screen.screen),
                at: Some(format!("{screen}/{id}")),
                message,
                hint: Some(hint.to_string()),
                details: None,
            });
        }
    }
    out
}

pub fn certain_fit_diagnostics(project: &Project) -> Vec<Diagnostic> {
    let screens: Vec<ScreenRef> = project
        .screens
        .iter()
        .flat_map(|(id, screen)| {
            std::iter::once(id.clone()).chain(
                screen
                    .states
                    .keys()
                    .map(move |state| format!("{id}@{state}")),
            )
        })
        .filter_map(|name| ScreenRef::parse(&name).ok())
        .collect();
    let mut found = fit_diagnostics(project, &screens);
    found.retain(|item| matches!(item.code, DiagCode::TextOverlap | DiagCode::OffScreen));
    found
}
