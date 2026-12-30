use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use protodactyl_context::{ExportTarget, export_name};
use protodactyl_model::{
    Action, Align, Assets, Color, DiskAssets, EnterMotion, HConstraint, ImageFit, Justify,
    LayoutMode, NodeKind, Project, ResolvedEffect, ResolvedNode, ResolvedPaint, Result, Role,
    ScreenRef, ScrollAxis, SizeSpec, StrokeAlign, TextAlign, TextDecoration, TextOverflow, Trigger,
    VConstraint, resolve_screen,
};
use protodactyl_ops::Op;
use serde_json::{Value, json};

use super::html_motion::{self, Used, slides, staggered};
use crate::cli::WriteFlags;
use crate::commands::common::{Reply, internal, submit, usage};

const BASE_CSS: &str = "*, *::before, *::after { box-sizing: border-box; }\nbody, h1, p { margin: 0; }\nh1 { font-size: inherit; font-weight: inherit; }\na { color: inherit; text-decoration: none; }\nbutton, input { font: inherit; color: inherit; background: none; border: 0; padding: 0; text-align: inherit; }\nbutton { cursor: pointer; }\ninput { min-width: 0; outline: 0; }\ninput::placeholder { color: inherit; opacity: 1; }\nsvg, img { display: block; flex-shrink: 0; }\n";
const STATE_SCRIPT: &str = "<script>\nconst state = new URLSearchParams(location.search).get(\"state\");\nconst other = state && document.querySelector(`template[data-state=\"${state}\"]`);\nif (other) document.querySelector(\"[data-mock-id=root]\").replaceWith(other.content);\n</script>\n";

#[derive(Clone, Copy, PartialEq)]
enum Flow {
    Row,
    Column,
    Grid,
    Free,
}

#[derive(Clone, Copy)]
struct Place<'a> {
    parent: Option<Flow>,
    parent_scrolls: bool,
    instance: Option<(&'a str, &'a str)>,
    enter: Option<EnterMotion>,
    index: usize,
}

struct Page {
    file: String,
    html: String,
}

struct Writer<'a> {
    project: &'a Project,
    assets: DiskAssets,
    files: BTreeMap<String, String>,
    links: BTreeMap<(String, String), String>,
    classes: BTreeMap<(String, String), String>,
    taken: BTreeSet<String>,
    rules: Vec<(String, String)>,
    images: BTreeMap<String, Vec<u8>>,
    screen: String,
    field: bool,
    stylesheet: String,
    single: bool,
    used: Used,
    moves: Option<String>,
}

