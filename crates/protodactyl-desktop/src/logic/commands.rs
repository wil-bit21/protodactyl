//! The commands of the command line tool as forms: their fields, and the change each one makes.

use super::target::{Edit, Op, Outcome, View, component_path, refuse};
use super::value::{children, id_of, text_at};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::sync::LazyLock;

/// What `protodactyl commands --json` prints; a test keeps it in step.
const COMMANDS: &str = include_str!("../../assets/commands.json");
const LABEL_LIMIT: usize = 80;

const NODE_TYPES: [&str; 10] = [
    "frame", "text", "rect", "ellipse", "line", "vector", "image", "icon", "instance", "group",
];
const TRANSITION_TYPES: [&str; 4] = ["instant", "push", "slide", "dissolve"];
const BOOLEAN_FLAGS: [&str; 17] = [
    "all",
    "frame",
    "no-system-ui",
    "dry-run",
    "full",
    "as-is",
    "strict",
    "harness",
    "structural",
    "open",
    "no-open",
    "replace",
    "cascade",
    "force",
    "wire",
    "maven-local",
    "from-adb",
];
const FORMS: [&str; 32] = [
    "annotation add",
    "annotation rm",
    "apply",
    "component add",
    "component put",
    "component rm",
    "component set",
    "config set",
    "device add",
    "flow link",
    "flow start",
    "flow unlink",
    "node add",
    "node dup",
    "node mv",
    "node rm",
    "node set",
    "node unset",
    "screen add",
    "screen put",
    "screen rename",
    "screen rm",
    "screen set",
    "snippet insert",
    "state add",
    "state add-node",
    "state override",
    "state remove-node",
    "state replace-node",
    "state rm",
    "token rename",
    "token rm",
];
const TOKEN_SET: &str = "token set";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ArgKind {
    Positional,
    Flag,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Arg {
    pub name: String,
    pub required: bool,
    pub kind: ArgKind,
    pub help: String,
    #[serde(default)]
    pub values: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Command {
    pub name: String,
    pub about: String,
    pub args: Vec<Arg>,
}

pub fn all() -> &'static [Command] {
    static ALL: LazyLock<Vec<Command>> = LazyLock::new(|| {
        let read = serde_json::from_str(COMMANDS);
        debug_assert!(read.is_ok(), "{read:?}");
        read.unwrap_or_default()
    });
    &ALL
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Behaviour {
    Form,
    /// Undo and redo, which have nothing to fill in.
    History,
    /// Something the window already shows.
    Editor,
    Terminal,
}

impl Behaviour {
    pub fn tag(self) -> &'static str {
        match self {
            Behaviour::Form => "form",
            Behaviour::History => "edit",
            Behaviour::Editor => "view",
            Behaviour::Terminal => "terminal",
        }
    }
}

pub fn behaviour_of(name: &str) -> Behaviour {
    match name {
        "undo" | "redo" => Behaviour::History,
        "history" | "validate" => Behaviour::Editor,
        TOKEN_SET => Behaviour::Form,
        name if FORMS.contains(&name) => Behaviour::Form,
        _ => Behaviour::Terminal,
    }
}

/// Why a command stays in the terminal.
pub fn terminal_reason(name: &str) -> Option<&'static str> {
    Some(match name {
        "sketch" => "it reads a sketch file or what you type in the terminal",
        "component pull" => "it reads another project folder on disk",
        "init" => "it creates a new project in the folder you run it in",
        "migrate" => {
            "it rewrites project files from an older schema, which an editor undo cannot bring back"
        }
        "import compose" | "import flutter" | "import rn" | "import web" => {
            "it reads a screenshot and an element dump from a capture folder on disk"
        }
        "scaffold web" => {
            "it checks the screen against your page and prints the tagging steps for your app"
        }
        _ => return None,
    })
}

pub fn note(name: &str) -> Option<&'static str> {
    (name == "device add").then_some(
        "To read the profile from a connected phone, run: protodactyl device add --from-adb",
    )
}

/// Arguments that only make sense in a terminal.
fn is_excluded(command: &str, arg: &str) -> bool {
    matches!(
        (command, arg),
        (_, "dry-run" | "expect-rev")
            | ("undo" | "redo", "steps")
            | ("device add", "from-adb" | "id" | "serial")
    )
}

fn is_json(command: &str, arg: &str) -> bool {
    matches!(
        (command, arg),
        (
            "apply" | "screen put" | "component add" | "component put" | "device add",
            "source"
        ) | ("state add-node", "node")
            | ("state replace-node", "with")
    )
}

fn is_lines(arg: &str) -> bool {
    arg == "pairs"
}

fn is_words(arg: &str) -> bool {
    matches!(arg, "keys" | "query")
}

fn is_repeated_pairs(command: &str, arg: &str) -> bool {
    arg == "set" && matches!(command, "node add" | "snippet insert")
}

