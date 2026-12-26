use std::collections::HashMap;

use axum::extract::Query;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use protodactyl_model::error::{ErrorCode, ProtodactylError};
use protodactyl_model::photos::{PHOTO_KEY_PREFIX, PHOTO_KEY_SUFFIX};
use protodactyl_model::{PHOTO_PREFIX, photo_key};
use protodactyl_photos::PhotoEntry;
use serde_json::{Value, json};

use crate::assets::bytes_response;

const LIMIT_DEFAULT: usize = 100;
const LIMIT_MAX: usize = 500;

fn reserved(key: &str) -> bool {
    let plain = |segment: &str| segment.trim_end_matches(['.', ' ']).to_ascii_lowercase();
    let mut parts = key.split('/');
    matches!(
        (parts.next(), parts.next()),
        (Some(first), Some(second)) if plain(first) == ".protodactyl" && plain(second) == "photos"
    )
}

pub fn answer(key: &str) -> Option<Response> {
    if !reserved(key) {
        return None;
    }
    let found = key
        .strip_prefix(PHOTO_KEY_PREFIX)
        .and_then(|name| name.strip_suffix(PHOTO_KEY_SUFFIX))
        .and_then(protodactyl_photos::bytes);
    let Some(bytes) = found else {
        return Some(StatusCode::NOT_FOUND.into_response());
    };
    let mut response = bytes_response("image/webp", bytes.to_vec());
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=31536000, immutable"),
    );
    Some(response)
}

fn entry_value(entry: &PhotoEntry) -> Value {
    let notice = protodactyl_photos::notice(entry.id);
    json!({
        "id": entry.id,
        "category": entry.category,
        "tags": entry.tags,
        "title": entry.title,
        "src": format!("{PHOTO_PREFIX}{}", entry.id),
        "url": format!("/api/files/{}", photo_key(entry.id)),
        "author": notice.map(|notice| notice.author),
        "licence": notice.map(|notice| notice.licence),
    })
}

fn unknown_category(category: &str) -> Response {
    let error = ProtodactylError::new(
        ErrorCode::InvalidValue,
        format!("unknown photo category \"{category}\""),
    )
    .with_hint(format!(
        "categories: {}; or leave category out",
        protodactyl_photos::categories().join(", ")
    ));
    (
        StatusCode::BAD_REQUEST,
        axum::Json(json!({"ok": false, "error": error})),
    )
        .into_response()
}

pub async fn list(Query(query): Query<HashMap<String, String>>) -> Response {
    let text = query.get("q").map(String::as_str).unwrap_or_default();
    let category = query
        .get("category")
        .map(String::as_str)
        .filter(|category| !category.is_empty());
    let known = protodactyl_photos::categories();
    if let Some(category) = category
        && !known.contains(&category)
    {
        return unknown_category(category);
    }
    let limit = query
        .get("limit")
        .and_then(|raw| raw.parse::<usize>().ok())
        .unwrap_or(LIMIT_DEFAULT)
        .clamp(1, LIMIT_MAX);
    let all = protodactyl_photos::all();
    let found: Vec<&PhotoEntry> = if text.trim().is_empty() {
        all.iter()
            .filter(|entry| category.is_none_or(|wanted| entry.category == wanted))
            .take(limit)
            .collect()
    } else {
        protodactyl_photos::search(text, category, limit)
    };
    let categories: Vec<Value> = known
        .iter()
        .map(|name| {
            let count = all.iter().filter(|entry| entry.category == *name).count();
            json!({"name": name, "count": count})
        })
        .collect();
    let results: Vec<Value> = found.into_iter().map(entry_value).collect();
    axum::Json(json!({"categories": categories, "results": results})).into_response()
}
