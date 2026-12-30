use std::collections::{BTreeMap, BTreeSet};

use protodactyl_model::motion_text::{enter_text, loop_text, press_text, transition_text};
use protodactyl_model::{
    Action, ErrorCode, Motion, Node, NodeKind, OverrideOp, Platform, PlatformForm, Project,
    ProtodactylError, Result, State,
};
use protodactyl_ops::sketch::is_ready_made;
use serde_json::{Value, json};

use crate::commands::init::kit_components;

const SPACED: [&str; 3] = [" ", "\"", "->"];

fn quote(text: &str) -> String {
    format!(
        "\"{}\"",
        text.replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n")
    )
}

fn with_props(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once("{props.") {
        let (name, tail) = after.split_once('}').unwrap_or((after, ""));
        out.push_str(&format!("{before}${name}"));
        rest = tail;
    }
    out + rest
}

fn word(value: &Value) -> String {
    let Some(text) = value.as_str() else {
        return value.to_string().replace(".0", "");
    };
    let token = text
        .strip_prefix('{')
        .and_then(|inner| inner.strip_suffix('}'))
        .filter(|inner| !inner.starts_with("props."));
    let short = match token {
        Some(path) => path
            .split_once('.')
            .map_or(path, |(_, name)| name)
            .to_string(),
        None => with_props(text),
    };
    if short.is_empty() || SPACED.iter().any(|mark| short.contains(mark)) {
        quote(&short)
    } else {
        short
    }
}

fn list(value: &Value) -> String {
    let Some(items) = value.as_array() else {
        return word(value);
    };
    let words: Vec<String> = items.iter().map(word).collect();
    match words.as_slice() {
        [a, b, c, d] if a == b && b == c && c == d => a.clone(),
        [top, right, bottom, left] if top == bottom && right == left => format!("{top},{right}"),
        _ => words.join(","),
    }
}

fn kind(node: &Node) -> String {
    match node.r#type {
        NodeKind::Instance => match node.component.as_deref() {
            Some("button") | None => "btn".to_string(),
            Some(id) => id.to_string(),
        },
        NodeKind::Text => "text".to_string(),
        NodeKind::Icon => "icon".to_string(),
        NodeKind::Image => "img".to_string(),
        _ => match &node.layout {
            Some(layout) => match serde_json::to_value(layout.mode)
                .unwrap_or_default()
                .as_str()
            {
                Some("column") if node.scroll.is_some() => "scroll".to_string(),
                Some("column") => "col".to_string(),
                Some("none") | None => "stack".to_string(),
                Some(mode) => mode.to_string(),
            },
            None => "box".to_string(),
        },
    }
}

fn attributes(node: &Node) -> Vec<String> {
    let value = serde_json::to_value(node).unwrap_or_default();
    let at = |path: &str| value.pointer(path).filter(|found| !found.is_null());
    let mut out = Vec::new();
    let mut put = |key: &str, text: String| out.push(format!("{key}={text}"));
    let boxed = !matches!(
        node.r#type,
        NodeKind::Text | NodeKind::Icon | NodeKind::Image | NodeKind::Instance
    );
    let scrolls = kind(node) == "scroll";
    for (path, key, usual) in [
        ("/size/w", "w", if boxed { "fill" } else { "hug" }),
        ("/size/h", "h", if scrolls { "fill" } else { "hug" }),
        ("/size/minW", "minw", ""),
        ("/size/maxW", "maxw", ""),
        ("/size/minH", "minh", ""),
        ("/size/maxH", "maxh", ""),
        ("/layout/gap", "gap", ""),
        ("/layout/align", "align", "stretch"),
        ("/layout/columns", "cols", ""),
        ("/align", "align", "start"),
        ("/maxLines", "lines", ""),
        ("/opacity", "opacity", ""),
        ("/fit", "fit", "cover"),
        ("/scroll/axis", "scroll", if scrolls { "y" } else { "" }),
    ] {
        if let Some(found) = at(path)
            && found.as_str() != Some(usual)
        {
            put(key, word(found));
        }
    }
    if let Some(found) = at("/layout/justify").filter(|found| found.as_str() != Some("start")) {
        put("justify", word(found).replace("space-", ""));
    }
    if let Some(found) = at("/layout/padding") {
        put("pad", list(found));
    }
    if let Some(found) = at("/radius") {
        put("r", list(found));
    }
    let plain = node.r#type == NodeKind::Text
        && at("/fill").is_some_and(|found| found == "{color.on-surface}");
    if let Some(found) = at("/fill").filter(|_| !plain) {
        let key = if boxed || node.r#type == NodeKind::Instance {
            "bg"
        } else {
            "color"
        };
        put(
            key,
            if found.is_string() {
                word(found)
            } else {
                "(gradient)".to_string()
            },
        );
    }
    if let (Some(color), width) = (at("/stroke/color"), at("/stroke/width")) {
        put(
            "border",
            format!("{},{}", word(color), width.map_or("1".to_string(), word)),
        );
    }
    if let Some(found) = at("/effects/0") {
        put(
            "shadow",
            if found.is_string() {
                word(found)
            } else {
                "(custom)".to_string()
            },
        );
    }
    if let (Some(x), Some(y)) = (at("/position/x"), at("/position/y")) {
        let sign = |path: &str, far: &str| {
            if at(path).and_then(Value::as_str) == Some(far) {
                "-"
            } else {
                ""
            }
        };
        put(
            "abs",
            format!(
                "{}{},{}{}",
                sign("/constraints/h", "right"),
                word(x),
                sign("/constraints/v", "bottom"),
                word(y)
            ),
        );
    }
    if let Some(edges) = value["safeArea"].as_array() {
        put("safe", edges.iter().map(word).collect::<Vec<_>>().join(","));
    }
    if let Some(motion) = &node.motion {
        out.extend(motion_words(motion));
    }
    if node.visible == Some(false) {
        out.push("hidden".to_string());
    }
    out
}

