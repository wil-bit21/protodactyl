mod common;

use std::borrow::Cow;
use std::fs;
use std::net::{IpAddr, Ipv4Addr, TcpStream};

use axum::body::Body;
use axum::http::Request;
use common::*;
use protodactyl_model::error::ErrorCode;
use protodactyl_server::security::{
    cookie_name, cookie_value, generate_token, host_allowed, origin_allowed, tokens_match,
};
use protodactyl_server::{AppState, ServerConfig, bind, router};
use serde_json::json;

const HOST: &str = "127.0.0.1:4600";

#[tokio::test]
async fn security_matrix() {
    let app = test_router("basic", "tok");
    assert_eq!(get(&app, "/api/project", HOST, None).await.status(), 403);
    assert_eq!(
        get(&app, "/api/project", "evil.test", Some("tok"))
            .await
            .status(),
        403
    );
    assert_eq!(
        get(&app, "/api/project", HOST, Some("nope")).await.status(),
        403
    );
    assert_eq!(
        get(&app, "/api/project", "localhost:4600", Some("tok"))
            .await
            .status(),
        200
    );
    for p in [
        "/api/files/../protodactyl.json",
        "/api/files/%2e%2e/protodactyl.json",
        "/api/files/C:/Windows/win.ini",
        "/api/files/..%5cprotodactyl.json",
        "/api/files//etc/passwd",
    ] {
        assert_eq!(get(&app, p, HOST, Some("tok")).await.status(), 404, "{p}");
    }
    assert_eq!(
        get(&app, "/api/files/screens/login.json", HOST, Some("tok"))
            .await
            .status(),
        200
    );
}

#[tokio::test]
async fn host_rules() {
    let app = test_router("basic", "tok");
    for host in [
        "127.0.0.1",
        "localhost",
        "[::1]:4600",
        "[::1]",
        "127.0.0.1:4601",
        "evil.test:4600",
        "127.0.0.1.evil.test:4600",
    ] {
        assert_eq!(
            get(&app, "/api/ping", host, Some("tok")).await.status(),
            403,
            "{host}"
        );
    }
    for host in ["LOCALHOST:4600", "127.0.0.1:4600", "LocalHost:4600"] {
        assert_eq!(
            get(&app, "/api/ping", host, Some("tok")).await.status(),
            200,
            "{host}"
        );
    }
    let bare = Request::builder()
        .uri("/api/ping")
        .header("x-protodactyl-token", "tok")
        .body(Body::empty())
        .unwrap();
    assert_eq!(send(&app, bare).await.status(), 403);
    assert!(host_allowed("LocalHost:4600", 4600));
    assert!(!host_allowed("localhost", 4600));
}

#[tokio::test]
async fn start_url_sets_cookie_and_redirects() {
    let app = test_router("basic", "tok");
    let r = get_raw(&app, "/?t=tok", HOST, &[]).await;
    assert_eq!(r.status(), 302);
    let cookie = r.headers()["set-cookie"].to_str().unwrap();
    assert!(cookie.contains("protodactyl_t_4600=tok"));
    assert!(cookie.contains("HttpOnly"));
    assert!(cookie.contains("SameSite=Strict"));
    assert!(cookie.contains("Path=/"));
    assert_eq!(r.headers()["location"], "/");
    assert_eq!(cookie, cookie_value(4600, "tok"));
}

#[tokio::test]
async fn redirect_drops_token_and_never_leaves_origin() {
    let app = test_router("basic", "tok");
    let r = get_raw(&app, "/some/path?a=1&t=tok&b=2", HOST, &[]).await;
    assert_eq!(r.status(), 302);
    assert_eq!(r.headers()["location"], "/some/path?a=1&b=2");
    let r = get_raw(&app, "//evil.test/x?t=tok", HOST, &[]).await;
    assert_eq!(r.status(), 302);
    let location = r.headers()["location"].to_str().unwrap();
    assert!(
        location.starts_with('/') && !location.starts_with("//"),
        "{location}"
    );
    let bad = get_raw(&app, "/?t=wrong", HOST, &[]).await;
    assert_eq!(bad.status(), 403);
    assert!(bad.headers().get("set-cookie").is_none());
    let wrong_host = get_raw(&app, "/?t=tok", "evil.test", &[]).await;
    assert_eq!(wrong_host.status(), 403);
}

