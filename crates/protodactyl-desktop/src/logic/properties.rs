//! What the Properties panel shows for a layer, and what each control writes.

use super::axis::js_round;
use super::flows::EASINGS;
use super::geometry::LayoutNode;
use super::platform::{self, FORMS, form_label};
use super::target::{CHANGED_BY_ANOTHER, FieldChange, Refused, refuse, remove, reset, set, unset};
use super::value::{at, children, is_token, num, number_at, object, shown, text_at, type_of};
use protodactyl_model::PHOTO_PREFIX;
use serde_json::{Map, Value, json};
use std::rc::Rc;

pub type Options = Vec<(String, String)>;
type Changes = Result<Vec<FieldChange>, Refused>;
type Write = Rc<dyn Fn(&Value, Value) -> Changes>;
type Check = Rc<dyn Fn(&str) -> Option<String>>;

/// The kinds of tokens a length can come from.
pub const LENGTHS: &[&str] = &["dimension", "number", "fontWeight", "duration"];

/// How far the arrow keys go with Shift held.
const BIG_STEP: f64 = 8.0;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Numbers {
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub step: f64,
    /// The step with Shift held, when it is not the usual one.
    pub big: Option<f64>,
    pub whole: bool,
    pub suffix: &'static str,
}

impl Numbers {
    /// A share of the whole, from 0 to 1.
    fn share() -> Numbers {
        Numbers {
            min: Some(0.0),
            max: Some(1.0),
            step: 0.1,
            big: Some(0.25),
            ..Numbers::default()
        }
    }

    /// What the up and down keys make of a number.
    pub fn stepped(&self, text: &str, fallback: &str, up: bool, big: bool) -> Option<String> {
        let text = text.trim();
        let value: f64 = if text.is_empty() {
            fallback.trim().parse().unwrap_or(0.0)
        } else {
            text.parse().ok().filter(|value: &f64| value.is_finite())?
        };
        let by = if big {
            self.big.unwrap_or(BIG_STEP)
        } else {
            self.step
        };
        let next = value + if up { by } else { -by };
        let next = (next * 10_000.0).round() / 10_000.0;
        let next = self.min.map_or(next, |min| next.max(min));
        let next = self.max.map_or(next, |max| next.min(max));
        Some(num(next).to_string())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Control {
    Number(Numbers),
    Text {
        lines: bool,
        may_be_empty: bool,
    },
    Color,
    Choice(Options),
    Check,
    Icon,
    /// A button that opens the photos.
    Photo,
    Token,
    Edges,
    /// A line that explains instead of editing.
    Note,
    /// A heading above a few fields that belong together.
    Heading,
    /// A button that writes one change.
    Button,
    /// Gives up the whole change a state makes, where there is one.
    Reset,
    /// Shows four values as one, or apart; only the panel itself changes.
    Split(bool),
    /// The fields that give a layer another value on one platform.
    AddPlatformValue,
}

#[derive(Clone)]
pub struct Field {
    /// Where the value lives in the layer; names the control and finds overrides.
    pub path: String,
    pub label: String,
    pub value: Option<Value>,
    pub fallback: String,
    pub control: Control,
    /// The kinds of tokens that fit, if any.
    pub tokens: &'static [&'static str],
    /// Shown small, two in a row.
    pub short: Option<&'static str>,
    pub write: Write,
    /// What is wrong with a text, beyond what its control checks.
    pub check: Option<Check>,
    /// Shown in the type of code.
    pub literal: bool,
    pub clear: Option<Vec<FieldChange>>,
    /// What the change is called in the history, when the usual name does not fit.
    pub named: Option<String>,
}

#[derive(Clone)]
pub struct Section {
    pub title: &'static str,
    pub fields: Vec<Field>,
}

fn options(list: &[(&str, &str)]) -> Options {
    list.iter()
        .map(|(id, label)| (id.to_string(), label.to_string()))
        .collect()
}

fn with_default(first: &str, list: &[(&str, &str)]) -> Options {
    let mut all = vec![(String::new(), first.to_owned())];
    all.extend(options(list));
    all
}

impl Field {
    fn new(raw: &Value, path: &str, label: &str, control: Control) -> Field {
        let value = at(raw, path).filter(|value| !value.is_null()).cloned();
        let field = path.to_owned();
        Field {
            path: path.into(),
            label: label.into(),
            clear: value.is_some().then(|| vec![unset(path)]),
            value,
            fallback: String::new(),
            control,
            tokens: &[],
            short: None,
            write: Rc::new(move |_, value| Ok(vec![set(&field, value)])),
            check: None,
            literal: false,
            named: None,
        }
    }

    fn number(raw: &Value, path: &str, label: &str, min: Option<f64>) -> Field {
        let numbers = Numbers {
            min,
            step: 1.0,
            ..Numbers::default()
        };
        Field::new(raw, path, label, Control::Number(numbers))
    }

    fn length(raw: &Value, path: &str, label: &str) -> Field {
        Field {
            tokens: LENGTHS,
            ..Field::number(raw, path, label, Some(0.0))
        }
    }

    fn time(raw: &Value, path: &str, label: &str, fallback: u32) -> Field {
        let numbers = Numbers {
            min: Some(0.0),
            max: Some(10_000.0),
            step: 10.0,
            big: Some(100.0),
            whole: true,
            suffix: "ms",
        };
        Field::new(raw, path, label, Control::Number(numbers)).falling_back(fallback.to_string())
    }

    fn text(raw: &Value, path: &str, label: &str) -> Field {
        let control = Control::Text {
            lines: false,
            may_be_empty: false,
        };
        Field::new(raw, path, label, control)
    }

    /// An empty choice takes the value away.
    fn choice(raw: &Value, path: &str, label: &str, list: Options) -> Field {
        let field = path.to_owned();
        Field {
            write: Rc::new(move |_, value| {
                Ok(if value == "" {
                    vec![unset(&field)]
                } else {
                    vec![set(&field, value)]
                })
            }),
            ..Field::new(raw, path, label, Control::Choice(list))
        }
    }

    fn removing(raw: &Value, path: &str, label: &str, list: Options, whole: &str) -> Field {
        let (field, whole) = (path.to_owned(), whole.to_owned());
        Field {
            write: Rc::new(move |_, value| {
                Ok(if value == "" {
                    vec![remove(&whole)]
                } else {
                    vec![set(&field, value)]
                })
            }),
            clear: None,
            ..Field::new(raw, path, label, Control::Choice(list))
        }
    }

    fn color(raw: &Value, path: &str, label: &str) -> Field {
        Field {
            tokens: &["color"],
            ..Field::new(raw, path, label, Control::Color)
        }
    }

    fn note(text: impl Into<String>) -> Field {
        Field::new(&Value::Null, "", &text.into(), Control::Note)
    }

    fn button(
        path: &str,
        label: &str,
        changes: impl Fn(&Value) -> Vec<FieldChange> + 'static,
    ) -> Field {
        Field::new(&Value::Null, path, label, Control::Button).writing(move |raw, _| changes(raw))
    }

    fn falling_back(self, fallback: impl Into<String>) -> Field {
        Field {
            fallback: fallback.into(),
            ..self
        }
    }

    fn writing(self, write: impl Fn(&Value, Value) -> Vec<FieldChange> + 'static) -> Field {
        self.trying(move |raw, value| Ok(write(raw, value)))
    }

    fn trying(self, write: impl Fn(&Value, Value) -> Changes + 'static) -> Field {
        Field {
            write: Rc::new(write),
            ..self
        }
    }

    fn checking(self, check: impl Fn(&str) -> Option<String> + 'static) -> Field {
        Field {
            check: Some(Rc::new(check)),
            ..self
        }
    }

    fn literal(self) -> Field {
        Field {
            literal: true,
            ..self
        }
    }

    /// Where refusals and overrides look for the field, when it is not where it writes.
    fn known_as(self, path: impl Into<String>) -> Field {
        Field {
            path: path.into(),
            ..self
        }
    }

    fn clearing(self, clear: Option<Vec<FieldChange>>) -> Field {
        Field { clear, ..self }
    }

    fn valued(self, value: Option<Value>) -> Field {
        Field { value, ..self }
    }

    fn resetting(self) -> Field {
        let clear = self.value.is_some().then(|| vec![reset(&self.path)]);
        self.clearing(clear)
    }

    pub fn is_bound(&self) -> bool {
        self.value.as_ref().is_some_and(is_token)
    }

