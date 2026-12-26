use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use protodactyl_model::{
    AdapterInfo, CAPTURE_SCHEMA, Capture, CaptureSource, DeviceProfile, DeviceSettings, ErrorCode,
    ProtodactylError, Result, SystemUi, Viewport,
};

use super::select::AdbDevice;
use super::{
    AdbExec, DUMP_TIMEOUT, Insets, STEP_TIMEOUT, dump_is_unready, parse_dump, profile_insets,
    read_insets, shell_quote, status_bar_hidden,
};

pub const DEVICE_IMAGE_NAME: &str = "capture.png";
pub const DEVICE_ADAPTER_NAME: &str = "protodactyl-adb";
pub const DEVICE_DUMP_PATH: &str = "/sdcard/protodactyl-dump.xml";
pub const DUMP_ATTEMPTS: usize = 3;

const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
const UNLOCK_HINT: &str =
    "unlock the phone, keep the app on the screen you want and still, then run the capture again";

fn failed(message: impl Into<String>) -> ProtodactylError {
    ProtodactylError::new(ErrorCode::CaptureFailed, message)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timing {
    pub settle: Duration,
    pub idle_poll: Duration,
    pub idle_max: Duration,
    pub retry: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Timing {
            settle: Duration::from_secs(1),
            idle_poll: Duration::from_millis(300),
            idle_max: Duration::from_secs(10),
            retry: Duration::from_secs(1),
        }
    }
}

impl Timing {
    pub fn instant() -> Timing {
        Timing {
            settle: Duration::ZERO,
            idle_poll: Duration::ZERO,
            idle_max: Duration::ZERO,
            retry: Duration::ZERO,
        }
    }
}

pub trait Clock {
    fn now(&self) -> Instant;
    fn sleep(&self, duration: Duration);
}

#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }

    fn sleep(&self, duration: Duration) {
        if !duration.is_zero() {
            std::thread::sleep(duration);
        }
    }
}

const MAX_IDLE_POLLS: usize = 1000;

#[derive(Debug, Clone)]
pub struct DeviceCaptureRequest {
    pub screen: String,
    pub state: String,
    pub link: Option<String>,
    pub as_is: bool,
    pub profile: DeviceProfile,
    pub timing: Timing,
}

#[derive(Debug, Clone)]
pub struct DeviceCaptured {
    pub capture: Capture,
    pub png: Vec<u8>,
    pub warnings: Vec<String>,
    pub window: Option<String>,
}

fn encode_query(text: &str) -> String {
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

fn link_with_state(link: &str, state: &str) -> String {
    let (head, fragment) = match link.split_once('#') {
        Some((head, fragment)) => (head, Some(fragment)),
        None => (link, None),
    };
    let separator = if !head.contains('?') {
        "?"
    } else if head.ends_with('?') || head.ends_with('&') {
        ""
    } else {
        "&"
    };
    let mut out = format!("{head}{separator}protodactyl-state={}", encode_query(state));
    if let Some(fragment) = fragment {
        out.push('#');
        out.push_str(fragment);
    }
    out
}

fn link_key(screen: &str, state: &str) -> String {
    if state == "default" {
        screen.to_string()
    } else {
        format!("{screen}@{state}")
    }
}

pub fn resolve_device_link(
    links: &BTreeMap<String, String>,
    screen: &str,
    state: &str,
) -> Option<String> {
    if let Some(link) = links.get(&format!("{screen}@{state}")) {
        return Some(link.clone());
    }
    let base = links.get(screen)?;
    Some(if state == "default" {
        base.clone()
    } else {
        link_with_state(base, state)
    })
}

fn text_of(adb: &dyn AdbExec, serial: &str, args: &[&str]) -> Result<String> {
    let bytes = adb.run(Some(serial), args, STEP_TIMEOUT)?;
    Ok(String::from_utf8_lossy(&bytes).trim().to_string())
}

fn labelled<'a>(text: &'a str, label: &str) -> Option<&'a str> {
    text.lines()
        .find_map(|line| line.trim().strip_prefix(label))
        .map(str::trim)
}

fn parse_size(text: &str) -> Option<(i64, i64)> {
    let (width, height) = text.split_once('x')?;
    let width = width.trim().parse::<i64>().ok()?;
    let height = height.trim().parse::<i64>().ok()?;
    (width > 0 && height > 0).then_some((width, height))
}