#[tokio::test]
async fn cookie_authenticates_requests() {
    let app = test_router("basic", "tok");
    let ok = get_raw(
        &app,
        "/api/ping",
        HOST,
        &[("cookie", "a=b; protodactyl_t_4600=tok")],
    )
    .await;
    assert_eq!(ok.status(), 200);
    let bad = get_raw(
        &app,
        "/api/ping",
        HOST,
        &[("cookie", "protodactyl_t_4600=nope")],
    )
    .await;
    assert_eq!(bad.status(), 403);
}

#[tokio::test]
async fn cookies_are_named_per_port_and_each_server_reads_its_own() {
    assert_eq!(cookie_name(4600), "protodactyl_t_4600");
    let first = router(AppState::new(fixture_root("basic"), "tok-a", 4600));
    let second = router(AppState::new(fixture_root("basic"), "tok-b", 4601));
    let both = "protodactyl_t_4600=tok-a; protodactyl_t_4601=tok-b";
    let a = get_raw(&first, "/api/ping", "127.0.0.1:4600", &[("cookie", both)]).await;
    assert_eq!(a.status(), 200);
    let b = get_raw(&second, "/api/ping", "127.0.0.1:4601", &[("cookie", both)]).await;
    assert_eq!(b.status(), 200);
    let swapped = "protodactyl_t_4600=tok-b; protodactyl_t_4601=tok-a";
    let denied = get_raw(
        &first,
        "/api/ping",
        "127.0.0.1:4600",
        &[("cookie", swapped)],
    )
    .await;
    assert_eq!(denied.status(), 403);
    let legacy = get_raw(
        &first,
        "/api/ping",
        HOST,
        &[("cookie", "protodactyl_t=tok-a")],
    )
    .await;
    assert_eq!(legacy.status(), 403);
}

#[tokio::test]
async fn a_planted_cookie_with_the_same_name_does_not_lock_the_real_one_out() {
    let app = test_router("basic", "tok");
    for header in [
        "protodactyl_t_4600=planted; protodactyl_t_4600=tok",
        "protodactyl_t_4600=tok; protodactyl_t_4600=planted",
    ] {
        let ok = get_raw(&app, "/api/ping", HOST, &[("cookie", header)]).await;
        assert_eq!(ok.status(), 200, "{header}");
    }
    let split = Request::builder()
        .uri("/api/ping")
        .header("host", HOST)
        .header("cookie", "protodactyl_t_4600=planted")
        .header("cookie", "protodactyl_t_4600=tok")
        .body(Body::empty())
        .unwrap();
    assert_eq!(send(&app, split).await.status(), 200);
    let none = get_raw(
        &app,
        "/api/ping",
        HOST,
        &[(
            "cookie",
            "protodactyl_t_4600=planted; protodactyl_t_4600=other",
        )],
    )
    .await;
    assert_eq!(none.status(), 403);
}

#[tokio::test]
async fn security_headers_present() {
    let r = get(
        &test_router("basic", "tok"),
        "/api/project",
        HOST,
        Some("tok"),
    )
    .await;
    let csp = r.headers()["content-security-policy"].to_str().unwrap();
    assert!(csp.contains("default-src 'self'"));
    assert!(csp.contains("frame-ancestors 'none'"));
    assert!(csp.contains("script-src 'self' 'wasm-unsafe-eval'"));
    assert_eq!(r.headers()["cache-control"], "no-store");
    assert_eq!(r.headers()["x-content-type-options"], "nosniff");
    assert_eq!(r.headers()["referrer-policy"], "no-referrer");
    assert_eq!(r.headers()["x-frame-options"], "DENY");
}

