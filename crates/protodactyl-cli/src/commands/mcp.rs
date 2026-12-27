use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};

use protodactyl_model::Result;
use serde_json::{Value, json};

use crate::commands::common::internal;
use crate::output::emit_err;

const VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
const NOTATION: &str = include_str!("../../guide/notation.md");
const INSTRUCTIONS: &str = "Protodactyl keeps app and website mockups as files in design/. Read the notation once, then draw and change screens with sketch: it checks the layout and reports problems in words. Use read before a change, picture only to judge the look, context before writing app code, and compare after.";

pub fn run(json: bool, project: Option<PathBuf>) -> i32 {
    match serve(project) {
        Ok(()) => 0,
        Err(error) => emit_err(json, &error),
    }
}

fn tool(name: &str, about: &str, fields: Value, required: &[&str]) -> Value {
    json!({
        "name": name,
        "description": about,
        "inputSchema": {"type": "object", "properties": fields, "required": required},
    })
}

fn tools() -> Value {
    let text = |about: &str| json!({"type": "string", "description": about});
    json!([
        tool(
            "notation",
            "The sketch notation. Read it once before the first sketch.",
            json!({}),
            &[]
        ),
        tool(
            "sketch",
            "Draw or change screens from sketch lines. All or nothing, one undo step. Returns layout findings and the new ids.",
            json!({
                "sketch": text("the sketch lines"),
                "kit": {"type": "string", "enum": ["ios", "material3"], "description": "creates the project when there is none"},
                "target": {"type": "string", "enum": ["web", "flutter", "compose", "rn"], "description": "with kit: what the app is built with"},
            }),
            &["sketch"],
        ),
        tool(
            "read",
            "A screen as short sketch lines with its ids, links and states.",
            json!({"screen": text("screen id")}),
            &["screen"]
        ),
        tool("screens", "The ids of all screens.", json!({}), &[]),
        tool(
            "picture",
            "A screen as an image.",
            json!({"screen": text("screen id, or screen@state")}),
            &["screen"]
        ),
        tool(
            "context",
            "What an engineer needs to build a screen: tree, sizes, tokens, states and links.",
            json!({"screen": text("screen id"), "target": text("web, flutter, compose or rn")}),
            &["screen"],
        ),
        tool(
            "compare",
            "Compare the built screen with the mockup and list the differences.",
            json!({"screen": text("screen id"), "target": text("web, flutter, compose or rn")}),
            &["screen"],
        ),
        tool(
            "undo",
            "Undo the last change to the design.",
            json!({}),
            &[]
        ),
    ])
}

fn cli(project: &Option<PathBuf>, args: &[&str], input: &str) -> Result<(bool, String)> {
    let mut command = Command::new(std::env::current_exe().map_err(internal)?);
    if let Some(folder) = project {
        command.arg("--project").arg(folder);
    }
    let mut child = command
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(internal)?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(input.as_bytes());
    }
    let output = child.wait_with_output().map_err(internal)?;
    let text = [output.stdout, output.stderr]
        .iter()
        .map(|bytes| String::from_utf8_lossy(bytes).trim().to_string())
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    let done = output.status.success() || output.status.code() == Some(3);
    Ok((done, text))
}

const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let word = chunk
            .iter()
            .fold(0_u32, |word, byte| (word << 8) | u32::from(*byte))
            << (8 * (3 - chunk.len()));
        for place in 0..4 {
            out.push(if place > chunk.len() {
                '='
            } else {
                char::from(DIGITS[(word >> (18 - 6 * place)) as usize & 63])
            });
        }
    }
    out
}

fn said(text: String, failed: bool) -> Value {
    json!({"content": [{"type": "text", "text": text}], "isError": failed})
}

fn picture(project: &Option<PathBuf>, screen: &str) -> Result<Value> {
    let file = std::env::temp_dir().join(format!("protodactyl-mcp-{}.png", std::process::id()));
    let path = file.to_string_lossy().into_owned();
    let (done, text) = cli(
        project,
        &[
            "render", "--frame", "--scale", "1", "--out", &path, "--", screen,
        ],
        "",
    )?;
    if !done {
        return Ok(said(text, true));
    }
    let bytes = std::fs::read(&file).map_err(internal)?;
    let _ = std::fs::remove_file(&file);
    Ok(json!({"content": [{"type": "image", "data": base64(&bytes), "mimeType": "image/png"}]}))
}

fn call(project: &Option<PathBuf>, name: &str, args: &Value) -> Result<Option<Value>> {
    let field = |key: &str| args[key].as_str().unwrap_or_default();
    let screen = field("screen");
    let mut line: Vec<&str> = match name {
        "notation" => return Ok(Some(said(NOTATION.to_string(), false))),
        "picture" => return picture(project, screen).map(Some),
        "sketch" => vec!["sketch", "-", "--no-render"],
        "read" => vec!["inspect", "--format", "sketch"],
        "screens" => vec!["screen", "list"],
        "context" => vec!["context"],
        "compare" => vec!["compare"],
        "undo" => vec!["undo"],
        _ => return Ok(None),
    };
    for (key, flag) in [("kit", "--kit"), ("target", "--target")] {
        if !field(key).is_empty() && matches!(name, "sketch" | "context" | "compare") {
            line.extend([flag, field(key)]);
        }
    }
    if matches!(name, "read" | "context" | "compare") {
        line.extend(["--", screen]);
    }
    let (done, text) = cli(project, &line, field("sketch"))?;
    Ok(Some(said(text, !done)))
}

fn answer(project: &Option<PathBuf>, message: &Value) -> Option<Value> {
    let id = message.get("id")?.clone();
    let params = &message["params"];
    let result = match message["method"].as_str().unwrap_or_default() {
        "initialize" => {
            let asked = params["protocolVersion"].as_str().unwrap_or_default();
            let version = VERSIONS
                .into_iter()
                .find(|known| *known == asked)
                .unwrap_or(VERSIONS[0]);
            Ok(json!({
                "protocolVersion": version,
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "protodactyl", "version": env!("CARGO_PKG_VERSION")},
                "instructions": INSTRUCTIONS,
            }))
        }
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({"tools": tools()})),
        "tools/call" => {
            let name = params["name"].as_str().unwrap_or_default();
            match call(project, name, &params["arguments"]) {
                Ok(Some(value)) => Ok(value),
                Ok(None) => Err((-32602, format!("there is no tool {name:?}"))),
                Err(error) => Ok(said(error.message, true)),
            }
        }
        other => Err((-32601, format!("there is no method {other:?}"))),
    };
    Some(match result {
        Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
        Err((code, message)) => {
            json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
        }
    })
}

fn serve(project: Option<PathBuf>) -> Result<()> {
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let line = line.map_err(internal)?;
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(message) => answer(&project, &message),
            Err(error) => Some(
                json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": error.to_string()}}),
            ),
        };
        if let Some(reply) = reply {
            writeln!(out, "{reply}").map_err(internal)?;
            out.flush().map_err(internal)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::base64;

    #[test]
    fn base64_pads_short_ends() {
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"M"), "TQ==");
        assert_eq!(base64(b""), "");
    }
}
