use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use protodactyl_capture::Browser;
use protodactyl_capture::adb::{resource_id_note, resource_id_partial_note};
use protodactyl_capture::rn::STRUCTURAL_NOTE;
use protodactyl_compare::{
    CompareInput, FindingKind, Report, ReportImages, ReportInputs, Severity, SummaryFailure,
    compare_full, comparison_images, write_report, write_summary_with,
};
use protodactyl_context::{ExportTarget, Tagging, build_context};
use protodactyl_model::validate::Diagnostic;
use protodactyl_model::{
    Capture, CaptureSource, DeviceProfile, DiskAssets, ErrorCode, Project, ProtodactylError,
    Result, ScreenRef, Target, rev,
};
use protodactyl_render::{RenderOptions, render_screen};
use serde_json::{Value, json};

use crate::cli::{CompareArgs, CompareFormat};
use crate::commands::capture::{
    DeviceSession, capture_screen, check_device_flags, clash, launch_browser, require_links,
    screen_device, web_url, with_unknown_device_hint,
};
use crate::commands::common::{Reply, dedup_diagnostics, finish, internal, load, usage};
use crate::commands::compare_photo::unresolved_photo_warnings;
use crate::commands::compose::ComposeSession;
use crate::commands::context::resolve_target;
use crate::commands::flutter::FlutterSession;
use crate::commands::render::all_screen_refs;
use crate::commands::rn::{RnOptions, RnSession};
use crate::commands::shared::{
    capture_dir, capture_failed, created_stamp, load_image, relative_label, state_name,
};

pub fn run(json: bool, project: Option<PathBuf>, args: CompareArgs) -> i32 {
    finish(json, execute(project, args, !json))
}

struct Settings<'a> {
    root: &'a Path,
    project: &'a Project,
    mode: Option<&'a str>,
    target: Target,
    strict: bool,
    created: &'a str,
    kind: &'a str,
    device: Option<&'a str>,
    pending: RefCell<Vec<String>>,
}

struct Done {
    report: Report,
    dir: PathBuf,
    warnings: Vec<Diagnostic>,
}

fn compare_target(project: &Project, flag: Option<&str>) -> Result<Target> {
    match resolve_target(project, flag)? {
        ExportTarget::Web => Ok(Target::Web),
        ExportTarget::Rn => Ok(Target::Rn),
        ExportTarget::Flutter => Ok(Target::Flutter),
        ExportTarget::Compose => Ok(Target::Compose),
    }
}

