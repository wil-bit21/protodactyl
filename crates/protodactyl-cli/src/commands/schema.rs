use std::str::FromStr;

use protodactyl_model::schema::{FileKind, schema_for};
use protodactyl_model::suggest::closest;
use protodactyl_model::{ErrorCode, ProtodactylError, Result};
use protodactyl_ops::op::{op_names, op_schema, op_summaries, ops_schema};
use serde_json::{Map, Value};

use crate::cli::SchemaArgs;
use crate::output::{emit_err, emit_ok};

const KINDS: [(&str, FileKind); 6] = [
    ("manifest", FileKind::Manifest),
    ("tokens", FileKind::Tokens),
    ("screen", FileKind::Screen),
    ("component", FileKind::Component),
    ("flows", FileKind::Flows),
    ("capture", FileKind::Capture),
];

fn node_schema() -> Value {
    let defs = schema_for(FileKind::Screen)
        .get("$defs")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let mut node = defs.get("Node").cloned().unwrap_or(Value::Null);
    if let Some(object) = node.as_object_mut() {
        let mut rest = defs;
        rest.remove("Node");
        object.insert(
            "$schema".to_string(),
            Value::String("https://json-schema.org/draft/2020-12/schema".to_string()),
        );
        object.insert("$defs".to_string(), Value::Object(rest));
    }
    node
}

fn op_schema_for(name: Option<&str>) -> Result<Value> {
    let Some(name) = name else {
        return Err(
            ProtodactylError::new(ErrorCode::Usage, "schema op needs an op name")
                .with_hint(format!("use one of: {}", op_names().join(", "))),
        );
    };
    op_schema(name).ok_or_else(|| {
        let hint = match closest(name, op_names().into_iter()) {
            Some(near) => {
                format!("did you mean {near:?}? run `protodactyl schema ops` to list every op")
            }
            None => format!("use one of: {}", op_names().join(", ")),
        };
        ProtodactylError::new(ErrorCode::Usage, format!("unknown op {name:?}")).with_hint(hint)
    })
}

fn build(args: &SchemaArgs) -> Result<Value> {
    if let (Some(kind), Some(extra)) = (args.kind.as_deref(), &args.name)
        && kind != "op"
    {
        return Err(ProtodactylError::new(
            ErrorCode::Usage,
            format!("unexpected argument {extra:?} after schema {kind}"),
        )
        .with_hint("only `protodactyl schema op <name>` takes a name"));
    }
    match args.kind.as_deref() {
        Some("ops") if args.full => Ok(ops_schema()),
        Some("ops") => Ok(Value::Array(
            op_summaries()
                .into_iter()
                .map(|(op, summary)| serde_json::json!({ "op": op, "summary": summary }))
                .collect(),
        )),
        Some("op") => op_schema_for(args.name.as_deref()),
        Some("node") => Ok(node_schema()),
        Some(kind) => {
            let file_kind = FileKind::from_str(kind).map_err(|_| {
                ProtodactylError::new(ErrorCode::Usage, format!("unknown schema kind {kind:?}")).with_hint(
                    "use manifest, tokens, screen, component, flows, capture, node, ops or op <name>",
                )
            })?;
            Ok(schema_for(file_kind))
        }
        None => {
            let all: Map<String, Value> = KINDS
                .iter()
                .map(|(name, kind)| (name.to_string(), schema_for(*kind)))
                .collect();
            Ok(Value::Object(all))
        }
    }
}

fn ops_list_text() -> String {
    let rows = op_summaries();
    let width = rows.iter().map(|(name, _)| name.len()).max().unwrap_or(0);
    let mut lines: Vec<String> = rows
        .iter()
        .map(|(name, summary)| format!("{name:<width$}  {summary}"))
        .collect();
    lines.push("protodactyl schema op <name> shows one op in full with an example; protodactyl schema ops --full prints every op as one JSON Schema".to_string());
    lines.join("\n")
}

pub fn run(json: bool, args: SchemaArgs) -> i32 {
    let result: std::result::Result<Value, ProtodactylError> = build(&args);
    match result {
        Ok(schema) => {
            let list = args.kind.as_deref() == Some("ops") && !args.full;
            let text = if list {
                ops_list_text()
            } else {
                serde_json::to_string_pretty(&schema).unwrap_or_default()
            };
            emit_ok(json, schema, Vec::new(), || text)
        }
        Err(error) => emit_err(json, &error),
    }
}