pub fn read_screen_size(adb: &dyn AdbExec, serial: &str) -> Result<(i64, i64)> {
    let text = text_of(adb, serial, &["shell", "wm", "size"])?;
    labelled(&text, "Override size:")
        .and_then(parse_size)
        .or_else(|| labelled(&text, "Physical size:").and_then(parse_size))
        .ok_or_else(|| {
            failed(format!(
                "cannot read the screen size from wm size: {text:?}"
            ))
            .with_hint("check that the phone is unlocked and answers `adb shell wm size`")
        })
}

pub fn read_density(adb: &dyn AdbExec, serial: &str) -> Result<f64> {
    let text = text_of(adb, serial, &["shell", "wm", "density"])?;
    let parse = |label: &str| {
        labelled(&text, label)
            .and_then(|value| value.parse::<f64>().ok())
            .filter(|dpi| dpi.is_finite() && *dpi > 0.0)
    };
    parse("Override density:")
        .or_else(|| parse("Physical density:"))
        .map(|dpi| dpi / 160.0)
        .ok_or_else(|| {
            failed(format!(
                "cannot read the screen density from wm density: {text:?}"
            ))
            .with_hint("check that the phone is unlocked and answers `adb shell wm density`")
        })
}

fn read_framework(adb: &dyn AdbExec, serial: &str) -> Option<String> {
    let prop = |name: &str| {
        text_of(adb, serial, &["shell", "getprop", name])
            .ok()
            .filter(|value| !value.is_empty())
    };
    let release = prop("ro.build.version.release")?;
    Some(match prop("ro.build.version.sdk") {
        Some(sdk) => format!("Android {release} (API {sdk})"),
        None => format!("Android {release}"),
    })
}

fn read_font_scale(adb: &dyn AdbExec, serial: &str, warnings: &mut Vec<String>) -> f64 {
    match text_of(
        adb,
        serial,
        &["shell", "settings", "get", "system", "font_scale"],
    ) {
        Ok(text) if text.is_empty() || text == "null" => 1.0,
        Ok(text) => match text.parse::<f64>() {
            Ok(scale) if scale.is_finite() && scale > 0.0 => scale,
            _ => {
                warnings.push(format!("could not read the font scale {text:?}; assumed 1"));
                1.0
            }
        },
        Err(error) => {
            warnings.push(format!(
                "could not read the font scale ({}); assumed 1",
                error.message
            ));
            1.0
        }
    }
}

fn read_night_mode(adb: &dyn AdbExec, serial: &str, warnings: &mut Vec<String>) -> bool {
    match text_of(adb, serial, &["shell", "cmd", "uimode", "night"]) {
        Ok(text) if text.contains("Night mode:") => {
            if text.contains("Night mode: yes") {
                return true;
            }
            if let Some(value @ ("auto" | "custom")) = labelled(&text, "Night mode:") {
                warnings.push(format!(
                    "night mode is scheduled ({value}); pass --mode dark on compare if the phone is dark now"
                ));
            }
            false
        }
        Ok(text) => {
            warnings.push(format!(
                "could not read the night mode {text:?}; assumed off"
            ));
            false
        }
        Err(error) => {
            warnings.push(format!(
                "could not read the night mode ({}); assumed off",
                error.message
            ));
            false
        }
    }
}

fn open_link(
    adb: &dyn AdbExec,
    serial: &str,
    link: &str,
    timing: &Timing,
    clock: &dyn Clock,
) -> Result<()> {
    let quoted = shell_quote(link);
    let output = adb.run(
        Some(serial),
        &[
            "shell",
            "am",
            "start",
            "-W",
            "-a",
            "android.intent.action.VIEW",
            "-d",
            &quoted,
        ],
        STEP_TIMEOUT,
    )?;
    let text = String::from_utf8_lossy(&output);
    if let Some(line) = text
        .lines()
        .map(str::trim)
        .find(|line| line.starts_with("Error"))
    {
        return Err(failed(format!(
            "adb shell am start did not open {link}: {line}"
        ))
        .with_hint(
            "check that the app is installed on the phone and that its manifest handles this link",
        ));
    }
    clock.sleep(timing.settle);
    Ok(())
}

fn focus_lines(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .filter(|line| line.contains("mCurrentFocus="))
        .collect::<Vec<_>>()
        .join("\n")
}

const SYSTEM_SURFACES: [&str; 4] = ["NotificationShade", "Keyguard", "StatusBar", "null"];
const SYSTEM_ACTIVITIES: [&str; 2] = ["ResolverActivity", "ChooserActivity"];

