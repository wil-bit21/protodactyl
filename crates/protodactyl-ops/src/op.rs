use std::collections::BTreeMap;

use protodactyl_model::{
    Action, Component, DeviceProfile, Node, NodeAddress, OverlayPosition, Override, TokenType,
    Transition, Trigger,
};
use protodactyl_model::{Flows, Manifest, Screen};
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

fn token_type<'de, D: Deserializer<'de>>(d: D) -> Result<Option<TokenType>, D::Error> {
    let raw = Option::<String>::deserialize(d)?;
    raw.map(|s| TokenType::parse(&s).map_err(serde::de::Error::custom))
        .transpose()
}

fn serialize_token_type<S: Serializer>(kind: &Option<TokenType>, s: S) -> Result<S::Ok, S::Error> {
    match kind {
        Some(kind) => s.serialize_str(kind.as_str()),
        None => s.serialize_none(),
    }
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum Op {
    #[serde(rename = "screen.add")]
    #[schemars(
        description = "Create a screen: blank, copied with from, or built from a root node tree"
    )]
    ScreenAdd {
        id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        device: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        root: Option<Node>,
    },
    #[serde(rename = "screen.rm")]
    #[schemars(
        description = "Delete a screen; cascade also drops flow links and annotations that reference it"
    )]
    ScreenRm {
        id: String,
        #[serde(default, skip_serializing_if = "is_false")]
        cascade: bool,
    },
    #[serde(rename = "screen.rename")]
    #[schemars(description = "Rename a screen id and rewrite every reference to it")]
    ScreenRename { id: String, to: String },
    #[serde(rename = "screen.set")]
    #[schemars(
        description = "Set screen fields by dotted path (name, device, mode, notes, statusBar)"
    )]
    ScreenSet {
        screen: String,
        set: BTreeMap<String, Value>,
    },
    #[serde(rename = "state.add")]
    #[schemars(description = "Add a named state to a screen, optionally with overrides")]
    StateAdd {
        screen: String,
        state: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        overrides: Option<Vec<Override>>,
    },
    #[serde(rename = "state.set")]
    #[schemars(description = "Replace the overrides of an existing state")]
    StateSet {
        screen: String,
        state: String,
        overrides: Vec<Override>,
    },
    #[serde(rename = "state.rm")]
    #[schemars(description = "Remove a state; cascade also drops flow links that target it")]
    StateRm {
        screen: String,
        state: String,
        #[serde(default, skip_serializing_if = "is_false")]
        cascade: bool,
    },
    #[serde(rename = "state.override")]
    #[schemars(
        description = "Add one override to a state, creating the state when it is missing; a set joins the last entry for its node when nothing structural came after it; with op add, remove or replace the state changes the screen's structure, for example a skeleton in a loading state"
    )]
    StateOverride {
        screen: String,
        state: String,
        #[serde(rename = "override")]
        ov: Override,
    },
    #[serde(rename = "node.add")]
    #[schemars(description = "Add a node under a parent node at an optional index")]
    NodeAdd {
        screen: String,
        parent: String,
        node: Node,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        index: Option<usize>,
    },
    #[serde(rename = "snippet.insert")]
    #[schemars(
        description = "Insert a ready-made snippet (app-bar, tab-bar, card, keyboard and more; run protodactyl snippet list) as one node tree under a parent, adding any design tokens it needs that the project lacks"
    )]
    SnippetInsert {
        screen: String,
        parent: String,
        snippet: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        index: Option<usize>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        params: BTreeMap<String, Value>,
    },
    #[serde(rename = "node.set")]
    #[schemars(description = "Set node fields by dotted path, for example text or layout.gap")]
    NodeSet {
        screen: String,
        id: String,
        set: BTreeMap<String, Value>,
    },
    #[serde(rename = "node.unset")]
    #[schemars(description = "Remove node fields by dotted path")]
    NodeUnset {
        screen: String,
        id: String,
        keys: Vec<String>,
    },
    #[serde(rename = "node.mv")]
    #[schemars(description = "Move a node under another parent at an optional index")]
    NodeMv {
        screen: String,
        id: String,
        parent: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        index: Option<usize>,
    },
    #[serde(rename = "node.rm")]
    #[schemars(
        description = "Remove a node; cascade also drops flow links and overrides that reference it"
    )]
    NodeRm {
        screen: String,
        id: String,
        #[serde(default, skip_serializing_if = "is_false")]
        cascade: bool,
    },
    #[serde(rename = "node.dup")]
    #[schemars(description = "Duplicate a node subtree under a new id")]
    NodeDup {
        screen: String,
        id: String,
        new_id: String,
    },
    #[serde(rename = "annotation.add")]
    #[schemars(description = "Attach a note to a node")]
    AnnotationAdd {
        screen: String,
        target: String,
        text: String,
    },
    #[serde(rename = "annotation.rm")]
    #[schemars(description = "Remove the note attached to a node")]
    AnnotationRm { screen: String, target: String },
    #[serde(rename = "token.set")]
    #[schemars(
        description = "Create or change a design token; type is color, dimension, number, typography, fontFamily, fontWeight, duration or shadow"
    )]
    TokenSet {
        path: String,
        value: Value,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mode: Option<String>,
        #[serde(
            default,
            rename = "type",
            deserialize_with = "token_type",
            serialize_with = "serialize_token_type",
            skip_serializing_if = "Option::is_none"
        )]
        #[schemars(with = "Option<String>")]
        kind: Option<TokenType>,
    },
    #[serde(rename = "token.rm")]
    #[schemars(description = "Remove a token that nothing references")]
    TokenRm { path: String },
    #[serde(rename = "token.rename")]
    #[schemars(description = "Rename a token and rewrite every reference to it")]
    TokenRename { from: String, to: String },
    #[serde(rename = "component.add")]
    #[schemars(
        description = "Add a new component; fails if the id exists, use component.put to replace"
    )]
    ComponentAdd { component: Component },
    #[serde(rename = "component.set")]
    #[schemars(description = "Set component fields by dotted path, for example base.radius")]
    ComponentSet {
        id: String,
        set: BTreeMap<String, Value>,
    },
    #[serde(rename = "component.rm")]
    #[schemars(description = "Remove a component that no instance uses")]
    ComponentRm { id: String },
    #[serde(rename = "flow.link")]
    #[schemars(
        description = "Link a node trigger to an action; replaces an existing link on the same trigger"
    )]
    FlowLink {
        from: NodeAddress,
        on: Trigger,
        action: Action,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        transition: Option<Transition>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        position: Option<OverlayPosition>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        url: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        state: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        delay: Option<u32>,
    },
    #[serde(rename = "flow.unlink")]
    #[schemars(description = "Remove the link on a node trigger")]
    FlowUnlink { from: NodeAddress, on: Trigger },
    #[serde(rename = "flow.start")]
    #[schemars(description = "Choose the start screen, optionally screen:state")]
    FlowStart { screen: String },
    #[serde(rename = "manifest.set")]
    #[schemars(description = "Set manifest fields by dotted path")]
    ManifestSet { set: BTreeMap<String, Value> },
    #[serde(rename = "device.add")]
    #[schemars(description = "Register a custom device profile")]
    DeviceAdd { device: DeviceProfile },
    #[serde(rename = "screen.put")]
    #[schemars(description = "Create a screen or replace it whole with the given screen object")]
    ScreenPut { screen: Screen },
    #[serde(rename = "component.put")]
    #[schemars(
        description = "Create a component or replace it whole; instances keep working when their variants and props still exist"
    )]
    ComponentPut { component: Component },
    #[serde(rename = "tokens.put")]
    #[schemars(
        description = "Replace the whole tokens file with the given tokens object; run protodactyl schema tokens for its shape"
    )]
    TokensPut { tokens: Value },
    #[serde(rename = "flows.put")]
    #[schemars(description = "Replace the whole flows file with the given flows object")]
    FlowsPut { flows: Flows },
    #[serde(rename = "manifest.put")]
    #[schemars(description = "Replace the whole manifest with the given manifest object")]
    ManifestPut { manifest: Manifest },
}

