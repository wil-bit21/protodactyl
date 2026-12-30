use std::collections::{BTreeMap, BTreeSet};

use protodactyl_model::motion_text::{parse_enter, parse_loop, parse_press, parse_transition};
use protodactyl_model::path::{apply_set, parse_cli_value};
use protodactyl_model::schema::FileKind;
use protodactyl_model::suggest::closest;
use protodactyl_model::{
    Action, Align, Component, Edge, ErrorCode, LayoutMode, Node, NodeAddress, NodeId, NodeKind,
    Padding, Platform, Project, PropDef, PropType, ProtodactylError, Result, Screen, SizeValue,
    State, TokenType, Trigger, icon_exists, suggest_icon,
};
use protodactyl_model::{Override, OverrideOp};
use serde_json::{Value, json};

use crate::op::Op;
use crate::snippets::{self, ParamKind};

mod line;

use line::{Line, Word, read};

const HELP: &str = "run protodactyl guide --topic sketch for the notation";
const SELF_PADDED: [&str; 3] = ["search-bar", "chip-row", "card"];
const TOP_AWARE: [&str; 5] = ["app-bar", "large-title", "status-pad", "nav-bar", "img"];
const BUILT_IN: [&str; 15] = [
    "col", "row", "grid", "stack", "wrap", "scroll", "bar", "box", "circle", "divider", "spacer",
    "text", "icon", "img", "btn",
];
const FLAGS: [&str; 11] = [
    "fill",
    "hug",
    "grow",
    "center",
    "muted",
    "scroll",
    "clip",
    "hidden",
    "show",
    "strike",
    "underline",
];
const KEYS: [&str; 33] = [
    "w", "h", "minw", "maxw", "minh", "maxh", "pad", "gap", "align", "justify", "cols", "bg",
    "color", "r", "shadow", "border", "opacity", "scroll", "safe", "lines", "role", "src", "text",
    "style", "abs", "mode", "note", "icon", "fit", "name", "enter", "loop", "press",
];
const INSIDE_ONLY: [&str; 13] = [
    "color", "pad", "gap", "align", "justify", "cols", "mode", "lines", "text", "style", "src",
    "scroll", "safe",
];
type KitRole = (&'static str, &'static str, &'static str, bool, [f64; 2]);
const KIT_ROLES: [KitRole; 4] = [
    (
        "color.primary-container",
        "#EADDFF",
        "#4F378B",
        true,
        [0.82, 0.6],
    ),
    (
        "color.secondary-container",
        "#E8DEF8",
        "#4A4458",
        true,
        [0.86, 0.68],
    ),
    (
        "color.on-primary-container",
        "#21005D",
        "#EADDFF",
        false,
        [0.7, 0.82],
    ),
    (
        "color.on-secondary-container",
        "#1D192B",
        "#E8DEF8",
        false,
        [0.78, 0.86],
    ),
];
const MOST_IDS: usize = 40;
const PAGE_HEIGHT: f64 = 400.0;
const UNSAID: [&str; 4] = ["helper", "subtitle", "meta", "placeholder"];
const KIND_NAMES: [[&str; 2]; 2] = [["tinted", "tonal"], ["plain", "text"]];
const MAX_SLUG_WORDS: usize = 4;

#[derive(Debug)]
pub struct Sketch {
    pub ops: Vec<Op>,
    pub edited: Vec<String>,
}

fn invalid(message: impl Into<String>) -> ProtodactylError {
    ProtodactylError::new(ErrorCode::InvalidValue, message).with_hint(HELP)
}

fn at(line: &Line, mut error: ProtodactylError) -> ProtodactylError {
    error.message = format!("line {}: {}", line.number, error.message);
    error
}

fn unknown<'a>(
    what: &str,
    found: &str,
    known: impl Iterator<Item = &'a str> + Clone,
) -> ProtodactylError {
    let list = known.clone().collect::<Vec<_>>().join(", ");
    let hint = match closest(found, known) {
        Some(near) => format!("did you mean {near:?}? choices: {list}"),
        None => format!("choices: {list}"),
    };
    invalid(format!("unknown {what} {found:?}")).with_hint(hint)
}

fn slug(text: &str) -> String {
    let lower = text.to_lowercase();
    lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty())
        .take(MAX_SLUG_WORDS)
        .collect::<Vec<_>>()
        .join("-")
}

#[derive(Clone, Copy, Default)]
struct Place {
    row: bool,
    centered: bool,
    padded: bool,
}

impl Place {
    fn inside(self, node: &Node) -> Place {
        let layout = node.layout.as_ref();
        let sides = match layout.and_then(|l| l.padding.as_ref()) {
            Some(Padding::All(dim)) => json!(dim) != json!(0),
            Some(Padding::Sides(sides)) => json!(sides[1]) != json!(0),
            None => false,
        };
        Place {
            row: layout.is_some_and(|l| matches!(l.mode, LayoutMode::Row | LayoutMode::Wrap)),
            centered: layout.is_some_and(|l| l.align == Some(Align::Center)),
            padded: self.padded || sides,
        }
    }
}

fn place_in(root: &Node, id: &str) -> Option<Place> {
    fn walk(node: &Node, id: &str, outer: Place) -> Option<Place> {
        let here = outer.inside(node);
        if node.id.as_str() == id {
            return Some(here);
        }
        node.children.iter().find_map(|child| walk(child, id, here))
    }
    walk(root, id, Place::default())
}

#[derive(Default)]
struct Scope {
    used: BTreeSet<String>,
    reserved: BTreeSet<String>,
    links: Vec<(String, Vec<Word>, usize)>,
    props: Option<BTreeMap<String, PropType>>,
}

impl Scope {
    fn claim(&mut self, wanted: &str, explicit: bool) -> Result<String> {
        let free = explicit || !self.reserved.contains(wanted);
        if free && self.used.insert(wanted.to_string()) {
            return Ok(wanted.to_string());
        }
        if explicit {
            return Err(ProtodactylError::new(
                ErrorCode::DuplicateId,
                format!("the id {wanted:?} is already used here"),
            )
            .with_hint("give this element another id, for example with -2 at the end"));
        }
        let mut number = 2;
        loop {
            let next = format!("{wanted}-{number}");
            if !self.reserved.contains(&next) && self.used.insert(next.clone()) {
                return Ok(next);
            }
            number += 1;
        }
    }

    fn text(&mut self, raw: &str, kind: PropType) -> String {
        let Some(props) = &mut self.props else {
            return raw.to_string();
        };
        let mut out = String::new();
        let mut rest = raw;
        while let Some(start) = rest.find('$') {
            let (before, after) = rest.split_at(start);
            out.push_str(before);
            let name: String = after[1..]
                .chars()
                .take_while(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '-')
                .collect();
            let name = name.trim_end_matches('-');
            if !name.starts_with(|c: char| c.is_ascii_lowercase()) {
                out.push('$');
                rest = &after[1..];
                continue;
            }
            out.push_str(&format!("{{props.{name}}}"));
            props.insert(name.to_string(), kind);
            rest = &after[1 + name.len()..];
        }
        out.push_str(rest);
        out
    }
}

#[derive(Clone, Copy, PartialEq)]
enum PropUse {
    Text,
    Icon,
    Image,
    Color,
}

fn prop_order(component: &Component) -> Vec<(String, PropUse)> {
    let mut order: Vec<(String, PropUse)> = Vec::new();
    let mut note = |text: &str, role: PropUse| {
        let mut rest = text;
        while let Some(start) = rest.find("{props.") {
            let after = &rest[start + 7..];
            let Some(end) = after.find('}') else { break };
            let name = &after[..end];
            if component.props.contains_key(name) && !order.iter().any(|(known, _)| known == name) {
                order.push((name.to_string(), role));
            }
            rest = &after[end..];
        }
    };
    for node in component.base.walk() {
        if let Some(text) = &node.text {
            note(text, PropUse::Text);
        }
        if let Some(src) = &node.src {
            let role = if node.r#type == NodeKind::Image {
                PropUse::Image
            } else {
                PropUse::Icon
            };
            note(src, role);
        }
        let painted = [
            node.fill.as_ref().map(|fill| json!(fill)),
            node.stroke.as_ref().map(|stroke| json!(stroke.color)),
        ];
        for color in painted.iter().flatten().filter_map(Value::as_str) {
            note(color, PropUse::Color);
        }
        for value in node.props.values().filter_map(Value::as_str) {
            note(value, PropUse::Text);
        }
    }
    order
}

fn variant_value(allowed: &[Value], raw: &str) -> Value {
    let value = parse_cli_value(raw);
    if allowed.contains(&value) {
        return value;
    }
    KIND_NAMES
        .iter()
        .filter(|names| names.contains(&raw))
        .flatten()
        .map(|name| json!(name))
        .find(|name| allowed.contains(name))
        .unwrap_or(value)
}