fn px(value: f64) -> String {
    let rounded = (value * 100.0).round() / 100.0;
    if rounded == 0.0 {
        "0".to_string()
    } else {
        format!("{rounded}px")
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn class_word(text: &str) -> String {
    let mut word: String = text
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    if let Some((stem, number)) = word.rsplit_once('-')
        && !stem.is_empty()
        && !number.is_empty()
        && number.chars().all(|c| c.is_ascii_digit())
    {
        word = stem.to_string();
    }
    if word.chars().next().is_none_or(|c| c.is_ascii_digit()) {
        word.insert_str(0, "n-");
    }
    word
}

fn holds_text(node: &ResolvedNode) -> bool {
    node.visible && (node.kind == NodeKind::Text || node.children.iter().any(holds_text))
}

fn flow_of(node: &ResolvedNode) -> Flow {
    match node.layout.as_ref().map(|layout| layout.mode) {
        Some(LayoutMode::Column) => Flow::Column,
        Some(LayoutMode::Grid) => Flow::Grid,
        Some(LayoutMode::None) => Flow::Free,
        Some(LayoutMode::Row | LayoutMode::Wrap) | None => Flow::Row,
    }
}

fn is_absolute(node: &ResolvedNode, parent: Option<Flow>) -> bool {
    parent == Some(Flow::Free) || node.position.as_ref().is_some_and(|p| p.absolute)
}

fn gradient(stops: &[(f64, Color)]) -> String {
    stops
        .iter()
        .map(|(at, color)| format!("{} {}%", color.to_hex(), (at * 100.0).round()))
        .collect::<Vec<_>>()
        .join(", ")
}

fn shadow(effect: &ResolvedEffect) -> Option<String> {
    match effect {
        ResolvedEffect::DropShadow {
            x,
            y,
            blur,
            spread,
            color,
        } => Some(format!(
            "{} {} {} {} {}",
            px(*x),
            px(*y),
            px(*blur),
            px(*spread),
            color.to_hex()
        )),
        ResolvedEffect::InnerShadow {
            x,
            y,
            blur,
            spread,
            color,
        } => Some(format!(
            "inset {} {} {} {} {}",
            px(*x),
            px(*y),
            px(*blur),
            px(*spread),
            color.to_hex()
        )),
        ResolvedEffect::LayerBlur { .. } | ResolvedEffect::BackgroundBlur { .. } => None,
    }
}

fn image_name(key: &str, bytes: &[u8]) -> String {
    let stem: String = key
        .rsplit('/')
        .next()
        .unwrap_or(key)
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    if stem.contains('.') {
        return stem;
    }
    let extension = match bytes {
        [0x89, b'P', ..] => "png",
        [b'R', b'I', b'F', b'F', ..] => "webp",
        [b'<', ..] => "svg",
        _ => "jpg",
    };
    format!("{stem}.{extension}")
}

impl<'a> Writer<'a> {
    fn token(&self, node: &ResolvedNode, key: &str) -> Option<String> {
        let path = node.tokens.get(key)?;
        let token = self.project.tokens.get(path)?;
        Some(export_name(ExportTarget::Web, path, token.kind))
    }

    fn value(&self, node: &ResolvedNode, key: &str, plain: String) -> String {
        self.token(node, key).unwrap_or(plain)
    }

    fn class(&mut self, candidate: &str, rules: &[(String, String)]) -> Option<String> {
        if rules.is_empty() {
            return None;
        }
        let body: String = rules
            .iter()
            .map(|(property, value)| format!("  {property}: {value};\n"))
            .collect();
        let key = (candidate.to_string(), body.clone());
        if let Some(name) = self.classes.get(&key) {
            return Some(name.clone());
        }
        let scoped = format!("{}-{candidate}", class_word(&self.screen));
        let mut name = candidate.to_string();
        if self.taken.contains(&name) {
            name = scoped.clone();
        }
        let mut number = 2;
        while self.taken.contains(&name) {
            name = format!("{scoped}-{number}");
            number += 1;
        }
        self.taken.insert(name.clone());
        self.classes.insert(key, name.clone());
        self.rules.push((name.clone(), body));
        Some(name)
    }

    fn box_rules(&self, node: &ResolvedNode, place: Place, rules: &mut Vec<(String, String)>) {
        let mut add = |property: &str, value: String| rules.push((property.to_string(), value));
        let flow = flow_of(node);
        let text = node.kind == NodeKind::Text;
        let absolute = is_absolute(node, place.parent);
        let free_children = node
            .children
            .iter()
            .any(|child| child.visible && is_absolute(child, Some(flow)));
        if absolute {
            add("position", "absolute".to_string());
        } else if free_children || slides(node) {
            add("position", "relative".to_string());
        }
        if let Some(layout) = node.layout.as_ref().filter(|_| !text) {
            match flow {
                Flow::Grid => {
                    add("display", "grid".to_string());
                    if let Some(columns) = layout.columns {
                        add("grid-template-columns", format!("repeat({columns}, 1fr)"));
                    }
                }
                Flow::Free => {}
                Flow::Row | Flow::Column => {
                    add("display", "flex".to_string());
                    if flow == Flow::Column {
                        add("flex-direction", "column".to_string());
                    }
                    if layout.mode == LayoutMode::Wrap {
                        add("flex-wrap", "wrap".to_string());
                    }
                }
            }
            if flow != Flow::Free {
                let align = match layout.align {
                    Align::Start => "flex-start",
                    Align::Center => "center",
                    Align::End => "flex-end",
                    Align::Stretch => "stretch",
                };
                add("align-items", align.to_string());
                let justify = match layout.justify {
                    Justify::Start => None,
                    Justify::Center => Some("center"),
                    Justify::End => Some("flex-end"),
                    Justify::SpaceBetween => Some("space-between"),
                    Justify::SpaceAround => Some("space-around"),
                };
                if let Some(justify) = justify {
                    add("justify-content", justify.to_string());
                }
                if layout.gap != 0.0 {
                    add("gap", self.value(node, "layout.gap", px(layout.gap)));
                }
            }
            if layout.padding.iter().any(|side| *side != 0.0) {
                let sides: Vec<String> = (0..4)
                    .map(|side| {
                        self.token(node, "layout.padding")
                            .or_else(|| self.token(node, &format!("layout.padding[{side}]")))
                            .unwrap_or_else(|| px(layout.padding[side]))
                    })
                    .collect();
                let value = if sides.iter().all(|side| *side == sides[0]) {
                    sides[0].clone()
                } else if sides[0] == sides[2] && sides[1] == sides[3] {
                    format!("{} {}", sides[0], sides[1])
                } else {
                    sides.join(" ")
                };
                add("padding", value);
            }
        } else if !text && !node.children.is_empty() {
            add("display", "flex".to_string());
        }
        let root = place.parent.is_none();
        let fixed = |spec: &SizeSpec| matches!(spec, SizeSpec::Px(_));
        let mut grow = false;
        let mut stretch = false;
        for (property, spec, main) in [
            ("width", &node.size.w, Flow::Row),
            ("height", &node.size.h, Flow::Column),
        ] {
            match spec {
                SizeSpec::Px(value) => add(property, px(*value)),
                SizeSpec::Hug => {}
                SizeSpec::Fill if root => add(
                    property,
                    if property == "width" {
                        "100%"
                    } else {
                        "100dvh"
                    }
                    .to_string(),
                ),
                SizeSpec::Fill if absolute => add(property, "100%".to_string()),
                SizeSpec::Fill => match place.parent {
                    Some(Flow::Grid) => {}
                    Some(parent) if parent == main => grow = true,
                    _ => stretch = true,
                },
            }
        }
        if !absolute && !root {
            let main_fixed = match place.parent {
                Some(Flow::Column) => fixed(&node.size.h),
                _ => fixed(&node.size.w),
            };
            if grow {
                add(
                    "flex",
                    if place.parent_scrolls {
                        "1 0 0"
                    } else {
                        "1 1 0"
                    }
                    .to_string(),
                );
            } else if main_fixed || place.parent_scrolls {
                add("flex-shrink", "0".to_string());
            }
            if stretch {
                add("align-self", "stretch".to_string());
            }
        }
        for (property, value) in [
            ("min-width", node.size.min_w),
            ("max-width", node.size.max_w),
            ("min-height", node.size.min_h),
            ("max-height", node.size.max_h),
        ] {
            if let Some(value) = value {
                add(property, px(value));
            }
        }
        if absolute {
            let x = node.position.as_ref().map_or(0.0, |p| p.x);
            let y = node.position.as_ref().map_or(0.0, |p| p.y);
            let horizontal = node.constraints.as_ref().map_or(HConstraint::Left, |c| c.h);
            let vertical = node.constraints.as_ref().map_or(VConstraint::Top, |c| c.v);
            match horizontal {
                HConstraint::Right => add("right", px(x)),
                HConstraint::LeftRight => {
                    add("left", px(x));
                    add("right", px(x));
                }
                HConstraint::Center => {
                    add("left", "0".to_string());
                    add("right", "0".to_string());
                    add("margin-inline", "auto".to_string());
                }
                HConstraint::Scale => add("left", format!("{x}%")),
                HConstraint::Left => add("left", px(x)),
            }
            match vertical {
                VConstraint::Bottom => add("bottom", px(y)),
                VConstraint::TopBottom => {
                    add("top", px(y));
                    add("bottom", px(y));
                }
                VConstraint::Center => {
                    add("top", "0".to_string());
                    add("bottom", "0".to_string());
                    add("margin-block", "auto".to_string());
                }
                VConstraint::Scale => add("top", format!("{y}%")),
                VConstraint::Top => add("top", px(y)),
            }
        }
        if let Some(scroll) = node.scroll.as_ref() {
            let (x, y) = match scroll.axis {
                ScrollAxis::X => ("auto", "hidden"),
                ScrollAxis::Y => ("hidden", "auto"),
                ScrollAxis::Both => ("auto", "auto"),
            };
            add("overflow", format!("{x} {y}"));
            add("scrollbar-width", "none".to_string());
        } else if (node.clip || node.children.iter().any(slides)) && !text {
            add("overflow", "hidden".to_string());
        }
    }

    fn paint_rules(&self, node: &ResolvedNode, rules: &mut Vec<(String, String)>) {
        let mut add = |property: &str, value: String| rules.push((property.to_string(), value));
        let ink = matches!(node.kind, NodeKind::Text | NodeKind::Icon);
        match node.fill.as_ref() {
            Some(ResolvedPaint::Color(color)) => add(
                if ink { "color" } else { "background" },
                self.value(node, "fill", color.to_hex()),
            ),
            Some(ResolvedPaint::Linear { angle, stops }) => add(
                "background",
                format!("linear-gradient({angle}deg, {})", gradient(stops)),
            ),
            Some(ResolvedPaint::Radial { stops }) => {
                add(
                    "background",
                    format!("radial-gradient({})", gradient(stops)),
                );
            }
            Some(ResolvedPaint::Placeholder { .. }) => add(
                "background",
                "color-mix(in srgb, currentColor 12%, transparent)".to_string(),
            ),
            Some(ResolvedPaint::Image { fit, .. } | ResolvedPaint::Photo { fit, .. }) => {
                let fit = match fit {
                    ImageFit::Cover => "cover",
                    ImageFit::Contain => "contain",
                    ImageFit::Fill => "fill",
                };
                add("object-fit", fit.to_string());
            }
            None => {}
        }
        if let Some(stroke) = node.stroke.as_ref() {
            let color = self.value(node, "stroke.color", stroke.color.to_hex());
            let line = if stroke.dash.is_empty() {
                "solid"
            } else {
                "dashed"
            };
            add("outline", format!("{} {line} {color}", px(stroke.width)));
            let offset = match stroke.align {
                StrokeAlign::Inside => -stroke.width,
                StrokeAlign::Center => -stroke.width / 2.0,
                StrokeAlign::Outside => 0.0,
            };
            if offset != 0.0 {
                add("outline-offset", px(offset));
            }
        }
        if node.kind == NodeKind::Ellipse {
            add("border-radius", "50%".to_string());
        } else if node.radius.iter().any(|corner| *corner != 0.0) {
            let value = if node.radius.iter().all(|corner| *corner == node.radius[0]) {
                self.value(node, "radius", px(node.radius[0]))
            } else {
                node.radius.map(px).join(" ")
            };
            add("border-radius", value);
        }
        let shadows: Vec<String> = node.effects.iter().filter_map(shadow).collect();
        if let Some(token) = self.token(node, "effects[0]") {
            add("box-shadow", token);
        } else if !shadows.is_empty() {
            add("box-shadow", shadows.join(", "));
        }
        for effect in &node.effects {
            match effect {
                ResolvedEffect::LayerBlur { radius } => {
                    add("filter", format!("blur({})", px(*radius)));
                }
                ResolvedEffect::BackgroundBlur { radius } => {
                    add("backdrop-filter", format!("blur({})", px(*radius)));
                }
                ResolvedEffect::DropShadow { .. } | ResolvedEffect::InnerShadow { .. } => {}
            }
        }
        if node.opacity < 1.0 {
            add("opacity", format!("{}", node.opacity));
        }
    }

    fn text_rules(&self, node: &ResolvedNode, rules: &mut Vec<(String, String)>) -> Option<String> {
        let mut add = |property: &str, value: String| rules.push((property.to_string(), value));
        let style = node.text_style.as_ref()?;
        let named = self
            .token(node, "textStyle")
            .and_then(|name| name.strip_prefix('.').map(str::to_string));
        if named.is_none() {
            add("font-family", format!("\"{}\"", style.font_family));
            add("font-size", px(style.font_size));
            add("font-weight", style.font_weight.to_string());
            add("line-height", px(style.line_height));
        }
        if node.text.as_deref().unwrap_or_default().is_empty() {
            add("min-height", px(style.line_height));
        }
        if style.letter_spacing != 0.0 {
            add("letter-spacing", px(style.letter_spacing));
        }
        let align = match node.text_align {
            TextAlign::Left => None,
            TextAlign::Center => Some("center"),
            TextAlign::Right => Some("right"),
            TextAlign::Justify => Some("justify"),
        };
        if let Some(align) = align {
            add("text-align", align.to_string());
        }
        match node.text_decoration {
            Some(TextDecoration::Underline) => add("text-decoration", "underline".to_string()),
            Some(TextDecoration::LineThrough) => {
                add("text-decoration", "line-through".to_string());
            }
            None => {}
        }
        match node.max_lines {
            Some(1) => {
                add("white-space", "nowrap".to_string());
                add("overflow", "hidden".to_string());
                if node.overflow == TextOverflow::Ellipsis {
                    add("text-overflow", "ellipsis".to_string());
                }
            }
            Some(lines) => {
                add("display", "-webkit-box".to_string());
                add("-webkit-box-orient", "vertical".to_string());
                add("-webkit-line-clamp", lines.to_string());
                add("overflow", "hidden".to_string());
            }
            None => {}
        }
        named
    }

    fn picture(&mut self, node: &ResolvedNode) -> Option<String> {
        let (key, bytes) = match node.fill.as_ref()? {
            ResolvedPaint::Photo { id, .. } => {
                (id.clone(), protodactyl_photos::bytes(id)?.to_vec())
            }
            ResolvedPaint::Image { src, .. } => (src.clone(), self.assets.read(src)?),
            _ => return None,
        };
        let name = image_name(&key, &bytes);
        self.images.insert(name.clone(), bytes);
        Some(format!("images/{name}"))
    }

    fn icon(&self, node: &ResolvedNode) -> Option<String> {
        let name = node.src.as_deref()?;
        let entry = protodactyl_icons::resolve(name.rsplit(':').next().unwrap_or(name))?;
        let svg = entry.svg();
        let body = svg.split_once('>')?.1.strip_suffix("</svg>")?;
        Some(body.to_string())
    }

    fn node(&mut self, node: &ResolvedNode, place: Place, depth: usize, out: &mut String) {
        if !node.visible {
            return;
        }
        let pad = "  ".repeat(depth);
        let mut rules = Vec::new();
        self.box_rules(node, place, &mut rules);
        self.paint_rules(node, &mut rules);
        let type_class = self.text_rules(node, &mut rules);
        if let Some(animation) = self.used.animation(node, place.enter) {
            rules.push(("animation".to_string(), animation));
        }
        let press = self.used.press(node);
        let instance = match node.component.as_deref() {
            Some(component) => Some((component, node.id.as_str())),
            None => place.instance,
        };
        let candidate = match (node.component.as_deref(), place.instance) {
            (Some(component), _) => class_word(component),
            (None, Some((component, holder))) => {
                let inner = node
                    .id
                    .strip_prefix(holder)
                    .map_or(node.id.as_str(), |rest| rest.trim_start_matches('.'));
                class_word(&format!("{component}-{inner}"))
            }
            (None, None) => class_word(&node.id),
        };
        let own = self.class(&candidate, &rules);
        let classes: Vec<String> = type_class.into_iter().chain(own).chain(press).collect();
        let mut attributes = String::new();
        if !classes.is_empty() {
            attributes.push_str(&format!(" class=\"{}\"", classes.join(" ")));
        }
        attributes.push_str(&format!(" data-mock-id=\"{}\"", escape(&node.id)));
        if place.enter.is_some() {
            attributes.push_str(&format!(" style=\"--i: {}\"", place.index));
        }
        let href = self
            .links
            .get(&(self.screen.clone(), node.id.clone()))
            .cloned();
        let picture = self.picture(node);
        let icon = if node.kind == NodeKind::Icon {
            self.icon(node)
        } else {
            None
        };
        if let Some(body) = icon {
            let open = format!(
                "<svg{attributes} viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\">{body}</svg>"
            );
            match href {
                Some(href) => {
                    out.push_str(&format!("{pad}<a href=\"{}\">{open}</a>\n", escape(&href)))
                }
                None => out.push_str(&format!("{pad}{open}\n")),
            }
            return;
        }
        if let Some(source) = picture.filter(|_| node.children.is_empty()) {
            out.push_str(&format!(
                "{pad}<img{attributes} src=\"{}\" alt=\"{}\">\n",
                escape(&source),
                escape(node.name.as_deref().unwrap_or_default())
            ));
            return;
        }
        let role = match node.role {
            Some(Role::Button) => Some("button"),
            Some(Role::Textfield) => Some("textbox"),
            Some(Role::Image) => Some("img"),
            Some(Role::List) => Some("list"),
            Some(Role::Listitem) => Some("listitem"),
            Some(Role::Switch) => Some("switch"),
            Some(Role::Checkbox) => Some("checkbox"),
            Some(Role::Tab) => Some("tab"),
            Some(Role::Heading | Role::Link | Role::None) | None => None,
        };
        let field = node.role == Some(Role::Textfield) && holds_text(node) && href.is_none();
        let role = role.filter(|_| !field);
        let placeholder = matches!(node.fill, Some(ResolvedPaint::Placeholder { .. }));
        let tag = if href.is_some() {
            attributes.push_str(&format!(" href=\"{}\"", escape(href.as_deref().unwrap())));
            "a"
        } else if node.role == Some(Role::Button) {
            attributes.push_str(" type=\"button\"");
            "button"
        } else if node.role == Some(Role::Heading) && node.kind == NodeKind::Text {
            "h1"
        } else if node.kind == NodeKind::Text {
            "p"
        } else {
            "div"
        };
        if let Some(role) = role
            .or(placeholder.then_some("img"))
            .filter(|_| tag == "a" || tag == "div")
        {
            attributes.push_str(&format!(" role=\"{role}\""));
        }
        if let Some(ResolvedPaint::Placeholder { seed, label, .. }) = node.fill.as_ref() {
            attributes.push_str(&format!(
                " aria-label=\"{}\"",
                escape(label.as_deref().unwrap_or(seed))
            ));
        }
        if node.kind == NodeKind::Text && self.field && href.is_none() {
            self.field = false;
            let hint = node.id.contains("placeholder") || node.id.contains("hint");
            out.push_str(&format!(
                "{pad}<input{attributes} {}=\"{}\">\n",
                if hint { "placeholder" } else { "value" },
                escape(node.text.as_deref().unwrap_or_default())
            ));
            return;
        }
        if node.kind == NodeKind::Text {
            let text = escape(node.text.as_deref().unwrap_or_default()).replace('\n', "<br>");
            out.push_str(&format!("{pad}<{tag}{attributes}>{text}</{tag}>\n"));
            return;
        }
        let children: Vec<&ResolvedNode> = node.children.iter().filter(|c| c.visible).collect();
        if children.is_empty() {
            out.push_str(&format!("{pad}<{tag}{attributes}></{tag}>\n"));
            return;
        }
        out.push_str(&format!("{pad}<{tag}{attributes}>\n"));
        if field {
            self.field = true;
        }
        let inner = Place {
            parent: Some(flow_of(node)),
            parent_scrolls: node.scroll.is_some(),
            instance,
            enter: staggered(node),
            index: 0,
        };
        for (index, child) in children.into_iter().enumerate() {
            self.node(child, Place { index, ..inner }, depth + 1, out);
        }
        if field {
            self.field = false;
        }
        out.push_str(&format!("{pad}</{tag}>\n"));
    }

    fn page(&mut self, id: &str) -> Result<Page> {
        let screen = &self.project.screens[id];
        self.screen = id.to_string();
        let place = Place {
            parent: None,
            parent_scrolls: false,
            instance: None,
            enter: None,
            index: 0,
        };
        let resolved = resolve_screen(self.project, &ScreenRef::parse(id)?, None, None)?;
        let mut body = String::new();
        self.node(&resolved.root, place, 0, &mut body);
        for state in screen.states.keys() {
            let sref = ScreenRef::parse(&format!("{id}@{state}"))?;
            let resolved = resolve_screen(self.project, &sref, None, None)?;
            body.push_str(&format!("<template data-state=\"{}\">\n", escape(state)));
            self.node(&resolved.root, place, 0, &mut body);
            body.push_str("</template>\n");
        }
        if !screen.states.is_empty() {
            body.push_str(STATE_SCRIPT);
        }
        let theme = resolved
            .mode
            .as_deref()
            .map(|mode| format!(" data-theme=\"{}\"", escape(mode)))
            .unwrap_or_default();
        let title = escape(screen.name.as_deref().unwrap_or(id));
        let tokens = match self.single {
            true => "",
            false => "<link rel=\"stylesheet\" href=\"tokens.css\">\n",
        };
        let script = match self.moves {
            Some(_) => format!("<script src=\"{}\"></script>\n", html_motion::SCRIPT),
            None => String::new(),
        };
        let html = format!(
            "<!doctype html>\n<html lang=\"en\"{theme}>\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{title}</title>\n{tokens}<link rel=\"stylesheet\" href=\"{}\">\n{script}</head>\n<body>\n{body}</body>\n</html>\n",
            escape(&self.stylesheet)
        );
        Ok(Page {
            file: self.files[id].clone(),
            html,
        })
    }
}

fn links(
    project: &Project,
    files: &BTreeMap<String, String>,
) -> BTreeMap<(String, String), String> {
    let mut out = BTreeMap::new();
    for link in project.flows.links.iter().filter(|l| l.on == Trigger::Tap) {
        let screen = link.from.screen.as_str();
        let node = link
            .from
            .path
            .iter()
            .map(|id| id.as_str())
            .collect::<Vec<_>>()
            .join(".");
        let target = link.to.as_deref().and_then(|to| files.get(to));
        let href = match link.action {
            Action::Navigate | Action::Overlay => target.cloned(),
            Action::Back | Action::CloseOverlay => {
                let mut from: Vec<&str> = project
                    .flows
                    .links
                    .iter()
                    .filter(|other| {
                        matches!(other.action, Action::Navigate | Action::Overlay)
                            && other.to.as_deref() == Some(screen)
                    })
                    .map(|other| other.from.screen.as_str())
                    .collect();
                from.sort_unstable();
                from.dedup();
                match from.as_slice() {
                    [one] => files.get(*one).cloned(),
                    _ => Some("javascript:history.back()".to_string()),
                }
            }
            Action::OpenUrl => link.url.clone(),
            Action::SetState => files.get(screen).map(|file| match link.state.as_deref() {
                Some(state) if state != "default" => format!("{file}?state={state}"),
                _ => file.clone(),
            }),
        };
        if let Some(href) = href {
            out.insert((screen.to_string(), node), href);
        }
    }
    out
}

fn put(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(internal)?;
    }
    std::fs::write(path, bytes).map_err(internal)
}

pub fn scaffold(
    root: &Path,
    project_arg: Option<PathBuf>,
    project: &Project,
    out: Option<PathBuf>,
    stylesheet: &str,
    single: bool,
    force: bool,
) -> Result<Reply> {
    if project.screens.is_empty() {
        return Err(usage(
            "there is no screen to write a page for",
            "draw one first with: protodactyl sketch <file>",
        ));
    }
    if stylesheet == "tokens.css"
        || !stylesheet.ends_with(".css")
        || stylesheet.contains(['/', '\\'])
    {
        return Err(usage(
            "--stylesheet is a file name that ends with .css, other than tokens.css",
            "for example --stylesheet styles.css",
        ));
    }
    let folder = out.unwrap_or_default();
    if folder.is_absolute() || folder.starts_with("design") {
        return Err(usage(
            "--out is a folder inside the app, outside design/",
            "for example --out web, or leave it out to write to the app's root folder",
        ));
    }
    let start = project
        .flows
        .start
        .clone()
        .filter(|start| project.screens.contains_key(start))
        .or_else(|| project.screens.keys().next().cloned())
        .unwrap_or_default();
    let files: BTreeMap<String, String> = project
        .screens
        .keys()
        .map(|id| {
            let file = if *id == start && !project.screens.contains_key("index") {
                "index.html".to_string()
            } else {
                format!("{id}.html")
            };
            (id.clone(), file)
        })
        .collect();
    let hrefs = links(project, &files);
    let mut writer = Writer {
        project,
        assets: DiskAssets::new(project.design_dir()),
        moves: html_motion::script(project, &files, &hrefs),
        used: Used::default(),
        links: hrefs,
        files,
        classes: BTreeMap::new(),
        taken: BTreeSet::new(),
        rules: Vec::new(),
        images: BTreeMap::new(),
        screen: String::new(),
        field: false,
        stylesheet: stylesheet.to_string(),
        single,
    };
    let ids: Vec<String> = project.screens.keys().cloned().collect();
    let mut pages = Vec::new();
    for id in &ids {
        pages.push(writer.page(id)?);
    }
    let mut css = BASE_CSS.to_string();
    for (name, body) in &writer.rules {
        css.push_str(&format!("\n.{name} {{\n{body}}}\n"));
    }
    css.push_str(&writer.used.css(writer.moves.is_some()));
    let target = root.join(&folder);
    let mut written: Vec<(String, Vec<u8>)> = pages
        .iter()
        .map(|page| (page.file.clone(), page.html.clone().into_bytes()))
        .collect();
    written.push((stylesheet.to_string(), css.into_bytes()));
    if let Some(script) = &writer.moves {
        written.push((html_motion::SCRIPT.to_string(), script.clone().into_bytes()));
    }
    let taken: Vec<&str> = written
        .iter()
        .filter(|(name, bytes)| {
            std::fs::read(target.join(name)).is_ok_and(|found| {
                let merged = single && name == stylesheet && found.ends_with(bytes);
                found != *bytes && !merged
            })
        })
        .map(|(name, _)| name.as_str())
        .collect();
    if !taken.is_empty() && !force {
        return Err(usage(
            format!(
                "{} would be overwritten and differs from the mockup's page",
                taken.join(", ")
            ),
            "pass --force to replace these files, or --out <folder> to write somewhere else",
        ));
    }
    for (name, bytes) in &writer.images {
        written.push((format!("images/{name}"), bytes.clone()));
    }
    for (name, bytes) in &written {
        put(&target.join(name), bytes)?;
    }
    let theme = root.join(folder.join("tokens.css"));
    let kept = std::fs::read(&theme).ok().filter(|_| single);
    crate::commands::token::export_web(project_arg.clone(), theme.clone())?;
    if single {
        let sheet = target.join(stylesheet);
        let mut merged = std::fs::read(&theme).map_err(internal)?;
        merged.push(b'\n');
        merged.extend(std::fs::read(&sheet).map_err(internal)?);
        put(&sheet, &merged)?;
        match kept {
            Some(bytes) => put(&theme, &bytes)?,
            None => std::fs::remove_file(&theme).map_err(internal)?,
        }
    }
    let address = |file: &str| folder.join(file).to_string_lossy().replace('\\', "/");
    let mut names: Vec<String> = written.iter().map(|(name, _)| address(name)).collect();
    let styles = if single {
        format!("{stylesheet} (with the tokens in it)")
    } else {
        names.push(address("tokens.css"));
        format!("{stylesheet}, tokens.css")
    };
    let styles = match writer.moves {
        Some(_) => format!("{styles}, {}", html_motion::SCRIPT),
        None => styles,
    };
    let text = format!(
        "wrote {} pages from the mockup: {}\nalso wrote {styles} and the fonts. Every element carries its data-mock-id.\nfonts and pictures are local files, so the pages make no outside request. open a state with ?state=<name>. Check the pages with: protodactyl compare --all --target web",
        pages.len(),
        pages
            .iter()
            .map(|page| address(&page.file))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let mut set = BTreeMap::new();
    for id in &ids {
        let file = address(&writer.files[id]);
        for state in project.screens[id].states.keys() {
            set.insert(
                format!("capture.web.{id}@{state}"),
                Value::String(format!("{file}?state={state}")),
            );
        }
        set.insert(format!("capture.web.{id}"), Value::String(file));
    }
    if !force {
        set.retain(|key, _| {
            let screen = key.trim_start_matches("capture.web.");
            !project.manifest.capture.web.contains_key(screen)
        });
    }
    if set.is_empty() {
        return Ok(Reply::new(json!({"files": names}), text));
    }
    submit(
        project_arg,
        vec![Op::ManifestSet { set }],
        &WriteFlags {
            dry_run: false,
            expect_rev: None,
        },
        None,
    )?;
    Ok(Reply::new(json!({"files": names}), text))
}
