use serde_json::{Value, json};

use crate::cli::KitCommand;
use crate::commands::init::KITS;
use crate::output::{emit_ok, table};

pub fn run(json: bool, command: KitCommand) -> i32 {
    match command {
        KitCommand::List => list(json),
    }
}

fn list(json: bool) -> i32 {
    let rows: Vec<Value> = KITS
        .iter()
        .map(|(name, description)| json!({"name": name, "description": description}))
        .collect();
    let lines: Vec<Vec<String>> = KITS
        .iter()
        .map(|(name, description)| vec![name.to_string(), description.to_string()])
        .collect();
    emit_ok(json, Value::Array(rows), Vec::new(), || table(&lines))
}