#[tokio::test]
async fn headers_on_every_response_kind() {
    let app = test_router("basic", "tok");
    let forbidden = get(&app, "/api/project", HOST, None).await;
    let not_found = get(&app, "/api/files/nope.json", HOST, Some("tok")).await;
    let redirect = get_raw(&app, "/?t=tok", HOST, &[]).await;
    let page = get(&app, "/", HOST, Some("tok")).await;
    for (label, r) in [
        ("403", forbidden),
        ("404", not_found),
        ("302", redirect),
        ("200", page),
    ] {
        assert_eq!(r.headers()["cache-control"], "no-store", "{label}");
        assert_eq!(r.headers()["x-content-type-options"], "nosniff", "{label}");
        assert_eq!(r.headers()["referrer-policy"], "no-referrer", "{label}");
        assert!(
            r.headers().contains_key("content-security-policy"),
            "{label}"
        );
    }
}

#[tokio::test]
async fn origin_rules_for_writes_and_websocket() {
    let app = test_router("basic", "tok");
    let post = |origin: Option<&str>| {
        let mut builder = Request::builder()
            .method("POST")
            .uri("/api/ops")
            .header("host", HOST)
            .header("x-protodactyl-token", "tok");
        if let Some(origin) = origin {
            builder = builder.header("origin", origin);
        }
        builder.body(Body::empty()).unwrap()
    };
    assert_eq!(
        send(&app, post(Some("http://evil.test"))).await.status(),
        403
    );
    assert_eq!(
        send(&app, post(Some("http://127.0.0.1:3000")))
            .await
            .status(),
        403
    );
    assert_ne!(
        send(&app, post(Some("http://127.0.0.1:4600")))
            .await
            .status(),
        403
    );
    assert_ne!(
        send(&app, post(Some("http://localhost:4600")))
            .await
            .status(),
        403
    );
    assert_ne!(send(&app, post(None)).await.status(), 403);
    let ws = |origin: &str| {
        Request::builder()
            .uri("/ws")
            .header("host", HOST)
            .header("x-protodactyl-token", "tok")
            .header("origin", origin)
            .body(Body::empty())
            .unwrap()
    };
    assert_eq!(send(&app, ws("http://evil.test")).await.status(), 403);
    assert_eq!(send(&app, ws("http://localhost:3000")).await.status(), 403);
    assert!(origin_allowed("HTTP://LOCALHOST:4600", 4600));
    assert!(!origin_allowed("http://localhost:4601", 4600));
    let no_token = Request::builder()
        .uri("/ws")
        .header("host", HOST)
        .body(Body::empty())
        .unwrap();
    assert_eq!(send(&app, no_token).await.status(), 403);
}

#[test]
fn token_compare_is_exact_and_length_safe() {
    assert!(tokens_match("abcdef", "abcdef"));
    assert!(!tokens_match("abcdef", "abcdeg"));
    assert!(!tokens_match("abcdef", "abcde"));
    assert!(!tokens_match("abcdef", "abcdefg"));
    assert!(!tokens_match("abcdef", ""));
}

#[test]
fn generated_token_is_64_hex_and_unique() {
    let a = generate_token().unwrap();
    let b = generate_token().unwrap();
    assert_eq!(a.len(), 64);
    assert!(
        a.bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
    );
    assert_ne!(a, b);
}

#[tokio::test]
async fn bind_is_loopback_only_with_fresh_tokens() {
    let cfg = || ServerConfig {
        root: fixture_root("basic"),
        port: Some(0),
        token: None,
        commands: serde_json::Value::Null,
    };
    let first = bind(cfg()).await.unwrap();
    let second = bind(cfg()).await.unwrap();
    assert_eq!(first.addr.ip(), IpAddr::V4(Ipv4Addr::LOCALHOST));
    assert_ne!(first.addr.port(), 0);
    assert_eq!(first.token.len(), 64);
    assert_ne!(first.token, second.token);
    assert_eq!(
        first.url,
        format!("http://127.0.0.1:{}/?t={}", first.addr.port(), first.token)
    );
    assert!(TcpStream::connect((Ipv4Addr::LOCALHOST, first.addr.port())).is_ok());
    let fixed = bind(ServerConfig {
        root: fixture_root("basic"),
        port: Some(0),
        token: Some("fixed".into()),
        commands: serde_json::Value::Null,
    })
    .await
    .unwrap();
    assert_eq!(fixed.token, "fixed");
}