pub fn is_ready_made(node: &Node) -> bool {
    let prefix = format!("{}-", node.id);
    !node.children.is_empty()
        && node.children.iter().all(|child| {
            child
                .id
                .as_str()
                .strip_prefix(&prefix)
                .is_some_and(|rest| rest.parse::<u32>().is_err())
        })
}

fn image_src(word: &str, quoted: bool) -> String {
    if word.starts_with("photo:") || word.starts_with("placeholder:") || word.starts_with("{props.")
    {
        return word.to_string();
    }
    match word.contains(['.', '/']) && !quoted {
        true if word.contains('.') => word.to_string(),
        true => format!("photo:{word}"),
        false => format!("placeholder:{}", slug(word)),
    }
}

struct Sketcher {
    project: Project,
    ops: Vec<Op>,
    screens: BTreeSet<String>,
    components: BTreeSet<String>,
    edited: Vec<String>,
    links: Vec<Op>,
    first: Option<String>,
}

type Pairs = Vec<(String, Value)>;

impl Sketcher {
    fn token(&self, group: &str, word: &str) -> Result<Value> {
        if word.starts_with('{') || word.starts_with('#') {
            return Ok(json!(word));
        }
        let path = format!("{group}.{word}");
        if self.project.tokens.get(&path).is_some() {
            return Ok(json!(format!("{{{path}}}")));
        }
        let prefix = format!("{group}.");
        let names: Vec<&str> = self
            .project
            .tokens
            .entries()
            .keys()
            .filter_map(|key| key.strip_prefix(&prefix))
            .collect();
        Err(unknown(
            &format!("{group} token"),
            word,
            names.iter().copied(),
        ))
    }

    fn dim(&self, group: &str, word: &str) -> Result<Value> {
        match word.parse::<f64>() {
            Ok(_) => Ok(parse_cli_value(word)),
            Err(_) => self.token(group, word),
        }
    }

    fn sides(&self, group: &str, raw: &str) -> Result<Value> {
        let parts = raw
            .split(',')
            .map(|part| self.dim(group, part))
            .collect::<Result<Vec<_>>>()?;
        match parts.as_slice() {
            [one] => Ok(one.clone()),
            [v, h] => Ok(json!([v, h, v, h])),
            [top, h, bottom] => Ok(json!([top, h, bottom, h])),
            [_, _, _, _] => Ok(json!(parts)),
            _ => Err(invalid(format!(
                "{raw:?} needs 1, 2 (vertical, horizontal), 3 (top, horizontal, bottom) or 4 (top, right, bottom, left) values"
            ))),
        }
    }

    fn size(&self, raw: &str) -> Result<Value> {
        match raw {
            "fill" | "hug" => Ok(json!(raw)),
            _ if raw.starts_with('{') || raw.parse::<f64>().is_ok() => Ok(parse_cli_value(raw)),
            _ => Err(invalid(format!(
                "size {raw:?} must be a number, fill or hug"
            ))),
        }
    }

    fn attribute(&self, kind: NodeKind, key: &str, raw: &str, scope: &mut Scope) -> Result<Pairs> {
        let one = |path: &str, value: Value| Ok(vec![(path.to_string(), value)]);
        let text = kind == NodeKind::Text;
        match key {
            "w" | "h" => one(&format!("size.{key}"), self.size(raw)?),
            "minw" | "maxw" | "minh" | "maxh" => one(
                &format!("size.{}{}", &key[..3], key[3..].to_uppercase()),
                self.dim("space", raw)?,
            ),
            "pad" => one("layout.padding", self.sides("space", raw)?),
            "gap" => one("layout.gap", self.dim("space", raw)?),
            "align" if text => {
                let side = match raw {
                    "start" => "left",
                    "end" => "right",
                    side => side,
                };
                one("align", json!(side))
            }
            "align" => one("layout.align", json!(raw)),
            "justify" => {
                let value = match raw {
                    "between" => "space-between",
                    "around" => "space-around",
                    other => other,
                };
                one("layout.justify", json!(value))
            }
            "cols" => one("layout.columns", parse_cli_value(raw)),
            "mode" => {
                let value = if raw == "col" { "column" } else { raw };
                one("layout.mode", json!(value))
            }
            "bg" | "color" if raw == "none" => one("fill", Value::Null),
            "bg" | "color" if raw.starts_with('$') && scope.props.is_some() => {
                one("fill", json!(scope.text(raw, PropType::Color)))
            }
            "bg" | "color" => one("fill", self.token("color", raw)?),
            "r" => one("radius", self.sides("radius", raw)?),
            "shadow" if raw == "none" => one("effects", json!([])),
            "shadow" => one("effects", json!([self.token("elevation", raw)?])),
            "border" if raw == "none" => one("stroke", Value::Null),
            "border" => {
                let (color, width) = raw.split_once(',').unwrap_or((raw, "1"));
                one(
                    "stroke",
                    json!({"color": self.token("color", color)?, "width": parse_cli_value(width)}),
                )
            }
            "opacity" => one("opacity", parse_cli_value(raw)),
            "scroll" if raw == "none" => one("scroll", Value::Null),
            "scroll" => one("scroll", json!({"axis": raw})),
            "safe" => one("safeArea", json!(raw.split(',').collect::<Vec<_>>())),
            "lines" => Ok(vec![
                ("maxLines".to_string(), parse_cli_value(raw)),
                ("overflow".to_string(), json!("ellipsis")),
            ]),
            "enter" | "loop" if raw == "none" => one(&format!("motion.{key}"), Value::Null),
            "enter" => one("motion.enter", json!(parse_enter(raw)?)),
            "loop" => one("motion.loop", json!(parse_loop(raw)?)),
            "press" => one("motion.press", json!(parse_press(raw)?)),
            "role" => one("role", json!(raw)),
            "fit" => one("fit", json!(raw)),
            "name" => one("name", json!(raw)),
            "note" => one("notes", json!(raw)),
            "text" => one("text", json!(scope.text(raw, PropType::Text))),
            "style" => one("style", self.token("type", raw)?),
            "src" | "icon" if kind == NodeKind::Image => {
                let raw = scope.text(raw, PropType::Text);
                one("src", json!(image_src(&raw, false)))
            }
            "src" | "icon" => one("src", json!(self.icon(raw, scope)?)),
            "abs" => {
                let parts: Vec<&str> = raw.split(',').collect();
                let number = |text: &str| {
                    text.parse::<f64>().map_err(|_| {
                        invalid(format!("abs needs numbers such as 12,8, got {raw:?}"))
                    })
                };
                let [x, y] = parts.as_slice() else {
                    return Err(invalid(format!("abs needs x,y, got {raw:?}")));
                };
                let (left, top) = (number(x)?, number(y)?);
                let anchor = |text: &str, near: &str, far: &str| {
                    json!(if text.starts_with('-') { far } else { near })
                };
                Ok(vec![
                    (
                        "position".to_string(),
                        json!({"x": left.abs(), "y": top.abs(), "absolute": true}),
                    ),
                    (
                        "constraints".to_string(),
                        json!({"h": anchor(x, "left", "right"), "v": anchor(y, "top", "bottom")}),
                    ),
                ])
            }
            _ if key.contains('.') => one(key, parse_cli_value(raw)),
            _ => Err(unknown("attribute", key, KEYS.into_iter())),
        }
    }

    fn icon(&self, raw: &str, scope: &mut Scope) -> Result<String> {
        if raw.starts_with('$') && scope.props.is_some() {
            return Ok(scope.text(raw, PropType::Icon));
        }
        if raw.contains(['.', '/']) || icon_exists(raw) {
            return Ok(raw.to_string());
        }
        let hint = match suggest_icon(raw) {
            Some(near) => format!("did you mean {near:?}? run protodactyl icon search {raw}"),
            None => format!("run protodactyl icon search {raw}"),
        };
        Err(invalid(format!("{raw:?} is not a bundled icon")).with_hint(hint))
    }