fn synonyms(word: &str) -> &'static [&'static str] {
    match word {
        "rm" => &["delete", "remove", "erase"],
        "remove" => &["delete", "rm", "erase"],
        "add" => &["new", "create", "insert", "make", "build"],
        "insert" => &["add", "place"],
        "put" => &["replace", "save", "overwrite"],
        "dup" => &["duplicate", "copy", "clone"],
        "mv" => &["move", "reorder", "reparent"],
        "set" => &["change", "edit", "update"],
        "unset" => &["clear", "reset", "drop"],
        "rename" => &["change name", "relabel"],
        "link" => &["connect"],
        "unlink" => &["disconnect"],
        "override" => &["change", "vary"],
        "start" => &["first", "begin"],
        "apply" => &["run", "batch"],
        "node" => &["layer", "element", "widget"],
        "token" => &["colour", "color", "design", "variable", "theme"],
        "screen" => &["page", "view"],
        "state" => &["variant", "loading", "empty"],
        "component" => &["reusable", "widget"],
        "flow" => &["navigation", "prototype"],
        "annotation" => &["note", "comment"],
        "device" => &["phone", "profile"],
        "config" => &["settings", "manifest", "project"],
        "snippet" => &["template", "reuse"],
        _ => &[],
    }
}

fn own_keywords(command: &str) -> &'static [&'static str] {
    match command {
        "node set" => &[
            "colour",
            "color",
            "fill",
            "text",
            "opacity",
            "size",
            "property",
            "hide",
            "show",
            "visible",
            "visibility",
            "padding",
            "margin",
            "gap",
            "spacing",
            "layout",
            "radius",
            "stroke",
            "border",
            "shadow",
            "font",
            "width",
            "height",
            "resize",
            "align",
        ],
        "node mv" => &[
            "up", "down", "order", "position", "front", "forward", "backward",
        ],
        TOKEN_SET => &["colour", "color", "value", "new", "create", "add"],
        "flow link" => &["screen", "page", "navigate", "button", "tap", "prototype"],
        "flow start" => &["set", "first", "entry", "launch", "screen", "home"],
        "render" => &["png", "image", "screenshot", "export", "picture", "preview"],
        "compare" => &["diff", "screenshot", "pixel", "difference"],
        "undo" => &["revert", "back", "step back"],
        "redo" => &["again", "forward"],
        "history" => &["activity", "log", "recent", "edits"],
        "validate" => &["problems", "errors", "warnings", "check"],
        _ => &[],
    }
}

pub fn keywords_of(command: &Command) -> Vec<String> {
    let parts = command.name.split([' ', '-']);
    let words = parts.flat_map(synonyms).chain(own_keywords(&command.name));
    let words = words.map(|word| (*word).to_owned());
    words.chain([command.about.clone()]).collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    Text,
    Lines,
    Select(Vec<String>),
    Check,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    pub name: String,
    pub label: String,
    pub required: bool,
    pub input: Input,
    pub help: String,
    pub placeholder: &'static str,
}

/// What is filled in, by the name of the argument; a flag that is set holds `true`.
pub type Values = BTreeMap<String, String>;
pub type Errors = BTreeMap<String, String>;

fn owned(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

pub fn fields_for(command: &Command) -> Vec<Field> {
    let name = command.name.as_str();
    let terminal = behaviour_of(name) == Behaviour::Terminal;
    let field = |arg: &Arg| {
        let label = arg.name.replace(['-', '_'], " ");
        let pairs = is_lines(&arg.name) || is_repeated_pairs(name, &arg.name);
        let values = match (name, arg.name.as_str()) {
            _ if !arg.values.is_empty() => arg.values.clone(),
            ("node add", "type") => owned(&NODE_TYPES),
            (TOKEN_SET, "type") => owned(super::tokens::TOKEN_KINDS),
            _ => Vec::new(),
        };
        let (label, input, placeholder) =
            if arg.kind == ArgKind::Flag && BOOLEAN_FLAGS.contains(&arg.name.as_str()) {
                (label, Input::Check, "")
            } else if !values.is_empty() {
                (label, Input::Select(values), "")
            } else if pairs {
                let example = "text=Hello\nlayout.gap=8";
                ("key=value pairs".into(), Input::Lines, example)
            } else if is_words(&arg.name) {
                (label, Input::Lines, "fill radius")
            } else if is_json(name, &arg.name) {
                ("JSON".into(), Input::Lines, "{ }")
            } else if arg.name == "transition" {
                (label, Input::Text, "push:250")
            } else {
                (label, Input::Text, "")
            };
        Field {
            name: arg.name.clone(),
            label,
            required: arg.required,
            input,
            help: arg.help.clone(),
            placeholder,
        }
    };
    let shown = |arg: &&Arg| terminal || !is_excluded(name, &arg.name);
    command.args.iter().filter(shown).map(field).collect()
}

fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines().filter(|line| !line.trim().is_empty())
}

