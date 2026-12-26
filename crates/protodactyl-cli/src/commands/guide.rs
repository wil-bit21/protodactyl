use protodactyl_model::Target;
use serde_json::json;

use crate::cli::{GuideArgs, GuideTopic};
use crate::output::emit_ok;

const BASE: &str = include_str!("../../guide/base.md");
const AUTHORING: &str = include_str!("../../guide/authoring.md");
const SKETCH: &str = include_str!("../../guide/sketch.md");
const LAYOUT: &str = include_str!("../../guide/layout.md");
const VISUALS: &str = include_str!("../../guide/visuals.md");
const FLUTTER: &str = include_str!("../../guide/flutter.md");
const COMPOSE: &str = include_str!("../../guide/compose.md");
const RN: &str = include_str!("../../guide/rn.md");
const WEB: &str = include_str!("../../guide/web.md");

fn section(heading: &str) -> String {
    let normalized = BASE.replace("\r\n", "\n");
    let marker = format!("\n{heading}\n");
    let start = normalized
        .find(&marker)
        .map(|at| at + 1)
        .unwrap_or_else(|| panic!("guide section {heading} is missing"));
    let rest = &normalized[start..];
    let end = rest[heading.len()..]
        .find("\n## ")
        .map(|at| at + heading.len())
        .unwrap_or(rest.len());
    format!("{}\n", rest[..end].trim_end())
}

fn topic_text(topic: GuideTopic) -> String {
    match topic {
        GuideTopic::All => format!("{BASE}\n{SKETCH}\n{AUTHORING}\n{LAYOUT}\n{VISUALS}"),
        GuideTopic::Authoring => AUTHORING.to_string(),
        GuideTopic::Sketch => SKETCH.to_string(),
        GuideTopic::Layout => LAYOUT.to_string(),
        GuideTopic::Visuals => VISUALS.to_string(),
        GuideTopic::Editing => section("## Editing"),
        GuideTopic::Import => section("## Import"),
        GuideTopic::Compare => section("## Compare"),
        GuideTopic::Serve => section("## Serve"),
        GuideTopic::Errors => section("## Common errors"),
    }
}

fn markdown(target: Option<Target>, topic: Option<GuideTopic>) -> String {
    let mut text = match topic {
        Some(topic) => topic_text(topic),
        None => BASE.to_string(),
    };
    let extra = match target {
        None => return text,
        Some(Target::Flutter) => FLUTTER,
        Some(Target::Compose) => COMPOSE,
        Some(Target::Rn) => RN,
        Some(Target::Web) => WEB,
    };
    text.push('\n');
    text.push_str(extra);
    text
}

pub fn run(json: bool, args: GuideArgs) -> i32 {
    let text = markdown(args.target, args.topic);
    let data = json!({ "markdown": text });
    emit_ok(json, data, Vec::new(), || text.trim_end().to_string())
}
