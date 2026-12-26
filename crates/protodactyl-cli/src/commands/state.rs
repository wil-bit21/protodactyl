use std::path::PathBuf;

use protodactyl_model::{Node, Override, OverrideOp, Result, from_json_bytes};
use protodactyl_ops::Op;
use serde_json::{Value, json};

use crate::cli::{StateCommand, WriteFlags};
use crate::commands::common::{Reply, finish, load, parse_pairs, read_input, submit_on_screen};

fn read_node(raw: &str) -> Result<Node> {
    let (bytes, name) = match raw.strip_prefix('@') {
        Some(path) => read_input(path)?,
        None => (raw.as_bytes().to_vec(), "NODE_JSON".to_string()),
    };
    from_json_bytes(&bytes, &name).map_err(|e| {
        if !raw.starts_with('@') && std::path::Path::new(raw).is_file() {
            return e.with_hint(format!(
                "{raw:?} is a file: write @{raw} to read the node from it"
            ));
        }
        e.with_hint(
            "pass one node as JSON, for example '{\"id\":\"banner\",\"type\":\"rect\"}', or @path; run `protodactyl schema node` for node fields",
        )
    })
}

fn structural(
    project: Option<PathBuf>,
    screen: String,
    state: String,
    ov: Override,
    write: &WriteFlags,
) -> Result<Reply> {
    let (_, loaded) = load(project.clone())?;
    let created = !loaded.screen(&screen)?.states.contains_key(&state);
    let op = Op::StateOverride {
        screen: screen.clone(),
        state,
        ov,
    };
    let reply = submit_on_screen(project, &screen, vec![op], write)?;
    Ok(with_created(reply, created))
}

fn with_created(mut reply: Reply, created: bool) -> Reply {
    match &mut reply.data {
        Value::Object(map) => {
            map.insert("stateCreated".into(), json!(created));
        }
        Value::Null => reply.data = json!({"stateCreated": created}),
        _ => {}
    }
    reply
}

fn structural_override(op: OverrideOp, target: &str) -> Override {
    Override {
        op,
        target: target.to_string(),
        index: None,
        node: None,
        set: Default::default(),
    }
}

pub fn run(json: bool, project: Option<PathBuf>, command: StateCommand) -> i32 {
    finish(json, execute(project, command))
}

fn execute(project: Option<PathBuf>, command: StateCommand) -> Result<Reply> {
    match command {
        StateCommand::Add {
            screen,
            state,
            write,
        } => {
            let op = Op::StateAdd {
                screen: screen.clone(),
                state,
                overrides: None,
            };
            submit_on_screen(project, &screen, vec![op], &write)
        }
        StateCommand::Rm {
            screen,
            state,
            cascade,
            write,
        } => {
            let op = Op::StateRm {
                screen: screen.clone(),
                state,
                cascade,
            };
            submit_on_screen(project, &screen, vec![op], &write)
        }
        StateCommand::AddNode {
            screen,
            state,
            parent,
            index,
            node,
            write,
        } => {
            let ov = Override {
                index,
                node: Some(read_node(&node)?),
                ..structural_override(OverrideOp::Add, &parent)
            };
            structural(project, screen, state, ov, &write)
        }
        StateCommand::RemoveNode {
            screen,
            state,
            node,
            write,
        } => structural(
            project,
            screen,
            state,
            structural_override(OverrideOp::Remove, &node),
            &write,
        ),
        StateCommand::ReplaceNode {
            screen,
            state,
            node,
            with,
            write,
        } => {
            let ov = Override {
                node: Some(read_node(&with)?),
                ..structural_override(OverrideOp::Replace, &node)
            };
            structural(project, screen, state, ov, &write)
        }
        StateCommand::Override {
            screen,
            state,
            node,
            pairs,
            write,
        } => {
            let ov = Override {
                set: parse_pairs(&pairs)?,
                ..structural_override(OverrideOp::Set, &node)
            };
            structural(project, screen, state, ov, &write)
        }
    }
}