fn quote(value: &str) -> String {
    let plain = |letter: char| letter.is_ascii_alphanumeric() || "_@%+=:,./-".contains(letter);
    if !value.is_empty() && value.chars().all(plain) {
        return value.into();
    }
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The same command as it is typed in a terminal.
pub fn command_line(command: &Command, values: &Values) -> String {
    let raw = |arg: &Arg| values.get(&arg.name).map_or("", String::as_str);
    let mut parts = vec!["protodactyl".to_owned(), command.name.clone()];
    let of = |kind: ArgKind| command.args.iter().filter(move |arg| arg.kind == kind);
    for arg in of(ArgKind::Positional) {
        let text = raw(arg);
        if is_lines(&arg.name) {
            parts.extend(lines(text).map(quote));
        } else if is_words(&arg.name) {
            parts.extend(text.split_whitespace().map(quote));
        } else if !text.trim().is_empty() {
            parts.push(quote(text.trim()));
        } else if arg.required {
            parts.push(format!("<{}>", arg.name));
        }
    }
    for arg in of(ArgKind::Flag) {
        let (flag, text) = (format!("--{}", arg.name), raw(arg));
        if BOOLEAN_FLAGS.contains(&arg.name.as_str()) {
            parts.extend((text == "true").then_some(flag));
        } else if is_repeated_pairs(&command.name, &arg.name) {
            parts.extend(lines(text).flat_map(|pair| [flag.clone(), quote(pair)]));
        } else if !text.trim().is_empty() {
            parts.extend([flag, quote(text.trim())]);
        } else if arg.required {
            parts.extend([flag, format!("<{}>", arg.name)]);
        }
    }
    parts.join(" ")
}

/// A value as the command line reads it: JSON, or else the text itself.
fn cli_value(raw: &str) -> Value {
    serde_json::from_str(raw).unwrap_or_else(|_| json!(raw))
}

/// Makes the change once the files to change are at hand.
pub type Plan = Box<dyn Fn(&dyn View) -> Outcome>;

fn cut(label: String) -> String {
    label.chars().take(LABEL_LIMIT).collect()
}

fn is_id(text: &str) -> bool {
    super::ids::is_valid_id(text)
}

struct Form<'a> {
    command: &'a Command,
    values: &'a Values,
    errors: Errors,
}

impl Form<'_> {
    fn raw(&self, name: &str) -> String {
        self.values.get(name).cloned().unwrap_or_default()
    }

    fn str(&self, name: &str) -> String {
        self.raw(name).trim().to_owned()
    }

    fn set(&self, name: &str) -> bool {
        self.raw(name) == "true"
    }

    fn fail<T>(&mut self, name: &str, message: impl Into<String>) -> Option<T> {
        self.errors
            .entry(name.into())
            .or_insert_with(|| message.into());
        None
    }

    fn failed(&self, name: &str) -> bool {
        self.errors.contains_key(name)
    }

    /// A layer as `screen/node`.
    fn address(&mut self, name: &str) -> Option<(String, String)> {
        let text = self.str(name);
        if text.is_empty() || self.failed(name) {
            return None;
        }
        match text.split_once('/') {
            Some((screen, id)) if is_id(screen) && is_id(id) => Some((screen.into(), id.into())),
            _ => self.fail(
                name,
                format!(
                    "invalid node address \"{text}\". Node addresses look like \"screen/node\", e.g. \"home/card-burger\""
                ),
            ),
        }
    }

    fn parent(&mut self, name: &str, screen: &str) -> Option<String> {
        let text = self.str(name);
        if text.is_empty() || self.failed(name) {
            return None;
        }
        if !text.contains('/') {
            return Some(text);
        }
        let (on, id) = self.address(name)?;
        if on != screen {
            return self.fail(
                name,
                format!(
                    "parent \"{text}\" is on another screen. Use a node id on the same screen, for example root or {screen}/root"
                ),
            );
        }
        Some(id)
    }

    /// Nothing when it is left empty, and an error when it is no number.
    fn index(&mut self, name: &str) -> Option<Option<u64>> {
        let text = self.str(name);
        if text.is_empty() {
            return Some(None);
        }
        let digits = text.chars().all(|letter| letter.is_ascii_digit());
        match text.parse().ok().filter(|_| digits) {
            Some(index) => Some(Some(index)),
            None => self.fail(
                name,
                format!("index must be a whole number, 0 or more, got \"{text}\""),
            ),
        }
    }

    fn pairs(&mut self, name: &str) -> Option<Map<String, Value>> {
        const HOW: &str = "Write each pair as key=value on its own line, for example text=Hello";
        let text = self.raw(name);
        if lines(&text).next().is_none() || self.failed(name) {
            return None;
        }
        let mut out = Map::new();
        for item in lines(&text) {
            match item.split_once('=') {
                None => {
                    return self.fail(name, format!("expected key=value, got \"{item}\". {HOW}"));
                }
                Some(("", _)) => {
                    return self.fail(name, format!("missing key in \"{item}\". {HOW}"));
                }
                Some((key, value)) => out.insert(key.into(), cli_value(value)),
            };
        }
        Some(out)
    }

    fn json(&mut self, name: &str) -> Option<Value> {
        let text = self.str(name);
        if text.is_empty() || self.failed(name) {
            return None;
        }
        match serde_json::from_str(&text) {
            Ok(value) => Some(value),
            Err(error) => self.fail(name, format!("not valid JSON: {error}")),
        }
    }

    /// An object with an id, and that id.
    fn object(&mut self, name: &str, what: &str) -> Option<(Value, String)> {
        let value = self.json(name)?;
        if !value.is_object() {
            return self.fail(name, format!("the {what} must be a JSON object"));
        }
        match text_at(&value, "id").filter(|id| !id.is_empty()) {
            Some(id) => {
                let id = id.to_owned();
                Some((value, id))
            }
            None => self.fail(name, format!("the {what} needs an \"id\"")),
        }
    }

    fn node(&mut self, name: &str) -> Option<Value> {
        if self.str(name).starts_with('@') {
            return self.fail(
                name,
                "paste the node as JSON here; reading it from a file with @path is for the terminal",
            );
        }
        Some(self.object(name, "node")?.0)
    }

    fn send(&self, about: &str, batch: Vec<Op>) -> Option<Plan> {
        let name = &self.command.name;
        let label = cut(match about {
            "" => name.clone(),
            about => format!("{name} {about}"),
        });
        Some(Box::new(move |_| {
            Ok(Edit {
                batch: batch.clone(),
                label: label.clone(),
            })
        }))
    }

    /// One op that is sent as it stands.
    fn op(&self, about: &str, op: Value) -> Option<Plan> {
        self.send(about, vec![op])
    }
}

