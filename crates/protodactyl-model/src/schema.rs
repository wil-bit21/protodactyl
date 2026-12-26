use std::collections::BTreeSet;
use std::str::FromStr;

use schemars::schema_for as derive_schema;
use serde_json::{Value, json};

use crate::capture::Capture;
use crate::component::Component;
use crate::error::{ErrorCode, ProtodactylError};
use crate::flows::Flows;
use crate::manifest::Manifest;
use crate::screen::Screen;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FileKind {
    Manifest,
    Tokens,
    Screen,
    Component,
    Flows,
    Capture,
}

impl FromStr for FileKind {
    type Err = ProtodactylError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "manifest" => Ok(FileKind::Manifest),
            "tokens" => Ok(FileKind::Tokens),
            "screen" => Ok(FileKind::Screen),
            "component" => Ok(FileKind::Component),
            "flows" => Ok(FileKind::Flows),
            "capture" => Ok(FileKind::Capture),
            _ => Err(
                ProtodactylError::new(ErrorCode::Usage, format!("unknown file kind {s:?}"))
                    .with_hint("use manifest, tokens, screen, component, flows or capture"),
            ),
        }
    }
}

fn tokens_schema() -> Value {
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "title": "Tokens",
        "type": "object",
        "properties": {
            "$modes": {
                "type": "array",
                "items": { "type": "string" }
            }
        },
        "required": ["$modes"],
        "additionalProperties": { "$ref": "#/$defs/group" },
        "$defs": {
            "group": {
                "type": "object",
                "properties": {
                    "$type": { "$ref": "#/$defs/tokenType" },
                    "$value": {}
                },
                "additionalProperties": { "$ref": "#/$defs/group" }
            },
            "tokenType": {
                "enum": [
                    "color",
                    "dimension",
                    "number",
                    "typography",
                    "fontFamily",
                    "fontWeight",
                    "duration",
                    "shadow"
                ]
            }
        }
    })
}

pub fn schema_for(kind: FileKind) -> Value {
    match kind {
        FileKind::Manifest => derive_schema!(Manifest).to_value(),
        FileKind::Tokens => tokens_schema(),
        FileKind::Screen => derive_schema!(Screen).to_value(),
        FileKind::Component => derive_schema!(Component).to_value(),
        FileKind::Flows => derive_schema!(Flows).to_value(),
        FileKind::Capture => derive_schema!(Capture).to_value(),
    }
}

fn resolve<'a>(root: &'a Value, mut node: &'a Value) -> &'a Value {
    for _ in 0..32 {
        let Some(reference) = node.get("$ref").and_then(Value::as_str) else {
            break;
        };
        let Some(pointer) = reference.strip_prefix('#') else {
            break;
        };
        match root.pointer(pointer) {
            Some(target) => node = target,
            None => break,
        }
    }
    node
}

fn branches<'a>(root: &'a Value, node: &'a Value) -> Vec<&'a Value> {
    let node = resolve(root, node);
    let mut out = vec![node];
    for key in ["oneOf", "anyOf", "allOf"] {
        if let Some(items) = node.get(key).and_then(Value::as_array) {
            for item in items {
                out.extend(branches(root, item));
            }
        }
    }
    out
}

fn step<'a>(root: &'a Value, nodes: &[&'a Value], segment: &str) -> Vec<&'a Value> {
    let mut next = Vec::new();
    for node in nodes {
        for branch in branches(root, node) {
            let Some(property) = branch.get("properties").and_then(|p| p.get(segment)) else {
                continue;
            };
            for candidate in branches(root, property) {
                match candidate.get("items") {
                    Some(items) => next.extend(branches(root, items)),
                    None => next.push(candidate),
                }
            }
        }
    }
    next
}

pub fn field_names_at(kind: FileKind, json_path: &[&str]) -> Vec<String> {
    let schema = schema_for(kind);
    let mut current = branches(&schema, &schema);
    for segment in json_path {
        current = step(&schema, &current, segment);
    }
    let mut names = BTreeSet::new();
    for node in current {
        if let Some(properties) = node.get("properties").and_then(Value::as_object) {
            names.extend(properties.keys().cloned());
        }
    }
    names.into_iter().collect()
}
