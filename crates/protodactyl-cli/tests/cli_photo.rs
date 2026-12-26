mod common;

use common::{copy_fixture, json_out, protodactyl};
use serde_json::{Value, json};

fn run(args: &[&str]) -> std::process::Output {
    let dir = tempfile::tempdir().unwrap();
    protodactyl(dir.path()).args(args).output().unwrap()
}

fn text(output: &std::process::Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

fn stderr(output: &std::process::Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

fn data(args: &[&str]) -> Value {
    let output = run(args);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output));
    json_out(&output)["data"].clone()
}

#[test]
fn photo_list_json_has_categories_and_count() {
    let value = data(&["--json", "photo", "list"]);
    let photos = value["photos"].as_array().unwrap();
    assert_eq!(value["count"].as_u64().unwrap() as usize, photos.len());
    assert_eq!(photos.len(), protodactyl_photos::all().len());
    let categories = value["categories"].as_array().unwrap();
    let names: Vec<&str> = categories
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, protodactyl_photos::categories());
    let total: u64 = categories
        .iter()
        .map(|c| c["count"].as_u64().unwrap())
        .sum();
    assert_eq!(total as usize, photos.len());
    for category in categories {
        let counted = photos
            .iter()
            .filter(|p| p["category"] == category["name"])
            .count() as u64;
        assert_eq!(counted, category["count"].as_u64().unwrap());
    }
    let first = &photos[0];
    let entry = protodactyl_photos::get(first["id"].as_str().unwrap()).unwrap();
    assert_eq!(first["category"], entry.category);
    assert_eq!(first["title"], entry.title);
    assert_eq!(first["tags"], json!(entry.tags));
    assert_eq!(first["src"], format!("photo:{}", entry.id));
}

#[test]
fn photo_list_filters_by_category_and_text_ends_with_a_summary() {
    let value = data(&["--json", "photo", "list", "--category", "food"]);
    let photos = value["photos"].as_array().unwrap();
    assert!(!photos.is_empty());
    assert!(photos.iter().all(|p| p["category"] == "food"));
    assert_eq!(value["count"].as_u64().unwrap() as usize, photos.len());
    assert_eq!(value["categories"].as_array().unwrap().len(), 1);

    let output = run(&["photo", "list", "--category", "food"]);
    assert_eq!(output.status.code(), Some(0));
    let body = text(&output);
    let lines: Vec<&str> = body.lines().collect();
    assert_eq!(lines.len(), photos.len() + 1);
    let first = protodactyl_photos::all()
        .iter()
        .find(|e| e.category == "food")
        .unwrap();
    assert_eq!(
        lines[0],
        format!(
            "{}  food  {}  [{}]",
            first.id,
            first.title,
            first.tags.join(", ")
        )
    );
    let last = lines.last().unwrap();
    assert_eq!(
        *last,
        format!(
            "{} photos in 1 category; use one as src photo:<id>, or photo:<category>/<words> for a matching one",
            photos.len()
        )
    );
}

#[test]
fn photo_list_rejects_an_unknown_category() {
    let output = run(&["photo", "list", "--category", "cars"]);
    assert_eq!(output.status.code(), Some(1));
    let message = stderr(&output);
    assert!(message.contains("food"), "{message}");
}

#[test]
fn photo_search_returns_src() {
    let value = data(&["--json", "photo", "search", "ramen"]);
    assert_eq!(value["query"], "ramen");
    let results = value["results"].as_array().unwrap();
    assert!(!results.is_empty());
    assert_eq!(results[0]["category"], "food");
    assert!(
        results[0]["src"]
            .as_str()
            .unwrap()
            .starts_with("photo:food-")
    );
    assert_eq!(
        results[0]["src"],
        format!("photo:{}", results[0]["id"].as_str().unwrap())
    );
    assert!(results[0]["tags"].is_array());
    assert!(results[0]["title"].is_string());
}

