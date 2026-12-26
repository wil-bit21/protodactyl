use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use protodactyl_capture::adb::{
    AdbExec, AdbSource, DeviceCaptureRequest, FakeAdb, SystemAdb, Timing, capture_device,
    resolve_device_link, select_device,
};
use protodactyl_capture::devserver::process_env;
use protodactyl_capture::{Browser, capture_web, count_elements, find_browser};
use protodactyl_model::validate::{DiagCode, Diagnostic, Severity};
use protodactyl_model::{
    DeviceProfile, ErrorCode, Project, ProtodactylError, Result, ScreenRef, builtin_devices,
    resolve_screen,
};
use serde_json::json;

use crate::cli::{CaptureCommand, DeviceFlags, DeviceSource};
use crate::commands::common::{Reply, finish, internal, load, usage};
use crate::commands::compose::ComposeSession;
use crate::commands::flutter::FlutterSession;
use crate::commands::rn::{RnOptions, RnSession};
use crate::commands::shared::{capture_dir, relative_label, state_name};

const WEB_TIMEOUT: std::time::Duration = protodactyl_capture::web::DEFAULT_TIMEOUT;

pub fn run(json: bool, project: Option<PathBuf>, command: CaptureCommand) -> i32 {
    finish(json, execute(project, command, !json))
}

fn execute(project: Option<PathBuf>, command: CaptureCommand, human: bool) -> Result<Reply> {
    match command {
        CaptureCommand::Web { screen, url, mode } => {
            let (root, project) = load(project)?;
            let sref = ScreenRef::parse(&screen)?;
            let page = web_url(&root, &project, &sref, url.as_deref())?;
            let device = screen_device(&project, &sref, mode.as_deref(), None)?;
            let browser = launch_browser()?;
            let dir = capture_dir(&project, &sref, "web");
            let elements = capture_screen(&browser, &sref, &device, &page, &dir)?;
            let label = relative_label(&root, &dir);
            Ok(Reply::new(
                json!({"dir": label, "elements": elements}),
                format!("captured {label} ({elements} elements)"),
            ))
        }
        CaptureCommand::Flutter {
            screen,
            mode,
            device: flags,
        } => {
            check_device_flags(&flags, vec![mode_clash(mode.is_some())])?;
            let (root, project) = load(project)?;
            let sref = ScreenRef::parse(&screen)?;
            if let Some(reply) =
                device_capture(&root, &project, &sref, &flags, mode.as_deref(), "flutter")?
            {
                return Ok(reply);
            }
            let device = screen_device(&project, &sref, mode.as_deref(), flags.device.as_deref())?;
            let dir = capture_dir(&project, &sref, FlutterSession::KIND);
            let session = FlutterSession::new(&root, human);
            let elements = session.capture(&sref, &device, &dir)?;
            let label = relative_label(&root, &dir);
            Ok(Reply::new(
                json!({"dir": label, "elements": elements, "source": "flutter-host"}),
                format!("captured {label} ({elements} elements)"),
            ))
        }
        CaptureCommand::Compose {
            screen,
            module,
            mode,
            device: flags,
        } => {
            check_device_flags(
                &flags,
                vec![
                    clash(
                        "--module",
                        module.is_some(),
                        "picks the Gradle module of a host run",
                    ),
                    mode_clash(mode.is_some()),
                ],
            )?;
            let (root, project) = load(project)?;
            let sref = ScreenRef::parse(&screen)?;
            if let Some(reply) =
                device_capture(&root, &project, &sref, &flags, mode.as_deref(), "compose")?
            {
                return Ok(reply);
            }
            let device = screen_device(&project, &sref, mode.as_deref(), flags.device.as_deref())?;
            let dir = capture_dir(&project, &sref, ComposeSession::KIND);
            let session = ComposeSession::new(&root, &project, human, module.as_deref());
            let elements = session.capture(&sref, &device, &dir)?;
            let label = relative_label(&root, &dir);
            Ok(Reply::new(
                json!({"dir": label, "elements": elements, "source": "compose-host"}),
                format!("captured {label} ({elements} elements)"),
            ))
        }
        CaptureCommand::Rn {
            screen,
            route,
            harness,
            url,
            structural,
            mode,
            device: flags,
        } => {
            check_device_flags(
                &flags,
                vec![
                    clash("--url", url.is_some(), "captures a web build in a browser"),
                    clash(
                        "--route",
                        route.is_some(),
                        "captures a route of the React Native web build",
                    ),
                    clash("--harness", harness, "captures the generated web harness"),
                    clash(
                        "--structural",
                        structural,
                        "reads the element tree of the React Native web build",
                    ),
                    mode_clash(mode.is_some()),
                ],
            )?;
            let (root, project) = load(project)?;
            let sref = ScreenRef::parse(&screen)?;
            if let Some(reply) =
                device_capture(&root, &project, &sref, &flags, mode.as_deref(), "rn")?
            {
                return Ok(reply);
            }
            let device = screen_device(&project, &sref, mode.as_deref(), flags.device.as_deref())?;
            let options = RnOptions {
                route,
                harness,
                structural,
                url,
            };
            let dir = capture_dir(&project, &sref, options.kind());
            let mut session = RnSession::new(&root, &project, options.clone());
            let elements = session.capture(&sref, &device, &dir)?;
            let label = relative_label(&root, &dir);
            let source = if structural {
                "rn-structural"
            } else {
                "rn-web"
            };
            let mut data = json!({"dir": label, "elements": elements, "source": source});
            if structural {
                data["notes"] = json!([protodactyl_capture::rn::STRUCTURAL_NOTE]);
            }
            Ok(Reply::new(
                data,
                format!("captured {label} ({elements} elements)"),
            ))
        }
    }
}