    /// Turns typed text into the value to write.
    pub fn parse(&self, text: &str) -> Result<Value, String> {
        let trimmed = text.trim();
        if !self.tokens.is_empty() && is_token(&json!(trimmed)) {
            return Ok(json!(trimmed));
        }
        if let Some(problem) = self.check.as_ref().and_then(|check| check(text)) {
            return Err(problem);
        }
        match &self.control {
            Control::Number(numbers) => parse_number(numbers, trimmed),
            Control::Color => {
                let digits = trimmed.strip_prefix('#').unwrap_or(trimmed);
                let is_color = matches!(digits.len(), 3 | 6 | 8)
                    && digits.chars().all(|digit| digit.is_ascii_hexdigit());
                if is_color {
                    Ok(json!(format!("#{}", digits.to_uppercase())))
                } else {
                    Err("Enter a color such as #RRGGBB, or bind a token".into())
                }
            }
            Control::Text {
                may_be_empty: false,
                ..
            }
            | Control::Icon
                if trimmed.is_empty() =>
            {
                Err("Enter a value".into())
            }
            _ => Ok(json!(text)),
        }
    }
}

/// Why a token of the wrong kind does not fit.
pub fn wrong_token(tokens: &[&str], path: &str, actual: &str) -> Option<String> {
    if tokens.is_empty() || tokens.contains(&actual) {
        return None;
    }
    let accepted = match tokens {
        [one] => (*one).to_owned(),
        [first @ .., last] => format!("{} or {last}", first.join(", ")),
        [] => String::new(),
    };
    Some(format!(
        "{path} is a {actual} token, but this field needs a {accepted} token"
    ))
}

fn parse_number(numbers: &Numbers, text: &str) -> Result<Value, String> {
    let text = text.strip_suffix(numbers.suffix).unwrap_or(text).trim();
    let value: f64 = text
        .parse()
        .ok()
        .filter(|value: &f64| value.is_finite())
        .ok_or("Enter a number")?;
    if numbers.whole && value.fract() != 0.0 {
        return Err("Enter a whole number".into());
    }
    match (numbers.min, numbers.max) {
        (Some(min), Some(max)) if value < min || value > max => {
            Err(format!("Enter a number from {} to {}", num(min), num(max)))
        }
        (Some(min), _) if value < min => Err(format!("Enter {} or more", num(min))),
        (_, Some(max)) if value > max => Err(format!("Enter {} or less", num(max))),
        _ => Ok(num(value)),
    }
}

const SIDES: [(&str, &str); 4] = [("top", "T"), ("right", "R"), ("bottom", "B"), ("left", "L")];
const CORNERS: [(&str, &str); 4] = [
    ("top left", "TL"),
    ("top right", "TR"),
    ("bottom right", "BR"),
    ("bottom left", "BL"),
];

fn sides_of(value: Option<&Value>) -> [Value; 4] {
    match value {
        Some(Value::Array(list)) if list.len() == 4 => {
            [0, 1, 2, 3].map(|index| list[index].clone())
        }
        Some(value) if !value.is_array() && !value.is_null() => [(); 4].map(|_| value.clone()),
        _ => [(); 4].map(|_| num(0.0)),
    }
}

fn with_side(raw: &Value, path: &str, index: usize, value: Value) -> Vec<FieldChange> {
    let mut sides = sides_of(at(raw, path));
    sides[index] = value;
    if sides.iter().all(|side| side == &sides[0]) {
        vec![set(path, sides[0].clone())]
    } else {
        vec![set(path, sides.to_vec())]
    }
}

/// One field for each side, which keeps the others as they are, or follows them when linked.
fn four(
    raw: &Value,
    path: &'static str,
    what: &str,
    names: &[(&str, &'static str); 4],
    linked: bool,
) -> Vec<Field> {
    let own = at(raw, path);
    let sides = sides_of(own);
    names
        .iter()
        .enumerate()
        .map(|(index, (name, short))| {
            let field = Field::length(raw, path, &format!("{what} {name}"));
            Field {
                path: format!("{path}.{index}"),
                short: Some(short),
                ..field
            }
            .valued(own.map(|_| sides[index].clone()))
            .falling_back("0")
            .clearing(
                own.filter(|_| !linked)
                    .map(|_| with_side(raw, path, index, num(0.0))),
            )
            .writing(move |raw, value| {
                if linked {
                    vec![set(path, value)]
                } else {
                    with_side(raw, path, index, value)
                }
            })
        })
        .collect()
}

/// The heading of four values, with the button that takes them apart.
fn split(raw: &Value, path: &str, label: &str, apart: bool) -> Field {
    Field::new(raw, path, label, Control::Split(apart))
}

const ROLES: &[(&str, &str)] = &[
    ("button", "Button"),
    ("textfield", "Text field"),
    ("heading", "Heading"),
    ("image", "Image"),
    ("list", "List"),
    ("listitem", "List item"),
    ("switch", "Switch"),
    ("checkbox", "Checkbox"),
    ("tab", "Tab"),
    ("link", "Link"),
    ("none", "None (decorative)"),
];

fn identity(raw: &Value) -> Vec<Field> {
    let notes = Control::Text {
        lines: true,
        may_be_empty: false,
    };
    let mut fields = vec![
        Field::text(raw, "name", "Name"),
        Field::choice(raw, "role", "Role", with_default("Not set", ROLES)),
        Field::new(raw, "notes", "Notes", notes),
    ];
    if let Some(source) = text_at(raw, "idSource") {
        fields.push(Field::note(format!("Id made by the import ({source})")));
    }
    fields
}

/// How the safe area adds to the padding of each edge that is kept clear.
fn safe_insets(node: &LayoutNode, insets: &[f64]) -> Option<String> {
    let padding = at(&node.resolved, "layout.padding");
    let lines = EDGES
        .iter()
        .enumerate()
        .filter(|(_, (edge, _))| node.safe_area.iter().any(|known| known == edge))
        .map(|(index, (_, name))| {
            let own = padding
                .and_then(|padding| padding.get(index)?.as_f64())
                .unwrap_or(0.0);
            let inset = insets.get(index).copied().unwrap_or(0.0);
            format!("{name}: padding {} + safe area {}", num(own), num(inset))
        });
    let lines: Vec<String> = lines.collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}

fn layout(shown_as: &Shown) -> Vec<Field> {
    let (raw, node) = (shown_as.raw, shown_as.node);
    let mode = text_at(raw, "layout.mode").unwrap_or_default();
    let modes = with_default(
        if mode.is_empty() {
            "None"
        } else {
            "Remove layout"
        },
        &[
            ("none", "Free (absolute children)"),
            ("row", "Row"),
            ("column", "Column"),
            ("grid", "Grid"),
            ("wrap", "Wrap"),
        ],
    );
    let mut fields = vec![Field::removing(raw, "layout.mode", "Mode", modes, "layout")];
    if !matches!(mode, "" | "none") {
        let gap = number_at(&node.resolved, "layout.gap").unwrap_or(0.0);
        fields.push(Field::length(raw, "layout.gap", "Gap").falling_back(shown(&num(gap))));
        let padding = "layout.padding";
        let apart = shown_as.apart.padding.unwrap_or(uneven(at(raw, padding)));
        fields.push(split(raw, padding, "Padding", apart));
        fields.extend(four(raw, padding, "Padding", &SIDES, !apart));
        fields.extend(safe_insets(node, shown_as.insets).map(Field::note));
        let align = &[
            ("start", "Start"),
            ("center", "Center"),
            ("end", "End"),
            ("stretch", "Stretch"),
        ];
        let justify = &[
            ("start", "Start"),
            ("center", "Center"),
            ("end", "End"),
            ("space-between", "Space between"),
            ("space-around", "Space around"),
        ];
        let choice = |key: &str, label, list| {
            Field::choice(
                raw,
                &format!("layout.{key}"),
                label,
                with_default("Default", list),
            )
        };
        fields.push(choice("align", "Align", align));
        fields.push(choice("justify", "Justify", justify));
    }
    if mode == "grid" {
        for (key, label) in [("layout.columns", "Columns"), ("layout.rows", "Rows")] {
            fields.push(whole(raw, key, label));
        }
    }
    fields.push(Field::new(raw, "clip", "Clip content", Control::Check));
    if type_of(raw) == "frame" {
        fields.push(Field::new(raw, "safeArea", "Safe area", Control::Edges));
        let chosen = at(raw, "safeArea").and_then(Value::as_array);
        if chosen.is_some_and(|edges| !edges.is_empty()) && matches!(mode, "" | "none") {
            fields.push(Field::note(
                "Ignored until the layout mode is Row or Column.",
            ));
        }
    }
    fields
}

fn whole(raw: &Value, path: &str, label: &str) -> Field {
    let numbers = Numbers {
        min: Some(1.0),
        step: 1.0,
        whole: true,
        ..Numbers::default()
    };
    Field::new(raw, path, label, Control::Number(numbers))
}

fn uneven(value: Option<&Value>) -> bool {
    let sides = sides_of(value);
    sides.iter().any(|side| side != &sides[0])
}

fn even(value: Option<&Value>) -> Option<Value> {
    value
        .filter(|value| !value.is_null() && !uneven(Some(value)))
        .map(|value| sides_of(Some(value))[0].clone())
}

pub fn edges_of(raw: &Value) -> Vec<String> {
    at(raw, "safeArea")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|edge| Some(edge.as_str()?.to_owned()))
        .collect()
}

pub const EDGES: [(&str, &str); 4] = [
    ("top", "Top"),
    ("right", "Right"),
    ("bottom", "Bottom"),
    ("left", "Left"),
];

pub fn toggled_edge(raw: &Value, edge: &str) -> Vec<FieldChange> {
    let mut edges = edges_of(raw);
    if edges.iter().any(|known| known == edge) {
        edges.retain(|known| known != edge);
    } else {
        edges.push(edge.into());
    }
    if edges.is_empty() {
        return vec![unset("safeArea")];
    }
    let ordered: Vec<&str> = EDGES
        .iter()
        .map(|(edge, _)| *edge)
        .filter(|edge| edges.iter().any(|known| known == edge))
        .collect();
    vec![set("safeArea", ordered)]
}

fn size(raw: &Value, node: &LayoutNode) -> Vec<Field> {
    let mut fields = Vec::new();
    for (path, label, mode_label, actual) in [
        ("size.w", "Width", "Width mode", node.rect[2]),
        ("size.h", "Height", "Height mode", node.rect[3]),
    ] {
        let own = at(raw, path).filter(|value| !value.is_null());
        let kind = match own.and_then(Value::as_str) {
            Some(kind @ ("hug" | "fill")) => kind,
            _ if own.is_some() => "fixed",
            _ => "",
        };
        let modes = with_default(
            "Default",
            &[("fixed", "Fixed"), ("hug", "Hug"), ("fill", "Fill")],
        );
        let field = Field::new(raw, path, mode_label, Control::Choice(modes))
            .valued(Some(json!(kind)))
            .clearing(None);
        fields.push(field.writing(move |_, value| match value.as_str() {
            Some("") | None => vec![unset(path)],
            Some("fixed") => vec![set(path, num(js_round(actual)))],
            Some(_) => vec![set(path, value)],
        }));
        let fixed = own.filter(|_| kind == "fixed").cloned();
        fields.push(
            Field::length(raw, path, label)
                .valued(fixed)
                .falling_back(shown(&num((actual * 100.0).round() / 100.0))),
        );
    }
    for (key, label) in [
        ("size.minW", "Min width"),
        ("size.maxW", "Max width"),
        ("size.minH", "Min height"),
        ("size.maxH", "Max height"),
    ] {
        fields.push(Field::length(raw, key, label).falling_back("None"));
    }
    fields
}

fn position(raw: &Value) -> Vec<Field> {
    let has = at(raw, "position").is_some();
    let axis = |path: &'static str, label| {
        Field::number(raw, path, label, None)
            .falling_back("0")
            .clearing(has.then(|| vec![reset(path)]))
            .writing(|raw, value| placed(raw, path, value))
    };
    let pin = |path: &'static str, label, list| {
        Field::choice(raw, path, label, with_default("Default", list))
            .clearing(at(raw, path).map(|_| vec![reset(path)]))
            .writing(|raw, value| {
                if value == "" {
                    vec![reset(path)]
                } else {
                    completed(
                        raw,
                        "constraints",
                        path,
                        value,
                        &[("h", json!("left")), ("v", json!("top"))],
                    )
                }
            })
    };
    let mut fields = vec![
        axis("position.x", "X"),
        axis("position.y", "Y"),
        Field::new(raw, "position.absolute", "Absolute", Control::Check)
            .writing(|raw, value| placed(raw, "position.absolute", value)),
        pin(
            "constraints.h",
            "Horizontal",
            &[
                ("left", "Left"),
                ("right", "Right"),
                ("left-right", "Left and right"),
                ("center", "Center"),
                ("scale", "Scale"),
            ],
        ),
        pin(
            "constraints.v",
            "Vertical",
            &[
                ("top", "Top"),
                ("bottom", "Bottom"),
                ("top-bottom", "Top and bottom"),
                ("center", "Center"),
                ("scale", "Scale"),
            ],
        ),
    ];
    for whole in ["position", "constraints"] {
        if at(raw, whole).is_some_and(|value| !value.is_null()) {
            let label = format!("Remove {whole}");
            fields.push(Field::button(whole, &label, move |_| vec![remove(whole)]));
        }
    }
    fields
}