fn compare_screen(
    s: &Settings,
    sref: &ScreenRef,
    capture_dir: &Path,
    stored: bool,
) -> Result<Done> {
    let capture = Capture::load(&capture_dir.join("capture.json"))?;
    let state = state_name(sref);
    if capture.screen != sref.screen.as_str() || capture.state != state {
        return Err(capture_failed(format!(
            "capture in {} is for {}@{}, not {}@{}",
            capture_dir.display(),
            capture.screen,
            capture.state,
            sref.screen.as_str(),
            state
        ))
        .with_hint("pass the capture folder written for this screen and state"));
    }
    let mut notes = s.pending.take();
    let image = load_image(capture_dir, &capture, &mut notes)?;
    let assets = DiskAssets::new(s.project.design_dir());
    let (mode, mode_note) = device_mode(s.project, sref, &capture, s.mode);
    let mode = mode.as_deref();
    let options = RenderOptions {
        scale: capture.viewport.density,
        frame: false,
        system_ui: false,
        highlight: None,
        background: None,
        under: None,
        insets: Some(capture.viewport.safe_area.unwrap_or([0.0; 4])),
    };
    let (profile, profile_note) = stored_profile(s, &capture, stored);
    let rendered = render_screen(
        s.project,
        sref,
        mode,
        profile.as_deref().or(s.device),
        &assets,
        &options,
    )
    .map_err(|error| with_unknown_device_hint(s.project, error))?;
    let bundle = build_context(s.project, sref, ExportTarget::from(s.target), mode, &assets)?;
    let input = CompareInput {
        project: s.project,
        rendered: &rendered,
        capture: &capture,
        capture_image: image.as_ref(),
        target: s.target,
        tagging: &bundle.tagging,
    };
    let comparison = compare_full(&input, &s.project.manifest.tolerances, s.strict, s.created)?;
    let mut report = comparison.report;
    report.notes.extend(notes);
    if capture.viewport.safe_area.is_none()
        && rendered.resolved.device.safe_area.iter().any(|v| *v != 0.0)
        && uses_safe_area(&rendered.resolved.root)
    {
        report.notes.push(
            "the mockup was resolved with zero insets because the capture carries no `safeArea`"
                .to_string(),
        );
    }
    if let Some(taken) = capture.viewport.safe_area {
        let profile = rendered.resolved.device.safe_area;
        if taken != profile {
            report.notes.push(format!(
                "insets taken from the capture: {}; device profile has {}",
                inset_text(taken),
                inset_text(profile)
            ));
        }
    }
    report.notes.extend(mode_note);
    report.notes.extend(profile_note);
    if s.target == Target::Compose {
        report.notes.extend(protodactyl_model::compare_note(
            s.project,
            sref.screen.as_str(),
            &rendered.resolved.device,
            Some(capture.device.as_str()),
        ));
    }
    if is_device(&capture) {
        report
            .notes
            .extend(device_id_note(s, &capture, &bundle.tagging));
    }
    if capture.source == CaptureSource::RnStructural {
        report
            .notes
            .retain(|note| !note.starts_with("structural capture:"));
        report.notes.push(STRUCTURAL_NOTE.to_string());
    }
    if capture.source == CaptureSource::ComposeHost && lazy_note_applies(&capture, &report) {
        report.notes.push(LAZY_NOTE.to_string());
    }
    let images: Option<ReportImages> = match (&image, &comparison.visual.diff) {
        (Some(capture_image), Some(diff)) => {
            Some(comparison_images(&rendered.image, capture_image, diff))
        }
        _ => None,
    };
    let files = s.project.files();
    let mockup_rev = files
        .get(&format!("screens/{}.json", sref.screen.as_str()))
        .map(|bytes| rev(bytes))
        .unwrap_or_default();
    let inputs = ReportInputs {
        capture_dir: capture_dir.to_path_buf(),
        adapter: capture.adapter.clone(),
        mockup_rev,
        project_rev: protodactyl_model::project_rev(&files),
        mockup: rendered.image.clone(),
        capture: image,
    };
    let dir = write_report(&s.project.design_dir(), &report, images, &inputs)?;
    let warnings = unresolved_photo_warnings(sref.screen.as_str(), &rendered.warnings);
    Ok(Done {
        report,
        dir,
        warnings,
    })
}

fn stored_profile(
    s: &Settings,
    capture: &Capture,
    stored: bool,
) -> (Option<String>, Option<String>) {
    if stored
        && s.device.is_none()
        && is_device(capture)
        && s.project.manifest.device(&capture.device).is_some()
    {
        let note = format!(
            "compared on device {}, the profile this capture was taken with",
            capture.device
        );
        return (Some(capture.device.clone()), Some(note));
    }
    (None, None)
}

fn is_device(capture: &Capture) -> bool {
    matches!(
        capture.source,
        CaptureSource::Device | CaptureSource::Emulator
    )
}

const NIGHT_DARK_NOTE: &str = "the device is in night mode, so the mockup was rendered in dark mode; pass --mode to choose another";
const NIGHT_NO_DARK_NOTE: &str = "the device is in night mode but the project has no dark mode, so the mockup was rendered in its default mode";

fn is_dark(mode: &str) -> bool {
    mode.eq_ignore_ascii_case("dark")
}

