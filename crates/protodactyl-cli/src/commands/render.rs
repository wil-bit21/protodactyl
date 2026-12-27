use std::path::{Path, PathBuf};

use protodactyl_layout::layout_screen;
use protodactyl_model::resolve::{ResolvedPaint, ResolvedScreen};
use protodactyl_model::validate::{DiagCode, Diagnostic, Severity};
use protodactyl_model::{
    Action, DiskAssets, ErrorCode, FlowLink, Project, ProtodactylError, Result, ScreenRef,
    explain_absent, resolve_screen,
};
use protodactyl_render::{Image, RenderOptions, encode_png, render_image, render_svg};
use protodactyl_text::FontSet;
use serde_json::json;

use crate::cli::{RenderArgs, RenderFormat};
use crate::commands::common::{dedup_diagnostics, font_fallback_warnings, json_number, load};
use crate::output::{emit_err, emit_ok};

pub(crate) struct RenderOutput {
    pub(crate) label: String,
    pub(crate) destination: PathBuf,
    pub(crate) bytes: Vec<u8>,
    pub(crate) image: Option<Image>,
    width: u32,
    height: u32,
    pub(crate) warnings: Vec<protodactyl_model::validate::Diagnostic>,
    scale: f64,
}

fn format_name(format: RenderFormat) -> &'static str {
    match format {
        RenderFormat::Png => "png",
        RenderFormat::Svg => "svg",
    }
}

fn effective_format(args: &RenderArgs) -> Result<RenderFormat> {
    let from_extension = args.out.as_ref().and_then(|path| {
        let extension = path.extension()?.to_str()?.to_ascii_lowercase();
        match extension.as_str() {
            "png" => Some(RenderFormat::Png),
            "svg" => Some(RenderFormat::Svg),
            _ => None,
        }
    });
    let format = match (args.format, from_extension) {
        (Some(format), Some(inferred)) if format != inferred => {
            let path = args.out.as_deref().map(path_text).unwrap_or_default();
            return Err(ProtodactylError::new(
                ErrorCode::InvalidValue,
                format!(
                    "--out {path} does not match --format {}",
                    format_name(format)
                ),
            ));
        }
        (Some(format), _) => format,
        (None, Some(inferred)) => inferred,
        (None, None) => RenderFormat::Png,
    };
    if format == RenderFormat::Svg && (args.frame || !args.system_ui) {
        return Err(ProtodactylError::new(
            ErrorCode::InvalidValue,
            "--frame and --no-system-ui apply to png output only",
        ));
    }
    Ok(format)
}

fn file_name(screen: &ScreenRef, mode: Option<&str>, format: RenderFormat) -> String {
    let state = screen
        .state
        .as_ref()
        .map(|state| format!("@{state}"))
        .unwrap_or_default();
    let mode = mode.map(|mode| format!(".{mode}")).unwrap_or_default();
    format!("{}{state}{mode}.{}", screen.screen, format_name(format))
}

fn output_paths(
    root: &Path,
    args: &RenderArgs,
    screen: &ScreenRef,
    format: RenderFormat,
) -> (String, PathBuf) {
    let name = file_name(screen, args.mode.as_deref(), format);
    if args.all {
        let directory = args
            .out_dir
            .clone()
            .unwrap_or_else(|| PathBuf::from("design/.protodactyl/renders"));
        let path = directory.join(name);
        let destination = if args.out_dir.is_some() {
            path.clone()
        } else {
            root.join(&path)
        };
        return (path_text(&path), destination);
    }
    if let Some(path) = &args.out {
        return (path_text(path), path.clone());
    }
    let path = PathBuf::from("design/.protodactyl/renders").join(name);
    (path_text(&path), root.join(path))
}

