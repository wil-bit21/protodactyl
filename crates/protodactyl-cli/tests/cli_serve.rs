mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::Path;
use std::process::{Child, Command, Stdio};

use common::{copy_fixture, protodactyl};
use serde_json::Value;

struct Served {
    child: Child,
    port: u16,
    token: String,
    url: String,
}

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn serve_command(dir: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_protodactyl"));
    command
        .current_dir(dir)
        .arg("--json")
        .arg("serve")
        .arg("--no-open")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    command
}

fn start(dir: &Path, args: &[&str]) -> Served {
    let mut child = serve_command(dir, args).spawn().unwrap();
    let stdout = child.stdout.take().unwrap();
    let mut guard = Served {
        child,
        port: 0,
        token: String::new(),
        url: String::new(),
    };
    let mut line = String::new();
    BufReader::new(stdout).read_line(&mut line).unwrap();
    let value: Value = serde_json::from_str(&line).unwrap_or_else(|_| panic!("bad line {line:?}"));
    assert_eq!(value["ok"], true, "{line}");
    guard.url = value["data"]["url"].as_str().unwrap().to_string();
    guard.port = value["data"]["port"].as_u64().unwrap() as u16;
    guard.token = guard.url.split("?t=").nth(1).unwrap().to_string();
    guard
}

fn get(port: u16, path: &str, token: &str) -> (u16, String) {
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
    stream
        .set_read_timeout(Some(std::time::Duration::from_secs(10)))
        .unwrap();
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nx-protodactyl-token: {token}\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut raw = String::new();
    let _ = stream.read_to_string(&mut raw);
    let status = raw
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse().ok())
        .unwrap_or(0);
    let body = raw.split("\r\n\r\n").nth(1).unwrap_or_default().to_string();
    (status, body)
}

fn make_report(dir: &Path, name: &str) {
    let folder = dir.join("design/.protodactyl/reports").join(name);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("report.html"), "x").unwrap();
}

const REPORT: &str = "20261211T080000Z-login@default-web";

