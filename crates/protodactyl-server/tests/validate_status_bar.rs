mod common;

use common::{body_json, get, router_for_root, temp_project};
use serde_json::{Value, json};

const HOST: &str = "127.0.0.1:4600";

fn screen(id: &str, safe_area: bool) -> String {
    let mut root = json!({
        "id": "root",
        "type": "frame",
        "layout": {"mode": "column", "padding": [0, 24, 24, 24]},
        "size": {"w": "fill", "h": "fill"},
        "children": [
            {"id": "headline", "type": "text", "text": "Welcome back"}
        ]
    });
    if safe_area {
        root["safeArea"] = json!(["top"]);
    }
    json!({
        "schema": "protodactyl/1",
        "id": id,
        "name": id,
        "device": "pixel-8",
        "root": root
    })
    .to_string()
}

fn under_status_bar(validate: &Value) -> Vec<Value> {
    validate["diagnostics"]
        .as_array()
        .unwrap_or_else(|| panic!("{validate}"))
        .iter()
        .filter(|d| d["code"] == "CONTENT_UNDER_STATUS_BAR")
        .cloned()
        .collect()
}

#[tokio::test]
async fn the_editor_validate_reports_content_under_the_status_bar() {
    let project = temp_project("basic");
    let screens = project.path().join("design/screens");
    std::fs::write(screens.join("covered.json"), screen("covered", false)).unwrap();
    std::fs::write(screens.join("reserved.json"), screen("reserved", true)).unwrap();
    let app = router_for_root(project.path(), "tok");
    let validate = body_json(get(&app, "/api/validate", HOST, Some("tok")).await).await;
    let found = under_status_bar(&validate);
    assert_eq!(found.len(), 1, "{validate}");
    assert_eq!(found[0]["severity"], "warning");
    assert_eq!(found[0]["file"], "screens/covered.json");
    assert_eq!(found[0]["at"], "headline");
    assert!(
        found[0]["hint"]
            .as_str()
            .unwrap()
            .contains("protodactyl node set covered/root safeArea=top"),
        "{found:?}"
    );
}