#[test]
fn photo_search_joins_words_limits_and_filters() {
    let limited = data(&["--json", "photo", "search", "food", "--limit", "3"]);
    assert_eq!(limited["results"].as_array().unwrap().len(), 3);
    assert_eq!(limited["query"], "food");
    let default = data(&["--json", "photo", "search", "food"]);
    assert_eq!(default["results"].as_array().unwrap().len(), 10);
    let joined = data(&["--json", "photo", "search", "miso", "ramen"]);
    assert_eq!(joined["query"], "miso ramen");
    let within = data(&["--json", "photo", "search", "ramen", "--category", "place"]);
    assert!(within["results"].as_array().unwrap().is_empty());
    let output = run(&["photo", "search"]);
    assert_ne!(output.status.code(), Some(0));
}

#[test]
fn photo_search_understands_what_agents_paste() {
    let by_id = data(&["--json", "photo", "search", "photo:food-03"]);
    assert_eq!(by_id["results"][0]["id"], "food-03");
    let by_request = data(&["--json", "photo", "search", "photo:food/ramen"]);
    let results = by_request["results"].as_array().unwrap();
    assert!(!results.is_empty());
    assert!(results.iter().all(|r| r["category"] == "food"));
    let plural = data(&["--json", "photo", "search", "burgers"]);
    assert!(!plural["results"].as_array().unwrap().is_empty());
}

#[test]
fn photo_search_text_lists_lines_and_explains_an_empty_result() {
    let output = run(&["photo", "search", "ramen", "--limit", "2"]);
    assert_eq!(output.status.code(), Some(0));
    let body = text(&output);
    let first = body.lines().next().unwrap();
    assert!(
        first.starts_with("photo:food-01  food  Bowl of shio ramen  ["),
        "{first}"
    );

    let guessed = run(&["photo", "search", "ramen", "--category", "place"]);
    assert_eq!(guessed.status.code(), Some(0));
    let body = text(&guessed);
    assert!(body.contains("no photos match"), "{body}");
    assert!(
        body.contains("protodactyl photo list --category food"),
        "{body}"
    );

    let none = run(&["photo", "search", "xyzzyq"]);
    assert_eq!(none.status.code(), Some(0));
    let body = text(&none);
    assert!(body.contains("no photos match"), "{body}");
    for category in protodactyl_photos::categories() {
        assert!(body.contains(category), "{body}");
    }
    let json = data(&["--json", "photo", "search", "xyzzyq"]);
    assert_eq!(json["results"], json!([]));
}

#[test]
fn photo_search_points_at_the_people_photos_for_avatar_words() {
    let people = protodactyl_photos::all()
        .iter()
        .filter(|entry| entry.category == "people")
        .count();
    for word in ["avatar", "user", "face"] {
        let value = data(&["--json", "photo", "search", word, "--limit", "500"]);
        let results = value["results"].as_array().unwrap();
        assert_eq!(results.len(), people, "{word}");
        assert!(results.iter().all(|r| r["category"] == "people"), "{word}");
        assert!(
            results.iter().all(|r| r["match"] == "category"),
            "{word}: {results:?}"
        );
        let body = text(&run(&["photo", "search", word]));
        assert!(body.contains("photo:people/avatar-1"), "{word}: {body}");
        assert!(
            body.contains("one distinct seed per avatar"),
            "{word}: {body}"
        );
        assert!(body.contains("not portraits"), "{word}: {body}");
    }
    let plain = text(&run(&["photo", "search", "ramen"]));
    assert!(!plain.contains("avatar"), "{plain}");
}