fn placed(raw: &Value, path: &str, value: Value) -> Vec<FieldChange> {
    completed(
        raw,
        "position",
        path,
        value,
        &[("x", num(0.0)), ("y", num(0.0))],
    )
}

/// Sets one key of an object, writing the keys it cannot do without when it is new.
fn completed(
    raw: &Value,
    whole: &str,
    path: &str,
    value: Value,
    needed: &[(&str, Value)],
) -> Vec<FieldChange> {
    let mut changes = vec![set(path, value)];
    for (key, default) in needed {
        let other = format!("{whole}.{key}");
        if other != path && at(raw, &other).is_none() {
            changes.push(set(&other, default.clone()));
        }
    }
    changes
}

const WHITE: &str = "#FFFFFF";
const DEFAULT_FILL: &str = "#D9D9D9";

fn first_color(fill: Option<&Value>) -> Value {
    match fill {
        Some(color @ Value::String(_)) => color.clone(),
        Some(fill) => at(fill, "stops.0.color")
            .or_else(|| fill.get("stops")?.get(0)?.get("color"))
            .cloned()
            .unwrap_or(json!(DEFAULT_FILL)),
        None => json!(DEFAULT_FILL),
    }
}

fn with_fill_kind(raw: &Value, kind: &str) -> Vec<FieldChange> {
    let color = first_color(raw.get("fill"));
    let stops = at(raw, "fill.stops")
        .cloned()
        .unwrap_or_else(|| json!([{"at": 0, "color": color}, {"at": 1, "color": WHITE}]));
    let fill = match kind {
        "solid" => color,
        "linear" => json!({"type": "linear", "angle": 180, "stops": stops}),
        "radial" => json!({"type": "radial", "stops": stops}),
        "placeholder" => json!({"type": "placeholder", "seed": super::value::id_of(raw)}),
        "image" => {
            let seed = super::value::id_of(raw);
            json!({"type": "image", "src": format!("placeholder:{seed}"), "fit": "cover"})
        }
        _ => return vec![remove("fill")],
    };
    vec![set("fill", fill)]
}

/// Writes a new version of a list inside the layer.
fn relisted(raw: &Value, path: &str, change: impl FnOnce(&mut Vec<Value>)) -> Vec<FieldChange> {
    let mut list = at(raw, path)
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    change(&mut list);
    if list.is_empty() {
        vec![unset(path)]
    } else {
        vec![set(path, list)]
    }
}

fn in_list(
    field: Field,
    list: &'static str,
    index: usize,
    key: &'static str,
    own: Option<&Value>,
) -> Field {
    Field {
        path: format!("{list}.{index}.{key}"),
        ..field
    }
    .valued(own.cloned())
    .clearing(None)
    .writing(move |raw, value| {
        relisted(raw, list, |list| {
            if let Some(item) = list.get_mut(index) {
                item[key] = value;
            }
        })
    })
}

/// The length of a seed, as the model takes it.
const SEED_LIMIT: usize = 64;

fn seed_problem(text: &str) -> Option<String> {
    match text.chars().count() {
        0 => Some(format!(
            "Enter a seed of 1 to {SEED_LIMIT} characters, such as smash-burger"
        )),
        length if length > SEED_LIMIT => Some(format!(
            "Use {SEED_LIMIT} characters or fewer (this is {length})"
        )),
        _ => None,
    }
}

