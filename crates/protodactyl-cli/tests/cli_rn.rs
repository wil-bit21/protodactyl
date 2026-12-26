mod common;

use std::path::Path;

use common::{copy_fixture, json_out, protodactyl};
use protodactyl_model::Capture;
use serde_json::Value;

const FOUR_ENV: [&str; 5] = [
    "PROTODACTYL_SCREEN",
    "PROTODACTYL_STATE",
    "PROTODACTYL_DEVICE",
    "PROTODACTYL_OUT",
    "PROTODACTYL_VIEWPORT",
];

fn write_expo_app(root: &Path, router: bool) {
    std::fs::create_dir_all(root.join("app")).unwrap();
    let deps = if router {
        r#"{"dependencies":{"expo":"58.0.0","expo-router":"6.0.0"}}"#
    } else {
        r#"{"dependencies":{"expo":"58.0.0"}}"#
    };
    std::fs::write(root.join("package.json"), deps).unwrap();
}

fn scaffold(dir: &Path, extra: &[&str]) -> (std::process::Output, Value) {
    let mut args = vec!["scaffold", "rn", "login", "--json"];
    args.extend_from_slice(extra);
    let output = protodactyl(dir).args(args).output().unwrap();
    let v = json_out(&output);
    (output, v)
}

#[test]
fn scaffold_rn_writes_three_files_and_refuses_overwrite() {
    let d = copy_fixture("compare");
    write_expo_app(d.path(), true);
    let (output, v) = scaffold(d.path(), &[]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    let files: Vec<&str> = v["data"]["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f.as_str().unwrap())
        .collect();
    assert_eq!(
        files,
        vec![
            "protodactyl/login.screen.tsx",
            "app/__protodactyl__/login.tsx",
            "protodactyl/login.structural.test.tsx"
        ]
    );
    let screen = std::fs::read_to_string(d.path().join("protodactyl/login.screen.tsx")).unwrap();
    assert!(screen.contains("defineProtodactylScreen"), "{screen}");
    assert!(
        screen.contains(r#"from "@protodactyl/react-native""#),
        "{screen}"
    );
    assert!(screen.contains(r#"from "../app/login""#), "{screen}");
    assert!(screen.contains("default: {}"), "{screen}");
    let route = std::fs::read_to_string(d.path().join("app/__protodactyl__/login.tsx")).unwrap();
    assert!(route.contains("ProtodactylHarnessRoute"), "{route}");
    assert!(
        route.contains(r#"from "../../protodactyl/login.screen""#),
        "{route}"
    );
    let test =
        std::fs::read_to_string(d.path().join("protodactyl/login.structural.test.tsx")).unwrap();
    assert!(test.contains("captureStructure"), "{test}");
    assert!(
        test.contains(r#"from "@protodactyl/react-native/structural""#),
        "{test}"
    );
    assert!(test.contains("await render("), "{test}");
    for name in FOUR_ENV {
        assert!(test.contains(name), "{name} missing in {test}");
    }
    assert!(test.contains("viewport"), "{test}");
    assert!(!test.contains("//"), "{test}");

    let before = std::fs::read(d.path().join("protodactyl/login.screen.tsx")).unwrap();
    std::fs::write(d.path().join("protodactyl/login.screen.tsx"), "mine").unwrap();
    let (output, v) = scaffold(d.path(), &[]);
    assert_eq!(output.status.code(), Some(1), "{v}");
    assert_eq!(v["error"]["code"], "USAGE");
    assert!(v["error"]["hint"].as_str().unwrap().contains("--force"));
    assert_eq!(
        std::fs::read_to_string(d.path().join("protodactyl/login.screen.tsx")).unwrap(),
        "mine"
    );
    let (output, v) = scaffold(d.path(), &["--force", "--component", "../src/Login"]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    let after = std::fs::read(d.path().join("protodactyl/login.screen.tsx")).unwrap();
    assert_ne!(after, before);
    assert!(
        String::from_utf8(after)
            .unwrap()
            .contains(r#"from "../src/Login""#)
    );
}

#[test]
fn scaffold_rn_lists_every_mockup_state() {
    let d = copy_fixture("compare");
    write_expo_app(d.path(), true);
    let output = protodactyl(d.path())
        .args(["state", "add", "login", "error", "--json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", json_out(&output));
    let (output, v) = scaffold(d.path(), &[]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    let screen = std::fs::read_to_string(d.path().join("protodactyl/login.screen.tsx")).unwrap();
    assert!(screen.contains("default: {}"), "{screen}");
    assert!(screen.contains("error: {}"), "{screen}");
}

#[test]
fn scaffold_rn_without_expo_router_is_usage() {
    let d = copy_fixture("compare");
    write_expo_app(d.path(), false);
    let (output, v) = scaffold(d.path(), &[]);
    assert_eq!(output.status.code(), Some(1), "{v}");
    assert_eq!(v["error"]["code"], "USAGE");
    assert!(
        v["error"]["message"]
            .as_str()
            .unwrap()
            .contains("harness mode needs Expo Router; use route mode with --route"),
        "{v}"
    );
    assert!(!d.path().join("protodactyl").exists());
}

#[test]
fn scaffold_rn_without_app_folder_is_usage() {
    let d = copy_fixture("compare");
    std::fs::write(
        d.path().join("package.json"),
        r#"{"dependencies":{"expo-router":"6.0.0"}}"#,
    )
    .unwrap();
    let (output, v) = scaffold(d.path(), &[]);
    assert_eq!(output.status.code(), Some(1), "{v}");
    assert!(!d.path().join("protodactyl").exists());
}

#[cfg(windows)]
const FAKE_NAME: &str = "npx.cmd";
#[cfg(not(windows))]
const FAKE_NAME: &str = "npx";

fn structural_capture_json() -> String {
    r##"{
  "schema": "protodactyl.capture/1",
  "source": "rn-structural",
  "adapter": {"name": "@protodactyl/react-native", "version": "0.1.0"},
  "screen": "login",
  "state": "default",
  "device": "pixel-8",
  "viewport": {"width": 412, "height": 915, "density": 2.625},
  "image": null,
  "systemUi": "excluded",
  "elements": [
    {"id": "root", "nativeType": "View", "role": "none", "bounds": null, "text": null, "style": {}, "styleSource": "exact", "children": [
      {"id": "title", "nativeType": "Text", "role": "none", "bounds": null, "text": "Welcome back", "style": {}, "styleSource": "exact", "children": []}
    ]}
  ]
}
"##
    .to_string()
}

fn install_recording_npx(bin: &Path, record: &Path, source: &Path) {
    #[cfg(windows)]
    let body = format!(
        "@echo off\r\n(\r\necho ARGS=%*\r\necho PROTODACTYL_SCREEN=%PROTODACTYL_SCREEN%\r\necho PROTODACTYL_STATE=%PROTODACTYL_STATE%\r\necho PROTODACTYL_DEVICE=%PROTODACTYL_DEVICE%\r\necho PROTODACTYL_OUT=%PROTODACTYL_OUT%\r\necho PROTODACTYL_VIEWPORT=%PROTODACTYL_VIEWPORT%\r\necho CWD=%CD%\r\necho NOTEL=%EXPO_NO_TELEMETRY%\r\n) > \"{}\"\r\ncopy /Y \"{}\" \"%PROTODACTYL_OUT%\" >nul\r\n",
        record.display(),
        source.display()
    );
    #[cfg(not(windows))]
    let body = format!(
        "#!/bin/sh\n{{\necho \"ARGS=$*\"\necho \"PROTODACTYL_SCREEN=$PROTODACTYL_SCREEN\"\necho \"PROTODACTYL_STATE=$PROTODACTYL_STATE\"\necho \"PROTODACTYL_DEVICE=$PROTODACTYL_DEVICE\"\necho \"PROTODACTYL_OUT=$PROTODACTYL_OUT\"\necho \"PROTODACTYL_VIEWPORT=$PROTODACTYL_VIEWPORT\"\necho \"CWD=$(pwd)\"\necho \"NOTEL=$EXPO_NO_TELEMETRY\"\n}} > \"{}\"\ncp \"{}\" \"$PROTODACTYL_OUT\"\n",
        record.display(),
        source.display()
    );
    let path = bin.join(FAKE_NAME);
    std::fs::write(&path, body).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

fn path_with(bin: &Path) -> std::ffi::OsString {
    let mut paths = vec![bin.to_path_buf()];
    if let Some(existing) = std::env::var_os("PATH") {
        paths.extend(std::env::split_paths(&existing));
    }
    std::env::join_paths(paths).unwrap()
}

#[test]
fn structural_capture_runs_jest_command() {
    let d = copy_fixture("compare");
    let bin = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let source = work.path().join("capture.json");
    std::fs::write(&source, structural_capture_json()).unwrap();
    let record = work.path().join("record.txt");
    install_recording_npx(bin.path(), &record, &source);
    let output = protodactyl(d.path())
        .env("PATH", path_with(bin.path()))
        .args([
            "compare",
            "login",
            "--target",
            "rn",
            "--structural",
            "--json",
        ])
        .output()
        .unwrap();
    let v = json_out(&output);
    assert!(matches!(output.status.code(), Some(0) | Some(3)), "{v}");
    assert_eq!(v["ok"], true, "{v}");
    let notes: Vec<&str> = v["data"]["notes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n.as_str().unwrap())
        .collect();
    let structural: Vec<&&str> = notes
        .iter()
        .filter(|n| n.starts_with("structural capture:"))
        .collect();
    assert_eq!(
        structural,
        vec![&"structural capture: presence, text and declared styles only"],
        "{notes:?}"
    );
    let recorded = std::fs::read_to_string(&record).unwrap();
    assert!(
        recorded.contains("ARGS=jest protodactyl/login.structural.test.tsx"),
        "{recorded}"
    );
    assert!(recorded.contains("PROTODACTYL_SCREEN=login"), "{recorded}");
    assert!(recorded.contains("PROTODACTYL_STATE=default"), "{recorded}");
    assert!(
        recorded.contains("PROTODACTYL_DEVICE=pixel-8"),
        "{recorded}"
    );
    assert!(
        recorded.contains("PROTODACTYL_VIEWPORT=412x915@2.625"),
        "{recorded}"
    );
    assert!(recorded.contains("NOTEL=1"), "{recorded}");
    let out_line = recorded
        .lines()
        .find(|l| l.starts_with("PROTODACTYL_OUT="))
        .unwrap();
    let out = out_line
        .trim_start_matches("PROTODACTYL_OUT=")
        .replace('\\', "/");
    assert!(
        out.ends_with("design/.protodactyl/captures/rn-structural/login@default/capture.json"),
        "{out}"
    );
    let cwd = recorded.lines().find(|l| l.starts_with("CWD=")).unwrap();
    let cwd = cwd.trim_start_matches("CWD=").replace('\\', "/");
    let want = d.path().canonicalize().unwrap();
    let want = want.to_string_lossy().replace('\\', "/");
    assert!(
        want.trim_start_matches("//?/")
            .eq_ignore_ascii_case(cwd.trim_start_matches("//?/")),
        "{cwd} vs {want}"
    );
    let capture = Capture::load(
        &d.path()
            .join("design/.protodactyl/captures/rn-structural/login@default/capture.json"),
    )
    .unwrap();
    assert_eq!(capture.screen, "login");
}

#[test]
fn capture_rn_structural_reports_jest_failure_as_capture_failed() {
    let d = copy_fixture("compare");
    let bin = tempfile::tempdir().unwrap();
    #[cfg(windows)]
    let body = "@echo off\r\necho boom happened\r\nexit /b 1\r\n";
    #[cfg(not(windows))]
    let body = "#!/bin/sh\necho boom happened\nexit 1\n";
    let path = bin.path().join(FAKE_NAME);
    std::fs::write(&path, body).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let output = protodactyl(d.path())
        .env("PATH", path_with(bin.path()))
        .args(["capture", "rn", "login", "--structural", "--json"])
        .output()
        .unwrap();
    let v = json_out(&output);
    assert_eq!(output.status.code(), Some(4), "{v}");
    assert_eq!(v["error"]["code"], "CAPTURE_FAILED");
    assert!(
        v["error"]["details"]["log"]
            .as_str()
            .unwrap()
            .contains("boom happened"),
        "{v}"
    );
}

#[test]
fn compare_rn_url_with_all_is_a_base_url_not_usage() {
    let d = copy_fixture("compare");
    let output = protodactyl(d.path())
        .env("PROTODACTYL_BROWSER", "Z:/definitely/not/here/chrome.exe")
        .args([
            "compare",
            "--all",
            "--target",
            "rn",
            "--url",
            "http://127.0.0.1:1",
            "--json",
        ])
        .output()
        .unwrap();
    let v = json_out(&output);
    assert_eq!(output.status.code(), Some(4), "{v}");
    assert_eq!(v["error"]["code"], "CAPTURE_FAILED", "{v}");
    assert!(
        v["error"]["message"]
            .as_str()
            .unwrap()
            .contains("PROTODACTYL_BROWSER"),
        "{v}"
    );
}

#[test]
fn web_target_rejects_rn_only_flags() {
    let d = copy_fixture("compare");
    let output = protodactyl(d.path())
        .args([
            "compare",
            "login",
            "--target",
            "web",
            "--structural",
            "--json",
        ])
        .output()
        .unwrap();
    let v = json_out(&output);
    assert_eq!(output.status.code(), Some(1), "{v}");
    assert_eq!(v["error"]["code"], "USAGE");
}

fn serve_pages(
    requests: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
) -> (
    u16,
    std::thread::JoinHandle<()>,
    std::sync::Arc<std::sync::atomic::AtomicBool>,
) {
    use std::io::{Read, Write};
    use std::sync::atomic::{AtomicBool, Ordering};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();
    let stop = std::sync::Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let handle = std::thread::spawn(move || {
        let page = "<!doctype html><html><body style=\"margin:0\"><div data-testid=\"root\" style=\"padding:24px\"><div data-testid=\"title\" style=\"font:20px sans-serif\">Welcome back</div></div></body></html>";
        while !flag.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    stream.set_nonblocking(false).unwrap();
                    stream
                        .set_read_timeout(Some(std::time::Duration::from_millis(500)))
                        .unwrap();
                    let mut buf = [0u8; 4096];
                    let n = stream.read(&mut buf).unwrap_or(0);
                    let text = String::from_utf8_lossy(&buf[..n]).to_string();
                    if let Some(line) = text.lines().next() {
                        requests.lock().unwrap().push(line.to_string());
                    }
                    let response = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}",
                        page.len()
                    );
                    let _ = stream.write_all(response.as_bytes());
                }
                Err(_) => std::thread::sleep(std::time::Duration::from_millis(20)),
            }
        }
    });
    (port, handle, stop)
}

#[test]
#[ignore]
fn edge_capture_rn_route_mode_uses_state_query_and_data_testid() {
    use std::sync::atomic::Ordering;
    let d = copy_fixture("compare");
    let added = protodactyl(d.path())
        .args(["state", "add", "login", "error", "--json"])
        .output()
        .unwrap();
    assert_eq!(added.status.code(), Some(0));
    let requests = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let (port, handle, stop) = serve_pages(requests.clone());
    let base = format!("http://127.0.0.1:{port}");
    let output = protodactyl(d.path())
        .args(["capture", "rn", "login@error", "--url", &base, "--json"])
        .output()
        .unwrap();
    let v = json_out(&output);
    stop.store(true, Ordering::SeqCst);
    handle.join().unwrap();
    assert_eq!(output.status.code(), Some(0), "{v}");
    let seen = requests.lock().unwrap().clone();
    assert!(
        seen.iter()
            .any(|l| l.starts_with("GET /login?protodactyl-state=error ")),
        "{seen:?}"
    );
    assert_eq!(
        v["data"]["dir"],
        "design/.protodactyl/captures/rn-web/login@error"
    );
    let capture = Capture::load(
        &d.path()
            .join("design/.protodactyl/captures/rn-web/login@error/capture.json"),
    )
    .unwrap();
    assert_eq!(capture.source, protodactyl_model::CaptureSource::RnWeb);
    assert_eq!(capture.state, "error");
    assert!(
        capture
            .elements
            .iter()
            .any(|e| e.id.as_deref() == Some("root"))
    );
}
