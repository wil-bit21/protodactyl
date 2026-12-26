mod common;

use std::fs;

use common::*;
use protodactyl_model::{Assets, DiskAssets};
use serde_json::Value;

const HOST: &str = "127.0.0.1:4600";
const DISK_BYTES: &[u8] = b"not a bundled photo";

fn header(response: &axum::http::Response<axum::body::Body>, name: &str) -> String {
    response
        .headers()
        .get(name)
        .map(|value| value.to_str().unwrap().to_string())
        .unwrap_or_default()
}

fn project_with_disk_photo() -> tempfile::TempDir {
    let project = temp_project("basic");
    let folder = project.path().join("design/.protodactyl/photos");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("food-01.webp"), DISK_BYTES).unwrap();
    fs::write(folder.join("mine.webp"), DISK_BYTES).unwrap();
    fs::write(folder.join("notes.txt"), DISK_BYTES).unwrap();
    project
}

#[tokio::test]
async fn photo_files_are_served_from_the_bundle() {
    let app = test_router("basic", "tok");
    let response = get(
        &app,
        "/api/files/.protodactyl/photos/food-01.webp",
        HOST,
        Some("tok"),
    )
    .await;
    assert_eq!(response.status(), 200);
    assert_eq!(header(&response, "content-type"), "image/webp");
    assert_eq!(
        header(&response, "cache-control"),
        "public, max-age=31536000, immutable"
    );
    let body = body_bytes(response).await;
    assert_eq!(body, protodactyl_photos::bytes("food-01").unwrap());
    let key = protodactyl_model::photo_key("nature-04");
    let response = get(&app, &format!("/api/files/{key}"), HOST, Some("tok")).await;
    assert_eq!(response.status(), 200);
    assert_eq!(
        body_bytes(response).await,
        protodactyl_photos::bytes("nature-04").unwrap()
    );
}

const PREFIX_CASES: [&str; 14] = [
    ".protodactyl/photos/food-01.webp",
    ".protodactyl/photos/mine.webp",
    ".protodactyl/photos/notes.txt",
    ".protodactyl/photos/FOOD-01.webp",
    ".protodactyl/photos/food-01.WEBP",
    ".protodactyl/photos/food-01.webp.",
    ".PROTODACTYL/photos/food-01.webp",
    ".protodactyl/Photos/food-01.webp",
    ".Protodactyl/PHOTOS/mine.webp",
    ".protodactyl./photos/food-01.webp",
    ".protodactyl/photos./food-01.webp",
    ".protodactyl /photos /mine.webp",
    ".protodactyl. ./photos.. /food-01.webp",
    ".protodactyl/photos/sub/food-01.webp",
];

#[tokio::test]
async fn photo_prefix_never_reads_disk() {
    let project = project_with_disk_photo();
    let app = router_for_root(project.path(), "tok");
    let bundled = protodactyl_photos::bytes("food-01").unwrap();
    let disk = DiskAssets::new(project.path().join("design"));
    for case in PREFIX_CASES {
        let path = format!("/api/files/{}", case.replace(' ', "%20"));
        let response = get(&app, &path, HOST, Some("tok")).await;
        let status = response.status().as_u16();
        let body = body_bytes(response).await;
        assert_ne!(body, DISK_BYTES, "{case}");
        let model = disk.read(case);
        assert_ne!(model.as_deref(), Some(DISK_BYTES), "{case}");
        match model {
            Some(bytes) => {
                assert_eq!(status, 200, "{case}");
                assert_eq!(body, bytes, "{case}");
                assert_eq!(body, bundled, "{case}");
            }
            None => {
                assert_eq!(status, 404, "{case}");
                assert!(body.is_empty(), "{case}");
            }
        }
    }
    let exact = get(
        &app,
        "/api/files/.protodactyl/photos/food-01.webp",
        HOST,
        Some("tok"),
    )
    .await;
    assert_eq!(body_bytes(exact).await, bundled);
}

#[tokio::test]
async fn unknown_photo_id_is_404() {
    let app = test_router("basic", "tok");
    for key in [
        ".protodactyl/photos/food-00.webp",
        ".protodactyl/photos/.webp",
        ".protodactyl/photos/food-01",
        ".protodactyl/photos/food-01.png",
        ".protodactyl/photos/",
        ".protodactyl/photos",
    ] {
        let response = get(&app, &format!("/api/files/{key}"), HOST, Some("tok")).await;
        assert_eq!(response.status(), 404, "{key}");
        assert!(body_bytes(response).await.is_empty(), "{key}");
    }
}

#[tokio::test]
async fn photo_files_need_the_token_like_every_file() {
    let app = test_router("basic", "tok");
    let with = get(&app, "/api/files/screens/login.json", HOST, Some("tok"))
        .await
        .status();
    let without = get(&app, "/api/files/screens/login.json", HOST, None)
        .await
        .status();
    let photo = get(
        &app,
        "/api/files/.protodactyl/photos/food-01.webp",
        HOST,
        None,
    )
    .await
    .status();
    assert_eq!(with, 200);
    assert_eq!(photo, without);
}

#[tokio::test]
async fn only_bundled_photos_may_be_cached() {
    let app = test_router("basic", "tok");
    for (path, status) in [
        ("/api/files/screens/login.json", 200),
        ("/api/files/.protodactyl/photos/food-00.webp", 404),
    ] {
        let response = get(&app, path, HOST, Some("tok")).await;
        assert_eq!(response.status(), status, "{path}");
        assert_eq!(header(&response, "cache-control"), "no-store", "{path}");
    }
}

