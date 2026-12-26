use std::path::Path;

use protodactyl_model::validate::DiagCode;
use protodactyl_model::{ErrorCode, PhotoRequest, ProtodactylError, Result};
use protodactyl_photos::{PhotoEntry, SearchHit};
use serde_json::{Value, json};

use crate::cli::PhotoCommand;
use crate::output::{emit_err, emit_ok};

const AVATAR_WORDS: [&str; 10] = [
    "avatar", "user", "face", "headshot", "profile", "portrait", "person", "customer", "team",
    "member",
];

const AVATAR_STEER: &str = "for avatars write photo:people/avatar-1, photo:people/avatar-2 and so on: one distinct seed per avatar, and the same seed always gives the same photo; the bundled people photos are hands and distant figures, not portraits";

const MAX_QUERY_CHARS: usize = 200;

fn plural(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

fn entry_json(entry: &PhotoEntry) -> Value {
    json!({
        "id": entry.id,
        "category": entry.category,
        "tags": entry.tags,
        "title": entry.title,
        "src": format!("photo:{}", entry.id),
    })
}

fn entry_line(entry: &PhotoEntry) -> String {
    format!(
        "{}  {}  {}  [{}]",
        entry.id,
        entry.category,
        entry.title,
        entry.tags.join(", ")
    )
}

fn hit_json(hit: &SearchHit) -> Value {
    let mut value = entry_json(hit.entry);
    value["match"] = json!(hit.kind.as_str());
    value
}

fn hit_line(hit: &SearchHit) -> String {
    let entry = hit.entry;
    let marker = if hit.kind == protodactyl_photos::MatchKind::Category {
        "  (category match)"
    } else {
        ""
    };
    format!(
        "photo:{}  {}  {}  [{}]{marker}",
        entry.id,
        entry.category,
        entry.title,
        entry.tags.join(", ")
    )
}

fn avatar_intent(query: &str) -> bool {
    protodactyl_photos::words(query).iter().any(|word| {
        let base = word.strip_suffix('s').unwrap_or(word);
        AVATAR_WORDS.contains(&base)
    })
}

fn list(json: bool, category: Option<&str>) -> i32 {
    let photos: Vec<&PhotoEntry> = protodactyl_photos::all()
        .iter()
        .filter(|entry| category.is_none_or(|wanted| entry.category == wanted))
        .collect();
    let categories: Vec<Value> = protodactyl_photos::categories()
        .into_iter()
        .filter(|name| category.is_none_or(|wanted| wanted == *name))
        .map(|name| {
            let count = photos.iter().filter(|entry| entry.category == name).count();
            json!({"name": name, "count": count})
        })
        .collect();
    let data = json!({
        "count": photos.len(),
        "categories": categories,
        "photos": photos.iter().map(|entry| entry_json(entry)).collect::<Vec<_>>(),
    });
    emit_ok(json, data, Vec::new(), || {
        let mut lines: Vec<String> = photos.iter().map(|entry| entry_line(entry)).collect();
        lines.push(format!(
            "{} in {}; use one as src photo:<id>, or photo:<category>/<words> for a matching one",
            plural(photos.len(), "photo", "photos"),
            plural(categories.len(), "category", "categories")
        ));
        lines.join("\n")
    })
}

fn empty_guidance(query: &str, category: Option<&str>) -> String {
    let guess = protodactyl_photos::words(query)
        .iter()
        .find_map(|word| protodactyl_photos::guess_category(word));
    let scope = category.map_or(String::new(), |name| format!(" in {name}"));
    match guess {
        Some(guess) => format!(
            "no photos match {query:?}{scope}; run protodactyl photo list --category {guess}"
        ),
        None => format!(
            "no photos match {query:?}{scope}; categories: {}; run protodactyl photo list --category <one of them>",
            protodactyl_photos::categories().join(", ")
        ),
    }
}

fn looks_like_id(query: &str) -> Option<&str> {
    let (category, number) = query.rsplit_once('-')?;
    let letters = !category.is_empty() && category.chars().all(|c| c.is_ascii_lowercase());
    let digits = number.len() >= 2 && number.chars().all(|c| c.is_ascii_digit());
    (letters && digits).then_some(category)
}

fn search(json: bool, query: &[String], category: Option<&str>, limit: usize) -> i32 {
    let joined = query.join(" ");
    if joined.chars().count() > MAX_QUERY_CHARS {
        let error = ProtodactylError::new(
            ErrorCode::Usage,
            format!("the search words are longer than {MAX_QUERY_CHARS} characters"),
        )
        .with_hint("search for a few subject words, for example: ramen");
        return emit_err(json, &error);
    }
    let normalised = joined
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let hits = protodactyl_photos::search_hits_in(protodactyl_photos::all(), &joined, category);
    let total = hits.len();
    let shown = total.min(limit);
    let mut before: Vec<String> = Vec::new();
    let mut after: Vec<String> = Vec::new();
    let bare = normalised.strip_prefix("photo:").unwrap_or(&normalised);
    if let Some(prefix) = looks_like_id(bare)
        && protodactyl_photos::get(bare).is_none()
    {
        before.push(format!(
            "no photo has the id {bare:?}; run protodactyl photo list --category {prefix} for the ids"
        ));
    }
    let only_category = total > 0
        && hits
            .iter()
            .all(|hit| hit.kind == protodactyl_photos::MatchKind::Category);
    let names_category = protodactyl_photos::words(bare)
        .iter()
        .any(|word| hits.iter().any(|hit| hit.entry.category == word.as_str()));
    if only_category && !names_category {
        let same = hits
            .iter()
            .all(|hit| hit.entry.category == hits[0].entry.category);
        let others = if same {
            format!("other {} photos", hits[0].entry.category)
        } else {
            "photos from the same categories".to_string()
        };
        before.push(format!(
            "no photo is tagged or titled {bare:?}; these are {others}"
        ));
    }
    if total == 0 {
        after.push(empty_guidance(&normalised, category));
    }
    if total > shown {
        after.push(format!(
            "{} more match; add --limit {total} to see them all",
            total - shown
        ));
    }
    if avatar_intent(&joined) {
        after.push(AVATAR_STEER.to_string());
    }
    let mut data = json!({
        "query": normalised,
        "total": total,
        "shown": shown,
        "results": hits[..shown].iter().map(hit_json).collect::<Vec<_>>(),
    });
    let notes: Vec<String> = before.iter().chain(after.iter()).cloned().collect();
    if !notes.is_empty() {
        data["hint"] = json!(notes.join("; "));
    }
    emit_ok(json, data, Vec::new(), || {
        let mut lines: Vec<String> = before.clone();
        lines.extend(hits[..shown].iter().map(hit_line));
        lines.extend(after.iter().cloned());
        lines.join("\n")
    })
}

struct Target {
    entry: &'static PhotoEntry,
    request: Option<String>,
    note: Option<String>,
}

fn normalise_target(target: &str) -> String {
    let trimmed = target.trim();
    let body = if trimmed.to_lowercase().starts_with("photo:") {
        &trimmed[6..]
    } else {
        trimmed
    };
    match body.split_once('/') {
        Some((head, seed)) => format!("photo:{}/{seed}", head.trim().to_lowercase()),
        None => format!("photo:{}", body.trim().to_lowercase()),
    }
}

fn resolve(target: &str) -> std::result::Result<Target, ProtodactylError> {
    let src = normalise_target(target);
    let index = protodactyl_photos::all();
    let parsed = protodactyl_model::parse_photo_src(index, &src).map_err(|error| {
        let message = if error.code == DiagCode::UnknownPhoto {
            format!("unknown photo {target:?}")
        } else {
            error.message.clone()
        };
        let mut failure = ProtodactylError::new(ErrorCode::InvalidValue, message);
        if let Some(hint) = error.hint {
            failure = failure.with_hint(hint);
        }
        failure
    })?;
    let missing = || {
        ProtodactylError::new(ErrorCode::InvalidValue, format!("unknown photo {target:?}"))
            .with_hint("run protodactyl photo list")
    };
    match parsed {
        PhotoRequest::Id(id) => Ok(Target {
            entry: protodactyl_photos::get(&id).ok_or_else(missing)?,
            request: None,
            note: None,
        }),
        PhotoRequest::Category(category) => {
            let entry = index
                .iter()
                .find(|entry| entry.category == category)
                .ok_or_else(missing)?;
            Ok(Target {
                entry,
                request: Some(src),
                note: Some(format!(
                    "takes the lowest unused photo of {category} on a screen; alone it gets {}",
                    entry.id
                )),
            })
        }
        PhotoRequest::Seeded { category, seed } => {
            let entry = protodactyl_model::photos::preferred(index, &category, &seed)
                .ok_or_else(missing)?;
            let mut note = format!(
                "prefers {id}; on a screen another request can take it, and this one then moves (pin photo:{id} to keep it); the same seed always asks for the same photo, a different seed for another",
                id = entry.id
            );
            let words = protodactyl_photos::words(&seed);
            if category == "people" && words.first().is_none_or(|word| word != "avatar") {
                note.push_str("; for an avatar write photo:people/avatar-<n> (one distinct seed per avatar; the same seed always gives the same photo); the bundled people photos are hands and distant figures, not portraits");
            }
            Ok(Target {
                entry,
                request: Some(src),
                note: Some(note),
            })
        }
    }
}

fn check_out(path: &Path) -> Result<()> {
    let webp = path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("webp"));
    if webp {
        return Ok(());
    }
    Err(ProtodactylError::new(
        ErrorCode::InvalidValue,
        format!(
            "{} is not a .webp path; photos are exported as the bundled WebP file",
            path.display()
        ),
    )
    .with_hint("use a .webp path"))
}