fn add_optional(op: &mut Value, name: &str, value: impl Into<Value>) {
    let value = value.into();
    if !value.is_null() && value != "" {
        op[name] = value;
    }
}

/// The way to a layer inside a component's file.
fn trail_to(node: &Value, id: &str, trail: &str) -> Option<String> {
    if id_of(node) == id {
        return Some(trail.into());
    }
    let mut below = children(node).iter().enumerate();
    below.find_map(|(index, child)| trail_to(child, id, &format!("{trail}.children.{index}")))
}

fn ids_in(node: &Value, ids: &mut Vec<String>) {
    ids.push(id_of(node).to_owned());
    for child in children(node) {
        ids_in(child, ids);
    }
}

fn set_component(form: &mut Form) -> Option<Plan> {
    let (id, node) = (form.str("id"), form.str("node"));
    let pairs = form.pairs("pairs")?;
    if node.is_empty() {
        let op = json!({"op": "component.set", "id": id, "set": pairs});
        return form.op(&id, op);
    }
    let label = cut(format!("component set {id}"));
    Some(Box::new(move |view| {
        let Some(file) = view.file(&component_path(&id)) else {
            return refuse(format!("component \"{id}\" not found"));
        };
        let base = file.get("base").unwrap_or(&Value::Null);
        let Some(trail) = trail_to(base, &node, "base") else {
            let mut ids = Vec::new();
            ids_in(base, &mut ids);
            return refuse(format!(
                "component \"{id}\" has no node \"{node}\". The nodes in {id} are: {}",
                ids.join(", ")
            ));
        };
        let within = |(key, value): (&String, &Value)| (format!("{trail}.{key}"), value.clone());
        let set: Map<String, Value> = pairs.iter().map(within).collect();
        Ok(Edit {
            batch: vec![json!({"op": "component.set", "id": id, "set": set})],
            label: label.clone(),
        })
    }))
}