fn fill(shown_as: &Shown) -> Vec<Field> {
    let raw = shown_as.raw;
    let own = raw.get("fill").filter(|fill| !fill.is_null());
    let kind = match own {
        None => "none",
        Some(Value::String(_)) => "solid",
        Some(fill) => type_of(fill),
    };
    let kinds = options(&[
        ("none", "None"),
        ("solid", "Solid"),
        ("linear", "Linear gradient"),
        ("radial", "Radial gradient"),
        ("placeholder", "Placeholder"),
        ("image", "Image"),
    ]);
    let mut fields = vec![
        Field::new(raw, "fill", "Type", Control::Choice(kinds))
            .valued(Some(json!(kind)))
            .clearing(None)
            .writing(|raw, value| with_fill_kind(raw, value.as_str().unwrap_or_default())),
    ];
    match kind {
        "solid" => fields.push(Field::color(raw, "fill", "Color")),
        "linear" | "radial" => {
            if kind == "linear" {
                let numbers = Numbers {
                    min: Some(0.0),
                    max: Some(360.0),
                    step: 1.0,
                    suffix: "\u{b0}",
                    ..Numbers::default()
                };
                let angle = Field::new(raw, "fill.angle", "Angle", Control::Number(numbers));
                fields.push(angle.falling_back("180").resetting());
            }
            let stops = at(raw, "fill.stops").and_then(Value::as_array);
            let stops = stops.map(Vec::as_slice).unwrap_or_default();
            for (index, stop) in stops.iter().enumerate() {
                let number = index + 1;
                fields.push(in_list(
                    Field::color(&Value::Null, "", &format!("Stop {number}")),
                    "fill.stops",
                    index,
                    "color",
                    stop.get("color"),
                ));
                fields.push(in_list(
                    Field::new(
                        &Value::Null,
                        "",
                        &format!("Stop {number} at"),
                        Control::Number(Numbers::share()),
                    ),
                    "fill.stops",
                    index,
                    "at",
                    stop.get("at"),
                ));
                if stops.len() > 2 {
                    fields.push(Field::button(
                        &format!("fill.stops.{index}"),
                        &format!("Remove stop {number}"),
                        move |raw| relisted(raw, "fill.stops", |list| drop(list.remove(index))),
                    ));
                }
            }
            fields.push(Field::button("fill.stops", "Add stop", |raw| {
                relisted(raw, "fill.stops", |list| {
                    list.push(json!({"at": 1, "color": WHITE}));
                })
            }));
        }
        "placeholder" => {
            fields.push(
                Field::text(raw, "fill.seed", "Seed")
                    .falling_back("smash-burger")
                    .checking(seed_problem)
                    .literal()
                    .clearing(None),
            );
            fields.push(Field::text(raw, "fill.label", "Label"));
            let styles = with_default("Photo", &[("avatar", "Avatar")]);
            fields.push(Field::choice(raw, "fill.style", "Style", styles));
        }
        "image" => fields.extend(source(shown_as, "fill.src", "fill.fit")),
        _ => {}
    }
    fields
}

const PLACEHOLDER: &str = "placeholder:";

/// Whether the picture is still the one the field was made for.
fn still(raw: &Value, src: &str, seen: &str) -> bool {
    let holds = src == "src" || text_at(raw, "fill.type") == Some("image");
    holds && text_at(raw, src).unwrap_or_default() == seen
}

/// Where a picture comes from: a drawn placeholder, a file, or a bundled photo.
fn source(shown_as: &Shown, src: &'static str, fit: &'static str) -> Vec<Field> {
    let raw = shown_as.raw;
    let own = text_at(raw, src).unwrap_or_default().to_owned();
    let actual = if own.starts_with(PLACEHOLDER) {
        "placeholder"
    } else if own.starts_with(PHOTO_PREFIX) {
        "photo"
    } else {
        "asset"
    };
    let fresh = shown_as.apart.asset && actual != "asset";
    let kind = if fresh { "asset" } else { actual };
    let mut kinds = vec![("placeholder", "Placeholder"), ("asset", "Asset path")];
    if kind == "photo" {
        kinds.insert(1, ("photo", "Bundled photo"));
    }
    let seen = own.clone();
    let mut fields = vec![
        Field::new(raw, src, "Source", Control::Choice(options(&kinds)))
            .known_as(format!("{src}.kind"))
            .valued(Some(json!(kind)))
            .clearing(None)
            .trying(move |raw, value| {
                if value != "placeholder" {
                    return Ok(Vec::new());
                }
                if !still(raw, src, &seen) {
                    return refuse(CHANGED_BY_ANOTHER);
                }
                let id = super::value::id_of(raw);
                Ok(vec![set(src, format!("{PLACEHOLDER}{id}"))])
            }),
    ];
    match kind {
        "placeholder" => fields.push(
            Field::text(raw, src, "Seed")
                .known_as(format!("{src}.seed"))
                .valued(own.strip_prefix(PLACEHOLDER).map(Value::from))
                .falling_back("smash-burger")
                .checking(seed_problem)
                .literal()
                .clearing(None)
                .trying(move |raw, value| {
                    let own = text_at(raw, src).unwrap_or_default();
                    if !own.starts_with(PLACEHOLDER) {
                        return refuse(CHANGED_BY_ANOTHER);
                    }
                    Ok(vec![set(src, format!("{PLACEHOLDER}{}", shown(&value)))])
                }),
        ),
        "photo" => {
            let photo = shown_as.node.photo.as_ref();
            let photo = photo.filter(|photo| photo.request == own);
            fields.push(Field::note(match photo {
                Some(photo) => format!(
                    "{} \u{b7} bundled photo {}",
                    photo.title.as_deref().unwrap_or(&photo.id),
                    if own == format!("{PHOTO_PREFIX}{}", photo.id) {
                        own.clone()
                    } else {
                        format!("{own} \u{2192} {}", photo.id)
                    }
                ),
                None => format!("bundled photo {own}"),
            }));
            fields.extend(shown_as.photo_problem.map(Field::note));
        }
        _ => {
            let seen = own.clone();
            fields.push(
                Field::text(raw, src, "Path")
                    .valued((!fresh && !own.is_empty()).then(|| json!(own)))
                    .falling_back("images/hero.png")
                    .checking(|text| {
                        let empty = text.trim().is_empty();
                        empty.then(|| "Enter an asset path such as images/hero.png".into())
                    })
                    .literal()
                    .clearing(None)
                    .trying(move |raw, value| {
                        let own = text_at(raw, src).unwrap_or_default();
                        let holds = src == "src" || text_at(raw, "fill.type") == Some("image");
                        if !holds || (own.starts_with(PHOTO_PREFIX) && own != seen) {
                            return refuse(CHANGED_BY_ANOTHER);
                        }
                        Ok(vec![set(src, shown(&value).trim())])
                    }),
            );
        }
    }
    let seen = own.clone();
    fields.push(
        Field::new(raw, src, "Pick photo", Control::Photo)
            .clearing(None)
            .trying(move |raw, value| {
                if !still(raw, src, &seen) {
                    return refuse(CHANGED_BY_ANOTHER);
                }
                Ok(vec![set(src, value)])
            }),
    );
    let fits = options(&[("cover", "Cover"), ("contain", "Contain"), ("fill", "Fill")]);
    let own = text_at(raw, fit).unwrap_or("cover");
    fields.push(Field::choice(raw, fit, "Fit", fits).valued(Some(json!(own))));
    fields
}

fn stroke(raw: &Value) -> Vec<Field> {
    if at(raw, "stroke").is_none_or(Value::is_null) {
        return vec![Field::button("stroke", "Add stroke", |_| {
            vec![set("stroke", json!({"color": "#000000", "width": 1}))]
        })];
    }
    let sides = with_default("Inside", &[("center", "Center"), ("outside", "Outside")]);
    let dash = at(raw, "stroke.dash")
        .and_then(Value::as_array)
        .map(|dash| dash.iter().map(shown).collect::<Vec<_>>().join(" "));
    vec![
        Field::color(raw, "stroke.color", "Color").resetting(),
        Field::length(raw, "stroke.width", "Width").resetting(),
        Field::choice(raw, "stroke.align", "Align", sides),
        Field::text(raw, "stroke.dash", "Dash")
            .valued(dash.map(Value::from))
            .falling_back("solid, or 4 2")
            .checking(|text| {
                let mut parts = text
                    .split([' ', ',', '\t'])
                    .filter(|part| !part.is_empty())
                    .peekable();
                let valid = parts.peek().is_some()
                    && parts.all(|part| part.parse().is_ok_and(|part: f64| part > 0.0));
                (!valid).then(|| {
                    "Enter positive numbers separated by spaces, such as 4 2, or leave it empty for a solid line".into()
                })
            })
            .writing(|_, value| {
                let parts = value.as_str().unwrap_or_default();
                let dash: Vec<Value> = parts
                    .split([' ', ','])
                    .filter(|part| !part.is_empty())
                    .map(|part| part.parse().map_or(json!(part), num))
                    .collect();
                vec![set("stroke.dash", dash)]
            }),
        Field::button("stroke", "Remove stroke", |_| vec![remove("stroke")]),
    ]
}

