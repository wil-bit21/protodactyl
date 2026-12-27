use std::path::PathBuf;

use protodactyl_layout::{inspect_json, inspect_tree, layout_screen, layout_warnings};
use protodactyl_model::{
    DiskAssets, ErrorCode, Project, ProtodactylError, ScreenRef, explain_absent, resolve_screen,
};
use protodactyl_text::FontSet;
use serde_json::Value;

use crate::cli::{InspectArgs, InspectFormat};
use crate::commands::common::{font_fallback_warnings, internal, load};
use crate::commands::outline::read_screens;
use crate::output::{emit_err, emit_ok};

fn inspect_loaded(
    json_output: bool,
    project: &Project,
    args: &InspectArgs,
    screen: ScreenRef,
) -> i32 {
    let assets = DiskAssets::new(project.design_dir());
    let resolved = match resolve_screen(
        project,
        &screen,
        args.mode.as_deref(),
        args.device.as_deref(),
    ) {
        Ok(resolved) => resolved,
        Err(error) => return emit_err(json_output, &error),
    };
    let mut fonts = match FontSet::from_project(&project.manifest, &assets) {
        Ok(fonts) => fonts,
        Err(error) => return emit_err(json_output, &error),
    };
    let layout = match layout_screen(&resolved, &mut fonts) {
        Ok(layout) => layout,
        Err(error) => return emit_err(json_output, &error),
    };
    let mut messages = fonts.take_warnings();
    messages.extend(layout_warnings(&resolved, &layout));
    let warnings = font_fallback_warnings(Some(screen.screen.as_str()), messages);
    let node = args.node.as_deref();
    let explained = |error: ProtodactylError| match node {
        Some(id) if error.code == ErrorCode::NodeNotFound => {
            explain_absent(project, &screen, &resolved.device, id).unwrap_or(error)
        }
        _ => error,
    };
    let data = match inspect_json(&resolved, &layout, node) {
        Ok(data) => data,
        Err(error) => return emit_err(json_output, &explained(error)),
    };
    let tree = match inspect_tree(&resolved, &layout, node) {
        Ok(tree) => tree,
        Err(error) => return emit_err(json_output, &explained(error)),
    };
    let format = args.format.unwrap_or(if json_output {
        InspectFormat::Json
    } else {
        InspectFormat::Tree
    });
    let (data, text) = match format {
        InspectFormat::Sketch => match read_screens(project, &[screen.screen.to_string()]) {
            Ok(text) => (Value::String(text.clone()), text),
            Err(error) => return emit_err(json_output, &error),
        },
        InspectFormat::Tree => (Value::String(tree.clone()), tree),
        InspectFormat::Json => {
            let text = match serde_json::to_string_pretty(&data) {
                Ok(text) => text,
                Err(error) => return emit_err(json_output, &internal(error)),
            };
            (data, text)
        }
    };
    emit_ok(json_output, data, warnings, || text)
}

pub fn run(json_output: bool, project_root: Option<PathBuf>, args: InspectArgs) -> i32 {
    let (_, project) = match load(project_root) {
        Ok(project) => project,
        Err(error) => return emit_err(json_output, &error),
    };
    let screen = match ScreenRef::parse(&args.screen) {
        Ok(screen) => screen,
        Err(error) => return emit_err(json_output, &error),
    };
    inspect_loaded(json_output, &project, &args, screen)
}
