use std::collections::BTreeSet;
use std::path::PathBuf;

use protodactyl_model::validate::Diagnostic;
use protodactyl_model::{
    ErrorCode, Node, NodeKind, Platform, PlatformForm, Project, Result, ScreenRef,
};
use protodactyl_ops::Op;
use protodactyl_ops::sketch::{compile, is_ready_made};
use serde_json::json;

use crate::cli::{InitArgs, RenderArgs, RenderFormat, SketchArgs, WriteFlags};
use crate::commands::common::{Reply, dedup_diagnostics, finish, load, read_input, submit, usage};
use crate::commands::outline::links;
use crate::commands::render::{render_one, write_outputs};
use crate::commands::sheet::{self, Shot};
use crate::commands::validate::name_of;
use crate::context::project_root;

const TEXT_LIMIT: usize = 28;
const FINDING_LIMIT: usize = 12;

pub fn run(json: bool, project: Option<PathBuf>, args: SketchArgs) -> i32 {
    finish(json, execute(project, args))
}

fn outline(node: &Node, android: bool, depth: usize, lines: &mut Vec<String>) {
    if !drawn_for(node, android) {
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
    if is_ready_made(node) {
        line.push_str(&format!(" (+{inner} inside, ids start with {prefix})"));
        lines.push(line);
        return;
    }
    lines.push(line);
    for child in &node.children {
        outline(child, android, depth + 1, lines);
    }
}

fn drawn_for(node: &Node, android: bool) -> bool {
    node.platform
        .is_none_or(|form| (form == PlatformForm::Android) == android)
}

fn brief(node: &Node, android: bool) -> String {
    let id = node.id.to_string();
    let children: Vec<&Node> = node
        .children
        .iter()
        .filter(|child| drawn_for(child, android))
        .collect();
    if children.is_empty() {
        return id;
    }
    if is_ready_made(node) {
        return format!("{id}*");
    }
    let inside: Vec<String> = children.iter().map(|c| brief(c, android)).collect();
    format!("{id}[{}]", inside.join(" "))
}

fn is_android(project: &Project, device: Option<&str>) -> bool {
    project
        .manifest
        .device(device.unwrap_or(&project.manifest.default_device))
        .is_some_and(|device| device.platform == Platform::Android)
}

fn brief_ids(project: &Project, id: &str) -> Result<String> {
    let screen = project.screen(id)?;
    let android = is_android(project, screen.device.as_deref());
    Ok(format!("ids {id}: {}", brief(&screen.root, android)))
}

fn finding(item: &Diagnostic) -> String {
    format!(
        "{} {}: {}; {}",
        name_of(&item.code),
        item.at.as_deref().unwrap_or_default(),
        item.message,
        item.hint.as_deref().unwrap_or_default()
    )
}

fn changed(data: &serde_json::Value) -> String {
    let names = |key: &str| {
        data[key]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|path| path.as_str())
            .map(|path| {
                path.trim_end_matches(".json")
                    .rsplit('/')
                    .next()
                    .unwrap_or(path)
                    .to_string()
            })
            .collect::<Vec<_>>()
    };
    let mut written = names("created");
    written.extend(names("changed"));
    let removed = names("removed");
    let mut parts = Vec::new();
    if !written.is_empty() {
        parts.push(format!("wrote {}", written.join(", ")));
    }
    if !removed.is_empty() {
        parts.push(format!("removed {}", removed.join(", ")));
    }
    if parts.is_empty() {
        "no changes".to_string()
    } else {
        parts.join("; ")
    }
}

fn ensure_project(project: Option<PathBuf>, args: &SketchArgs) -> Result<()> {
    let Err(mut error) = project_root(project.clone()) else {
        return Ok(());
    };
    if error.code != ErrorCode::NoProject {
        return Err(error);
    }
    if args.kit.is_none() || args.write.dry_run {
        error.hint = Some(
            "add --kit ios or --kit material3 (and --target web for a website) to create the project with this sketch"
                .to_string(),
        );
        return Err(error);
    }
    crate::commands::init::create(
        project,
        &InitArgs {
            device: None,
            target: args.target.clone(),
            name: None,
            kit: args.kit.clone(),
            write: WriteFlags {
                dry_run: false,
                expect_rev: None,
            },
        },
    )
    .map(|_| ())
}

fn ids(project: &Project, id: &str) -> Result<String> {
    let screen = project.screen(id)?;
    let android = is_android(project, screen.device.as_deref());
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

pub(crate) fn render_args() -> RenderArgs {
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
    ensure_project(project.clone(), &args)?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let (_, before) = load(project.clone())?;
    let sketch = compile(&before, &text).map_err(|mut error| {
        error.message = format!("{name}: {}", error.message);
        error
    })?;
    let mut drawn: Vec<String> = Vec::new();
    let mut listed: Vec<String> = Vec::new();
    let mut redrawn: Vec<String> = Vec::new();
    let mut everything = false;
    for op in &sketch.ops {
        match op {
            Op::ScreenPut { screen } => {
                let id = screen.id.to_string();
                if !before.screens.contains_key(&id) || text_redraws(&text, &id) {
                    listed.push(id.clone());
                }
                redrawn.push(id.clone());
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
    let screens = drawn
        .iter()
        .map(|label| ScreenRef::parse(label))
        .collect::<Result<Vec<_>>>()?;
    let mut lines = vec![changed(&reply.data)];
    let mut shots = Vec::new();
    let mut renders = Vec::new();
    let mut pictures = Vec::new();
    if !args.no_render {
        let render = render_args();
        for screen in &screens {
            let mut output = render_one(&root, &after, &render, RenderFormat::Png, screen)?;
            let same = std::fs::read(&output.destination).is_ok_and(|old| old == output.bytes);
            write_outputs(std::slice::from_ref(&output))?;
            renders.push(output.label.clone());
            if same && !redrawn.contains(&screen.to_string()) {
                continue;
            }
            reply.warnings.append(&mut output.warnings);
            if let Some(image) = output.image.take() {
                shots.push(Shot {
                    screen: screen.clone(),
                    label: output.label,
                    image,
                });
            }
        }
        pictures = sheet::write(&root, &shots)?;
    }
    let findings = protodactyl_context::fit_diagnostics(&after, &screens);
    if findings.is_empty() {
        lines.push("layout checks: no problems".to_string());
    } else {
        lines.push(format!("layout checks: {} to fix", findings.len()));
        lines.extend(findings.iter().take(FINDING_LIMIT).map(finding));
        if findings.len() > FINDING_LIMIT {
            lines.push(format!("and {} more", findings.len() - FINDING_LIMIT));
        }
    }
    lines.extend(pictures.iter().map(sheet::Picture::line));
    for id in &listed {
        lines.push(brief_ids(&after, id)?);
    }
    let shown: BTreeSet<&str> = screens
        .iter()
        .map(|screen| screen.screen.as_str())
        .collect();
    for id in shown {
        let taps: Vec<String> = links(&after, id)
            .iter()
            .map(|(from, to)| format!("{from} -> {to}"))
            .collect();
        if !taps.is_empty() {
            lines.push(format!("links {id}: {}", taps.join(", ")));
        }
    }
    reply.warnings = dedup_diagnostics(reply.warnings);
    if let serde_json::Value::Object(map) = &mut reply.data {
        let sheets: Vec<&str> = pictures.iter().map(|item| item.label.as_str()).collect();
        map.insert("renders".to_string(), json!(renders));
        map.insert("pictures".to_string(), json!(sheets));
        map.insert("findings".to_string(), json!(findings));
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