fn radius(shown_as: &Shown) -> Vec<Field> {
    let raw = shown_as.raw;
    let own = at(raw, "radius");
    let corners = shown_as.apart.radius.unwrap_or(uneven(own));
    let mut fields = vec![split(raw, "radius", "Radius", corners)];
    if corners {
        fields.extend(four(raw, "radius", "Radius", &CORNERS, false));
    } else {
        fields[0].clear = None;
        fields.push(
            Field::length(raw, "radius", "All corners")
                .valued(even(own))
                .falling_back(if uneven(own) { "Mixed" } else { "0" }),
        );
    }
    fields
}

const EFFECTS: &[(&str, &str)] = &[
    ("drop-shadow", "Drop shadow"),
    ("inner-shadow", "Inner shadow"),
    ("layer-blur", "Layer blur"),
    ("background-blur", "Background blur"),
];

fn new_effect(kind: &str) -> Value {
    match kind {
        "layer-blur" => json!({"type": kind, "radius": 4}),
        "background-blur" => json!({"type": kind, "radius": 12}),
        _ => json!({"type": kind, "x": 0, "y": 4, "blur": 8, "spread": 0, "color": "#00000033"}),
    }
}

/// The same effect as another kind, keeping the values both have.
fn as_kind(effect: &Value, kind: &str) -> Value {
    let mut next = new_effect(kind);
    for (key, value) in next.as_object_mut().into_iter().flatten() {
        if key != "type"
            && let Some(own) = effect.get(key.as_str())
        {
            *value = own.clone();
        }
    }
    next
}

/// Puts the value of a new effect back.
fn effect_reset(raw: &Value, index: usize, key: &str) -> Option<Vec<FieldChange>> {
    let effect = at(raw, "effects")?.get(index)?;
    let usual = new_effect(type_of(effect)).get(key)?.clone();
    if effect.get(key) == Some(&usual) {
        return None;
    }
    Some(relisted(raw, "effects", |list| list[index][key] = usual))
}

fn effects(raw: &Value) -> Vec<Field> {
    let list = at(raw, "effects").and_then(Value::as_array);
    let mut fields = Vec::new();
    fields.push(
        Field::new(raw, "effects", "Reset effects", Control::Reset)
            .clearing(Some(vec![unset("effects")])),
    );
    if list.is_none_or(Vec::is_empty) {
        fields.push(Field::note("No effects"));
    }
    for (index, effect) in list.into_iter().flatten().enumerate() {
        let number = index + 1;
        if effect.is_string() {
            let token = Field {
                tokens: &["shadow"],
                ..Field::new(
                    &Value::Null,
                    "effects",
                    &format!("Effect {number}"),
                    Control::Token,
                )
            };
            fields.push(
                Field {
                    path: format!("effects.{index}"),
                    ..token
                }
                .valued(Some(effect.clone()))
                .writing(move |raw, value| {
                    relisted(raw, "effects", |list| {
                        // A token can stand for several shadows.
                        let instead = match value {
                            Value::Array(effects) => effects,
                            effect => vec![effect],
                        };
                        if index < list.len() {
                            list.splice(index..=index, instead);
                        }
                    })
                }),
            );
        } else {
            let kind = type_of(effect);
            let choice = Field::new(
                &Value::Null,
                "effects",
                &format!("Effect {number}"),
                Control::Choice(options(EFFECTS)),
            );
            fields.push(
                Field {
                    path: format!("effects.{index}"),
                    ..choice
                }
                .valued(Some(json!(kind)))
                .writing(move |raw, value| {
                    relisted(raw, "effects", |list| {
                        if let Some(item) = list.get_mut(index) {
                            *item = as_kind(item, value.as_str().unwrap_or_default());
                        }
                    })
                }),
            );
            if kind.ends_with("shadow") {
                for (key, label, short) in [
                    ("x", "x", "X"),
                    ("y", "y", "Y"),
                    ("blur", "blur", "B"),
                    ("spread", "spread", "S"),
                ] {
                    let min = (key == "blur").then_some(0.0);
                    let field =
                        Field::number(&Value::Null, "", &format!("Effect {number} {label}"), min);
                    let field = in_list(field, "effects", index, key, effect.get(key))
                        .clearing(effect_reset(raw, index, key));
                    fields.push(Field {
                        short: Some(short),
                        ..field
                    });
                }
                let color = Field::color(&Value::Null, "", "Color");
                let color = in_list(color, "effects", index, "color", effect.get("color"));
                fields.push(color.clearing(effect_reset(raw, index, "color")));
            } else {
                let blur = Field::number(&Value::Null, "", "Radius", Some(0.0));
                let blur = in_list(blur, "effects", index, "radius", effect.get("radius"));
                fields.push(blur.clearing(effect_reset(raw, index, "radius")));
            }
        }
        fields.push(Field::button(
            &format!("effects.{index}"),
            &format!("Remove effect {number}"),
            move |raw| relisted(raw, "effects", |list| drop(list.remove(index))),
        ));
    }
    let add = Field::new(
        &Value::Null,
        "effects.new",
        "Add",
        Control::Choice(with_default("Add effect", EFFECTS)),
    );
    fields.push(add.valued(Some(json!(""))).writing(|raw, value| {
        relisted(raw, "effects", |list| {
            if let Some(kind) = value.as_str().filter(|kind| !kind.is_empty()) {
                list.push(new_effect(kind));
            }
        })
    }));
    let token = Field {
        tokens: &["shadow"],
        ..Field::new(&Value::Null, "effects.token", "Shadow", Control::Token)
    };
    fields.push(
        token
            .falling_back("Shadow token")
            .writing(|raw, value| relisted(raw, "effects", |list| list.push(value))),
    );
    fields
}

fn text(raw: &Value, node: &LayoutNode) -> Vec<Field> {
    let content = Control::Text {
        lines: true,
        may_be_empty: true,
    };
    let style = raw.get("style").filter(|style| !style.is_null());
    let resolved = |key: &str| {
        at(&node.resolved, &format!("textStyle.{key}"))
            .map(shown)
            .unwrap_or_default()
    };
    let bound = style.is_some_and(is_token);
    let mut fields = vec![
        Field::new(raw, "text", "Content", content).clearing(None),
        Field {
            tokens: &["typography"],
            ..Field::new(raw, "style", "Style", Control::Token)
        }
        .falling_back(if style.is_some() { "Custom" } else { "Default" }),
    ];
    if !bound {
        let weights: Options = std::iter::once((String::new(), "Default".to_owned()))
            .chain((1..10).map(|step| (format!("{step}00"), format!("{step}00"))))
            .collect();
        let weight = at(raw, "style.fontWeight").map(|weight| json!(shown(weight)));
        fields.extend([
            Field::text(raw, "style.fontFamily", "Font").falling_back(resolved("fontFamily")),
            Field::number(raw, "style.fontSize", "Size", Some(1.0))
                .falling_back(resolved("fontSize")),
            Field::choice(raw, "style.fontWeight", "Weight", weights)
                .valued(weight)
                .writing(
                    |_, value| match value.as_str().and_then(|text| text.parse().ok()) {
                        Some(weight) => vec![set("style.fontWeight", num(weight))],
                        None => vec![unset("style.fontWeight")],
                    },
                ),
            Field::number(raw, "style.lineHeight", "Line height", Some(0.0))
                .falling_back(resolved("lineHeight")),
            Field::number(raw, "style.letterSpacing", "Letter spacing", None).falling_back("0"),
        ]);
    }
    let choice =
        |path: &str, label, list| Field::choice(raw, path, label, with_default("Default", list));
    fields.extend([
        choice(
            "align",
            "Align",
            &[
                ("left", "Left"),
                ("center", "Center"),
                ("right", "Right"),
                ("justify", "Justify"),
            ][..],
        ),
        whole(raw, "maxLines", "Max lines").falling_back("No limit"),
        choice(
            "overflow",
            "Overflow",
            &[("clip", "Clip"), ("ellipsis", "Ellipsis")],
        ),
        choice(
            "textDecoration",
            "Decoration",
            &[("underline", "Underline"), ("line-through", "Line through")],
        ),
    ]);
    fields
}

