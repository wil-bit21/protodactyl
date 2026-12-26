mod common;

use common::{json_out, protodactyl};

fn run(args: &[&str]) -> std::process::Output {
    let dir = tempfile::tempdir().unwrap();
    protodactyl(dir.path()).args(args).output().unwrap()
}

fn text(output: &std::process::Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

#[test]
fn icon_list_json_has_license_and_count() {
    let output = run(&["--json", "icon", "list"]);
    assert_eq!(output.status.code(), Some(0));
    let value = json_out(&output);
    let data = &value["data"];
    assert_eq!(data["set"], "lucide");
    assert_eq!(data["license"], "ISC");
    assert!(!data["version"].as_str().unwrap().is_empty());
    assert_eq!(data["sourceSha256"].as_str().unwrap().len(), 64);
    let names = data["names"].as_array().unwrap();
    assert!(data["count"].as_u64().unwrap() >= 1400);
    assert_eq!(data["count"].as_u64().unwrap() as usize, names.len());
    assert!(names.iter().any(|name| name == "search"));
}

#[test]
fn icon_list_text_is_one_name_per_line_and_nothing_else() {
    let output = run(&["icon", "list"]);
    assert_eq!(output.status.code(), Some(0));
    let body = text(&output);
    let lines: Vec<&str> = body.lines().collect();
    assert!(lines.len() >= 1400);
    assert!(lines.iter().all(|line| {
        !line.is_empty()
            && line
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    }));
    assert!(lines.contains(&"search"));
    assert!(output.stderr.is_empty());
}

#[test]
fn icon_search_returns_ranked_names() {
    let output = run(&["--json", "icon", "search", "search"]);
    assert_eq!(output.status.code(), Some(0));
    let value = json_out(&output);
    assert_eq!(value["data"]["query"], "search");
    let results = value["data"]["results"].as_array().unwrap();
    assert_eq!(results.len(), 20);
    assert_eq!(results[0]["name"], "search");
    assert!(results[0]["tags"].is_array());
    let limited = json_out(&run(&[
        "--json", "icon", "search", "search", "--limit", "3",
    ]));
    assert_eq!(limited["data"]["results"].as_array().unwrap().len(), 3);
}

#[test]
fn icon_search_joins_words_and_reports_synonyms_and_aliases() {
    let cart = json_out(&run(&["--json", "icon", "search", "cart"]));
    let first = &cart["data"]["results"][0];
    assert_eq!(first["name"], "shopping-cart");
    assert_eq!(first["via"], "synonym");
    let home = json_out(&run(&["--json", "icon", "search", "home"]));
    let first = &home["data"]["results"][0];
    assert_eq!(first["name"], "house");
    assert_eq!(first["via"], "alias");
    let exact = json_out(&run(&["--json", "icon", "search", "search"]));
    assert!(exact["data"]["results"][0].get("via").is_none());
    let words = json_out(&run(&["--json", "icon", "search", "shopping", "cart"]));
    assert_eq!(words["data"]["query"], "shopping cart");
    assert_eq!(words["data"]["results"][0]["name"], "shopping-cart");
}

#[test]
fn icon_search_text_lists_name_tags_and_marker() {
    let body = text(&run(&["icon", "search", "cart", "--limit", "2"]));
    let first = body.lines().next().unwrap();
    assert!(first.starts_with("shopping-cart"), "{first}");
    assert!(first.contains("(synonym)"), "{first}");
    assert_eq!(body.lines().count(), 2);
    let none = run(&["icon", "search", "zzzzqqq"]);
    assert_eq!(none.status.code(), Some(0));
    assert!(text(&none).contains("no icons match"));
}

#[test]
fn icon_search_without_words_is_a_usage_error() {
    let output = run(&["icon", "search"]);
    assert_ne!(output.status.code(), Some(0));
}

#[test]
fn icon_show_writes_svg() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("out").join("search.svg");
    let output = protodactyl(dir.path())
        .args(["icon", "show", "search", "--out"])
        .arg(&path)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    let svg = std::fs::read_to_string(&path).unwrap();
    assert!(svg.starts_with("<svg"), "{svg}");
    assert!(svg.contains("viewBox=\"0 0 24 24\""));
    assert!(svg.contains("stroke=\"#000000\""));
    assert!(!svg.contains("currentColor"));
}

#[test]
fn icon_show_prints_svg_and_accepts_prefix_and_alias() {
    let plain = run(&["icon", "show", "search"]);
    assert_eq!(plain.status.code(), Some(0));
    assert!(text(&plain).starts_with("<svg"));
    assert_eq!(text(&plain), text(&run(&["icon", "show", "lucide:search"])));
    assert_eq!(
        text(&run(&["icon", "show", "home"])),
        text(&run(&["icon", "show", "house"]))
    );
    let value = json_out(&run(&["--json", "icon", "show", "home"]));
    assert_eq!(value["data"]["name"], "house");
    assert!(value["data"]["svg"].as_str().unwrap().starts_with("<svg"));
}

#[test]
fn icon_show_unknown_name_names_the_closest() {
    let output = run(&["--json", "icon", "show", "serch"]);
    assert_eq!(output.status.code(), Some(2));
    let value = json_out(&output);
    assert_eq!(value["error"]["code"], "INVALID_VALUE");
    let hint = value["error"]["hint"].as_str().unwrap();
    assert!(hint.contains("\"search\""), "{hint}");
    assert!(hint.contains("protodactyl icon search"), "{hint}");
}

#[test]
fn icon_license_prints_both_texts() {
    let output = run(&["icon", "license"]);
    assert_eq!(output.status.code(), Some(0));
    let body = text(&output);
    assert!(body.contains("ISC"));
    assert!(body.contains("MIT"));
}
