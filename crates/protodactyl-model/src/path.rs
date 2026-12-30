use std::collections::BTreeMap;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::error::{ErrorCode, ProtodactylError, Result};
use crate::schema::{FileKind, field_names_at};
use crate::suggest::closest;

pub fn parse_cli_value(raw: &str) -> Value {
    serde_json::from_str(raw).unwrap_or_else(|_| Value::String(raw.to_string()))
}

fn is_index(segment: &str) -> bool {
    !segment.is_empty() && segment.bytes().all(|b| b.is_ascii_digit())
}

fn path_error(path: &str, reason: &str) -> ProtodactylError {
    ProtodactylError::new(
        ErrorCode::InvalidProperty,
        format!("cannot resolve property path \"{path}\": {reason}"),
    )
}

fn platform_set_prefix(path: &str) -> Option<usize> {
    let rest = path.strip_prefix("platformSet.")?;
    let (form, key) = rest.split_once('.')?;
    (matches!(form, "ios" | "android") && !key.is_empty()).then(|| path.len() - key.len())
}

fn split_path(path: &str) -> Result<Vec<&str>> {
    if let Some(at) = platform_set_prefix(path) {
        let head: Vec<&str> = path[..at - 1].split('.').collect();
        if head.iter().any(|s| s.is_empty()) || path[at..].split('.').any(|s| s.is_empty()) {
            return Err(ProtodactylError::new(
                ErrorCode::InvalidProperty,
                format!("empty segment in property path \"{path}\""),
            ));
        }
        let mut segments = head;
        segments.push(&path[at..]);
        return Ok(segments);
    }
    let segments: Vec<&str> = path.split('.').collect();
    if segments.iter().any(|s| s.is_empty()) {
        return Err(ProtodactylError::new(
            ErrorCode::InvalidProperty,
            format!("empty segment in property path \"{path}\""),
        ));
    }
    Ok(segments)
}

fn child_mut<'a>(current: &'a mut Value, segment: &str, path: &str) -> Result<&'a mut Value> {
    if current.is_null() && !is_index(segment) {
        *current = Value::Object(serde_json::Map::new());
    }
    match current {
        Value::Array(items) => {
            if !is_index(segment) {
                return Err(path_error(
                    path,
                    &format!("\"{segment}\" is not an array index"),
                ));
            }
            let len = items.len();
            segment
                .parse::<usize>()
                .ok()
                .and_then(|i| items.get_mut(i))
                .ok_or_else(|| {
                    path_error(
                        path,
                        &format!("index {segment} is out of bounds for an array of length {len}"),
                    )
                })
        }
        Value::Object(map) => {
            if is_index(segment) {
                return Err(path_error(
                    path,
                    &format!("\"{segment}\" indexes something that is not an array"),
                ));
            }
            Ok(map.entry(segment.to_string()).or_insert(Value::Null))
        }
        _ => Err(path_error(
            path,
            &format!("\"{segment}\" is under a value that is not an object"),
        )),
    }
}

pub fn set_path(doc: &mut Value, path: &str, value: Value) -> Result<()> {
    let segments = split_path(path)?;
    let mut current = doc;
    for segment in &segments {
        current = child_mut(current, segment, path)?;
    }
    *current = value;
    Ok(())
}

pub fn unset_path(doc: &mut Value, path: &str) -> Result<()> {
    let segments = split_path(path)?;
    let last = segments.len() - 1;
    let leaf = segments[last];
    let mut current = doc;
    for segment in &segments[..last] {
        let next = match current {
            Value::Object(map) => map.get_mut(*segment),
            Value::Array(items) if is_index(segment) => {
                segment.parse::<usize>().ok().and_then(|i| items.get_mut(i))
            }
            _ => None,
        };
        match next {
            Some(value) => current = value,
            None => return Ok(()),
        }
    }
    match current {
        Value::Object(map) => {
            map.remove(leaf);
        }
        Value::Array(items) if is_index(leaf) => {
            if let Ok(index) = leaf.parse::<usize>()
                && index < items.len()
            {
                items.remove(index);
            }
        }
        _ => {}
    }
    Ok(())
}

fn unknown_field_name(message: &str) -> Option<&str> {
    let rest = message.strip_prefix("unknown field")?;
    let start = rest.find('`')? + 1;
    let end = start + rest[start..].find('`')?;
    Some(&rest[start..end])
}

fn error_segments<T>(error: &serde_path_to_error::Error<T>) -> Vec<String> {
    error
        .path()
        .iter()
        .filter_map(|segment| match segment {
            serde_path_to_error::Segment::Seq { index } => Some(index.to_string()),
            serde_path_to_error::Segment::Map { key } => Some(key.clone()),
            serde_path_to_error::Segment::Enum { variant } => Some(variant.clone()),
            serde_path_to_error::Segment::Unknown => None,
        })
        .collect()
}

fn common_prefix(a: &[String], b: &[&str]) -> usize {
    a.iter()
        .zip(b)
        .take_while(|(x, y)| x.as_str() == **y)
        .count()
}