const EXAMPLES: &str = include_str!("../data/op-examples.json");

fn examples() -> serde_json::Map<String, Value> {
    match serde_json::from_str(EXAMPLES) {
        Ok(Value::Object(map)) => map,
        _ => serde_json::Map::new(),
    }
}

fn branch_name(branch: &Value) -> Option<String> {
    let tag = &branch["properties"]["op"];
    tag["const"]
        .as_str()
        .or_else(|| tag["enum"][0].as_str())
        .map(str::to_string)
}

fn raw_branches() -> (Vec<Value>, Value) {
    let root = serde_json::to_value(schemars::schema_for!(Op)).unwrap_or(Value::Null);
    let defs = root.get("$defs").cloned().unwrap_or(Value::Null);
    let branches = root
        .get("oneOf")
        .or_else(|| root.pointer("/$defs/Op/oneOf"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    (branches, defs)
}

pub fn op_summaries() -> Vec<(String, String)> {
    let mut rows: Vec<(String, String)> = raw_branches()
        .0
        .iter()
        .filter_map(|branch| {
            let name = branch_name(branch)?;
            let summary = branch["description"]
                .as_str()
                .unwrap_or_default()
                .to_string();
            Some((name, summary))
        })
        .collect();
    rows.sort();
    rows
}

pub fn op_names() -> Vec<&'static str> {
    static NAMES: std::sync::OnceLock<Vec<&'static str>> = std::sync::OnceLock::new();
    NAMES
        .get_or_init(|| {
            let mut names: Vec<&'static str> = raw_branches()
                .0
                .iter()
                .filter_map(branch_name)
                .map(|name| &*Box::leak(name.into_boxed_str()))
                .collect();
            names.sort_unstable();
            names
        })
        .clone()
}

fn collect_refs(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            for (key, item) in map {
                match (key.as_str(), item) {
                    ("$ref", Value::String(target)) => {
                        if let Some(def) = target.strip_prefix("#/$defs/") {
                            out.push(def.to_string());
                        }
                    }
                    _ => collect_refs(item, out),
                }
            }
        }
        Value::Array(items) => items.iter().for_each(|item| collect_refs(item, out)),
        _ => {}
    }
}