pub(crate) fn screen_device(
    project: &Project,
    sref: &ScreenRef,
    mode: Option<&str>,
    device: Option<&str>,
) -> Result<DeviceProfile> {
    resolve_screen(project, sref, mode, device)
        .map(|resolved| resolved.device)
        .map_err(|error| with_unknown_device_hint(project, error))
}

pub(crate) fn with_unknown_device_hint(
    project: &Project,
    error: ProtodactylError,
) -> ProtodactylError {
    if error.code == ErrorCode::DeviceNotFound && error.hint.is_none() {
        error.with_hint(unknown_device_hint(project))
    } else {
        error
    }
}

fn unknown_device_hint(project: &Project) -> String {
    let mut ids: Vec<String> = builtin_devices().into_iter().map(|d| d.id).collect();
    ids.extend(project.manifest.devices.iter().map(|d| d.id.clone()));
    format!(
        "known device ids: {}; protodactyl device add --from-adb creates one from the connected phone",
        ids.join(", ")
    )
}

pub(crate) struct Clash {
    flag: &'static str,
    present: bool,
    hint: String,
}

pub(crate) fn clash(flag: &'static str, present: bool, what: &str) -> Clash {
    Clash {
        flag,
        present,
        hint: format!(
            "--source takes the capture from a phone or emulator, while {flag} {what}: drop one of them"
        ),
    }
}

pub(crate) fn mode_clash(present: bool) -> Clash {
    Clash {
        flag: "--mode",
        present,
        hint: "a phone shows what it shows and its night mode decides the look; capture without --mode, and use --mode on compare to choose the mockup mode".to_string(),
    }
}

pub(crate) fn check_device_flags(flags: &DeviceFlags, clashes: Vec<Clash>) -> Result<()> {
    if flags.source.is_none() {
        let stray = if flags.serial.is_some() {
            Some("--serial")
        } else if flags.as_is {
            Some("--as-is")
        } else if flags.adb_fixture.is_some() {
            Some("a device option")
        } else {
            None
        };
        if let Some(flag) = stray {
            return Err(usage(
                format!("{flag} cannot be used without --source"),
                &format!(
                    "--source takes the capture from a phone or emulator: add --source device (USB phone) or --source emulator, or drop {flag}"
                ),
            ));
        }
        return Ok(());
    }
    match clashes.into_iter().find(|clash| clash.present) {
        Some(clash) => Err(usage(
            format!("--source cannot be combined with {}", clash.flag),
            &clash.hint,
        )),
        None => Ok(()),
    }
}