fn scroll(raw: &Value, node: &LayoutNode) -> Vec<Field> {
    let axes = with_default(
        "No scroll",
        &[("x", "Horizontal"), ("y", "Vertical"), ("both", "Both")],
    );
    let axis = text_at(raw, "scroll.axis").unwrap_or_default();
    let mut fields = vec![Field::removing(raw, "scroll.axis", "Axis", axes, "scroll")];
    for (key, path, label) in [("x", "scroll.x", "X offset"), ("y", "scroll.y", "Y offset")] {
        if axis == key || axis == "both" {
            let field = Field::number(raw, path, label, Some(0.0));
            fields.push(field.falling_back("0").resetting());
            let laid = node.scroll.as_ref().and_then(|scroll| {
                Some(if key == "x" {
                    (scroll.requested_x?, scroll.x)
                } else {
                    (scroll.requested_y?, scroll.y)
                })
            });
            fields.extend(laid.map(|(wanted, given)| {
                let (wanted, given) = (num(wanted), num(given));
                Field::note(format!(
                    "requested {}, shown {}",
                    shown(&wanted),
                    shown(&given)
                ))
            }));
        }
    }
    fields
}

const STATE_KEEPS: &str = "A state cannot change these: edit these with node set platformSet.<form>.<path>, or in the screen file";

fn visibility(shown_as: &Shown) -> Vec<Field> {
    let raw = shown_as.raw;
    let mut fields = vec![
        Field::new(raw, "visible", "Visible", Control::Check).falling_back("true"),
        Field::new(raw, "opacity", "Opacity", Control::Number(Numbers::share())).falling_back("1"),
    ];
    let only = text_at(raw, "platform").filter(|form| FORMS.iter().any(|(id, _)| id == form));
    if shown_as.in_state {
        fields.extend(only.map(|form| Field::note(format!("Only {}", form_label(form)))));
    } else if !shown_as.is_root {
        let forms = with_default(
            "iOS and Android",
            &[("ios", "Only iOS"), ("android", "Only Android")],
        );
        fields.push(Field::choice(raw, "platform", "Exists on", forms));
    }
    let whole = shown_as.in_component;
    let id = super::value::id_of(raw).to_owned();
    let mut has_own = false;
    for (form, label) in FORMS {
        let own = platform::entries(raw, form);
        if own.is_empty() {
            continue;
        }
        has_own = true;
        let title = format!("On {label}, instead of the values in the other sections");
        fields.push(Field::new(&Value::Null, "", &title, Control::Heading));
        for (path, value) in own {
            let text = platform::value_text(&value);
            if shown_as.in_state {
                fields.push(Field::note(format!("{path} {text}")).literal());
                continue;
            }
            let control = Control::Text {
                lines: false,
                may_be_empty: true,
            };
            let at = path.clone();
            fields.push(Field {
                named: Some(format!("change {label} {path} of {id}")),
                ..Field::new(&Value::Null, "", &path, control)
                    .known_as(format!("platformSet.{form}.{path}"))
                    .valued(Some(json!(text)))
                    .checking(|text| {
                        let empty = text.trim().is_empty();
                        empty.then(|| "Enter a value, or \"\" for an empty text".into())
                    })
                    .literal()
                    .clearing(Some(platform::unset_value(raw, form, &path)))
                    .trying(move |raw, value| {
                        let value = platform::read_value(&shown(&value));
                        platform::set_value(raw, form, &at, value, whole, false)
                    })
            });
        }
    }
    if !shown_as.in_state {
        fields.push(Field::new(
            &Value::Null,
            "platformSet",
            "Use another value on one platform",
            Control::AddPlatformValue,
        ));
    } else if has_own || only.is_some() {
        fields.push(Field::note(STATE_KEEPS));
    }
    fields
}

/// Another value for one platform, from the small form below the others.
pub fn platform_value(
    raw: &Value,
    form: &str,
    path: &str,
    text: &str,
    whole: bool,
) -> Result<Vec<FieldChange>, Refused> {
    let (path, text) = (path.trim(), text.trim());
    if path.is_empty() || text.is_empty() {
        return refuse("Enter a property such as size.h and its value");
    }
    platform::set_value(raw, form, path, platform::read_value(text), whole, true)
}

const ENTER: &[(&str, &str)] = &[
    ("fade", "Fade in"),
    ("slide-up", "Slide up"),
    ("slide-down", "Slide down"),
    ("slide-left", "Slide left"),
    ("slide-right", "Slide right"),
    ("scale", "Grow"),
    ("pop", "Pop"),
];
const LOOP: &[(&str, &str)] = &[
    ("spin", "Spin"),
    ("pulse", "Pulse"),
    ("shimmer", "Shimmer"),
    ("bounce", "Bounce"),
    ("blink", "Blink"),
    ("slide", "Slide across"),
];
const PRESS: &[(&str, &str)] = &[
    ("highlight", "Highlight"),
    ("ripple", "Ripple"),
    ("scale", "Shrink"),
    ("none", "None"),
];

fn motion(raw: &Value) -> Vec<Field> {
    let kind = |path: &str| text_at(raw, path).unwrap_or_default();
    let choice = |path, label, first, list, whole| {
        Field::removing(raw, path, label, with_default(first, list), whole)
    };
    let mut fields = vec![choice(
        "motion.enter.type",
        "Appears",
        "None",
        ENTER,
        "motion.enter",
    )];
    if at(raw, "motion.enter").is_some() {
        let usual = match kind("motion.enter.type") {
            "fade" | "scale" => 250,
            "pop" => 450,
            _ => 350,
        };
        fields.push(Field::time(raw, "motion.enter.duration", "Duration", usual).resetting());
        fields.push(Field::time(raw, "motion.enter.delay", "Delay", 0).resetting());
        if !children(raw).is_empty() {
            fields.push(Field::time(raw, "motion.enter.stagger", "Stagger", 0).resetting());
        }
        let curve = at(raw, "motion.enter.easing");
        let mut curves = with_default("Default curve", EASINGS);
        let mut value = curve.cloned();
        if curve.is_some_and(Value::is_array) {
            curves.push(("custom".into(), "Custom".into()));
            value = Some(json!("custom"));
        }
        fields.push(
            Field::choice(raw, "motion.enter.easing", "Curve", curves)
                .valued(value)
                .clearing(None)
                .writing(|_, value| match value.as_str() {
                    Some("custom") => Vec::new(),
                    Some("") | None => vec![reset("motion.enter.easing")],
                    Some(_) => vec![set("motion.enter.easing", value)],
                }),
        );
    }
    fields.push(choice(
        "motion.loop.type",
        "Repeats",
        "None",
        LOOP,
        "motion.loop",
    ));
    if at(raw, "motion.loop").is_some() {
        let usual = match kind("motion.loop.type") {
            "spin" | "bounce" => 900,
            "pulse" => 1600,
            "shimmer" => 1400,
            "blink" => 1060,
            "slide" => 1500,
            _ => 1000,
        };
        fields.push(Field::time(raw, "motion.loop.duration", "One round", usual).resetting());
    }
    fields.push(choice(
        "motion.press",
        "When pressed",
        "Platform default",
        PRESS,
        "motion.press",
    ));
    fields
}

fn component(raw: &Value, file: Option<&Value>) -> Vec<Field> {
    let mut fields = Vec::new();
    let entries = |key: &str| {
        file.and_then(|file| file.get(key)?.as_object())
            .cloned()
            .unwrap_or_else(Map::new)
    };
    for (axis, values) in entries("variants") {
        let values = values.as_array().cloned().unwrap_or_default();
        let path = format!("variant.{axis}");
        let mut list = vec![(String::new(), "Default".to_owned())];
        list.extend(values.iter().map(|value| (value.to_string(), shown(value))));
        let own = at(raw, &path).map(|value| json!(value.to_string()));
        let field = Field::choice(raw, &path, &axis, list).valued(own);
        fields.push(field.writing(move |_, value| {
            match value
                .as_str()
                .and_then(|text| serde_json::from_str(text).ok())
            {
                Some(value) => vec![set(&path, Value::clone(&value))],
                None => vec![unset(&path)],
            }
        }));
    }
    for (name, prop) in entries("props") {
        let path = format!("props.{name}");
        let usual = prop.get("default").map(shown).unwrap_or_default();
        let control = match type_of(&prop) {
            "boolean" => Control::Check,
            "icon" => Control::Icon,
            "color" => Control::Color,
            "number" => Control::Number(Numbers {
                step: 1.0,
                ..Numbers::default()
            }),
            _ => Control::Text {
                lines: false,
                may_be_empty: true,
            },
        };
        let tokens: &[&str] = if control == Control::Color {
            &["color"]
        } else {
            &[]
        };
        let field = Field::new(raw, &path, &name, control).falling_back(usual);
        fields.push(Field { tokens, ..field });
    }
    fields
}

