use std::path::PathBuf;

use protodactyl_model::id::ID_HINT;
use protodactyl_model::suggest::closest;
use protodactyl_model::{ErrorCode, NodeId, ProtodactylError, Result, from_json_bytes};
use protodactyl_ops::Op;
use protodactyl_ops::op::op_names;
use serde_json::{Value, json};

use crate::cli::ApplyArgs;
use crate::commands::common::{Reply, finish, read_input, submit};

fn bad_id_path(value: &Value, trail: &mut Vec<String>) -> Option<String> {
    match value {
        Value::Object(map) => {
            if let Some(Value::String(id)) = map.get("id")
                && NodeId::new(id).is_err()
            {
                return Some(trail.join("."));
            }
            for (key, child) in map {
                if key == "children"
                    && let Value::Array(items) = child
                {
                    for (i, item) in items.iter().enumerate() {
                        let own = item.get("id").and_then(Value::as_str);
                        let segment = match own {
                            Some(id) if NodeId::new(id).is_ok() => id.to_string(),
                            _ => format!("children[{i}]"),
                        };
                        trail.push(segment);
                        if let Some(found) = bad_id_path(item, trail) {
                            return Some(found);
                        }
                        trail.pop();
                    }
                    continue;
                }
                trail.push(key.clone());
                if let Some(found) = bad_id_path(child, trail) {
                    return Some(found);
                }
                trail.pop();
            }
            None
        }
        Value::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                if let Some(last) = trail.last_mut() {
                    last.push_str(&format!("[{i}]"));
                }
                if let Some(found) = bad_id_path(item, trail) {
                    return Some(found);
                }
                if let Some(last) = trail.last_mut() {
                    let cut = last.rfind('[').unwrap_or(last.len());
                    last.truncate(cut);
                }
            }
            None
        }
        _ => None,
    }
}

fn bad_op(
    file: &str,
    index: usize,
    op: Option<&str>,
    error: &str,
    item: &Value,
) -> ProtodactylError {
    let names = op_names();
    let (label, hint) = match op {
        Some(op) if names.contains(&op) => (
            format!("op {index} ({op})"),
            format!("see protodactyl schema op {op} for its fields and a working example"),
        ),
        Some(op) => {
            let hint = match closest(op, names.iter().copied()) {
                Some(near) => {
                    format!("did you mean {near:?}? run `protodactyl schema ops` to list every op")
                }
                None => "run `protodactyl schema ops` to list every op".to_string(),
            };
            (format!("op {index} ({op})"), hint)
        }
        None => (
            format!("op {index}"),
            "every op needs an \"op\" field; run `protodactyl schema ops` to list every op"
                .to_string(),
        ),
    };
    let nested_override = matches!(op, Some("state.override" | "state.add" | "state.set"))
        && error.contains("unknown variant");
    let code = if nested_override {
        ErrorCode::InvalidOverride
    } else {
        ErrorCode::InvalidValue
    };
    let path = if error.contains("invalid id") {
        bad_id_path(item, &mut Vec::new()).filter(|path| !path.is_empty())
    } else {
        None
    };
    match path {
        Some(path) => ProtodactylError::new(code, format!("{file}: {label}: {error} at {path}"))
            .with_hint(format!("{ID_HINT}; {hint}"))
            .with_details(json!({"opIndex": index, "path": path})),
        None => ProtodactylError::new(code, format!("{file}: {label}: {error}"))
            .with_hint(hint)
            .with_details(json!({"opIndex": index})),
    }
}

fn parse_ops(bytes: &[u8], name: &str) -> Result<Vec<Op>> {
    let value: Value = from_json_bytes(bytes, name)?;
    let Value::Array(items) = value else {
        return Err(ProtodactylError::new(
            ErrorCode::InvalidValue,
            format!("{name}: expected a JSON array of ops"),
        )
        .with_hint("write [{\"op\": \"node.set\", ...}, ...]"));
    };
    items
        .into_iter()
        .enumerate()
        .map(|(index, item)| {
            let op_name = item.get("op").and_then(Value::as_str).map(str::to_string);
            serde_json::from_value::<Op>(item.clone())
                .map_err(|error| bad_op(name, index, op_name.as_deref(), &error.to_string(), &item))
        })
        .collect()
}

pub fn run(json: bool, project: Option<PathBuf>, args: ApplyArgs) -> i32 {
    finish(json, execute(project, args))
}

fn execute(project: Option<PathBuf>, args: ApplyArgs) -> Result<Reply> {
    let (bytes, name) = read_input(&args.source)?;
    let ops = parse_ops(&bytes, &name)?;
    submit(project, ops, &args.write, None)
}