fn focused_window(window: &str) -> Option<String> {
    window.lines().find_map(|line| {
        let rest = line.split_once("mCurrentFocus=")?.1.trim();
        if rest == "null" {
            return Some("null".to_string());
        }
        let inner = rest.strip_prefix("Window{")?;
        let inner = inner.strip_suffix('}').unwrap_or(inner);
        let tokens: Vec<&str> = inner.split_whitespace().collect();
        (tokens.len() >= 3).then(|| tokens[2..].join(" "))
    })
}

fn is_system_surface(name: &str) -> bool {
    SYSTEM_SURFACES.contains(&name)
        || SYSTEM_ACTIVITIES
            .iter()
            .any(|activity| name.ends_with(activity))
}

const HIDDEN_BAR_WARNING: &str = "the status bar was hidden when the screen was read (top inset 0); if the app shows a status bar, capture again once it is visible";

fn limit_text(limit: Duration) -> String {
    if limit.subsec_nanos() == 0 {
        format!("{} s", limit.as_secs())
    } else {
        format!("{:.1} s", limit.as_secs_f64())
    }
}

fn wait_for_idle(
    adb: &dyn AdbExec,
    serial: &str,
    timing: &Timing,
    clock: &dyn Clock,
    warnings: &mut Vec<String>,
) -> String {
    let start = clock.now();
    let mut previous: Option<String> = None;
    let mut latest = String::new();
    for poll in 0..MAX_IDLE_POLLS {
        if poll > 0 {
            clock.sleep(timing.idle_poll);
        }
        let bytes = match adb.run(Some(serial), &["shell", "dumpsys", "window"], STEP_TIMEOUT) {
            Ok(bytes) => bytes,
            Err(error) => {
                warnings.push(format!(
                    "could not read the window state ({}); did not wait for the screen",
                    error.message
                ));
                return String::new();
            }
        };
        latest = String::from_utf8_lossy(&bytes).into_owned();
        let focus = focus_lines(&latest);
        if previous.as_deref() == Some(focus.as_str()) {
            return latest;
        }
        previous = Some(focus);
        if poll >= 1 && clock.now().saturating_duration_since(start) >= timing.idle_max {
            break;
        }
    }
    warnings.push(format!(
        "the screen did not settle within {}; captured it as it was",
        limit_text(timing.idle_max)
    ));
    latest
}

struct Cleanup<'a> {
    adb: &'a dyn AdbExec,
    serial: &'a str,
}

impl Drop for Cleanup<'_> {
    fn drop(&mut self) {
        let _ = self.adb.run(
            Some(self.serial),
            &["shell", "rm", "-f", DEVICE_DUMP_PATH],
            STEP_TIMEOUT,
        );
    }
}

fn dump_once(adb: &dyn AdbExec, serial: &str) -> std::result::Result<Vec<u8>, String> {
    let output = adb
        .run(
            Some(serial),
            &["shell", "uiautomator", "dump", DEVICE_DUMP_PATH],
            DUMP_TIMEOUT,
        )
        .map_err(|error| error.message)?;
    let text = String::from_utf8_lossy(&output);
    if text.contains("ERROR") {
        return Err(text.trim().to_string());
    }
    let xml = adb
        .run(
            Some(serial),
            &["exec-out", "cat", DEVICE_DUMP_PATH],
            DUMP_TIMEOUT,
        )
        .map_err(|error| error.message)?;
    if dump_is_unready(&xml) {
        return Err("the screen was not ready: the hierarchy was empty or still loading".into());
    }
    Ok(xml)
}

fn fetch_dump(
    adb: &dyn AdbExec,
    serial: &str,
    timing: &Timing,
    clock: &dyn Clock,
) -> Result<Vec<u8>> {
    let _cleanup = Cleanup { adb, serial };
    let mut last = String::new();
    for attempt in 0..DUMP_ATTEMPTS {
        if attempt > 0 {
            clock.sleep(timing.retry);
        }
        match dump_once(adb, serial) {
            Ok(xml) => return Ok(xml),
            Err(reason) => last = reason,
        }
    }
    Err(failed(format!(
        "adb shell uiautomator dump failed after {DUMP_ATTEMPTS} attempts: {last}"
    ))
    .with_hint(UNLOCK_HINT))
}