#[tokio::test]
async fn busy_explicit_port_is_usage_error() {
    let held = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = held.local_addr().unwrap().port();
    let error = bind(ServerConfig {
        root: fixture_root("basic"),
        port: Some(port),
        token: None,
        commands: serde_json::Value::Null,
    })
    .await
    .err()
    .unwrap();
    assert_eq!(error.code, ErrorCode::Usage);
    assert!(error.hint.unwrap().contains("--port"));
}

#[tokio::test]
async fn bound_server_serves_over_tcp_and_shuts_down() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let server = bind(ServerConfig {
        root: fixture_root("basic"),
        port: Some(0),
        token: Some("tok".into()),
        commands: serde_json::Value::Null,
    })
    .await
    .unwrap();
    let port = server.addr.port();
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let handle = tokio::spawn(server.run(async move {
        let _ = stopped.await;
    }));
    let mut stream = tokio::net::TcpStream::connect((Ipv4Addr::LOCALHOST, port))
        .await
        .unwrap();
    let request = format!(
        "GET /api/ping HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nx-protodactyl-token: tok\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut out = String::new();
    stream.read_to_string(&mut out).await.unwrap();
    assert!(out.starts_with("HTTP/1.1 200"), "{out}");
    stop.send(()).unwrap();
    handle.await.unwrap().unwrap();
}

#[tokio::test]
async fn files_serve_only_design_with_known_types() {
    let app = test_router("basic", "tok");
    let json = get(&app, "/api/files/screens/login.json", HOST, Some("tok")).await;
    assert_eq!(json.headers()["content-type"], "application/json");
    let encoded = get(&app, "/api/files/screens%2Flogin.json", HOST, Some("tok")).await;
    assert_eq!(encoded.status(), 200);
    for p in [
        "/api/files/screens",
        "/api/files/screens/missing.json",
        "/api/files/screens/login.json.exe",
        "/api/files/screens/",
        "/api/files/CON.json",
        "/api/files/screens/login.json.",
        "/api/files/%zz",
        "/api/files/..",
        "/api/files/.protodactyl/serve.json",
        "/api/files/.protodactyl/captures/a.png",
        "/api/files/.protodactyl/other/a.json",
        "/api/files/.protodactyl/reports/x.tmp",
    ] {
        assert_eq!(get(&app, p, HOST, Some("tok")).await.status(), 404, "{p}");
    }
}