fn motion_words(motion: &Motion) -> Vec<String> {
    [
        motion
            .enter
            .map(|enter| format!("enter={}", enter_text(&enter))),
        motion
            .repeat
            .map(|repeat| format!("loop={}", loop_text(&repeat))),
        motion
            .press
            .map(|press| format!("press={}", press_text(press))),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn changed_words(key: &str, value: &Value) -> Vec<String> {
    if let Some(part) = key
        .strip_prefix("motion.")
        .filter(|part| !part.contains('.'))
    {
        if value.is_null() {
            return vec![format!("{part}=none")];
        }
        if let Ok(motion) = serde_json::from_value(json!({ part: value })) {
            return motion_words(&motion);
        }
    }
    if key == "motion"
        && let Ok(motion) = serde_json::from_value(value.clone())
    {
        return motion_words(&motion);
    }
    vec![format!("{key}={}", word(value))]
}

struct Reader<'a> {
    android: bool,
    links: BTreeMap<String, String>,
    components: BTreeSet<&'a str>,
    lines: Vec<String>,
}

impl<'a> Reader<'a> {
    fn drawn(&self, node: &Node) -> bool {
        node.platform
            .is_none_or(|form| (form == PlatformForm::Android) == self.android)
    }

    fn line(&self, node: &Node, depth: usize) -> String {
        let value = serde_json::to_value(node).unwrap_or_default();
        let style = value["style"].as_str().and_then(|style| {
            style
                .strip_prefix("{type.")
                .and_then(|name| name.strip_suffix('}'))
        });
        let head = match (node.r#type, style) {
            (NodeKind::Text, Some(style)) => style.to_string(),
            _ => kind(node),
        };
        let indent = "  ".repeat(depth);
        let mut parts = vec![if node.id.as_str() == head {
            format!("{indent}{head}")
        } else {
            format!("{indent}{head}#{}", node.id)
        }];
        if let Some(text) = &node.text {
            parts.push(quote(&with_props(text)));
        }
        if let Some(src) = &node.src {
            parts.push(with_props(src.trim_start_matches("placeholder:")));
        }
        for (key, value) in node.variant.iter().chain(&node.props) {
            parts.push(format!("{key}={}", word(value)));
        }
        parts.extend(attributes(node));
        if let Some(target) = self.links.get(node.id.as_str()) {
            parts.push(format!("-> {target}"));
        }
        parts.join(" ")
    }

    fn part(&self, node: &Node, depth: usize) -> String {
        let text = node.text.as_deref().map(|text| quote(&with_props(text)));
        let link = self
            .links
            .get(node.id.as_str())
            .map(|target| format!("-> {target}"));
        let named = [Some(format!("part#{}", node.id)), text, link];
        format!(
            "{}{}",
            "  ".repeat(depth),
            named.into_iter().flatten().collect::<Vec<_>>().join(" ")
        )
    }

    fn read(&mut self, node: &'a Node, depth: usize) {
        if !self.drawn(node) {
            return;
        }
        if let Some(component) = node.component.as_deref() {
            self.components.insert(component);
        }
        let line = self.line(node, depth);
        self.lines.push(line);
        if is_ready_made(node) {
            for part in node.walk().skip(1) {
                let shown = part.text.is_some()
                    || part.component.is_some()
                    || self.links.contains_key(part.id.as_str());
                if shown && self.drawn(part) {
                    let line = self.part(part, depth + 1);
                    self.lines.push(line);
                }
            }
            return;
        }
        for child in &node.children {
            self.read(child, depth + 1);
        }
    }

    fn state(&mut self, screen: &str, name: &str, state: &'a State) {
        self.lines.push(format!("state {screen}@{name}"));
        for change in &state.overrides {
            match change.op {
                OverrideOp::Remove => self.lines.push(format!("  - {}", change.target)),
                OverrideOp::Set => {
                    let set: Vec<String> = change
                        .set
                        .iter()
                        .flat_map(|(key, value)| changed_words(key, value))
                        .collect();
                    self.lines
                        .push(format!("  ~ {} {}", change.target, set.join(" ")));
                }
                OverrideOp::Add | OverrideOp::Replace => {
                    let mark = if change.op == OverrideOp::Add {
                        "+ into"
                    } else {
                        "="
                    };
                    self.lines.push(format!("  {mark} {}", change.target));
                    if let Some(node) = &change.node {
                        self.read(node, 2);
                    }
                }
            }
        }
    }
}

pub(crate) fn links(project: &Project, screen: &str) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    for link in &project.flows.links {
        let from = link.from.to_string();
        let Some((of, node)) = from.split_once('/') else {
            continue;
        };
        if of.split('@').next() != Some(screen) {
            continue;
        }
        let to = link.to.clone().unwrap_or_default();
        let target = match link.action {
            Action::Navigate => to,
            Action::Back => "back".to_string(),
            Action::Overlay => format!("overlay:{to}"),
            Action::CloseOverlay => "close".to_string(),
            Action::OpenUrl => link.url.clone().unwrap_or_default(),
            Action::SetState => format!("state:{}", link.state.clone().unwrap_or_default()),
        };
        let transition = link.transition.as_ref().map(transition_text);
        let usual = match link.action {
            Action::Navigate => "push:250",
            Action::SetState => "smart:250",
            _ => "",
        };
        let target = match transition.filter(|written| written != usual) {
            Some(written) => format!("{target} {written}"),
            None => target,
        };
        found.insert(node.to_string(), target);
    }
    found
}