    fn flag(&self, kind: NodeKind, word: &str, place: Option<Place>) -> Result<Option<Pairs>> {
        let pair = |path: &str, value: Value| (path.to_string(), value);
        let text = kind == NodeKind::Text;
        if let Some((w, h)) = word.split_once('x')
            && let (Ok(w), Ok(h)) = (self.size(w), self.size(h))
        {
            return Ok(Some(vec![pair("size.w", w), pair("size.h", h)]));
        }
        Ok(Some(match word {
            "fill" => vec![pair("size.w", json!("fill"))],
            "hug" => vec![pair("size.w", json!("hug"))],
            "grow" if place.is_some_and(|p| !p.row) => vec![pair("size.h", json!("fill"))],
            "grow" => vec![pair("size.w", json!("fill"))],
            "center" if text => vec![
                pair("align", json!("center")),
                pair("size.w", json!("fill")),
            ],
            "center" => vec![
                pair("layout.align", json!("center")),
                pair("layout.justify", json!("center")),
            ],
            "muted" => vec![pair("fill", self.token("color", "on-surface-variant")?)],
            "scroll" => vec![pair("scroll", json!({"axis": "y"}))],
            "clip" => vec![pair("clip", json!(true))],
            "hidden" => vec![pair("visible", json!(false))],
            "show" => vec![pair("visible", Value::Null)],
            "strike" => vec![pair("textDecoration", json!("line-through"))],
            "underline" => vec![pair("textDecoration", json!("underline"))],
            _ => return Ok(None),
        }))
    }

    fn component_known(&self, name: &str) -> Option<Component> {
        let wanted = if name == "btn" { "button" } else { name };
        self.project.components.get(wanted).cloned()
    }