/// How the panel itself shows the layer, until another one is selected.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Apart {
    pub padding: Option<bool>,
    pub radius: Option<bool>,
    /// The picture is about to become a file whose path is not typed yet.
    pub asset: bool,
}

pub struct Shown<'a> {
    pub raw: &'a Value,
    pub node: &'a LayoutNode,
    /// The file of the component an instance shows.
    pub component: Option<&'a Value>,
    pub is_root: bool,
    pub in_state: bool,
    pub in_component: bool,
    /// The project's own tolerances for comparing.
    pub tolerances: Option<&'a Value>,
    pub apart: Apart,
    /// What the device keeps clear at each edge.
    pub insets: &'a [f64],
    /// Why the bundled photo of the layer cannot be shown.
    pub photo_problem: Option<&'a str>,
}

/// Leaves no empty comparison settings behind.
fn clear_compare(raw: &Value, key: &str) -> Vec<FieldChange> {
    let Some(own) = at(raw, "compare").and_then(Value::as_object) else {
        return Vec::new();
    };
    if !own.contains_key(key) {
        return Vec::new();
    }
    let kept = own
        .iter()
        .any(|(name, value)| name != key && !(name == "ignore" && *value == json!(false)));
    vec![if kept {
        unset(&format!("compare.{key}"))
    } else {
        remove("compare")
    }]
}

fn compare(raw: &Value, defaults: Option<&Value>) -> Vec<Field> {
    let clearing = |key: &str| {
        let clear = clear_compare(raw, key);
        Some(clear).filter(|clear| !clear.is_empty())
    };
    let mut fields = vec![
        Field::new(raw, "compare.ignore", "Ignore", Control::Check)
            .clearing(clearing("ignore"))
            .writing(|raw, value| {
                if value == json!(true) {
                    vec![set("compare.ignore", true)]
                } else {
                    clear_compare(raw, "ignore")
                }
            }),
    ];
    for (key, label) in [
        ("position", "Position tolerance"),
        ("size", "Size tolerance"),
        ("colorDeltaE", "Color tolerance"),
        ("fontSize", "Font size tolerance"),
    ] {
        let usual = defaults.and_then(|all| all.get(key)).map(shown);
        fields.push(
            Field::number(raw, &format!("compare.{key}"), label, Some(0.0))
                .falling_back(usual.unwrap_or_default())
                .clearing(clearing(key)),
        );
    }
    if at(raw, "imported").is_some() {
        fields.push(Field::note(
            "Imported from sampled values. Check this node against the running app, then mark it as reviewed to remove the imported mark.",
        ));
        let id = super::value::id_of(raw);
        fields.push(Field {
            named: Some(format!("mark {id} as reviewed")),
            ..Field::button("imported", "Mark as reviewed", |_| vec![remove("imported")])
        });
    }
    fields
}

pub fn sections(shown: &Shown) -> Vec<Section> {
    let raw = shown.raw;
    let kind = type_of(raw);
    let mut all = vec![("Identity", identity(raw))];
    if kind == "instance" {
        let fields = component(raw, shown.component);
        if !fields.is_empty() {
            all.push(("Component", fields));
        }
    }
    if matches!(kind, "frame" | "group") {
        all.push(("Layout", layout(shown)));
    }
    all.push(("Size", size(raw, shown.node)));
    if !shown.is_root {
        all.push(("Position", position(raw)));
    }
    if kind == "text" {
        all.push(("Text", text(raw, shown.node)));
    }
    if kind == "image" {
        all.push(("Image", source(shown, "src", "fit")));
    }
    if kind == "icon" {
        let icon = Field::new(raw, "src", "Icon", Control::Icon).clearing(None);
        all.push(("Icon", vec![icon]));
    }
    if !matches!(kind, "instance" | "group") {
        all.push(("Fill", fill(shown)));
    }
    if !matches!(kind, "instance" | "group" | "text" | "icon") {
        all.push(("Stroke", stroke(raw)));
    }
    if matches!(kind, "frame" | "rect" | "image") {
        all.push(("Radius", radius(shown)));
    }
    if kind != "instance" {
        all.push(("Effects", effects(raw)));
    }
    if kind == "frame" {
        all.push(("Scroll", scroll(raw, shown.node)));
    }
    all.push(("Visibility", visibility(shown)));
    all.push(("Motion", motion(raw)));
    all.push(("Compare", compare(raw, shown.tolerances)));
    if shown.in_component && !shown.is_root {
        all.push(("Component slot", vec![Field::text(raw, "slot", "Slot")]));
    } else if !shown.in_component
        && let Some(slot) = text_at(raw, "slot")
    {
        all.push(("Component slot", vec![Field::note(slot).literal()]));
    }
    all.into_iter()
        .map(|(title, fields)| Section { title, fields })
        .collect()
}

fn shadow_effect(layer: &Value) -> Option<Value> {
    layer.as_object()?;
    let part = |key: &str| layer.get(key).cloned().unwrap_or(num(0.0));
    let inset = layer.get("inset") == Some(&json!(true));
    let color = layer.get("color").cloned();
    Some(object([
        (
            "type",
            json!(if inset { "inner-shadow" } else { "drop-shadow" }),
        ),
        ("x", part("offsetX")),
        ("y", part("offsetY")),
        ("blur", part("blur")),
        ("spread", part("spread")),
        ("color", color.unwrap_or(json!("#00000033"))),
    ]))
}

