mod common;

use std::fs;

use common::*;
use serde_json::json;

#[tokio::test]
async fn ops_endpoint_refuses_a_wrong_type_token_with_details_and_writes_nothing() {
    let project = temp_project("basic");
    let design = project.path().join("design");
    let app = router_for_root(project.path(), "tok");
    let before = fs::read(design.join("screens/login.json")).unwrap();
    let body = json!({
        "ops": [{"op": "node.set", "screen": "login", "id": "title", "set": {"fill": "{space.md}"}}],
        "expectRev": null
    });
    let response = post_json(&app, "/api/ops", "tok", &body).await;
    assert_eq!(response.status(), 400);
    let value = body_json(response).await;
    assert_eq!(value["ok"], false);
    assert_eq!(value["error"]["code"], "VALIDATION_FAILED");
    let diagnostics = value["error"]["details"]["diagnostics"].as_array().unwrap();
    assert_eq!(diagnostics.len(), 1, "{value}");
    let found = &diagnostics[0];
    assert_eq!(found["code"], "INVALID_VALUE");
    assert_eq!(found["file"], "screens/login.json");
    assert_eq!(found["at"], "title.fill");
    assert_eq!(
        found["message"],
        "fill of login/title is bound to {space.md}, a dimension token; fill takes a color token"
    );
    assert_eq!(
        found["details"],
        json!({
            "node": "login/title", "field": "fill", "token": "space.md",
            "tokenType": "dimension", "expected": ["color"]
        })
    );
    assert!(
        found["hint"]
            .as_str()
            .unwrap()
            .contains("protodactyl token list")
    );
    assert_eq!(fs::read(design.join("screens/login.json")).unwrap(), before);

    let right = json!({
        "ops": [{"op": "node.set", "screen": "login", "id": "title", "set": {"fill": "{color.primary}"}}],
        "expectRev": null
    });
    assert_eq!(
        post_json(&app, "/api/ops", "tok", &right).await.status(),
        200
    );
}