#[tokio::test]
async fn files_serve_data_types_only_and_sandbox_active_content() {
    let dir = project_dir();
    let design = dir.path().join("design");
    for (name, body) in [
        ("evil.html", "<script>alert(1)</script>"),
        ("evil.js", "alert(1)"),
        ("evil.mjs", "alert(1)"),
        ("evil.css", "a{}"),
        ("evil.wasm", "\0asm"),
        ("evil.map", "{}"),
        (
            "art.svg",
            "<svg xmlns='http://www.w3.org/2000/svg'><script>1</script></svg>",
        ),
        ("notes.md", "# notes"),
        ("notes.txt", "notes"),
        ("pic.webp", "RIFF"),
        ("pic.png", "png"),
        ("pic.jpeg", "jpg"),
        ("font.woff", "w"),
        ("font.otf", "o"),
        ("data.json", "{}"),
    ] {
        fs::write(design.join(name), body).unwrap();
    }
    fs::write(
        design.join(".protodactyl/reports/20260101-a/report.html"),
        "<html></html>",
    )
    .unwrap();
    let app = router_for_root(dir.path(), "tok");
    for name in [
        "evil.html",
        "evil.js",
        "evil.mjs",
        "evil.css",
        "evil.wasm",
        "evil.map",
    ] {
        let r = get(&app, &format!("/api/files/{name}"), HOST, Some("tok")).await;
        assert_eq!(r.status(), 404, "{name}");
    }
    let report = get(
        &app,
        "/api/files/.protodactyl/reports/20260101-a/report.html",
        HOST,
        Some("tok"),
    )
    .await;
    assert_eq!(report.status(), 404);
    for name in ["art.svg", "notes.md"] {
        let r = get(&app, &format!("/api/files/{name}"), HOST, Some("tok")).await;
        assert_eq!(r.status(), 200, "{name}");
        assert_eq!(r.headers()["content-security-policy"], "sandbox", "{name}");
        assert_eq!(r.headers()["content-disposition"], "attachment", "{name}");
        assert_eq!(r.headers()["x-content-type-options"], "nosniff", "{name}");
    }
    for name in [
        "notes.txt",
        "pic.webp",
        "pic.png",
        "pic.jpeg",
        "font.woff",
        "font.otf",
        "data.json",
    ] {
        let r = get(&app, &format!("/api/files/{name}"), HOST, Some("tok")).await;
        assert_eq!(r.status(), 200, "{name}");
        assert!(r.headers().get("content-disposition").is_none(), "{name}");
        assert!(
            r.headers()["content-security-policy"]
                .to_str()
                .unwrap()
                .contains("default-src"),
            "{name}"
        );
    }
}

fn project_dir() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let design = dir.path().join("design");
    fs::create_dir_all(design.join(".protodactyl/captures")).unwrap();
    fs::create_dir_all(design.join(".protodactyl/reports/20260101-a")).unwrap();
    fs::create_dir_all(design.join(".protodactyl/imports/20260101-b")).unwrap();
    fs::write(design.join("protodactyl.json"), b"{}").unwrap();
    fs::write(
        design.join(".protodactyl/serve.json"),
        b"{\"token\":\"secret\"}",
    )
    .unwrap();
    fs::write(design.join(".protodactyl/captures/a.png"), b"png").unwrap();
    fs::write(
        design.join(".protodactyl/reports/20260101-a/report.json"),
        b"{}",
    )
    .unwrap();
    fs::write(
        design.join(".protodactyl/reports/20260101-a/diff.png"),
        b"png",
    )
    .unwrap();
    fs::write(
        design.join(".protodactyl/imports/20260101-b/import.json"),
        b"{}",
    )
    .unwrap();
    fs::write(dir.path().join("secret.json"), b"TOPSECRET-OUTSIDE").unwrap();
    dir
}

#[tokio::test]
async fn serve_json_and_captures_are_not_served_but_reports_and_imports_are() {
    let dir = project_dir();
    let app = router_for_root(dir.path(), "tok");
    let status = |p: &'static str| {
        let app = app.clone();
        async move { get(&app, p, HOST, Some("tok")).await.status().as_u16() }
    };
    assert_eq!(status("/api/files/.protodactyl/serve.json").await, 404);
    assert_eq!(status("/api/files/.protodactyl/captures/a.png").await, 404);
    assert_eq!(
        status("/api/files/.protodactyl/reports/20260101-a/report.json").await,
        200
    );
    assert_eq!(
        status("/api/files/.protodactyl/reports/20260101-a/diff.png").await,
        200
    );
    assert_eq!(
        status("/api/files/.protodactyl/imports/20260101-b/import.json").await,
        200
    );
    assert_eq!(status("/api/files/../secret.json").await, 404);
}

#[cfg(unix)]
fn link_dir(target: &std::path::Path, link: &std::path::Path) -> bool {
    std::os::unix::fs::symlink(target, link).is_ok()
}

#[cfg(windows)]
fn link_dir(target: &std::path::Path, link: &std::path::Path) -> bool {
    let script = format!(
        "New-Item -ItemType Junction -Path '{}' -Target '{}' | Out-Null",
        link.display(),
        target.display()
    );
    std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()
        .map(|output| output.status.success())
        .unwrap_or(false)
}