#[test]
fn photo_show_writes_webp() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("nested").join("a.webp");
    let output = protodactyl(dir.path())
        .args(["--json", "photo", "show", "food-01", "--out"])
        .arg(&target)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", text(&output));
    assert_eq!(
        std::fs::read(&target).unwrap(),
        protodactyl_photos::bytes("food-01").unwrap()
    );
    let value = json_out(&output);
    let written = value["data"]["out"].as_str().unwrap();
    assert!(std::path::Path::new(written).is_absolute(), "{written}");
    assert_eq!(
        std::fs::canonicalize(written).unwrap(),
        std::fs::canonicalize(&target).unwrap()
    );

    let png = dir.path().join("a.png");
    let output = protodactyl(dir.path())
        .args(["--json", "photo", "show", "food-01", "--out"])
        .arg(&png)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    let value = json_out(&output);
    assert_eq!(value["error"]["code"], "INVALID_VALUE");
    assert_eq!(value["error"]["hint"], "use a .webp path");
    assert!(!png.exists());

    let bare = dir.path().join("noext");
    let output = protodactyl(dir.path())
        .args(["photo", "show", "food-01", "--out"])
        .arg(&bare)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(!bare.exists());
}

#[test]
fn photo_show_names_author_licence_and_source() {
    let notice = protodactyl_photos::notice("food-01").unwrap();
    let entry = protodactyl_photos::get("food-01").unwrap();
    let value = data(&["--json", "photo", "show", "food-01"]);
    assert_eq!(value["id"], "food-01");
    assert_eq!(value["category"], "food");
    assert_eq!(value["title"], entry.title);
    assert_eq!(value["src"], "photo:food-01");
    assert_eq!(value["width"], entry.width);
    assert_eq!(value["height"], entry.height);
    assert_eq!(value["author"], notice.author);
    assert_eq!(value["licence"], notice.licence);
    assert_eq!(value["source"], notice.source);
    assert_eq!(value["retrieved"], notice.retrieved);
    assert!(value.get("request").is_none());
    assert!(value.get("out").is_none());

    let body = text(&run(&["photo", "show", "food-01"]));
    assert!(body.contains(entry.title), "{body}");
    assert!(body.contains("src photo:food-01"), "{body}");
    assert!(
        body.contains(&format!("{}x{}", entry.width, entry.height)),
        "{body}"
    );
    assert!(
        body.contains(&format!("Author: {}", notice.author)),
        "{body}"
    );
    assert!(
        body.contains(&format!("Licence: {}", notice.licence)),
        "{body}"
    );
    assert!(
        body.contains(&format!("Source: {}", notice.source)),
        "{body}"
    );
    assert!(
        body.contains(&format!("Retrieved: {}", notice.retrieved)),
        "{body}"
    );
    let with_prefix = text(&run(&["photo", "show", "photo:food-01"]));
    assert_eq!(body, with_prefix);
}

#[test]
fn photo_show_explains_requests() {
    let seeded = data(&["--json", "photo", "show", "photo:food/ramen"]);
    let id = seeded["id"].as_str().unwrap();
    assert_eq!(seeded["category"], "food");
    assert_eq!(seeded["request"], "photo:food/ramen");
    let note = seeded["note"].as_str().unwrap();
    assert_eq!(
        note,
        format!(
            "prefers {id}; on a screen another request can take it, and this one then moves (pin photo:{id} to keep it); the same seed always asks for the same photo, a different seed for another"
        )
    );
    let direct = data(&["--json", "photo", "show", id]);
    for key in [
        "id",
        "title",
        "author",
        "licence",
        "source",
        "retrieved",
        "width",
        "height",
        "tags",
        "src",
    ] {
        assert_eq!(seeded[key], direct[key], "{key}");
    }

    let bare = data(&["--json", "photo", "show", "photo:food"]);
    let first = protodactyl_photos::all()
        .iter()
        .find(|e| e.category == "food")
        .unwrap();
    assert_eq!(bare["id"], first.id);
    assert_eq!(bare["request"], "photo:food");
    assert_eq!(
        bare["note"],
        format!(
            "takes the lowest unused photo of food on a screen; alone it gets {}",
            first.id
        )
    );

    let body = text(&run(&["photo", "show", "photo:food/ramen"]));
    assert!(
        body.contains(&format!("prefers {id}; on a screen another request")),
        "{body}"
    );
    let body = text(&run(&["photo", "show", "photo:food"]));
    assert!(
        body.contains("takes the lowest unused photo of food"),
        "{body}"
    );

    let pinned = data(&["--json", "photo", "show", "photo:food-01"]);
    assert!(pinned.get("request").is_none());
}