fn device_mode(
    project: &Project,
    sref: &ScreenRef,
    capture: &Capture,
    chosen: Option<&str>,
) -> (Option<String>, Option<String>) {
    if chosen.is_some() {
        return (chosen.map(str::to_string), None);
    }
    let night = is_device(capture)
        && capture
            .device_info
            .as_ref()
            .is_some_and(|info| info.night_mode);
    if !night {
        return (None, None);
    }
    let pinned = project
        .screen(sref.screen.as_str())
        .ok()
        .and_then(|screen| screen.mode.clone());
    if let Some(pinned) = pinned {
        let note = (!is_dark(&pinned)).then(|| {
            format!(
                "the phone is in night mode but screen {} is pinned to {pinned}; compared in {pinned}",
                sref.screen.as_str()
            )
        });
        return (None, note);
    }
    match project.tokens.modes.iter().find(|mode| is_dark(mode)) {
        Some(dark) => (Some(dark.clone()), Some(NIGHT_DARK_NOTE.to_string())),
        None => (None, Some(NIGHT_NO_DARK_NOTE.to_string())),
    }
}

fn collect_ids(elements: &[protodactyl_model::Element], prefix: &str, out: &mut BTreeSet<String>) {
    for element in elements {
        if let Some(id) = &element.id {
            out.insert(id.strip_prefix(prefix).unwrap_or(id).to_string());
        }
        collect_ids(&element.children, prefix, out);
    }
}

fn device_id_note(s: &Settings, capture: &Capture, tagging: &Tagging) -> Option<String> {
    let tagged: BTreeSet<&str> = tagging.nodes.iter().map(String::as_str).collect();
    let mut ids = BTreeSet::new();
    collect_ids(
        &capture.elements,
        &s.project.manifest.id_tag_prefix,
        &mut ids,
    );
    let found = tagged.iter().filter(|id| ids.contains(**id)).count();
    if let Some(note) = resource_id_note(s.target, &capture.elements, !tagged.is_empty()) {
        return Some(note);
    }
    resource_id_partial_note(s.target, found, tagged.len())
}

fn uses_safe_area(node: &protodactyl_model::ResolvedNode) -> bool {
    node.layout
        .as_ref()
        .is_some_and(|layout| layout.safe_area.iter().any(|on| *on))
        || node.children.iter().any(uses_safe_area)
}

fn inset_text(insets: [f64; 4]) -> String {
    format!(
        "[{}]",
        insets
            .iter()
            .map(|v| v.to_string())
            .collect::<Vec<_>>()
            .join(",")
    )
}

const LAZY_NOTE: &str = "some missing elements may sit below the fold of a lazy list: Compose composes only the items a list shows, so scroll the list in the test or capture on a taller device";

fn has_lazy_list(elements: &[protodactyl_model::Element]) -> bool {
    elements
        .iter()
        .any(|e| e.native_type == "LazyList" || has_lazy_list(&e.children))
}

fn lazy_note_applies(capture: &Capture, report: &Report) -> bool {
    has_lazy_list(&capture.elements)
        && report
            .findings
            .iter()
            .any(|f| f.kind == FindingKind::Missing && f.severity != Severity::Info)
}

fn exit_for(pass: bool) -> i32 {
    if pass {
        0
    } else {
        ErrorCode::DiffsFound.exit_code()
    }
}

fn read_text(path: &Path) -> Result<String> {
    std::fs::read_to_string(path)
        .map_err(|e| ProtodactylError::new(ErrorCode::Io, format!("{}: {e}", path.display())))
}

fn single_text(format: CompareFormat, dir: &Path) -> Result<String> {
    Ok(match format {
        CompareFormat::Md => read_text(&dir.join("report.md"))?,
        CompareFormat::Json => read_text(&dir.join("report.json"))?,
        CompareFormat::Html => dir.join("report.html").to_string_lossy().into_owned(),
    })
}

fn summary_json(report: &Report) -> Result<Value> {
    serde_json::to_value(&report.summary).map_err(internal)
}

fn report_row(root: &Path, done: &Done) -> Result<serde_json::Map<String, Value>> {
    let value = json!({
        "screen": done.report.screen,
        "state": done.report.state,
        "status": "ok",
        "report": relative_label(root, &done.dir),
        "summary": summary_json(&done.report)?,
    });
    match value {
        Value::Object(map) => Ok(map),
        _ => Err(internal("report row is not an object")),
    }
}

