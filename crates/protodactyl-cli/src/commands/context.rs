use std::path::{Path, PathBuf};
use std::str::FromStr;

use protodactyl_context::{
    ContextBundle, ExportTarget, build_component_context, build_context, to_markdown,
};
use protodactyl_model::validate::Diagnostic;
use protodactyl_model::{DiskAssets, ErrorCode, Project, ProtodactylError, Result, ScreenRef};
use serde_json::{Value, json};

use crate::cli::RenderFormat;
use crate::cli::{ContextArgs, ContextFormat, RenderArgs};
use crate::commands::common::{
    Reply, dedup_diagnostics, finish, internal, load, normalize_json_numbers, usage,
};
use crate::commands::render::{all_screen_refs, render_one, write_outputs};

const TARGET_HINT: &str = "use one of: flutter, compose, rn, web";

pub(crate) fn resolve_target(project: &Project, flag: Option<&str>) -> Result<ExportTarget> {
    if let Some(raw) = flag {
        return ExportTarget::from_str(raw)
            .map_err(|_| usage(format!("unknown target {raw:?}"), TARGET_HINT));
    }
    match project.manifest.targets.first() {
        Some(target) => Ok(ExportTarget::from(*target)),
        None => Err(usage(
            "no target: pass --target flutter|compose|rn|web",
            "pass --target flutter, compose, rn or web, or set a default once with: protodactyl config set targets=web",
        )),
    }
}

fn render_args(mode: Option<&str>) -> RenderArgs {
    RenderArgs {
        screen: None,
        all: false,
        out: None,
        out_dir: None,
        format: Some(RenderFormat::Png),
        scale: Some(1.0),
        frame: false,
        system_ui: true,
        mode: mode.map(str::to_string),
        device: None,
        highlight: None,
    }
}

fn screen_bundle(
    root: &Path,
    project: &Project,
    screen: &ScreenRef,
    target: ExportTarget,
    mode: Option<&str>,
    fallbacks: &mut Vec<Diagnostic>,
) -> Result<ContextBundle> {
    let args = render_args(mode);
    let output = render_one(root, project, &args, RenderFormat::Png, screen)?;
    let assets = DiskAssets::new(project.design_dir());
    let mut bundle = build_context(project, screen, target, mode, &assets)?;
    let relative = output
        .label
        .strip_prefix("design/")
        .unwrap_or(&output.label)
        .to_string();
    bundle.header.render = Some(relative);
    write_outputs(std::slice::from_ref(&output))?;
    fallbacks.extend(output.warnings.iter().cloned());
    Ok(bundle)
}

fn bundle_json(bundle: &ContextBundle) -> Result<Value> {
    let value = serde_json::to_value(bundle).map_err(internal)?;
    Ok(normalize_json_numbers(value))
}

fn present(
    bundles: &[(String, ContextBundle)],
    format: ContextFormat,
    many: bool,
) -> Result<Reply> {
    match format {
        ContextFormat::Md => {
            let docs: Vec<(String, String)> = bundles
                .iter()
                .map(|(label, bundle)| (label.clone(), to_markdown(bundle)))
                .collect();
            let text = docs
                .iter()
                .map(|(_, markdown)| markdown.trim_end())
                .collect::<Vec<_>>()
                .join("\n\n---\n\n");
            let data = if many {
                Value::Array(
                    docs.iter()
                        .map(|(screen, markdown)| json!({"screen": screen, "markdown": markdown}))
                        .collect(),
                )
            } else {
                json!({"markdown": docs[0].1})
            };
            Ok(Reply::new(data, text))
        }
        ContextFormat::Json => {
            let mut values = Vec::new();
            for (_, bundle) in bundles {
                values.push(bundle_json(bundle)?);
            }
            let text = values
                .iter()
                .map(|value| serde_json::to_string_pretty(value).map_err(internal))
                .collect::<Result<Vec<_>>>()?
                .join("\n");
            let data = if many {
                Value::Array(values)
            } else {
                values.remove(0)
            };
            Ok(Reply::new(data, text))
        }
    }
}

fn execute(project_flag: Option<PathBuf>, args: ContextArgs) -> Result<Reply> {
    let (root, project) = load(project_flag)?;
    let target = resolve_target(&project, args.target.as_deref())?;
    let mode = args.mode.as_deref();
    let mut fallbacks = Vec::new();
    let (bundles, many) = if let Some(id) = args.component.as_deref() {
        let assets = DiskAssets::new(project.design_dir());
        let bundle = build_component_context(&project, id, target, mode, &assets)?;
        (vec![(id.to_string(), bundle)], false)
    } else if args.all {
        let mut bundles = Vec::new();
        for screen in all_screen_refs(&project)? {
            let bundle = screen_bundle(&root, &project, &screen, target, mode, &mut fallbacks)?;
            bundles.push((screen_label(&screen), bundle));
        }
        (bundles, true)
    } else if let Some(raw) = args.screen.as_deref() {
        let screen = ScreenRef::parse(raw)?;
        let bundle = screen_bundle(&root, &project, &screen, target, mode, &mut fallbacks)?;
        (vec![(screen_label(&screen), bundle)], false)
    } else {
        return Err(ProtodactylError::new(
            ErrorCode::Usage,
            "context requires a screen, --all or --component",
        ));
    };
    let mut reply = present(&bundles, args.format, many)?;
    reply.warnings = dedup_diagnostics(fallbacks);
    Ok(reply)
}

fn screen_label(screen: &ScreenRef) -> String {
    match &screen.state {
        Some(state) => format!("{}@{state}", screen.screen),
        None => screen.screen.to_string(),
    }
}

pub fn run(json: bool, project: Option<PathBuf>, args: ContextArgs) -> i32 {
    finish(json, execute(project, args))
}
