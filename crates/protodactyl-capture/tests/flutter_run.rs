use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use protodactyl_capture::devserver::process_env;
use protodactyl_capture::flutter::{FlutterRun, resolve_flutter, run_flutter};
use protodactyl_model::{DeviceProfile, ErrorCode, builtin_devices};

const HINT: &str = "install Flutter and make sure flutter is on PATH, or set PROTODACTYL_FLUTTER";

fn device() -> DeviceProfile {
    builtin_devices()
        .into_iter()
        .find(|d| d.id == "pixel-8")
        .unwrap()
}

fn fake(dir: &Path, name: &str, body_windows: &str, body_unix: &str) -> PathBuf {
    let path = dir.join(name);
    let body = if cfg!(windows) {
        body_windows
    } else {
        body_unix
    };
    std::fs::write(&path, body).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    path
}

fn program() -> &'static str {
    if cfg!(windows) { "fake.bat" } else { "fake" }
}

fn env_with(flutter: &Path) -> BTreeMap<String, String> {
    let mut env = process_env();
    env.insert(
        "PROTODACTYL_FLUTTER".to_string(),
        flutter.to_string_lossy().into_owned(),
    );
    env
}

fn run_for<'a>(app: &'a Path, out: &Path, device: &'a DeviceProfile, secs: u64) -> FlutterRun<'a> {
    FlutterRun {
        app_root: app,
        test_file: "test/protodactyl/home_protodactyl_test.dart".to_string(),
        screen: "home",
        state: "default",
        device,
        out_dir: out.to_path_buf(),
        timeout: Duration::from_secs(secs),
    }
}

fn prepare() -> (tempfile::TempDir, PathBuf) {
    let app = tempfile::tempdir().unwrap();
    let test = app.path().join("test/protodactyl");
    std::fs::create_dir_all(&test).unwrap();
    std::fs::write(test.join("home_protodactyl_test.dart"), "void main() {}\n").unwrap();
    let out = app
        .path()
        .join("design/.protodactyl/captures/flutter/home@default");
    (app, out)
}

#[test]
fn timeout_kills_the_process_and_fails_the_capture() {
    let (app, out) = prepare();
    let bin = tempfile::tempdir().unwrap();
    let slow = fake(
        bin.path(),
        program(),
        "@echo off\r\necho starting\r\nping -n 60 127.0.0.1 >nul\r\n",
        "#!/bin/sh\necho starting\nsleep 60\n",
    );
    let device = device();
    let started = Instant::now();
    let error = run_flutter(&run_for(app.path(), &out, &device, 2), &env_with(&slow)).unwrap_err();
    assert!(started.elapsed() < Duration::from_secs(30));
    assert_eq!(error.code, ErrorCode::CaptureFailed);
    assert!(
        error.message.contains("did not finish"),
        "{}",
        error.message
    );
    let details = error.details.unwrap();
    assert!(details["log"].as_str().unwrap().contains("starting"));
}

#[test]
fn quick_run_is_not_a_timeout() {
    let (app, out) = prepare();
    let bin = tempfile::tempdir().unwrap();
    let quick = fake(
        bin.path(),
        program(),
        "@echo off\r\necho done\r\nexit /b 1\r\n",
        "#!/bin/sh\necho done\nexit 1\n",
    );
    let device = device();
    let error =
        run_flutter(&run_for(app.path(), &out, &device, 30), &env_with(&quick)).unwrap_err();
    assert!(
        !error.message.contains("did not finish"),
        "{}",
        error.message
    );
}

#[test]
fn missing_override_does_not_fall_through_to_path() {
    let bin = tempfile::tempdir().unwrap();
    let name = if cfg!(windows) {
        "flutter.bat"
    } else {
        "flutter"
    };
    fake(bin.path(), name, "@echo off\r\n", "#!/bin/sh\n");
    let mut env = BTreeMap::new();
    env.insert(
        "PATH".to_string(),
        bin.path().to_string_lossy().into_owned(),
    );
    assert_eq!(resolve_flutter(&env).unwrap(), bin.path().join(name));
    env.insert(
        "PROTODACTYL_FLUTTER".to_string(),
        bin.path().join("nope").to_string_lossy().into_owned(),
    );
    let error = resolve_flutter(&env).unwrap_err();
    assert_eq!(error.code, ErrorCode::CaptureFailed);
    assert_eq!(error.hint.as_deref(), Some(HINT));
}

