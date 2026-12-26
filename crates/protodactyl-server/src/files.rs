use std::path::{Path, PathBuf};

use axum::extract::State;
use axum::http::{StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use protodactyl_ops::store::check_design_path;

use axum::http::{HeaderValue, header};

use crate::assets::{bytes_response, mime_for};
use crate::state::AppState;

const PREFIX: &str = "/api/files/";
const SERVED_TYPES: [&str; 12] = [
    "json", "png", "jpg", "jpeg", "webp", "svg", "ttf", "otf", "woff", "woff2", "txt", "md",
];
const SANDBOXED_TYPES: [&str; 3] = ["svg", "html", "md"];

fn extension_of(key: &str) -> Option<String> {
    Path::new(key)
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
}

pub fn servable(key: &str) -> bool {
    extension_of(key).is_some_and(|extension| SERVED_TYPES.contains(&extension.as_str()))
}

fn sandboxed(key: &str) -> bool {
    extension_of(key).is_some_and(|extension| SANDBOXED_TYPES.contains(&extension.as_str()))
}

fn percent_decode(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let hex = input.get(index + 1..index + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(out).ok()
}

pub fn readable_key(key: &str) -> bool {
    if check_design_path(key).is_err() {
        return false;
    }
    let segments: Vec<&str> = key.split('/').collect();
    if segments.iter().any(|segment| {
        segment.to_ascii_lowercase().ends_with(".tmp")
            || segment
                .to_ascii_lowercase()
                .starts_with(".protodactyl-tmp-")
            || segment.to_ascii_lowercase().ends_with(".protodactyl-tmp")
    }) {
        return false;
    }
    match segments
        .iter()
        .position(|segment| *segment == ".protodactyl")
    {
        None => true,
        Some(0) => matches!(segments.get(1), Some(&"reports") | Some(&"imports")),
        Some(_) => false,
    }
}

fn locate(design: &Path, key: &str) -> Option<PathBuf> {
    if !readable_key(key) {
        return None;
    }
    let canonical_design = design.canonicalize().ok()?;
    let candidate = key
        .split('/')
        .fold(canonical_design.clone(), |path, segment| path.join(segment));
    let canonical = candidate.canonicalize().ok()?;
    let relative = canonical.strip_prefix(&canonical_design).ok()?;
    let relative_key = relative
        .components()
        .map(|component| component.as_os_str().to_str().map(str::to_owned))
        .collect::<Option<Vec<_>>>()?
        .join("/");
    if !readable_key(&relative_key) || !canonical.is_file() {
        return None;
    }
    Some(canonical)
}

pub async fn serve_file(State(state): State<AppState>, uri: Uri) -> Response {
    let not_found = || StatusCode::NOT_FOUND.into_response();
    let Some(raw) = uri.path().strip_prefix(PREFIX) else {
        return not_found();
    };
    let Some(key) = percent_decode(raw) else {
        return not_found();
    };
    if let Some(response) = crate::photos::answer(&key) {
        return response;
    }
    if !servable(&key) {
        return not_found();
    }
    let Some(mime) = mime_for(&key) else {
        return not_found();
    };
    let design = state.design_dir();
    let key_for_headers = key.clone();
    let Some(path) = tokio::task::spawn_blocking(move || locate(&design, &key))
        .await
        .ok()
        .flatten()
    else {
        return not_found();
    };
    match tokio::fs::read(&path).await {
        Ok(bytes) => {
            let mut response = bytes_response(mime, bytes);
            if sandboxed(&key_for_headers) {
                let headers = response.headers_mut();
                headers.insert(
                    header::CONTENT_SECURITY_POLICY,
                    HeaderValue::from_static("sandbox"),
                );
                headers.insert(
                    header::CONTENT_DISPOSITION,
                    HeaderValue::from_static("attachment"),
                );
            }
            response
        }
        Err(_) => not_found(),
    }
}
