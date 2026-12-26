use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use protodactyl_compare::compact_timestamp;
use protodactyl_import::{
    AnalyseCtx, FitEnv, ImportOpts, ImportPlan, InferredTokens, TokenMode, TokenUse, analyse_with,
    apply_inferred, default_token_mode, font_note, import_screen, infer_tokens, match_tokens,
    render_import_report, token_ops,
};
use protodactyl_model::validate::{DiagCode, Diagnostic, Severity};
use protodactyl_model::{
    Capture, CaptureSource, DeviceProfile, ErrorCode, Project, ProtodactylError, Result, ScreenRef,
    SystemUi, Tokens,
};
use protodactyl_ops::Op;
use protodactyl_ops::refs::references_to_screen;
use serde_json::{Value, json};

use crate::cli::{ImportArgs, ImportCommand, ImportTokens};
use crate::commands::capture::{
    capture_screen, has_scheme, launch_browser, missing_url, page_url, with_state,
};
use crate::commands::common::{Reply, finish, load, usage};
use crate::commands::compose::{ComposeSession, has_test};
use crate::commands::flutter::{FlutterSession, test_file};
use crate::commands::import_all;
use crate::commands::rn::{RnOptions, RnSession, rn_route};
use crate::commands::shared::{
    capture_dir, created_stamp, device_by_id, load_image, relative_label,
};
use crate::run::{WriteOpts, run_ops};

const ASSET_ROOT: &str = "assets/images/imported";

pub fn run(json: bool, project: Option<PathBuf>, command: ImportCommand) -> i32 {
    finish(json, execute(project, command, !json))
}

enum Page {
    Web {
        url: Option<String>,
    },
    Rn {
        route: Option<String>,
        url: Option<String>,
    },
    Flutter {
        human: bool,
    },
    Compose {
        human: bool,
        module: Option<String>,
    },
}

#[derive(Debug, PartialEq)]
enum Recorded {
    Web(String),
    Rn(String),
}

struct Source {
    capture: Capture,
    dir: PathBuf,
    recorded: Option<Recorded>,
}

