use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use protodactyl_model::{
    Capture, CaptureSource, DeviceProfile, ErrorCode, ProtodactylError, Result,
};

use crate::chrome::Browser;
use crate::devserver::{kill_tree, log_tail, npx_program, resolve_npx, spawn_logged};
use crate::web::{DEFAULT_TIMEOUT, WebCapture, build_capture};

pub const ID_ATTR: &str = "data-testid";
pub const ADAPTER_NAME: &str = "protodactyl-rn-web";
pub const STRUCTURAL_TIMEOUT: Duration = Duration::from_secs(180);
pub const STRUCTURAL_NOTE: &str = "structural capture: presence, text and declared styles only";

pub fn capture_rn_web(
    browser: &Browser,
    url: &str,
    screen: &str,
    state: &str,
    device: &DeviceProfile,
) -> Result<WebCapture> {
    let (elements, png) = browser.capture_page(url, device, ID_ATTR, DEFAULT_TIMEOUT)?;
    let mut capture = build_capture(screen, state, device, elements);
    capture.source = CaptureSource::RnWeb;
    if let Some(adapter) = capture.adapter.as_mut() {
        adapter.name = ADAPTER_NAME.to_string();
    }
    Ok(WebCapture { capture, png })
}

pub struct StructuralRun<'a> {
    pub app_root: &'a Path,
    pub test_file: String,
    pub screen: &'a str,
    pub state: &'a str,
    pub device: &'a DeviceProfile,
    pub out: PathBuf,
    pub timeout: Duration,
}

pub fn viewport_text(device: &DeviceProfile) -> String {
    format!(
        "{}x{}@{}",
        number(device.width),
        number(device.height),
        number(device.density)
    )
}

fn number(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

pub fn run_structural(run: &StructuralRun, env: &BTreeMap<String, String>) -> Result<Capture> {
    let npx = resolve_npx(env)?;
    if run.out.exists() {
        std::fs::remove_file(&run.out).map_err(|e| {
            ProtodactylError::new(
                ErrorCode::CaptureFailed,
                format!("{}: cannot replace the old capture: {e}", run.out.display()),
            )
        })?;
    }
    if let Some(parent) = run.out.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            ProtodactylError::new(
                ErrorCode::CaptureFailed,
                format!("{}: cannot create capture directory: {e}", parent.display()),
            )
        })?;
    }
    let extra = [
        ("PROTODACTYL_SCREEN", run.screen.to_string()),
        ("PROTODACTYL_STATE", run.state.to_string()),
        ("PROTODACTYL_DEVICE", run.device.id.clone()),
        ("PROTODACTYL_OUT", run.out.to_string_lossy().into_owned()),
        ("PROTODACTYL_VIEWPORT", viewport_text(run.device)),
        ("EXPO_NO_TELEMETRY", "1".to_string()),
    ];
    let mut logged = spawn_logged(&npx, &["jest", &run.test_file], run.app_root, env, &extra)?;
    let hint = format!(
        "run {} jest {} in the app folder to see the failure",
        npx_program(),
        run.test_file
    );
    let deadline = Instant::now() + run.timeout;
    let status = loop {
        match logged.child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(e) => {
                kill_tree(&mut logged.child);
                return Err(ProtodactylError::new(
                    ErrorCode::CaptureFailed,
                    format!("cannot wait for jest: {e}"),
                ));
            }
        }
        if Instant::now() >= deadline {
            kill_tree(&mut logged.child);
            let log = log_tail(&mut logged.log);
            return Err(ProtodactylError::new(
                ErrorCode::CaptureFailed,
                format!("jest did not finish within {} s", run.timeout.as_secs_f64()),
            )
            .with_hint(hint)
            .with_details(serde_json::json!({"log": log})));
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let log = log_tail(&mut logged.log);
    if !status.success() {
        return Err(ProtodactylError::new(
            ErrorCode::CaptureFailed,
            format!("jest failed for {} ({status})", run.test_file),
        )
        .with_hint(hint)
        .with_details(serde_json::json!({"log": log})));
    }
    if !run.out.is_file() {
        return Err(ProtodactylError::new(
            ErrorCode::CaptureFailed,
            format!("jest passed but wrote no capture to {}", run.out.display()),
        )
        .with_hint("check that the test calls captureStructure with PROTODACTYL_OUT")
        .with_details(serde_json::json!({"log": log})));
    }
    Capture::load(&run.out)
}