fn write_photo(path: &Path, id: &str) -> Result<String> {
    let bytes = protodactyl_photos::bytes(id).ok_or_else(|| {
        ProtodactylError::new(
            ErrorCode::Internal,
            format!("this build carries no bytes for photo {id}"),
        )
    })?;
    let full = std::path::absolute(path).map_err(|error| {
        ProtodactylError::new(
            ErrorCode::Io,
            format!("cannot resolve {}: {error}", path.display()),
        )
    })?;
    if let Some(parent) = full
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        std::fs::create_dir_all(parent).map_err(|error| {
            ProtodactylError::new(
                ErrorCode::Io,
                format!("cannot create {}: {error}", parent.display()),
            )
        })?;
    }
    std::fs::write(&full, bytes).map_err(|error| {
        ProtodactylError::new(
            ErrorCode::Io,
            format!("cannot write {}: {error}", full.display()),
        )
    })?;
    Ok(full.to_string_lossy().replace('\\', "/"))
}

fn show(json: bool, target: &str, out: Option<&Path>) -> Result<i32> {
    let found = resolve(target)?;
    if let Some(path) = out {
        check_out(path)?;
    }
    let written = match out {
        Some(path) => Some(write_photo(path, found.entry.id)?),
        None => None,
    };
    let entry = found.entry;
    let notice = protodactyl_photos::notice(entry.id);
    let mut data = entry_json(entry);
    data["width"] = json!(entry.width);
    data["height"] = json!(entry.height);
    data["author"] = json!(notice.map(|n| n.author));
    data["licence"] = json!(notice.map(|n| n.licence));
    data["source"] = json!(notice.map(|n| n.source));
    data["retrieved"] = json!(notice.map(|n| n.retrieved));
    data["pinned"] = json!(found.request.is_none());
    if let Some(request) = &found.request {
        data["request"] = json!(request);
    }
    if let Some(note) = &found.note {
        data["note"] = json!(note);
    }
    if let Some(path) = &written {
        data["out"] = json!(path);
    }
    Ok(emit_ok(json, data, Vec::new(), || {
        let field = |value: Option<&str>| value.unwrap_or("not recorded").to_string();
        let mut lines = vec![
            entry.title.to_string(),
            format!("{}  [{}]", entry.category, entry.tags.join(", ")),
            format!("src photo:{}", entry.id),
            format!("{}x{}", entry.width, entry.height),
            format!("Author: {}", field(notice.map(|n| n.author))),
            format!("Licence: {}", field(notice.map(|n| n.licence))),
            format!("Source: {}", field(notice.map(|n| n.source))),
            format!("Retrieved: {}", field(notice.map(|n| n.retrieved))),
        ];
        if let Some(request) = &found.request {
            lines.push(format!("request {request}"));
        }
        if let Some(note) = &found.note {
            lines.push(note.clone());
        }
        if let Some(path) = &written {
            lines.push(format!("wrote {} to {path}", entry.id));
        }
        lines.join("\n")
    }))
}

