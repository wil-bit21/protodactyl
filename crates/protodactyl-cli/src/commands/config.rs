use std::path::PathBuf;

use protodactyl_model::Result;
use protodactyl_ops::Op;

use crate::cli::ConfigCommand;
use crate::commands::common::{Reply, finish, parse_pairs, submit};

pub fn run(json: bool, project: Option<PathBuf>, command: ConfigCommand) -> i32 {
    finish(json, execute(project, command))
}

fn execute(project: Option<PathBuf>, command: ConfigCommand) -> Result<Reply> {
    match command {
        ConfigCommand::Set { pairs, write } => {
            let mut set = parse_pairs(&pairs)?;
            list_fields_as_arrays(&mut set);
            submit(project, vec![Op::ManifestSet { set }], &write, None)
        }
    }
}

fn list_fields_as_arrays(set: &mut std::collections::BTreeMap<String, serde_json::Value>) {
    if let Some(serde_json::Value::String(raw)) = set.get("targets") {
        let items: Vec<serde_json::Value> = raw
            .split(',')
            .map(|item| serde_json::Value::String(item.trim().to_string()))
            .collect();
        set.insert("targets".to_string(), serde_json::Value::Array(items));
    }
}