fn execute(project: Option<PathBuf>, command: ImportCommand, human: bool) -> Result<Reply> {
    let (screen_arg, args, page) = match command {
        ImportCommand::Web { screen, args, url } => (screen, args, Page::Web { url }),
        ImportCommand::Rn {
            screen,
            all,
            args,
            route,
            url,
            capture_root,
        } => {
            if capture_root.is_some() && !all {
                return Err(usage(
                    "--capture-root needs --all",
                    "pass --all, or leave --capture-root out",
                ));
            }
            if all {
                return import_all::execute(project, args, url, capture_root);
            }
            let screen = screen.ok_or_else(|| {
                usage(
                    "import rn needs a screen id or --all",
                    "pass a screen id, or --all to import every route",
                )
            })?;
            (screen, args, Page::Rn { route, url })
        }
        ImportCommand::Flutter { screen, args } => (screen, args, Page::Flutter { human }),
        ImportCommand::Compose {
            screen,
            args,
            module,
        } => (screen, args, Page::Compose { human, module }),
    };
    let (root, project) = load(project)?;
    let sref = ScreenRef::parse(&screen_arg)?;
    if sref.state.is_some() {
        return Err(usage(
            "import takes a screen id, not a screen@state reference",
            "pass --state to import an app state as the screen",
        ));
    }
    let screen = sref.screen.as_str().to_string();
    let exists = project.screens.contains_key(&screen);
    check_replace(&project, &screen, exists, &args)?;
    let device = device_by_id(&project, args.device.as_deref())?;
    let created = created_stamp()?;
    let source = obtain(&root, &project, &sref, &device, &args, &page)?;
    let mut capture = source.capture;
    let mut notes = Vec::new();
    let image = load_image(&source.dir, &capture, &mut notes)?.ok_or_else(|| {
        usage(
            "import needs a pixel capture; the capture has no image",
            HINT,
        )
    })?;
    if let (Some(_), Some(state)) = (&args.capture, args.state.as_deref())
        && capture.state != state
    {
        return Err(usage(
            format!(
                "--state {state} does not match the capture's state {}",
                capture.state
            ),
            "pass the state the capture was taken in, or capture again with --state",
        ));
    }
    capture.state = "default".to_string();
    capture.screen = screen.clone();

    let tolerances = project.manifest.tolerances.clone();
    let ctx = AnalyseCtx {
        tolerances: tolerances.clone(),
        known_families: known_families(&project),
        device: device.id.clone(),
        density: capture.viewport.density,
    };
    let fit_assets = protodactyl_model::DiskAssets::new(project.design_dir());
    let fit_env = FitEnv {
        fonts: &project.manifest.fonts,
        assets: Some(&fit_assets),
        device: Some(device.clone()),
    };
    let mut analysis = analyse_with(&capture, Some(&image), &ctx, &fit_env);
    let mode = resolve_mode(&args, &project);
    if args.mode.is_some() {
        token_mode_name(&project.tokens, args.mode.as_deref())?;
    }
    let mut token_ops_list: Vec<Op> = Vec::new();
    let mut token_use = TokenUse::default();
    let mut inferred: Option<InferredTokens> = None;
    match mode {
        TokenMode::Match => {
            let name = token_mode_name(&project.tokens, args.mode.as_deref())?;
            token_use = match_tokens(&mut analysis, &project.tokens, &name, &tolerances);
        }
        TokenMode::Infer => {
            let found = infer_tokens(&[&analysis], &project.tokens, &tolerances);
            apply_inferred(&mut analysis, &found);
            token_ops_list = token_ops(&found, &project.tokens)?;
            inferred = Some(found);
        }
        TokenMode::None => {}
    }

    let opts = ImportOpts {
        device: device.id.clone(),
        created: created.clone(),
        source: enum_name(&capture.source),
        adapter: capture
            .adapter
            .as_ref()
            .map(|a| format!("{} {}", a.name, a.version)),
        id_tag_prefix: project.manifest.id_tag_prefix.clone(),
        token_use,
        inferred,
    };
    let mut view = project.clone();
    if exists {
        view.screens.remove(&screen);
    }
    let plan = import_screen(&view, &analysis, Some(&image), &screen, &opts)?;

    let mut warnings = Vec::new();
    let mut ops: Vec<Op> = Vec::new();
    if exists {
        ops.push(Op::ScreenRm {
            id: screen.clone(),
            cascade: args.cascade,
        });
    }
    ops.extend(token_ops_list);
    ops.extend(plan.ops.iter().cloned());
    ops.extend(mode_op(&screen, args.mode.as_deref()));
    if let Some(recorded) = &source.recorded {
        let (op, warning) = manifest_op(&project, &root, &screen, recorded);
        ops.extend(op);
        warnings.extend(warning);
    }

    let write = WriteOpts {
        dry_run: args.write.dry_run,
        expect_rev: args.write.expectation(),
        replace_assets_prefixes: if args.replace {
            vec![format!("{ASSET_ROOT}/{screen}/")]
        } else {
            Vec::new()
        },
        restore: false,
        record: crate::commands::common::cli_record(format!("import {screen}")),
    };
    let outcome = run_ops(&root, ops, &write, &plan.assets)
        .map_err(|error| replace_hint(error, &[screen.as_str()]))?;

    let design = project.design_dir();
    let folder = report_dir(&design, &created, &screen)?;
    let (json_bytes, markdown) = render_import_report(&plan.report);
    let mut report_failure = None;
    if outcome.commit.is_some()
        && let Err(error) = write_report(&folder, &json_bytes, &markdown)
    {
        report_failure = Some(error);
    }

    warnings.extend(outcome.warnings);
    if let Some(error) = &report_failure {
        warnings.push(Diagnostic {
            severity: Severity::Warning,
            details: None,
            code: DiagCode::ImportReportFailed,
            file: relative_label(&root, &folder),
            at: None,
            message: format!(
                "the import was written but its report was not: {}",
                error.message
            ),
            hint: Some("check that design/.protodactyl/imports is a writable folder".to_string()),
        });
    }
    warnings.extend(warnings_without_fonts(&plan, &screen, mode));
    if let Some(note) = font_warning(&plan, &screen) {
        warnings.insert(0, note);
    }
    let low: Vec<String> = plan
        .report
        .containers
        .iter()
        .filter(|c| c.confidence == "low")
        .map(|c| c.node.clone())
        .collect();
    let report_label = relative_label(&root, &folder);
    let tokens_data = json!({
        "matched": plan.report.tokens.matched,
        "unmatched": plan.report.tokens.unmatched.len(),
        "inferred": plan.report.tokens.inferred.len(),
        "collisions": plan.report.tokens.collisions.len(),
    });
    let nodes = root_node_count(&plan);
    let dry = outcome.diff.is_some();
    let kept_report = (!dry && report_failure.is_none()).then(|| report_label.clone());
    let mut data = json!({
        "screen": screen,
        "nodes": nodes,
        "generatedIds": plan.report.generated_ids.len(),
        "tokens": tokens_data,
        "assets": plan.assets.keys().collect::<Vec<_>>(),
        "report": kept_report,
        "lowConfidence": low,
    });
    let mut text = summary_lines(&screen, nodes, &plan, &low, kept_report.as_deref());
    if let Some(diff) = &outcome.diff {
        data["diff"] = json!(diff);
        data["dryRun"] = json!(true);
        text = format!("dry run: nothing written\n{}\n{text}", diff.trim_end());
    }
    Ok(Reply {
        warnings,
        ..Reply::new(data, text)
    })
}