#[tokio::test]
async fn directory_link_cannot_escape_design() {
    let dir = project_dir();
    let outside = dir.path().join("outside");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("leak.json"), b"{\"leak\":true}").unwrap();
    let link = dir.path().join("design/escape");
    if !link_dir(&outside, &link) {
        eprintln!("skipped: cannot create a directory link on this host");
        return;
    }
    let app = router_for_root(dir.path(), "tok");
    assert_eq!(
        get(&app, "/api/files/escape/leak.json", HOST, Some("tok"))
            .await
            .status(),
        404
    );
    let serve_link = dir.path().join("design/alias");
    if link_dir(&dir.path().join("design/.protodactyl"), &serve_link) {
        assert_eq!(
            get(&app, "/api/files/alias/serve.json", HOST, Some("tok"))
                .await
                .status(),
            404
        );
        assert_eq!(
            get(&app, "/api/files/alias/captures/a.png", HOST, Some("tok"))
                .await
                .status(),
            404
        );
    }
}

fn fake_assets(path: &str) -> Option<Cow<'static, [u8]>> {
    match path {
        "index.html" => Some(Cow::Borrowed(b"<html>app</html>")),
        "assets/app.wasm" => Some(Cow::Borrowed(b"\0asm")),
        "assets/app.js" => Some(Cow::Borrowed(b"export{}")),
        _ => None,
    }
}

#[tokio::test]
async fn assets_have_types_and_spa_fallback_only_for_extensionless_paths() {
    let app = router_with_assets("basic", "tok", fake_assets);
    let wasm = get(&app, "/assets/app.wasm", HOST, Some("tok")).await;
    assert_eq!(wasm.status(), 200);
    assert_eq!(wasm.headers()["content-type"], "application/wasm");
    assert_eq!(wasm.headers()["x-content-type-options"], "nosniff");
    let js = get(&app, "/assets/app.js", HOST, Some("tok")).await;
    assert!(
        js.headers()["content-type"]
            .to_str()
            .unwrap()
            .starts_with("text/javascript")
    );
    let root = get(&app, "/", HOST, Some("tok")).await;
    assert!(
        root.headers()["content-type"]
            .to_str()
            .unwrap()
            .starts_with("text/html")
    );
    let route = get(&app, "/compare/abc", HOST, Some("tok")).await;
    assert_eq!(route.status(), 200);
    assert_eq!(body_bytes(route).await, b"<html>app</html>");
    assert_eq!(
        get(&app, "/assets/missing.js", HOST, Some("tok"))
            .await
            .status(),
        404
    );
    assert_eq!(
        get(&app, "/api/nothing", HOST, Some("tok")).await.status(),
        404
    );
}

#[tokio::test]
async fn embedded_editor_serves_index() {
    let app = test_router("basic", "tok");
    let r = get(&app, "/", HOST, Some("tok")).await;
    assert_eq!(r.status(), 200);
    assert!(
        r.headers()["content-type"]
            .to_str()
            .unwrap()
            .starts_with("text/html")
    );
}

#[test]
fn mime_table_covers_required_types() {
    use protodactyl_server::assets::mime_for;
    assert_eq!(mime_for("a.wasm"), Some("application/wasm"));
    assert_eq!(mime_for("a.json"), Some("application/json"));
    assert_eq!(mime_for("a.png"), Some("image/png"));
    assert_eq!(mime_for("a.svg"), Some("image/svg+xml"));
    assert_eq!(mime_for("a.ttf"), Some("font/ttf"));
    assert_eq!(mime_for("a.otf"), Some("font/otf"));
    assert_eq!(mime_for("a.woff2"), Some("font/woff2"));
    assert_eq!(mime_for("a.md"), Some("text/markdown; charset=utf-8"));
    assert_eq!(mime_for("a.html"), Some("text/html; charset=utf-8"));
    assert_eq!(mime_for("a.exe"), None);
    assert_eq!(mime_for("noext"), None);
}