fn link(form: &mut Form) -> Option<Plan> {
    let (screen, _) = form.address("from")?;
    let transition = form.str("transition");
    let mut parsed = Value::Null;
    if !transition.is_empty() {
        let digits = |text: &&str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
        let known = transition.split_once(':').and_then(|(kind, ms)| {
            let ms = Some(ms).filter(digits)?.parse::<u64>().ok()?;
            TRANSITION_TYPES.contains(&kind).then_some((kind, ms))
        });
        let Some((kind, ms)) = known else {
            return form.fail(
                "transition",
                format!(
                    "invalid transition \"{transition}\". Use <type>:<ms>, for example push:250, with type one of {}",
                    TRANSITION_TYPES.join(", ")
                ),
            );
        };
        parsed = json!({"type": kind, "duration": ms});
    }
    let delay = form.str("delay");
    let mut wait = Value::Null;
    if !delay.is_empty() {
        let whole = delay.bytes().all(|b| b.is_ascii_digit());
        let whole = delay.parse::<u64>().ok().filter(|_| whole);
        if form.str("on") != "after-delay" {
            let _: Option<()> = form.fail(
                "delay",
                "a delay only applies when on is after-delay. Choose after-delay, or leave the delay empty",
            );
        } else if let Some(whole) = whole {
            wait = json!(whole);
        } else {
            let _: Option<()> = form.fail(
                "delay",
                format!(
                    "enter the delay in milliseconds as a whole number, for example 1500, got \"{delay}\""
                ),
            );
        }
    }
    let from = form.str("from");
    let mut op = json!({"op": "flow.link", "from": from, "on": form.str("on"), "action": form.str("action")});
    add_optional(&mut op, "to", form.str("to"));
    add_optional(&mut op, "transition", parsed);
    add_optional(&mut op, "position", form.str("position"));
    add_optional(&mut op, "url", form.raw("url"));
    add_optional(&mut op, "state", form.str("state"));
    add_optional(&mut op, "delay", wait);
    let label = cut(format!("flow link {from}"));
    Some(Box::new(move |view| {
        let mut batch = vec![op.clone()];
        let start = view
            .file("flows.json")
            .and_then(|flows| text_at(flows, "start"));
        if start.is_none_or(str::is_empty) {
            // The first link also says where the mockup starts.
            batch.push(json!({"op": "flow.start", "screen": screen}));
        }
        Ok(Edit {
            batch,
            label: label.clone(),
        })
    }))
}

fn set_token(form: &mut Form) -> Option<Plan> {
    let (path, mode, kind) = (form.str("path"), form.str("mode"), form.str("type"));
    let value = cli_value(&form.raw("value"));
    let label = cut(format!("token set {path}"));
    Some(Box::new(move |view| {
        let one = |value: &Value, mode: &str| {
            let mut op = json!({"op": "token.set", "path": path, "value": value});
            add_optional(&mut op, "mode", mode);
            add_optional(&mut op, "type", kind.as_str());
            op
        };
        let modes = view.file("tokens.json").map(super::tokens::modes_of);
        let modes = modes.unwrap_or_default();
        let by_mode = value.as_object().filter(|map| {
            let every = modes.iter().all(|mode| map.contains_key(mode));
            mode.is_empty() && !modes.is_empty() && map.len() == modes.len() && every
        });
        let batch = match by_mode {
            Some(map) => modes.iter().map(|mode| one(&map[mode], mode)).collect(),
            None => vec![one(&value, &mode)],
        };
        Ok(Edit {
            batch,
            label: label.clone(),
        })
    }))
}

fn apply(form: &mut Form) -> Option<Plan> {
    let parsed = form.json("source")?;
    let Value::Array(ops) = parsed else {
        return form.fail(
            "source",
            "expected a JSON array of ops, for example [{\"op\": \"node.set\", ...}]",
        );
    };
    if ops.is_empty() {
        return form.fail("source", "the array holds no ops: add at least one");
    }
    let nameless = |op: &Value| text_at(op, "op").is_none();
    if let Some(index) = ops.iter().position(nameless) {
        return form.fail(
            "source",
            format!(
                "op {index} needs an \"op\" field; every op looks like {{\"op\": \"node.set\", ...}}"
            ),
        );
    }
    let count = ops.len();
    let noun = if count == 1 { "op" } else { "ops" };
    form.send(&format!("{count} {noun}"), ops)
}