fn error_row(sref: &ScreenRef, error: &ProtodactylError) -> Result<Value> {
    Ok(json!({
        "screen": sref.screen.as_str(),
        "state": state_name(sref),
        "status": "error",
        "error": serde_json::to_value(error).map_err(internal)?,
    }))
}

pub(crate) fn execute(project: Option<PathBuf>, args: CompareArgs, human: bool) -> Result<Reply> {
    if args.all && args.capture.is_some() {
        return Err(usage(
            "--capture cannot be combined with --all",
            "compare one screen at a time to use a given capture folder",
        ));
    }
    check_device_flags(
        &args.device,
        vec![
            clash(
                "--capture",
                args.capture.is_some(),
                "reads a stored capture",
            ),
            clash(
                "--structural",
                args.structural,
                "reads the element tree of the React Native web build",
            ),
            clash(
                "--route",
                args.route.is_some(),
                "captures a route of the React Native web build",
            ),
            clash(
                "--harness",
                args.harness,
                "captures the generated web harness",
            ),
            clash(
                "--url",
                args.url.is_some(),
                "captures a web build in a browser",
            ),
            clash(
                "--module",
                args.module.is_some(),
                "picks the Gradle module of a host run",
            ),
        ],
    )?;
    if args.all && args.device.as_is {
        return Err(usage(
            "--as-is cannot be combined with --all",
            "--as-is captures whatever is on the phone now, which fits one screen: drop --as-is to open each screen by its deep link, or compare one screen",
        ));
    }
    let (root, loaded) = load(project)?;
    let target = compare_target(&loaded, args.target.as_deref())?;
    let rn_options = RnOptions {
        route: args.route.clone(),
        harness: args.harness,
        structural: args.structural,
        url: args.url.clone(),
    };
    if target == Target::Web {
        if args.structural || args.harness || args.route.is_some() {
            return Err(usage(
                "--structural, --harness and --route apply to --target rn only",
                "use --url with a web target, or pass --target rn",
            ));
        }
        if args.all && args.url.is_some() {
            return Err(usage(
                "--url cannot be combined with --all",
                "--all uses the URLs in capture.web; set them with protodactyl scaffold web",
            ));
        }
    }
    if target == Target::Flutter
        && (args.structural || args.harness || args.route.is_some() || args.url.is_some())
    {
        return Err(usage(
            "--url, --route, --harness and --structural do not apply to --target flutter",
            "flutter compares run flutter test from the scaffolded test file",
        ));
    }
    if target == Target::Compose
        && (args.structural || args.harness || args.route.is_some() || args.url.is_some())
    {
        return Err(usage(
            "--url, --route, --harness and --structural do not apply to --target compose",
            "compose compares run Gradle from the scaffolded test file",
        ));
    }
    if args.module.is_some() && args.capture.is_some() {
        return Err(usage(
            "--module has no effect with --capture",
            "--capture reuses a saved capture and runs no Gradle; drop --module",
        ));
    }
    if target != Target::Compose && args.module.is_some() {
        return Err(usage(
            "--module applies to --target compose only",
            "drop --module, or pass --target compose",
        ));
    }
    if args.device.source.is_some() && target == Target::Web {
        return Err(usage(
            "--source applies to --target flutter, compose or rn only",
            "pass --target flutter, compose or rn, or drop --source to capture the web page",
        ));
    }
    if args.all && args.device.source.is_some() {
        require_links(&loaded, &all_screen_refs(&loaded)?)?;
    }
    let device_session = DeviceSession::open(&args.device)?;
    let created = created_stamp()?;
    let kind = match target {
        _ if device_session.is_some() => match target {
            Target::Flutter => "flutter",
            Target::Compose => "compose",
            _ => "rn",
        },
        Target::Web => "web",
        Target::Flutter => FlutterSession::KIND,
        Target::Compose => ComposeSession::KIND,
        _ => rn_options.kind(),
    };
    let settings = Settings {
        root: &root,
        project: &loaded,
        mode: args.mode.as_deref(),
        target,
        strict: args.strict,
        created: &created,
        kind,
        device: args.device.device.as_deref(),
        pending: RefCell::new(Vec::new()),
    };
    if args.all {
        if let Some(session) = &device_session {
            let mut capturer = |sref: &ScreenRef, device: &DeviceProfile, _: &str, dir: &Path| {
                let outcome = session.capture(&loaded, sref, device, dir)?;
                settings.pending.borrow_mut().extend(outcome.warnings);
                Ok(outcome.elements)
            };
            compare_all(&settings, args.format, &mut capturer)
        } else if target == Target::Web {
            let mut browser: Option<Result<Browser>> = None;
            let mut capturer =
                |sref: &ScreenRef, device: &DeviceProfile, url: &str, dir: &Path| match browser
                    .get_or_insert_with(launch_browser)
                {
                    Ok(browser) => capture_screen(browser, sref, device, url, dir),
                    Err(error) => Err(error.clone()),
                };
            compare_all(&settings, args.format, &mut capturer)
        } else if target == Target::Flutter {
            let session = FlutterSession::new(&root, human);
            let mut capturer = |sref: &ScreenRef, device: &DeviceProfile, _: &str, dir: &Path| {
                session.capture(sref, device, dir)
            };
            compare_all(&settings, args.format, &mut capturer)
        } else if target == Target::Compose {
            let session = ComposeSession::new(&root, &loaded, human, args.module.as_deref());
            let mut capturer = |sref: &ScreenRef, device: &DeviceProfile, _: &str, dir: &Path| {
                session.capture(sref, device, dir)
            };
            compare_all(&settings, args.format, &mut capturer)
        } else {
            let mut session = RnSession::new(&root, &loaded, rn_options);
            let mut capturer = |sref: &ScreenRef, device: &DeviceProfile, _: &str, dir: &Path| {
                session.capture(sref, device, dir)
            };
            compare_all(&settings, args.format, &mut capturer)
        }
    } else {
        let raw = args.screen.as_deref().unwrap_or_default();
        let sref = ScreenRef::parse(raw)?;
        compare_one(
            &settings,
            &sref,
            &args,
            rn_options,
            human,
            device_session.as_ref(),
        )
    }
}

