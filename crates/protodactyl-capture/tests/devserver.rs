use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use protodactyl_capture::devserver::{DevServer, process_env};
use protodactyl_model::ErrorCode;

fn tree_script(pidfile: &Path) -> String {
    #[cfg(windows)]
    {
        let file = pidfile.display();
        format!(
            "@echo off\r\npowershell -NoProfile -Command \"$p = Start-Process -PassThru -WindowStyle Hidden ping -ArgumentList '-n','1000','127.0.0.1'; $p.Id | Set-Content -Encoding ascii '{file}'; Wait-Process -Id $p.Id\"\r\n"
        )
    }
    #[cfg(not(windows))]
    {
        format!(
            "#!/bin/sh\nsleep 1000 &\necho $! > \"{}\"\nwait\n",
            pidfile.display()
        )
    }
}

fn orphaning_script(pidfile: &Path) -> String {
    #[cfg(windows)]
    {
        let file = pidfile.display();
        format!(
            "@echo off\r\npowershell -NoProfile -Command \"$p = Start-Process -PassThru -WindowStyle Hidden ping -ArgumentList '-n','1000','127.0.0.1'; $p.Id | Set-Content -Encoding ascii '{file}'\"\r\nexit /b 1\r\n"
        )
    }
    #[cfg(not(windows))]
    {
        format!(
            "#!/bin/sh\nsleep 1000 &\necho $! > \"{}\"\nexit 1\n",
            pidfile.display()
        )
    }
}