/// The change a filled form makes; errors are left in the form.
fn plan_of(form: &mut Form) -> Option<Plan> {
    let name = form.command.name.clone();
    match name.as_str() {
        "annotation add" | "annotation rm" => {
            let (screen, id) = form.address("node")?;
            let mut op = json!({"op": "annotation.rm", "screen": screen, "target": id});
            if name == "annotation add" {
                op["op"] = json!("annotation.add");
                op["text"] = json!(form.raw("text"));
            }
            form.op(&form.str("node"), op)
        }
        "apply" => apply(form),
        "component add" | "component put" => {
            let (component, id) = form.object("source", "component")?;
            let op = name.replace(' ', ".");
            form.op(&id, json!({"op": op, "component": component}))
        }
        "component rm" => {
            let id = form.str("id");
            form.op(&id, json!({"op": "component.rm", "id": id}))
        }
        "component set" => set_component(form),
        "config set" => {
            let pairs = form.pairs("pairs")?;
            let first = lines(form.raw("pairs").trim())
                .next()
                .unwrap_or_default()
                .to_owned();
            form.op(&first, json!({"op": "manifest.set", "set": pairs}))
        }
        "device add" => {
            if form.str("source").is_empty() {
                return form.fail(
                    "source",
                    "paste a device profile as JSON. To read it from a phone, run protodactyl device add --from-adb in a terminal",
                );
            }
            let (device, id) = form.object("source", "device profile")?;
            form.op(&id, json!({"op": "device.add", "device": device}))
        }
        "flow link" => link(form),
        "flow start" => {
            let screen = form.str("screen");
            form.op(&screen, json!({"op": "flow.start", "screen": screen}))
        }
        "flow unlink" => {
            form.address("from")?;
            let from = form.str("from");
            form.op(
                &from,
                json!({"op": "flow.unlink", "from": from, "on": form.str("on")}),
            )
        }
        "node add" => {
            let (screen, id) = (form.str("screen"), form.str("id"));
            let parent = form.parent("parent", &screen);
            let index = form.index("index");
            let set = form.pairs("set");
            if !is_id(&id) {
                return form.fail(
                    "id",
                    format!(
                        "invalid id \"{id}\". Ids are lowercase letters and digits, with single dashes between words"
                    ),
                );
            }
            let (parent, index) = (parent?, index?);
            let node = json!({"id": id, "type": form.str("type")});
            let mut add =
                json!({"op": "node.add", "screen": screen, "parent": parent, "node": node});
            add_optional(&mut add, "index", index);
            let mut batch = vec![add];
            if let Some(set) = set {
                batch.push(json!({"op": "node.set", "screen": screen, "id": id, "set": set}));
            }
            form.send(&screen, batch)
        }
        "node dup" => {
            let (screen, id) = form.address("node")?;
            let op =
                json!({"op": "node.dup", "screen": screen, "id": id, "newId": form.str("new_id")});
            form.op(&form.str("node"), op)
        }
        "node mv" => {
            let (screen, id) = form.address("node")?;
            let parent = form.parent("parent", &screen);
            let (index, parent) = (form.index("index")?, parent?);
            let mut op = json!({"op": "node.mv", "screen": screen, "id": id, "parent": parent});
            add_optional(&mut op, "index", index);
            form.op(&form.str("node"), op)
        }
        "node rm" => {
            let (screen, id) = form.address("node")?;
            let mut op = json!({"op": "node.rm", "screen": screen, "id": id});
            if form.set("cascade") {
                op["cascade"] = json!(true);
            }
            form.op(&form.str("node"), op)
        }
        "node set" => {
            let node = form.address("node");
            let set = form.pairs("pairs");
            let ((screen, id), set) = (node?, set?);
            let op = json!({"op": "node.set", "screen": screen, "id": id, "set": set});
            form.op(&form.str("node"), op)
        }
        "node unset" => {
            let (screen, id) = form.address("node")?;
            let keys = form.raw("keys");
            let keys: Vec<&str> = keys.split_whitespace().collect();
            let op = json!({"op": "node.unset", "screen": screen, "id": id, "keys": keys});
            form.op(&form.str("node"), op)
        }
        "screen add" => {
            let id = form.str("id");
            let mut op = json!({"op": "screen.add", "id": id});
            add_optional(&mut op, "device", form.str("device"));
            add_optional(&mut op, "name", form.raw("name"));
            add_optional(&mut op, "from", form.str("from"));
            form.op(&id, op)
        }
        "screen put" => {
            let (screen, id) = form.object("source", "screen")?;
            form.op(&id, json!({"op": "screen.put", "screen": screen}))
        }
        "screen rename" => {
            let id = form.str("id");
            form.op(
                &id,
                json!({"op": "screen.rename", "id": id, "to": form.str("to")}),
            )
        }
        "screen rm" => {
            let id = form.str("id");
            let mut op = json!({"op": "screen.rm", "id": id});
            if form.set("cascade") {
                op["cascade"] = json!(true);
            }
            form.op(&id, op)
        }
        "screen set" => {
            let (id, set) = (form.str("id"), form.pairs("pairs")?);
            form.op(&id, json!({"op": "screen.set", "screen": id, "set": set}))
        }
        "snippet insert" => {
            let screen = form.str("screen");
            let parent = form.parent("parent", &screen);
            let index = form.index("index");
            let params = form.pairs("set");
            if form.failed("set") {
                return None;
            }
            let (parent, index) = (parent?, index?);
            let snippet = form.str("name");
            let id = Some(form.str("id")).filter(|id| !id.is_empty());
            let id = id.unwrap_or_else(|| snippet.clone());
            let mut op = json!({"op": "snippet.insert", "screen": screen, "parent": parent, "snippet": snippet, "id": id});
            add_optional(&mut op, "index", index);
            add_optional(&mut op, "params", params.map(Value::Object));
            form.op(&screen, op)
        }
        "state add" | "state rm" => {
            let screen = form.str("screen");
            let op = name.replace(' ', ".");
            let mut op = json!({"op": op, "screen": screen, "state": form.str("state")});
            if form.set("cascade") {
                op["cascade"] = json!(true);
            }
            form.op(&screen, op)
        }
        "state add-node" | "state override" | "state remove-node" | "state replace-node" => {
            let change = match name.as_str() {
                "state add-node" => {
                    let node = form.node("node");
                    let index = form.index("index")?;
                    let mut change = json!({"op": "add", "target": form.str("parent")});
                    add_optional(&mut change, "index", index);
                    change["node"] = node?;
                    change
                }
                "state override" => {
                    let set = form.pairs("pairs")?;
                    json!({"target": form.str("node"), "set": set})
                }
                "state remove-node" => json!({"op": "remove", "target": form.str("node")}),
                _ => {
                    let node = form.node("with")?;
                    json!({"op": "replace", "target": form.str("node"), "node": node})
                }
            };
            let screen = form.str("screen");
            let op = json!({"op": "state.override", "screen": screen, "state": form.str("state"), "override": change});
            form.op(&screen, op)
        }
        "token rename" => {
            let from = form.str("from");
            form.op(
                &from,
                json!({"op": "token.rename", "from": from, "to": form.str("to")}),
            )
        }
        "token rm" => {
            let path = form.str("path");
            form.op(&path, json!({"op": "token.rm", "path": path}))
        }
        TOKEN_SET => set_token(form),
        _ => form.fail("", format!("{name} runs in a terminal")),
    }
}