pub(crate) fn require_links(project: &Project, refs: &[ScreenRef]) -> Result<()> {
    let links = &project.manifest.capture.device.links;
    let missing: Vec<String> = refs
        .iter()
        .filter(|sref| {
            resolve_device_link(links, sref.screen.as_str(), &state_name(sref)).is_none()
        })
        .map(display_ref)
        .collect();
    let Some(first) = missing.first() else {
        return Ok(());
    };
    Err(usage(
        format!("no deep link for: {}", missing.join(", ")),
        &format!(
            "set one per screen, for example protodactyl config set capture.device.links.{first}=myapp://{} (a state takes capture.device.links.<screen>@<state>=<link>), or capture one screen at a time with --as-is",
            first.split('@').next().unwrap_or(first)
        ),
    ))
}

const ADB_NOT_FOUND_HINT: &str = "protodactyl looks for adb in the PROTODACTYL_ADB variable, then in ANDROID_HOME/platform-tools (or ANDROID_SDK_ROOT), then on PATH; install Android platform-tools or set PROTODACTYL_ADB to the adb executable";
const NO_DEVICE_HINT: &str = "connect a phone with USB debugging turned on, or start an emulator, then run adb devices and check that it is listed as device";
const ADB_FAILED_HINT: &str = "run adb devices and check that the phone is connected, unlocked and listed as device; pass --serial when several are connected";

pub(crate) fn with_device_hint(error: ProtodactylError) -> ProtodactylError {
    if error.code != ErrorCode::CaptureFailed {
        return error;
    }
    if error.message == "adb was not found" {
        return error.with_hint(ADB_NOT_FOUND_HINT);
    }
    if error.hint.is_some() {
        return error;
    }
    if error.message.starts_with("no Android device found") {
        return error.with_hint(NO_DEVICE_HINT);
    }
    error.with_hint(ADB_FAILED_HINT)
}

pub(crate) fn open_adb(fixture: Option<&Path>) -> Result<Box<dyn AdbExec>> {
    match fixture {
        Some(dir) => Ok(Box::new(FakeAdb::new(dir).map_err(with_device_hint)?)),
        None => Ok(Box::new(
            SystemAdb::find(&process_env()).map_err(with_device_hint)?,
        )),
    }
}

pub(crate) fn adb_source(source: DeviceSource) -> AdbSource {
    match source {
        DeviceSource::Device => AdbSource::Device,
        DeviceSource::Emulator => AdbSource::Emulator,
    }
}

pub(crate) fn source_name(source: DeviceSource) -> &'static str {
    match source {
        DeviceSource::Device => "device",
        DeviceSource::Emulator => "emulator",
    }
}

pub(crate) struct DeviceSession {
    adb: Box<dyn AdbExec>,
    source: DeviceSource,
    serial: Option<String>,
    as_is: bool,
    timing: Timing,
}

pub(crate) struct DeviceOutcome {
    pub(crate) elements: usize,
    pub(crate) warnings: Vec<String>,
    pub(crate) window: Option<String>,
}

impl DeviceSession {
    pub(crate) fn open(flags: &DeviceFlags) -> Result<Option<DeviceSession>> {
        let Some(source) = flags.source else {
            return Ok(None);
        };
        let adb = open_adb(flags.adb_fixture.as_deref())?;
        let timing = if flags.adb_fixture.is_some() {
            Timing::instant()
        } else {
            Timing::default()
        };
        Ok(Some(DeviceSession {
            adb,
            source,
            serial: flags.serial.clone(),
            as_is: flags.as_is,
            timing,
        }))
    }

