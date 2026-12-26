use std::path::PathBuf;

use protodactyl_model::{Action, OverlayPosition, Result, Transition, TransitionType, Trigger};
use protodactyl_ops::Op;

use crate::cli::FlowCommand;
use crate::commands::common::{
    Reply, finish, internal, load, parse_choice, parse_node, submit, usage,
};

const TRIGGERS: [&str; 5] = [
    "tap",
    "long-press",
    "swipe-left",
    "swipe-right",
    "after-delay",
];
const ACTIONS: [&str; 6] = [
    "navigate",
    "back",
    "overlay",
    "close-overlay",
    "open-url",
    "set-state",
];
const TRANSITIONS: [&str; 4] = ["instant", "push", "slide", "dissolve"];
const POSITIONS: [&str; 3] = ["center", "top", "bottom"];

fn parse_transition(raw: &str) -> Result<Transition> {
    let hint = "use <type>:<ms>, for example push:250";
    let Some((kind, duration)) = raw.split_once(':') else {
        return Err(usage(format!("invalid transition {raw:?}"), hint));
    };
    let duration: u32 = duration
        .parse()
        .map_err(|_| usage(format!("invalid transition duration in {raw:?}"), hint))?;
    let r#type: TransitionType = parse_choice(kind, "transition type", &TRANSITIONS)?;
    Ok(Transition { r#type, duration })
}

fn list(project: Option<PathBuf>) -> Result<Reply> {
    let (_, loaded) = load(project)?;
    let data = serde_json::to_value(&loaded.flows).map_err(internal)?;
    let text = flow_words(&data);
    Ok(Reply::new(data, text))
}

pub fn run(json: bool, project: Option<PathBuf>, command: FlowCommand) -> i32 {
    finish(json, execute(project, command))
}

fn execute(project: Option<PathBuf>, command: FlowCommand) -> Result<Reply> {
    match command {
        FlowCommand::List => list(project),
        FlowCommand::Link {
            from,
            on,
            action,
            to,
            url,
            state,
            transition,
            position,
            delay,
            write,
        } => {
            let (from, _) = parse_node(&from)?;
            let on: Trigger = parse_choice(&on, "trigger", &TRIGGERS)?;
            if delay.is_some() && on != Trigger::AfterDelay {
                return Err(usage(
                    "--delay only applies to --on after-delay",
                    "use --on after-delay --delay 1500, or leave --delay out",
                ));
            }
            let action: Action = parse_choice(&action, "action", &ACTIONS)?;
            let transition = transition.as_deref().map(parse_transition).transpose()?;
            let position: Option<OverlayPosition> = position
                .as_deref()
                .map(|p| parse_choice(p, "overlay position", &POSITIONS))
                .transpose()?;
            let first_screen = from.screen.to_string();
            let needs_start = load(project.clone())?.1.flows.start.is_none();
            let mut ops = vec![Op::FlowLink {
                from,
                on,
                action,
                to,
                transition,
                position,
                url,
                state,
                delay,
            }];
            if needs_start {
                ops.push(Op::FlowStart {
                    screen: first_screen.clone(),
                });
            }
            let mut reply = submit(project, ops, &write, None)?;
            if needs_start {
                note_start(&mut reply, &first_screen, write.dry_run);
            }
            Ok(reply)
        }
        FlowCommand::Unlink { from, on, write } => {
            let (from, _) = parse_node(&from)?;
            let on: Trigger = parse_choice(&on, "trigger", &TRIGGERS)?;
            submit(project, vec![Op::FlowUnlink { from, on }], &write, None)
        }
        FlowCommand::Start { screen, write } => {
            submit(project, vec![Op::FlowStart { screen }], &write, None)
        }
    }
}

fn note_start(reply: &mut Reply, screen: &str, dry_run: bool) {
    let verb = if dry_run { "would set" } else { "set" };
    let line = format!(
        "{verb} the start screen to {screen}, the source of this first link; change it with: protodactyl flow start <screen>"
    );
    if !reply.text.is_empty() {
        reply.text.push('\n');
    }
    reply.text.push_str(&line);
    if !dry_run && let serde_json::Value::Object(map) = &mut reply.data {
        map.insert("startSet".to_string(), serde_json::json!(screen));
    }
}

fn plain(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(text) => text.clone(),
        serde_json::Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn link_words(link: &serde_json::Value) -> String {
    let get = |key: &str| plain(&link[key]);
    let mut what = match get("action").as_str() {
        "navigate" => format!("navigate to {}", get("to")),
        "back" => "go back".to_string(),
        "overlay" => format!("open overlay {}", get("to")),
        "close-overlay" => "close the overlay".to_string(),
        "open-url" => format!("open {}", get("url")),
        "set-state" => format!("set state {}", get("state")),
        other => other.to_string(),
    };
    if !get("position").is_empty() {
        what.push_str(&format!(" at {}", get("position")));
    }
    let mut extras = Vec::new();
    if let Some(kind) = link["transition"]["type"].as_str() {
        extras.push(format!(
            "{kind}, {} ms",
            plain(&link["transition"]["duration"])
        ));
    }
    if !get("delay").is_empty() {
        extras.push(format!("after {} ms", get("delay")));
    }
    let suffix = if extras.is_empty() {
        String::new()
    } else {
        format!(" ({})", extras.join(", "))
    };
    format!("{}: on {}, {what}{suffix}", get("from"), get("on"))
}

fn flow_words(data: &serde_json::Value) -> String {
    let start = data["start"].as_str().unwrap_or("none");
    let mut lines = vec![format!("start: {start}")];
    match data["links"].as_array() {
        Some(links) if !links.is_empty() => lines.extend(links.iter().map(link_words)),
        _ => lines.push("no links yet; add one with: protodactyl flow link <screen/node> --on tap --action navigate --to <screen>".to_string()),
    }
    lines.join("\n")
}