fn compare_one(
    s: &Settings,
    sref: &ScreenRef,
    args: &CompareArgs,
    rn_options: RnOptions,
    human: bool,
    device_session: Option<&DeviceSession>,
) -> Result<Reply> {
    let capture_path = match &args.capture {
        Some(dir) => dir.clone(),
        None => {
            let device = screen_device(s.project, sref, s.mode, s.device)?;
            let dir = capture_dir(s.project, sref, s.kind);
            if let Some(session) = device_session {
                let outcome = session.capture(s.project, sref, &device, &dir)?;
                s.pending.borrow_mut().extend(outcome.warnings);
            } else if s.target == Target::Web {
                let url = web_url(s.root, s.project, sref, args.url.as_deref())?;
                let browser = launch_browser()?;
                capture_screen(&browser, sref, &device, &url, &dir)?;
                drop(browser);
            } else if s.target == Target::Flutter {
                FlutterSession::new(s.root, human).capture(sref, &device, &dir)?;
            } else if s.target == Target::Compose {
                ComposeSession::new(s.root, s.project, human, args.module.as_deref())
                    .capture(sref, &device, &dir)?;
            } else {
                let mut session = RnSession::new(s.root, s.project, rn_options);
                session.capture(sref, &device, &dir)?;
            }
            dir
        }
    };
    let done = compare_screen(s, sref, &capture_path, args.capture.is_some())?;
    let text = crate::commands::terminal_text::compare_report(
        args.format,
        single_text(args.format, &done.dir)?,
        &crate::commands::terminal_text::from_working_directory(s.root, &done.dir),
        false,
    );
    let mut data = report_row(s.root, &done)?;
    data.insert(
        "findings".to_string(),
        serde_json::to_value(&done.report.findings).map_err(internal)?,
    );
    data.insert("notes".to_string(), json!(done.report.notes));
    let mut reply =
        Reply::new(Value::Object(data), text).with_exit(exit_for(done.report.summary.pass));
    reply.warnings = done.warnings;
    Ok(reply)
}