#[tokio::test]
async fn traversal_encodings_never_reach_a_real_outside_file() {
    let dir = project_dir();
    assert!(dir.path().join("secret.json").is_file());
    let app = router_for_root(dir.path(), "tok");
    let absolute = dir
        .path()
        .join("secret.json")
        .to_string_lossy()
        .replace('\\', "/");
    let absolute_row = format!("/api/files/{absolute}");
    let absolute_slash_row = format!("/api/files//{absolute}");
    let rows = [
        "/api/files/../secret.json",
        "/api/files/%2e%2e/secret.json",
        "/api/files/%2E%2E/secret.json",
        "/api/files/..%5csecret.json",
        "/api/files/..%5Csecret.json",
        "/api/files/..\\secret.json",
        "/api/files/%2e%2e%2fsecret.json",
        "/api/files/..%2fsecret.json",
        "/api/files/screens/../../secret.json",
        "/api/files/%2e%2e/%2e%2e/secret.json",
        absolute_row.as_str(),
        absolute_slash_row.as_str(),
    ];
    for row in rows {
        let r = get(&app, row, HOST, Some("tok")).await;
        let status = r.status().as_u16();
        assert!(status == 403 || status == 404, "{row} gave {status}");
        let body = String::from_utf8_lossy(&body_bytes(r).await).into_owned();
        assert!(!body.contains("TOPSECRET"), "{row} leaked");
    }
}

#[tokio::test]
async fn redirect_path_with_backslash_is_refused() {
    let app = test_router("basic", "tok");
    for path in ["/\\evil.test?t=tok", "/%5Cevil.test?t=tok", "/a\\b?t=tok"] {
        let r = get_raw(&app, path, HOST, &[]).await;
        assert_eq!(r.status(), 403, "{path}");
        assert!(r.headers().get("location").is_none(), "{path}");
    }
}

#[tokio::test]
async fn unauthenticated_root_is_forbidden() {
    let app = test_router("basic", "tok");
    assert_eq!(get(&app, "/", HOST, None).await.status(), 403);
}

#[tokio::test]
async fn built_editor_assets_are_served_with_their_types() {
    let dist = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../editor/dist");
    let app = test_router("basic", "tok");
    let index = get(&app, "/", HOST, Some("tok")).await;
    assert_eq!(index.status(), 200);
    let index_html = String::from_utf8(body_bytes(index).await).unwrap();
    let assets = dist.join("assets");
    if !assets.is_dir() {
        return;
    }
    let mut seen = std::collections::BTreeSet::new();
    for entry in std::fs::read_dir(&assets).unwrap() {
        let stored = entry.unwrap().file_name().to_string_lossy().into_owned();
        let packed = stored.ends_with(".wasm.gz");
        let name = stored
            .strip_suffix(".gz")
            .filter(|_| packed)
            .unwrap_or(&stored)
            .to_string();
        let expected = match name.rsplit('.').next().unwrap() {
            "js" => "text/javascript; charset=utf-8",
            "css" => "text/css; charset=utf-8",
            "wasm" => "application/wasm",
            "woff2" => "font/woff2",
            other => panic!("editor build emitted an unexpected file type: {other} ({name})"),
        };
        let url = format!("/assets/{name}");
        let response = if packed {
            let response = get_raw(
                &app,
                &url,
                HOST,
                &[("x-protodactyl-token", "tok"), ("accept-encoding", "gzip")],
            )
            .await;
            assert_eq!(response.headers()["content-encoding"], "gzip", "{name}");
            response
        } else {
            get(&app, &url, HOST, Some("tok")).await
        };
        assert_eq!(response.status(), 200, "{name}");
        assert_eq!(response.headers()["content-type"], expected, "{name}");
        seen.insert(expected);
    }
    assert!(seen.contains("text/javascript; charset=utf-8"));
    assert!(seen.contains("text/css; charset=utf-8"));
    assert!(index_html.contains("/assets/"));
}

const NEW_GETS: [&str; 6] = [
    "/api/icons?q=home",
    "/api/snippets",
    "/api/devices",
    "/api/validate",
    "/api/history",
    "/api/commands",
];

const NEW_POSTS: [&str; 3] = ["/api/ops", "/api/undo", "/api/redo"];