    pub(crate) fn capture(
        &self,
        project: &Project,
        sref: &ScreenRef,
        profile: &DeviceProfile,
        dir: &Path,
    ) -> Result<DeviceOutcome> {
        let screen = sref.screen.as_str();
        let state = state_name(sref);
        let link = resolve_device_link(&project.manifest.capture.device.links, screen, &state);
        let request = DeviceCaptureRequest {
            screen: screen.to_string(),
            state,
            link,
            as_is: self.as_is,
            profile: profile.clone(),
            timing: self.timing,
        };
        if request.link.is_none() && !request.as_is {
            return Err(missing_link(&request));
        }
        let device = select_device(
            self.adb.as_ref(),
            adb_source(self.source),
            self.serial.as_deref(),
        )
        .map_err(with_device_hint)?;
        let captured =
            capture_device(self.adb.as_ref(), &device, &request).map_err(with_device_hint)?;
        std::fs::create_dir_all(dir).map_err(|e| {
            ProtodactylError::new(
                ErrorCode::CaptureFailed,
                format!("{}: cannot create capture directory: {e}", dir.display()),
            )
        })?;
        let image = dir.join(protodactyl_capture::adb::DEVICE_IMAGE_NAME);
        std::fs::write(&image, &captured.png).map_err(|e| {
            ProtodactylError::new(
                ErrorCode::CaptureFailed,
                format!("{}: cannot write capture image: {e}", image.display()),
            )
        })?;
        captured.capture.write(&dir.join("capture.json"))?;
        Ok(DeviceOutcome {
            elements: count_elements(&captured.capture.elements),
            warnings: captured.warnings,
            window: captured.window,
        })
    }
}

fn missing_link(request: &DeviceCaptureRequest) -> ProtodactylError {
    let nowhere = FakeAdb::empty();
    let device = protodactyl_capture::adb::AdbDevice {
        serial: String::new(),
        model: String::new(),
        state: String::new(),
    };
    match capture_device(&nowhere, &device, request) {
        Err(error) => error,
        Ok(_) => internal("a capture without a link succeeded"),
    }
}

fn device_capture(
    root: &Path,
    project: &Project,
    sref: &ScreenRef,
    flags: &DeviceFlags,
    mode: Option<&str>,
    kind: &str,
) -> Result<Option<Reply>> {
    let Some(session) = DeviceSession::open(flags)? else {
        return Ok(None);
    };
    let profile = screen_device(project, sref, mode, flags.device.as_deref())?;
    let dir = capture_dir(project, sref, kind);
    let outcome = session.capture(project, sref, &profile, &dir)?;
    let label = relative_label(root, &dir);
    let source = flags.source.map(source_name).unwrap_or("device");
    let mut data = json!({"dir": label, "elements": outcome.elements, "source": source});
    if let Some(window) = &outcome.window {
        data["window"] = json!(window);
    }
    let mut reply = Reply::new(
        data,
        format!("captured {label} ({} elements)", outcome.elements),
    );
    reply.warnings = outcome
        .warnings
        .into_iter()
        .map(|message| device_warning(&label, message))
        .collect();
    Ok(Some(reply))
}

fn device_warning(label: &str, message: String) -> Diagnostic {
    Diagnostic {
        severity: Severity::Warning,
        details: None,
        code: DiagCode::DeviceCapture,
        file: format!("{label}/capture.json"),
        at: None,
        message,
        hint: None,
    }
}

pub(crate) fn launch_browser() -> Result<Browser> {
    let env: BTreeMap<String, String> = std::env::vars_os()
        .map(|(key, value)| {
            (
                key.to_string_lossy().into_owned(),
                value.to_string_lossy().into_owned(),
            )
        })
        .collect();
    let path = find_browser(&env)?;
    Browser::launch(&path)
}