#[test]
fn photo_show_steers_people_seeds_to_avatar_numbers() {
    let value = data(&["--json", "photo", "show", "photo:people/maria"]);
    let note = value["note"].as_str().unwrap();
    assert!(note.contains("photo:people/avatar-<n>"), "{note}");
    assert!(note.contains("one distinct seed per avatar"), "{note}");
    assert!(note.contains("not portraits"), "{note}");
    let food = data(&["--json", "photo", "show", "photo:food/ramen"]);
    assert!(!food["note"].as_str().unwrap().contains("avatar"));
}

#[test]
fn photo_show_refuses_what_it_cannot_find() {
    for target in ["ramen", "food-99", "photo:nowhere", "photo:food/"] {
        let output = run(&["--json", "photo", "show", target]);
        assert_eq!(output.status.code(), Some(2), "{target}");
        let value = json_out(&output);
        assert_eq!(value["error"]["code"], "INVALID_VALUE", "{target}");
        assert!(
            value["error"]["hint"].as_str().unwrap().len() > 10,
            "{target}"
        );
    }
    let output = run(&["--json", "photo", "show", "ramen"]);
    let value = json_out(&output);
    assert_eq!(value["error"]["message"], "unknown photo \"ramen\"");
    let hint = value["error"]["hint"].as_str().unwrap();
    assert!(hint.contains("photo:food/ramen"), "{hint}");
    assert!(hint.contains("protodactyl photo search ramen"), "{hint}");
}

#[test]
fn photo_license_prints_notices() {
    let output = run(&["photo", "license"]);
    assert_eq!(output.status.code(), Some(0));
    let body = text(&output);
    assert_eq!(body.trim_end(), protodactyl_photos::notices().trim_end());
    assert!(body.contains("food-01"));
    let value = data(&["--json", "photo", "license"]);
    assert_eq!(value["text"], protodactyl_photos::notices());
}

#[test]
fn unknown_photo_hint_names_fix() {
    let dir = copy_fixture("basic");
    let output = protodactyl(dir.path())
        .args([
            "node",
            "add",
            "login",
            "--parent",
            "root",
            "--type",
            "image",
            "--id",
            "hero",
            "--set",
            "src=photo:ramen",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2), "{}", text(&output));
    let value = json_out(&output);
    assert_eq!(value["error"]["code"], "VALIDATION_FAILED");
    let diagnostic = &value["error"]["details"]["diagnostics"][0];
    assert_eq!(diagnostic["code"], "UNKNOWN_PHOTO");
    assert!(
        diagnostic["hint"]
            .as_str()
            .unwrap()
            .contains("photo:food/ramen")
    );
    assert!(
        value["error"]["hint"]
            .as_str()
            .unwrap()
            .contains("photo:food/ramen")
    );
}