type Capturer<'a> = dyn FnMut(&ScreenRef, &DeviceProfile, &str, &Path) -> Result<usize> + 'a;

fn run_screen(s: &Settings, sref: &ScreenRef, capturer: &mut Capturer) -> Result<Done> {
    let url = if s.target == Target::Web {
        web_url(s.root, s.project, sref, None)?
    } else {
        String::new()
    };
    let device = screen_device(s.project, sref, s.mode, s.device)?;
    let dir = capture_dir(s.project, sref, s.kind);
    capturer(sref, &device, &url, &dir)?;
    compare_screen(s, sref, &dir, false)
}

fn compare_all(s: &Settings, format: CompareFormat, capturer: &mut Capturer) -> Result<Reply> {
    let refs = all_screen_refs(s.project)?;
    if refs.is_empty() {
        return Err(usage("the project has no screens", "add a screen first"));
    }
    let mut done: Vec<Done> = Vec::new();
    let mut failed: Vec<(ScreenRef, ProtodactylError)> = Vec::new();
    for sref in refs {
        match run_screen(s, &sref, capturer) {
            Ok(d) => done.push(d),
            Err(error) => failed.push((sref, error)),
        }
    }
    if done.is_empty() {
        let (_, first) = failed.remove(0);
        return Err(first);
    }
    let pairs: Vec<(Report, PathBuf)> = done
        .iter()
        .map(|d| (d.report.clone(), d.dir.clone()))
        .collect();
    let failures: Vec<SummaryFailure> = failed
        .iter()
        .map(|(sref, error)| SummaryFailure {
            screen: sref.screen.as_str().to_string(),
            state: state_name(sref),
            code: code_name(error),
            message: error.message.clone(),
        })
        .collect();
    let summary_dir = write_summary_with(&s.project.design_dir(), &pairs, &failures)?;
    let all_pass = done.iter().all(|d| d.report.summary.pass);
    let exit = if failed
        .iter()
        .any(|(_, e)| e.code == ErrorCode::CaptureFailed)
    {
        ErrorCode::CaptureFailed.exit_code()
    } else {
        exit_for(all_pass && failed.is_empty())
    };
    let totals = |pick: fn(&Report) -> usize| done.iter().map(|d| pick(&d.report)).sum::<usize>();
    let mut rows: Vec<(String, String, Value)> = Vec::new();
    for d in &done {
        rows.push((
            d.report.screen.clone(),
            d.report.state.clone(),
            Value::Object(report_row(s.root, d)?),
        ));
    }
    for (sref, error) in &failed {
        rows.push((
            sref.screen.as_str().to_string(),
            state_name(sref),
            error_row(sref, error)?,
        ));
    }
    rows.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
    let reports: Vec<Value> = rows.into_iter().map(|r| r.2).collect();
    let mut text = match format {
        CompareFormat::Md => read_text(&summary_dir.join("summary.md"))?,
        CompareFormat::Json => read_text(&summary_dir.join("summary.json"))?,
        CompareFormat::Html => done
            .iter()
            .map(|d| d.dir.join("report.html").to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("\n"),
    };
    text = crate::commands::terminal_text::compare_report(
        format,
        text,
        &crate::commands::terminal_text::from_working_directory(s.root, &summary_dir),
        true,
    );
    if format == CompareFormat::Md {
        for d in done.iter().filter(|d| !d.report.summary.pass) {
            text.push_str(&findings_text(s.root, d)?);
        }
    }
    if format != CompareFormat::Json && !failed.is_empty() {
        text.push_str("\nfailed screens:\n");
        for failure in &failures {
            text.push_str(&format!(
                "- {}@{}: {}: {}\n",
                failure.screen, failure.state, failure.code, failure.message
            ));
        }
    }
    let data = json!({
        "report": relative_label(s.root, &summary_dir),
        "summary": {
            "screens": done.len() + failed.len(),
            "reported": done.len(),
            "errored": failed.len(),
            "errors": totals(|r| r.summary.errors),
            "warnings": totals(|r| r.summary.warnings),
            "infos": totals(|r| r.summary.infos),
            "pass": all_pass && failed.is_empty(),
        },
        "reports": reports,
    });
    let mut reply = Reply::new(data, text).with_exit(exit);
    reply.warnings = dedup_diagnostics(done.iter().flat_map(|d| d.warnings.clone()).collect());
    Ok(reply)
}

const FONT_HINT_FROM: usize = 5;

fn findings_text(root: &Path, done: &Done) -> Result<String> {
    let markdown = read_text(&done.dir.join("report.md"))?;
    let body: Vec<&str> = markdown
        .lines()
        .skip_while(|line| !line.starts_with("## "))
        .take_while(|line| {
            !line.starts_with("## ")
                || line.starts_with("## Errors")
                || line.starts_with("## Warnings")
        })
        .filter(|line| !line.trim().is_empty())
        .collect();
    let folder = crate::commands::terminal_text::from_working_directory(root, &done.dir);
    let shown = crate::commands::terminal_text::compare_report(
        CompareFormat::Md,
        body.join("\n"),
        &folder,
        false,
    );
    let shown = shown
        .lines()
        .filter(|line| !line.starts_with("report: "))
        .collect::<Vec<_>>()
        .join("\n");
    let text_sizes = done
        .report
        .findings
        .iter()
        .filter(|f| f.kind == FindingKind::Size && f.severity == Severity::Error)
        .count();
    let hint = if text_sizes >= FONT_HINT_FROM {
        "many size differences usually mean the page does not load the mockup's font: link the file from protodactyl token export, which carries the font\n"
    } else {
        ""
    };
    Ok(format!(
        "\n### {}@{}\n{}\n{hint}",
        done.report.screen,
        done.report.state,
        shown.replace("## ", "#### ")
    ))
}

fn code_name(error: &ProtodactylError) -> String {
    serde_json::to_value(error.code)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn copy_dir(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for entry in std::fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            let target = to.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                copy_dir(&entry.path(), &target);
            } else {
                std::fs::copy(entry.path(), target).unwrap();
            }
        }
    }

    fn fixture() -> (tempfile::TempDir, Project) {
        let dir = tempfile::tempdir().unwrap();
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/compare");
        copy_dir(&source.join("design"), &dir.path().join("design"));
        let project = Project::load(dir.path()).unwrap();
        (dir, project)
    }

    fn settings<'a>(root: &'a Path, project: &'a Project) -> Settings<'a> {
        Settings {
            root,
            project,
            mode: None,
            target: Target::Web,
            strict: false,
            created: "2026-12-11T08:20:30Z",
            kind: "web",
            device: None,
            pending: RefCell::new(Vec::new()),
        }
    }

    fn clean_capture(dir: &Path) {
        let source =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/compare/captures/clean");
        copy_dir(&source, dir);
    }

    fn row<'a>(data: &'a Value, screen: &str) -> &'a Value {
        data["reports"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["screen"] == screen)
            .unwrap()
    }

    #[test]
    fn all_turns_a_missing_url_into_a_row_error_and_continues() {
        let (dir, mut project) = fixture();
        project
            .manifest
            .capture
            .web
            .insert("login".into(), "http://localhost/login".into());
        let s = settings(dir.path(), &project);
        let mut calls = Vec::new();
        let mut capturer = |sref: &ScreenRef, _: &DeviceProfile, _: &str, out: &Path| {
            calls.push(sref.screen.as_str().to_string());
            clean_capture(out);
            Ok(1)
        };
        let reply = compare_all(&s, CompareFormat::Md, &mut capturer).unwrap();
        assert_eq!(calls, vec!["login"]);
        assert_eq!(reply.exit, 3);
        assert_eq!(row(&reply.data, "login")["status"], "ok");
        let failed = row(&reply.data, "page");
        assert_eq!(failed["status"], "error");
        assert_eq!(failed["error"]["code"], "USAGE");
        assert_eq!(reply.data["summary"]["screens"], 3);
        assert_eq!(reply.data["summary"]["reported"], 1);
        assert_eq!(reply.data["summary"]["errored"], 2);
        assert!(reply.text.contains("failed screens:"), "{}", reply.text);
        assert!(
            reply.text.contains("- page@default: USAGE"),
            "{}",
            reply.text
        );
        let summary = dir
            .path()
            .join(reply.data["report"].as_str().unwrap())
            .join("summary.json");
        let value: Value = serde_json::from_slice(&std::fs::read(summary).unwrap()).unwrap();
        let rows = value["reports"].as_array().unwrap();
        let page = rows.iter().find(|r| r["screen"] == "page").unwrap();
        assert_eq!(page["status"], "error");
        assert_eq!(page["code"], "USAGE");
        assert_eq!(value["failed"], 2);
        assert_eq!(value["total"], 3);
    }

    #[test]
    fn all_prints_the_findings_of_each_failing_screen() {
        let (dir, mut project) = fixture();
        project
            .manifest
            .capture
            .web
            .insert("login".into(), "http://localhost/login".into());
        let s = settings(dir.path(), &project);
        let source =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/compare/captures/shifted");
        let mut capturer = |_: &ScreenRef, _: &DeviceProfile, _: &str, out: &Path| {
            copy_dir(&source, out);
            Ok(1)
        };
        let reply = compare_all(&s, CompareFormat::Md, &mut capturer).unwrap();
        assert_eq!(reply.exit, 3);
        let (table, findings) = reply.text.split_once("\n### login@default\n").unwrap();
        assert!(table.contains("| login | default | FAIL |"), "{table}");
        assert!(findings.starts_with("#### Errors ("), "{findings}");
        assert!(findings.contains("| error | position | "), "{findings}");
        for absent in ["#### Info", "#### Images", "#### Files", "### solid@"] {
            assert!(!findings.contains(absent), "{absent}: {findings}");
        }
        let json = compare_all(&s, CompareFormat::Json, &mut capturer).unwrap();
        assert!(!json.text.contains("### login@default"));
    }

    #[test]
    fn all_exits_4_when_any_capture_failed() {
        let (dir, mut project) = fixture();
        for id in ["login", "page", "solid"] {
            project
                .manifest
                .capture
                .web
                .insert(id.into(), "http://localhost/x".into());
        }
        let s = settings(dir.path(), &project);
        let mut capturer = |sref: &ScreenRef, _: &DeviceProfile, _: &str, out: &Path| {
            if sref.screen.as_str() == "login" {
                clean_capture(out);
                Ok(1)
            } else {
                Err(ProtodactylError::new(
                    ErrorCode::CaptureFailed,
                    "page unreachable",
                ))
            }
        };
        let reply = compare_all(&s, CompareFormat::Json, &mut capturer).unwrap();
        assert_eq!(reply.exit, 4);
        assert_eq!(row(&reply.data, "solid")["error"]["code"], "CAPTURE_FAILED");
        assert_eq!(row(&reply.data, "login")["summary"]["pass"], true);
    }

    #[test]
    fn all_with_no_report_returns_the_first_error() {
        let (dir, project) = fixture();
        let s = settings(dir.path(), &project);
        let mut capturer = |_: &ScreenRef, _: &DeviceProfile, _: &str, _: &Path| Ok(0);
        let error = compare_all(&s, CompareFormat::Md, &mut capturer).unwrap_err();
        assert_eq!(error.code, ErrorCode::Usage);
        assert!(error.message.contains("login"), "{}", error.message);
    }
}
