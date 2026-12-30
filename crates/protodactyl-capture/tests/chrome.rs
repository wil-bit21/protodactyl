use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::time::Duration;

use protodactyl_capture::{Browser, find_browser, find_browser_from_process, find_browser_with};
use protodactyl_model::{DeviceProfile, ErrorCode, Platform};

fn device(width: f64, height: f64, density: f64) -> DeviceProfile {
    DeviceProfile {
        id: "test".into(),
        width,
        height,
        density,
        platform: Platform::Web,
        safe_area: [0.0; 4],
        status_bar: 0.0,
        nav_bar: 0.0,
        frame_radius: None,
        cutout: None,
        nav_style: None,
    }
}

fn page_url() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/page.html");
    let canonical = path.canonicalize().unwrap();
    let text = canonical.to_string_lossy().replace('\\', "/");
    let text = text.trim_start_matches("//?/");
    format!("file:///{}", text.trim_start_matches('/'))
}

fn edge_page_url() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/page_edge.html");
    let canonical = path.canonicalize().unwrap();
    let text = canonical.to_string_lossy().replace('\\', "/");
    let text = text.trim_start_matches("//?/");
    format!("file:///{}", text.trim_start_matches('/'))
}

fn flat_elements(list: &[protodactyl_model::Element], out: &mut Vec<protodactyl_model::Element>) {
    for e in list {
        out.push(e.clone());
        flat_elements(&e.children, out);
    }
}

fn browser() -> Browser {
    let path = find_browser_from_process().expect("a Chrome or Edge executable");
    Browser::launch(&path).unwrap()
}

#[test]
fn no_browser_is_capture_failed() {
    let mut env = BTreeMap::new();
    env.insert(
        "PROTODACTYL_BROWSER".to_string(),
        "Z:/definitely/not/here/chrome.exe".to_string(),
    );
    env.insert(
        "ProgramFiles(x86)".to_string(),
        "C:/Program Files (x86)".to_string(),
    );
    let err = find_browser(&env).unwrap_err();
    assert_eq!(err.code, ErrorCode::CaptureFailed);
    assert!(
        err.message.contains("PROTODACTYL_BROWSER"),
        "{}",
        err.message
    );
}

#[test]
fn nothing_installed_is_capture_failed_with_hint() {
    let err = find_browser_with(&BTreeMap::new(), &|_| false).unwrap_err();
    assert_eq!(err.code, ErrorCode::CaptureFailed);
    assert!(err.hint.unwrap().contains("PROTODACTYL_BROWSER"));
}

#[test]
fn explicit_browser_path_is_used() {
    let exe = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let mut env = BTreeMap::new();
    env.insert(
        "PROTODACTYL_BROWSER".to_string(),
        exe.to_string_lossy().to_string(),
    );
    assert_eq!(find_browser(&env).unwrap(), exe);
}

#[test]
fn candidate_probe_is_injectable() {
    let mut env = BTreeMap::new();
    env.insert(
        "PROTODACTYL_BROWSER".to_string(),
        "/fake/chrome".to_string(),
    );
    let found = find_browser_with(&env, &|p| p == Path::new("/fake/chrome")).unwrap();
    assert_eq!(found, PathBuf::from("/fake/chrome"));
}

#[test]
fn failed_launch_removes_profile_dir() {
    let root = tempfile::tempdir().unwrap();
    let not_a_browser = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let err = Browser::launch_in(&not_a_browser, root.path())
        .err()
        .expect("launch must fail");
    assert_eq!(err.code, ErrorCode::CaptureFailed);
    assert!(err.hint.is_some());
    assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 0);
}

fn process_alive(pid: u32) -> bool {
    if cfg!(windows) {
        let out = std::process::Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"])
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).contains(&format!("\"{pid}\""))
    } else {
        std::process::Command::new("kill")
            .args(["-0", &pid.to_string()])
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap()
            .success()
    }
}

#[test]
#[ignore]
fn drop_kills_browser_and_removes_profile() {
    let root = tempfile::tempdir().unwrap();
    let path = find_browser_from_process().expect("a Chrome or Edge executable");
    let browser = Browser::launch_in(&path, root.path()).unwrap();
    let pid = browser.pid().expect("browser pid");
    let profile = browser.profile_dir().to_path_buf();
    assert!(
        process_alive(pid),
        "positive control: browser should be running"
    );
    assert!(profile.exists());
    drop(browser);
    let mut gone = false;
    for _ in 0..25 {
        if !process_alive(pid) && !profile.exists() {
            gone = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    assert!(
        gone,
        "browser pid {pid} or profile {profile:?} still present"
    );
}

#[test]
#[ignore]
fn connection_refused_is_capture_failed() {
    let port = {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().port()
    };
    let browser = browser();
    let err = browser
        .capture_page(
            &format!("http://127.0.0.1:{port}/"),
            &device(412.0, 915.0, 1.0),
            "data-mock-id",
            Duration::from_secs(30),
        )
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::CaptureFailed);
    assert!(err.message.contains("failed"), "{}", err.message);
    assert!(err.hint.is_some());
}

#[test]
#[ignore]
fn missing_file_page_is_capture_failed() {
    let browser = browser();
    let url = page_url().replace("page.html", "no-such-page.html");
    let err = browser
        .capture_page(
            &url,
            &device(412.0, 915.0, 1.0),
            "data-mock-id",
            Duration::from_secs(30),
        )
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::CaptureFailed);
    assert!(err.hint.is_some());
}

