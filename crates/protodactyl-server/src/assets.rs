use std::borrow::Cow;
use std::io::Read;
use std::path::Path;

use axum::http::{HeaderMap, HeaderValue, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "../../editor/dist"]
struct Editor;

pub type AssetLookup = fn(&str) -> Option<Cow<'static, [u8]>>;

pub fn embedded(path: &str) -> Option<Cow<'static, [u8]>> {
    Editor::get(path).map(|file| file.data)
}

pub fn embedded_names() -> Vec<String> {
    Editor::iter().map(|name| name.into_owned()).collect()
}

pub fn accepts_gzip(value: &str) -> bool {
    let mut star = None;
    for item in value.split(',') {
        let mut parts = item.split(';');
        let name = parts.next().unwrap_or("").trim().to_ascii_lowercase();
        let weight = parts
            .find_map(|part| {
                let part = part.trim();
                let (key, number) = part.split_once('=')?;
                key.trim()
                    .eq_ignore_ascii_case("q")
                    .then(|| number.trim().parse::<f32>().unwrap_or(0.0))
            })
            .unwrap_or(1.0);
        match name.as_str() {
            "gzip" | "x-gzip" => return weight > 0.0,
            "*" => star = Some(weight > 0.0),
            _ => {}
        }
    }
    star.unwrap_or(false)
}

fn allows_gzip(headers: &HeaderMap) -> bool {
    let joined: Vec<&str> = headers
        .get_all(header::ACCEPT_ENCODING)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .collect();
    accepts_gzip(&joined.join(","))
}

fn compressed_response(mime: &'static str, packed: Vec<u8>, headers: &HeaderMap) -> Response {
    let mut response = if allows_gzip(headers) {
        let mut response = bytes_response(mime, packed);
        response
            .headers_mut()
            .insert(header::CONTENT_ENCODING, HeaderValue::from_static("gzip"));
        response
    } else {
        let mut inflated = Vec::new();
        if flate2::read::GzDecoder::new(packed.as_slice())
            .read_to_end(&mut inflated)
            .is_err()
        {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
        bytes_response(mime, inflated)
    };
    response
        .headers_mut()
        .insert(header::VARY, HeaderValue::from_static("Accept-Encoding"));
    response
}

pub fn mime_for(path: &str) -> Option<&'static str> {
    let extension = Path::new(path).extension()?.to_str()?.to_ascii_lowercase();
    Some(match extension.as_str() {
        "json" | "map" => "application/json",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "md" => "text/markdown; charset=utf-8",
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "wasm" => "application/wasm",
        "txt" => "text/plain; charset=utf-8",
        "ico" => "image/x-icon",
        _ => return None,
    })
}

pub fn bytes_response(mime: &'static str, bytes: Vec<u8>) -> Response {
    let mut response = bytes.into_response();
    response
        .headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
    response
}

pub fn serve(lookup: AssetLookup, uri: &Uri, headers: &HeaderMap) -> Response {
    let path = uri.path();
    if path.starts_with("/api/") || path == "/api" || path == "/ws" {
        return StatusCode::NOT_FOUND.into_response();
    }
    let key = path.trim_start_matches('/');
    if key.contains("..") || key.contains('\\') {
        return StatusCode::NOT_FOUND.into_response();
    }
    let has_extension = Path::new(key).extension().is_some();
    let key = if key.is_empty() {
        "index.html"
    } else if has_extension {
        key
    } else {
        "index.html"
    };
    let Some(mime) = mime_for(key) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if let Some(bytes) = lookup(key) {
        return bytes_response(mime, bytes.into_owned());
    }
    match lookup(&format!("{key}.gz")) {
        Some(packed) => compressed_response(mime, packed.into_owned(), headers),
        None if key == "index.html" => bytes_response(mime, EDITOR_MISSING.as_bytes().to_vec()),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

const EDITOR_MISSING: &str = "<!doctype html>\n<html lang=\"en\">\n<head><meta charset=\"utf-8\"><title>Protodactyl: editor not built</title></head>\n<body>\n<h1>The editor has not been built</h1>\n<p>This protodactyl binary was built without the browser editor, so there is nothing to show here.</p>\n<p>Build the editor, then rebuild protodactyl: run <code>npm ci</code> and then <code>npm run build</code> in the <code>editor</code> folder, then <code>cargo build</code> (see Development in the README). The command line works without it.</p>\n</body>\n</html>\n";