/// The values a style token stands for, for editing them in place.
pub fn detached(kind: &str, value: Value) -> Option<Value> {
    match kind {
        "typography" => value.is_object().then_some(value),
        "shadow" => {
            let layers = match value {
                Value::Array(layers) => layers,
                layer => vec![layer],
            };
            let effects: Vec<Value> = layers.iter().filter_map(shadow_effect).collect();
            Some(effects)
                .filter(|effects| !effects.is_empty())
                .map(Value::from)
        }
        _ => Some(value),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node() -> LayoutNode {
        serde_json::from_value(json!({"id": "a", "type": "frame", "box": [0, 0, 120.4, 50],
            "size": {}, "resolved": {}, "tokens": {}, "children": []}))
        .unwrap()
    }

    fn shown_as<'a>(raw: &'a Value, node: &'a LayoutNode) -> Shown<'a> {
        Shown {
            raw,
            node,
            component: None,
            is_root: false,
            in_state: false,
            in_component: false,
            tolerances: None,
            apart: Apart::default(),
            insets: &[],
            photo_problem: None,
        }
    }

    fn fields(raw: &Value) -> Vec<Field> {
        fields_apart(raw, Apart::default())
    }

    fn fields_apart(raw: &Value, apart: Apart) -> Vec<Field> {
        let node = node();
        let shown = Shown {
            apart,
            ..shown_as(raw, &node)
        };
        sections(&shown)
            .into_iter()
            .flat_map(|section| section.fields)
            .collect()
    }

    fn field(raw: &Value, label: &str) -> Field {
        fields(raw)
            .into_iter()
            .find(|field| field.label == label)
            .unwrap_or_else(|| panic!("no {label}"))
    }

    fn writes(raw: &Value, label: &str, value: Value) -> Vec<FieldChange> {
        (field(raw, label).write)(raw, value).unwrap()
    }

    #[test]
    fn padding_is_written_as_one_until_it_is_taken_apart() {
        let raw = json!({"id": "a", "type": "frame", "layout": {"mode": "row", "padding": 8}});
        assert_eq!(
            writes(&raw, "Padding left", json!(12)),
            [set("layout.padding", 12)]
        );
        let apart = Apart {
            padding: Some(true),
            ..Apart::default()
        };
        let left = |raw: &Value| {
            let mut fields = fields_apart(raw, apart).into_iter();
            fields.find(|field| field.label == "Padding left").unwrap()
        };
        assert_eq!(
            (left(&raw).write)(&raw, json!(12)).unwrap(),
            [set("layout.padding", json!([8, 8, 8, 12]))]
        );
        let uneven = json!({"id": "a", "type": "frame", "layout": {"mode": "row", "padding": [8, 8, 8, 12]}});
        assert_eq!(
            writes(&uneven, "Padding left", json!(8)),
            [set("layout.padding", 8)]
        );
        assert_eq!(
            field(&uneven, "Padding left").clear,
            Some(vec![set("layout.padding", json!([8, 8, 8, 0]))])
        );
    }

    #[test]
    fn a_picture_comes_from_a_seed_a_file_or_a_photo() {
        let raw = json!({"id": "a", "type": "image", "src": "placeholder:one"});
        assert_eq!(field(&raw, "Seed").value, Some(json!("one")));
        assert_eq!(
            writes(&raw, "Seed", json!("two")),
            [set("src", "placeholder:two")]
        );
        assert_eq!(
            field(&raw, "Seed").parse(&"x".repeat(65)),
            Err("Use 64 characters or fewer (this is 65)".into())
        );
        assert_eq!(writes(&raw, "Source", json!("asset")), []);
        let asset = Apart {
            asset: true,
            ..Apart::default()
        };
        let path = fields_apart(&raw, asset)
            .into_iter()
            .find(|field| field.label == "Path");
        let path = path.unwrap();
        assert_eq!(path.value, None);
        assert_eq!(
            (path.write)(&raw, json!(" images/hero.png ")).unwrap(),
            [set("src", "images/hero.png")]
        );
        let photo = json!({"id": "a", "type": "image", "src": "photo:burger"});
        assert_eq!(
            writes(&photo, "Source", json!("placeholder")),
            [set("src", "placeholder:a")]
        );
        // Someone chose another picture in the meantime.
        assert!((path.write)(&photo, json!("images/hero.png")).is_err());
        assert!((field(&raw, "Pick photo").write)(&photo, json!("photo:cat")).is_err());
    }

    #[test]
    fn values_of_one_platform_are_listed_and_changed() {
        let raw = json!({"id": "a", "type": "rect", "platformSet": {"ios": {"size.h": 64}}});
        let height = field(&raw, "size.h");
        assert_eq!(height.path, "platformSet.ios.size.h");
        let whole =
            json!({"id": "a", "type": "text", "platformSet": {"ios": {"style": {"fontSize": 14}}}});
        let style = field(&whole, "style");
        assert!(!style.is_bound(), "a value written as JSON is no token");
        assert_eq!(height.named.as_deref(), Some("change iOS size.h of a"));
        assert!(height.parse(" ").is_err());
        assert_eq!(
            (height.write)(&raw, json!("48")).unwrap(),
            [set("platformSet.ios.size.h", 48)]
        );
        assert_eq!(height.clear, Some(vec![unset("platformSet")]));
        assert!(platform_value(&raw, "android", "", "4", false).is_err());
        assert!(platform_value(&raw, "ios", "size.h", "4", false).is_err());
        let node = node();
        let state = Shown {
            in_state: true,
            ..shown_as(&raw, &node)
        };
        let notes: Vec<_> = visibility(&state)
            .into_iter()
            .filter(|field| field.control == Control::Note)
            .map(|field| field.label)
            .collect();
        assert_eq!(notes, ["size.h 64", STATE_KEEPS]);
    }

    #[test]
    fn the_arrow_keys_step_by_eight_with_shift() {
        let stepped = |label: &str, text: &str, up, big| {
            let raw = json!({"id": "a", "type": "rect"});
            let Control::Number(numbers) = field(&raw, label).control else {
                panic!("{label} is no number");
            };
            numbers.stepped(text, "1", up, big)
        };
        assert_eq!(stepped("X", "10", true, true).as_deref(), Some("18"));
        assert_eq!(stepped("X", "", false, false).as_deref(), Some("0"));
        assert_eq!(
            stepped("Opacity", "1", false, true).as_deref(),
            Some("0.75")
        );
        assert_eq!(
            stepped("Opacity", "0.95", true, false).as_deref(),
            Some("1")
        );
        assert_eq!(stepped("X", "{space.md}", true, false), None);
    }

    #[test]
    fn an_effect_keeps_its_values_as_another_kind_and_resets_them() {
        let raw = json!({"id": "a", "type": "rect", "effects": [
            {"type": "drop-shadow", "x": 0, "y": 9, "blur": 8, "spread": 0, "color": "#00000033"}]});
        let FieldChange::Set { value, .. } =
            writes(&raw, "Effect 1", json!("inner-shadow")).remove(0)
        else {
            panic!("no effects");
        };
        assert_eq!(
            (type_of(&value[0]), &value[0]["y"]),
            ("inner-shadow", &json!(9))
        );
        assert_eq!(field(&raw, "Effect 1 blur").clear, None);
        let Some(FieldChange::Set { value, .. }) = field(&raw, "Effect 1 y")
            .clear
            .map(|mut clear| clear.remove(0))
        else {
            panic!("no reset");
        };
        assert_eq!(value[0]["y"], 4);
    }

    #[test]
    fn a_first_position_gets_both_axes() {
        let raw = json!({"id": "a", "type": "rect"});
        assert_eq!(
            writes(&raw, "X", json!(5)),
            [set("position.x", 5), set("position.y", 0)]
        );
    }

    #[test]
    fn fixing_a_width_starts_from_what_is_shown() {
        let raw = json!({"id": "a", "type": "rect", "size": {"w": "fill"}});
        assert_eq!(field(&raw, "Width").value, None);
        assert_eq!(
            writes(&raw, "Width mode", json!("fixed")),
            [set("size.w", 120)]
        );
        assert_eq!(writes(&raw, "Width mode", json!("")), [unset("size.w")]);
    }

    #[test]
    fn changing_the_fill_kind_keeps_the_color() {
        let raw = json!({"id": "a", "type": "rect", "fill": "#112233"});
        let FieldChange::Set { value, .. } = writes(&raw, "Type", json!("linear")).remove(0) else {
            panic!("no fill");
        };
        assert_eq!(value["stops"][0]["color"], "#112233");
        assert_eq!(writes(&raw, "Type", json!("none")), [remove("fill")]);
    }

    #[test]
    fn effects_change_in_place() {
        let raw =
            json!({"id": "a", "type": "rect", "effects": [{"type": "layer-blur", "radius": 4}]});
        let add = fields(&raw)
            .into_iter()
            .find(|field| field.path == "effects.new")
            .unwrap();
        let FieldChange::Set { value, .. } =
            (add.write)(&raw, json!("drop-shadow")).unwrap().remove(0)
        else {
            panic!("no effects");
        };
        assert_eq!(value.as_array().unwrap().len(), 2);
        let gone = fields(&raw)
            .into_iter()
            .find(|field| field.label == "Remove effect 1")
            .unwrap();
        assert_eq!((gone.write)(&raw, Value::Null).unwrap(), [unset("effects")]);
    }

    #[test]
    fn a_detached_shadow_keeps_every_layer() {
        let raw = json!({"id": "a", "type": "rect",
            "effects": ["{shadow.card}", {"type": "layer-blur", "radius": 4}]});
        let token = json!([
            {"offsetX": 0, "offsetY": 1, "blur": 2, "color": "#00000011"},
            {"offsetX": 0, "offsetY": 8, "blur": 24, "color": "#00000022", "inset": true}]);
        let field = fields(&raw)
            .into_iter()
            .find(|field| field.path == "effects.0")
            .unwrap();
        let value = detached("shadow", token).unwrap();
        let FieldChange::Set { value, .. } = (field.write)(&raw, value).unwrap().remove(0) else {
            panic!("no effects");
        };
        let kinds: Vec<_> = value.as_array().unwrap().iter().map(type_of).collect();
        assert_eq!(kinds, ["drop-shadow", "inner-shadow", "layer-blur"]);
    }

    #[test]
    fn typed_values_are_checked() {
        let raw = json!({"id": "a", "type": "rect"});
        assert_eq!(field(&raw, "Opacity").parse("0.5"), Ok(json!(0.5)));
        assert!(field(&raw, "Opacity").parse("2").is_err());
        assert_eq!(
            field(&raw, "All corners").parse("{radius.md}"),
            Ok(json!("{radius.md}"))
        );
        let solid = json!({"id": "a", "type": "rect", "fill": "#112233"});
        assert_eq!(
            field(&solid, "Color").parse("#aabbcc"),
            Ok(json!("#AABBCC"))
        );
        assert_eq!(field(&solid, "Color").parse("abc"), Ok(json!("#ABC")));
        assert!(field(&solid, "Color").parse("red").is_err());
        assert_eq!(
            wrong_token(LENGTHS, "color.ink", "color").unwrap(),
            "color.ink is a color token, but this field needs a dimension, number, fontWeight or duration token"
        );
        assert_eq!(wrong_token(LENGTHS, "space.md", "number"), None);
    }

    #[test]
    fn safe_edges_stay_in_order() {
        let raw = json!({"safeArea": ["bottom"]});
        assert_eq!(
            toggled_edge(&raw, "top"),
            [set("safeArea", vec!["top", "bottom"])]
        );
        assert_eq!(toggled_edge(&raw, "bottom"), [unset("safeArea")]);
    }
}