pub(crate) const HINT: &str =
    "capture again with protodactyl capture, or pass a pixel capture folder";

pub(crate) fn resolve_mode(args: &ImportArgs, project: &Project) -> TokenMode {
    match args.tokens {
        Some(ImportTokens::Infer) => TokenMode::Infer,
        Some(ImportTokens::Match) => TokenMode::Match,
        Some(ImportTokens::None) => TokenMode::None,
        None => default_token_mode(&project.tokens),
    }
}

pub(crate) fn check_replace(
    project: &Project,
    screen: &str,
    exists: bool,
    args: &ImportArgs,
) -> Result<()> {
    if !exists {
        return Ok(());
    }
    if !args.replace {
        return Err(ProtodactylError::new(
            ErrorCode::DuplicateId,
            format!("screen {screen:?} already exists"),
        )
        .with_hint("pass --replace or choose another screen id"));
    }
    if args.cascade {
        return Ok(());
    }
    let mut references = references_to_screen(project, screen);
    if let Some(existing) = project.screens.get(screen) {
        references.extend(existing.states.keys().map(|s| format!("states.{s}")));
        references.extend((0..existing.annotations.len()).map(|i| format!("annotations[{i}]")));
    }
    if references.is_empty() {
        return Ok(());
    }
    Err(ProtodactylError::new(
        ErrorCode::Referenced,
        format!("screen {screen:?} is still referenced"),
    )
    .with_hint("remove the links first, or pass --cascade with --replace")
    .with_details(json!({"references": references})))
}

fn obtain(
    root: &Path,
    project: &Project,
    sref: &ScreenRef,
    device: &DeviceProfile,
    args: &ImportArgs,
    page: &Page,
) -> Result<Source> {
    let (dir, recorded) = match &args.capture {
        Some(dir) => (dir.clone(), None),
        None => capture_page(root, project, sref, device, args, page)?,
    };
    let capture = Capture::load(&dir.join("capture.json"))?;
    check_capture(&capture, device)?;
    Ok(Source {
        capture,
        dir,
        recorded,
    })
}

fn state_ref(sref: &ScreenRef, state: Option<&str>) -> Result<ScreenRef> {
    match state {
        Some(state) => ScreenRef::parse(&format!("{}@{state}", sref.screen.as_str())),
        None => Ok(sref.clone()),
    }
}