fn license(json: bool, id: Option<&str>) -> Result<i32> {
    let Some(target) = id else {
        let text = protodactyl_photos::notices();
        let data = json!({"text": text});
        return Ok(emit_ok(json, data, Vec::new(), || {
            text.trim_end().to_string()
        }));
    };
    let found = resolve(target)?;
    let entry = found.entry;
    let notice = protodactyl_photos::notice(entry.id);
    let data = json!({
        "id": entry.id,
        "title": entry.title,
        "author": notice.map(|n| n.author),
        "licence": notice.map(|n| n.licence),
        "source": notice.map(|n| n.source),
        "retrieved": notice.map(|n| n.retrieved),
    });
    Ok(emit_ok(json, data, Vec::new(), || {
        let field = |value: Option<&str>| value.unwrap_or("not recorded").to_string();
        [
            format!("{}  {}", entry.id, entry.title),
            format!("Author: {}", field(notice.map(|n| n.author))),
            format!("Source: {}", field(notice.map(|n| n.source))),
            format!("Licence: {}", field(notice.map(|n| n.licence))),
            format!("Retrieved: {}", field(notice.map(|n| n.retrieved))),
        ]
        .join("\n")
    }))
}

pub fn run(json: bool, command: PhotoCommand) -> i32 {
    match command {
        PhotoCommand::List { category } => list(json, category.as_deref()),
        PhotoCommand::Search {
            query,
            category,
            limit,
        } => search(json, &query, category.as_deref(), limit),
        PhotoCommand::Show { target, out } => match show(json, &target, out.as_deref()) {
            Ok(code) => code,
            Err(error) => emit_err(json, &error),
        },
        PhotoCommand::License { id } => match license(json, id.as_deref()) {
            Ok(code) => code,
            Err(error) => emit_err(json, &error),
        },
    }
}