pub(crate) fn capture_screen(
    browser: &Browser,
    sref: &ScreenRef,
    device: &DeviceProfile,
    url: &str,
    dir: &Path,
) -> Result<usize> {
    let captured = capture_web(
        browser,
        url,
        sref.screen.as_str(),
        &state_name(sref),
        device,
        WEB_TIMEOUT,
    )?;
    captured.write(dir)?;
    Ok(count_elements(&captured.capture.elements))
}

pub(crate) fn missing_url(sref: &ScreenRef) -> ProtodactylError {
    usage(
        format!("no page URL for {}", display_ref(sref)),
        &format!(
            "pass --url or run protodactyl scaffold web {} --url …",
            sref.screen.as_str()
        ),
    )
}

pub(crate) fn display_ref(sref: &ScreenRef) -> String {
    match &sref.state {
        Some(state) => format!("{}@{}", sref.screen.as_str(), state.as_str()),
        None => sref.screen.as_str().to_string(),
    }
}

pub(crate) fn web_url(
    root: &Path,
    project: &Project,
    sref: &ScreenRef,
    explicit: Option<&str>,
) -> Result<String> {
    if let Some(url) = explicit {
        return page_url(root, url);
    }
    let web = &project.manifest.capture.web;
    if sref.state.is_some()
        && let Some(url) = web.get(&display_ref(sref))
    {
        return page_url(root, url);
    }
    let Some(base) = web.get(sref.screen.as_str()) else {
        return Err(missing_url(sref));
    };
    let url = page_url(root, base)?;
    Ok(match &sref.state {
        Some(state) => with_state(&url, state.as_str()),
        None => url,
    })
}

pub(crate) fn with_state(url: &str, state: &str) -> String {
    let (head, fragment) = match url.split_once('#') {
        Some((head, fragment)) => (head, Some(fragment)),
        None => (url, None),
    };
    let separator = if !head.contains('?') {
        "?"
    } else if head.ends_with('?') || head.ends_with('&') {
        ""
    } else {
        "&"
    };
    let mut out = format!("{head}{separator}protodactyl-state={}", encode(state));
    if let Some(fragment) = fragment {
        out.push('#');
        out.push_str(fragment);
    }
    out
}

fn encode(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '~') {
            out.push(c);
        } else {
            let mut buffer = [0u8; 4];
            for byte in c.encode_utf8(&mut buffer).bytes() {
                out.push_str(&format!("%{byte:02X}"));
            }
        }
    }
    out
}

pub(crate) fn has_scheme(text: &str) -> bool {
    let Some((scheme, _)) = text.split_once(':') else {
        return false;
    };
    scheme.len() >= 2
        && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
}

pub(crate) fn page_url(root: &Path, raw: &str) -> Result<String> {
    if has_scheme(raw) {
        return Ok(raw.to_string());
    }
    let (before_fragment, fragment) = match raw.split_once('#') {
        Some((head, fragment)) => (head, Some(fragment)),
        None => (raw, None),
    };
    let (path_text, query) = match before_fragment.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (before_fragment, None),
    };
    let path = Path::new(path_text);
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.join(path)
    };
    let canonical = absolute.canonicalize().map_err(|e| {
        ProtodactylError::new(
            ErrorCode::CaptureFailed,
            format!("page file {} not found: {e}", absolute.display()),
        )
        .with_hint("check the path in capture.web or pass a full http:// or file:// URL")
    })?;
    let mut url = file_url(&canonical.to_string_lossy());
    if let Some(query) = query {
        url.push('?');
        url.push_str(query);
    }
    if let Some(fragment) = fragment {
        url.push('#');
        url.push_str(fragment);
    }
    Ok(url)
}

pub(crate) fn file_url(path: &str) -> String {
    let text = path.replace('\\', "/");
    if let Some(rest) = text.strip_prefix("//?/UNC/") {
        return format!("file://{}", encode_path(rest));
    }
    if let Some(rest) = text.strip_prefix("//?/") {
        return format!("file:///{}", encode_path(rest.trim_start_matches('/')));
    }
    if text.starts_with("//") {
        return format!("file:{}", encode_path(&text));
    }
    format!("file:///{}", encode_path(text.trim_start_matches('/')))
}

