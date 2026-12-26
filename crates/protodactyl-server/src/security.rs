use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use subtle::ConstantTimeEq;

use crate::state::AppState;

pub const COOKIE_PREFIX: &str = "protodactyl_t_";
pub const TOKEN_HEADER: &str = "x-protodactyl-token";
pub const CSP: &str = "default-src 'self'; img-src 'self' blob: data:; style-src 'self' 'unsafe-inline'; script-src 'self' 'wasm-unsafe-eval'; connect-src 'self'; frame-ancestors 'none'";

pub fn tokens_match(expected: &str, given: &str) -> bool {
    expected.as_bytes().ct_eq(given.as_bytes()).into()
}

pub fn generate_token() -> Result<String, getrandom::Error> {
    let mut bytes = [0u8; 32];
    getrandom::getrandom(&mut bytes)?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

pub fn cookie_name(port: u16) -> String {
    format!("{COOKIE_PREFIX}{port}")
}

pub fn cookie_value(port: u16, token: &str) -> String {
    format!(
        "{}={token}; HttpOnly; SameSite=Strict; Path=/",
        cookie_name(port)
    )
}

pub fn host_allowed(host: &str, port: u16) -> bool {
    let host = host.to_ascii_lowercase();
    host == format!("127.0.0.1:{port}") || host == format!("localhost:{port}")
}

pub fn origin_allowed(origin: &str, port: u16) -> bool {
    let origin = origin.to_ascii_lowercase();
    origin == format!("http://127.0.0.1:{port}") || origin == format!("http://localhost:{port}")
}

pub fn cookie_tokens(headers: &HeaderMap, port: u16) -> impl Iterator<Item = &str> {
    let prefix = format!("{}=", cookie_name(port));
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(move |pair| pair.trim().strip_prefix(prefix.as_str()))
}

pub fn cookie_authorises(headers: &HeaderMap, port: u16, token: &str) -> bool {
    cookie_tokens(headers, port).fold(false, |found, given| tokens_match(token, given) | found)
}

fn header_token(headers: &HeaderMap) -> Option<&str> {
    headers.get(TOKEN_HEADER)?.to_str().ok()
}

fn split_query_token(query: &str) -> (Option<String>, String) {
    let mut token = None;
    let mut rest = Vec::new();
    for pair in query.split('&').filter(|pair| !pair.is_empty()) {
        match pair.strip_prefix("t=") {
            Some(value) if token.is_none() => token = Some(value.to_owned()),
            _ => rest.push(pair),
        }
    }
    (token, rest.join("&"))
}

fn forbidden() -> Response {
    StatusCode::FORBIDDEN.into_response()
}

fn redirect_without_token(state: &AppState, path: &str, rest: &str) -> Response {
    let mut location = format!("/{}", path.trim_start_matches('/'));
    if !rest.is_empty() {
        location.push('?');
        location.push_str(rest);
    }
    let mut response = StatusCode::FOUND.into_response();
    if let Ok(value) = HeaderValue::from_str(&location) {
        response.headers_mut().insert(header::LOCATION, value);
    }
    if let Ok(value) = HeaderValue::from_str(&cookie_value(state.port, &state.token)) {
        response.headers_mut().insert(header::SET_COOKIE, value);
    }
    response
}

async fn check(state: &AppState, request: Request, next: Next) -> Response {
    let headers = request.headers();
    let host_ok = headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|host| host_allowed(host, state.port));
    if !host_ok {
        return forbidden();
    }
    let (query_token, rest) = split_query_token(request.uri().query().unwrap_or(""));
    if let Some(given) = query_token {
        if !tokens_match(&state.token, &given) {
            return forbidden();
        }
        let path = request.uri().path();
        if path.contains('\\') || path.to_ascii_lowercase().contains("%5c") {
            return forbidden();
        }
        return redirect_without_token(state, path, &rest);
    }
    let header_ok = header_token(headers).is_some_and(|given| tokens_match(&state.token, given));
    if !(cookie_authorises(headers, state.port, &state.token) | header_ok) {
        return forbidden();
    }
    let needs_origin = request.method() != Method::GET || request.uri().path() == "/ws";
    if needs_origin
        && let Some(origin) = headers.get(header::ORIGIN)
        && !origin
            .to_str()
            .is_ok_and(|origin| origin_allowed(origin, state.port))
    {
        return forbidden();
    }
    next.run(request).await
}

pub async fn guard(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let mut response = check(&state, request, next).await;
    let headers = response.headers_mut();
    headers
        .entry(header::CACHE_CONTROL)
        .or_insert(HeaderValue::from_static("no-store"));
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers
        .entry(header::CONTENT_SECURITY_POLICY)
        .or_insert(HeaderValue::from_static(CSP));
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    response
}
