mod common;

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use common::{copy_dir, protodactyl};
use serde_json::{Value, json};

const SKIP_DIRS: [&str; 4] = ["node_modules", "dist", ".expo", ".protodactyl"];

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn copy_filtered(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        if SKIP_DIRS.iter().any(|s| name == *s) {
            continue;
        }
        let target = to.join(&name);
        if entry.file_type().unwrap().is_dir() {
            copy_filtered(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn copy_node_modules(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        let target = to.join(&name);
        let kind = entry.file_type().unwrap();
        if kind.is_symlink() {
            #[cfg(unix)]
            {
                let link = std::fs::read_link(entry.path()).unwrap();
                std::os::unix::fs::symlink(link, &target).unwrap();
                continue;
            }
            #[cfg(not(unix))]
            {
                match std::fs::metadata(entry.path()) {
                    Ok(meta) if meta.is_dir() => copy_node_modules(&entry.path(), &target),
                    Ok(_) => {
                        std::fs::copy(entry.path(), &target).unwrap();
                    }
                    Err(_) => {}
                }
                continue;
            }
        }
        if kind.is_dir() {
            if name == "@protodactyl" {
                continue;
            }
            copy_node_modules(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

fn read_json(path: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

fn write_json(path: &Path, value: &Value) {
    let mut text = serde_json::to_string_pretty(value).unwrap();
    text.push('\n');
    std::fs::write(path, text).unwrap();
}

fn clear_screens(app: &Path) {
    let screens = app.join("design/screens");
    for entry in std::fs::read_dir(&screens).unwrap() {
        std::fs::remove_file(entry.unwrap().path()).unwrap();
    }
    assert_eq!(std::fs::read_dir(&screens).unwrap().count(), 0);
    write_json(
        &app.join("design/flows.json"),
        &json!({"schema": "protodactyl/1", "links": []}),
    );
}

fn run_json(dir: &Path, args: &[&str]) -> (Option<i32>, Value) {
    let output = protodactyl(dir)
        .timeout(Duration::from_secs(600))
        .args(args)
        .arg("--json")
        .output()
        .unwrap();
    let value = serde_json::from_slice(&output.stdout).unwrap_or_else(|e| {
        panic!(
            "{args:?}: {e}\n{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    });
    (output.status.code(), value)
}

fn assert_valid(dir: &Path) {
    let (code, value) = run_json(dir, &["validate"]);
    assert_eq!(code, Some(0), "{value:#}");
    let errors: Vec<&Value> = value["data"]["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["severity"] == "error")
        .collect();
    assert!(errors.is_empty(), "validate errors: {errors:#?}");
}

fn assert_clean_rows(value: &Value, expected: &[&str]) {
    let rows = value["data"]["reports"].as_array().unwrap();
    let mut names: Vec<&str> = rows.iter().map(|r| r["screen"].as_str().unwrap()).collect();
    names.sort_unstable();
    let mut want = expected.to_vec();
    want.sort_unstable();
    assert_eq!(names, want, "{value:#}");
    for row in rows {
        assert_eq!(row["status"], "ok", "{row}");
        assert_eq!(row["summary"]["errors"], 0, "{row}");
        assert_eq!(row["summary"]["pass"], true, "{row}");
    }
    assert_eq!(value["data"]["summary"]["errored"], 0, "{value:#}");
}

fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" => "application/javascript",
        "css" => "text/css",
        "json" => "application/json",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "svg" => "image/svg+xml",
        "ttf" => "font/ttf",
        "ico" => "image/x-icon",
        "map" => "application/json",
        _ => "application/octet-stream",
    }
}

fn percent_decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(v) = u8::from_str_radix(&raw[i + 1..i + 3], 16)
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn resolve(root: &Path, request: &str) -> Option<PathBuf> {
    let path = request.split(['?', '#']).next().unwrap_or("/");
    let decoded = percent_decode(path);
    let mut rel = PathBuf::new();
    for part in decoded.split('/').filter(|p| !p.is_empty() && *p != ".") {
        if part == ".." || part.contains(['\\', ':', '\0']) {
            return None;
        }
        rel.push(part);
    }
    let canonical_root = root.canonicalize().ok()?;
    let inside = |p: PathBuf| {
        let real = p.canonicalize().ok()?;
        real.starts_with(&canonical_root).then_some(real)
    };
    if !rel.as_os_str().is_empty() {
        let exact = root.join(&rel);
        if exact.is_file() {
            return inside(exact);
        }
        let mut html = exact.into_os_string();
        html.push(".html");
        let html = PathBuf::from(html);
        if html.is_file() {
            return inside(html);
        }
    }
    inside(root.join("index.html"))
}

#[test]
fn resolve_refuses_paths_outside_the_root() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("dist");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("index.html"), "x").unwrap();
    std::fs::write(root.join("app.js"), "x").unwrap();
    std::fs::write(dir.path().join("secret"), "x").unwrap();
    for bad in [
        "/..%5C..%5Csecret",
        "/C:/Windows/win.ini",
        "/../x",
        "/..%2Fsecret",
    ] {
        assert!(resolve(&root, bad).is_none(), "{bad}");
    }
    let ok = resolve(&root, "/app.js?v=1").unwrap();
    assert_eq!(ok, root.join("app.js").canonicalize().unwrap());
    let fallback = resolve(&root, "/home").unwrap();
    assert_eq!(fallback, root.join("index.html").canonicalize().unwrap());
}

fn handle(mut stream: TcpStream, root: &Path) {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 2048];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    }
    let head = String::from_utf8_lossy(&buf).into_owned();
    let mut parts = head.lines().next().unwrap_or("").split(' ');
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("/");
    let Some(file) = resolve(root, target) else {
        let _ = stream
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return;
    };
    let body = std::fs::read(&file).unwrap_or_default();
    let header = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        content_type(&file),
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    if method != "HEAD" {
        let _ = stream.write_all(&body);
    }
}

fn serve(root: PathBuf) -> String {
    let port = std::env::var("PROTODACTYL_E2E_PORT").unwrap_or_else(|_| "0".to_string());
    let listener = TcpListener::bind(format!("127.0.0.1:{port}")).unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let root = root.clone();
            std::thread::spawn(move || handle(stream, &root));
        }
    });
    format!("http://127.0.0.1:{}", addr.port())
}

fn npx(app: &Path, args: &[&str]) {
    let mut command = if cfg!(windows) {
        let mut c = Command::new("cmd");
        c.args(["/c", "npx", "--no-install"]);
        c
    } else {
        let mut c = Command::new("npx");
        c.arg("--no-install");
        c
    };
    let out_path = app.parent().unwrap().join("npx.out");
    let err_path = app.parent().unwrap().join("npx.err");
    let mut child = command
        .args(args)
        .current_dir(app)
        .env("EXPO_NO_TELEMETRY", "1")
        .env("EXPO_PUBLIC_PROTODACTYL", "1")
        .env("CI", "1")
        .stdin(Stdio::null())
        .stdout(std::fs::File::create(&out_path).unwrap())
        .stderr(std::fs::File::create(&err_path).unwrap())
        .spawn()
        .unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(900);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break Some(status);
        }
        if std::time::Instant::now() > deadline {
            if cfg!(windows) {
                let _ = Command::new("taskkill")
                    .args(["/T", "/F", "/PID", &child.id().to_string()])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(500));
    };
    let logs = format!(
        "{}\n{}",
        std::fs::read_to_string(&out_path).unwrap_or_default(),
        std::fs::read_to_string(&err_path).unwrap_or_default()
    );
    let status = status.unwrap_or_else(|| panic!("npx {args:?} timed out after 900 s\n{logs}"));
    assert!(status.success(), "npx {args:?} failed\n{logs}");
}

fn link_dir(link: &Path, target: &Path) {
    std::fs::create_dir_all(link.parent().unwrap()).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
    #[cfg(windows)]
    {
        let status = Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(link.to_string_lossy().replace('/', "\\"))
            .arg(target.to_string_lossy().replace('/', "\\"))
            .stdout(Stdio::null())
            .status()
            .unwrap();
        assert!(status.success(), "mklink failed");
    }
}

fn expo_workspace(work: &Path) -> PathBuf {
    let source = repo().join("examples/expo");
    assert!(
        source.join("node_modules/.bin").is_dir(),
        "run npm ci in examples/expo first"
    );
    assert!(
        repo().join("adapters/react-native/dist").is_dir(),
        "build adapters/react-native first"
    );
    let app = work.join("examples/expo");
    copy_filtered(&source, &app);
    let adapter = work.join("adapters/react-native");
    copy_filtered(&repo().join("adapters/react-native"), &adapter);
    copy_dir(
        &repo().join("adapters/react-native/dist"),
        &adapter.join("dist"),
    );
    copy_node_modules(&source.join("node_modules"), &app.join("node_modules"));
    link_dir(
        &app.join("node_modules/@protodactyl/react-native"),
        &adapter,
    );
    app
}

fn reset_expo_project(app: &Path) {
    clear_screens(app);
    let manifest_path = app.join("design/protodactyl.json");
    let mut manifest = read_json(&manifest_path);
    manifest["capture"]["rn"]["routes"] = json!({});
    write_json(&manifest_path, &manifest);
}

#[test]
#[ignore]
fn expo_import_all_round_trips() {
    let work = tempfile::tempdir().unwrap();
    let app = expo_workspace(work.path());
    reset_expo_project(&app);
    npx(&app, &["expo", "export", "--platform", "web"]);
    let url = serve(app.join("dist"));

    let (code, imported) = run_json(
        &app,
        &["import", "rn", "--all", "--tokens", "match", "--url", &url],
    );
    assert_eq!(code, Some(0), "{imported:#}");
    let data = &imported["data"];
    let mut screens: Vec<&str> = data["imported"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    screens.sort_unstable();
    assert_eq!(screens, ["home", "index"], "{imported:#}");
    assert!(
        data["skipped"].as_array().unwrap().is_empty(),
        "{imported:#}"
    );
    assert_eq!(data["routes"]["index"], "/");
    assert_eq!(data["routes"]["home"], "/home");
    for screen in ["index", "home"] {
        assert!(app.join(format!("design/screens/{screen}.json")).is_file());
    }
    let home = read_json(&app.join("design/screens/home.json"));
    assert!(count_nodes(&home["root"]) > 1, "{home:#}");
    let manifest = read_json(&app.join("design/protodactyl.json"));
    assert_eq!(manifest["capture"]["rn"]["routes"]["index"], "/");
    assert_eq!(manifest["capture"]["rn"]["routes"]["home"], "/home");

    assert_valid(&app);

    let (code, clean) = run_json(&app, &["compare", "--all", "--target", "rn", "--url", &url]);
    assert_eq!(code, Some(0), "{clean:#}");
    assert_clean_rows(&clean, &["home", "index"]);

    let patch = repo().join("examples/expo/e2e/inject-bug.patch");
    let status = Command::new("git")
        .arg("apply")
        .arg(&patch)
        .current_dir(&app)
        .status()
        .unwrap();
    assert!(status.success(), "git apply failed");
    npx(&app, &["expo", "export", "--platform", "web"]);

    let (code, bug) = run_json(&app, &["compare", "index", "--target", "rn", "--url", &url]);
    assert_eq!(code, Some(3), "{bug:#}");
    let findings = bug["data"]["findings"].as_array().unwrap();
    let submit = findings
        .iter()
        .find(|f| f["node"] == "submit" && f["severity"] == "error")
        .unwrap_or_else(|| panic!("no submit error in {findings:#?}"));
    assert_eq!(submit["kind"], "size", "{submit}");
    assert_eq!(submit["delta"]["h"], -4, "{submit}");
    assert_eq!(submit["expected"]["h"], 48, "{submit}");
    assert_eq!(submit["actual"]["h"], 44, "{submit}");
}

fn file_url(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let mut encoded = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"/:-._~".contains(&byte) {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    if encoded.starts_with('/') {
        format!("file://{encoded}")
    } else {
        format!("file:///{encoded}")
    }
}

fn count_nodes(node: &Value) -> usize {
    1 + node["children"]
        .as_array()
        .map_or(0, |c| c.iter().map(count_nodes).sum())
}

#[test]
#[ignore]
fn web_import_round_trips() {
    let work = tempfile::tempdir().unwrap();
    let app = work.path().join("web");
    copy_dir(&repo().join("examples/web"), &app);
    clear_screens(&app);
    let manifest_path = app.join("design/protodactyl.json");
    let mut manifest = read_json(&manifest_path);
    manifest["capture"]["web"] = json!({});
    write_json(&manifest_path, &manifest);

    let url = file_url(&app.join("index.html"));
    let (code, imported) = run_json(
        &app,
        &["import", "web", "login", "--tokens", "match", "--url", &url],
    );
    assert_eq!(code, Some(0), "{imported:#}");
    assert!(app.join("design/screens/login.json").is_file());
    let manifest = read_json(&manifest_path);
    assert_eq!(manifest["capture"]["web"]["login"], "index.html");

    assert_valid(&app);

    let (code, clean) = run_json(&app, &["compare", "login", "--target", "web"]);
    assert_eq!(code, Some(0), "{clean:#}");
    assert_eq!(clean["data"]["status"], "ok", "{clean:#}");
    assert_eq!(clean["data"]["summary"]["errors"], 0, "{clean:#}");
    assert_eq!(clean["data"]["summary"]["pass"], true, "{clean:#}");

    let styles = app.join("styles.css");
    let css = std::fs::read_to_string(&styles).unwrap();
    assert_eq!(css.matches("padding: var(--space-lg);").count(), 1);
    std::fs::write(
        &styles,
        css.replace("padding: var(--space-lg);", "padding: 32px;"),
    )
    .unwrap();

    let (code, bug) = run_json(&app, &["compare", "login", "--target", "web"]);
    assert_eq!(code, Some(3), "{bug:#}");
    let findings = bug["data"]["findings"].as_array().unwrap();
    assert!(
        findings
            .iter()
            .any(|f| f["node"] == "root" && f["severity"] == "error" && f["kind"] == "spacing"),
        "{findings:#?}"
    );
}