#[test]
fn every_photo_command_has_help() {
    let output = run(&["commands", "--json"]);
    let value = json_out(&output);
    let commands = value["data"].as_array().unwrap();
    for name in ["photo list", "photo search", "photo show", "photo license"] {
        let command = commands
            .iter()
            .find(|c| c["name"] == name)
            .unwrap_or_else(|| panic!("no command {name}"));
        assert!(
            command["about"].as_str().is_some_and(|s| !s.is_empty()),
            "{name}"
        );
        assert_eq!(command["writes"], false, "{name}");
        for arg in command["args"].as_array().unwrap() {
            assert!(
                arg["help"].as_str().is_some_and(|s| !s.is_empty()),
                "{name}: {arg}"
            );
        }
    }
    let list = commands.iter().find(|c| c["name"] == "photo list").unwrap();
    let category = list["args"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["name"] == "category")
        .unwrap();
    let values: Vec<&str> = category["values"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(values, protodactyl_photos::categories());
    for args in [
        vec!["photo", "--help"],
        vec!["photo", "list", "--help"],
        vec!["photo", "search", "--help"],
        vec!["photo", "show", "--help"],
        vec!["photo", "license", "--help"],
    ] {
        let output = run(&args);
        assert_eq!(output.status.code(), Some(0), "{args:?}");
        assert!(text(&output).lines().count() >= 3, "{args:?}");
    }
    let top = text(&run(&["--help"]));
    assert!(top.contains("photo"), "{top}");
}

fn feed_project() -> tempfile::TempDir {
    let dir = copy_fixture("basic");
    let screen = json!({
        "schema": "protodactyl/1",
        "id": "feed",
        "device": "iphone-15",
        "root": {
            "id": "root",
            "type": "frame",
            "layout": { "mode": "column", "gap": 8, "padding": 16 },
            "size": { "w": "fill", "h": "fill" },
            "children": [
                { "id": "hero", "type": "image", "src": "photo:food-01",
                  "size": { "w": "fill", "h": 160 } },
                { "id": "bad", "type": "image", "src": "photo:ramen",
                  "size": { "w": "fill", "h": 160 } }
            ]
        }
    });
    std::fs::write(
        dir.path().join("design/screens/feed.json"),
        serde_json::to_string_pretty(&screen).unwrap(),
    )
    .unwrap();
    dir
}

fn photo_commands_in(text: &str) -> Vec<Vec<String>> {
    let marker = "protodactyl photo ";
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find(marker) {
        rest = &rest[at + marker.len()..];
        let tokens: Vec<String> = rest
            .split_whitespace()
            .map(|t| t.trim_end_matches([',', '.', '?', ';', ')']).to_string())
            .collect();
        let Some(verb) = tokens.first() else { break };
        let take = match verb.as_str() {
            "search" => 2,
            "show" => {
                if tokens.get(2).is_some_and(|t| t == "--out") {
                    4
                } else {
                    2
                }
            }
            "list" => {
                if tokens.get(1).is_some_and(|t| t == "--category") {
                    3
                } else {
                    1
                }
            }
            "license" => 1,
            other => panic!("unknown photo command {other:?} in {text}"),
        };
        found.push(tokens.into_iter().take(take).collect());
    }
    found
}

#[test]
fn commands_named_in_hints_and_context_run() {
    let dir = feed_project();
    let out_dir = tempfile::tempdir().unwrap();
    let path = out_dir.path().join("exported.webp");

    let validate = protodactyl(dir.path())
        .args(["validate", "--json"])
        .output()
        .unwrap();
    assert_eq!(validate.status.code(), Some(2));
    let value = json_out(&validate);
    let hint = value["error"]["details"]["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|d| {
            d["hint"]
                .as_str()
                .filter(|h| h.contains("protodactyl photo"))
        })
        .unwrap_or_else(|| panic!("no photo hint in {value}"))
        .to_string();

    let screen = json!({
        "schema": "protodactyl/1",
        "id": "feed",
        "device": "iphone-15",
        "root": {
            "id": "root",
            "type": "frame",
            "size": { "w": "fill", "h": "fill" },
            "children": [
                { "id": "hero", "type": "image", "src": "photo:food-01",
                  "size": { "w": "fill", "h": 160 } }
            ]
        }
    });
    std::fs::write(
        dir.path().join("design/screens/feed.json"),
        serde_json::to_string_pretty(&screen).unwrap(),
    )
    .unwrap();
    let context = protodactyl(dir.path())
        .args(["context", "feed"])
        .output()
        .unwrap();
    assert_eq!(context.status.code(), Some(0));
    let line = text(&context)
        .lines()
        .find(|l| l.contains("protodactyl photo show"))
        .unwrap_or_else(|| panic!("no photo line in context"))
        .to_string();

    let mut commands = photo_commands_in(&hint);
    commands.extend(photo_commands_in(&line));
    assert!(commands.iter().any(|c| c[0] == "search"), "{commands:?}");
    assert!(commands.iter().any(|c| c[0] == "show"), "{commands:?}");
    let license = line.contains("protodactyl photo license");
    assert!(license);
    commands.push(vec!["license".to_string()]);
    commands.push(vec!["list".to_string()]);
    for command in commands {
        let args: Vec<String> = command
            .iter()
            .map(|a| {
                if a == "<path>" {
                    path.to_string_lossy().into_owned()
                } else {
                    a.clone()
                }
            })
            .collect();
        let output = protodactyl(dir.path())
            .arg("photo")
            .args(&args)
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(0),
            "{args:?}: {}",
            stderr(&output)
        );
    }
    assert_eq!(
        std::fs::read(&path).unwrap(),
        protodactyl_photos::bytes("food-01").unwrap()
    );
}

