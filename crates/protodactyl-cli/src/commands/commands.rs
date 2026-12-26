use clap::{Arg, Command, CommandFactory};
use serde_json::{Value, json};

use crate::cli::Cli;
use crate::output::emit_ok;

const WRITING_WITHOUT_REV: [&str; 3] = ["undo", "redo", "migrate"];

fn visible(arg: &Arg) -> bool {
    let id = arg.get_id().as_str();
    !(id == "help" || id == "version" || arg.is_hide_set() || arg.is_global_set())
}

fn describe(arg: &Arg) -> Value {
    let positional = arg.is_positional();
    let name = match (positional, arg.get_long()) {
        (false, Some(long)) => long.to_string(),
        (false, None) => arg.get_short().map(String::from).unwrap_or_default(),
        (true, _) => arg.get_id().to_string(),
    };
    let required = arg.is_required_set();
    let mut entry = json!({
        "name": name,
        "required": required,
        "kind": if positional { "positional" } else { "flag" },
        "help": arg.get_help().map(ToString::to_string).unwrap_or_default(),
    });
    let values: Vec<String> = arg
        .get_possible_values()
        .iter()
        .filter(|value| !value.is_hide_set())
        .map(|value| value.get_name().to_string())
        .collect();
    if !values.is_empty() {
        entry["values"] = json!(values);
    }
    entry
}

fn usage_of(command: &Command) -> String {
    let rendered = command.clone().render_usage().to_string();
    rendered
        .trim()
        .strip_prefix("Usage: ")
        .unwrap_or(rendered.trim())
        .to_string()
}

fn collect(command: &Command, path: &[String], out: &mut Vec<Value>) {
    let subs: Vec<&Command> = command
        .get_subcommands()
        .filter(|sub| !sub.is_hide_set() && sub.get_name() != "help")
        .collect();
    if subs.is_empty() {
        let name = path.join(" ");
        let args: Vec<&Arg> = command.get_arguments().filter(|a| visible(a)).collect();
        let writes = WRITING_WITHOUT_REV.contains(&name.as_str())
            || args.iter().any(|arg| arg.get_id().as_str() == "expect_rev");
        out.push(json!({
            "name": name,
            "about": command.get_about().map(ToString::to_string).unwrap_or_default(),
            "usage": usage_of(command),
            "args": args.iter().map(|arg| describe(arg)).collect::<Vec<_>>(),
            "writes": writes,
        }));
        return;
    }
    for sub in subs {
        let mut next = path.to_vec();
        next.push(sub.get_name().to_string());
        collect(sub, &next, out);
    }
}

pub fn command_list() -> Value {
    let mut root = Cli::command();
    root.build();
    let mut out = Vec::new();
    collect(&root, &[], &mut out);
    out.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    Value::Array(out)
}

pub fn run(json: bool) -> i32 {
    let list = command_list();
    emit_ok(json, list.clone(), Vec::new(), || {
        list.as_array()
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item["name"].as_str())
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default()
    })
}