fn capture_page(
    root: &Path,
    project: &Project,
    sref: &ScreenRef,
    device: &DeviceProfile,
    args: &ImportArgs,
    page: &Page,
) -> Result<(PathBuf, Option<Recorded>)> {
    let screen = sref.screen.as_str();
    let state = args.state.as_deref();
    let capture_ref = state_ref(sref, state)?;
    match page {
        Page::Web { url } => {
            let raw = url
                .clone()
                .or_else(|| project.manifest.capture.web.get(screen).cloned())
                .ok_or_else(|| missing_url(sref))?;
            let recorded = match state {
                Some(state) => with_state(&raw, state),
                None => raw,
            };
            let target = page_url(root, &recorded)?;
            let browser = launch_browser()?;
            let dir = capture_dir(project, &capture_ref, "web");
            capture_screen(&browser, &capture_ref, device, &target, &dir)?;
            Ok((dir, Some(Recorded::Web(recorded))))
        }
        Page::Rn { route, url } => {
            let base = route
                .clone()
                .or_else(|| project.manifest.capture.rn.routes.get(screen).cloned())
                .unwrap_or_else(|| format!("/{screen}"));
            let options = RnOptions {
                route: Some(base),
                harness: false,
                structural: false,
                url: url.clone(),
            };
            let recorded = rn_route(project, &capture_ref, &options);
            let dir = capture_dir(project, &capture_ref, options.kind());
            let mut session = RnSession::new(root, project, options);
            session.capture(&capture_ref, device, &dir)?;
            Ok((dir, Some(Recorded::Rn(recorded))))
        }
        Page::Flutter { human } => {
            let file = test_file(screen);
            if !root.join(&file).is_file() {
                return Err(usage(
                    format!("import flutter needs the scaffolded test file {file}"),
                    &format!(
                        "run protodactyl scaffold flutter {screen} and fill in the widget first"
                    ),
                ));
            }
            let dir = capture_dir(project, &capture_ref, FlutterSession::KIND);
            FlutterSession::new(root, *human).capture(&capture_ref, device, &dir)?;
            Ok((dir, None))
        }
        Page::Compose { human, module } => {
            if !has_test(root, screen, module.as_deref())? {
                return Err(usage(
                    format!("import compose needs the scaffolded test class for {screen}"),
                    &format!(
                        "run protodactyl scaffold compose {screen} and fill in the screen first"
                    ),
                ));
            }
            let dir = capture_dir(project, &capture_ref, ComposeSession::KIND);
            ComposeSession::new(root, project, *human, module.as_deref())
                .without_fonts()
                .capture(&capture_ref, device, &dir)?;
            Ok((dir, None))
        }
    }
}

pub(crate) fn check_capture(capture: &Capture, device: &DeviceProfile) -> Result<()> {
    if capture.source == CaptureSource::RnStructural {
        return Err(usage(
            "import needs a pixel capture; structural captures have no bounds",
            "capture with protodactyl capture web or rn, without --structural",
        ));
    }
    if capture.image.is_none() {
        return Err(usage(
            "import needs a pixel capture; the capture has no image",
            HINT,
        ));
    }
    if capture.system_ui != SystemUi::Excluded {
        return Err(usage(
            "import needs a capture without system UI",
            "capture with systemUi excluded",
        ));
    }
    let viewport = &capture.viewport;
    if (viewport.width - device.width).abs() > 0.5 || (viewport.height - device.height).abs() > 0.5
    {
        return Err(usage(
            format!(
                "capture viewport {}x{} does not match device {} ({}x{})",
                viewport.width, viewport.height, device.id, device.width, device.height
            ),
            "pass --device with the device the capture was taken on",
        ));
    }
    Ok(())
}

pub(crate) fn known_families(project: &Project) -> Vec<String> {
    let mut families = vec!["Inter".to_string()];
    for font in &project.manifest.fonts {
        if !families.contains(&font.family) {
            families.push(font.family.clone());
        }
    }
    families
}

pub(crate) fn token_mode_name(tokens: &Tokens, requested: Option<&str>) -> Result<String> {
    if let Some(name) = requested {
        if tokens.modes.iter().any(|m| m == name) {
            return Ok(name.to_string());
        }
        return Err(ProtodactylError::new(
            ErrorCode::InvalidValue,
            format!("unknown token mode {name:?}"),
        )
        .with_hint(format!("use one of: {}", tokens.modes.join(", "))));
    }
    Ok(tokens
        .modes
        .first()
        .cloned()
        .unwrap_or_else(|| "light".to_string()))
}

pub(crate) fn mode_op(screen: &str, mode: Option<&str>) -> Option<Op> {
    let mode = mode?;
    let mut set = BTreeMap::new();
    set.insert("mode".to_string(), Value::String(mode.to_string()));
    Some(Op::ScreenSet {
        screen: screen.to_string(),
        set,
    })
}

pub(crate) fn replace_hint(error: ProtodactylError, screens: &[&str]) -> ProtodactylError {
    let under_screen = error
        .details
        .as_ref()
        .and_then(|d| d.get("path"))
        .and_then(Value::as_str)
        .is_some_and(|path| {
            screens
                .iter()
                .any(|screen| path.starts_with(&format!("{ASSET_ROOT}/{screen}/")))
        });
    if error.code == ErrorCode::InvalidValue
        && error
            .message
            .contains("already exists with different content")
        && under_screen
    {
        return error.with_hint("pass --replace to replace this screen's imported images");
    }
    error
}

