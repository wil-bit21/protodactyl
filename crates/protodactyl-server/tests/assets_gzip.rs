mod common;

use std::borrow::Cow;
use std::io::Write;
use std::sync::OnceLock;

use common::*;
use flate2::Compression;
use flate2::write::GzEncoder;
use protodactyl_server::assets::{accepts_gzip, embedded, embedded_names, mime_for};

const HOST: &str = "127.0.0.1:4600";

fn original() -> Vec<u8> {
    let mut bytes = b"\0asm\x01\0\0\0".to_vec();
    bytes.extend((0..4000u32).map(|n| (n % 251) as u8));
    bytes
}

fn compressed() -> &'static Vec<u8> {
    static BYTES: OnceLock<Vec<u8>> = OnceLock::new();
    BYTES.get_or_init(|| {
        let mut encoder = GzEncoder::new(Vec::new(), Compression::best());
        encoder.write_all(&original()).unwrap();
        encoder.finish().unwrap()
    })
}

fn gz_only(path: &str) -> Option<Cow<'static, [u8]>> {
    match path {
        "index.html" => Some(Cow::Borrowed(b"<html>app</html>")),
        "assets/app.wasm.gz" => Some(Cow::Owned(compressed().clone())),
        "assets/broken.wasm.gz" => Some(Cow::Borrowed(b"not gzip at all")),
        _ => None,
    }
}

fn both(path: &str) -> Option<Cow<'static, [u8]>> {
    match path {
        "assets/app.wasm" => Some(Cow::Borrowed(b"\0asm-raw")),
        "assets/app.wasm.gz" => Some(Cow::Owned(compressed().clone())),
        _ => gz_only(path),
    }
}

fn authed<'a>(extra: &[(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
    let mut headers = vec![("x-protodactyl-token", "tok")];
    headers.extend_from_slice(extra);
    headers
}

#[tokio::test]
async fn gzip_accepted_serves_the_compressed_bytes_with_the_three_headers() {
    let app = router_with_assets("basic", "tok", gz_only);
    let response = get_raw(
        &app,
        "/assets/app.wasm",
        HOST,
        &authed(&[("accept-encoding", "gzip, deflate, br")]),
    )
    .await;
    assert_eq!(response.status(), 200);
    assert_eq!(response.headers()["content-encoding"], "gzip");
    assert_eq!(response.headers()["content-type"], "application/wasm");
    assert_eq!(response.headers()["vary"], "Accept-Encoding");
    assert_eq!(response.headers()["x-content-type-options"], "nosniff");
    assert_eq!(body_bytes(response).await, *compressed());
}

#[tokio::test]
async fn gzip_not_accepted_serves_the_inflated_original_without_content_encoding() {
    let app = router_with_assets("basic", "tok", gz_only);
    for header in [None, Some("identity"), Some("gzip;q=0"), Some("br")] {
        let extra: Vec<(&str, &str)> = header.map(|v| ("accept-encoding", v)).into_iter().collect();
        let response = get_raw(&app, "/assets/app.wasm", HOST, &authed(&extra)).await;
        assert_eq!(response.status(), 200, "{header:?}");
        assert!(
            response.headers().get("content-encoding").is_none(),
            "{header:?}"
        );
        assert_eq!(response.headers()["content-type"], "application/wasm");
        assert_eq!(body_bytes(response).await, original(), "{header:?}");
    }
}

#[tokio::test]
async fn a_raw_file_is_served_as_before_with_no_new_header() {
    let app = router_with_assets("basic", "tok", both);
    let response = get_raw(
        &app,
        "/assets/app.wasm",
        HOST,
        &authed(&[("accept-encoding", "gzip")]),
    )
    .await;
    assert_eq!(response.status(), 200);
    assert!(response.headers().get("content-encoding").is_none());
    assert!(response.headers().get("vary").is_none());
    assert_eq!(body_bytes(response).await, b"\0asm-raw");
}

#[tokio::test]
async fn a_direct_request_for_the_gz_file_is_not_found_and_a_corrupt_one_is_an_error() {
    let app = router_with_assets("basic", "tok", gz_only);
    let direct = get_raw(&app, "/assets/app.wasm.gz", HOST, &authed(&[])).await;
    assert_eq!(direct.status(), 404);
    let broken = get_raw(&app, "/assets/broken.wasm", HOST, &authed(&[])).await;
    assert_eq!(broken.status(), 500);
    let missing = get_raw(&app, "/assets/other.wasm", HOST, &authed(&[])).await;
    assert_eq!(missing.status(), 404);
}

#[tokio::test]
async fn the_token_rules_still_apply_to_the_compressed_path() {
    let app = router_with_assets("basic", "tok", gz_only);
    let response = get_raw(
        &app,
        "/assets/app.wasm",
        HOST,
        &[("accept-encoding", "gzip")],
    )
    .await;
    assert_eq!(response.status(), 403);
}

#[test]
fn accept_encoding_parsing() {
    assert!(accepts_gzip("gzip"));
    assert!(accepts_gzip("gzip, deflate, br"));
    assert!(accepts_gzip("deflate, GZip"));
    assert!(accepts_gzip("GZIP;Q=0.5"));
    assert!(accepts_gzip("*"));
    assert!(accepts_gzip("br, *;q=0.1"));
    assert!(!accepts_gzip(""));
    assert!(!accepts_gzip("identity"));
    assert!(!accepts_gzip("br, deflate"));
    assert!(!accepts_gzip("gzip;q=0"));
    assert!(!accepts_gzip("gzip; q=0.0, deflate"));
    assert!(!accepts_gzip("*;q=0"));
    assert!(!accepts_gzip("gzip;q=0, *;q=1"));
    assert!(!accepts_gzip("gzip;q=0, *"));
    assert!(!accepts_gzip("identity, *;q=0"));
}

#[test]
fn the_gz_extension_has_no_type_of_its_own() {
    assert_eq!(mime_for("assets/app.wasm.gz"), None);
}

#[test]
fn the_embedded_editor_holds_the_wasm_only_compressed() {
    let names = embedded_names();
    if !names.iter().any(|name| name.starts_with("assets/")) {
        return;
    }
    let raw: Vec<&String> = names.iter().filter(|n| n.ends_with(".wasm")).collect();
    let packed: Vec<&String> = names.iter().filter(|n| n.ends_with(".wasm.gz")).collect();
    assert!(raw.is_empty(), "{raw:?}");
    assert_eq!(packed.len(), 1, "{packed:?}");
    let bytes = embedded(packed[0]).unwrap();
    assert_eq!(&bytes[..2], &[0x1f, 0x8b]);
}