async fn photos(app: &axum::Router, query: &str) -> Value {
    let response = get(app, &format!("/api/photos{query}"), HOST, Some("tok")).await;
    assert_eq!(response.status(), 200, "{query}");
    body_json(response).await
}

#[tokio::test]
async fn api_photos_lists_categories_and_entries() {
    let app = test_router("basic", "tok");
    let all = protodactyl_photos::all();
    let answer = photos(&app, "?limit=500").await;
    let categories = answer["categories"].as_array().unwrap();
    let names: Vec<&str> = categories
        .iter()
        .map(|category| category["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, protodactyl_photos::categories());
    for category in categories {
        let name = category["name"].as_str().unwrap();
        let count = all.iter().filter(|entry| entry.category == name).count();
        assert_eq!(category["count"], count, "{name}");
    }
    let results = answer["results"].as_array().unwrap();
    assert_eq!(results.len(), all.len());
    let ids: Vec<&str> = results
        .iter()
        .map(|entry| entry["id"].as_str().unwrap())
        .collect();
    let want: Vec<&str> = all.iter().map(|entry| entry.id).collect();
    assert_eq!(ids, want);
    let first = &results[0];
    let entry = protodactyl_photos::get("food-01").unwrap();
    assert_eq!(first["id"], "food-01");
    assert_eq!(first["category"], entry.category);
    assert_eq!(first["title"], entry.title);
    assert_eq!(first["src"], "photo:food-01");
    assert_eq!(first["url"], "/api/files/.protodactyl/photos/food-01.webp");
    let tags: Vec<&str> = first["tags"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tag| tag.as_str().unwrap())
        .collect();
    assert_eq!(tags, entry.tags);
    let mut fields: Vec<&str> = first
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    fields.sort_unstable();
    assert_eq!(
        fields,
        [
            "author", "category", "id", "licence", "src", "tags", "title", "url"
        ]
    );
    for result in results {
        let notice = protodactyl_photos::notice(result["id"].as_str().unwrap()).unwrap();
        assert_eq!(result["author"], notice.author);
        assert_eq!(result["licence"], notice.licence);
    }
    let fetched = get(&app, first["url"].as_str().unwrap(), HOST, Some("tok")).await;
    assert_eq!(fetched.status(), 200);
    assert_eq!(
        body_bytes(fetched).await,
        protodactyl_photos::bytes("food-01").unwrap()
    );
    let nature = photos(&app, "?category=nature").await;
    let nature_results = nature["results"].as_array().unwrap();
    assert!(!nature_results.is_empty());
    assert!(
        nature_results
            .iter()
            .all(|entry| entry["category"] == "nature")
    );
    assert_eq!(
        nature_results.len(),
        all.iter()
            .filter(|entry| entry.category == "nature")
            .count()
    );
    assert_eq!(nature["categories"], answer["categories"]);
}

#[tokio::test]
async fn api_photos_searches() {
    let app = test_router("basic", "tok");
    let answer = photos(&app, "?q=ramen").await;
    let results = answer["results"].as_array().unwrap();
    assert!(!results.is_empty());
    assert_eq!(results[0]["category"], "food");
    let want: Vec<&str> = protodactyl_photos::search("ramen", None, 100)
        .iter()
        .map(|entry| entry.id)
        .collect();
    let got: Vec<&str> = results
        .iter()
        .map(|entry| entry["id"].as_str().unwrap())
        .collect();
    assert_eq!(got, want);
    assert!(got.len() < protodactyl_photos::all().len());
    let narrowed = photos(&app, "?q=ramen&category=nature").await;
    assert!(
        narrowed["results"]
            .as_array()
            .unwrap()
            .iter()
            .all(|entry| entry["category"] == "nature")
    );
    let nothing = photos(&app, "?q=zzzzqqqq").await;
    assert_eq!(nothing["results"].as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn api_photos_unknown_category_is_400() {
    let app = test_router("basic", "tok");
    let response = get(&app, "/api/photos?category=cars", HOST, Some("tok")).await;
    assert_eq!(response.status(), 400);
    let body = body_json(response).await;
    assert_eq!(body["ok"], false);
    assert_eq!(body["error"]["code"], "INVALID_VALUE");
    assert_eq!(body["error"]["message"], "unknown photo category \"cars\"");
    let hint = format!(
        "categories: {}; or leave category out",
        protodactyl_photos::categories().join(", ")
    );
    assert_eq!(body["error"]["hint"], hint);
}

#[tokio::test]
async fn api_photos_limit_is_capped() {
    let app = test_router("basic", "tok");
    let total = protodactyl_photos::all().len();
    let three = photos(&app, "?limit=3").await;
    assert_eq!(three["results"].as_array().unwrap().len(), 3);
    let default = photos(&app, "").await;
    assert_eq!(default["results"].as_array().unwrap().len(), total.min(100));
    let huge = photos(&app, "?limit=999999").await;
    assert_eq!(huge["results"].as_array().unwrap().len(), total.min(500));
    let zero = photos(&app, "?limit=0").await;
    assert_eq!(zero["results"].as_array().unwrap().len(), 1);
    let searched = photos(&app, "?q=food&limit=2").await;
    assert_eq!(searched["results"].as_array().unwrap().len(), 2);
}
