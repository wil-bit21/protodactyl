use std::collections::BTreeMap;
use std::path::PathBuf;

use protodactyl_model::path::apply_set;
use protodactyl_model::platform::{hidden_text_note, move_note, remove_note};
use protodactyl_model::schema::FileKind;
use protodactyl_model::{Node, NodeId, Result, Screen, from_json_bytes, set_overlap_notes};
use protodactyl_ops::Op;
use serde_json::{Value, json};

use crate::cli::{AnnotationCommand, NodeCommand};
use crate::commands::common::{
    Reply, finish, internal, parse_choice, parse_pairs, parse_screen_node, submit_on_screen, usage,
};
use crate::context::project_root;

const NODE_TYPES: [&str; 10] = [
    "frame", "text", "rect", "ellipse", "line", "vector", "image", "icon", "instance", "group",
];

fn build_node(id: &str, kind: &str, set: &[String]) -> Result<Node> {
    NodeId::new(id)?;
    let kind: protodactyl_model::NodeKind = parse_choice(kind, "node type", &NODE_TYPES)?;
    let node: Node = serde_json::from_value(json!({"id": id, "type": kind})).map_err(internal)?;
    if set.is_empty() {
        return Ok(node);
    }
    apply_set(&node, FileKind::Screen, &["root"], &parse_pairs(set)?)
}

pub(crate) fn same_screen_parent(screen: &str, parent: &str) -> Result<String> {
    if !parent.contains('/') {
        return Ok(parent.to_string());
    }
    let (parent_screen, id) = parse_screen_node(parent)?;
    if parent_screen != screen {
        return Err(usage(
            format!("parent \"{parent}\" is on another screen"),
            "--parent takes a node id on the same screen, for example root or home/root",
        ));
    }
    Ok(id)
}

fn read_screen(project: Option<PathBuf>, screen: &str) -> Option<Screen> {
    let root = project_root(project).ok()?;
    let path = root
        .join("design")
        .join("screens")
        .join(format!("{screen}.json"));
    let bytes = std::fs::read(path).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    if !text.contains("\"platform") && !text.contains("\"visible\"") {
        return None;
    }
    from_json_bytes::<Screen>(&bytes, screen).ok()
}

fn set_notes(
    project: Option<PathBuf>,
    screen: &str,
    id: &str,
    set: &BTreeMap<String, Value>,
    dry_run: bool,
) -> Vec<String> {
    let Some(loaded) = read_screen(project, screen) else {
        return Vec::new();
    };
    let Some(node) = loaded.root.find(id) else {
        return Vec::new();
    };
    let paths: Vec<String> = set.keys().cloned().collect();
    let mut notes = set_overlap_notes(node, &paths, dry_run);
    notes.extend(conditional(hidden_text_note(node, set), dry_run));
    notes
}

fn conditional(notes: Option<String>, dry_run: bool) -> Vec<String> {
    notes
        .into_iter()
        .map(|note| {
            if dry_run {
                format!("if applied: {note}")
            } else {
                note
            }
        })
        .collect()
}

fn wrote_something(data: &Value) -> bool {
    match data.get("diff") {
        Some(diff) => diff.as_str().is_some_and(|text| !text.is_empty()),
        None => ["changed", "created", "removed"].iter().any(|key| {
            data.get(key)
                .and_then(Value::as_array)
                .is_some_and(|paths| !paths.is_empty())
        }),
    }
}

fn with_notes(mut reply: Reply, notes: Vec<String>) -> Reply {
    if notes.is_empty() || !wrote_something(&reply.data) {
        return reply;
    }
    let listed: Vec<Value> = notes.iter().cloned().map(Value::String).collect();
    match &mut reply.data {
        Value::Object(map) => {
            let entry = map
                .entry("notes".to_string())
                .or_insert_with(|| Value::Array(Vec::new()));
            if let Value::Array(items) = entry {
                items.extend(listed);
            }
        }
        other => *other = json!({ "notes": listed }),
    }
    for note in &notes {
        if !reply.text.is_empty() {
            reply.text.push('\n');
        }
        reply.text.push_str(&format!("note: {note}"));
    }
    reply
}