/// What the filled form would write, or what is wrong with each field.
/// An error without a field stands under the empty name.
pub fn prepare(command: &Command, values: &Values) -> Result<Plan, Errors> {
    let mut form = Form {
        command,
        values,
        errors: Errors::new(),
    };
    for field in fields_for(command) {
        let text = form.str(&field.name);
        match &field.input {
            Input::Check => {}
            _ if text.is_empty() => {
                if field.required {
                    let _: Option<()> =
                        form.fail(&field.name, format!("{} is required", field.label));
                }
            }
            Input::Select(known) if !known.contains(&text) => {
                let known = known.join(", ");
                let _: Option<()> =
                    form.fail(&field.name, format!("\"{text}\" is not one of: {known}"));
            }
            _ => {}
        }
    }
    let plan = plan_of(&mut form);
    match plan {
        Some(plan) if form.errors.is_empty() => Ok(plan),
        _ if form.errors.is_empty() => {
            Err(Errors::from([(String::new(), "nothing to send".into())]))
        }
        _ => Err(form.errors),
    }
}

/// The field a refusal is about, when that is clear.
pub fn field_of(
    command: &Command,
    values: &Values,
    invalid_value: bool,
    details: Option<&Value>,
) -> Option<String> {
    let fields = fields_for(command);
    let known = |name: &str| fields.iter().any(|field| field.name == name);
    if command.name == TOKEN_SET && invalid_value {
        return Some("value".into());
    }
    let details = details?;
    let named = ["field", "arg", "argument"]
        .iter()
        .find_map(|key| details.get(key)?.as_str().filter(|name| known(name)));
    if let Some(named) = named {
        return Some(named.into());
    }
    let subject = [
        "node",
        "component",
        "token",
        "path",
        "state",
        "id",
        "screen",
    ]
    .iter()
    .find_map(|key| details.get(key)?.as_str())?;
    let names_it = |field: &&Field| {
        let text = values.get(&field.name).map_or("", |text| text.trim());
        let last = text.rsplit('/').next();
        field.input != Input::Lines
            && !text.is_empty()
            && (text == subject || last == Some(subject))
    };
    let mut matching = fields.iter().filter(names_it);
    let only = matching.next()?;
    matching.next().is_none().then(|| only.name.clone())
}

#[cfg(test)]
mod tests {
    use super::super::target::testing::Files;
    use super::*;

