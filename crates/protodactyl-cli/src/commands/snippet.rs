use std::path::PathBuf;

use protodactyl_model::{Result, TokenType, TokenValue};
use protodactyl_ops::Op;
use protodactyl_ops::snippets::{self, ParamDef, Snippet};
use serde_json::{Value, json};

use crate::cli::SnippetCommand;
use crate::commands::common::{Reply, finish, internal, load, parse_pairs, submit_on_screen};
use crate::commands::node::same_screen_parent;

pub fn run(json: bool, project: Option<PathBuf>, command: SnippetCommand) -> i32 {
    finish(json, execute(project, command))
}

fn execute(project: Option<PathBuf>, command: SnippetCommand) -> Result<Reply> {
    match command {
        SnippetCommand::List => list(),
        SnippetCommand::Show { name } => show(&name),
        SnippetCommand::Insert {
            screen,
            name,
            parent,
            id,
            index,
            set,
            write,
        } => {
            let params = parse_pairs(&set)?;
            let parent = same_screen_parent(&screen, &parent)?;
            let snippet = snippets::get(&name)?;
            let id = id.unwrap_or_else(|| snippet.name.to_string());
            let (_, loaded) = load(project.clone())?;
            let added = snippets::missing_tokens(&loaded.tokens, &snippet);
            let op = Op::SnippetInsert {
                screen: screen.clone(),
                parent: parent.clone(),
                snippet: name.clone(),
                id: Some(id.clone()),
                index,
                params,
            };
            let mut reply = submit_on_screen(project, &screen, vec![op], &write)?;
            let added_paths: Vec<&str> = added.iter().map(|(path, _)| path.as_str()).collect();
            let single_modes = !loaded.tokens.modes.is_empty()
                && added.iter().any(|(_, token)| {
                    matches!(token.kind, TokenType::Color | TokenType::Shadow)
                        && matches!(token.value, TokenValue::Single(_))
                });
            let mut notes = Vec::new();
            if single_modes {
                notes.push(format!(
                    "the project's modes are {}, so added colour and shadow tokens carry one value (the light-mode value) for every mode; refine with protodactyl token set <path> <value> --mode <mode>",
                    loaded.tokens.modes.join(", ")
                ));
            }
            let mut text = format!("inserted {name} as {id} under {parent} on {screen}");
            if !added_paths.is_empty() {
                text.push_str(&format!("\nadded tokens: {}", added_paths.join(", ")));
            }
            for note in &notes {
                text.push_str(&format!("\nnote: {note}"));
            }
            if !reply.text.is_empty() {
                text.push('\n');
                text.push_str(&reply.text);
            }
            reply.text = text;
            let mut data = match reply.data.take() {
                Value::Object(map) => map,
                _ => serde_json::Map::new(),
            };
            data.insert("screen".to_string(), json!(screen));
            data.insert("id".to_string(), json!(id));
            data.insert("addedTokens".to_string(), json!(added_paths));
            if !notes.is_empty() {
                data.insert("notes".to_string(), json!(notes));
            }
            reply.data = Value::Object(data);
            Ok(reply)
        }
    }
}

fn param_names(snippet: &Snippet) -> Vec<&str> {
    snippet.params.keys().map(String::as_str).collect()
}

fn list() -> Result<Reply> {
    let mut data = Vec::new();
    let mut lines = Vec::new();
    for name in snippets::names() {
        let snippet = snippets::get(name)?;
        let params = param_names(&snippet);
        lines.push(format!(
            "{name:<12} {}{}",
            snippet.description,
            if params.is_empty() {
                String::new()
            } else {
                format!(" [params: {}]", params.join(", "))
            }
        ));
        data.push(json!({
            "name": name,
            "description": snippet.description,
            "params": params,
        }));
    }
    Ok(Reply::new(Value::Array(data), lines.join("\n")))
}

fn param_line(name: &str, def: &ParamDef) -> String {
    format!(
        "  {name} ({}, default {}): {}",
        def.kind.as_str(),
        def.default,
        def.description
    )
}

fn show(name: &str) -> Result<Reply> {
    let snippet = snippets::get(name)?;
    let node = snippets::expand(&snippet, snippet.name, &Default::default())?;
    let node_json = serde_json::to_value(&node).map_err(internal)?;
    let params = serde_json::to_value(&snippet.params).map_err(internal)?;
    let data = json!({
        "name": snippet.name,
        "description": snippet.description,
        "params": params,
        "tokens": snippet.tokens,
        "node": node_json,
    });
    let mut text = vec![format!("{}: {}", snippet.name, snippet.description)];
    if snippet.params.is_empty() {
        text.push("params: none".to_string());
    } else {
        text.push("params (set with --set name=value):".to_string());
        text.extend(snippet.params.iter().map(|(n, d)| param_line(n, d)));
    }
    text.push(format!("tokens: {}", snippet.tokens.join(", ")));
    text.push(format!(
        "inserts with default params (root id {}):",
        snippet.name
    ));
    text.push(serde_json::to_string_pretty(&node_json).map_err(internal)?);
    Ok(Reply::new(data, text.join("\n")))
}