#[test]
fn empty_path_is_capture_failed_with_the_hint() {
    let env = BTreeMap::new();
    let error = resolve_flutter(&env).unwrap_err();
    assert_eq!(error.code, ErrorCode::CaptureFailed);
    assert_eq!(error.hint.as_deref(), Some(HINT));
}

#[cfg(windows)]
#[test]
fn windows_override_without_extension_uses_the_sibling_bat() {
    let bin = tempfile::tempdir().unwrap();
    std::fs::write(bin.path().join("flutter"), "#!/bin/sh\n").unwrap();
    std::fs::write(bin.path().join("flutter.bat"), "@echo off\r\n").unwrap();
    let mut env = BTreeMap::new();
    env.insert(
        "PROTODACTYL_FLUTTER".to_string(),
        bin.path().join("flutter").to_string_lossy().into_owned(),
    );
    assert_eq!(
        resolve_flutter(&env).unwrap(),
        bin.path().join("flutter.bat")
    );
}

#[cfg(windows)]
fn path_env(dir: &Path, pathext: Option<&str>) -> BTreeMap<String, String> {
    let mut env = BTreeMap::new();
    env.insert("PATH".to_string(), dir.to_string_lossy().into_owned());
    if let Some(pathext) = pathext {
        env.insert("PATHEXT".to_string(), pathext.to_string());
    }
    env
}

#[cfg(windows)]
#[test]
fn windows_path_lookup_finds_a_cmd_shim() {
    let bin = tempfile::tempdir().unwrap();
    std::fs::write(bin.path().join("flutter.cmd"), "@echo off\r\n").unwrap();
    assert_eq!(
        resolve_flutter(&path_env(bin.path(), None)).unwrap(),
        bin.path().join("flutter.cmd")
    );
    let empty = tempfile::tempdir().unwrap();
    assert!(resolve_flutter(&path_env(empty.path(), None)).is_err());
}

#[cfg(windows)]
#[test]
fn windows_path_lookup_follows_pathext_order() {
    let bin = tempfile::tempdir().unwrap();
    std::fs::write(bin.path().join("flutter.bat"), "@echo off\r\n").unwrap();
    std::fs::write(bin.path().join("flutter.cmd"), "@echo off\r\n").unwrap();
    assert_eq!(
        resolve_flutter(&path_env(bin.path(), Some(".COM;.EXE;.BAT;.CMD"))).unwrap(),
        bin.path().join("flutter.bat")
    );
    assert_eq!(
        resolve_flutter(&path_env(bin.path(), Some(".CMD;.BAT"))).unwrap(),
        bin.path().join("flutter.cmd")
    );
    std::fs::write(bin.path().join("flutter.exe"), "x").unwrap();
    assert_eq!(
        resolve_flutter(&path_env(bin.path(), Some(".VBS;.EXE;.BAT"))).unwrap(),
        bin.path().join("flutter.exe")
    );
}

#[cfg(windows)]
#[test]
fn windows_cmd_shim_is_spawned_by_run_flutter() {
    let (app, out) = prepare();
    let bin = tempfile::tempdir().unwrap();
    let shim = bin.path().join("flutter.cmd");
    std::fs::write(&shim, "@echo off\r\necho from cmd\r\nexit /b 3\r\n").unwrap();
    let device = device();
    let error = run_flutter(&run_for(app.path(), &out, &device, 30), &env_with(&shim)).unwrap_err();
    assert_eq!(error.code, ErrorCode::CaptureFailed);
    let log = error.details.as_ref().unwrap()["log"].to_string();
    assert!(log.contains("from cmd"), "{log}");
}