#[test]
fn serve_prints_url_and_answers() {
    let d = copy_fixture("compare");
    let served = start(d.path(), &["--port", "0"]);
    assert!(
        served
            .url
            .starts_with(&format!("http://127.0.0.1:{}/", served.port))
    );
    let (status, body) = get(served.port, "/api/project", &served.token);
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("projectRev"));
    let (status, _) = get(served.port, "/api/project", "wrong");
    assert_ne!(status, 200);
    let info: Value = serde_json::from_slice(
        &std::fs::read(d.path().join("design/.protodactyl/serve.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(info["port"], served.port);
    assert_eq!(info["token"], served.token);
    assert!(info["pid"].as_u64().unwrap() > 0);
}

#[test]
fn human_mode_prints_serving_line() {
    let d = copy_fixture("compare");
    let mut child = Command::new(env!("CARGO_BIN_EXE_protodactyl"))
        .current_dir(d.path())
        .args(["serve", "--no-open", "--port", "0"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let stdout = child.stdout.take().unwrap();
    let _guard = Served {
        child,
        port: 0,
        token: String::new(),
        url: String::new(),
    };
    let mut line = String::new();
    BufReader::new(stdout).read_line(&mut line).unwrap();
    assert!(line.starts_with("serving "), "{line}");
    assert!(line.contains(" at http://127.0.0.1:"), "{line}");
    assert!(line.contains("?t="), "{line}");
}

#[test]
fn busy_port_picks_next() {
    let d = copy_fixture("compare");
    let mut held = Vec::new();
    for port in 4600..=4699u16 {
        if let Ok(listener) = TcpListener::bind((Ipv4Addr::LOCALHOST, port)) {
            held.push((port, listener));
            break;
        }
    }
    let (first, _listener) = held.pop().expect("a free port in 4600..=4699");
    let served = start(d.path(), &[]);
    assert!((4600..=4699).contains(&served.port), "{}", served.port);
    assert!(served.port > first, "{} vs {first}", served.port);
}

#[test]
fn explicit_busy_port_is_usage() {
    let d = copy_fixture("compare");
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port().to_string();
    let output = protodactyl(d.path())
        .args(["--json", "serve", "--no-open", "--port", &port])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["ok"], false);
    assert_eq!(value["error"]["code"], "USAGE");
    assert!(value["error"]["message"].as_str().unwrap().contains(&port));
}

#[test]
fn open_and_no_open_together_is_usage() {
    let d = copy_fixture("compare");
    let output = protodactyl(d.path())
        .args(["--json", "serve", "--open", "--no-open", "--port", "0"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["error"]["code"], "USAGE");
}

#[test]
fn report_open_uses_running_server() {
    let d = copy_fixture("compare");
    make_report(d.path(), REPORT);
    let served = start(d.path(), &["--port", "0"]);
    let output = protodactyl(d.path())
        .args(["report", "open", "--no-open"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    let expected = format!("{}#/compare/{REPORT}", served.url);
    assert_eq!(String::from_utf8(output.stdout).unwrap().trim(), expected);
    let output = protodactyl(d.path())
        .args(["--json", "report", "open", REPORT, "--no-open"])
        .output()
        .unwrap();
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["data"]["url"], expected);
}

#[test]
fn report_open_rejects_a_folder_that_is_not_a_report_name_when_serving() {
    let d = copy_fixture("compare");
    make_report(d.path(), "plain");
    let _served = start(d.path(), &["--port", "0"]);
    let output = protodactyl(d.path())
        .args(["--json", "report", "open", "plain", "--no-open"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["error"]["code"], "USAGE");
}

#[test]
fn stale_serve_json_falls_back_to_the_report_file() {
    let d = copy_fixture("compare");
    make_report(d.path(), REPORT);
    {
        let served = start(d.path(), &["--port", "0"]);
        assert!(d.path().join("design/.protodactyl/serve.json").is_file());
        drop(served);
    }
    assert!(d.path().join("design/.protodactyl/serve.json").is_file());
    let output = protodactyl(d.path())
        .args(["report", "open", "--no-open"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.trim().ends_with("report.html"), "{text}");
}

#[test]
fn foreign_listener_with_a_stale_token_is_not_a_server() {
    let d = copy_fixture("compare");
    make_report(d.path(), REPORT);
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    std::fs::write(
        d.path().join("design/.protodactyl/serve.json"),
        format!("{{\"pid\":1,\"port\":{port},\"token\":\"abc\"}}"),
    )
    .unwrap();
    let output = protodactyl(d.path())
        .args(["report", "open", "--no-open"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.trim().ends_with("report.html"), "{text}");
}

#[test]
fn report_open_refuses_summary_folders_when_serving() {
    let d = copy_fixture("compare");
    make_report(d.path(), "20261211T080000Z-all-web");
    let _served = start(d.path(), &["--port", "0"]);
    let output = protodactyl(d.path())
        .args([
            "--json",
            "report",
            "open",
            "20261211T080000Z-all-web",
            "--no-open",
        ])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["error"]["code"], "USAGE");
    assert!(
        value["error"]["message"]
            .as_str()
            .unwrap()
            .contains("summary")
    );
}

fn wait_for_project_body(port: u16, token: &str, needle: &str) -> bool {
    for _ in 0..80 {
        let (status, body) = get(port, "/api/project", token);
        if status == 200 && body.contains(needle) {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(125));
    }
    false
}

#[test]
fn a_relative_project_folder_is_watched() {
    let parent = tempfile::tempdir().unwrap();
    common::copy_dir(&common::fixture_path("basic"), &parent.path().join("proj"));
    let served = start(parent.path(), &["--port", "0", "--project", "proj"]);
    let edit = |args: &[&str]| {
        let output = protodactyl(parent.path())
            .args(args)
            .args(["--project", "proj", "--json"])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(0), "{output:?}");
    };
    edit(&["node", "set", "login/title", "text=Edited live"]);
    assert!(wait_for_project_body(
        served.port,
        &served.token,
        "Edited live"
    ));
    edit(&["token", "set", "color.primary", "#123456"]);
    assert!(wait_for_project_body(served.port, &served.token, "#123456"));
}