fn accent(project: &Project) -> Option<String> {
    let value = project.tokens.resolve("color.primary", None).ok()?;
    Some(format!("color.primary {}", value.as_str()?))
}

pub(crate) fn read_screens(project: &Project, wanted: &[String]) -> Result<String> {
    let mut lines: Vec<String> = accent(project).into_iter().collect();
    let mut screens = Vec::new();
    let mut used = BTreeSet::new();
    for id in wanted {
        let screen = project.screen(id)?;
        let device = screen
            .device
            .as_deref()
            .unwrap_or(&project.manifest.default_device);
        let mut reader = Reader {
            android: project
                .manifest
                .device(device)
                .is_some_and(|found| found.platform == Platform::Android),
            links: links(project, id),
            components: BTreeSet::new(),
            lines: Vec::new(),
        };
        let root = attributes(&screen.root).join(" ");
        reader.lines.push(
            format!("screen {id} {device} {root}")
                .trim_end()
                .to_string(),
        );
        for child in &screen.root.children {
            reader.read(child, 1);
        }
        for (name, state) in &screen.states {
            reader.state(id, name, state);
        }
        used.append(&mut reader.components);
        screens.append(&mut reader.lines);
    }
    let known = kit_components();
    for id in used {
        if known.contains(&id) {
            continue;
        }
        let Some(component) = project.components.get(id) else {
            continue;
        };
        let mut reader = Reader {
            android: false,
            links: BTreeMap::new(),
            components: BTreeSet::new(),
            lines: vec![format!("component {id}")],
        };
        reader.read(&component.base, 1);
        lines.append(&mut reader.lines);
    }
    lines.append(&mut screens);
    if lines.is_empty() {
        return Err(ProtodactylError::new(
            ErrorCode::ScreenNotFound,
            "there is no screen to read",
        ));
    }
    Ok(lines.join("\n"))
}