fn path_text(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn render_failure(screen: &ScreenRef, mut error: ProtodactylError) -> ProtodactylError {
    if error.code == ErrorCode::Internal {
        return error;
    }
    error.message = format!("screen {screen}: {}", error.message);
    if error.hint.is_none() {
        error.hint = Some(
            "run protodactyl validate to list every problem in the project with its file".into(),
        );
    }
    error
}

pub(crate) fn render_one(
    root: &Path,
    project: &Project,
    args: &RenderArgs,
    format: RenderFormat,
    screen: &ScreenRef,
) -> Result<RenderOutput> {
    let resolved = resolve_screen(
        project,
        screen,
        args.mode.as_deref(),
        args.device.as_deref(),
    )?;
    let scale = args.scale.unwrap_or(resolved.device.density);
    let options = RenderOptions {
        scale,
        frame: args.frame,
        system_ui: args.system_ui,
        highlight: args.highlight.clone(),
        background: None,
        under: match format {
            RenderFormat::Png => opener_image(root, project, args, screen, &resolved),
            RenderFormat::Svg => None,
        },
        insets: None,
    };
    let assets = DiskAssets::new(project.design_dir());
    let mut fonts = FontSet::from_project(&project.manifest, &assets)?;
    let layout = layout_screen(&resolved, &mut fonts)?;
    if let Some(id) = args.highlight.as_deref()
        && layout.find(id).is_none()
        && let Some(explained) = explain_absent(project, screen, &resolved.device, id)
    {
        return Err(render_failure(screen, explained));
    }
    let (bytes, image, width, height) = match format {
        RenderFormat::Png => {
            let image = render_image(&resolved, &layout, &mut fonts, &assets, &options)
                .map_err(|error| render_failure(screen, error))?;
            let bytes = encode_png(&image);
            if bytes.is_empty() {
                return Err(ProtodactylError::new(
                    ErrorCode::Internal,
                    "cannot encode rendered image as PNG",
                ));
            }
            let (width, height) = (image.width, image.height);
            (bytes, Some(image), width, height)
        }
        RenderFormat::Svg => {
            let svg = render_svg(&resolved, &layout, &mut fonts, &assets, &options)
                .map_err(|error| render_failure(screen, error))?;
            let width = (layout.width * scale).round() as u32;
            let height = (layout.height * scale).round() as u32;
            (svg.into_bytes(), None, width, height)
        }
    };
    let mut warnings = fonts.take_warnings();
    warnings.extend(protodactyl_layout::layout_warnings(&resolved, &layout));
    let mut warnings = font_fallback_warnings(Some(screen.screen.as_str()), warnings);
    warnings.extend(protodactyl_render::photo::photo_warnings(&resolved));
    if !args.system_ui && !args.frame {
        warnings.push(Diagnostic {
            severity: Severity::Warning,
            details: None,
            code: DiagCode::NoSystemUiIgnored,
            file: "cli".to_string(),
            at: None,
            message: "--no-system-ui has no effect without --frame; plain render draws only the screen content".to_string(),
            hint: Some("add --frame to draw the device frame, or drop --no-system-ui".to_string()),
        });
    }
    let (label, destination) = output_paths(root, args, screen, format);
    Ok(RenderOutput {
        label,
        destination,
        bytes,
        image,
        width,
        height,
        warnings,
        scale,
    })
}

fn opener_image(
    root: &Path,
    project: &Project,
    args: &RenderArgs,
    screen: &ScreenRef,
    resolved: &ResolvedScreen,
) -> Option<Image> {
    let ResolvedPaint::Color(fill) = resolved.root.fill.as_ref()? else {
        return None;
    };
    if fill.a == u8::MAX {
        return None;
    }
    let opens = |link: &&FlowLink, target: &ScreenRef| {
        link.action == Action::Overlay
            && link.to.as_deref().and_then(|to| to.split('@').next())
                == Some(target.screen.as_str())
    };
    let links = &project.flows.links;
    let opener = links
        .iter()
        .find(|link| opens(link, screen) && link.from.screen != screen.screen)?;
    let below = ScreenRef {
        screen: opener.from.screen.clone(),
        state: None,
    };
    if links.iter().any(|link| opens(&link, &below)) {
        return None;
    }
    let mut plain = args.clone();
    plain.highlight = None;
    plain.frame = false;
    render_one(root, project, &plain, RenderFormat::Png, &below)
        .ok()?
        .image
}

pub(crate) fn write_outputs(outputs: &[RenderOutput]) -> Result<()> {
    for output in outputs {
        if let Some(parent) = output.destination.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|error| {
                ProtodactylError::new(
                    ErrorCode::Io,
                    format!("cannot create {}: {error}", parent.display()),
                )
            })?;
        }
        std::fs::write(&output.destination, &output.bytes).map_err(|error| {
            ProtodactylError::new(
                ErrorCode::Io,
                format!("cannot write {}: {error}", output.destination.display()),
            )
        })?;
    }
    Ok(())
}

