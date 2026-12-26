use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use protodactyl_model::{Capture, DeviceProfile, ErrorCode, ProtodactylError, Result};
use serde_json::{Value, json};

use crate::devserver::{kill_tree, log_head_tail, path_value, spawn_logged};

pub const FLUTTER_TIMEOUT: Duration = Duration::from_secs(15 * 60);
pub const FLUTTER_HINT: &str =
    "install Flutter and make sure flutter is on PATH, or set PROTODACTYL_FLUTTER";
pub const DEFINES_FILE: &str = "defines.json";
pub const LOG_HEAD: usize = 30;
pub const LOG_TAIL: usize = 30;

const OUTPUT_FILES: [&str; 7] = [
    "screen.png",
    "capture.json",
    "capture-error.json",
    DEFINES_FILE,
    "screen.png.tmp",
    "capture.json.tmp",
    "capture-error.json.tmp",
];

pub struct FlutterRun<'a> {
    pub app_root: &'a Path,
    pub test_file: String,
    pub screen: &'a str,
    pub state: &'a str,
    pub device: &'a DeviceProfile,
    pub out_dir: PathBuf,
    pub timeout: Duration,
}

pub fn flutter_program() -> &'static str {
    if cfg!(windows) {
        "flutter.bat"
    } else {
        "flutter"
    }
}

pub(crate) fn failed(message: impl Into<String>) -> ProtodactylError {
    ProtodactylError::new(ErrorCode::CaptureFailed, message)
}

fn not_found(message: impl Into<String>) -> ProtodactylError {
    failed(message).with_hint(FLUTTER_HINT)
}

const WINDOWS_LAUNCHERS: [&str; 3] = ["bat", "cmd", "exe"];

fn pathext_order(env: &BTreeMap<String, String>) -> Vec<String> {
    let given = env
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case("PATHEXT"))
        .map(|(_, value)| value.as_str())
        .filter(|value| !value.trim().is_empty())
        .unwrap_or(".COM;.EXE;.BAT;.CMD");
    given
        .split(';')
        .map(|ext| ext.trim().trim_start_matches('.').to_ascii_lowercase())
        .filter(|ext| WINDOWS_LAUNCHERS.contains(&ext.as_str()))
        .collect()
}

pub(crate) fn with_launcher(path: &Path, env: &BTreeMap<String, String>) -> Option<PathBuf> {
    if !cfg!(windows) || path.extension().is_some() {
        return None;
    }
    for ext in pathext_order(env) {
        let mut name = path.as_os_str().to_os_string();
        name.push(format!(".{ext}"));
        let sibling = PathBuf::from(name);
        if sibling.is_file() {
            return Some(sibling);
        }
    }
    None
}

pub fn resolve_flutter(env: &BTreeMap<String, String>) -> Result<PathBuf> {
    let given = env
        .iter()
        .find(|(key, _)| key.as_str() == "PROTODACTYL_FLUTTER")
        .map(|(_, value)| value.as_str())
        .filter(|value| !value.trim().is_empty());
    if let Some(given) = given {
        let path = PathBuf::from(given);
        if let Some(launcher) = with_launcher(&path, env) {
            return Ok(launcher);
        }
        if path.is_file() {
            return Ok(path);
        }
        return Err(not_found(format!(
            "PROTODACTYL_FLUTTER points at {given}, which is not a file"
        )));
    }
    let program = flutter_program();
    if let Some(path) = path_value(env) {
        for dir in std::env::split_paths(path) {
            if cfg!(windows) {
                if let Some(found) = with_launcher(&dir.join("flutter"), env) {
                    return Ok(found);
                }
            } else {
                let candidate = dir.join(program);
                if candidate.is_file() {
                    return Ok(candidate);
                }
            }
        }
    }
    Err(not_found(format!("{program} was not found on PATH")))
}

pub(crate) fn plain(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    match text.strip_prefix("//?/") {
        Some(rest) if !rest.starts_with("UNC/") => rest.to_string(),
        _ => text,
    }
}

pub(crate) fn clear_outputs(dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir).map_err(|e| {
        failed(format!(
            "{}: cannot create capture directory: {e}",
            dir.display()
        ))
    })?;
    for name in OUTPUT_FILES {
        let path = dir.join(name);
        match std::fs::remove_file(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                return Err(failed(format!(
                    "{}: cannot remove the old capture output: {e}",
                    path.display()
                )));
            }
        }
    }
    Ok(())
}