fn post_with(
    path: &str,
    host: &str,
    token: Option<&str>,
    origin: Option<&str>,
    body: String,
) -> Request<Body> {
    let mut builder = Request::builder()
        .method("POST")
        .uri(path)
        .header("host", host)
        .header("content-type", "application/json");
    if let Some(token) = token {
        builder = builder.header("x-protodactyl-token", token);
    }
    if let Some(origin) = origin {
        builder = builder.header("origin", origin);
    }
    builder.body(Body::from(body)).unwrap()
}

#[tokio::test]
async fn editing_endpoints_carry_the_same_guards_as_their_neighbours() {
    let project = temp_project("basic");
    let before = fs::read(project.path().join("design/screens/login.json")).unwrap();
    let app = router_for_root(project.path(), "tok");
    for path in NEW_GETS {
        assert_eq!(get(&app, path, HOST, None).await.status(), 403, "{path}");
        assert_eq!(
            get(&app, path, HOST, Some("nope")).await.status(),
            403,
            "{path}"
        );
        assert_eq!(
            get(&app, path, "evil.test", Some("tok")).await.status(),
            403,
            "{path}"
        );
        assert_eq!(
            get(&app, path, HOST, Some("tok")).await.status(),
            200,
            "{path}"
        );
        assert_eq!(
            get(&app, path, "localhost:4600", Some("tok"))
                .await
                .status(),
            200,
            "{path}"
        );
    }
    let body =
        json!({"ops": [], "seq": 1, "label": "x", "forward": [], "inverse": [], "after": {}})
            .to_string();
    for path in NEW_POSTS {
        let send_it = |host: &str, token: Option<&str>, origin: Option<&str>| {
            send(&app, post_with(path, host, token, origin, body.clone()))
        };
        assert_eq!(send_it(HOST, None, None).await.status(), 403, "{path}");
        assert_eq!(
            send_it(HOST, Some("nope"), None).await.status(),
            403,
            "{path}"
        );
        assert_eq!(
            send_it("evil.test", Some("tok"), None).await.status(),
            403,
            "{path}"
        );
        assert_eq!(
            send_it(HOST, Some("tok"), Some("http://evil.test"))
                .await
                .status(),
            403,
            "{path}"
        );
        assert_eq!(
            send_it(HOST, Some("tok"), Some("http://127.0.0.1:3000"))
                .await
                .status(),
            403,
            "{path}"
        );
        assert_ne!(
            send_it(HOST, Some("tok"), Some("http://localhost:4600"))
                .await
                .status(),
            403,
            "{path}"
        );
    }
    assert!(fs::read(project.path().join("design/screens/login.json")).unwrap() == before);
}

#[tokio::test]
async fn editing_endpoints_refuse_oversized_bodies() {
    let project = temp_project("basic");
    let before = fs::read(project.path().join("design/screens/login.json")).unwrap();
    let app = router_for_root(project.path(), "tok");
    let padding = "x".repeat(3 * 1024 * 1024);
    for path in NEW_POSTS {
        let body = json!({"ops": [], "label": padding}).to_string();
        let response = send(&app, post_with(path, HOST, Some("tok"), None, body)).await;
        assert_eq!(response.status(), 413, "{path}");
    }
    assert!(fs::read(project.path().join("design/screens/login.json")).unwrap() == before);
}

#[tokio::test]
async fn the_command_list_reaches_the_endpoint_through_the_config() {
    let list = json!([{"name": "node set", "usage": "u", "args": [], "writes": true}]);
    let server = bind(ServerConfig {
        root: fixture_root("basic"),
        port: Some(0),
        token: Some("tok".into()),
        commands: list.clone(),
    })
    .await
    .unwrap();
    let app = router(server.state().clone());
    let response = get(
        &app,
        "/api/commands",
        &format!("127.0.0.1:{}", server.addr.port()),
        Some("tok"),
    )
    .await;
    assert_eq!(response.status(), 200);
    assert_eq!(body_json(response).await, list);
}