    fn command(name: &str) -> &'static Command {
        all().iter().find(|command| command.name == name).unwrap()
    }

    fn filled(pairs: &[(&str, &str)]) -> Values {
        let own = |(name, value): &(&str, &str)| ((*name).to_owned(), (*value).to_owned());
        pairs.iter().map(own).collect()
    }

    fn run(name: &str, pairs: &[(&str, &str)], files: &Files) -> Edit {
        let plan = prepare(command(name), &filled(pairs)).map_err(|errors| format!("{errors:?}"));
        plan.unwrap()(files).unwrap()
    }

    fn errors(name: &str, pairs: &[(&str, &str)]) -> Errors {
        prepare(command(name), &filled(pairs)).err().unwrap()
    }

    #[test]
    fn the_list_is_the_one_the_command_line_prints() {
        let kept = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../editor/tests/unit/fixtures/commands.json"
        );
        let Ok(kept) = std::fs::read_to_string(kept) else {
            return;
        };
        let read = |text: &str| serde_json::from_str::<Value>(text).unwrap();
        assert_eq!(read(COMMANDS), read(&kept));
    }

    #[test]
    fn every_form_is_a_known_command_with_fields_that_exist() {
        for name in FORMS.iter().chain([&TOKEN_SET]) {
            let command = command(name);
            assert_eq!(behaviour_of(name), Behaviour::Form);
            assert!(!fields_for(command).is_empty(), "{name}");
            for field in fields_for(command) {
                assert!(!is_excluded(name, &field.name));
            }
        }
        assert_eq!(behaviour_of("render"), Behaviour::Terminal);
    }

    #[test]
    fn a_form_says_what_is_missing_or_wrong_at_each_field() {
        let empty = errors("node set", &[]);
        assert_eq!(empty["node"], "node is required");
        assert_eq!(empty["pairs"], "key=value pairs is required");
        let bad = errors("node set", &[("node", "home"), ("pairs", "fill")]);
        assert!(bad["node"].starts_with("invalid node address \"home\""));
        assert!(bad["pairs"].starts_with("expected key=value, got \"fill\""));
        let elsewhere = errors("node mv", &[("node", "home/a"), ("parent", "other/b")]);
        assert!(elsewhere["parent"].contains("is on another screen"));
        let delay = [
            ("from", "home/a"),
            ("on", "tap"),
            ("action", "back"),
            ("delay", "3"),
        ];
        assert!(errors("flow link", &delay)["delay"].contains("only applies"));
        assert!(errors("apply", &[("source", "[]")])["source"].contains("holds no ops"));
        assert!(errors("apply", &[("source", "[{}]")])["source"].starts_with("op 0 needs"));
        assert_eq!(errors("render", &[])[""], "render runs in a terminal");
    }

    #[test]
    fn a_filled_form_makes_one_labelled_change() {
        let files = Files::default();
        let set = run(
            "node set",
            &[("node", "home/a"), ("pairs", "text=Hi\ngap=8")],
            &files,
        );
        assert_eq!(set.label, "node set home/a");
        assert_eq!(set.batch[0]["set"], json!({"text": "Hi", "gap": 8}));
        let fields = [
            ("screen", "home"),
            ("parent", "home/root"),
            ("id", "b"),
            ("type", "text"),
            ("set", "text=Hi"),
        ];
        let add = run("node add", &fields, &files);
        assert_eq!(
            (add.batch.len(), &add.batch[0]["parent"]),
            (2, &json!("root"))
        );
        let link = [
            ("from", "home/a"),
            ("on", "tap"),
            ("action", "navigate"),
            ("to", "b"),
            ("transition", "push:250"),
        ];
        let first = run("flow link", &link, &files);
        assert_eq!(
            first.batch[1],
            json!({"op": "flow.start", "screen": "home"})
        );
        assert_eq!(
            first.batch[0]["transition"],
            json!({"type": "push", "duration": 250})
        );
        let started = files.with("flows.json", json!({"start": "home"}));
        assert_eq!(run("flow link", &link, &started).batch.len(), 1);
    }

    #[test]
    fn a_token_is_split_over_its_modes_and_a_component_node_is_found() {
        let files = Files::default()
            .with("tokens.json", json!({"$modes": ["light", "dark"]}))
            .with(
                "components/chip.json",
                json!({"id": "chip", "base": {"id": "chip", "children": [{"id": "label"}]}}),
            );
        let value = r##"{"light": "#fff", "dark": "#000"}"##;
        let token = run(
            "token set",
            &[("path", "color.a"), ("value", value)],
            &files,
        );
        assert_eq!(
            (token.batch.len(), &token.batch[1]["mode"]),
            (2, &json!("dark"))
        );
        let pairs = [("id", "chip"), ("node", "label"), ("pairs", "text=Hi")];
        let set = run("component set", &pairs, &files);
        assert_eq!(set.batch[0]["set"], json!({"base.children.0.text": "Hi"}));
        let gone = filled(&[("id", "chip"), ("node", "x"), ("pairs", "text=Hi")]);
        let refused = prepare(command("component set"), &gone).ok().unwrap()(&files).unwrap_err();
        assert!(refused.0.ends_with("The nodes in chip are: chip, label"));
    }

    #[test]
    fn the_command_line_is_quoted_and_shows_what_is_missing() {
        let line = command_line(
            command("annotation add"),
            &filled(&[("node", "home/a"), ("text", "say \"hi\"")]),
        );
        assert_eq!(line, "protodactyl annotation add home/a \"say \\\"hi\\\"\"");
        let line = command_line(command("node rm"), &filled(&[("cascade", "true")]));
        assert_eq!(line, "protodactyl node rm <node> --cascade");
    }

    #[test]
    fn a_refusal_finds_its_field() {
        let command = command("node dup");
        let values = filled(&[("node", "home/a"), ("new_id", "b")]);
        let about = |details: Value| field_of(command, &values, false, Some(&details));
        assert_eq!(about(json!({"node": "a"})), Some("node".into()));
        assert_eq!(about(json!({"id": "b"})), Some("new_id".into()));
        assert_eq!(about(json!({"id": "c"})), None);
    }
}