fn fake_npx(dir: &Path, body: &str) {
    #[cfg(windows)]
    let name = "npx.cmd";
    #[cfg(not(windows))]
    let name = "npx";
    let path = dir.join(name);
    {
        let mut file = std::fs::File::create(&path).unwrap();
        file.write_all(body.as_bytes()).unwrap();
        file.sync_all().unwrap();
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

fn read_grandchild(pidfile: &Path) -> u32 {
    for _ in 0..300 {
        if let Ok(text) = std::fs::read_to_string(pidfile)
            && let Ok(pid) = text.trim().parse::<u32>()
        {
            return pid;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("the fake npx never recorded a grandchild pid");
}

fn env_with_path(dir: &Path) -> BTreeMap<String, String> {
    let mut env = process_env();
    let existing = env
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("path"))
        .map(|(k, v)| (k.clone(), v.clone()));
    let mut paths = vec![dir.to_path_buf()];
    if let Some((key, value)) = existing {
        env.remove(&key);
        paths.extend(std::env::split_paths(&value));
    }
    env.insert(
        "PATH".to_string(),
        std::env::join_paths(paths)
            .unwrap()
            .to_string_lossy()
            .into_owned(),
    );
    env
}

fn pid_is_gone(pid: u32, image: &str) -> bool {
    #[cfg(windows)]
    {
        let out = Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"])
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout).to_lowercase();
        let wanted = format!("\"{}\",\"{pid}\"", image.to_lowercase());
        !text.contains(&wanted)
    }
    #[cfg(not(windows))]
    {
        let _ = image;
        !Command::new("kill")
            .args(["-0", &pid.to_string()])
            .status()
            .unwrap()
            .success()
    }
}

fn wait_gone(pid: u32, image: &str) -> bool {
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    let mut pause = Duration::from_millis(50);
    while std::time::Instant::now() < deadline {
        if pid_is_gone(pid, image) {
            return true;
        }
        std::thread::sleep(pause);
        pause = (pause * 2).min(Duration::from_millis(500));
    }
    false
}

const LEADER_IMAGE: &str = if cfg!(windows) { "cmd.exe" } else { "sh" };
const GRANDCHILD_IMAGE: &str = if cfg!(windows) { "PING.EXE" } else { "sleep" };

#[test]
fn dev_server_timeout_kills_process() {
    let bin = tempfile::tempdir().unwrap();
    let pidfile = bin.path().join("grandchild.pid");
    fake_npx(bin.path(), &tree_script(&pidfile));
    let app = tempfile::tempdir().unwrap();
    let port = {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let err = DevServer::start_with(
        app.path(),
        port,
        Duration::from_secs(20),
        &env_with_path(bin.path()),
    )
    .expect_err("start must fail");
    assert_eq!(err.code, ErrorCode::CaptureFailed);
    assert_eq!(
        err.hint.as_deref(),
        Some("start the dev server yourself and pass --url")
    );
    let details = err.details.expect("details");
    assert!(details["log"].is_string(), "{details}");
    let pid = details["pid"].as_u64().expect("pid in details") as u32;
    assert!(
        wait_gone(pid, LEADER_IMAGE),
        "leader {pid} is still running"
    );
    let grandchild = read_grandchild(&pidfile);
    assert!(
        wait_gone(grandchild, GRANDCHILD_IMAGE),
        "grandchild {grandchild} is still running"
    );
}

#[test]
fn dev_server_that_answers_200_passes_and_drop_kills_it() {
    let bin = tempfile::tempdir().unwrap();
    let pidfile = bin.path().join("grandchild.pid");
    fake_npx(bin.path(), &tree_script(&pidfile));
    let app = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    listener.set_nonblocking(true).unwrap();
    let handle = std::thread::spawn(move || {
        while !flag.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    stream.set_nonblocking(false).unwrap();
                    stream
                        .set_read_timeout(Some(Duration::from_millis(500)))
                        .unwrap();
                    let mut buf = [0u8; 1024];
                    let _ = stream.read(&mut buf);
                    let _ = stream.write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
                    );
                }
                Err(_) => std::thread::sleep(Duration::from_millis(20)),
            }
        }
    });
    let server = DevServer::start_with(
        app.path(),
        port,
        Duration::from_secs(20),
        &env_with_path(bin.path()),
    )
    .unwrap();
    let pid = server.pid();
    assert_eq!(server.base_url(), format!("http://127.0.0.1:{port}"));
    assert!(!pid_is_gone(pid, LEADER_IMAGE));
    let grandchild = read_grandchild(&pidfile);
    assert!(!pid_is_gone(grandchild, GRANDCHILD_IMAGE));
    drop(server);
    assert!(wait_gone(pid, LEADER_IMAGE), "leader {pid} survived drop");
    assert!(
        wait_gone(grandchild, GRANDCHILD_IMAGE),
        "grandchild {grandchild} survived drop"
    );
    stop.store(true, Ordering::SeqCst);
    handle.join().unwrap();
}

#[test]
fn missing_npx_is_capture_failed_with_hint() {
    let empty = tempfile::tempdir().unwrap();
    let mut env = BTreeMap::new();
    env.insert(
        "PATH".to_string(),
        empty.path().to_string_lossy().into_owned(),
    );
    let app = tempfile::tempdir().unwrap();
    let err = DevServer::start_with(app.path(), 8081, Duration::from_secs(1), &env)
        .err()
        .unwrap();
    assert_eq!(err.code, ErrorCode::CaptureFailed);
    assert!(err.hint.unwrap().contains("Node"));
}

#[cfg(windows)]
#[test]
fn leader_that_exits_early_does_not_leave_its_descendants_running() {
    let bin = tempfile::tempdir().unwrap();
    let pidfile = bin.path().join("grandchild.pid");
    fake_npx(bin.path(), &orphaning_script(&pidfile));
    let app = tempfile::tempdir().unwrap();
    let port = {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let result = DevServer::start_with(
        app.path(),
        port,
        Duration::from_secs(30),
        &env_with_path(bin.path()),
    );
    let err = result.expect_err("start must fail");
    assert_eq!(err.code, ErrorCode::CaptureFailed);
    let grandchild = read_grandchild(&pidfile);
    assert!(
        wait_gone(grandchild, GRANDCHILD_IMAGE),
        "grandchild {grandchild} outlived its dead leader"
    );
}