pub fn run(json: bool, project: Option<PathBuf>, command: NodeCommand) -> i32 {
    finish(json, execute(project, command))
}

fn execute(project: Option<PathBuf>, command: NodeCommand) -> Result<Reply> {
    match command {
        NodeCommand::Add {
            screen,
            parent,
            kind,
            id,
            index,
            set,
            write,
        } => {
            let node = build_node(&id, &kind, &set)?;
            let op = Op::NodeAdd {
                screen: screen.clone(),
                parent,
                node,
                index,
            };
            submit_on_screen(project, &screen, vec![op], &write)
        }
        NodeCommand::Set { node, pairs, write } => {
            let (screen, id) = parse_screen_node(&node)?;
            let mut set = parse_pairs(&pairs)?;
            edge_list_as_array(&mut set);
            let notes = set_notes(project.clone(), &screen, &id, &set, write.dry_run);
            let op = Op::NodeSet {
                screen: screen.clone(),
                id,
                set,
            };
            let reply = submit_on_screen(project, &screen, vec![op], &write)?;
            Ok(with_notes(reply, notes))
        }
        NodeCommand::Unset { node, keys, write } => {
            let (screen, id) = parse_screen_node(&node)?;
            let op = Op::NodeUnset {
                screen: screen.clone(),
                id,
                keys,
            };
            submit_on_screen(project, &screen, vec![op], &write)
        }
        NodeCommand::Mv {
            node,
            parent,
            index,
            write,
        } => {
            let (screen, id) = parse_screen_node(&node)?;
            let parent = same_screen_parent(&screen, &parent)?;
            let notes = conditional(
                read_screen(project.clone(), &screen)
                    .and_then(|loaded| move_note(&loaded, &id, &parent)),
                write.dry_run,
            );
            let op = Op::NodeMv {
                screen: screen.clone(),
                id,
                parent,
                index,
            };
            let reply = submit_on_screen(project, &screen, vec![op], &write)?;
            Ok(with_notes(reply, notes))
        }
        NodeCommand::Rm {
            node,
            cascade,
            write,
        } => {
            let (screen, id) = parse_screen_node(&node)?;
            let notes = conditional(
                read_screen(project.clone(), &screen).and_then(|loaded| remove_note(&loaded, &id)),
                write.dry_run,
            );
            let op = Op::NodeRm {
                screen: screen.clone(),
                id,
                cascade,
            };
            let reply = submit_on_screen(project, &screen, vec![op], &write)?;
            Ok(with_notes(reply, notes))
        }
        NodeCommand::Dup {
            node,
            new_id,
            write,
        } => {
            let (screen, id) = parse_screen_node(&node)?;
            let op = Op::NodeDup {
                screen: screen.clone(),
                id,
                new_id,
            };
            submit_on_screen(project, &screen, vec![op], &write)
        }
    }
}

pub(crate) fn edge_list_as_array(set: &mut std::collections::BTreeMap<String, serde_json::Value>) {
    if let Some(serde_json::Value::String(raw)) = set.get("safeArea") {
        let edges: Vec<&str> = raw.split(',').map(str::trim).collect();
        let edges = json!(edges);
        set.insert("safeArea".to_string(), edges);
    }
}

pub fn run_annotation(json: bool, project: Option<PathBuf>, command: AnnotationCommand) -> i32 {
    finish(json, execute_annotation(project, command))
}

fn execute_annotation(project: Option<PathBuf>, command: AnnotationCommand) -> Result<Reply> {
    match command {
        AnnotationCommand::Add { node, text, write } => {
            let (screen, target) = parse_screen_node(&node)?;
            let op = Op::AnnotationAdd {
                screen: screen.clone(),
                target,
                text,
            };
            submit_on_screen(project, &screen, vec![op], &write)
        }
        AnnotationCommand::Rm { node, write } => {
            let (screen, target) = parse_screen_node(&node)?;
            let op = Op::AnnotationRm {
                screen: screen.clone(),
                target,
            };
            submit_on_screen(project, &screen, vec![op], &write)
        }
    }
}