    fn fill_instance(
        &self,
        component: &Component,
        words: &[Word],
        place: Option<Place>,
        scope: &mut Scope,
    ) -> Result<Pairs> {
        let order = prop_order(component);
        let of = |wanted: bool| -> Vec<String> {
            order
                .iter()
                .filter(|(_, role)| *role != PropUse::Color)
                .filter(|(_, role)| (*role == PropUse::Text) == wanted)
                .map(|(name, _)| name.clone())
                .collect()
        };
        let (texts, pictures) = (of(true), of(false));
        let (mut text_at, mut picture_at) = (0, 0);
        let mut pairs = Pairs::new();
        for word in words {
            match &word.key {
                Some(key) if component.props.contains_key(key) => {
                    let role = order.iter().find(|(name, _)| name == key).map(|s| s.1);
                    let icon = component.props[key].r#type == PropType::Icon;
                    if component.props[key].r#type == PropType::Color {
                        let value = if word.text.starts_with('$') && scope.props.is_some() {
                            json!(scope.text(&word.text, PropType::Color))
                        } else {
                            self.token("color", &word.text)?
                        };
                        pairs.push((format!("props.{key}"), value));
                        continue;
                    }
                    let value = if role == Some(PropUse::Image) {
                        json!(image_src(
                            &scope.text(&word.text, PropType::Text),
                            word.quoted
                        ))
                    } else if icon {
                        json!(self.icon(&word.text, scope)?)
                    } else if word.quoted || component.props[key].r#type == PropType::Text {
                        json!(scope.text(&word.text, PropType::Text))
                    } else {
                        parse_cli_value(&word.text)
                    };
                    pairs.push((format!("props.{key}"), value));
                }
                Some(key) if component.variants.contains_key(key) => {
                    let value = variant_value(&component.variants[key], &word.text);
                    pairs.push((format!("variant.{key}"), value));
                }
                Some(key) if INSIDE_ONLY.contains(&key.as_str()) => {
                    return Err(invalid(format!(
                        "{key} cannot change on one use of the component {:?}",
                        component.id.as_str()
                    ))
                    .with_hint(format!(
                        "set it inside `edit {}`; one use takes its own texts, w, h, bg, border, r, shadow, opacity, enter, loop and press",
                        component.id
                    )));
                }
                Some(key) => {
                    pairs.extend(self.attribute(NodeKind::Instance, key, &word.text, scope)?);
                }
                None => {
                    if !word.quoted
                        && let Some(found) = self.flag(NodeKind::Instance, &word.text, place)?
                    {
                        pairs.extend(found);
                        continue;
                    }
                    let picture = !word.quoted && picture_at < pictures.len();
                    let (list, taken) = match picture {
                        true => (&pictures, &mut picture_at),
                        false => (&texts, &mut text_at),
                    };
                    let Some(name) = list.get(*taken) else {
                        return Err(invalid(format!(
                            "{} takes these values in order: {}; {:?} is one too many",
                            component.id,
                            texts.join(", "),
                            word.text
                        )));
                    };
                    *taken += 1;
                    let raw = scope.text(&word.text, PropType::Text);
                    let role = order.iter().find(|(known, _)| known == name).map(|s| s.1);
                    let value = match role {
                        Some(PropUse::Image) => image_src(&raw, word.quoted),
                        Some(PropUse::Icon) => self.icon(&raw, scope)?,
                        _ => raw,
                    };
                    pairs.push((format!("props.{name}"), json!(value)));
                }
            }
        }
        Ok(pairs)
    }

    fn snippet(&mut self, name: &str, id: &str, words: &[Word], place: Place) -> Result<Node> {
        let snippet = snippets::get(name)?;
        let order: &[&str] = match name {
            "list-row" => &["title", "subtitle"],
            "card" => &["title", "meta"],
            "text-field" => &["label", "placeholder"],
            "app-bar" | "large-title" | "sheet" => &["title"],
            "search-bar" => &["placeholder"],
            "toast" => &["text"],
            "chip-row" | "tab-bar" => &["items"],
            _ => &[],
        };
        let mut params = BTreeMap::new();
        let mut extra = Pairs::new();
        let mut hide_action = false;
        let mut taken = 0;
        let mut scope = Scope::default();
        for word in words {
            let key = match &word.key {
                Some(key) => key.as_str(),
                None => {
                    if !word.quoted
                        && let Some(found) = self.flag(NodeKind::Frame, &word.text, Some(place))?
                    {
                        extra.extend(found);
                        continue;
                    }
                    let Some(key) = order.get(taken) else {
                        return Err(invalid(format!(
                            "{name} takes {} text values; {:?} is one too many",
                            order.len(),
                            word.text
                        )));
                    };
                    taken += 1;
                    key
                }
            };
            if name == "app-bar" && key == "action" && word.text == "none" {
                hide_action = true;
                continue;
            }
            match snippet.params.get(key) {
                Some(def) if def.kind == ParamKind::List && !word.text.starts_with('[') => {
                    let items: Vec<Value> = word
                        .text
                        .split('|')
                        .map(|item| match item.split_once(':') {
                            Some((icon, label)) if name == "tab-bar" => {
                                json!({"icon": icon, "label": label})
                            }
                            _ => json!(item),
                        })
                        .collect();
                    params.insert(key.to_string(), Value::Array(items));
                }
                Some(def) => {
                    let value = match def.kind {
                        ParamKind::Text => json!(word.text),
                        _ => parse_cli_value(&word.text),
                    };
                    params.insert(key.to_string(), value);
                }
                None => {
                    extra.extend(self.attribute(NodeKind::Frame, key, &word.text, &mut scope)?);
                }
            }
        }
        for key in UNSAID {
            if snippet
                .params
                .get(key)
                .is_some_and(|def| def.kind == ParamKind::Text)
            {
                params.entry(key.to_string()).or_insert(json!(""));
            }
        }
        if name == "app-bar" && !params.contains_key("action") {
            hide_action = true;
        }
        for (path, token) in snippets::missing_tokens(&self.project.tokens, &snippet) {
            self.project.tokens.set(&path, token)?;
        }
        let mut node = snippets::expand(&snippet, id, &params)?;
        if hide_action && let Some(action) = node.find_mut(&format!("{id}-action")) {
            action.visible = Some(false);
        }
        if name == "large-title" {
            extra.insert(0, ("fill".to_string(), Value::Null));
        }
        if place.padded && SELF_PADDED.contains(&name) {
            extra.insert(0, ("layout.padding".to_string(), json!(0)));
        }
        set(&node, extra)
    }

    fn claim_id(
        &self,
        line: &Line,
        name: &str,
        words: &[Word],
        scope: &mut Scope,
    ) -> Result<String> {
        if let Some(id) = &line.id {
            NodeId::new(id)?;
            return scope.claim(id, true);
        }
        let named = [
            "search-bar",
            "chip-row",
            "tab-bar",
            "app-bar",
            "large-title",
        ]
        .contains(&name);
        let text = words
            .iter()
            .find(|word| word.key.is_none() && word.quoted)
            .map(|word| slug(&word.text))
            .filter(|text| !named && !text.is_empty());
        let wanted = text.unwrap_or_else(|| name.to_string());
        scope.claim(&wanted, false)
    }

    fn build(&mut self, line: &Line, place: Place, scope: &mut Scope) -> Result<Node> {
        let mut node = self
            .build_one(line, place, scope)
            .map_err(|error| at(line, error))?;
        if line.children.is_empty() {
            return Ok(node);
        }
        if !matches!(node.r#type, NodeKind::Frame | NodeKind::Group) {
            return Err(at(
                &line.children[0],
                invalid(format!("{} cannot hold other elements", line.head))
                    .with_hint("indent under a col, row, grid, stack, scroll, bar or box"),
            ));
        }
        let inner = place.inside(&node);
        for child in &line.children {
            let child = self.build(child, inner, scope)?;
            node.children.push(child);
        }
        if inner.row && line.children.iter().any(|child| !child.is_button()) {
            for (child, built) in line.children.iter().zip(&mut node.children) {
                if child.is_button() && !child.sets_width() {
                    built.size.get_or_insert_default().w = Some(SizeValue::Hug);
                }
            }
        }
        if node.clip.is_none() && corners_show(&node) {
            node.clip = Some(true);
        }
        Ok(node)
    }

    fn build_one(&mut self, line: &Line, place: Place, scope: &mut Scope) -> Result<Node> {
        let (words, target) = line.split_link();
        let name = line.head.as_str();
        let id = self.claim_id(line, name, &words, scope)?;
        if let Some(target) = target {
            if scope.props.is_some() {
                return Err(invalid("a component cannot hold a link")
                    .with_hint("put -> on the line that uses the component"));
            }
            let from = match name {
                "app-bar" => format!("{id}-leading"),
                _ => id.clone(),
            };
            scope.links.push((from, target, line.number));
        }
        let built_in = BUILT_IN.contains(&name) && name != "btn";
        let inner_title = name == "large-title" && place.padded;
        let name = match inner_title && self.project.tokens.get("type.large-title").is_none() {
            true => "title",
            false => name,
        };
        let snippet = snippets::names().contains(&name) && !inner_title;
        let style = !snippet && self.project.tokens.get(&format!("type.{name}")).is_some();
        if !built_in && !style {
            let own = self.component_known(name);
            if snippet && scope.props.is_some() {
                return Err(invalid(format!(
                    "the ready-made part {name:?} cannot sit in a component"
                ))
                .with_hint("build it from col, row and text"));
            }
            if snippet {
                let node = self.snippet(name, &id, &words, place)?;
                for inner in node.walk().skip(1) {
                    scope.claim(inner.id.as_str(), true)?;
                }
                return Ok(node);
            }
            let Some(component) = own else {
                let names: Vec<String> = self.kinds();
                return Err(unknown("element", name, names.iter().map(String::as_str)));
            };
            let mut pairs = self.fill_instance(&component, &words, Some(place), scope)?;
            if name == "btn" {
                pairs.insert(0, ("size.w".to_string(), json!("fill")));
            }
            pairs.insert(0, ("component".to_string(), json!(component.id)));
            return set(&bare(&id, NodeKind::Instance)?, pairs);
        }
        let mut pairs = Pairs::new();
        let mut push = |path: &str, value: Value| pairs.push((path.to_string(), value));
        let kind = match name {
            "icon" => NodeKind::Icon,
            "img" => NodeKind::Image,
            "divider" => NodeKind::Rect,
            "circle" => NodeKind::Ellipse,
            _ if built_in && name != "text" => NodeKind::Frame,
            _ => NodeKind::Text,
        };
        match kind {
            NodeKind::Frame => {
                let mode = match name {
                    "row" => "row",
                    "grid" => "grid",
                    "wrap" => "wrap",
                    "stack" => "none",
                    _ => "column",
                };
                push("layout.mode", json!(mode));
                match name {
                    "box" => {}
                    "scroll" => {
                        push("size", json!({"w": "fill", "h": "fill"}));
                        push("scroll", json!({"axis": "y"}));
                    }
                    "spacer" if place.row => push("size", json!({"w": "fill", "h": "hug"})),
                    "spacer" => push("size", json!({"w": "fill", "h": "fill"})),
                    _ => push("size", json!({"w": "fill", "h": "hug"})),
                }
                if name == "row" {
                    let page = !place.row
                        && words.iter().any(|word| match word.key.as_deref() {
                            Some("h") => word.text.parse().is_ok_and(|h: f64| h >= PAGE_HEIGHT),
                            None => !word.quoted && word.text == "grow",
                            _ => false,
                        });
                    push(
                        "layout.align",
                        json!(if page { "stretch" } else { "center" }),
                    );
                }
                if name == "bar" {
                    push("layout.padding", json!([12, 16, 12, 16]));
                    push("layout.gap", json!(12));
                    push("safeArea", json!(["bottom"]));
                    push("fill", self.token("color", "surface")?);
                }
            }
            NodeKind::Icon => {
                push("size", json!({"w": 24, "h": 24}));
                push("fill", self.token("color", "on-surface")?);
            }
            NodeKind::Image => {
                push("size", json!({"w": "fill", "h": 160}));
                push("fit", json!("cover"));
            }
            NodeKind::Rect => {
                push("size", json!({"w": "fill", "h": 1}));
                push("fill", self.token("color", "outline-variant")?);
            }
            NodeKind::Text => {
                let style = if name == "text" { "body" } else { name };
                push("style", self.token("type", style)?);
                push("fill", self.token("color", "on-surface")?);
                if !place.row && !place.centered {
                    push("size.w", json!("fill"));
                }
            }
            _ => {}
        }
        let mut named = false;
        for word in &words {
            if let Some(key) = &word.key {
                pairs.extend(self.attribute(kind, key, &word.text, scope)?);
                continue;
            }
            if !word.quoted
                && let Some(found) = self.flag(kind, &word.text, Some(place))?
            {
                pairs.extend(found);
                continue;
            }
            if named {
                return Err(invalid(format!("{:?} is one value too many", word.text))
                    .with_hint(format!("flags: {}", FLAGS.join(", "))));
            }
            let value = match kind {
                NodeKind::Text => ("text", scope.text(&word.text, PropType::Text)),
                NodeKind::Icon => ("src", self.icon(&word.text, scope)?),
                NodeKind::Image => {
                    let raw = scope.text(&word.text, PropType::Text);
                    ("src", image_src(&raw, word.quoted))
                }
                _ => return Err(unknown("flag", &word.text, FLAGS.into_iter())),
            };
            named = true;
            pairs.push((value.0.to_string(), json!(value.1)));
        }
        if !named
            && kind == NodeKind::Image
            && !words.iter().any(|w| w.key.as_deref() == Some("src"))
        {
            pairs.push(("src".to_string(), json!(format!("placeholder:{id}"))));
        }
        let padding = match kind {
            NodeKind::Frame => None,
            _ => pairs
                .iter()
                .position(|(path, _)| path == "layout.padding")
                .map(|index| pairs.remove(index).1),
        };
        let node = set(&bare(&id, kind)?, pairs)?;
        let Some(padding) = padding else {
            return Ok(node);
        };
        let holder = scope.claim(&format!("{id}-pad"), true)?;
        let mut wrapped = set(
            &bare(&holder, NodeKind::Frame)?,
            vec![
                ("layout.mode".to_string(), json!("column")),
                ("layout.padding".to_string(), padding),
                ("size".to_string(), json!({"w": "fill", "h": "hug"})),
            ],
        )?;
        wrapped.children.push(node);
        Ok(wrapped)
    }

    fn kinds(&self) -> Vec<String> {
        BUILT_IN
            .iter()
            .map(|name| name.to_string())
            .chain(
                self.project
                    .tokens
                    .entries()
                    .keys()
                    .filter_map(|key| key.strip_prefix("type."))
                    .map(str::to_string),
            )
            .chain(snippets::names().into_iter().map(str::to_string))
            .chain(self.project.components.keys().cloned())
            .collect()
    }

    fn statement(&mut self, line: &Line) -> Result<()> {
        match line.head.as_str() {
            "screen" => self.screen(line),
            "component" => self.component(line),
            "edit" => self.edit(line),
            "drop" => self.drop(line),
            "start" => {
                self.links.push(Op::FlowStart {
                    screen: self.argument(line, 0)?,
                });
                self.first = None;
                Ok(())
            }
            path if path.contains('.') => self.set_token(line),
            other => Err(unknown(
                "statement",
                other,
                ["screen", "component", "edit", "drop", "start"].into_iter(),
            )
            .with_hint("a line without indentation starts with screen, component, edit, drop, start or a token path such as color.primary")),
        }
    }

    fn argument(&self, line: &Line, index: usize) -> Result<String> {
        line.words
            .iter()
            .filter(|word| word.key.is_none())
            .nth(index)
            .map(|word| word.text.clone())
            .ok_or_else(|| invalid(format!("{} needs a name", line.head)))
    }

    fn set_token(&mut self, line: &Line) -> Result<()> {
        let path = line.head.clone();
        let existing = self.project.tokens.get(&path).map(|token| token.kind);
        let kind = match (existing, path.split('.').next().unwrap_or_default()) {
            (Some(kind), _) => kind,
            (None, "color") => TokenType::Color,
            (None, "space" | "radius") => TokenType::Dimension,
            (None, "type") => TokenType::Typography,
            _ => {
                return Err(
                    invalid(format!("cannot tell the type of the new token {path:?}")).with_hint(
                        "use color., space., radius. or type., or protodactyl token set --type",
                    ),
                );
            }
        };
        let values = line
            .words
            .iter()
            .map(|word| token_value(kind, &word.text))
            .collect::<Result<Vec<_>>>()?;
        let modes = self.project.tokens.modes.clone();
        let per_mode = !modes.is_empty() && (kind == TokenType::Color || values.len() > 1);
        if values.is_empty() || values.len() > 1 && values.len() != modes.len() {
            return Err(invalid(format!(
                "{path} needs one value, or one for each mode ({})",
                modes.join(", ")
            )));
        }
        let mut writes = Vec::new();
        if per_mode {
            for (index, mode) in modes.iter().enumerate() {
                let value = values.get(index).unwrap_or(&values[0]);
                if kind == TokenType::Color {
                    writes.extend(self.tints(&path, mode, value));
                }
                writes.push((path.clone(), value.clone(), Some(mode.clone())));
            }
        } else {
            writes.push((path.clone(), values[0].clone(), None));
        }
        for (path, value, mode) in writes {
            let op = Op::TokenSet {
                path,
                value,
                mode,
                kind: Some(kind),
            };
            crate::apply_ops(&mut self.project, std::slice::from_ref(&op))?;
            self.ops.push(op);
        }
        Ok(())
    }

    fn tints(&self, path: &str, mode: &str, value: &Value) -> Vec<(String, Value, Option<String>)> {
        let tokens = &self.project.tokens;
        let hex = |path: &str| {
            tokens
                .resolve(path, Some(mode))
                .ok()
                .and_then(|value| value.as_str().map(str::to_uppercase))
        };
        let (Some(old), Some(new)) = (hex(path), value.as_str().filter(|new| new.len() == 7))
        else {
            return Vec::new();
        };
        let mut roles = Vec::new();
        if path == "color.primary"
            && let Some(accent) = rgb(new)
        {
            for (name, light, dark, toward, amounts) in KIT_ROLES {
                let (default, amount) = match mode {
                    "dark" => (dark, amounts[1]),
                    _ => (light, amounts[0]),
                };
                if hex(name).as_deref() == Some(default) {
                    let shade = if (mode == "dark") == toward {
                        0.0
                    } else {
                        255.0
                    };
                    let mixed = accent.map(|part| (part + (shade - part) * amount).round() as u8);
                    let [r, g, b] = mixed;
                    roles.push((
                        name.to_string(),
                        json!(format!("#{r:02X}{g:02X}{b:02X}")),
                        Some(mode.to_string()),
                    ));
                }
            }
        }
        let same = tokens
            .entries()
            .iter()
            .filter(|(name, token)| *name != path && token.kind == TokenType::Color)
            .filter_map(|(name, _)| {
                let alpha = hex(name)?.strip_prefix(&old)?.to_string();
                (alpha.len() == 2).then(|| {
                    (
                        name.clone(),
                        json!(format!("{new}{alpha}")),
                        Some(mode.to_string()),
                    )
                })
            });
        roles.extend(same);
        roles
    }

    fn screen(&mut self, line: &Line) -> Result<()> {
        let mut id = None;
        let mut name = None;
        let mut device = None;
        let mut rest = Vec::new();
        for word in &line.words {
            if word.key.is_some() {
                rest.push(word.clone());
            } else if word.quoted {
                name = Some(word.text.clone());
            } else if id.is_none() {
                id = Some(word.text.clone());
            } else if self.project.manifest.device(&word.text).is_some() {
                device = Some(word.text.clone());
            } else if FLAGS.contains(&word.text.as_str()) {
                rest.push(word.clone());
            } else {
                return Err(invalid(format!("unknown device {:?}", word.text))
                    .with_hint("run protodactyl device list"));
            }
        }
        let Some(id) = id else {
            return Err(invalid("screen needs an id, for example: screen home"));
        };
        let old = self.project.screens.get(&id).cloned();
        let page = ["background", "surface"]
            .into_iter()
            .find_map(|name| self.token("color", name).ok());
        let mut pairs: Pairs = vec![
            ("layout.mode".to_string(), json!("column")),
            ("size".to_string(), json!({"w": "fill", "h": "fill"})),
        ];
        if let Some(page) = page {
            pairs.push(("fill".to_string(), page));
        }
        let first = line.children.first().map(|child| child.head.as_str());
        if first.is_some_and(|first| !TOP_AWARE.contains(&first)) {
            pairs.push(("safeArea".to_string(), json!(["top"])));
        }
        let mut scope = Scope {
            reserved: named_ids(&line.children),
            ..Scope::default()
        };
        scope.claim("root", true)?;
        for word in &rest {
            pairs.extend(match &word.key {
                Some(key) => self.attribute(NodeKind::Frame, key, &word.text, &mut scope)?,
                None => self
                    .flag(NodeKind::Frame, &word.text, None)?
                    .unwrap_or_default(),
            });
        }
        let mut root = set(&bare("root", NodeKind::Frame)?, pairs)?;
        let place = Place::default().inside(&root);
        for child in &line.children {
            let node = self.build(child, place, &mut scope)?;
            root.children.push(node);
        }
        let used_device = device
            .as_deref()
            .or(old.as_ref().and_then(|screen| screen.device.as_deref()))
            .unwrap_or(&self.project.manifest.default_device);
        let web = self
            .project
            .manifest
            .device(used_device)
            .is_some_and(|device| device.platform == Platform::Web);
        if web
            && !place.padded
            && let Some(top) = line.children.first()
            && top.head == "large-title"
            && !top
                .words
                .iter()
                .any(|word| word.key.as_deref() == Some("pad"))
        {
            let title = root.children.remove(0);
            let room = json!(["{space.md}", "{space.md}", "{space.sm}", "{space.md}"]);
            let title = set(&title, vec![("layout.padding".to_string(), room)])?;
            root.children.insert(0, title);
        }
        let title = || {
            let spaced = id.replace('-', " ");
            let mut chars = spaced.chars();
            chars
                .next()
                .map(|c| c.to_uppercase().chain(chars).collect::<String>())
        };
        let screen = match old {
            Some(mut screen) => {
                screen.root = root;
                screen.name = name.or(screen.name);
                screen.device = device.or(screen.device);
                screen
            }
            None => Screen {
                schema: "protodactyl/1".to_string(),
                id: NodeId::new(&id)?,
                name: name.or_else(title),
                device,
                mode: None,
                notes: None,
                status_bar: None,
                root,
                states: BTreeMap::new(),
                annotations: Vec::new(),
            },
        };
        self.project.screens.insert(id.clone(), screen);
        self.first.get_or_insert_with(|| id.clone());
        self.changed(&id);
        self.link(&id, scope.links)
    }

    fn changed(&mut self, screen: &str) {
        self.screens.insert(screen.to_string());
    }

    fn link(&mut self, screen: &str, links: Vec<(String, Vec<Word>, usize)>) -> Result<()> {
        for (node, words, number) in links {
            let raw = words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>();
            let (target, written) = match raw.as_slice() {
                [target] => (target, None),
                [target, transition] if *target != "none" => (target, Some(*transition)),
                _ => {
                    return Err(invalid(format!(
                        "line {number}: -> takes one target and at most one transition at the end of the line"
                    ))
                    .with_hint(
                        "for example -> dish, -> dish modal:350, -> back, -> state:empty or -> overlay:cart",
                    ));
                }
            };
            let from = NodeAddress::parse(&format!("{screen}/{node}"))?;
            let on = Trigger::Tap;
            if *target == "none" {
                self.links.push(Op::FlowUnlink { from, on });
                continue;
            }
            let (action, to, url, state) = match target.split_once(':') {
                Some(("overlay", id)) => (Action::Overlay, Some(id.to_string()), None, None),
                Some(("state", name)) => (Action::SetState, None, None, Some(name.to_string())),
                Some(("http" | "https" | "mailto" | "tel", _)) => {
                    (Action::OpenUrl, None, Some(target.to_string()), None)
                }
                _ if *target == "back" => (Action::Back, None, None, None),
                _ if *target == "close" => (Action::CloseOverlay, None, None, None),
                _ => (Action::Navigate, Some(target.to_string()), None, None),
            };
            if written.is_some() && action == Action::OpenUrl {
                return Err(invalid(format!(
                    "line {number}: a link to an address has no transition"
                ))
                .with_hint("remove what follows the address"));
            }
            let usual = match action {
                Action::Navigate => Some("push"),
                Action::SetState => Some("smart"),
                _ => None,
            };
            let transition = written
                .or(usual)
                .map(parse_transition)
                .transpose()
                .map_err(|mut error| {
                    error.message = format!("line {number}: {}", error.message);
                    error
                })?;
            self.links.push(Op::FlowLink {
                from,
                on,
                action,
                to,
                transition,
                position: None,
                url,
                state,
                delay: None,
            });
        }
        Ok(())
    }

    fn component(&mut self, line: &Line) -> Result<()> {
        let id = self.argument(line, 0)?;
        NodeId::new(&id)?;
        let taken = BUILT_IN.contains(&id.as_str())
            || snippets::names().contains(&id.as_str())
            || self.project.tokens.get(&format!("type.{id}")).is_some();
        if taken {
            return Err(invalid(format!("{id:?} is already the name of an element"))
                .with_hint("choose another name, for example dish-card"));
        }
        let [root] = line.children.as_slice() else {
            return Err(invalid(format!(
                "component {id} needs exactly one element indented under it"
            ))
            .with_hint("wrap the parts in one col or row"));
        };
        let mut root = root.clone();
        root.id = Some(id.clone());
        let mut scope = Scope {
            reserved: named_ids(&line.children),
            props: Some(BTreeMap::new()),
            ..Scope::default()
        };
        let base = self.build(&root, Place::default(), &mut scope)?;
        let component = Component {
            schema: "protodactyl/1".to_string(),
            id: NodeId::new(&id)?,
            props: prop_defs(scope.props.unwrap_or_default(), &BTreeMap::new()),
            variants: BTreeMap::new(),
            base,
            variant_rules: Vec::new(),
            slots: Vec::new(),
        };
        self.project.components.insert(id.clone(), component);
        self.components.insert(id);
        Ok(())
    }

    fn edit(&mut self, line: &Line) -> Result<()> {
        let target = self.argument(line, 0)?;
        let (name, state) = match target.split_once('@') {
            Some((name, state)) => (name.to_string(), Some(state.to_string())),
            None => (target.clone(), None),
        };
        if let Some(screen) = self.project.screens.get(&name).cloned() {
            return self.edit_screen(line, screen, state);
        }
        let Some(mut component) = self.project.components.get(&name).cloned() else {
            let known: Vec<&str> = self
                .project
                .screens
                .keys()
                .chain(self.project.components.keys())
                .map(String::as_str)
                .collect();
            return Err(unknown("screen or component", &name, known.iter().copied()));
        };
        let mut scope = Scope {
            used: ids(&component.base),
            reserved: named_ids(&line.children),
            links: Vec::new(),
            props: Some(BTreeMap::new()),
        };
        for step in &line.children {
            let named = by_field(&component.base, step);
            self.step(&mut component.base, &named, &mut scope)
                .map_err(|error| step_error(step, error))?;
        }
        let added = scope.props.unwrap_or_default();
        component.props = prop_defs(added, &component.props);
        let used: BTreeSet<String> = prop_order(&component).into_iter().map(|p| p.0).collect();
        let builtin = !component.variants.is_empty();
        component
            .props
            .retain(|prop, _| builtin || used.contains(prop));
        self.project.components.insert(name.clone(), component);
        self.components.insert(name);
        Ok(())
    }

    fn edit_screen(
        &mut self,
        line: &Line,
        mut screen: Screen,
        state: Option<String>,
    ) -> Result<()> {
        let id = screen.id.to_string();
        let mut used = ids(&screen.root);
        used.extend(screen.state_added_nodes().map(|(_, n)| n.id.to_string()));
        let mut scope = Scope {
            used,
            reserved: named_ids(&line.children),
            ..Scope::default()
        };
        match &state {
            None => {
                for step in &line.children {
                    self.step(&mut screen.root, step, &mut scope)
                        .map_err(|error| step_error(step, error))?;
                }
            }
            Some(state) => {
                let mut overrides = screen
                    .states
                    .get(state)
                    .map(|state| state.overrides.clone())
                    .unwrap_or_default();
                for step in &line.children {
                    self.state_step(&screen, &mut overrides, step, &mut scope)
                        .map_err(|error| step_error(step, error))?;
                }
                let entry = screen.states.entry(state.clone()).or_insert(State {
                    status_bar: None,
                    overrides: Vec::new(),
                });
                entry.overrides = overrides;
                self.edited.push(format!("{id}@{state}"));
            }
        }
        self.project.screens.insert(id.clone(), screen);
        self.changed(&id);
        self.link(&id, scope.links)
    }

    fn changes(
        &self,
        node: &Node,
        place: Option<Place>,
        words: &[Word],
        scope: &mut Scope,
    ) -> Result<Vec<(String, Pairs)>> {
        let id = node.id.to_string();
        if node.r#type == NodeKind::Instance
            && let Some(component) = node
                .component
                .as_ref()
                .and_then(|name| self.project.components.get(name))
        {
            return Ok(vec![(
                id,
                self.fill_instance(component, words, place, scope)?,
            )]);
        }
        let mut own = Pairs::new();
        let mut other = Vec::new();
        for word in words {
            if let Some(key) = &word.key {
                own.extend(self.attribute(node.r#type, key, &word.text, scope)?);
            } else if !word.quoted
                && let Some(found) = self.flag(node.r#type, &word.text, place)?
            {
                own.extend(found);
            } else {
                match node.r#type {
                    NodeKind::Icon => {
                        own.push(("src".to_string(), json!(self.icon(&word.text, scope)?)));
                    }
                    NodeKind::Image => own.push((
                        "src".to_string(),
                        json!(image_src(
                            &scope.text(&word.text, PropType::Text),
                            word.quoted
                        )),
                    )),
                    _ if !word.quoted => {
                        return Err(unknown("flag", &word.text, FLAGS.into_iter()));
                    }
                    _ => {
                        let Some(text) = node.walk().find(|n| n.r#type == NodeKind::Text) else {
                            return Err(invalid(format!("{id:?} holds no text to change")));
                        };
                        let pair = (
                            "text".to_string(),
                            json!(scope.text(&word.text, PropType::Text)),
                        );
                        if text.id == node.id {
                            own.push(pair);
                        } else {
                            other.push((text.id.to_string(), vec![pair]));
                        }
                    }
                }
            }
        }
        if !own.is_empty() {
            other.insert(0, (id, own));
        }
        Ok(other)
    }

    fn step(&mut self, root: &mut Node, line: &Line, scope: &mut Scope) -> Result<()> {
        let (words, target) = line.split_link();
        match line.head.as_str() {
            "~" => {
                let node = find(root, &first_id(&words)?)?.clone();
                let id = node.id.to_string();
                let leaf = !matches!(
                    node.r#type,
                    NodeKind::Frame | NodeKind::Group | NodeKind::Instance
                );
                if leaf && words.iter().any(|word| word.key.as_deref() == Some("pad")) {
                    return Err(invalid(format!("{id:?} is not a container, so it has no padding"))
                        .with_hint(format!(
                            "add a container and move it in: \"+ before {id}\" with \"col#{id}-pad pad=...\" under it, then \"> {id} into {id}-pad\""
                        )));
                }
                let place = parent_place(root, &id);
                for (target, pairs) in self.changes(&node, place, &words[1..], scope)? {
                    if let Some(node) = root.find_mut(&target) {
                        *node = set(node, pairs)?;
                    }
                }
                if let Some(target) = target {
                    scope.links.push((id, target, line.number));
                }
                Ok(())
            }
            "-" => {
                if words.is_empty() {
                    return Err(invalid("- needs the ids to remove"));
                }
                for word in &words {
                    let gone = take(root, &word.text)?.0;
                    for node in gone.walk() {
                        scope.used.remove(node.id.as_str());
                    }
                }
                Ok(())
            }
            "+" => {
                let (parent, mut index) = destination(root, &words)?;
                for child in &line.children {
                    let place = place_in(root, &parent).unwrap_or_default();
                    let node = self.build(child, place, scope)?;
                    insert(root, &parent, index, node)?;
                    index += 1;
                }
                Ok(())
            }
            ">" => {
                let id = first_id(&words)?;
                find(root, &id)?;
                destination(root, &words[1..])?;
                let (node, parent, old) = take(root, &id)?;
                match destination(root, &words[1..]) {
                    Ok((parent, index)) => insert(root, &parent, index, node),
                    Err(error) => {
                        insert(root, &parent, old, node)?;
                        Err(error)
                    }
                }
            }
            "=" => {
                let id = first_id(&words)?;
                let [child] = line.children.as_slice() else {
                    return Err(invalid(format!(
                        "= {id} needs one element indented under it"
                    )));
                };
                let id = find(root, &id)?.id.to_string();
                let outermost = root.id.as_str() == id;
                let place = parent_place(root, &id).unwrap_or_default();
                for node in find(root, &id)?.walk() {
                    scope.used.remove(node.id.as_str());
                }
                let mut child = child.clone();
                if outermost {
                    child.id = Some(id.clone());
                }
                child.id.get_or_insert_with(|| id.clone());
                let node = self.build(&child, place, scope)?;
                if outermost {
                    *root = node;
                    return Ok(());
                }
                let (_, parent, index) = take(root, &id)?;
                insert(root, &parent, index, node)
            }
            _ => Err(bad_step(line)),
        }
    }

    fn state_step(
        &mut self,
        screen: &Screen,
        overrides: &mut Vec<Override>,
        line: &Line,
        scope: &mut Scope,
    ) -> Result<()> {
        let (words, target) = line.split_link();
        match line.head.as_str() {
            "~" => {
                let id = first_id(&words)?;
                let node = match screen.find_state_added(&id) {
                    Some(node) => node.clone(),
                    None => find(&screen.root, &id)?.clone(),
                };
                let place = parent_place(&screen.root, &id);
                for (target, pairs) in self.changes(&node, place, &words[1..], scope)? {
                    let last = overrides
                        .iter()
                        .rposition(|ov| ov.op != OverrideOp::Set || ov.target == target)
                        .filter(|at| overrides[*at].op == OverrideOp::Set);
                    match last {
                        Some(at) => overrides[at].set.extend(pairs),
                        None => overrides.push(Override {
                            op: OverrideOp::Set,
                            target,
                            index: None,
                            node: None,
                            set: pairs.into_iter().collect(),
                        }),
                    }
                }
                if let Some(target) = target {
                    scope.links.push((id, target, line.number));
                }
            }
            "-" => {
                for word in &words {
                    let added = overrides.iter().position(|ov| {
                        ov.node
                            .as_ref()
                            .is_some_and(|node| node.id.as_str() == word.text)
                    });
                    if let Some(at) = added {
                        overrides.remove(at);
                        continue;
                    }
                    find(&screen.root, &word.text)?;
                    overrides.retain(|ov| ov.target != word.text);
                    overrides.push(change(OverrideOp::Remove, &word.text, None, None));
                }
            }
            "+" => {
                let mut current = screen.root.clone();
                for ov in overrides.iter() {
                    if ov.op == OverrideOp::Remove {
                        let _ = take(&mut current, &ov.target);
                    } else if let (OverrideOp::Add, Some(node)) = (ov.op, &ov.node) {
                        let end = current
                            .find(&ov.target)
                            .map_or(0, |parent| parent.children.len());
                        let index = ov.index.unwrap_or(end).min(end);
                        let _ = insert(&mut current, &ov.target, index, node.clone());
                    }
                }
                let (parent, mut index) = destination(&current, &words)?;
                let place = place_in(&current, &parent).unwrap_or_default();
                for child in &line.children {
                    let node = self.build(child, place, scope)?;
                    overrides.push(change(OverrideOp::Add, &parent, Some(index), Some(node)));
                    index += 1;
                }
            }
            ">" | "=" => {
                return Err(invalid("a state cannot move or redraw an element")
                    .with_hint("remove it with - and add its new form with +"));
            }
            _ => return Err(bad_step(line)),
        }
        Ok(())
    }

    fn drop(&mut self, line: &Line) -> Result<()> {
        let target = self.argument(line, 0)?;
        let op = match target.split_once('@') {
            Some((screen, state)) => Op::StateRm {
                screen: screen.to_string(),
                state: state.to_string(),
                cascade: true,
            },
            None if self.project.components.contains_key(&target) => {
                Op::ComponentRm { id: target.clone() }
            }
            None => Op::ScreenRm {
                id: target.clone(),
                cascade: true,
            },
        };
        if !self.screens.is_empty() || !self.components.is_empty() {
            return Err(invalid(
                "write drop lines before screen, component and edit lines",
            ));
        }
        crate::apply_ops(&mut self.project, std::slice::from_ref(&op))?;
        self.ops.push(op);
        Ok(())
    }

    fn forget_values(&mut self) {
        let known: BTreeMap<&String, BTreeSet<String>> = self
            .components
            .iter()
            .filter_map(|id| {
                let component = self.project.components.get(id)?;
                Some((id, component.props.keys().cloned().collect()))
            })
            .collect();
        for (id, screen) in &mut self.project.screens {
            if forget_unknown(&mut screen.root, &known) {
                self.screens.insert(id.clone());
            }
        }
    }

    fn finish(mut self, before: &Project) -> Result<Sketch> {
        for (path, token) in self.project.tokens.entries() {
            if before.tokens.get(path).is_some()
                || self
                    .ops
                    .iter()
                    .any(|op| matches!(op, Op::TokenSet { path: set, .. } if set == path))
            {
                continue;
            }
            let kind = Some(token.kind);
            let stored = json_path(&self.project.tokens.to_json(), path);
            match stored {
                Value::Object(map)
                    if self
                        .project
                        .tokens
                        .modes
                        .iter()
                        .any(|m| map.contains_key(m)) =>
                {
                    self.ops
                        .extend(map.into_iter().map(|(mode, value)| Op::TokenSet {
                            path: path.clone(),
                            value,
                            mode: Some(mode),
                            kind,
                        }));
                }
                value => self.ops.push(Op::TokenSet {
                    path: path.clone(),
                    value,
                    mode: None,
                    kind,
                }),
            }
        }
        self.forget_values();
        for id in &self.components {
            self.ops.push(Op::ComponentPut {
                component: self.project.component(id)?.clone(),
            });
        }
        for id in &self.screens {
            let mut screen = self.project.screen(id)?.clone();
            let mut known = ids(&screen.root);
            known.extend(screen.state_added_nodes().map(|(_, n)| n.id.to_string()));
            let alive = |target: &str| known.contains(target.split('.').next().unwrap_or(target));
            for state in screen.states.values_mut() {
                state.overrides.retain(|ov| alive(&ov.target));
            }
            screen.annotations.retain(|note| alive(&note.target));
            for link in &self.project.flows.links {
                let node = link.from.path.first().map(|id| id.as_str());
                if link.from.screen.as_str() == id && node.is_some_and(|node| !alive(node)) {
                    self.ops.push(Op::FlowUnlink {
                        from: link.from.clone(),
                        on: link.on,
                    });
                }
            }
            stack_bottom_bars(&mut screen.root);
            self.ops.push(Op::ScreenPut { screen });
        }
        self.ops.append(&mut self.links);
        if self.project.flows.start.is_none()
            && let Some(first) = self.first
        {
            self.ops.push(Op::FlowStart { screen: first });
        }
        Ok(Sketch {
            ops: self.ops,
            edited: self.edited,
        })
    }
}

fn json_path(doc: &Value, path: &str) -> Value {
    path.split('.')
        .try_fold(doc, |node, segment| node.get(segment))
        .and_then(|leaf| leaf.get("$value"))
        .cloned()
        .unwrap_or(Value::Null)
}

fn token_value(kind: TokenType, raw: &str) -> Result<Value> {
    match kind {
        TokenType::Typography => {
            let parts: Vec<&str> = raw.split('/').collect();
            let [size, weight, height] = parts.as_slice() else {
                return Err(invalid(format!(
                    "a type style is size/weight/line-height such as 17/600/22, got {raw:?}"
                )));
            };
            Ok(json!({
                "fontFamily": "Inter",
                "fontSize": parse_cli_value(size),
                "fontWeight": parse_cli_value(weight),
                "lineHeight": parse_cli_value(height),
            }))
        }
        TokenType::Color if !raw.starts_with(['#', '{']) => {
            Err(invalid(format!("{raw:?} is not a color such as #0F766E")))
        }
        _ => Ok(parse_cli_value(raw)),
    }
}

fn prop_defs(
    added: BTreeMap<String, PropType>,
    old: &BTreeMap<String, PropDef>,
) -> BTreeMap<String, PropDef> {
    let mut defs = old.clone();
    for (name, kind) in added {
        let default = match kind {
            PropType::Icon => json!("circle"),
            PropType::Color => json!("#E5E7EB"),
            _ => json!(name),
        };
        defs.entry(name).or_insert(PropDef {
            r#type: kind,
            default,
        });
    }
    defs
}

fn change(op: OverrideOp, target: &str, index: Option<usize>, node: Option<Node>) -> Override {
    Override {
        op,
        target: target.to_string(),
        index,
        node,
        set: BTreeMap::new(),
    }
}

fn named_ids(lines: &[Line]) -> BTreeSet<String> {
    lines
        .iter()
        .flat_map(|line| line.id.iter().cloned().chain(named_ids(&line.children)))
        .collect()
}

fn by_field(base: &Node, step: &Line) -> Line {
    let mut step = step.clone();
    let places: &[usize] = match step.head.as_str() {
        "+" => &[1],
        ">" => &[0, 2],
        _ => &[0],
    };
    for word in places {
        let Some(word) = step.words.get_mut(*word) else {
            continue;
        };
        if word.key.is_some() || word.text == "root" || base.find(&word.text).is_some() {
            continue;
        }
        let bound = format!("{{props.{}}}", word.text);
        let shows = |node: &&Node| {
            node.text.as_deref() == Some(&bound) || node.src.as_deref() == Some(&bound)
        };
        let mut found = base.walk().filter(shows);
        if let (Some(node), None) = (found.next(), found.next()) {
            word.text = node.id.to_string();
        }
    }
    step
}

fn forget_unknown(node: &mut Node, known: &BTreeMap<&String, BTreeSet<String>>) -> bool {
    let before = node.props.len();
    if let Some(props) = node.component.as_ref().and_then(|name| known.get(name)) {
        node.props.retain(|prop, _| props.contains(prop));
    }
    let mut changed = node.props.len() != before;
    for child in &mut node.children {
        changed |= forget_unknown(child, known);
    }
    changed
}

fn rgb(hex: &str) -> Option<[f64; 3]> {
    let part = |at: usize| {
        u8::from_str_radix(hex.get(at..at + 2)?, 16)
            .ok()
            .map(f64::from)
    };
    Some([part(1)?, part(3)?, part(5)?])
}

fn pinned(node: &Node) -> bool {
    node.position.as_ref().is_some_and(|place| place.absolute)
}

fn fills_height(node: &Node) -> bool {
    node.size
        .as_ref()
        .is_some_and(|size| size.h == Some(SizeValue::Fill))
}

fn unpin(node: &mut Node) {
    node.position = None;
    node.constraints = None;
}

fn unpin_inner_tabs(node: &mut Node) {
    for child in &mut node.children {
        if child.id.as_str() == "tab-bar" && pinned(child) {
            unpin(child);
        }
        unpin_inner_tabs(child);
    }
}

fn stack_bottom_bars(root: &mut Node) {
    for node in &mut root.children {
        unpin_inner_tabs(node);
    }
    let of = |wanted: &dyn Fn(&Node) -> bool| root.children.iter().position(wanted);
    let (Some(tabs), Some(body)) = (
        of(&|node| node.id.as_str() == "tab-bar" && pinned(node)),
        of(&fills_height),
    ) else {
        return;
    };
    let is_bar = |(at, node): (usize, &Node)| {
        !pinned(node) && (node.safe_area.contains(&Edge::Bottom) || at > body)
    };
    if !root.children.iter().enumerate().any(is_bar) {
        return;
    }
    for node in root.children.iter_mut().filter(|node| !pinned(node)) {
        node.safe_area.retain(|edge| *edge != Edge::Bottom);
    }
    let mut tabs = root.children.remove(tabs);
    unpin(&mut tabs);
    root.children.push(tabs);
}

impl Line {
    fn is_button(&self) -> bool {
        self.head == "btn"
    }

    fn sets_width(&self) -> bool {
        self.split_link().0.iter().any(|word| match &word.key {
            Some(key) => key == "w",
            None => !word.quoted && ["fill", "grow", "hug"].contains(&word.text.as_str()),
        })
    }
}

fn corners_show(node: &Node) -> bool {
    let flush = node
        .layout
        .as_ref()
        .is_some_and(|layout| layout.mode != LayoutMode::None && layout.padding.is_none());
    let free = |child: &Node| child.position.as_ref().is_some_and(|at| at.absolute);
    let painted = |child: &Node| child.r#type == NodeKind::Image || child.fill.is_some();
    flush
        && node.radius.is_some()
        && !node.children.iter().any(free)
        && node.children.iter().any(painted)
}

fn bare(id: &str, kind: NodeKind) -> Result<Node> {
    serde_json::from_value(json!({"id": id, "type": kind}))
        .map_err(|error| invalid(error.to_string()))
}

fn set(node: &Node, pairs: Pairs) -> Result<Node> {
    let mut node = node.clone();
    for (path, value) in pairs {
        node = apply_set(
            &node,
            FileKind::Screen,
            &["root"],
            &BTreeMap::from([(path, value)]),
        )?;
    }
    node.motion = node.motion.filter(|motion| !motion.is_empty());
    Ok(node)
}

fn ids(root: &Node) -> BTreeSet<String> {
    root.walk().map(|node| node.id.to_string()).collect()
}

fn bad_step(line: &Line) -> ProtodactylError {
    invalid(format!("{:?} does not start an edit", line.head)).with_hint(
        "under edit, a line starts with ~ (change), + (add), - (remove), > (move) or = (redraw)",
    )
}

fn step_error(line: &Line, error: ProtodactylError) -> ProtodactylError {
    if error.message.starts_with("line ") {
        error
    } else {
        at(line, error)
    }
}

fn first_id(words: &[Word]) -> Result<String> {
    words
        .first()
        .filter(|word| word.key.is_none())
        .map(|word| word.text.clone())
        .ok_or_else(|| invalid("the element id is missing"))
}

fn find<'a>(root: &'a Node, id: &str) -> Result<&'a Node> {
    if id == "root" {
        return Ok(root.find(id).unwrap_or(root));
    }
    root.find(id).ok_or_else(|| {
        let known: Vec<&str> = root.walk().map(|node| node.id.as_str()).collect();
        let hint = match closest(id, known.iter().copied()) {
            Some(near) => format!("did you mean {near:?}?"),
            None if known.len() > MOST_IDS => format!(
                "ids: {} and {} more",
                known[..MOST_IDS].join(", "),
                known.len() - MOST_IDS
            ),
            None => format!("ids: {}", known.join(", ")),
        };
        ProtodactylError::new(
            ErrorCode::NodeNotFound,
            format!("there is no element {id:?}"),
        )
        .with_hint(hint)
    })
}