#[test]
#[ignore]
fn collects_tagged_elements_and_styles() {
    let browser = browser();
    let (elements, _) = browser
        .capture_page(
            &page_url(),
            &device(412.0, 915.0, 1.0),
            "data-mock-id",
            Duration::from_secs(30),
        )
        .unwrap();
    fn flat(list: &[protodactyl_model::Element], out: &mut Vec<protodactyl_model::Element>) {
        for e in list {
            out.push(e.clone());
            flat(&e.children, out);
        }
    }
    let mut all = Vec::new();
    flat(&elements, &mut all);
    let ids: Vec<_> = all.iter().filter_map(|e| e.id.clone()).collect();
    assert!(ids.contains(&"title".to_string()), "{ids:?}");
    assert!(ids.contains(&"submit".to_string()), "{ids:?}");
    assert!(ids.contains(&"ghost".to_string()), "{ids:?}");
    let title = all
        .iter()
        .find(|e| e.id.as_deref() == Some("title"))
        .unwrap();
    assert_eq!(title.bounds, Some([24.0, 24.0, 364.0, 32.0]));
    assert_eq!(title.text.as_deref(), Some("Welcome back"));
    assert_eq!(title.style.color.unwrap().to_hex(), "#0F172A");
    assert_eq!(title.style.radius, Some(12.0));
    assert_eq!(title.style.font_family.as_deref(), Some("Arial"));
    assert_eq!(title.style.font_weight, Some(700));
    assert!(title.visible);
    let submit = all
        .iter()
        .find(|e| e.id.as_deref() == Some("submit"))
        .unwrap();
    assert_eq!(submit.native_type, "ElevatedButton");
    assert_eq!(submit.role, "button");
    assert_eq!(submit.style.background.unwrap().to_hex(), "#2563EB");
    assert!(title.style.background.is_none());
    let scrim = all
        .iter()
        .find(|e| e.id.as_deref() == Some("scrim"))
        .unwrap();
    assert_eq!(scrim.style.background.unwrap().to_hex(), "#00000080");
    let ghost = all
        .iter()
        .find(|e| e.id.as_deref() == Some("ghost"))
        .unwrap();
    assert!(!ghost.visible);
}

#[test]
#[ignore]
fn a_moving_page_is_captured_at_rest() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("moving.html");
    std::fs::write(
        &file,
        r#"<!DOCTYPE html><style>
body { margin: 0 }
div { width: 100px; height: 40px; background: #2563EB; position: absolute; left: 0 }
@keyframes in { from { opacity: 0; translate: 0 200px } }
@keyframes away { to { translate: 300px 0 } }
@keyframes turn { to { left: 200px } }
#enter { top: 0; animation: in 5s 3s backwards }
#loop { top: 50px; animation: turn 1s linear infinite }
#held { top: 100px; animation: away 60s forwards }
#asked { top: 150px }
@media (prefers-reduced-motion: no-preference) { #asked { left: 50px } }
</style>
<div data-mock-id="enter" id="enter"></div>
<div data-mock-id="loop" id="loop"></div>
<div data-mock-id="held" id="held"></div>
<div data-mock-id="asked" id="asked"></div>"#,
    )
    .unwrap();
    let path = file.to_string_lossy().replace('\\', "/");
    let (elements, _) = browser()
        .capture_page(
            &format!("file:///{}", path.trim_start_matches('/')),
            &device(412.0, 915.0, 1.0),
            "data-mock-id",
            Duration::from_secs(30),
        )
        .unwrap();
    for (id, bounds) in [
        ("enter", [0.0, 0.0, 100.0, 40.0]),
        ("loop", [0.0, 50.0, 100.0, 40.0]),
        ("held", [300.0, 100.0, 100.0, 40.0]),
        ("asked", [0.0, 150.0, 100.0, 40.0]),
    ] {
        let element = by_id(&elements, id);
        assert_eq!(element.bounds, Some(bounds), "{id}");
        assert!(element.visible, "{id}");
    }
}

#[test]
#[ignore]
fn screenshot_has_device_pixels() {
    let browser = browser();
    let (_, png) = browser
        .capture_page(
            &page_url(),
            &device(412.0, 915.0, 2.625),
            "data-mock-id",
            Duration::from_secs(30),
        )
        .unwrap();
    assert_eq!(&png[..8], &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
    let width = u32::from_be_bytes(png[16..20].try_into().unwrap());
    let height = u32::from_be_bytes(png[20..24].try_into().unwrap());
    assert_eq!((width, height), (1082, 2402));
}

#[test]
#[ignore]
fn slow_page_times_out() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            std::thread::spawn(move || {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let mut buf = [0u8; 2048];
                let n = stream.read(&mut buf).unwrap_or(0);
                let request = String::from_utf8_lossy(&buf[..n]).to_string();
                if request.starts_with("GET /slow.png") {
                    std::thread::sleep(Duration::from_secs(120));
                    return;
                }
                let body = "<html><head><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"></head><body><img src=\"/slow.png\"></body></html>";
                let reply = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(reply.as_bytes());
            });
        }
    });
    let browser = browser();
    let err = browser
        .capture_page(
            &format!("http://127.0.0.1:{port}/"),
            &device(412.0, 915.0, 1.0),
            "data-mock-id",
            Duration::from_secs(1),
        )
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::CaptureFailed);
    assert!(err.message.contains("timed out"), "{}", err.message);
}