fn png_size(bytes: &[u8]) -> Result<(i64, i64)> {
    let bad = |detail: &str| {
        failed(format!(
            "adb exec-out screencap -p did not return a usable PNG image: {detail}"
        ))
        .with_hint("unlock the phone; some screens block screenshots, and a secure screen cannot be captured")
    };
    if bytes.len() < 24 || bytes[..8] != PNG_SIGNATURE {
        return Err(bad("the output is not a PNG"));
    }
    if &bytes[12..16] != b"IHDR" {
        return Err(bad("the PNG has no header chunk"));
    }
    let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    if width == 0 || height == 0 {
        return Err(bad("the image has no pixels"));
    }
    Ok((i64::from(width), i64::from(height)))
}

fn plausible(insets: &Insets, screen: (i64, i64)) -> bool {
    insets.top + insets.bottom <= screen.1 as f64 && insets.left + insets.right <= screen.0 as f64
}

pub fn capture_device(
    adb: &dyn AdbExec,
    dev: &AdbDevice,
    req: &DeviceCaptureRequest,
) -> Result<DeviceCaptured> {
    capture_device_with_clock(adb, dev, req, &SystemClock)
}

pub fn capture_device_with_clock(
    adb: &dyn AdbExec,
    dev: &AdbDevice,
    req: &DeviceCaptureRequest,
    clock: &dyn Clock,
) -> Result<DeviceCaptured> {
    let link = match (&req.link, req.as_is) {
        (None, false) => {
            return Err(ProtodactylError::new(
                ErrorCode::Usage,
                format!(
                    "no deep link for {}@{}; add capture.device.links or pass --as-is to capture what is on screen now",
                    req.screen, req.state
                ),
            )
            .with_hint(format!(
                "for example protodactyl config set capture.device.links.{}=myapp://{}, with a deep link your app handles that opens the screen",
                link_key(&req.screen, &req.state),
                req.screen
            )));
        }
        (Some(link), false) => Some(link.as_str()),
        (_, true) => None,
    };
    let serial = dev.serial.as_str();
    let mut warnings = Vec::new();

    let wm_size = read_screen_size(adb, serial)?;
    let density = read_density(adb, serial)?;
    let framework_version = read_framework(adb, serial);
    let font_scale = read_font_scale(adb, serial, &mut warnings);
    let night_mode = read_night_mode(adb, serial, &mut warnings);

    if let Some(link) = link {
        open_link(adb, serial, link, &req.timing, clock)?;
    }

    let window = wait_for_idle(adb, serial, &req.timing, clock, &mut warnings);
    let focus = focused_window(&window);
    if let Some(name) = focus.as_deref().filter(|name| is_system_surface(name)) {
        warnings.push(format!(
            "the screen in front is {name}, not an app; unlock the phone and open the app, then capture again"
        ));
    }
    let xml = fetch_dump(adb, serial, &req.timing, clock)?;

    let png = adb.run(Some(serial), &["exec-out", "screencap", "-p"], STEP_TIMEOUT)?;
    let screen = png_size(&png)?;
    if wm_size != screen && (wm_size.1, wm_size.0) != screen {
        warnings.push(format!(
            "screencap is {}x{} px but wm size reports {}x{}; using the image size",
            screen.0, screen.1, wm_size.0, wm_size.1
        ));
    }

    let insets = match read_insets(&window).filter(|insets| plausible(insets, screen)) {
        Some(insets) => insets,
        None => {
            let (insets, warning) = profile_insets(&req.profile, density);
            warnings.push(warning);
            insets
        }
    };

    if insets.top == 0.0 && (status_bar_hidden(&window) || req.profile.status_bar > 0.0) {
        warnings.push(HIDDEN_BAR_WARNING.to_string());
    }

    let parsed = parse_dump(&xml, density, insets, screen)?;
    let source = if serial.starts_with("emulator-") {
        CaptureSource::Emulator
    } else {
        CaptureSource::Device
    };
    let capture = Capture {
        schema: CAPTURE_SCHEMA.to_string(),
        source,
        adapter: Some(AdapterInfo {
            name: DEVICE_ADAPTER_NAME.to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            framework_version,
        }),
        screen: req.screen.clone(),
        state: req.state.clone(),
        device: req.profile.id.clone(),
        viewport: Viewport {
            width: screen.0 as f64 / density,
            height: screen.1 as f64 / density,
            density,
            safe_area: Some(insets.safe_area(density)),
        },
        image: Some(DEVICE_IMAGE_NAME.to_string()),
        system_ui: SystemUi::Cropped,
        elements: parsed.elements,
        device_info: Some(DeviceSettings {
            font_scale,
            night_mode,
            clipped_elements: parsed.clipped.len() as u32,
        }),
    };
    Ok(DeviceCaptured {
        capture,
        png,
        warnings,
        window: focus,
    })
}