fn parent_of(root: &Node, id: &str) -> Option<(String, usize)> {
    root.walk().find_map(|node| {
        let index = node.children.iter().position(|c| c.id.as_str() == id)?;
        Some((node.id.to_string(), index))
    })
}

fn parent_place(root: &Node, id: &str) -> Option<Place> {
    place_in(root, &parent_of(root, id)?.0)
}

fn take(root: &mut Node, id: &str) -> Result<(Node, String, usize)> {
    find(root, id)?;
    let Some((parent, index)) = parent_of(root, id) else {
        return Err(invalid(format!(
            "{id:?} is the outermost element and stays"
        )));
    };
    let holder = root
        .find_mut(&parent)
        .ok_or_else(|| invalid(format!("{parent:?} is missing")))?;
    Ok((holder.children.remove(index), parent, index))
}

fn insert(root: &mut Node, parent: &str, index: usize, node: Node) -> Result<()> {
    find(root, parent)?;
    let holder = root
        .find_mut(parent)
        .ok_or_else(|| invalid(format!("{parent:?} is missing")))?;
    if !matches!(holder.r#type, NodeKind::Frame | NodeKind::Group) {
        return Err(invalid(format!("{parent:?} cannot hold other elements")));
    }
    let index = index.min(holder.children.len());
    holder.children.insert(index, node);
    Ok(())
}