fn warnings(outputs: &[RenderOutput]) -> Vec<protodactyl_model::validate::Diagnostic> {
    dedup_diagnostics(
        outputs
            .iter()
            .flat_map(|output| output.warnings.iter().cloned())
            .collect(),
    )
}

fn render_one_command(
    json_output: bool,
    root: &Path,
    project: &Project,
    args: &RenderArgs,
    format: RenderFormat,
    raw_screen: &str,
) -> i32 {
    let screen = match ScreenRef::parse(raw_screen) {
        Ok(screen) => screen,
        Err(error) => return emit_err(json_output, &error),
    };
    let output = match render_one(root, project, args, format, &screen) {
        Ok(output) => output,
        Err(error) => return emit_err(json_output, &error),
    };
    let data = json!({
        "files": [output.label],
        "width": output.width,
        "height": output.height,
        "scale": json_number(output.scale),
    });
    let text = format!(
        "rendered {} ({}×{})",
        output.label, output.width, output.height
    );
    if let Err(error) = write_outputs(std::slice::from_ref(&output)) {
        return emit_err(json_output, &error);
    }
    emit_ok(
        json_output,
        data,
        warnings(std::slice::from_ref(&output)),
        || text,
    )
}

pub(crate) fn all_screen_refs(project: &Project) -> Result<Vec<ScreenRef>> {
    let mut screens = Vec::new();
    for (id, screen) in &project.screens {
        screens.push(ScreenRef::parse(id)?);
        for state in screen.states.keys() {
            screens.push(ScreenRef::parse(&format!("{id}@{state}"))?);
        }
    }
    Ok(screens)
}

fn render_all_command(
    json_output: bool,
    root: &Path,
    project: &Project,
    args: &RenderArgs,
    format: RenderFormat,
) -> i32 {
    let screens = match all_screen_refs(project) {
        Ok(screens) => screens,
        Err(error) => return emit_err(json_output, &error),
    };
    let mut outputs = Vec::with_capacity(screens.len());
    for screen in &screens {
        match render_one(root, project, args, format, screen) {
            Ok(output) => outputs.push(output),
            Err(error) => return emit_err(json_output, &error),
        }
    }
    outputs.sort_by(|left, right| left.label.cmp(&right.label));
    if let Err(error) = write_outputs(&outputs) {
        return emit_err(json_output, &error);
    }
    let files: Vec<String> = outputs.iter().map(|output| output.label.clone()).collect();
    let text = outputs
        .iter()
        .map(|output| {
            format!(
                "rendered {} ({}×{})",
                output.label, output.width, output.height
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    emit_ok(
        json_output,
        json!({"files": files}),
        warnings(&outputs),
        || text,
    )
}

pub fn run(json_output: bool, project_root: Option<PathBuf>, args: RenderArgs) -> i32 {
    let (root, project) = match load(project_root) {
        Ok(project) => project,
        Err(error) => return emit_err(json_output, &error),
    };
    let format = match effective_format(&args) {
        Ok(format) => format,
        Err(error) => return emit_err(json_output, &error),
    };
    if args.all {
        render_all_command(json_output, &root, &project, &args, format)
    } else if let Some(screen) = args.screen.as_deref() {
        render_one_command(json_output, &root, &project, &args, format, screen)
    } else {
        let error = ProtodactylError::new(ErrorCode::Usage, "render requires a screen or --all");
        emit_err(json_output, &error)
    }
}