fn encode_path(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~/:@!$&'()*+,;=".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_links_and_web_urls_append_the_state_the_same_way() {
        for base in [
            "myapp://login",
            "myapp://login?a=1",
            "myapp://login?",
            "myapp://login?a=1&",
            "myapp://login#top",
            "myapp://login?a=1#top",
        ] {
            for state in ["error", "e r", "caf\u{e9}"] {
                let mut links = BTreeMap::new();
                links.insert("login".to_string(), base.to_string());
                assert_eq!(
                    resolve_device_link(&links, "login", state),
                    Some(with_state(base, state)),
                    "{base} {state}"
                );
            }
        }
    }

    #[test]
    fn state_is_appended_with_question_mark_or_ampersand() {
        assert_eq!(
            with_state("http://h/p", "error"),
            "http://h/p?protodactyl-state=error"
        );
        assert_eq!(
            with_state("http://h/p?a=1", "error"),
            "http://h/p?a=1&protodactyl-state=error"
        );
        assert_eq!(
            with_state("http://h/p?", "error"),
            "http://h/p?protodactyl-state=error"
        );
        assert_eq!(
            with_state("http://h/p?a=1&", "error"),
            "http://h/p?a=1&protodactyl-state=error"
        );
    }

    #[test]
    fn state_goes_before_the_fragment() {
        assert_eq!(
            with_state("http://h/p#top", "error"),
            "http://h/p?protodactyl-state=error#top"
        );
        assert_eq!(
            with_state("http://h/p?a=1#top", "e r"),
            "http://h/p?a=1&protodactyl-state=e%20r#top"
        );
    }

    #[test]
    fn full_urls_pass_through() {
        let root = Path::new("/nowhere");
        for url in [
            "http://localhost:3000/login?x=1",
            "https://example.com/",
            "file:///tmp/a.html",
        ] {
            assert_eq!(page_url(root, url).unwrap(), url);
        }
    }

    #[test]
    fn relative_path_with_query_is_split_before_file_conversion() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("web")).unwrap();
        std::fs::write(dir.path().join("web/my page.html"), "x").unwrap();
        let url = page_url(dir.path(), "web/my page.html?mode=dark#top").unwrap();
        assert!(url.starts_with("file:///"), "{url}");
        assert!(url.ends_with("/web/my%20page.html?mode=dark#top"), "{url}");
        assert!(!url.contains("%3F"), "{url}");
        assert!(!url.contains('\\'), "{url}");
    }

    #[test]
    fn missing_relative_file_is_capture_failed() {
        let dir = tempfile::tempdir().unwrap();
        let error = page_url(dir.path(), "nope.html?x=1").unwrap_err();
        assert_eq!(error.code, ErrorCode::CaptureFailed);
    }

    #[test]
    fn unc_and_verbatim_paths_become_file_urls() {
        assert_eq!(
            file_url(r"\\?\UNC\server\share\x.html"),
            "file://server/share/x.html"
        );
        assert_eq!(file_url(r"\\?\C:\x\a.html"), "file:///C:/x/a.html");
        assert_eq!(
            file_url(r"\\server\share\x.html"),
            "file://server/share/x.html"
        );
        assert_eq!(file_url("/tmp/a.html"), "file:///tmp/a.html");
    }

    #[test]
    fn non_ascii_and_brackets_are_percent_encoded() {
        assert_eq!(
            file_url("C:\\pages\\caf\u{e9} [1].html"),
            "file:///C:/pages/caf%C3%A9%20%5B1%5D.html"
        );
    }

    #[test]
    fn drive_letters_are_not_schemes() {
        assert!(!has_scheme("C:\\pages\\a.html"));
        assert!(!has_scheme("C:/pages/a.html"));
        assert!(has_scheme("http://x"));
    }
}
