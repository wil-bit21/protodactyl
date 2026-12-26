#![allow(dead_code)]

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use axum::Router;
use axum::body::Body;
use axum::http::{Request, Response};
use protodactyl_server::{AppState, router, router_with};
use tower::ServiceExt;

pub const PORT: u16 = 4600;

pub fn fixture_root(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(name)
}

pub fn test_router(fixture: &str, token: &str) -> Router {
    router(AppState::new(fixture_root(fixture), token, PORT))
}

pub fn router_for_root(root: &Path, token: &str) -> Router {
    router(AppState::new(root.to_path_buf(), token, PORT))
}

pub fn router_with_assets(
    fixture: &str,
    token: &str,
    lookup: fn(&str) -> Option<Cow<'static, [u8]>>,
) -> Router {
    router_with(AppState::new(fixture_root(fixture), token, PORT), lookup)
}

pub async fn send(app: &Router, request: Request<Body>) -> Response<Body> {
    app.clone().oneshot(request).await.unwrap()
}

pub async fn get_raw(
    app: &Router,
    path: &str,
    host: &str,
    extra: &[(&str, &str)],
) -> Response<Body> {
    let mut builder = Request::builder().uri(path).header("host", host);
    for (name, value) in extra {
        builder = builder.header(*name, *value);
    }
    send(app, builder.body(Body::empty()).unwrap()).await
}

pub async fn get(app: &Router, path: &str, host: &str, token: Option<&str>) -> Response<Body> {
    match token {
        Some(token) => get_raw(app, path, host, &[("x-protodactyl-token", token)]).await,
        None => get_raw(app, path, host, &[]).await,
    }
}

pub async fn body_bytes(response: Response<Body>) -> Vec<u8> {
    axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap()
        .to_vec()
}

pub fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

pub fn temp_project(fixture: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    copy_tree(&fixture_root(fixture), dir.path());
    dir
}

pub async fn body_json(response: Response<Body>) -> serde_json::Value {
    serde_json::from_slice(&body_bytes(response).await).unwrap()
}

pub async fn post_json(
    app: &Router,
    path: &str,
    token: &str,
    body: &serde_json::Value,
) -> Response<Body> {
    let request = Request::builder()
        .method("POST")
        .uri(path)
        .header("host", format!("127.0.0.1:{PORT}"))
        .header("x-protodactyl-token", token)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    send(app, request).await
}

pub async fn http(
    addr: std::net::SocketAddr,
    method: &str,
    path: &str,
    token: &str,
    body: Option<&serde_json::Value>,
) -> (u16, serde_json::Value) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let payload = body.map(|value| value.to_string()).unwrap_or_default();
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nx-protodactyl-token: {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
        payload.len()
    );
    let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).await.unwrap();
    let text = String::from_utf8_lossy(&raw).into_owned();
    let status = text
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse().ok())
        .unwrap();
    let body = text
        .split_once("\r\n\r\n")
        .map(|(_, rest)| rest)
        .unwrap_or("");
    let json_start = body.find(['{', '[']).unwrap_or(body.len());
    let json_end = body.rfind(['}', ']']).map(|i| i + 1).unwrap_or(0);
    let value = serde_json::from_str(body.get(json_start..json_end).unwrap_or("null"))
        .unwrap_or(serde_json::Value::Null);
    (status, value)
}

pub fn flat(data: &serde_json::Value) -> serde_json::Value {
    let mut out = data.clone();
    let body = if data["undo"].is_object() {
        &data["undo"]
    } else {
        &data["redo"]
    };
    if body.is_object() {
        out["historySeq"] = body["seq"].clone();
        out["inverse"] = body["inverse"].clone();
        out["after"] = body["after"].clone();
    }
    out
}