fn used_defs(root: &Value, defs: &Value) -> serde_json::Map<String, Value> {
    let mut used = serde_json::Map::new();
    let mut pending = Vec::new();
    collect_refs(root, &mut pending);
    while let Some(name) = pending.pop() {
        if used.contains_key(&name) {
            continue;
        }
        if let Some(def) = defs.get(&name) {
            collect_refs(def, &mut pending);
            used.insert(name, def.clone());
        }
    }
    used
}

pub fn op_schema(name: &str) -> Option<Value> {
    let mut branch = op_branch(name)?;
    let (_, defs) = raw_branches();
    let used = used_defs(&branch, &defs);
    if let Some(object) = branch.as_object_mut() {
        object.insert(
            "$schema".to_string(),
            Value::String("https://json-schema.org/draft/2020-12/schema".to_string()),
        );
        if !used.is_empty() {
            object.insert("$defs".to_string(), Value::Object(used));
        }
    }
    Some(branch)
}

fn op_branch(name: &str) -> Option<Value> {
    let examples = examples();
    raw_branches()
        .0
        .into_iter()
        .find(|branch| branch_name(branch).as_deref() == Some(name))
        .map(|mut branch| {
            if let (Some(object), Some(example)) = (branch.as_object_mut(), examples.get(name)) {
                object.insert("examples".to_string(), Value::Array(vec![example.clone()]));
            }
            branch
        })
}

pub fn op_example(name: &str) -> Option<Value> {
    examples().remove(name)
}

pub fn ops_schema() -> Value {
    let (branches, mut defs) = raw_branches();
    if let Some(map) = defs.as_object_mut() {
        map.remove("Op");
    }
    let examples = examples();
    let branches: Vec<Value> = branches
        .into_iter()
        .map(|mut branch| {
            if let Some(name) = branch_name(&branch)
                && let (Some(object), Some(example)) = (branch.as_object_mut(), examples.get(&name))
            {
                object.insert("examples".to_string(), Value::Array(vec![example.clone()]));
            }
            branch
        })
        .collect();
    serde_json::json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "title": "Ops",
        "type": "array",
        "items": {"oneOf": branches},
        "$defs": defs
    })
}
