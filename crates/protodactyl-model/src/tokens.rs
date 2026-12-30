use std::collections::BTreeMap;

use serde_json::{Map, Value};

use crate::color::Color;
use crate::error::{ErrorCode, ProtodactylError, Result};
use crate::id::is_kebab;
use crate::suggest::closest;
use crate::value::{ColorValue, TokenRef};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenType {
    Color,
    Dimension,
    Number,
    Typography,
    FontFamily,
    FontWeight,
    Duration,
    Shadow,
}

impl TokenType {
    pub fn as_str(self) -> &'static str {
        match self {
            TokenType::Color => "color",
            TokenType::Dimension => "dimension",
            TokenType::Number => "number",
            TokenType::Typography => "typography",
            TokenType::FontFamily => "fontFamily",
            TokenType::FontWeight => "fontWeight",
            TokenType::Duration => "duration",
            TokenType::Shadow => "shadow",
        }
    }

    pub fn parse(s: &str) -> Result<TokenType> {
        Ok(match s {
            "color" => TokenType::Color,
            "dimension" => TokenType::Dimension,
            "number" => TokenType::Number,
            "typography" => TokenType::Typography,
            "fontFamily" => TokenType::FontFamily,
            "fontWeight" => TokenType::FontWeight,
            "duration" => TokenType::Duration,
            "shadow" => TokenType::Shadow,
            _ => {
                return Err(invalid(format!("unknown token type {s:?}")).with_hint(
                    "use color, dimension, number, typography, fontFamily, fontWeight, duration or shadow",
                ));
            }
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum TokenValue {
    Single(Value),
    PerMode(BTreeMap<String, Value>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenType,
    pub value: TokenValue,
}

#[derive(Debug, Clone, PartialEq, Default)]
struct Meta {
    description: Option<Value>,
    extensions: Option<Value>,
}

impl Meta {
    fn read(obj: &Map<String, Value>) -> Meta {
        Meta {
            description: obj.get("$description").cloned(),
            extensions: obj.get("$extensions").cloned(),
        }
    }

    fn is_empty(&self) -> bool {
        self.description.is_none() && self.extensions.is_none()
    }

    fn write(&self, into: &mut Map<String, Value>) {
        if let Some(description) = &self.description {
            into.insert("$description".to_string(), description.clone());
        }
        if let Some(extensions) = &self.extensions {
            into.insert("$extensions".to_string(), extensions.clone());
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Tokens {
    pub modes: Vec<String>,
    entries: BTreeMap<String, Token>,
    token_meta: BTreeMap<String, Meta>,
    group_meta: BTreeMap<String, Meta>,
}

pub const SHADOW_FIELDS: [&str; 6] = ["color", "offsetX", "offsetY", "blur", "spread", "inset"];

const SHADOW_HINT: &str = "a shadow is {\"color\", \"offsetX\", \"offsetY\", \"blur\", \"spread\"} with numbers, or an array of them";

#[derive(Debug, Clone, PartialEq)]
pub struct ShadowLayer {
    pub color: ColorValue,
    pub offset_x: f64,
    pub offset_y: f64,
    pub blur: f64,
    pub spread: f64,
    pub inset: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolvedShadow {
    pub color: Color,
    pub offset_x: f64,
    pub offset_y: f64,
    pub blur: f64,
    pub spread: f64,
    pub inset: bool,
}

fn shadow_error(message: impl Into<String>) -> ProtodactylError {
    invalid(message).with_hint(SHADOW_HINT)
}

fn shadow_number(
    map: &Map<String, Value>,
    field: &str,
    label: &str,
    required: bool,
) -> Result<f64> {
    match map.get(field) {
        Some(Value::Number(number)) => Ok(number.as_f64().unwrap_or_default()),
        Some(Value::String(text)) => Err(shadow_error(format!(
            "{label}: \"{field}\" must be a number, found the string {text:?}; write 2, not \"2px\""
        ))),
        Some(other) => Err(shadow_error(format!(
            "{label}: \"{field}\" must be a number, found {other}"
        ))),
        None if required => Err(shadow_error(format!("{label} needs a number \"{field}\""))),
        None => Ok(0.0),
    }
}

fn shadow_layer(value: &Value, label: &str) -> Result<ShadowLayer> {
    let map = value
        .as_object()
        .ok_or_else(|| shadow_error(format!("{label} must be an object, found {value}")))?;
    for key in map.keys() {
        if SHADOW_FIELDS.contains(&key.as_str()) {
            continue;
        }
        let suggestion = match key.as_str() {
            "x" => Some("offsetX"),
            "y" => Some("offsetY"),
            "radius" | "blurRadius" => Some("blur"),
            "spreadRadius" => Some("spread"),
            other => closest(other, SHADOW_FIELDS.iter().copied()),
        };
        return Err(shadow_error(match suggestion {
            Some(good) => format!("{label} has no field {key:?}; did you mean \"{good}\"?"),
            None => format!("{label} has no field {key:?}"),
        }));
    }
    let color = match map.get("color") {
        Some(Value::String(text)) => ColorValue::try_from(text.clone())
            .map_err(|e| shadow_error(format!("{label}: {}", e.message)))?,
        Some(other) => {
            return Err(shadow_error(format!(
                "{label}: \"color\" must be a color string such as \"#0000001F\" or a token like \"{{color.shadow}}\", found {other}"
            )));
        }
        None => return Err(shadow_error(format!("{label} needs a \"color\""))),
    };
    let offset_x = shadow_number(map, "offsetX", label, true)?;
    let offset_y = shadow_number(map, "offsetY", label, true)?;
    let blur = shadow_number(map, "blur", label, true)?;
    let spread = shadow_number(map, "spread", label, false)?;
    if blur < 0.0 {
        return Err(shadow_error(format!(
            "{label}: \"blur\" cannot be negative, found {blur}"
        )));
    }
    let inset = match map.get("inset") {
        None => false,
        Some(Value::Bool(flag)) => *flag,
        Some(other) => {
            return Err(shadow_error(format!(
                "{label}: \"inset\" must be true or false, found {other}"
            )));
        }
    };
    Ok(ShadowLayer {
        color,
        offset_x,
        offset_y,
        blur,
        spread,
        inset,
    })
}

pub fn shadow_layers(value: &Value) -> Result<Vec<ShadowLayer>> {
    match value {
        Value::Object(_) => Ok(vec![shadow_layer(value, "the shadow")?]),
        Value::Array(items) if items.is_empty() => {
            Err(shadow_error("a shadow needs at least one layer"))
        }
        Value::Array(items) => items
            .iter()
            .enumerate()
            .map(|(index, item)| shadow_layer(item, &format!("shadow layer {index}")))
            .collect(),
        other => Err(shadow_error(format!(
            "a shadow must be an object or an array of objects, found {other}"
        ))),
    }
}

fn invalid(message: impl Into<String>) -> ProtodactylError {
    ProtodactylError::new(ErrorCode::InvalidValue, message)
}

fn group_type(obj: &Map<String, Value>, inherited: Option<TokenType>) -> Result<Option<TokenType>> {
    match obj.get("$type") {
        Some(Value::String(name)) => TokenType::parse(name).map(Some),
        Some(_) => Err(invalid("\"$type\" must be a string")),
        None => Ok(inherited),
    }
}

fn check_path(path: &str) -> Result<()> {
    if path.split('.').all(is_kebab) {
        Ok(())
    } else {
        Err(invalid(format!("invalid token path {path:?}"))
            .with_hint("token paths look like \"color.primary\""))
    }
}

impl Tokens {
    pub fn from_json(json: &Value) -> Result<Tokens> {
        let root = json
            .as_object()
            .ok_or_else(|| invalid("tokens must be a JSON object"))?;
        let modes = match root.get("$modes") {
            Some(Value::Array(items)) => items
                .iter()
                .map(|m| {
                    m.as_str()
                        .map(str::to_string)
                        .ok_or_else(|| invalid("$modes must be a list of strings"))
                })
                .collect::<Result<Vec<_>>>()?,
            _ => {
                return Err(invalid(
                    "tokens need a \"$modes\" list, e.g. [\"light\", \"dark\"]",
                ));
            }
        };
        let mut tokens = Tokens {
            modes,
            entries: BTreeMap::new(),
            token_meta: BTreeMap::new(),
            group_meta: BTreeMap::new(),
        };
        let root_type = group_type(root, None)?;
        let root_meta = Meta::read(root);
        if !root_meta.is_empty() {
            tokens.group_meta.insert(String::new(), root_meta);
        }
        for (key, value) in root {
            if !key.starts_with('$') {
                tokens.read_group(key, value, root_type)?;
            }
        }
        Ok(tokens)
    }

    fn read_group(
        &mut self,
        path: &str,
        value: &Value,
        inherited: Option<TokenType>,
    ) -> Result<()> {
        check_path(path)?;
        let obj = value
            .as_object()
            .ok_or_else(|| invalid(format!("token or group {path:?} must be an object")))?;
        let meta = Meta::read(obj);
        if obj.contains_key("$value") {
            let token = self.read_token(path, obj, inherited)?;
            self.entries.insert(path.to_string(), token);
            if !meta.is_empty() {
                self.token_meta.insert(path.to_string(), meta);
            }
            return Ok(());
        }
        if obj.contains_key("$type") && obj.keys().all(|key| key.starts_with('$')) {
            return Err(invalid(format!("token {path:?} needs a \"$value\"")));
        }
        if !meta.is_empty() {
            self.group_meta.insert(path.to_string(), meta);
        }
        let own = group_type(obj, inherited)?;
        for (key, child) in obj {
            if !key.starts_with('$') {
                self.read_group(&format!("{path}.{key}"), child, own)?;
            }
        }
        Ok(())
    }

    fn read_token(
        &self,
        path: &str,
        obj: &Map<String, Value>,
        inherited: Option<TokenType>,
    ) -> Result<Token> {
        let kind = match obj.get("$type") {
            Some(Value::String(name)) => TokenType::parse(name)?,
            Some(_) => return Err(invalid(format!("token {path:?} needs a string \"$type\""))),
            None => inherited
                .ok_or_else(|| invalid(format!("token {path:?} needs a string \"$type\"")))?,
        };
        let raw = &obj["$value"];
        if kind == TokenType::Shadow {
            self.check_shadow_modes(path)?;
        }
        let value = match raw {
            Value::Object(map) if !map.is_empty() && map.keys().all(|k| self.modes.contains(k)) => {
                TokenValue::PerMode(map.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
            }
            _ => TokenValue::Single(raw.clone()),
        };
        Ok(Token { kind, value })
    }

    pub fn to_json(&self) -> Value {
        let mut root = Map::new();
        root.insert(
            "$modes".to_string(),
            Value::Array(self.modes.iter().cloned().map(Value::String).collect()),
        );
        if let Some(meta) = self.group_meta.get("") {
            meta.write(&mut root);
        }
        for path in self.group_meta.keys().filter(|path| !path.is_empty()) {
            let group = descend(&mut root, path.split('.'));
            self.group_meta[path].write(group);
        }
        for (path, token) in &self.entries {
            let mut segments: Vec<&str> = path.split('.').collect();
            let leaf = segments.pop().unwrap_or_default();
            let group = descend(&mut root, segments.into_iter());
            let mut leaf_json = token.to_json();
            if let (Some(meta), Value::Object(map)) = (self.token_meta.get(path), &mut leaf_json) {
                meta.write(map);
            }
            group.insert(leaf.to_string(), leaf_json);
        }
        crate::canonical::in_order(Value::Object(root))
    }

    pub fn entries(&self) -> &BTreeMap<String, Token> {
        &self.entries
    }

    pub fn tokens_mut(&mut self) -> impl Iterator<Item = (&String, &mut Token)> {
        self.entries.iter_mut()
    }

    pub fn get(&self, path: &str) -> Option<&Token> {
        self.entries.get(path)
    }

    fn check_shadow_modes(&self, path: &str) -> Result<()> {
        match self
            .modes
            .iter()
            .find(|mode| SHADOW_FIELDS.contains(&mode.as_str()))
        {
            Some(mode) => Err(invalid(format!(
                "mode {mode:?} has the same name as a shadow field, so the shadow token {path:?} would be ambiguous"
            ))
            .with_hint(format!(
                "rename the mode; shadow fields are {}",
                SHADOW_FIELDS.join(", ")
            ))),
            None => Ok(()),
        }
    }

    pub fn set(&mut self, path: &str, token: Token) -> Result<()> {
        check_path(path)?;
        if token.kind == TokenType::Shadow {
            self.check_shadow_modes(path)?;
        }
        match &token.value {
            TokenValue::PerMode(map) => {
                if let Some(key) = map.keys().find(|k| !self.modes.contains(k)) {
                    return Err(self.unknown_mode(key));
                }
            }
            TokenValue::Single(Value::Object(map))
                if !map.is_empty() && map.keys().all(|k| self.modes.contains(k)) =>
            {
                return Err(invalid(format!(
                    "single value for {path:?} has only mode names as keys and would reload as per-mode"
                ))
                .with_hint("use TokenValue::PerMode for per-mode values"));
            }
            _ => {}
        }
        let nested = |outer: &str, inner: &str| {
            inner.len() > outer.len()
                && inner.starts_with(outer)
                && inner.as_bytes()[outer.len()] == b'.'
        };
        if let Some(clash) = self
            .entries
            .keys()
            .find(|k| nested(k, path) || nested(path, k))
        {
            return Err(invalid(format!(
                "token path {path:?} collides with {clash:?}"
            )));
        }
        self.entries.insert(path.to_string(), token);
        Ok(())
    }

    pub fn remove(&mut self, path: &str) -> Option<Token> {
        self.token_meta.remove(path);
        self.entries.remove(path)
    }

    pub fn rename(&mut self, from: &str, to: &str) -> Result<()> {
        check_path(to)?;
        if !self.entries.contains_key(from) {
            return Err(not_found(from));
        }
        if to
            .strip_prefix(from)
            .is_some_and(|rest| rest.starts_with('.'))
        {
            return Err(invalid(format!(
                "cannot rename token {from:?} to {to:?}, a path below itself"
            )));
        }
        if self.entries.contains_key(to) {
            return Err(ProtodactylError::new(
                ErrorCode::DuplicateId,
                format!("token {to:?} already exists"),
            ));
        }
        let token = self.entries.remove(from).expect("checked above");
        let meta = self.token_meta.remove(from);
        if let Err(error) = self.set(to, token.clone()) {
            self.entries.insert(from.to_string(), token);
            if let Some(meta) = meta {
                self.token_meta.insert(from.to_string(), meta);
            }
            return Err(error);
        }
        if let Some(meta) = meta {
            self.token_meta.insert(to.to_string(), meta);
        }
        let live: Vec<String> = self.entries.keys().cloned().collect();
        self.group_meta.retain(|group, _| {
            group.is_empty()
                || live.iter().any(|path| {
                    path.strip_prefix(group.as_str())
                        .is_some_and(|rest| rest.starts_with('.'))
                })
        });
        Ok(())
    }

    pub fn set_mode_value(&mut self, path: &str, mode: &str, value: Value) -> Result<()> {
        if !self.modes.iter().any(|m| m == mode) {
            return Err(self.unknown_mode(mode));
        }
        let modes = self.modes.clone();
        let token = self.entries.get_mut(path).ok_or_else(|| not_found(path))?;
        if let TokenValue::Single(single) = &token.value {
            let split = modes.into_iter().map(|m| (m, single.clone())).collect();
            token.value = TokenValue::PerMode(split);
        }
        if let TokenValue::PerMode(map) = &mut token.value {
            map.insert(mode.to_string(), value);
        }
        Ok(())
    }

    pub fn resolve(&self, path: &str, mode: Option<&str>) -> Result<Value> {
        let mode = match mode {
            Some(m) if self.modes.iter().any(|x| x == m) => Some(m),
            Some(m) => return Err(self.unknown_mode(m)),
            None => self.modes.first().map(String::as_str),
        };
        let mut seen = Vec::new();
        self.resolve_in(path, mode, &mut seen)
    }

    fn resolve_in<'a>(
        &'a self,
        path: &'a str,
        mode: Option<&str>,
        seen: &mut Vec<&'a str>,
    ) -> Result<Value> {
        if seen.contains(&path) {
            let chain = seen.iter().chain([&path]).copied().collect::<Vec<_>>();
            return Err(invalid(format!(
                "token alias cycle: {}",
                chain.join(" -> ")
            )));
        }
        seen.push(path);
        let token = self.entries.get(path).ok_or_else(|| not_found(path))?;
        let value = match &token.value {
            TokenValue::Single(v) => v,
            TokenValue::PerMode(map) => mode.and_then(|m| map.get(m)).ok_or_else(|| {
                invalid(format!(
                    "token {path:?} has no value for mode {:?}",
                    mode.unwrap_or("(none)")
                ))
            })?,
        };
        if let Some(Ok(alias)) = value.as_str().map(TokenRef::parse) {
            let target = self
                .entries
                .get_key_value(alias.path())
                .map(|(k, _)| k.as_str())
                .ok_or_else(|| not_found(alias.path()))?;
            return self.resolve_in(target, mode, seen);
        }
        Ok(value.clone())
    }

    pub fn resolve_shadow(&self, path: &str, mode: Option<&str>) -> Result<Vec<ResolvedShadow>> {
        let token = self.entries.get(path).ok_or_else(|| not_found(path))?;
        if token.kind != TokenType::Shadow {
            return Err(invalid(format!(
                "token {path:?} is a {} token, not a shadow",
                token.kind.as_str()
            )));
        }
        let value = self.resolve(path, mode)?;
        shadow_layers(&value)
            .map_err(|mut e| {
                e.message = format!("token {path:?}: {}", e.message);
                e
            })?
            .into_iter()
            .map(|layer| {
                let color = match &layer.color {
                    ColorValue::Hex(color) => *color,
                    ColorValue::Token(reference) => {
                        let target = self
                            .entries
                            .get(reference.path())
                            .ok_or_else(|| not_found(reference.path()))?;
                        if target.kind != TokenType::Color {
                            return Err(invalid(format!(
                                "the color of shadow token {path:?} refers to {:?}, which is a {} token, not a color",
                                reference.path(),
                                target.kind.as_str()
                            )));
                        }
                        let resolved = self.resolve(reference.path(), mode)?;
                        let hex = resolved.as_str().ok_or_else(|| {
                            invalid(format!("token {:?} is not a color", reference.path()))
                        })?;
                        Color::parse_hex(hex)?
                    }
                };
                Ok(ResolvedShadow {
                    color,
                    offset_x: layer.offset_x,
                    offset_y: layer.offset_y,
                    blur: layer.blur,
                    spread: layer.spread,
                    inset: layer.inset,
                })
            })
            .collect()
    }

    fn unknown_mode(&self, mode: &str) -> ProtodactylError {
        invalid(format!("unknown mode {mode:?}"))
            .with_hint(format!("available modes: {}", self.modes.join(", ")))
    }
}

fn descend<'a>(
    root: &'a mut Map<String, Value>,
    segments: impl Iterator<Item = &'a str>,
) -> &'a mut Map<String, Value> {
    let mut group = root;
    for segment in segments {
        group = group
            .entry(segment)
            .or_insert_with(|| Value::Object(Map::new()))
            .as_object_mut()
            .expect("token paths do not collide with groups");
    }
    group
}

fn not_found(path: &str) -> ProtodactylError {
    ProtodactylError::new(
        ErrorCode::TokenNotFound,
        format!("token {path:?} not found"),
    )
}

impl Token {
    fn to_json(&self) -> Value {
        let value = match &self.value {
            TokenValue::Single(v) => v.clone(),
            TokenValue::PerMode(map) => {
                Value::Object(map.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
            }
        };
        let mut leaf = Map::new();
        leaf.insert(
            "$type".to_string(),
            Value::String(self.kind.as_str().to_string()),
        );
        leaf.insert("$value".to_string(), value);
        Value::Object(leaf)
    }
}
