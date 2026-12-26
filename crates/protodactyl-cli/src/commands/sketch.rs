use std::path::PathBuf;

use protodactyl_model::{Node, NodeKind, Platform, PlatformForm, Project, Result, ScreenRef};
use protodactyl_ops::Op;
use protodactyl_ops::sketch::compile;
use serde_json::json;

use crate::cli::{RenderArgs, RenderFormat, SketchArgs};
use crate::commands::common::{Reply, dedup_diagnostics, finish, load, read_input, submit, usage};
use crate::commands::render::{render_one, write_outputs};

const TEXT_LIMIT: usize = 28;

pub fn run(json: bool, project: Option<PathBuf>, args: SketchArgs) -> i32 {
    finish(json, execute(project, args))
}

fn outline(node: &Node, android: bool, depth: usize, lines: &mut Vec<String>) {
    if node
        .platform
        .is_some_and(|form| (form == PlatformForm::Android) != android)
    {
        return;
    }
    let mut line = format!("{}{}", "  ".repeat(depth), node.id);
    if let Some(component) = &node.component {
        line.push_str(&format!(" ({component})"));
    }
    if let Some(text) = node
        .text
        .as_deref()
        .filter(|_| node.r#type == NodeKind::Text)
    {
        let short: String = text.chars().take(TEXT_LIMIT).collect();
        let more = if short.len() < text.len() { "…" } else { "" };
        line.push_str(&format!(" \"{short}{more}\""));
    }
    let prefix = format!("{}-", node.id);
    let inner = node.walk().count() - 1;
    if inner > 0
        && node
            .children
            .iter()
            .all(|c| c.id.as_str().starts_with(&prefix))
    {
        line.push_str(&format!(" (+{inner} inside, ids start with {prefix})"));
        lines.push(line);
        return;
    }
    lines.push(line);
    for child in &node.children {
        outline(child, android, depth + 1, lines);
    }
}

fn ids(project: &Project, id: &str) -> Result<String> {
    let screen = project.screen(id)?;
    let device = screen
        .device
        .as_deref()
        .unwrap_or(&project.manifest.default_device);
    let android = project
        .manifest
        .device(device)
        .is_some_and(|device| device.platform == Platform::Android);
    let mut lines = vec![format!("ids of {id}:")];
    outline(&screen.root, android, 1, &mut lines);
    for (name, state) in &screen.states {
        for node in state.overrides.iter().filter_map(|ov| ov.node.as_ref()) {
            lines.push(format!("  in state {name}:"));
            outline(node, android, 2, &mut lines);
        }
    }
    Ok(lines.join("\n"))
}

fn render_args() -> RenderArgs {
    RenderArgs {
        screen: None,
        all: false,
        out: None,
        out_dir: None,
        format: Some(RenderFormat::Png),
        scale: Some(1.0),
        frame: true,
        system_ui: true,
        mode: None,
        device: None,
        highlight: None,
    }
}

fn execute(project: Option<PathBuf>, args: SketchArgs) -> Result<Reply> {
    let Some(source) = &args.source else {
        let (_, loaded) = load(project)?;
        let wanted: Vec<String> = match &args.ids {
            Some(screen) if !screen.is_empty() => vec![screen.clone()],
            Some(_) => loaded.screens.keys().cloned().collect(),
            None => {
                return Err(usage(
                    "sketch needs a file, or --ids to list the ids of a screen",
                    "run protodactyl sketch <file>, or protodactyl guide --topic sketch for the notation",
                ));
            }
        };
        let text = wanted
            .iter()
            .map(|screen| ids(&loaded, screen))
            .collect::<Result<Vec<_>>>()?
            .join("\n");
        return Ok(Reply::new(json!({"ids": text}), text));
    };
    let (bytes, name) = read_input(source)?;
    let text = String::from_utf8_lossy(&bytes);
    let (_, before) = load(project.clone())?;
    let sketch = compile(&before, &text).map_err(|mut error| {
        error.message = format!("{name}: {}", error.message);
        error
    })?;
    let mut drawn: Vec<String> = Vec::new();
    let mut listed: Vec<String> = Vec::new();
    let mut everything = false;
    for op in &sketch.ops {
        match op {
            Op::ScreenPut { screen } => {
                let id = screen.id.to_string();
                if !before.screens.contains_key(&id) || text_redraws(&text, &id) {
                    listed.push(id.clone());
                }
                drawn.push(id);
            }
            Op::TokenSet { .. } | Op::ComponentPut { .. } => everything = true,
            _ => {}
        }
    }
    let mut reply = submit(project.clone(), sketch.ops, &args.write, None)?;
    if args.write.dry_run {
        return Ok(reply);
    }
    let (root, after) = load(project)?;
    if everything {
        drawn = after.screens.keys().cloned().collect();
    }
    drawn.retain(|id| {
        !sketch
            .edited
            .iter()
            .any(|state| state.starts_with(&format!("{id}@")))
    });
    drawn.extend(sketch.edited);
    let mut lines = vec![reply.text.clone()];
    let mut files = Vec::new();
    if !args.no_render {
        let render = render_args();
        for label in &drawn {
            let screen = ScreenRef::parse(label)?;
            let output = render_one(&root, &after, &render, RenderFormat::Png, &screen)?;
            write_outputs(std::slice::from_ref(&output))?;
            lines.push(format!("rendered {}", output.label));
            files.push(output.label.clone());
            reply.warnings.extend(output.warnings);
        }
    }
    for id in &listed {
        lines.push(ids(&after, id)?);
    }
    reply.warnings = dedup_diagnostics(reply.warnings);
    if let serde_json::Value::Object(map) = &mut reply.data {
        map.insert("renders".to_string(), json!(files));
    }
    reply.text = lines.join("\n");
    Ok(reply)
}

fn text_redraws(source: &str, id: &str) -> bool {
    source.lines().any(|line| {
        let mut words = line.split_whitespace();
        !line.starts_with(' ') && words.next() == Some("screen") && words.next() == Some(id)
    })
}
