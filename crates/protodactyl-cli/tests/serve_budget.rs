mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpStream};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

use common::copy_dir;
use serde_json::Value;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

const LIMIT_MB: f64 = 150.0;
const IDLE_SECONDS: u64 = 10;

fn release_binary() -> PathBuf {
    if let Ok(path) = std::env::var("PROTODACTYL_BIN") {
        return PathBuf::from(path);
    }
    let name = if cfg!(windows) {
        "protodactyl.exe"
    } else {
        "protodactyl"
    };
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/release")
        .join(name)
}

fn open_socket(port: u16, token: &str) -> TcpStream {
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    write!(
        stream,
        "GET /ws HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\nOrigin: http://127.0.0.1:{port}\r\nx-protodactyl-token: {token}\r\n\r\n"
    )
    .unwrap();
    let mut seen = Vec::new();
    let mut byte = [0u8; 1];
    while !seen.ends_with(b"\r\n\r\n") {
        stream.read_exact(&mut byte).unwrap();
        seen.push(byte[0]);
    }
    let head = String::from_utf8_lossy(&seen);
    assert!(head.starts_with("HTTP/1.1 101"), "{head}");
    let mut frame = [0u8; 2];
    stream.read_exact(&mut frame).unwrap();
    assert_eq!(frame[0] & 0x0f, 1, "expected a text frame");
    let mut payload = vec![0u8; usize::from(frame[1] & 0x7f)];
    stream.read_exact(&mut payload).unwrap();
    let hello: Value = serde_json::from_slice(&payload).unwrap();
    assert_eq!(hello["type"], "hello");
    stream
}

#[test]
#[ignore = "needs the release binary: cargo build --release -p protodactyl-cli (or PROTODACTYL_BIN)"]
fn idle_memory_under_150mb() {
    let binary = release_binary();
    assert!(binary.exists(), "release binary not found at {binary:?}");
    let project = tempfile::tempdir().unwrap();
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/large");
    copy_dir(&fixtures, project.path());

    let mut child = Command::new(&binary)
        .arg("--json")
        .arg("serve")
        .arg("--no-open")
        .arg("--project")
        .arg(project.path())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut line = String::new();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    reader.read_line(&mut line).unwrap();
    let drain = std::thread::spawn(move || {
        let mut sink = Vec::new();
        let _ = reader.read_to_end(&mut sink);
    });
    let value: Value = serde_json::from_str(&line).unwrap_or_else(|_| panic!("bad line {line:?}"));
    let port = value["data"]["port"].as_u64().unwrap() as u16;
    let token = value["data"]["url"]
        .as_str()
        .unwrap()
        .split("?t=")
        .nth(1)
        .unwrap()
        .to_string();

    let socket = open_socket(port, &token);
    std::thread::sleep(Duration::from_secs(IDLE_SECONDS));

    let pid = Pid::from_u32(child.id());
    let mut system = System::new();
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid]),
        true,
        ProcessRefreshKind::nothing().with_memory(),
    );
    let bytes = system.process(pid).map(|process| process.memory());
    drop(socket);
    let _ = child.kill();
    let _ = child.wait();
    let _ = drain.join();
    let megabytes = bytes.expect("process visible") as f64 / (1024.0 * 1024.0);
    println!("idle_memory_under_150mb measured {megabytes:.1} MB");
    assert!(megabytes < LIMIT_MB, "idle memory {megabytes:.1} MB");
}