fn is_people(id: &str) -> bool {
    protodactyl_photos::get(id).is_some_and(|entry| entry.category == "people")
}

#[test]
fn photo_search_refuses_a_zero_limit_and_a_long_query() {
    let output = run(&["photo", "search", "ramen", "--limit", "0"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("--limit must be at least 1"),
        "{}",
        stderr(&output)
    );
    let long = "ramen ".repeat(40);
    let output = run(&["--json", "photo", "search", long.trim()]);
    assert_eq!(output.status.code(), Some(1));
    let value = json_out(&output);
    assert_eq!(value["error"]["code"], "USAGE");
    assert!(value["error"]["message"].as_str().unwrap().contains("200"));
}

#[test]
fn photo_search_says_how_many_more_there_are() {
    let value = data(&["--json", "photo", "search", "food", "--limit", "3"]);
    let total = value["total"].as_u64().unwrap();
    assert!(total > 3);
    assert_eq!(value["shown"], 3);
    assert_eq!(value["results"].as_array().unwrap().len(), 3);
    let body = text(&run(&["photo", "search", "food", "--limit", "3"]));
    assert!(
        body.contains(&format!(
            "{} more match; add --limit {total} to see them all",
            total - 3
        )),
        "{body}"
    );
    let all = data(&["--json", "photo", "search", "food", "--limit", "500"]);
    assert_eq!(all["total"], all["shown"]);
    let body = text(&run(&["photo", "search", "food", "--limit", "500"]));
    assert!(!body.contains("more match"), "{body}");
}

#[test]
fn photo_search_for_an_id_that_does_not_exist_says_so() {
    let body = text(&run(&["photo", "search", "people-99"]));
    let first = body.lines().next().unwrap();
    assert!(
        first.starts_with("no photo has the id \"people-99\""),
        "{body}"
    );
    assert!(
        first.contains("protodactyl photo list --category people"),
        "{body}"
    );
    let real = text(&run(&["photo", "search", "people-01"]));
    assert!(!real.contains("no photo has the id"), "{real}");
}

#[test]
fn photo_search_marks_category_only_matches() {
    let value = data(&["--json", "photo", "search", "sushi"]);
    let results = value["results"].as_array().unwrap();
    assert!(!results.is_empty());
    assert!(results.iter().all(|r| r["match"] == "category"));
    let body = text(&run(&["photo", "search", "sushi"]));
    let first = body.lines().next().unwrap();
    assert_eq!(
        first,
        "no photo is tagged or titled \"sushi\"; these are other food photos"
    );
    assert!(
        body.lines().nth(1).unwrap().ends_with("(category match)"),
        "{body}"
    );
    let real = data(&["--json", "photo", "search", "ramen"]);
    assert_eq!(real["results"][0]["match"], "tag");
    let ramen = text(&run(&["photo", "search", "ramen"]));
    assert!(!ramen.contains("category match"), "{ramen}");
    assert!(!ramen.contains("no photo is tagged"), "{ramen}");
    let by_category = text(&run(&["photo", "search", "food"]));
    assert!(!by_category.contains("no photo is tagged"), "{by_category}");
    let id = data(&["--json", "photo", "search", "photo:food-03"]);
    assert_eq!(id["results"][0]["match"], "id");
}

#[test]
fn photo_show_accepts_the_same_spellings_search_does() {
    let plain = text(&run(&["photo", "show", "food-01"]));
    for spelling in ["PHOTO:FOOD-01", "Food-01", " photo:food-01 "] {
        let output = run(&["photo", "show", spelling]);
        assert_eq!(output.status.code(), Some(0), "{spelling}");
        assert_eq!(text(&output), plain, "{spelling}");
    }
    let seeded = text(&run(&["photo", "show", "photo:food/ramen"]));
    let shouting = text(&run(&["photo", "show", "PHOTO:FOOD/ramen"]));
    assert_eq!(seeded, shouting);
    let output = run(&["--json", "photo", "show", "PHOTO:NOWHERE"]);
    assert_eq!(output.status.code(), Some(2));
    let hint = json_out(&output)["error"]["hint"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(!hint.contains("photo:photo"), "{hint}");
    assert!(!hint.contains("search photo"), "{hint}");
}

#[test]
fn photo_show_json_says_whether_the_photo_is_pinned() {
    assert_eq!(
        data(&["--json", "photo", "show", "food-01"])["pinned"],
        true
    );
    assert_eq!(
        data(&["--json", "photo", "show", "photo:food-01"])["pinned"],
        true
    );
    assert_eq!(
        data(&["--json", "photo", "show", "photo:food/ramen"])["pinned"],
        false
    );
    assert_eq!(
        data(&["--json", "photo", "show", "photo:food"])["pinned"],
        false
    );
}

#[test]
fn photo_license_for_one_photo_prints_its_entry() {
    let shown = data(&["--json", "photo", "show", "food-01"]);
    let one = data(&["--json", "photo", "license", "food-01"]);
    for key in ["id", "title", "author", "licence", "source", "retrieved"] {
        assert_eq!(one[key], shown[key], "{key}");
    }
    assert!(one.get("text").is_none());
    let body = text(&run(&["photo", "license", "food-01"]));
    assert_eq!(body.lines().count(), 5, "{body}");
    assert!(body.starts_with("food-01  Bowl of shio ramen\n"), "{body}");
    assert!(body.contains("Licence: CC0 1.0 Universal"), "{body}");
    let output = run(&["--json", "photo", "license", "food-99"]);
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn real_photos_carry_their_own_notices() {
    let real = data(&["--json", "photo", "show", "food-01"]);
    assert_eq!(real["author"], "Ocdp");
    assert_eq!(real["licence"], "CC0 1.0 Universal");
    assert_eq!(
        real["source"],
        "https://commons.wikimedia.org/wiki/File:Shio_Ramen_001.jpg"
    );
    assert_eq!(real["retrieved"], "2026-12-24");
    let second = data(&["--json", "photo", "show", "people-02"]);
    assert_eq!(second["title"], "Hand on a backlit keyboard");
    assert_eq!(second["author"], "Peter Placzek");
    assert_eq!(second["licence"], "CC0 1.0 Universal");
    assert_eq!(
        second["source"],
        "https://commons.wikimedia.org/wiki/File:Computer_Keyboard_Simultaneous_Keys_Above.jpg"
    );
    assert_eq!(second["retrieved"], "2026-12-25");
    for entry in protodactyl_photos::all() {
        assert!(!entry.title.ends_with("(generated)"), "{}", entry.id);
    }
}

fn find_node<'a>(tree: &'a Value, id: &str) -> Option<&'a Value> {
    if tree["id"] == id {
        return Some(tree);
    }
    tree["children"]
        .as_array()?
        .iter()
        .find_map(|child| find_node(child, id))
}

fn avatar_project(srcs: &[(&str, String)]) -> tempfile::TempDir {
    let dir = copy_fixture("basic");
    let children: Vec<Value> = srcs
        .iter()
        .map(|(id, src)| {
            json!({ "id": id, "type": "image", "src": src, "size": { "w": 56, "h": 56 } })
        })
        .collect();
    let screen = json!({
        "schema": "protodactyl/1",
        "id": "feed",
        "device": "iphone-15",
        "root": {
            "id": "root",
            "type": "frame",
            "layout": { "mode": "column", "gap": 8, "padding": 16 },
            "size": { "w": "fill", "h": "fill" },
            "safeArea": ["top"],
            "children": children
        }
    });
    std::fs::write(
        dir.path().join("design/screens/feed.json"),
        serde_json::to_string_pretty(&screen).unwrap(),
    )
    .unwrap();
    dir
}

fn inspected_photo(dir: &std::path::Path, id: &str) -> String {
    let output = protodactyl(dir)
        .args(["inspect", "feed", "--json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", text(&output));
    let value = json_out(&output);
    find_node(&value["data"]["root"], id).unwrap()["photo"]["id"]
        .as_str()
        .unwrap()
        .to_string()
}

#[test]
fn following_the_hints_for_four_avatars_gives_four_different_people_photos() {
    let ids = ["a1", "a2", "a3", "a4"];
    let written: Vec<(&str, String)> = ids
        .iter()
        .enumerate()
        .map(|(i, id)| (*id, format!("photo:avatar-{}", i + 1)))
        .collect();
    let dir = avatar_project(&written);
    let validate = protodactyl(dir.path())
        .args(["validate", "--json"])
        .output()
        .unwrap();
    assert_eq!(validate.status.code(), Some(2));
    let value = json_out(&validate);
    let diagnostics = value["error"]["details"]["diagnostics"].as_array().unwrap();
    assert_eq!(diagnostics.len(), 4);
    let mut fixed: Vec<(&str, String)> = Vec::new();
    for (i, id) in ids.iter().enumerate() {
        let diagnostic = diagnostics
            .iter()
            .find(|d| d["details"]["node"] == format!("feed/{id}"))
            .unwrap();
        let hint = diagnostic["hint"].as_str().unwrap();
        let after = hint
            .split("did you mean ")
            .nth(1)
            .unwrap_or_else(|| panic!("{hint}"));
        let suggestion = after.split('?').next().unwrap().to_string();
        assert_eq!(
            suggestion,
            format!("photo:people/avatar-{}", i + 1),
            "{hint}"
        );
        fixed.push((id, suggestion));
    }
    let dir = avatar_project(&fixed);
    let picked: Vec<String> = ids
        .iter()
        .map(|id| inspected_photo(dir.path(), id))
        .collect();
    let distinct: std::collections::BTreeSet<&String> = picked.iter().collect();
    assert_eq!(distinct.len(), 4, "{picked:?}");
    assert!(picked.iter().all(|id| is_people(id)), "{picked:?}");
}

#[test]
fn unmatched_people_seeds_reach_people_photos_and_show_agrees_with_inspect() {
    for seed in ["maria", "customer", "avatar1", "user1", "jo-smith"] {
        let request = format!("photo:people/{seed}");
        let dir = avatar_project(&[("one", request.clone())]);
        let inspected = inspected_photo(dir.path(), "one");
        assert!(is_people(&inspected), "{seed}: {inspected}");
        let shown = data(&["--json", "photo", "show", &request]);
        assert_eq!(shown["id"], inspected.as_str(), "{seed}");
    }
}
