use std::collections::{BTreeMap, BTreeSet};

use protodactyl_model::photos::index::categories;
use protodactyl_model::suggest::closest;
use protodactyl_model::{
    ErrorCode, Node, NodeId, ProtodactylError, Result, Token, TokenValue, Tokens, icon_exists,
    suggest_icon,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

mod adaptive;

const TOKENS: &str = include_str!("../snippets/tokens.json");

const SOURCES: [(&str, &str); 15] = [
    ("app-bar", include_str!("../snippets/app-bar.json")),
    ("card", include_str!("../snippets/card.json")),
    ("chip-row", include_str!("../snippets/chip-row.json")),
    ("keyboard", include_str!("../snippets/keyboard.json")),
    ("large-title", include_str!("../snippets/large-title.json")),
    ("list-row", include_str!("../snippets/list-row.json")),
    ("search-bar", include_str!("../snippets/search-bar.json")),
    ("sheet", include_str!("../snippets/sheet.json")),
    ("skeleton", include_str!("../snippets/skeleton.json")),
    (
        "skeleton-list",
        include_str!("../snippets/skeleton-list.json"),
    ),
    ("spinner", include_str!("../snippets/spinner.json")),
    ("status-pad", include_str!("../snippets/status-pad.json")),
    ("tab-bar", include_str!("../snippets/tab-bar.json")),
    ("text-field", include_str!("../snippets/text-field.json")),
    ("toast", include_str!("../snippets/toast.json")),
];

const TOKEN_PREFIXES: [&str; 5] = ["color.", "space.", "radius.", "type.", "elevation."];
const TEMPLATE_KEYS: [&str; 3] = ["param.", "item.", "slug."];
const PHOTO_CATEGORIES: &str = "{photo.categories}";
const MAX_SLUG: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ParamKind {
    Text,
    Number,
    Icon,
    List,
    Choice,
}

impl ParamKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ParamKind::Text => "text",
            ParamKind::Number => "number",
            ParamKind::Icon => "icon",
            ParamKind::List => "list",
            ParamKind::Choice => "choice",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ParamDef {
    pub kind: ParamKind,
    pub default: Value,
    pub description: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index_of: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub item_fields: BTreeMap<String, ParamKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_shorthand: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_items: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_items: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_items_hint: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSnippet {
    description: String,
    #[serde(default)]
    params: BTreeMap<String, ParamDef>,
    tokens: Vec<String>,
    template: Value,
}

#[derive(Debug, Clone)]
pub struct Snippet {
    pub name: &'static str,
    pub description: String,
    pub params: BTreeMap<String, ParamDef>,
    pub tokens: Vec<String>,
    template: Value,
}

fn invalid(message: impl Into<String>) -> ProtodactylError {
    ProtodactylError::new(ErrorCode::InvalidValue, message)
}

fn internal(message: impl Into<String>) -> ProtodactylError {
    ProtodactylError::new(ErrorCode::Internal, message)
}

pub fn names() -> Vec<&'static str> {
    SOURCES.iter().map(|(name, _)| *name).collect()
}

pub fn get(name: &str) -> Result<Snippet> {
    let Some((name, source)) = SOURCES.iter().find(|(known, _)| *known == name) else {
        let all = names();
        let message = match closest(name, all.iter().copied()) {
            Some(near) => format!("unknown snippet {name:?}; did you mean {near:?}?"),
            None => format!("unknown snippet {name:?}"),
        };
        return Err(invalid(message).with_hint(format!(
            "snippets: {}; run protodactyl snippet list",
            all.join(", ")
        )));
    };
    let mut raw: RawSnippet = serde_json::from_str(source)
        .map_err(|e| internal(format!("snippet {name} is malformed: {e}")))?;
    for def in raw.params.values_mut() {
        if let Some(at) = def.choices.iter().position(|c| c == PHOTO_CATEGORIES) {
            let categories = categories().into_iter().map(str::to_string);
            def.choices.splice(at..=at, categories);
        }
    }
    Ok(Snippet {
        name,
        description: raw.description,
        params: raw.params,
        tokens: raw.tokens,
        template: raw.template,
    })
}

impl Snippet {
    pub fn template_tokens(&self) -> BTreeSet<String> {
        let mut found = BTreeSet::new();
        collect_tokens(&self.template, &mut found);
        found
    }
}

fn collect_tokens(value: &Value, out: &mut BTreeSet<String>) {
    match value {
        Value::String(text) => {
            let mut rest = text.as_str();
            while let Some(start) = rest.find('{') {
                let after = &rest[start + 1..];
                let Some(end) = after.find('}') else { break };
                let inner = &after[..end];
                if TOKEN_PREFIXES.iter().any(|p| inner.starts_with(p)) {
                    out.insert(inner.to_string());
                }
                rest = &after[end + 1..];
            }
        }
        Value::Array(items) => items.iter().for_each(|item| collect_tokens(item, out)),
        Value::Object(map) => map.values().for_each(|item| collect_tokens(item, out)),
        _ => {}
    }
}

fn describe(value: &Value) -> String {
    value.to_string()
}

fn param_list_hint(snippet: &Snippet) -> String {
    if snippet.params.is_empty() {
        format!("snippet {:?} takes no params", snippet.name)
    } else {
        format!(
            "params: {}",
            snippet
                .params
                .keys()
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        )
    }
}

fn icon_error(what: &str, value: &Value) -> ProtodactylError {
    let Some(name) = value.as_str() else {
        return invalid(format!(
            "{what} expects an icon name such as \"house\", got {}",
            describe(value)
        ))
        .with_hint("run protodactyl icon search <word> to find a name");
    };
    let word = name.strip_prefix("lucide:").unwrap_or(name).to_lowercase();
    let hint = match suggest_icon(name) {
        Some(near) => format!("did you mean \"{near}\"? run protodactyl icon search {word}"),
        None => format!("run protodactyl icon search {word}"),
    };
    invalid(format!("{what} is not a bundled icon: {name:?}")).with_hint(hint)
}

fn coerce_scalar(
    what: &str,
    name: &str,
    kind: ParamKind,
    def: &ParamDef,
    value: &Value,
) -> Result<Value> {
    match kind {
        ParamKind::Text => match value {
            Value::String(_) => Ok(value.clone()),
            Value::Number(_) | Value::Bool(_) => Ok(Value::String(value.to_string())),
            other => Err(
                invalid(format!("{what} expects text, got {}", describe(other)))
                    .with_hint("pass a plain string, for example --set title=Home"),
            ),
        },
        ParamKind::Number => {
            let Some(number) = value.as_i64() else {
                let range = match (def.min, def.max) {
                    (Some(min), Some(max)) => format!(" ({min} to {max})"),
                    _ => String::new(),
                };
                return Err(invalid(format!(
                    "{what} expects a whole number{range}, got {}",
                    describe(value)
                ))
                .with_hint(format!(
                    "write it without quotes, for example --set {name}=2"
                )));
            };
            if let (Some(min), Some(max)) = (def.min, def.max)
                && !(min..=max).contains(&number)
            {
                return Err(invalid(format!(
                    "{what} must be a number from {min} to {max}, got {number}"
                )));
            }
            Ok(value.clone())
        }
        ParamKind::Icon if adaptive::is_auto(def, value) => Ok(value.clone()),
        ParamKind::Icon => match value.as_str() {
            Some(name) if icon_exists(name) => Ok(value.clone()),
            _ => Err(icon_error(what, value)),
        },
        ParamKind::Choice => {
            let text = value.as_str().unwrap_or_default();
            if def.choices.iter().any(|c| c == text) {
                return Ok(value.clone());
            }
            let hint = match closest(text, def.choices.iter().map(String::as_str)) {
                Some(near) => format!("did you mean {near:?}? choices: {}", def.choices.join(", ")),
                None => format!("choices: {}", def.choices.join(", ")),
            };
            Err(invalid(format!(
                "{what} must be one of {}, got {}",
                def.choices.join(", "),
                describe(value)
            ))
            .with_hint(hint))
        }
        ParamKind::List => Err(internal(format!("{what}: lists cannot nest"))),
    }
}

fn coerce_list(name: &str, def: &ParamDef, value: &Value) -> Result<Value> {
    let fields: Vec<&str> = def.item_fields.keys().map(String::as_str).collect();
    let shape = format!(
        "{{{}}}",
        fields
            .iter()
            .map(|f| format!("\"{f}\": ..."))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let Some(items) = value.as_array() else {
        return Err(invalid(format!(
            "param {name:?} expects a list of {shape} objects, got {}",
            describe(value)
        ))
        .with_hint(format!(
            "pass JSON, for example --set '{name}=[{}]'",
            example_item(def)
        )));
    };
    let min = def.min_items.unwrap_or(1);
    if items.len() < min {
        return Err(invalid(format!(
            "param {name:?} has {} entries; it needs at least {min}",
            items.len()
        )));
    }
    if let Some(max) = def.max_items
        && items.len() > max
    {
        let mut error = invalid(format!(
            "param {name:?} has {} entries; it takes at most {max}",
            items.len()
        ));
        if let Some(hint) = &def.max_items_hint {
            error = error.with_hint(hint.clone());
        }
        return Err(error);
    }
    let mut normalised = Vec::new();
    for (position, item) in items.iter().enumerate() {
        let label = format!("{name}[{}]", position + 1);
        let object: Map<String, Value> = match (item, &def.item_shorthand) {
            (Value::Object(map), _) => map.clone(),
            (Value::String(text), Some(field)) => {
                Map::from_iter([(field.clone(), Value::String(text.clone()))])
            }
            (other, _) => {
                return Err(invalid(format!(
                    "{label} must be an object like {shape}, got {}",
                    describe(other)
                ))
                .with_hint(format!("for example {}", example_item(def))));
            }
        };
        if let Some(extra) = object.keys().find(|k| !def.item_fields.contains_key(*k)) {
            let hint = match closest(extra, fields.iter().copied()) {
                Some(near) => format!("did you mean {near:?}? fields: {}", fields.join(", ")),
                None => format!("fields: {}", fields.join(", ")),
            };
            return Err(invalid(format!("{label} has no field {extra:?}")).with_hint(hint));
        }
        let mut clean = Map::new();
        for (field, kind) in &def.item_fields {
            let Some(raw) = object.get(field) else {
                return Err(invalid(format!("{label} needs a {field:?}"))
                    .with_hint(format!("for example {}", example_item(def))));
            };
            clean.insert(
                field.clone(),
                coerce_scalar(&format!("{label}.{field}"), field, *kind, def, raw)?,
            );
        }
        normalised.push(Value::Object(clean));
    }
    Ok(Value::Array(normalised))
}

fn example_item(def: &ParamDef) -> String {
    let parts: Vec<String> = def
        .item_fields
        .iter()
        .map(|(field, kind)| match kind {
            ParamKind::Icon => format!("\"{field}\": \"house\""),
            _ => format!("\"{field}\": \"Home\""),
        })
        .collect();
    format!("{{{}}}", parts.join(", "))
}

fn resolve_params(
    snippet: &Snippet,
    given: &BTreeMap<String, Value>,
) -> Result<BTreeMap<String, Value>> {
    if let Some(unknown) = given.keys().find(|k| !snippet.params.contains_key(*k)) {
        let list = param_list_hint(snippet);
        let hint = match closest(unknown, snippet.params.keys().map(String::as_str)) {
            Some(near) => format!("did you mean {near:?}? {list}"),
            None => list,
        };
        return Err(invalid(format!(
            "snippet {:?} has no param {unknown:?}",
            snippet.name
        ))
        .with_hint(hint));
    }
    let mut resolved = BTreeMap::new();
    let mut templated = Vec::new();
    for (name, def) in &snippet.params {
        let raw = given.get(name).unwrap_or(&def.default);
        if !given.contains_key(name)
            && let Some(text) = raw.as_str().filter(|text| has_template_key(text))
        {
            templated.push((name, text));
            continue;
        }
        let value = match def.kind {
            ParamKind::List => coerce_list(name, def, raw)?,
            kind => coerce_scalar(&format!("param {name:?}"), name, kind, def, raw)?,
        };
        resolved.insert(name.clone(), value);
    }
    for (name, text) in templated {
        let ctx = Ctx {
            params: &resolved,
            item: None,
        };
        let mut value = expand_string(text, &ctx)?;
        if value == "" && resolved.get("category").is_some_and(|c| c == "none") {
            let raw = expand_string(&text.replace("{slug.", "{param."), &ctx)?;
            let raw = raw.as_str().unwrap_or_default().trim();
            value = Value::String(raw.chars().take(MAX_SLUG).collect());
        }
        if value == "" {
            return Err(invalid(format!(
                "param {name:?} is made from {}, which has no letters a-z or digits",
                template_params(text)
            ))
            .with_hint(format!("pass one yourself, for example --set {name}=sushi")));
        }
        resolved.insert(name.clone(), value);
    }
    for (name, def) in &snippet.params {
        let Some(list) = &def.index_of else { continue };
        let count = resolved
            .get(list)
            .and_then(Value::as_array)
            .map_or(0, Vec::len);
        let chosen = resolved.get(name).and_then(Value::as_i64).unwrap_or(0);
        if chosen < 1 || chosen as usize > count {
            return Err(invalid(format!(
                "param {name:?} must be a number from 1 to {count} ({list} has {count} entries), got {chosen}"
            ))
            .with_hint(format!(
                "{name} counts from 1; lower it or add entries to {list}"
            )));
        }
    }
    Ok(resolved)
}

fn is_template_key(inner: &str) -> bool {
    TEMPLATE_KEYS.iter().any(|key| inner.starts_with(key))
}

fn template_keys(text: &str) -> impl Iterator<Item = &str> {
    text.split('{')
        .skip(1)
        .filter_map(|rest| rest.split_once('}'))
        .map(|(inner, _)| inner)
        .filter(|inner| is_template_key(inner))
}

fn has_template_key(text: &str) -> bool {
    template_keys(text).next().is_some()
}

fn template_params(text: &str) -> String {
    template_keys(text)
        .filter_map(|key| key.split_once('.'))
        .map(|(_, name)| format!("{name:?}"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn slug(text: &str) -> String {
    let words: Vec<String> = text
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_ascii_lowercase)
        .collect();
    let mut slug = words.join("-");
    slug.truncate(MAX_SLUG);
    slug.trim_end_matches('-').to_string()
}

struct Ctx<'a> {
    params: &'a BTreeMap<String, Value>,
    item: Option<&'a Map<String, Value>>,
}

impl Ctx<'_> {
    fn lookup(&self, key: &str) -> Option<Value> {
        if let Some(name) = key.strip_prefix("param.") {
            return self.params.get(name).cloned();
        }
        if let Some(field) = key.strip_prefix("item.") {
            return self.item.and_then(|item| item.get(field)).cloned();
        }
        if let Some(name) = key.strip_prefix("slug.") {
            let text = self.params.get(name).and_then(Value::as_str)?;
            return Some(Value::String(slug(text)));
        }
        None
    }
}

fn expand_string(text: &str, ctx: &Ctx) -> Result<Value> {
    if let Some(inner) = text.strip_prefix('{').and_then(|t| t.strip_suffix('}'))
        && !inner.contains(['{', '}'])
        && is_template_key(inner)
    {
        return ctx
            .lookup(inner)
            .ok_or_else(|| internal(format!("template refers to unknown {{{inner}}}")));
    }
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let Some(end) = after.find('}') else {
            out.push_str(&rest[start..]);
            rest = "";
            break;
        };
        let inner = &after[..end];
        if is_template_key(inner) {
            match ctx.lookup(inner) {
                Some(Value::String(s)) => out.push_str(&s),
                Some(other) => out.push_str(&other.to_string()),
                None => {
                    return Err(internal(format!("template refers to unknown {{{inner}}}")));
                }
            }
        } else {
            out.push('{');
            out.push_str(inner);
            out.push('}');
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    Ok(Value::String(out))
}

fn expand_value(value: &Value, ctx: &Ctx) -> Result<Value> {
    match value {
        Value::String(text) => expand_string(text, ctx),
        Value::Array(items) => expand_array(items, ctx),
        Value::Object(map) => {
            if let Some(switch) = map.get("$switch") {
                return expand_switch(switch, map, ctx);
            }
            if let Some(flag) = map.get("$if") {
                return expand_if(flag, map, ctx);
            }
            if map.contains_key("$repeat") {
                return Err(internal("$repeat is only allowed as a list element"));
            }
            let mut out = Map::new();
            for (key, item) in map {
                out.insert(key.clone(), expand_value(item, ctx)?);
            }
            Ok(Value::Object(out))
        }
        other => Ok(other.clone()),
    }
}

fn expand_switch(switch: &Value, map: &Map<String, Value>, ctx: &Ctx) -> Result<Value> {
    let name = switch
        .as_str()
        .ok_or_else(|| internal("$switch names a param"))?;
    let chosen = ctx
        .params
        .get(name)
        .and_then(Value::as_str)
        .ok_or_else(|| internal(format!("$switch on unknown param {name:?}")))?;
    let case = map
        .get(chosen)
        .or_else(|| map.get("else"))
        .ok_or_else(|| internal(format!("$switch has no case {chosen:?}")))?;
    expand_value(case, ctx)
}

fn expand_if(flag: &Value, map: &Map<String, Value>, ctx: &Ctx) -> Result<Value> {
    let name = flag.as_str().ok_or_else(|| internal("$if names a param"))?;
    let set = match ctx.params.get(name) {
        Some(Value::String(text)) => !text.is_empty(),
        Some(Value::Null) | None => false,
        Some(_) => true,
    };
    let branch = if set { "then" } else { "else" };
    let chosen = map
        .get(branch)
        .ok_or_else(|| internal(format!("$if has no {branch}")))?;
    expand_value(chosen, ctx)
}

fn expand_array(items: &[Value], ctx: &Ctx) -> Result<Value> {
    let mut out = Vec::new();
    for item in items {
        match item {
            Value::Object(map) if map.contains_key("$repeat") => {
                out.extend(expand_repeat(map, ctx)?);
            }
            Value::Object(map) if map.contains_key("$switch") || map.contains_key("$if") => {
                match expand_value(item, ctx)? {
                    Value::Array(nodes) => out.extend(nodes),
                    other => out.push(other),
                }
            }
            other => out.push(expand_value(other, ctx)?),
        }
    }
    Ok(Value::Array(out))
}

fn repeat_items(source: &Value, ctx: &Ctx) -> Result<Vec<Map<String, Value>>> {
    let resolved = match source {
        Value::String(name) => ctx
            .params
            .get(name)
            .cloned()
            .ok_or_else(|| internal(format!("$repeat over unknown param {name:?}")))?,
        other => expand_value(other, ctx)?,
    };
    let entries: Vec<Map<String, Value>> = match resolved {
        Value::Array(items) => items
            .into_iter()
            .map(|item| match item {
                Value::Object(map) => map,
                other => Map::from_iter([("value".to_string(), other)]),
            })
            .collect(),
        Value::Number(n) => (0..n.as_u64().unwrap_or(0)).map(|_| Map::new()).collect(),
        other => return Err(internal(format!("cannot $repeat over {other}"))),
    };
    Ok(entries
        .into_iter()
        .enumerate()
        .map(|(position, mut map)| {
            map.insert("index".to_string(), Value::from(position + 1));
            map
        })
        .collect())
}

fn expand_repeat(spec: &Map<String, Value>, ctx: &Ctx) -> Result<Vec<Value>> {
    let source = &spec["$repeat"];
    let template = spec
        .get("node")
        .ok_or_else(|| internal("$repeat needs a node"))?;
    let entries = repeat_items(source, ctx)?;
    let count = entries.len();
    let selected = ctx.params.get("selected").and_then(Value::as_i64);
    let mut out = Vec::new();
    for (position, entry) in entries.iter().enumerate() {
        let index = position as i64 + 1;
        let inner = Ctx {
            params: ctx.params,
            item: Some(entry),
        };
        let mut node = expand_value(template, &inner)?;
        let rules = [
            (spec.get("selected"), selected == Some(index)),
            (spec.get("last"), index as usize == count),
        ];
        for (rule, applies) in rules {
            let (Some(Value::Object(targets)), true) = (rule, applies) else {
                continue;
            };
            for (relative, sets) in targets {
                let target_id = expand_string(relative, &inner)?;
                let target_id = target_id.as_str().unwrap_or_default();
                let found = find_by_id(&mut node, target_id)
                    .ok_or_else(|| internal(format!("no node {target_id:?} in the item")))?;
                if let Value::Object(sets) = sets {
                    for (path, set_value) in sets {
                        set_path(found, path, expand_value(set_value, &inner)?)?;
                    }
                }
            }
        }
        out.push(node);
    }
    Ok(out)
}

fn find_by_id<'a>(node: &'a mut Value, id: &str) -> Option<&'a mut Value> {
    if node.get("id").and_then(Value::as_str) == Some(id) {
        return Some(node);
    }
    node.get_mut("children")?
        .as_array_mut()?
        .iter_mut()
        .find_map(|child| find_by_id(child, id))
}

fn set_path(target: &mut Value, path: &str, value: Value) -> Result<()> {
    let mut current = target;
    let mut segments = path.split('.').peekable();
    while let Some(segment) = segments.next() {
        let map = current
            .as_object_mut()
            .ok_or_else(|| internal(format!("cannot set {path:?}")))?;
        if segments.peek().is_none() {
            map.insert(segment.to_string(), value);
            return Ok(());
        }
        current = map
            .entry(segment.to_string())
            .or_insert_with(|| Value::Object(Map::new()));
    }
    Ok(())
}

fn prefix_ids(node: &mut Node, root: &str, is_root: bool) -> Result<()> {
    if is_root {
        node.id = NodeId::new(root)?;
    } else {
        node.id = NodeId::new(&format!("{root}-{}", node.id))?;
    }
    for child in &mut node.children {
        prefix_ids(child, root, false)?;
    }
    Ok(())
}

pub fn expand(snippet: &Snippet, id: &str, params: &BTreeMap<String, Value>) -> Result<Node> {
    NodeId::new(id)?;
    let resolved = resolve_params(snippet, params)?;
    let mut node = adaptive::expand(snippet, &resolved)?;
    prefix_ids(&mut node, id, true)?;
    Ok(node)
}

fn adapt(token: &Token, modes: &[String]) -> Token {
    let value = match &token.value {
        TokenValue::PerMode(map) => {
            if !modes.is_empty() && modes.iter().all(|m| map.contains_key(m)) {
                TokenValue::PerMode(modes.iter().map(|m| (m.clone(), map[m].clone())).collect())
            } else {
                let single = map
                    .get("light")
                    .or_else(|| map.values().next())
                    .cloned()
                    .unwrap_or(Value::Null);
                TokenValue::Single(single)
            }
        }
        single => single.clone(),
    };
    Token {
        kind: token.kind,
        value,
    }
}

pub fn missing_tokens(tokens: &Tokens, snippet: &Snippet) -> Vec<(String, Token)> {
    let Ok(contract) = serde_json::from_str::<Value>(TOKENS)
        .map_err(|e| internal(e.to_string()))
        .and_then(|json| Tokens::from_json(&json))
    else {
        return Vec::new();
    };
    snippet
        .tokens
        .iter()
        .filter(|path| tokens.get(path).is_none())
        .filter_map(|path| {
            contract
                .get(path)
                .map(|token| (path.clone(), adapt(token, &tokens.modes)))
        })
        .collect()
}