pub(crate) fn enum_name<T: serde::Serialize>(value: &T) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

pub(crate) fn root_node_count(plan: &ImportPlan) -> usize {
    plan.ops
        .iter()
        .find_map(|op| match op {
            Op::ScreenAdd {
                root: Some(root), ..
            } => Some(root.walk().count()),
            _ => None,
        })
        .unwrap_or(0)
}

fn summary_lines(
    screen: &str,
    nodes: usize,
    plan: &ImportPlan,
    low: &[String],
    report: Option<&str>,
) -> String {
    let tokens = &plan.report.tokens;
    let mut lines = vec![
        format!(
            "imported {screen}: {nodes} nodes, {} generated ids",
            plan.report.generated_ids.len()
        ),
        format!(
            "tokens: {} matched, {} unmatched, {} inferred",
            tokens.matched,
            tokens.unmatched.len(),
            tokens.inferred.len()
        ),
    ];
    for collision in &tokens.collisions {
        lines.push(format!(
            "token {} exists; inferred token saved as {}",
            collision.wanted, collision.assigned
        ));
    }
    if !plan.assets.is_empty() {
        lines.push(format!(
            "assets: {}",
            plan.assets.keys().cloned().collect::<Vec<_>>().join(", ")
        ));
    }
    if !low.is_empty() {
        lines.push(format!("low confidence: {}", low.join(", ")));
    }
    if let Some(report) = report {
        lines.push(format!("report: {report}"));
    }
    lines.join("\n")
}

fn font_warning(plan: &ImportPlan, screen: &str) -> Option<Diagnostic> {
    Some(Diagnostic {
        severity: Severity::Warning,
        details: None,
        code: DiagCode::ImportLowConfidence,
        file: format!("screens/{screen}.json"),
        at: None,
        message: font_note(&plan.report.missing_fonts)?,
        hint: None,
    })
}

pub(crate) fn import_warnings(plan: &ImportPlan, screen: &str, mode: TokenMode) -> Vec<Diagnostic> {
    font_warning(plan, screen)
        .into_iter()
        .chain(warnings_without_fonts(plan, screen, mode))
        .collect()
}

fn warnings_without_fonts(plan: &ImportPlan, screen: &str, mode: TokenMode) -> Vec<Diagnostic> {
    let file = format!("screens/{screen}.json");
    let mut out = Vec::new();
    for container in plan
        .report
        .containers
        .iter()
        .filter(|c| c.confidence == "low")
    {
        out.push(Diagnostic {
            severity: Severity::Warning,
            details: None,
            code: DiagCode::ImportLowConfidence,
            file: file.clone(),
            at: Some(container.node.clone()),
            message: format!(
                "{}: layout inferred with low confidence{}",
                container.node,
                container
                    .note
                    .as_ref()
                    .map(|n| format!(" ({n})"))
                    .unwrap_or_default()
            ),
            hint: Some("check the container against the app and adjust its layout".to_string()),
        });
    }
    if mode == TokenMode::Match {
        for unmatched in &plan.report.tokens.unmatched {
            out.push(Diagnostic {
                severity: Severity::Warning,
                details: None,
                code: DiagCode::ImportUnmatchedValue,
                file: file.clone(),
                at: Some(unmatched.node.clone()),
                message: format!(
                    "{} {}: {} matches no token",
                    unmatched.node, unmatched.field, unmatched.value
                ),
                hint: Some("add a token for it, or import with --tokens infer".to_string()),
            });
        }
    }
    out
}

pub(crate) fn report_dir(design: &Path, created: &str, screen: &str) -> Result<PathBuf> {
    Ok(design
        .join(".protodactyl")
        .join("imports")
        .join(format!("{}-{screen}", compact_timestamp(created)?)))
}