fn destination(root: &Node, words: &[Word]) -> Result<(String, usize)> {
    let texts: Vec<&str> = words.iter().map(|word| word.text.as_str()).collect();
    let (how, id) = match texts.as_slice() {
        [how @ ("before" | "after" | "first" | "into"), id] => (*how, *id),
        [id, "first"] | ["into", id, "first"] => ("first", *id),
        [id] => ("into", *id),
        _ => {
            return Err(invalid(
                "say where: before <id>, after <id>, into <id> or first <id>",
            ));
        }
    };
    let node = find(root, id)?;
    let id = node.id.as_str();
    match how {
        "into" => Ok((id.to_string(), node.children.len())),
        "first" => Ok((id.to_string(), 0)),
        _ => {
            let (parent, index) = parent_of(root, id)
                .ok_or_else(|| invalid(format!("{id:?} is the outermost element")))?;
            Ok((parent, if how == "after" { index + 1 } else { index }))
        }
    }
}

pub fn compile(project: &Project, source: &str) -> Result<Sketch> {
    let lines = read(source)?;
    if lines.is_empty() {
        return Err(invalid("the sketch is empty"));
    }
    let mut sketcher = Sketcher {
        project: project.clone(),
        ops: Vec::new(),
        screens: BTreeSet::new(),
        components: BTreeSet::new(),
        edited: Vec::new(),
        links: Vec::new(),
        first: None,
    };
    for line in &lines {
        sketcher
            .statement(line)
            .map_err(|error| step_error(line, error))?;
    }
    sketcher.finish(project)
}