#[test]
#[ignore]
fn http_error_status_is_capture_failed() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            std::thread::spawn(move || {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let mut buf = [0u8; 2048];
                let n = stream.read(&mut buf).unwrap_or(0);
                if n == 0 {
                    return;
                }
                let body = "<html><body>missing</body></html>";
                let reply = format!(
                    "HTTP/1.1 404 Not Found\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(reply.as_bytes());
            });
        }
    });
    let browser = browser();
    let err = browser
        .capture_page(
            &format!("http://127.0.0.1:{port}/"),
            &device(412.0, 915.0, 1.0),
            "data-mock-id",
            Duration::from_secs(30),
        )
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::CaptureFailed);
    assert!(err.message.contains("404"), "{}", err.message);
}

fn edge_elements() -> Vec<protodactyl_model::Element> {
    let browser = browser();
    let (elements, _) = browser
        .capture_page(
            &edge_page_url(),
            &device(412.0, 915.0, 1.0),
            "data-mock-id",
            Duration::from_secs(30),
        )
        .unwrap();
    let mut all = Vec::new();
    flat_elements(&elements, &mut all);
    all
}

fn by_id<'a>(all: &'a [protodactyl_model::Element], id: &str) -> &'a protodactyl_model::Element {
    all.iter().find(|e| e.id.as_deref() == Some(id)).unwrap()
}

#[test]
#[ignore]
fn modern_css_colors_are_captured_as_hex() {
    let all = edge_elements();
    for id in ["oklch-box", "p3-box", "named-box"] {
        let color = by_id(&all, id).style.background;
        let color = color.unwrap_or_else(|| panic!("{id} lost its background"));
        assert_eq!(color.a, 255, "{id}");
    }
    assert_eq!(
        by_id(&all, "named-box").style.background.unwrap().to_hex(),
        "#663399"
    );
    assert!(by_id(&all, "p3-box").style.color.is_some());
    assert!(by_id(&all, "clear-box").style.background.is_none());
}

#[test]
#[ignore]
fn inline_untagged_descendants_fold_into_the_text() {
    let all = edge_elements();
    let rich = by_id(&all, "rich");
    assert_eq!(rich.text.as_deref(), Some("Welcome back friend"));
    assert!(rich.children.is_empty(), "{:#?}", rich.children);
}

#[test]
#[ignore]
fn zero_size_wrapper_keeps_its_children_visible() {
    let all = edge_elements();
    let wrapper = by_id(&all, "zero-wrapper");
    assert!(wrapper.visible);
    let inside = by_id(&all, "inside");
    assert!(inside.visible);
    assert!(!by_id(&all, "hidden-wrapper").visible);
    assert!(!by_id(&all, "inner").visible);
}

#[test]
#[ignore]
fn untagged_media_elements_are_kept() {
    let all = edge_elements();
    let untagged = |native: &str| -> Vec<&protodactyl_model::Element> {
        all.iter()
            .filter(|e| e.id.is_none() && e.native_type == native)
            .collect()
    };
    let images = untagged("img");
    assert_eq!(images.len(), 1, "{images:#?}");
    assert_eq!(images[0].role, "image");
    assert_eq!(images[0].bounds.map(|b| (b[2], b[3])), Some((20.0, 20.0)));
    let svgs = untagged("svg");
    assert_eq!(svgs.len(), 1, "{svgs:#?}");
    assert_eq!(svgs[0].role, "image");
    let canvases = untagged("canvas");
    assert_eq!(canvases.len(), 1, "{canvases:#?}");
    assert!(untagged("rect").is_empty());
}