fn attribute_key<'a>(set: &'a BTreeMap<String, Value>, failing: &[String]) -> Option<&'a str> {
    let mut best: Option<(&str, bool, usize)> = None;
    for key in set.keys() {
        let segments: Vec<&str> = key.split('.').collect();
        let shared = common_prefix(failing, &segments);
        if shared == 0 {
            continue;
        }
        let whole = shared == segments.len();
        let better = match best {
            None => true,
            Some((_, best_whole, best_shared)) => (whole, shared) > (best_whole, best_shared),
        };
        if better {
            best = Some((key.as_str(), whole, shared));
        }
    }
    best.map(|(key, _, _)| key)
}

fn unknown_property_error(
    kind: FileKind,
    base: &[&str],
    key: &str,
    failing: &[String],
    unknown: &str,
    icon_node: bool,
) -> ProtodactylError {
    let parents = &failing[..failing.len() - 1];
    let mut lookup: Vec<&str> = base.to_vec();
    lookup.extend(parents.iter().map(String::as_str).filter(|s| !is_index(s)));
    let names = field_names_at(kind, &lookup);
    let mut hint = match closest(unknown, names.iter().map(String::as_str)) {
        Some(name) => format!("did you mean \"{name}\"?"),
        None => format!("valid properties here: {}", names.join(", ")),
    };
    if base == ["root"] {
        hint.push_str("; see protodactyl schema node");
    }
    if unknown == "icon" && icon_node && failing.len() == 1 {
        hint = "icon nodes take src: an icon name such as \"search\", or an asset path".to_string();
    }
    let key_len = key.split('.').count();
    let full = if key_len < failing.len() {
        format!("{key}.{}", failing[key_len..].join("."))
    } else {
        key.to_string()
    };
    ProtodactylError::new(
        ErrorCode::InvalidProperty,
        format!("unknown property \"{unknown}\" in \"{full}\""),
    )
    .with_hint(hint)
}

pub fn apply_set<T: Serialize + DeserializeOwned>(
    target: &T,
    kind: FileKind,
    base: &[&str],
    set: &BTreeMap<String, Value>,
) -> Result<T> {
    let mut doc = serde_json::to_value(target)
        .map_err(|e| ProtodactylError::new(ErrorCode::Internal, e.to_string()))?;
    for (key, value) in set {
        set_path(&mut doc, key, value.clone())?;
    }
    let icon_node = doc.get("type").and_then(Value::as_str) == Some("icon");
    let error = match serde_path_to_error::deserialize(doc) {
        Ok(result) => return Ok(result),
        Err(error) => error,
    };
    let message = error.inner().to_string();
    let mut failing = error_segments(&error);
    if let Some(unknown) = unknown_field_name(&message) {
        if failing.last().map(String::as_str) != Some(unknown) {
            failing.push(unknown.to_string());
        }
        let key = attribute_key(set, &failing).unwrap_or("");
        return Err(unknown_property_error(
            kind, base, key, &failing, unknown, icon_node,
        ));
    }
    let named = match attribute_key(set, &failing) {
        Some(key) => key.to_string(),
        None => set.keys().cloned().collect::<Vec<_>>().join(", "),
    };
    let invalid = ProtodactylError::new(
        ErrorCode::InvalidValue,
        format!("invalid value for \"{named}\": {message}"),
    );
    Err(match motion_hint(&named, &message) {
        Some(hint) => invalid.with_hint(hint),
        None => invalid,
    })
}

fn motion_hint(key: &str, message: &str) -> Option<String> {
    let mut segments = key.split('.').skip_while(|segment| *segment != "motion");
    segments.next()?;
    let part = match segments.next() {
        Some("loop") => ("loop", "spin"),
        _ => ("enter", "slide-up"),
    };
    let whole = format!(
        "set the whole object, for example motion.{}={{\"type\":\"{}\",\"duration\":300}}",
        part.0, part.1
    );
    if message.contains("missing field `type`") || message.contains("invalid type: string") {
        return Some(whole);
    }
    let mut names = message
        .strip_prefix("unknown variant ")?
        .split('`')
        .skip(1)
        .step_by(2);
    let wrong = names.next()?;
    let near = closest(wrong, names)?;
    Some(format!("did you mean \"{near}\"?"))
}

pub(crate) fn explain_scroll_override(
    error: ProtodactylError,
    screen: &str,
    state: &str,
    node: &str,
    set: &BTreeMap<String, Value>,
) -> ProtodactylError {
    let Some(key) = set.keys().find(|key| key.starts_with("scroll.")) else {
        return error;
    };
    if !error.message.contains("missing field") {
        return error;
    }
    let axis = if key == "scroll.x" { "x" } else { "y" };
    ProtodactylError::new(
        error.code,
        format!(
            "screen {screen:?}, state {state:?}: cannot set {key:?} on node {node:?} because it has no \"scroll\" to change"
        ),
    )
    .with_hint(format!(
        "add \"scroll\": {{\"axis\": \"{axis}\"}} to node {node:?}, or set the whole \"scroll\" object in the override, for example \"scroll\": {{\"axis\": \"{axis}\", \"{axis}\": 120}}"
    ))
}