fn device_json(device: &DeviceProfile) -> String {
    let value = serde_json::to_value(device).unwrap_or(Value::Null);
    json!({
        "id": value["id"],
        "width": value["width"],
        "height": value["height"],
        "density": value["density"],
        "platform": value["platform"],
    })
    .to_string()
}

pub(crate) fn error_file(dir: &Path, hint: &str) -> Option<ProtodactylError> {
    let bytes = std::fs::read(dir.join("capture-error.json")).ok()?;
    let value: Value = serde_json::from_slice(&bytes).ok()?;
    let message = value.get("message")?.as_str()?.to_string();
    let text = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let own_hint = text("hint");
    let hint = if own_hint.trim().is_empty() {
        hint.to_string()
    } else {
        own_hint
    };
    Some(
        failed(message)
            .with_hint(hint)
            .with_details(json!({"code": text("code"), "summary": text("summary")})),
    )
}

pub fn run_flutter(run: &FlutterRun, env: &BTreeMap<String, String>) -> Result<Capture> {
    let flutter = resolve_flutter(env)?;
    if !run.app_root.join(&run.test_file).is_file() {
        return Err(ProtodactylError::new(
            ErrorCode::Usage,
            format!("{} does not exist", run.test_file),
        )
        .with_hint(format!("run protodactyl scaffold flutter {}", run.screen)));
    }
    let out_dir = std::path::absolute(&run.out_dir).unwrap_or_else(|_| run.out_dir.clone());
    clear_outputs(&out_dir)?;
    let defines_path = out_dir.join(DEFINES_FILE);
    let defines = json!({
        "PROTODACTYL_SCREEN": run.screen,
        "PROTODACTYL_STATE": run.state,
        "PROTODACTYL_OUT": plain(&out_dir),
        "PROTODACTYL_DEVICE_JSON": device_json(run.device),
    });
    std::fs::write(&defines_path, defines.to_string()).map_err(|e| {
        failed(format!(
            "{}: cannot write the defines file: {e}",
            defines_path.display()
        ))
    })?;
    let defines_arg = format!("--dart-define-from-file={}", plain(&defines_path));
    let args = [
        "test",
        run.test_file.as_str(),
        "--suppress-analytics",
        defines_arg.as_str(),
        "--reporter",
        "expanded",
    ];
    let extra = [("FLUTTER_SUPPRESS_ANALYTICS", "true".to_string())];
    let mut logged = spawn_logged(&flutter, &args, run.app_root, env, &extra)?;
    let hint = format!(
        "run flutter test {} --dart-define-from-file={} in the app folder to see the failure",
        run.test_file,
        plain(&defines_path)
    );
    let deadline = Instant::now() + run.timeout;
    let status = loop {
        match logged.child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(e) => {
                kill_tree(&mut logged.child);
                return Err(failed(format!("cannot wait for flutter test: {e}")));
            }
        }
        if Instant::now() >= deadline {
            kill_tree(&mut logged.child);
            let log = log_head_tail(&mut logged.log, LOG_HEAD, LOG_TAIL);
            return Err(failed(format!(
                "flutter test did not finish within {} s",
                run.timeout.as_secs_f64()
            ))
            .with_hint(hint)
            .with_details(json!({"log": log})));
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    if !status.success() {
        if let Some(error) = error_file(&out_dir, &hint) {
            return Err(error);
        }
        let log = log_head_tail(&mut logged.log, LOG_HEAD, LOG_TAIL);
        return Err(failed(format!(
            "flutter test failed for {} ({status})",
            run.test_file
        ))
        .with_hint(hint)
        .with_details(json!({"log": log})));
    }
    let capture_path = out_dir.join("capture.json");
    if !capture_path.is_file() {
        let log = log_head_tail(&mut logged.log, LOG_HEAD, LOG_TAIL);
        return Err(failed(format!(
            "flutter test passed but wrote no capture to {}",
            capture_path.display()
        ))
        .with_hint(
            "check that the test calls protodactylCapture and that PROTODACTYL_OUT is writable",
        )
        .with_details(json!({"log": log})));
    }
    let capture = Capture::load(&capture_path)?;
    if let Some(image) = &capture.image
        && !out_dir.join(image).is_file()
    {
        return Err(failed(format!(
            "flutter test wrote no image {image} to {}",
            out_dir.display()
        ))
        .with_hint(hint));
    }
    let _ = std::fs::remove_file(&defines_path);
    Ok(capture)
}