pub(crate) fn write_report(folder: &Path, json: &[u8], markdown: &str) -> Result<()> {
    let io = |path: &Path, e: std::io::Error| {
        ProtodactylError::new(ErrorCode::Io, format!("{}: {e}", path.display()))
    };
    std::fs::create_dir_all(folder).map_err(|e| io(folder, e))?;
    let json_path = folder.join("report.json");
    std::fs::write(&json_path, json).map_err(|e| io(&json_path, e))?;
    let md_path = folder.join("report.md");
    std::fs::write(&md_path, markdown).map_err(|e| io(&md_path, e))
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Some(byte) = std::str::from_utf8(&bytes[i + 1..i + 3])
                .ok()
                .and_then(|hex| u8::from_str_radix(hex, 16).ok())
        {
            out.push(byte);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn split_suffix(text: &str) -> (&str, &str) {
    match text.find(['?', '#']) {
        Some(at) => text.split_at(at),
        None => (text, ""),
    }
}

fn relativize(root: &Path, path_text: &str) -> Option<PathBuf> {
    let path = Path::new(path_text);
    let canonical = path.canonicalize().ok()?;
    let base = root.canonicalize().ok()?;
    canonical.strip_prefix(&base).ok().map(Path::to_path_buf)
}

pub(crate) fn web_record(root: &Path, raw: &str) -> (String, bool) {
    let (head, suffix) = if !has_scheme(raw) && Path::new(raw).is_absolute() {
        (raw, "")
    } else {
        split_suffix(raw)
    };
    let local = if let Some(rest) = head.strip_prefix("file://") {
        let decoded = percent_decode(rest);
        let trimmed = match decoded.strip_prefix('/') {
            Some(inner) if inner.as_bytes().get(1) == Some(&b':') => inner.to_string(),
            _ => decoded,
        };
        Some(trimmed)
    } else if has_scheme(head) && !Path::new(head).is_absolute() {
        None
    } else if Path::new(head).is_absolute() {
        Some(head.to_string())
    } else {
        return (raw.to_string(), false);
    };
    match local.and_then(|path| relativize(root, &path)) {
        Some(relative) => (
            format!("{}{suffix}", relative.to_string_lossy().replace('\\', "/")),
            false,
        ),
        None => (raw.to_string(), true),
    }
}

fn manifest_op(
    project: &Project,
    root: &Path,
    screen: &str,
    recorded: &Recorded,
) -> (Option<Op>, Option<Diagnostic>) {
    let (key, mut map, value, warning) = match recorded {
        Recorded::Web(raw) => {
            let (value, machine) = web_record(root, raw);
            let warning = machine.then(|| Diagnostic {
                severity: Severity::Warning,
                details: None,
                code: DiagCode::ImportPageUrl,
                file: "protodactyl.json".to_string(),
                at: Some(format!("capture.web.{screen}")),
                message: format!(
                    "page {value:?} is recorded as given because it is not inside the project"
                ),
                hint: Some(
                    "use a path relative to the project so compare works on other machines"
                        .to_string(),
                ),
            });
            (
                "capture.web",
                project.manifest.capture.web.clone(),
                value,
                warning,
            )
        }
        Recorded::Rn(route) => (
            "capture.rn.routes",
            project.manifest.capture.rn.routes.clone(),
            route.clone(),
            None,
        ),
    };
    if map.get(screen) == Some(&value) {
        return (None, warning);
    }
    map.insert(screen.to_string(), value);
    let mut set = BTreeMap::new();
    set.insert(
        key.to_string(),
        serde_json::to_value(&map).unwrap_or(Value::Null),
    );
    (Some(Op::ManifestSet { set }), warning)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project_in(dir: &Path) -> Project {
        std::fs::create_dir_all(dir.join("design")).unwrap();
        std::fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/import/design/protodactyl.json"),
            dir.join("design/protodactyl.json"),
        )
        .unwrap();
        Project::load(dir).unwrap()
    }

    #[test]
    fn page_inside_the_project_is_recorded_relative() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("pages")).unwrap();
        std::fs::write(dir.path().join("pages/my page.html"), "x").unwrap();
        let canonical = dir.path().canonicalize().unwrap();
        let url = crate::commands::capture::file_url(
            &canonical.join("pages/my page.html").to_string_lossy(),
        );
        for (raw, expected) in [
            (url.clone(), "pages/my page.html"),
            (format!("{url}?a=1#top"), "pages/my page.html?a=1#top"),
            ("pages/my page.html".to_string(), "pages/my page.html"),
            (
                canonical
                    .join("pages/my page.html")
                    .to_string_lossy()
                    .into_owned(),
                "pages/my page.html",
            ),
        ] {
            assert_eq!(
                web_record(dir.path(), &raw),
                (expected.to_string(), false),
                "{raw}"
            );
        }
    }

    #[test]
    fn a_state_query_survives_recording() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("pages")).unwrap();
        std::fs::write(dir.path().join("pages/a.html"), "x").unwrap();
        let raw = with_state("pages/a.html", "error");
        assert_eq!(
            web_record(dir.path(), &raw),
            ("pages/a.html?protodactyl-state=error".to_string(), false)
        );
    }

    #[test]
    fn page_outside_the_project_is_kept_with_a_warning_flag() {
        let dir = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        std::fs::write(other.path().join("a.html"), "x").unwrap();
        let outside = crate::commands::capture::file_url(
            &other
                .path()
                .canonicalize()
                .unwrap()
                .join("a.html")
                .to_string_lossy(),
        );
        for raw in [
            outside,
            "http://localhost:3000/login".to_string(),
            "file:///no/such/a.html".to_string(),
        ] {
            assert_eq!(web_record(dir.path(), &raw), (raw.clone(), true), "{raw}");
        }
    }

    #[test]
    fn manifest_op_keeps_existing_entries_and_applies() {
        let dir = tempfile::tempdir().unwrap();
        let mut project = project_in(dir.path());
        project
            .manifest
            .capture
            .web
            .insert("old".into(), "pages/old.html".into());
        project
            .manifest
            .capture
            .rn
            .routes
            .insert("old".into(), "/old".into());
        project.manifest.capture.rn.params.insert(
            "old".into(),
            BTreeMap::from([("id".to_string(), "1".to_string())]),
        );
        let mut files_project = project.clone();
        let (op, warning) = manifest_op(
            &project,
            dir.path(),
            "new",
            &Recorded::Web("pages/new.html?protodactyl-state=error".into()),
        );
        assert!(warning.is_none());
        protodactyl_ops::apply::apply_ops(&mut files_project, &[op.unwrap()]).unwrap();
        let web = &files_project.manifest.capture.web;
        assert_eq!(web.get("old").unwrap(), "pages/old.html");
        assert_eq!(
            web.get("new").unwrap(),
            "pages/new.html?protodactyl-state=error"
        );
        let (op, _) = manifest_op(&project, dir.path(), "new", &Recorded::Rn("/new".into()));
        let mut rn_project = project.clone();
        protodactyl_ops::apply::apply_ops(&mut rn_project, &[op.unwrap()]).unwrap();
        let rn = &rn_project.manifest.capture.rn;
        assert_eq!(rn.routes.get("old").unwrap(), "/old");
        assert_eq!(rn.routes.get("new").unwrap(), "/new");
        assert_eq!(rn.params.get("old").unwrap().get("id").unwrap(), "1");
        assert!(!rn_project.manifest.capture.web.contains_key("new"));
    }

    #[test]
    fn unchanged_entry_makes_no_op_and_remote_url_warns() {
        let dir = tempfile::tempdir().unwrap();
        let mut project = project_in(dir.path());
        project
            .manifest
            .capture
            .rn
            .routes
            .insert("home".into(), "/home".into());
        let (op, _) = manifest_op(&project, dir.path(), "home", &Recorded::Rn("/home".into()));
        assert!(op.is_none());
        let (op, warning) = manifest_op(
            &project,
            dir.path(),
            "home",
            &Recorded::Web("http://localhost:3000/".into()),
        );
        assert!(op.is_some());
        let warning = warning.unwrap();
        assert_eq!(warning.code, DiagCode::ImportPageUrl);
        assert_eq!(warning.severity, Severity::Warning);
    }

    #[test]
    fn token_mode_defaults_to_the_first_mode_then_light() {
        let mut tokens = Tokens::default();
        assert_eq!(token_mode_name(&tokens, None).unwrap(), "light");
        tokens.modes = vec!["day".into(), "night".into()];
        assert_eq!(token_mode_name(&tokens, None).unwrap(), "day");
        tokens.modes = vec!["dark".into(), "light".into()];
        assert_eq!(token_mode_name(&tokens, None).unwrap(), "dark");
        assert_eq!(token_mode_name(&tokens, Some("dark")).unwrap(), "dark");
        assert_eq!(
            token_mode_name(&tokens, Some("sepia")).unwrap_err().code,
            ErrorCode::InvalidValue
        );
    }
}
