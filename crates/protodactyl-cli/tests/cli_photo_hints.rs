mod common;

use common::{copy_fixture, json_out, protodactyl};
use serde_json::json;

const BAD: [&str; 6] = [
    "photo:ramen",
    "photo:avatar-1",
    "photo:food-99",
    "photo:zzzz",
    "photo:foodd/ramen",
    "photo:Sushi",
];

fn project() -> tempfile::TempDir {
    let dir = copy_fixture("basic");
    let children: Vec<_> = BAD
        .iter()
        .enumerate()
        .map(|(at, src)| {
            json!({ "id": format!("bad{at}"), "type": "image", "src": src,
                    "size": { "w": "fill", "h": 80 } })
        })
        .collect();
    let screen = json!({
        "schema": "protodactyl/1",
        "id": "feed",
        "device": "iphone-15",
        "root": {
            "id": "root",
            "type": "frame",
            "size": { "w": "fill", "h": "fill" },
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

fn commands_in(text: &str) -> Vec<Vec<String>> {
    let marker = "protodactyl photo ";
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find(marker) {
        rest = &rest[at + marker.len()..];
        let tokens: Vec<String> = rest
            .split_whitespace()
            .map(|t| t.trim_end_matches([',', '.', '?', ';', ')']).to_string())
            .collect();
        let take = match tokens.first().map(String::as_str) {
            Some("search") => 2,
            Some("list") if tokens.get(1).is_some_and(|t| t == "--category") => 3,
            Some("list") => 1,
            other => panic!("unexpected photo command {other:?} in {text}"),
        };
        found.push(tokens.into_iter().take(take).collect());
    }
    found
}

#[test]
fn every_command_in_an_unknown_photo_hint_runs_as_written() {
    let dir = project();
    let validate = protodactyl(dir.path())
        .args(["validate", "--json"])
        .output()
        .unwrap();
    assert_eq!(validate.status.code(), Some(2));
    let value = json_out(&validate);
    let diagnostics = value["error"]["details"]["diagnostics"].as_array().unwrap();
    let mut commands = Vec::new();
    for diagnostic in diagnostics {
        if diagnostic["code"] == "UNKNOWN_PHOTO"
            && let Some(hint) = diagnostic["hint"].as_str()
        {
            commands.extend(commands_in(hint));
        }
    }
    assert!(commands.iter().any(|c| c[0] == "search"), "{commands:?}");
    assert!(commands.iter().any(|c| c[0] == "list"), "{commands:?}");
    assert!(commands.len() >= 5, "{commands:?}");
    for command in commands {
        let output = protodactyl(dir.path())
            .arg("photo")
            .args(&command)
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(0),
            "{command:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(!output.stdout.is_empty(), "{command:?}");
    }
}

#[test]
fn the_search_a_hint_names_finds_the_photo_it_suggests() {
    let dir = project();
    for (word, category) in [("ramen", "food"), ("avatar", "people")] {
        let output = protodactyl(dir.path())
            .args(["photo", "search", word, "--json"])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(0));
        let value = json_out(&output);
        let results = value["data"]["results"]
            .as_array()
            .unwrap_or_else(|| panic!("{value}"));
        assert!(!results.is_empty(), "{word}");
        assert_eq!(results[0]["category"], category, "{word}: {results:?}");
    }
}
