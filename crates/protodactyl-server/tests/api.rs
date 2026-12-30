mod common;

use std::fs;
use std::path::Path;

use common::*;
use protodactyl_ops::store::project_rev_on_disk;
use serde_json::{Value, json};

const HOST: &str = "127.0.0.1:4600";

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn report(dir: &Path, name: &str, screen: &str, created: &str) {
    let body = json!({
        "schema": "protodactyl/1",
        "screen": screen,
        "state": null,
        "target": "web",
        "mode": "light",
        "created": created,
        "summary": {"findings": 2}
    });
    write(
        &dir.join(format!("design/.protodactyl/reports/{name}/report.json")),
        &body.to_string(),
    );
}

#[tokio::test]
async fn project_endpoint_lists_everything() {
    let project = temp_project("basic");
    let root = project.path();
    report(
        root,
        "20261211T080000Z-login@default-web",
        "login",
        "2026-12-11T08:00:00Z",
    );
    report(
        root,
        "20261212T090000Z-home@default-web",
        "home",
        "2026-12-12T09:00:00Z",
    );
    write(
        &root.join("design/.protodactyl/reports/20261213T090000Z-all-web/summary.json"),
        "{}",
    );
    report(
        root,
        "20261213T090000Z-all-web",
        "login",
        "2026-12-13T09:00:00Z",
    );
    report(
        root,
        "20261216T090000Z-allergies@default-web",
        "allergies",
        "2026-12-16T09:00:00Z",
    );
    write(
        &root.join("design/.protodactyl/reports/20261214T090000Z-login.tmp/report.json"),
        "{}",
    );
    write(
        &root.join("design/.protodactyl/reports/20261215T090000Z-broken/report.json"),
        "{not json",
    );
    write(
        &root.join("design/.protodactyl/imports/20261210T070000Z-login/report.json"),
        &json!({"screen": "login", "created": "2026-12-10T07:00:00Z", "source": "x"}).to_string(),
    );
    write(
        &root.join("design/.protodactyl/imports/20261210T070000Z-all/summary/summary.json"),
        "{}",
    );
    write(
        &root.join("design/.protodactyl/imports/20261217T070000Z-all-items/report.json"),
        &json!({"screen": "all-items", "created": "2026-12-17T07:00:00Z"}).to_string(),
    );
    report(
        root,
        "20261217T090000Z-all-items@default-web",
        "all-items",
        "2026-12-17T09:00:00Z",
    );
    let app = router_for_root(root, "tok");
    let response = get(&app, "/api/project", HOST, Some("tok")).await;
    assert_eq!(response.status(), 200);
    let value = body_json(response).await;
    let expected_rev = project_rev_on_disk(&root.join("design")).unwrap();
    assert_eq!(value["projectRev"], expected_rev);
    assert_eq!(value["manifest"]["name"], "Acme Mobile");
    assert!(value["tokens"]["color"].is_object());
    assert!(value["screens"]["login"]["root"]["children"].is_array());
    assert!(value["screens"]["home"].is_object());
    assert!(value["components"]["button"].is_object());
    assert!(value["flows"].is_object());
    let files = value["files"].as_object().unwrap();
    for key in [
        "protodactyl.json",
        "tokens.json",
        "flows.json",
        "screens/login.json",
        "screens/home.json",
        "components/button.json",
        "components/text-field.json",
    ] {
        assert!(files.contains_key(key), "missing {key}");
    }
    let raw_tokens: Value =
        serde_json::from_slice(&fs::read(root.join("design/tokens.json")).unwrap()).unwrap();
    assert_eq!(files["tokens.json"], raw_tokens);
    let file_revs = value["fileRevs"].as_object().unwrap();
    for key in files.keys() {
        let bytes = fs::read(root.join("design").join(key)).unwrap();
        assert_eq!(file_revs[key], protodactyl_model::rev(&bytes), "{key}");
    }
    assert_eq!(files["screens/login.json"]["id"], "login");
    let reports = value["reports"].as_array().unwrap();
    let dirs: Vec<&str> = reports
        .iter()
        .map(|entry| entry["dir"].as_str().unwrap())
        .collect();
    assert_eq!(
        dirs,
        vec![
            "20261217T090000Z-all-items@default-web",
            "20261216T090000Z-allergies@default-web",
            "20261212T090000Z-home@default-web",
            "20261211T080000Z-login@default-web"
        ]
    );
    assert_eq!(reports[2]["screen"], "home");
    assert_eq!(reports[2]["target"], "web");
    assert_eq!(reports[2]["created"], "2026-12-12T09:00:00Z");
    assert_eq!(reports[2]["summary"]["findings"], 2);
    assert!(reports[2]["state"].is_null());
    let imports = value["imports"].as_array().unwrap();
    assert_eq!(imports.len(), 2);
    assert_eq!(imports[0]["dir"], "20261217T070000Z-all-items");
    assert_eq!(imports[0]["screen"], "all-items");
    assert_eq!(imports[1]["dir"], "20261210T070000Z-login");
    assert_eq!(imports[1]["screen"], "login");
    assert_eq!(value["skipped"]["reports"], 1);
    assert_eq!(value["skipped"]["imports"], 0);
}

#[tokio::test]
async fn project_endpoint_requires_token() {
    let app = test_router("basic", "tok");
    assert_eq!(get(&app, "/api/project", HOST, None).await.status(), 403);
}

#[tokio::test]
async fn ops_endpoint_adds_annotation_and_checks_rev() {
    let project = temp_project("basic");
    let root = project.path();
    let design = root.join("design");
    let app = router_for_root(root, "tok");
    let rev = project_rev_on_disk(&design).unwrap();
    let body = json!({
        "ops": [{"op": "annotation.add", "screen": "login", "target": "title", "text": "Check copy"}],
        "expectRev": {"project": rev}
    });
    let response = post_json(&app, "/api/ops", "tok", &body).await;
    assert_eq!(response.status(), 200);
    let value = body_json(response).await;
    assert_eq!(value["ok"], true);
    let new_rev = project_rev_on_disk(&design).unwrap();
    assert_ne!(new_rev, rev);
    assert_eq!(value["data"]["projectRev"], new_rev);
    assert_eq!(value["data"]["changed"], json!(["screens/login.json"]));
    let login = fs::read(design.join("screens/login.json")).unwrap();
    assert_eq!(
        value["data"]["fileRevs"],
        json!({"screens/login.json": protodactyl_model::rev(&login)})
    );
    let saved = fs::read_to_string(design.join("screens/login.json")).unwrap();
    assert!(saved.contains("Check copy"));

    let stale = post_json(&app, "/api/ops", "tok", &body).await;
    assert_eq!(stale.status(), 409);
    let stale = body_json(stale).await;
    assert_eq!(stale["ok"], false);
    assert_eq!(stale["error"]["code"], "REV_CONFLICT");

    let file_rev = protodactyl_model::rev(&fs::read(design.join("screens/login.json")).unwrap());
    let remove = json!({
        "ops": [{"op": "annotation.rm", "screen": "login", "target": "title"}],
        "expectRev": {"file": "000000000000", "path": "screens/login.json"}
    });
    let conflict = post_json(&app, "/api/ops", "tok", &remove).await;
    assert_eq!(conflict.status(), 409);
    let remove = json!({
        "ops": [{"op": "annotation.rm", "screen": "login", "target": "title"}],
        "expectRev": {"file": file_rev, "path": "screens/login.json"}
    });
    let done = post_json(&app, "/api/ops", "tok", &remove).await;
    assert_eq!(done.status(), 200);
    assert!(
        !fs::read_to_string(design.join("screens/login.json"))
            .unwrap()
            .contains("Check copy")
    );

    let none = json!({
        "ops": [{"op": "annotation.add", "screen": "home", "target": "root", "text": "n"}],
        "expectRev": null
    });
    assert_eq!(
        post_json(&app, "/api/ops", "tok", &none).await.status(),
        200
    );
}

#[tokio::test]
async fn ops_endpoint_rejects_bad_requests_with_envelopes() {
    let project = temp_project("basic");
    let app = router_for_root(project.path(), "tok");
    let missing =
        json!({"ops": [{"op": "annotation.add", "screen": "nope", "target": "root", "text": "x"}]});
    let response = post_json(&app, "/api/ops", "tok", &missing).await;
    assert_eq!(response.status(), 404);
    assert_eq!(
        body_json(response).await["error"]["code"],
        "SCREEN_NOT_FOUND"
    );
    let garbage = json!({"ops": "nope"});
    let response = post_json(&app, "/api/ops", "tok", &garbage).await;
    assert_eq!(response.status(), 400);
    assert_eq!(body_json(response).await["ok"], false);
    let bad_expect = json!({"ops": [], "expectRev": {"weird": 1}});
    assert_eq!(
        post_json(&app, "/api/ops", "tok", &bad_expect)
            .await
            .status(),
        400
    );
    let unauthenticated = Request::builder()
        .method("POST")
        .uri("/api/ops")
        .header("host", HOST)
        .header("content-type", "application/json")
        .body(Body::from("{}"))
        .unwrap();
    assert_eq!(send(&app, unauthenticated).await.status(), 403);
}

use axum::body::Body;
use axum::http::Request;

#[tokio::test]
async fn every_op_is_accepted() {
    let project = temp_project("basic");
    let design = project.path().join("design");
    let before = fs::read(design.join("screens/login.json")).unwrap();
    let app = router_for_root(project.path(), "tok");
    let response = post_json(
        &app,
        "/api/ops",
        "tok",
        &json!({"ops": [
            {"op": "node.set", "screen": "login", "id": "title", "set": {"text": "Hi"}}
        ]}),
    )
    .await;
    assert_eq!(response.status(), 200);
    assert_ne!(fs::read(design.join("screens/login.json")).unwrap(), before);
    let response = post_json(
        &app,
        "/api/ops",
        "tok",
        &json!({"ops": [{"op": "token.rm", "path": "color.primary"}]}),
    )
    .await;
    assert_ne!(response.status(), 403);
    let response = post_json(
        &app,
        "/api/ops",
        "tok",
        &json!({"ops": [{"op": "nonsense.op"}]}),
    )
    .await;
    assert_eq!(response.status(), 400);
    assert_eq!(body_json(response).await["error"]["code"], "INVALID_VALUE");
}

#[tokio::test]
async fn context_endpoint_returns_the_bundle() {
    let app = test_router("basic", "tok");
    let response = get(&app, "/api/context/login?target=web", HOST, Some("tok")).await;
    assert_eq!(response.status(), 200);
    let value = body_json(response).await;
    assert_eq!(value["header"]["screen"], "login");
    let state = get(
        &app,
        "/api/context/login?state=error&target=flutter",
        HOST,
        Some("tok"),
    )
    .await;
    assert_eq!(state.status(), 200);
    let default_target = get(&app, "/api/context/login", HOST, Some("tok")).await;
    assert_eq!(default_target.status(), 200);
    let bad_target = get(&app, "/api/context/login?target=cobol", HOST, Some("tok")).await;
    assert_eq!(bad_target.status(), 400);
    assert_eq!(body_json(bad_target).await["ok"], false);
    let unknown = get(&app, "/api/context/nope?target=web", HOST, Some("tok")).await;
    assert_eq!(unknown.status(), 404);
    assert_eq!(
        body_json(unknown).await["error"]["code"],
        "SCREEN_NOT_FOUND"
    );
    let bad_state = get(
        &app,
        "/api/context/login?state=zzz&target=web",
        HOST,
        Some("tok"),
    )
    .await;
    assert_eq!(bad_state.status(), 404);
}

#[test]
fn snapshot_content_and_rev_cannot_disagree() {
    let project = temp_project("basic");
    let root = project.path();
    let home = root.join("design/screens/home.json");
    let mut touched = false;
    let snapshot = protodactyl_server::api::load_snapshot_with(root, &mut |_| {
        if !touched {
            touched = true;
            let mut value: Value = serde_json::from_slice(&fs::read(&home).unwrap()).unwrap();
            value["notes"] = json!("changed mid-load");
            fs::write(&home, serde_json::to_vec_pretty(&value).unwrap()).unwrap();
        }
    })
    .unwrap();
    assert!(touched);
    assert_eq!(
        snapshot.rev,
        protodactyl_model::project_rev(&snapshot.project.original)
    );
    assert_eq!(
        snapshot.rev,
        project_rev_on_disk(&root.join("design")).unwrap()
    );
    assert_eq!(
        snapshot.project.screens["home"].notes.as_deref(),
        Some("changed mid-load")
    );
}

fn history_labels(root: &Path) -> Vec<(String, String)> {
    let loaded = protodactyl_ops::history::load(&root.join("design")).unwrap();
    loaded
        .undo
        .iter()
        .map(|e| {
            (
                e.label.clone(),
                serde_json::to_value(e.source)
                    .unwrap()
                    .as_str()
                    .unwrap()
                    .to_string(),
            )
        })
        .collect()
}

#[tokio::test]
async fn ops_endpoint_records_history_with_the_label_and_editor_source() {
    let project = temp_project("basic");
    let root = project.path();
    let app = router_for_root(root, "tok");
    let labelled = json!({
        "label": "add note",
        "ops": [{"op": "annotation.add", "screen": "login", "target": "title", "text": "One"}]
    });
    assert_eq!(
        post_json(&app, "/api/ops", "tok", &labelled).await.status(),
        200
    );
    let unlabelled = json!({
        "ops": [{"op": "annotation.add", "screen": "login", "target": "submit", "text": "Two"}]
    });
    assert_eq!(
        post_json(&app, "/api/ops", "tok", &unlabelled)
            .await
            .status(),
        200
    );
    assert_eq!(
        history_labels(root),
        vec![
            ("add note".to_string(), "editor".to_string()),
            ("editor edit".to_string(), "editor".to_string())
        ]
    );
    let failing = json!({
        "label": "bad",
        "ops": [{"op": "annotation.add", "screen": "nope", "target": "root", "text": "x"}]
    });
    assert_ne!(
        post_json(&app, "/api/ops", "tok", &failing).await.status(),
        200
    );
    assert_eq!(history_labels(root).len(), 2);
}

#[tokio::test]
async fn ops_endpoint_returns_the_history_warning_and_still_succeeds() {
    let project = temp_project("basic");
    let root = project.path();
    let history = root.join("design/.protodactyl/history.json");
    fs::create_dir_all(history.parent().unwrap()).unwrap();
    let future = r#"{"schema":"protodactyl.history/2","undo":[],"redo":[]}"#;
    fs::write(&history, future).unwrap();
    let app = router_for_root(root, "tok");
    let body = json!({
        "ops": [{"op": "annotation.add", "screen": "login", "target": "title", "text": "One"}]
    });
    let response = post_json(&app, "/api/ops", "tok", &body).await;
    assert_eq!(response.status(), 200);
    let value = body_json(response).await;
    assert_eq!(value["ok"], true);
    assert_eq!(value["warnings"][0]["code"], "HISTORY_NOT_RECORDED");
    assert_eq!(fs::read_to_string(&history).unwrap(), future);
    assert!(
        fs::read_to_string(root.join("design/screens/login.json"))
            .unwrap()
            .contains("One")
    );
}

fn title_text(root: &Path) -> String {
    let value: Value =
        serde_json::from_slice(&fs::read(root.join("design/screens/login.json")).unwrap()).unwrap();
    value["root"]["children"][0]["text"]
        .as_str()
        .unwrap()
        .to_string()
}

fn spacer_fill(root: &Path) -> Value {
    let value: Value =
        serde_json::from_slice(&fs::read(root.join("design/screens/login.json")).unwrap()).unwrap();
    value["root"]["children"][3]["fill"].clone()
}

fn agent_write(root: &Path, ops: Value, label: &str) {
    use protodactyl_ops::run::{HistorySource, Record, WriteOpts, run_ops};
    let ops: Vec<protodactyl_ops::Op> = serde_json::from_value(ops).unwrap();
    run_ops(
        root,
        ops,
        &WriteOpts {
            dry_run: false,
            expect_rev: None,
            replace_assets_prefixes: Vec::new(),
            restore: false,
            record: Some(Record {
                label: label.to_string(),
                source: HistorySource::Cli,
            }),
        },
        &std::collections::BTreeMap::new(),
    )
    .unwrap();
}

fn set_title_op(text: &str) -> Value {
    json!({"op": "node.set", "screen": "login", "id": "title", "set": {"text": text}})
}

async fn editor_write(app: &axum::Router, ops: Value, label: &str) -> Value {
    let response = post_json(app, "/api/ops", "tok", &json!({"ops": ops, "label": label})).await;
    assert_eq!(response.status(), 200);
    flat(&body_json(response).await["data"])
}

fn undo_body(data: &Value, ops: &Value, label: &str) -> Value {
    json!({
        "seq": data["historySeq"],
        "label": label,
        "forward": ops,
        "inverse": data["inverse"],
        "after": data["after"],
    })
}

#[tokio::test]
async fn ops_return_inverse_and_label() {
    let project = temp_project("basic");
    let root = project.path();
    let app = router_for_root(root, "tok");
    let ops = json!([set_title_op("Hi")]);
    let data = editor_write(&app, ops, "rename title").await;
    assert_eq!(history_labels(root)[0].0, "rename title");
    assert_eq!(data["historySeq"], 1);
    assert_eq!(data["changed"], json!(["screens/login.json"]));
    assert_eq!(data["inverse"][0]["op"], "screen.put");
    assert_eq!(data["inverse"].as_array().unwrap().len(), 1);
    let login = fs::read(root.join("design/screens/login.json")).unwrap();
    assert_eq!(
        data["after"],
        json!({"screens/login.json": protodactyl_model::rev(&login)})
    );
    let unlabelled = post_json(
        &app,
        "/api/ops",
        "tok",
        &json!({"ops": [set_title_op("Hello")]}),
    )
    .await;
    assert_eq!(unlabelled.status(), 200);
    assert_eq!(history_labels(root)[1].0, "editor edit");
}

#[tokio::test]
async fn conflict_body_has_current_rev() {
    let project = temp_project("basic");
    let root = project.path();
    let app = router_for_root(root, "tok");
    let body = json!({
        "ops": [set_title_op("Hi")],
        "expectRev": {"project": "000000000000"}
    });
    let response = post_json(&app, "/api/ops", "tok", &body).await;
    assert_eq!(response.status(), 409);
    let value = body_json(response).await;
    assert_eq!(value["error"]["code"], "REV_CONFLICT");
    assert_eq!(
        value["error"]["details"]["current"]["projectRev"],
        project_rev_on_disk(&root.join("design")).unwrap()
    );
    assert_eq!(title_text(root), "Welcome back");
}

#[tokio::test]
async fn undo_uses_the_shared_history_when_it_is_on_top() {
    use protodactyl_ops::history::{self, Way};
    let project = temp_project("basic");
    let root = project.path();
    let design = root.join("design");
    let app = router_for_root(root, "tok");
    let ops = json!([set_title_op("Hi")]);
    let data = editor_write(&app, ops.clone(), "rename title").await;
    let body = undo_body(&data, &ops, "rename title");
    let response = post_json(&app, "/api/undo", "tok", &body).await;
    assert_eq!(response.status(), 200);
    let value = body_json(response).await;
    assert_eq!(value["data"]["via"], "history");
    assert_eq!(value["data"]["changed"], json!(["screens/login.json"]));
    assert_eq!(title_text(root), "Welcome back");
    assert_eq!(history::top_seq(&design, Way::Redo).unwrap(), Some(1));
    assert_eq!(history::top_seq(&design, Way::Undo).unwrap(), None);
    let after = flat(&value["data"])["after"].clone();
    let redo = json!({"seq": 1, "label": "rename title", "forward": ops, "after": after});
    let response = post_json(&app, "/api/redo", "tok", &redo).await;
    assert_eq!(response.status(), 200);
    let value = body_json(response).await;
    assert_eq!(value["data"]["via"], "history");
    assert_eq!(title_text(root), "Hi");
    assert_eq!(history::top_seq(&design, Way::Undo).unwrap(), Some(1));
}

#[tokio::test]
async fn undo_applies_its_inverse_when_another_write_is_on_top() {
    use protodactyl_ops::history::{self, Way};
    let project = temp_project("basic");
    let root = project.path();
    let design = root.join("design");
    let app = router_for_root(root, "tok");
    let ops = json!([set_title_op("Hi")]);
    let data = editor_write(&app, ops.clone(), "rename title").await;
    agent_write(
        root,
        json!([{"op": "annotation.add", "screen": "home", "target": "root", "text": "agent"}]),
        "agent note",
    );
    let body = undo_body(&data, &ops, "rename title");
    let response = post_json(&app, "/api/undo", "tok", &body).await;
    assert_eq!(response.status(), 200);
    let value = body_json(response).await;
    assert_eq!(value["data"]["via"], "inverse");
    assert_eq!(title_text(root), "Welcome back");
    let loaded = history::load(&design).unwrap();
    assert_eq!(loaded.undo.last().unwrap().label, "undo rename title");
    assert_eq!(history::top_seq(&design, Way::Redo).unwrap(), None);
    let redo = value["data"]["redo"].clone();
    let response = post_json(&app, "/api/redo", "tok", &redo).await;
    assert_eq!(response.status(), 200);
    let value = body_json(response).await;
    assert_eq!(value["data"]["via"], "forward");
    assert_eq!(title_text(root), "Hi");
    let loaded = history::load(&design).unwrap();
    assert_eq!(loaded.undo.last().unwrap().label, "redo rename title");
}

#[tokio::test]
async fn undo_narrows_after_agent_edit() {
    let project = temp_project("basic");
    let root = project.path();
    let app = router_for_root(root, "tok");
    let ops = json!([set_title_op("Hi")]);
    let data = editor_write(&app, ops.clone(), "rename title").await;
    agent_write(
        root,
        json!([{"op": "node.set", "screen": "login", "id": "spacer", "set": {"fill": "#ff0000"}}]),
        "agent fill",
    );
    let body = undo_body(&data, &ops, "rename title");
    let response = post_json(&app, "/api/undo", "tok", &body).await;
    assert_eq!(response.status(), 200);
    let value = body_json(response).await;
    assert_eq!(value["data"]["via"], "narrowed");
    assert_eq!(title_text(root), "Welcome back");
    assert_eq!(spacer_fill(root), json!("#FF0000"));
}

fn login_annotations(root: &Path) -> Value {
    let value: Value =
        serde_json::from_slice(&fs::read(root.join("design/screens/login.json")).unwrap()).unwrap();
    value["annotations"].clone()
}

#[tokio::test]
async fn undo_of_an_added_note_narrows_after_the_agent_writes_to_the_same_screen() {
    let project = temp_project("basic");
    let root = project.path();
    let app = router_for_root(root, "tok");
    let before = login_annotations(root);
    let ops =
        json!([{"op": "annotation.add", "screen": "login", "target": "title", "text": "my note"}]);
    let data = editor_write(&app, ops.clone(), "add note").await;
    agent_write(
        root,
        json!([{"op": "node.set", "screen": "login", "id": "spacer", "set": {"fill": "#ff0000"}}]),
        "agent fill",
    );
    let body = undo_body(&data, &ops, "add note");
    let response = post_json(&app, "/api/undo", "tok", &body).await;
    assert_eq!(response.status(), 200);
    let value = body_json(response).await;
    assert_eq!(value["data"]["via"], "narrowed");
    assert_eq!(login_annotations(root), before);
    assert_eq!(spacer_fill(root), json!("#FF0000"));
}

#[tokio::test]
async fn undo_refuses_when_agent_changed_the_same_field() {
    let project = temp_project("basic");
    let root = project.path();
    let design = root.join("design");
    let app = router_for_root(root, "tok");
    let ops = json!([set_title_op("Hi")]);
    let data = editor_write(&app, ops.clone(), "rename title").await;
    agent_write(root, json!([set_title_op("Agent title")]), "agent title");
    let before = fs::read(design.join("screens/login.json")).unwrap();
    let history_before = fs::read(design.join(".protodactyl/history.json")).unwrap();
    let body = undo_body(&data, &ops, "rename title");
    let response = post_json(&app, "/api/undo", "tok", &body).await;
    assert_eq!(response.status(), 409);
    let value = body_json(response).await;
    assert_eq!(value["error"]["code"], "REV_CONFLICT");
    assert_eq!(
        value["error"]["message"],
        "can't undo: screens/login.json changed since \"rename title\""
    );
    assert_eq!(
        value["error"]["details"]["current"]["projectRev"],
        project_rev_on_disk(&design).unwrap()
    );
    assert_eq!(fs::read(design.join("screens/login.json")).unwrap(), before);
    assert_eq!(
        fs::read(design.join(".protodactyl/history.json")).unwrap(),
        history_before
    );
}

#[tokio::test]
async fn undo_and_redo_reject_bad_bodies_and_paths() {
    let project = temp_project("basic");
    let root = project.path();
    let app = router_for_root(root, "tok");
    let ops = json!([set_title_op("Hi")]);
    let data = editor_write(&app, ops.clone(), "rename title").await;
    let before = fs::read(root.join("design/screens/login.json")).unwrap();
    for body in [
        json!({}),
        json!({"seq": "one", "label": "x", "forward": [], "inverse": [], "after": {}}),
        json!({"seq": 1, "label": "x", "forward": "no", "inverse": [], "after": {}}),
        json!({"seq": 1, "label": "x", "forward": [], "inverse": [{"op": "nope"}], "after": {}}),
        json!({"seq": 9, "label": "x", "forward": [], "inverse": data["inverse"], "after": {"../protodactyl.json": "abc"}}),
        json!({"seq": 9, "label": "x", "forward": [], "inverse": data["inverse"], "after": {"/etc/passwd": "abc"}}),
        json!({"seq": 9, "label": "x", "forward": [], "inverse": data["inverse"], "after": {"screens\\..\\x.json": "abc"}}),
        json!({"seq": 9, "label": "x", "forward": [], "inverse": data["inverse"], "after": {".protodactyl/history.json": "abc"}}),
        json!({"seq": 9, "label": "x", "forward": [], "inverse": data["inverse"], "after": {"screens/login.json": 7}}),
    ] {
        let response = post_json(&app, "/api/undo", "tok", &body).await;
        assert_eq!(response.status(), 400, "{body}");
        assert_eq!(body_json(response).await["ok"], false);
    }
    for body in [
        json!({}),
        json!({"seq": 1, "label": "x", "forward": "no"}),
        json!({"seq": 1, "label": "x", "forward": [{"op": "nope"}]}),
    ] {
        let response = post_json(&app, "/api/redo", "tok", &body).await;
        assert_eq!(response.status(), 400, "{body}");
    }
    assert_eq!(
        fs::read(root.join("design/screens/login.json")).unwrap(),
        before
    );
}

#[tokio::test]
async fn read_endpoints_serve_what_the_editor_needs() {
    let project = temp_project("basic");
    let root = project.path();
    let app = router_for_root(root, "tok");
    let icons = get(&app, "/api/icons?q=home&limit=3", HOST, Some("tok")).await;
    assert_eq!(icons.status(), 200);
    let icons = body_json(icons).await;
    assert_eq!(icons["query"], "home");
    let results = icons["results"].as_array().unwrap();
    assert!(!results.is_empty() && results.len() <= 3);
    assert!(results[0]["name"].is_string());
    let drawing = results[0]["svg"].as_str().unwrap();
    assert!(drawing.starts_with("<svg") && drawing.contains("currentColor"));
    assert!(!drawing.contains("#000000"));
    let named = get(
        &app,
        "/api/icons?names=house,no-such-icon,star",
        HOST,
        Some("tok"),
    )
    .await;
    let named = body_json(named).await;
    let named: Vec<&str> = named["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|icon| icon["name"].as_str().unwrap())
        .collect();
    assert_eq!(named, ["house", "star"]);
    let huge = get(&app, "/api/icons?q=a&limit=999999", HOST, Some("tok")).await;
    assert!(body_json(huge).await["results"].as_array().unwrap().len() <= 200);
    let snippets = body_json(get(&app, "/api/snippets", HOST, Some("tok")).await).await;
    let snippets = snippets.as_array().unwrap();
    assert!(snippets.iter().any(|s| s["name"] == "card"));
    assert!(snippets[0]["description"].is_string());
    assert!(snippets[0]["params"].is_array());
    let tab_bar = snippets.iter().find(|s| s["name"] == "tab-bar").unwrap();
    let platform = &tab_bar["paramDefs"]["platform"];
    assert_eq!(platform["kind"], "choice");
    assert_eq!(platform["default"], "adaptive");
    assert_eq!(platform["choices"], json!(["adaptive", "ios", "android"]));
    assert!(platform["description"].as_str().unwrap().contains("iOS"));
    for snippet in snippets {
        let defs: Vec<&String> = snippet["paramDefs"].as_object().unwrap().keys().collect();
        assert_eq!(json!(defs), snippet["params"]);
    }
    let devices = body_json(get(&app, "/api/devices", HOST, Some("tok")).await).await;
    let devices = devices.as_array().unwrap();
    let pixel = devices.iter().find(|d| d["id"] == "pixel-8").unwrap();
    assert_eq!(pixel["source"], "builtin");
    assert!(pixel["effectiveCutout"].is_string());
    assert!(pixel["effectiveNavStyle"].is_string());
    let validate = body_json(get(&app, "/api/validate", HOST, Some("tok")).await).await;
    assert!(validate["diagnostics"].is_array());
    assert_eq!(
        validate["projectRev"],
        project_rev_on_disk(&root.join("design")).unwrap()
    );
    let empty = body_json(get(&app, "/api/history", HOST, Some("tok")).await).await;
    assert_eq!(empty["undoTotal"], 0);
    editor_write(&app, json!([set_title_op("Hi")]), "rename title").await;
    let listed = body_json(get(&app, "/api/history?limit=5", HOST, Some("tok")).await).await;
    assert_eq!(listed["undoTotal"], 1);
    assert_eq!(listed["undo"][0]["label"], "rename title");
    assert_eq!(listed["undo"][0]["source"], "editor");
    assert_eq!(listed["undo"][0]["files"], json!(["screens/login.json"]));
    let commands = get(&app, "/api/commands", HOST, Some("tok")).await;
    assert_eq!(commands.status(), 200);
    assert_eq!(body_json(commands).await, json!([]));
}

#[tokio::test]
async fn undo_with_nothing_left_to_do_writes_nothing() {
    let project = temp_project("basic");
    let root = project.path();
    let design = root.join("design");
    let app = router_for_root(root, "tok");
    let ops = json!([set_title_op("Hi")]);
    let data = editor_write(&app, ops.clone(), "rename title").await;
    agent_write(
        root,
        json!([set_title_op("Welcome back")]),
        "agent restores",
    );
    agent_write(
        root,
        json!([{"op": "node.set", "screen": "login", "id": "spacer", "set": {"fill": "#ff0000"}}]),
        "agent fill",
    );
    let before = fs::read(design.join("screens/login.json")).unwrap();
    let body = undo_body(&data, &ops, "rename title");
    let response = post_json(&app, "/api/undo", "tok", &body).await;
    assert_eq!(response.status(), 200);
    let value = body_json(response).await;
    assert_eq!(value["data"]["via"], "narrowed");
    assert_eq!(value["data"]["changed"], json!([]));
    assert_eq!(fs::read(design.join("screens/login.json")).unwrap(), before);
    let loaded = protodactyl_ops::history::load(&design).unwrap();
    assert!(
        loaded
            .undo
            .iter()
            .all(|entry| entry.label != "undo rename title")
    );
}

fn bad_image_op() -> Value {
    json!({"op": "node.add", "screen": "login", "parent": "root",
           "node": {"id": "pic", "type": "image", "src": "assets/missing.png"}})
}

fn spacer_fill_op(color: &str) -> Value {
    json!({"op": "node.set", "screen": "login", "id": "spacer", "set": {"fill": color}})
}

fn state_for(root: &Path) -> protodactyl_server::AppState {
    protodactyl_server::AppState::new(root.to_path_buf(), "tok", 4600)
}

fn agent_write_unrecorded(root: &Path, ops: Value) {
    use protodactyl_ops::run::{WriteOpts, run_ops};
    let ops: Vec<protodactyl_ops::Op> = serde_json::from_value(ops).unwrap();
    run_ops(
        root,
        ops,
        &WriteOpts {
            dry_run: false,
            expect_rev: None,
            replace_assets_prefixes: Vec::new(),
            restore: false,
            record: None,
        },
        &std::collections::BTreeMap::new(),
    )
    .unwrap();
}

fn home_note_op(text: &str) -> Value {
    json!({"op": "annotation.add", "screen": "home", "target": "root", "text": text})
}

fn home_has_note(root: &Path, text: &str) -> bool {
    fs::read_to_string(root.join("design/screens/home.json"))
        .unwrap()
        .contains(text)
}

fn inject_once(root: &Path, ops: Value) -> impl FnMut(usize) + '_ {
    let mut fired = false;
    move |_| {
        if !fired {
            fired = true;
            agent_write(root, ops.clone(), "agent in the window");
        }
    }
}

#[tokio::test]
async fn bad_image_is_refused_by_the_normal_endpoint() {
    let project = temp_project("basic");
    let app = router_for_root(project.path(), "tok");
    let response = post_json(&app, "/api/ops", "tok", &json!({"ops": [bad_image_op()]})).await;
    assert_eq!(response.status(), 400);
}

#[tokio::test]
async fn undo_path_a_does_not_lose_a_write_landing_before_the_commit() {
    let project = temp_project("basic");
    let root = project.path();
    let app = router_for_root(root, "tok");
    let ops = json!([set_title_op("Hi")]);
    let data = editor_write(&app, ops.clone(), "rename title").await;
    let body = undo_body(&data, &ops, "rename title");
    let mut hook = inject_once(root, json!([spacer_fill_op("#FF0000")]));
    let result = protodactyl_server::api::undo_with(&state_for(root), body, &mut hook);
    assert_eq!(spacer_fill(root), json!("#FF0000"));
    match result {
        Ok(value) => {
            assert_eq!(value["via"], "narrowed");
            assert_eq!(title_text(root), "Welcome back");
        }
        Err(error) => {
            assert_eq!(error.code, protodactyl_model::ErrorCode::RevConflict);
            assert_eq!(title_text(root), "Hi");
        }
    }
}

#[tokio::test]
async fn undo_path_b_does_not_lose_a_write_landing_before_the_commit() {
    let project = temp_project("basic");
    let root = project.path();
    let app = router_for_root(root, "tok");
    let ops = json!([set_title_op("Hi")]);
    let data = editor_write(&app, ops.clone(), "rename title").await;
    agent_write(
        root,
        json!([{"op": "annotation.add", "screen": "home", "target": "root", "text": "agent"}]),
        "agent note",
    );
    let body = undo_body(&data, &ops, "rename title");
    let mut hook = inject_once(root, json!([spacer_fill_op("#FF0000")]));
    let result = protodactyl_server::api::undo_with(&state_for(root), body, &mut hook);
    assert_eq!(spacer_fill(root), json!("#FF0000"));
    match result {
        Ok(value) => {
            assert_eq!(value["via"], "narrowed");
            assert_eq!(title_text(root), "Welcome back");
        }
        Err(error) => {
            assert_eq!(error.code, protodactyl_model::ErrorCode::RevConflict);
            assert_eq!(title_text(root), "Hi");
        }
    }
}

#[tokio::test]
async fn undo_path_c_does_not_lose_a_write_landing_before_the_commit() {
    let project = temp_project("basic");
    let root = project.path();
    let app = router_for_root(root, "tok");
    let ops = json!([set_title_op("Hi")]);
    let data = editor_write(&app, ops.clone(), "rename title").await;
    agent_write(root, json!([spacer_fill_op("#FF0000")]), "agent fill");
    let body = undo_body(&data, &ops, "rename title");
    let mut hook = inject_once(root, json!([set_title_op("Agent title")]));
    let result = protodactyl_server::api::undo_with(&state_for(root), body, &mut hook);
    assert_eq!(title_text(root), "Agent title");
    let error = result.unwrap_err();
    assert_eq!(error.code, protodactyl_model::ErrorCode::RevConflict);
}

#[tokio::test]
async fn redo_by_forward_keeps_a_write_landing_before_the_commit() {
    let project = temp_project("basic");
    let root = project.path();
    let app = router_for_root(root, "tok");
    let ops = json!([set_title_op("Hi")]);
    let data = editor_write(&app, ops.clone(), "rename title").await;
    agent_write(
        root,
        json!([{"op": "annotation.add", "screen": "home", "target": "root", "text": "agent"}]),
        "agent note",
    );
    let body = undo_body(&data, &ops, "rename title");
    let undone = post_json(&app, "/api/undo", "tok", &body).await;
    assert_eq!(undone.status(), 200);
    let redo = body_json(undone).await["data"]["redo"].clone();
    let mut hook = inject_once(root, json!([spacer_fill_op("#FF0000")]));
    let value = protodactyl_server::api::redo_with(&state_for(root), redo, &mut hook).unwrap();
    assert_eq!(value["via"], "narrowed");
    assert_eq!(title_text(root), "Hi");
    assert_eq!(spacer_fill(root), json!("#FF0000"));
}

async fn undo_by_history(app: &axum::Router, data: &Value, ops: &Value, label: &str) -> Value {
    let response = post_json(app, "/api/undo", "tok", &undo_body(data, ops, label)).await;
    assert_eq!(response.status(), 200);
    let undone = flat(&body_json(response).await["data"]);
    assert_eq!(undone["via"], "history");
    undone
}

fn redo_body(data: &Value, undone: Option<&Value>, ops: &Value, label: &str) -> Value {
    let mut body = json!({"seq": data["historySeq"], "label": label, "forward": ops});
    if let Some(undone) = undone {
        body["after"] = undone["after"].clone();
        body["inverse"] = data["inverse"].clone();
    }
    body
}

#[tokio::test]
async fn redo_is_refused_when_the_agent_set_the_same_field_after_the_undo() {
    let project = temp_project("basic");
    let root = project.path();
    let design = root.join("design");
    let app = router_for_root(root, "tok");
    let ops = json!([set_title_op("Hi")]);
    let data = editor_write(&app, ops.clone(), "rename title").await;
    let undone = undo_by_history(&app, &data, &ops, "rename title").await;
    agent_write(root, json!([set_title_op("Agent title")]), "agent title");
    let before = fs::read(design.join("screens/login.json")).unwrap();
    let history_before = fs::read(design.join(".protodactyl/history.json")).unwrap();
    let mut body = redo_body(&data, Some(&undone), &ops, "rename title");
    body["inverse"] = data["inverse"].clone();
    let response = post_json(&app, "/api/redo", "tok", &body).await;
    assert_eq!(response.status(), 409);
    let value = body_json(response).await;
    assert_eq!(value["error"]["code"], "REV_CONFLICT");
    assert_eq!(
        value["error"]["message"],
        "can't redo: screens/login.json changed since \"rename title\""
    );
    assert_eq!(
        value["error"]["details"]["files"],
        json!(["screens/login.json"])
    );
    assert_eq!(
        value["error"]["details"]["current"]["projectRev"],
        project_rev_on_disk(&design).unwrap()
    );
    assert_eq!(title_text(root), "Agent title");
    assert_eq!(fs::read(design.join("screens/login.json")).unwrap(), before);
    assert_eq!(
        fs::read(design.join(".protodactyl/history.json")).unwrap(),
        history_before
    );
}

#[tokio::test]
async fn redo_is_narrowed_when_the_agent_edited_another_node_in_the_same_file() {
    let project = temp_project("basic");
    let root = project.path();
    let app = router_for_root(root, "tok");
    let ops = json!([set_title_op("Hi")]);
    let data = editor_write(&app, ops.clone(), "rename title").await;
    let undone = undo_by_history(&app, &data, &ops, "rename title").await;
    agent_write(root, json!([spacer_fill_op("#FF0000")]), "agent fill");
    let mut body = redo_body(&data, Some(&undone), &ops, "rename title");
    body["inverse"] = data["inverse"].clone();
    let response = post_json(&app, "/api/redo", "tok", &body).await;
    assert_eq!(response.status(), 200);
    let value = body_json(response).await;
    assert_eq!(value["data"]["via"], "narrowed");
    assert_eq!(title_text(root), "Hi");
    assert_eq!(spacer_fill(root), json!("#FF0000"));
}

#[tokio::test]
async fn redo_without_after_or_a_way_to_narrow_is_refused() {
    let project = temp_project("basic");
    let root = project.path();
    let app = router_for_root(root, "tok");
    let ops = json!([set_title_op("Hi")]);
    let data = editor_write(&app, ops.clone(), "rename title").await;
    undo_by_history(&app, &data, &ops, "rename title").await;
    agent_write(root, json!([spacer_fill_op("#FF0000")]), "agent fill");
    let before = fs::read(root.join("design/screens/login.json")).unwrap();
    let body = redo_body(&data, None, &ops, "rename title");
    let response = post_json(&app, "/api/redo", "tok", &body).await;
    assert_eq!(response.status(), 409);
    let value = body_json(response).await;
    assert_eq!(value["error"]["code"], "REV_CONFLICT");
    assert_eq!(
        value["error"]["details"]["files"],
        json!(["screens/login.json"])
    );
    assert_eq!(
        fs::read(root.join("design/screens/login.json")).unwrap(),
        before
    );
}

#[tokio::test]
async fn redo_without_after_narrows_when_the_inverse_is_sent() {
    let project = temp_project("basic");
    let root = project.path();
    let app = router_for_root(root, "tok");
    let ops = json!([set_title_op("Hi")]);
    let data = editor_write(&app, ops.clone(), "rename title").await;
    undo_by_history(&app, &data, &ops, "rename title").await;
    agent_write(root, json!([spacer_fill_op("#FF0000")]), "agent fill");
    let mut body = redo_body(&data, None, &ops, "rename title");
    body["inverse"] = data["inverse"].clone();
    let response = post_json(&app, "/api/redo", "tok", &body).await;
    assert_eq!(response.status(), 200);
    assert_eq!(body_json(response).await["data"]["via"], "narrowed");
    assert_eq!(title_text(root), "Hi");
    assert_eq!(spacer_fill(root), json!("#FF0000"));
}

#[tokio::test]
async fn redo_with_an_empty_after_does_not_count_as_proof() {
    let project = temp_project("basic");
    let root = project.path();
    let app = router_for_root(root, "tok");
    let ops = json!([set_title_op("Hi")]);
    let data = editor_write(&app, ops.clone(), "rename title").await;
    undo_by_history(&app, &data, &ops, "rename title").await;
    agent_write(root, json!([set_title_op("Agent title")]), "agent title");
    let body =
        json!({"seq": data["historySeq"], "label": "rename title", "forward": ops, "after": {}});
    let response = post_json(&app, "/api/redo", "tok", &body).await;
    assert_eq!(response.status(), 409);
    assert_eq!(title_text(root), "Agent title");
}

#[tokio::test]
async fn redo_replays_forward_when_the_files_are_as_the_undo_left_them() {
    let project = temp_project("basic");
    let root = project.path();
    let app = router_for_root(root, "tok");
    let ops = json!([set_title_op("Hi")]);
    let data = editor_write(&app, ops.clone(), "rename title").await;
    let undone = undo_by_history(&app, &data, &ops, "rename title").await;
    agent_write(root, json!([home_note_op("agent")]), "agent note");
    let body = redo_body(&data, Some(&undone), &ops, "rename title");
    let response = post_json(&app, "/api/redo", "tok", &body).await;
    assert_eq!(response.status(), 200);
    assert_eq!(body_json(response).await["data"]["via"], "forward");
    assert_eq!(title_text(root), "Hi");
}

#[tokio::test]
async fn undo_does_not_take_the_shared_path_for_another_writers_entry() {
    use protodactyl_ops::history::{self, Way};
    let project = temp_project("basic");
    let root = project.path();
    let design = root.join("design");
    let app = router_for_root(root, "tok");
    let ops = json!([set_title_op("Hi")]);
    let data = editor_write(&app, ops.clone(), "rename title").await;
    fs::remove_file(design.join(".protodactyl/history.json")).unwrap();
    agent_write(root, json!([set_title_op("Agent title")]), "agent title");
    assert_eq!(history::top_seq(&design, Way::Undo).unwrap(), Some(1));
    let body = undo_body(&data, &ops, "rename title");
    let response = post_json(&app, "/api/undo", "tok", &body).await;
    assert_eq!(response.status(), 409);
    assert_eq!(title_text(root), "Agent title");
    assert_eq!(history::top_seq(&design, Way::Undo).unwrap(), Some(1));
}

#[tokio::test]
async fn redo_does_not_take_the_shared_path_for_another_writers_entry() {
    use protodactyl_ops::history::{self, Way};
    let project = temp_project("basic");
    let root = project.path();
    let design = root.join("design");
    let app = router_for_root(root, "tok");
    let ops = json!([set_title_op("Hi")]);
    let data = editor_write(&app, ops.clone(), "rename title").await;
    let undone = post_json(
        &app,
        "/api/undo",
        "tok",
        &undo_body(&data, &ops, "rename title"),
    )
    .await;
    let undone = flat(&body_json(undone).await["data"]);
    assert_eq!(undone["via"], "history");
    fs::remove_file(design.join(".protodactyl/history.json")).unwrap();
    agent_write(root, json!([spacer_fill_op("#FF0000")]), "agent fill");
    history::undo(root, 1, false).unwrap();
    assert_eq!(history::top_seq(&design, Way::Redo).unwrap(), Some(1));
    let redo = json!({"seq": 1, "label": "rename title", "forward": ops, "after": undone["after"], "inverse": data["inverse"]});
    let response = post_json(&app, "/api/redo", "tok", &redo).await;
    assert_eq!(response.status(), 200);
    assert_eq!(body_json(response).await["data"]["via"], "forward");
    assert_eq!(title_text(root), "Hi");
    assert_ne!(spacer_fill(root), json!("#FF0000"));
}

#[tokio::test]
async fn undo_and_redo_validate_the_ops_the_caller_sends() {
    let project = temp_project("basic");
    let root = project.path();
    let app = router_for_root(root, "tok");
    let ops = json!([set_title_op("Hi")]);
    let data = editor_write(&app, ops.clone(), "rename title").await;
    agent_write(
        root,
        json!([{"op": "annotation.add", "screen": "home", "target": "root", "text": "agent"}]),
        "agent note",
    );
    let before = fs::read(root.join("design/screens/login.json")).unwrap();
    let body = json!({
        "seq": data["historySeq"], "label": "rename title", "forward": ops,
        "inverse": [bad_image_op()], "after": data["after"],
    });
    let response = post_json(&app, "/api/undo", "tok", &body).await;
    assert_eq!(response.status(), 400);
    assert_eq!(
        fs::read(root.join("design/screens/login.json")).unwrap(),
        before
    );
    let redo = json!({"seq": 9, "label": "x", "forward": [bad_image_op()]});
    let response = post_json(&app, "/api/redo", "tok", &redo).await;
    assert_eq!(response.status(), 400);
    assert_eq!(
        fs::read(root.join("design/screens/login.json")).unwrap(),
        before
    );
}

#[tokio::test]
async fn undo_and_redo_need_the_fields_their_path_uses() {
    let project = temp_project("basic");
    let root = project.path();
    let app = router_for_root(root, "tok");
    let ops = json!([set_title_op("Hi")]);
    let data = editor_write(&app, ops.clone(), "rename title").await;
    let before = fs::read(root.join("design/screens/login.json")).unwrap();
    for body in [
        json!({"seq": 1, "label": "x", "forward": ops, "inverse": data["inverse"], "after": {}}),
        json!({"seq": 1, "label": "x", "forward": ops, "inverse": [], "after": data["after"]}),
        json!({"seq": 1, "label": "x", "forward": [], "inverse": data["inverse"], "after": data["after"]}),
    ] {
        let response = post_json(&app, "/api/undo", "tok", &body).await;
        assert_eq!(response.status(), 400, "{body}");
    }
    let response = post_json(
        &app,
        "/api/redo",
        "tok",
        &json!({"seq": 1, "label": "x", "forward": []}),
    )
    .await;
    assert_eq!(response.status(), 400);
    assert_eq!(
        fs::read(root.join("design/screens/login.json")).unwrap(),
        before
    );
}

#[tokio::test]
async fn undo_keeps_another_writers_edit_to_a_different_field_of_the_same_node() {
    let project = temp_project("basic");
    let root = project.path();
    let app = router_for_root(root, "tok");
    let ops = json!([set_title_op("Hi")]);
    let data = editor_write(&app, ops.clone(), "rename title").await;
    agent_write(
        root,
        json!([{"op": "node.set", "screen": "login", "id": "title", "set": {"fill": "#FF0000"}}]),
        "agent fill",
    );
    let response = post_json(
        &app,
        "/api/undo",
        "tok",
        &undo_body(&data, &ops, "rename title"),
    )
    .await;
    assert_eq!(response.status(), 200);
    assert_eq!(body_json(response).await["data"]["via"], "narrowed");
    assert_eq!(title_text(root), "Welcome back");
    let value: Value =
        serde_json::from_slice(&fs::read(root.join("design/screens/login.json")).unwrap()).unwrap();
    assert_eq!(value["root"]["children"][0]["fill"], "#FF0000");
}

#[tokio::test]
async fn undo_falls_through_when_the_shared_top_matches_but_its_file_changed() {
    let project = temp_project("basic");
    let root = project.path();
    let app = router_for_root(root, "tok");
    let ops = json!([set_title_op("Hi")]);
    let data = editor_write(&app, ops.clone(), "rename title").await;
    {
        use protodactyl_ops::run::{WriteOpts, run_ops};
        let unrecorded: Vec<protodactyl_ops::Op> =
            serde_json::from_value(json!([spacer_fill_op("#FF0000")])).unwrap();
        run_ops(
            root,
            unrecorded,
            &WriteOpts {
                dry_run: false,
                expect_rev: None,
                replace_assets_prefixes: Vec::new(),
                restore: false,
                record: None,
            },
            &std::collections::BTreeMap::new(),
        )
        .unwrap();
    }
    let response = post_json(
        &app,
        "/api/undo",
        "tok",
        &undo_body(&data, &ops, "rename title"),
    )
    .await;
    assert_eq!(response.status(), 200);
    assert_eq!(body_json(response).await["data"]["via"], "narrowed");
    assert_eq!(title_text(root), "Welcome back");
    assert_eq!(spacer_fill(root), json!("#FF0000"));
}

#[tokio::test]
async fn undo_by_the_shared_history_is_conditional_on_the_project_rev() {
    let project = temp_project("basic");
    let root = project.path();
    let app = router_for_root(root, "tok");
    let ops = json!([set_title_op("Hi")]);
    let data = editor_write(&app, ops.clone(), "rename title").await;
    let body = undo_body(&data, &ops, "rename title");
    let mut calls = 0;
    let mut fired = false;
    let mut hook = |_: usize| {
        calls += 1;
        if !fired {
            fired = true;
            agent_write_unrecorded(root, json!([home_note_op("raced")]));
        }
    };
    let value = protodactyl_server::api::undo_with(&state_for(root), body, &mut hook).unwrap();
    assert_eq!(value["via"], "history");
    assert_eq!(calls, 2);
    assert_eq!(title_text(root), "Welcome back");
    assert!(home_has_note(root, "raced"));
}

#[tokio::test]
async fn redo_by_the_shared_history_is_conditional_on_the_project_rev() {
    let project = temp_project("basic");
    let root = project.path();
    let app = router_for_root(root, "tok");
    let ops = json!([set_title_op("Hi")]);
    let data = editor_write(&app, ops.clone(), "rename title").await;
    let undone = post_json(
        &app,
        "/api/undo",
        "tok",
        &undo_body(&data, &ops, "rename title"),
    )
    .await;
    let undone = flat(&body_json(undone).await["data"]);
    assert_eq!(undone["via"], "history");
    let redo = json!({"seq": 1, "label": "rename title", "forward": ops, "after": undone["after"], "inverse": data["inverse"]});
    let mut calls = 0;
    let mut fired = false;
    let mut hook = |_: usize| {
        calls += 1;
        if !fired {
            fired = true;
            agent_write_unrecorded(root, json!([home_note_op("raced")]));
        }
    };
    let value = protodactyl_server::api::redo_with(&state_for(root), redo, &mut hook).unwrap();
    assert_eq!(value["via"], "history");
    assert_eq!(calls, 2);
    assert_eq!(title_text(root), "Hi");
    assert!(home_has_note(root, "raced"));
}

#[tokio::test]
async fn redo_by_forward_is_conditional_on_the_project_rev() {
    let project = temp_project("basic");
    let root = project.path();
    let app = router_for_root(root, "tok");
    let ops = json!([set_title_op("Hi")]);
    let data = editor_write(&app, ops.clone(), "rename title").await;
    agent_write(root, json!([home_note_op("first")]), "agent note");
    let undone = post_json(
        &app,
        "/api/undo",
        "tok",
        &undo_body(&data, &ops, "rename title"),
    )
    .await;
    let undone = body_json(undone).await;
    assert_eq!(undone["data"]["via"], "inverse");
    let redo = undone["data"]["redo"].clone();
    let mut calls = 0;
    let mut fired = false;
    let mut hook = |_: usize| {
        calls += 1;
        if !fired {
            fired = true;
            agent_write_unrecorded(root, json!([home_note_op("raced")]));
        }
    };
    let value = protodactyl_server::api::redo_with(&state_for(root), redo, &mut hook).unwrap();
    assert_eq!(value["via"], "forward");
    assert_eq!(calls, 2);
    assert_eq!(title_text(root), "Hi");
    assert!(home_has_note(root, "raced"));
}

#[tokio::test]
async fn undo_by_the_shared_history_refuses_an_entry_that_is_not_the_one_it_matched() {
    use protodactyl_ops::history::{self, Entry};
    use protodactyl_ops::run::HistorySource;
    let project = temp_project("basic");
    let root = project.path();
    let design = root.join("design");
    let app = router_for_root(root, "tok");
    let ops = json!([set_title_op("Hi")]);
    let data = editor_write(&app, ops.clone(), "rename title").await;
    agent_write_unrecorded(root, json!([home_note_op("agent edit")]));
    let body = undo_body(&data, &ops, "rename title");
    let mut fired = false;
    let mut hook = |_: usize| {
        if !fired {
            fired = true;
            let mut loaded = history::load(&design).unwrap();
            let remove: Vec<protodactyl_ops::Op> = serde_json::from_value(json!([
                {"op": "annotation.rm", "screen": "home", "target": "root"}
            ]))
            .unwrap();
            let home = fs::read(design.join("screens/home.json")).unwrap();
            loaded.undo.push(Entry {
                seq: 2,
                label: "agent note".to_string(),
                source: HistorySource::Cli,
                at_ms: 0,
                after: [(
                    "screens/home.json".to_string(),
                    Some(protodactyl_model::rev(&home)),
                )]
                .into_iter()
                .collect(),
                inverse: remove,
                assets: false,
            });
            history::save(&design, &loaded).unwrap();
        }
    };
    let value = protodactyl_server::api::undo_with(&state_for(root), body, &mut hook).unwrap();
    assert_ne!(value["via"], "history");
    assert!(home_has_note(root, "agent edit"));
    let loaded = history::load(&design).unwrap();
    assert!(loaded.undo.iter().any(|entry| entry.label == "agent note"));
    assert_eq!(title_text(root), "Welcome back");
}

fn hold_write_lock(root: &Path) -> fs::File {
    let path = root.join("design/.protodactyl/write.lock");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let file = fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(path)
        .unwrap();
    file.lock().unwrap();
    file
}

#[tokio::test]
async fn a_busy_project_answers_503_with_the_reason_and_the_same_request_works_after() {
    let project = temp_project("basic");
    let root = project.path();
    let state = protodactyl_server::AppState::new(root.to_path_buf(), "tok", PORT)
        .with_lock_wait(std::time::Duration::from_millis(200));
    let app = protodactyl_server::router(state);
    let ops = json!([set_title_op("Hi")]);
    let data = editor_write(&app, ops.clone(), "rename title").await;
    let undo = undo_body(&data, &ops, "rename title");
    let before = fs::read(root.join("design/screens/login.json")).unwrap();
    let history_before = fs::read(root.join("design/.protodactyl/history.json")).unwrap();

    let held = hold_write_lock(root);
    let write = json!({"ops": [set_title_op("Busy")], "label": "busy"});
    for (path, body) in [("/api/ops", &write), ("/api/undo", &undo)] {
        let response = post_json(&app, path, "tok", body).await;
        assert_eq!(response.status(), 503, "{path}");
        let value = body_json(response).await;
        assert_eq!(value["ok"], false, "{path}");
        assert_eq!(value["error"]["code"], "IO", "{path}");
        assert_eq!(
            value["error"]["details"]["reason"], "write_locked",
            "{path}"
        );
        assert_eq!(value["error"]["details"]["waitedMs"], 200, "{path}");
        assert!(
            value["error"]["message"]
                .as_str()
                .unwrap()
                .contains("another process is writing"),
            "{path}"
        );
    }
    let redo = json!({"seq": 1, "label": "x", "forward": ops, "after": data["after"], "inverse": data["inverse"]});
    assert_eq!(
        post_json(&app, "/api/redo", "tok", &redo).await.status(),
        503
    );
    assert_eq!(
        fs::read(root.join("design/screens/login.json")).unwrap(),
        before
    );
    assert_eq!(
        fs::read(root.join("design/.protodactyl/history.json")).unwrap(),
        history_before
    );

    drop(held);
    assert_eq!(
        post_json(&app, "/api/ops", "tok", &write).await.status(),
        200
    );
    assert_eq!(title_text(root), "Busy");
}

async fn step(app: &axum::Router, path: &str, body: &Value) -> (u16, Value) {
    let response = post_json(app, path, "tok", body).await;
    let status = response.status().as_u16();
    let mut body = body_json(response).await;
    if body["data"].is_object() {
        body["data"] = flat(&body["data"]);
    }
    (status, body)
}

fn login_bytes(root: &Path) -> Vec<u8> {
    fs::read(root.join("design/screens/login.json")).unwrap()
}

fn agent_title(root: &Path, text: &str) {
    agent_write(root, json!([set_title_op(text)]), "agent title");
}

fn agent_fill(root: &Path, color: &str) {
    agent_write(root, json!([spacer_fill_op(color)]), "agent fill");
}

#[derive(Clone, Copy, Debug)]
enum Route {
    History,
    Stored,
    Narrowed,
}

fn prepare(root: &Path, route: Route) {
    match route {
        Route::History => {}
        Route::Stored => agent_write(root, json!([home_note_op("agent")]), "agent note"),
        Route::Narrowed => agent_fill(root, "#101010"),
    }
}

const ROUTES: [Route; 3] = [Route::History, Route::Stored, Route::Narrowed];

fn copy_of(value: &Value) -> Value {
    value.clone()
}

#[tokio::test]
async fn ops_undo_and_redo_replies_carry_the_body_for_the_opposite_step() {
    for route in ROUTES {
        let project = temp_project("basic");
        let root = project.path();
        let app = router_for_root(root, "tok");
        let ops = json!([set_title_op("Hi")]);
        let data = editor_write(&app, ops.clone(), "rename title").await;
        let undo = &data["undo"];
        assert_eq!(undo["label"], "rename title", "{route:?}");
        assert_eq!(undo["forward"], ops);
        assert_eq!(undo["inverse"], data["inverse"]);
        assert_eq!(undo["after"], data["after"]);
        assert_eq!(undo["seq"], data["historySeq"]);
        prepare(root, route);
        let (status, undone) = step(&app, "/api/undo", undo).await;
        assert_eq!(status, 200, "{route:?} {undone}");
        let redo = &undone["data"]["redo"];
        assert_eq!(redo["label"], "rename title", "{route:?}");
        assert_eq!(redo["forward"], ops);
        assert_eq!(redo["inverse"], data["inverse"]);
        assert!(redo["after"].is_object(), "{route:?} {undone}");
        let (status, redone) = step(&app, "/api/redo", redo).await;
        assert_eq!(status, 200, "{route:?} {redone}");
        let again = &redone["data"]["undo"];
        assert_eq!(again["label"], "rename title", "{route:?}");
        assert_eq!(again["forward"], ops);
        assert!(
            again["inverse"]
                .as_array()
                .is_some_and(|list| !list.is_empty())
        );
        assert!(again["after"].is_object());
    }
}

#[tokio::test]
async fn round_trips_with_only_the_servers_own_bodies_restore_the_bytes_at_every_step() {
    for route in ROUTES {
        let project = temp_project("basic");
        let root = project.path();
        let app = router_for_root(root, "tok");
        let ops = json!([set_title_op("Hi")]);
        let data = editor_write(&app, ops, "rename title").await;
        let edited = login_bytes(root);
        prepare(root, route);
        let prepared = login_bytes(root);
        let (status, undone) = step(&app, "/api/undo", &data["undo"]).await;
        assert_eq!(status, 200, "{route:?} {undone}");
        let undone_bytes = login_bytes(root);
        assert_eq!(title_text(root), "Welcome back", "{route:?}");
        let (status, redone) = step(&app, "/api/redo", &undone["data"]["redo"]).await;
        assert_eq!(status, 200, "{route:?} {redone}");
        assert_eq!(login_bytes(root), prepared, "{route:?}");
        assert_eq!(title_text(root), "Hi");
        let (status, undone_again) = step(&app, "/api/undo", &redone["data"]["undo"]).await;
        assert_eq!(status, 200, "{route:?} {undone_again}");
        assert_eq!(login_bytes(root), undone_bytes, "{route:?}");
        let (status, redone_again) = step(&app, "/api/redo", &undone_again["data"]["redo"]).await;
        assert_eq!(status, 200, "{route:?} {redone_again}");
        assert_eq!(login_bytes(root), prepared, "{route:?}");
        let _ = edited;
    }
}

#[tokio::test]
async fn round_trips_keep_an_agent_write_to_another_node_between_every_pair_of_steps() {
    for route in ROUTES {
        let project = temp_project("basic");
        let root = project.path();
        let app = router_for_root(root, "tok");
        let data = editor_write(&app, json!([set_title_op("Hi")]), "rename title").await;
        prepare(root, route);
        agent_fill(root, "#111111");
        let (status, undone) = step(&app, "/api/undo", &data["undo"]).await;
        assert_eq!(status, 200, "{route:?} {undone}");
        assert_eq!(title_text(root), "Welcome back", "{route:?}");
        assert_eq!(spacer_fill(root), json!("#111111"));
        agent_fill(root, "#222222");
        let (status, redone) = step(&app, "/api/redo", &undone["data"]["redo"]).await;
        assert_eq!(status, 200, "{route:?} {redone}");
        assert_eq!(title_text(root), "Hi", "{route:?}");
        assert_eq!(spacer_fill(root), json!("#222222"));
        agent_fill(root, "#333333");
        let (status, undone_again) = step(&app, "/api/undo", &redone["data"]["undo"]).await;
        assert_eq!(status, 200, "{route:?} {undone_again}");
        assert_eq!(title_text(root), "Welcome back", "{route:?}");
        assert_eq!(spacer_fill(root), json!("#333333"));
        agent_fill(root, "#444444");
        let (status, redone_again) = step(&app, "/api/redo", &undone_again["data"]["redo"]).await;
        assert_eq!(status, 200, "{route:?} {redone_again}");
        assert_eq!(title_text(root), "Hi", "{route:?}");
        assert_eq!(spacer_fill(root), json!("#444444"));
    }
}

#[tokio::test]
async fn round_trips_refuse_a_step_that_would_overwrite_an_agent_write_to_the_same_field() {
    for route in ROUTES {
        let project = temp_project("basic");
        let root = project.path();
        let app = router_for_root(root, "tok");
        let data = editor_write(&app, json!([set_title_op("Hi")]), "rename title").await;
        prepare(root, route);
        let (status, undone) = step(&app, "/api/undo", &data["undo"]).await;
        assert_eq!(status, 200, "{route:?} {undone}");
        agent_title(root, "Agent one");
        let bytes = login_bytes(root);
        let (status, refused) = step(&app, "/api/redo", &undone["data"]["redo"]).await;
        assert_eq!(status, 409, "{route:?} {refused}");
        assert_eq!(refused["error"]["code"], "REV_CONFLICT");
        assert_eq!(
            refused["error"]["message"],
            "can't redo: screens/login.json changed since \"rename title\""
        );
        assert_eq!(
            refused["error"]["details"]["files"],
            json!(["screens/login.json"])
        );
        assert_eq!(title_text(root), "Agent one");
        assert_eq!(login_bytes(root), bytes);
    }
}

#[tokio::test]
async fn an_undo_that_would_overwrite_an_agent_write_to_the_same_field_after_a_redo_is_refused() {
    for route in ROUTES {
        let project = temp_project("basic");
        let root = project.path();
        let app = router_for_root(root, "tok");
        let data = editor_write(&app, json!([set_title_op("Hi")]), "rename title").await;
        prepare(root, route);
        let (_, undone) = step(&app, "/api/undo", &data["undo"]).await;
        let (status, redone) = step(&app, "/api/redo", &undone["data"]["redo"]).await;
        assert_eq!(status, 200, "{route:?} {redone}");
        agent_title(root, "Agent two");
        let bytes = login_bytes(root);
        let (status, refused) = step(&app, "/api/undo", &redone["data"]["undo"]).await;
        assert_eq!(status, 409, "{route:?} {refused}");
        assert_eq!(
            refused["error"]["message"],
            "can't undo: screens/login.json changed since \"rename title\""
        );
        assert_eq!(title_text(root), "Agent two");
        assert_eq!(login_bytes(root), bytes);
    }
}

#[tokio::test]
async fn a_body_replayed_twice_never_applies_twice() {
    for route in ROUTES {
        let project = temp_project("basic");
        let root = project.path();
        let app = router_for_root(root, "tok");
        let data = editor_write(&app, json!([set_title_op("Hi")]), "rename title").await;
        prepare(root, route);
        let (status, undone) = step(&app, "/api/undo", &data["undo"]).await;
        assert_eq!(status, 200, "{route:?}");
        agent_title(root, "Agent between");
        let bytes = login_bytes(root);
        let (status, second) = step(&app, "/api/undo", &data["undo"]).await;
        assert!([200, 409].contains(&status), "{route:?} {second}");
        assert_eq!(login_bytes(root), bytes, "{route:?}");
        let (status, _) = step(&app, "/api/redo", &undone["data"]["redo"]).await;
        assert!([200, 409].contains(&status));
        let (status, third) = step(&app, "/api/redo", &undone["data"]["redo"]).await;
        assert!([200, 409].contains(&status), "{third}");
        assert!(["Agent between", "Hi"].contains(&title_text(root).as_str()));
    }
}

#[tokio::test]
async fn a_body_from_before_a_later_edit_by_the_same_person_is_refused_or_narrowed() {
    let project = temp_project("basic");
    let root = project.path();
    let app = router_for_root(root, "tok");
    let first = editor_write(&app, json!([set_title_op("First")]), "rename title").await;
    let second = editor_write(&app, json!([set_title_op("Second")]), "rename again").await;
    let bytes = login_bytes(root);
    let (status, refused) = step(&app, "/api/undo", &first["undo"]).await;
    assert_eq!(status, 409, "{refused}");
    assert_eq!(login_bytes(root), bytes);
    assert_eq!(title_text(root), "Second");
    let _ = second;
    let fill = editor_write(&app, json!([spacer_fill_op("#ABCDEF")]), "recolor").await;
    let (status, undone) = step(&app, "/api/undo", &fill["undo"]).await;
    assert_eq!(status, 200, "{undone}");
    assert_eq!(title_text(root), "Second");
}

fn old_undo(data: &Value, ops: &Value, label: &str) -> Value {
    undo_body(data, ops, label)
}

fn old_redo(data: &Value, undone: &Value, ops: &Value, label: &str, with_after: bool) -> Value {
    let mut body = json!({
        "seq": undone["data"]["historySeq"], "label": label, "forward": ops,
        "inverse": data["inverse"],
    });
    if with_after {
        body["after"] = undone["data"]["after"].clone();
    }
    body
}

#[tokio::test]
async fn two_tabs_with_the_same_label_cannot_redo_over_the_agent() {
    let project = temp_project("basic");
    let root = project.path();
    let app = router_for_root(root, "tok");
    let hi = json!([set_title_op("Hi")]);
    let tab_a = editor_write(&app, hi.clone(), "rename title").await;
    agent_write(root, json!([home_note_op("agent")]), "agent note");
    let (status, a_undone) = step(&app, "/api/undo", &old_undo(&tab_a, &hi, "rename title")).await;
    assert_eq!(status, 200, "{a_undone}");
    agent_title(root, "Agent");
    let yo = json!([set_title_op("Yo")]);
    let tab_b = editor_write(&app, yo.clone(), "rename title").await;
    agent_write(root, json!([home_note_op("agent two")]), "agent note two");
    let (status, b_undone) = step(&app, "/api/undo", &old_undo(&tab_b, &yo, "rename title")).await;
    assert_eq!(status, 200, "{b_undone}");
    assert_eq!(title_text(root), "Agent");
    let bytes = login_bytes(root);
    for with_after in [false, true] {
        let body = old_redo(&tab_a, &a_undone, &hi, "rename title", with_after);
        let (status, refused) = step(&app, "/api/redo", &body).await;
        assert_eq!(status, 409, "{with_after} {refused}");
        assert_eq!(title_text(root), "Agent");
        assert_eq!(login_bytes(root), bytes);
    }
    let mut stripped = copy_of(&a_undone["data"]["redo"]);
    stripped.as_object_mut().unwrap().remove("after");
    let (status, refused) = step(&app, "/api/redo", &stripped).await;
    assert_eq!(status, 409, "{refused}");
    assert_eq!(login_bytes(root), bytes);
}

#[tokio::test]
async fn a_redo_body_without_after_is_never_replayed() {
    let project = temp_project("basic");
    let root = project.path();
    let app = router_for_root(root, "tok");
    let hi = json!([set_title_op("Hi")]);
    let data = editor_write(&app, hi.clone(), "rename title").await;
    agent_write(root, json!([home_note_op("agent")]), "agent note");
    let (_, undone) = step(&app, "/api/undo", &old_undo(&data, &hi, "rename title")).await;
    agent_fill(root, "#555555");
    let bytes = login_bytes(root);
    for after in [None, Some(json!({}))] {
        let mut body = json!({
            "seq": undone["data"]["historySeq"], "label": "rename title", "forward": hi,
        });
        if let Some(after) = after {
            body["after"] = after;
        }
        let (status, refused) = step(&app, "/api/redo", &body).await;
        assert_eq!(status, 409, "{refused}");
        assert_eq!(login_bytes(root), bytes);
    }
}

#[tokio::test]
async fn a_redo_whose_after_names_only_an_unrelated_file_does_not_overwrite_the_agent() {
    let project = temp_project("basic");
    let root = project.path();
    let app = router_for_root(root, "tok");
    let hi = json!([set_title_op("Hi")]);
    let data = editor_write(&app, hi.clone(), "rename title").await;
    let (_, undone) = step(&app, "/api/undo", &old_undo(&data, &hi, "rename title")).await;
    agent_title(root, "Agent");
    let tokens = fs::read(root.join("design/tokens.json")).unwrap();
    let mut body = old_redo(&data, &undone, &hi, "rename title", false);
    body["after"] = json!({"tokens.json": protodactyl_model::rev(&tokens)});
    let (status, refused) = step(&app, "/api/redo", &body).await;
    assert_eq!(status, 409, "{refused}");
    assert_eq!(title_text(root), "Agent");
}

#[tokio::test]
async fn a_redo_whose_inverse_does_not_touch_the_fields_forward_touches_does_not_overwrite_the_agent()
 {
    let project = temp_project("basic");
    let root = project.path();
    let app = router_for_root(root, "tok");
    let hi = json!([set_title_op("Hi")]);
    let data = editor_write(&app, hi.clone(), "rename title").await;
    let (_, undone) = step(&app, "/api/undo", &old_undo(&data, &hi, "rename title")).await;
    agent_title(root, "Agent");
    for with_after in [true, false] {
        let mut body = old_redo(&data, &undone, &hi, "rename title", with_after);
        body["inverse"] = json!([spacer_fill_op("#123456")]);
        let (status, refused) = step(&app, "/api/redo", &body).await;
        assert_eq!(status, 409, "{with_after} {refused}");
        assert_eq!(title_text(root), "Agent");
    }
}

#[tokio::test]
async fn an_undo_whose_after_or_inverse_do_not_cover_forward_does_not_overwrite_the_agent() {
    let project = temp_project("basic");
    let root = project.path();
    let app = router_for_root(root, "tok");
    let hi = json!([set_title_op("Hi")]);
    let data = editor_write(&app, hi.clone(), "rename title").await;
    agent_title(root, "Agent");
    let tokens = fs::read(root.join("design/tokens.json")).unwrap();
    let mut body = old_undo(&data, &hi, "rename title");
    body["after"] = json!({"tokens.json": protodactyl_model::rev(&tokens)});
    let (status, refused) = step(&app, "/api/undo", &body).await;
    assert_eq!(status, 409, "{refused}");
    assert_eq!(title_text(root), "Agent");
    let mut body = old_undo(&data, &hi, "rename title");
    body["inverse"] = json!([spacer_fill_op("#123456")]);
    let (status, refused) = step(&app, "/api/undo", &body).await;
    assert_eq!(status, 409, "{refused}");
    assert_eq!(title_text(root), "Agent");
}

fn badge_op() -> Value {
    json!({"op": "node.add", "screen": "login", "parent": "root",
           "node": {"id": "badge", "type": "rect"}})
}

fn badge_fill_op(color: &str) -> Value {
    json!({"op": "node.set", "screen": "login", "id": "badge", "set": {"fill": color}})
}

fn login_has_node(root: &Path, id: &str) -> bool {
    fs::read_to_string(root.join("design/screens/login.json"))
        .unwrap()
        .contains(&format!("\"id\": \"{id}\""))
}

#[tokio::test]
async fn undo_of_an_added_node_the_agent_edited_is_refused_and_the_node_stays() {
    let project = temp_project("basic");
    let root = project.path();
    let app = router_for_root(root, "tok");
    let ops = json!([badge_op()]);
    let data = editor_write(&app, ops.clone(), "add badge").await;
    agent_write(
        root,
        json!([badge_fill_op("#00FF00")]),
        "agent fills the badge",
    );
    let bytes = login_bytes(root);
    let (status, refused) = step(&app, "/api/undo", &old_undo(&data, &ops, "add badge")).await;
    assert_eq!(status, 409, "{refused}");
    assert_eq!(login_bytes(root), bytes);
    assert!(login_has_node(root, "badge"));
}

#[tokio::test]
async fn redo_of_a_delete_the_agent_edited_afterwards_is_refused_and_the_node_stays() {
    let project = temp_project("basic");
    let root = project.path();
    let app = router_for_root(root, "tok");
    agent_write(root, json!([badge_op()]), "agent adds a badge");
    let ops = json!([{"op": "node.rm", "screen": "login", "id": "badge"}]);
    let data = editor_write(&app, ops.clone(), "delete badge").await;
    let (status, undone) = step(&app, "/api/undo", &old_undo(&data, &ops, "delete badge")).await;
    assert_eq!(status, 200, "{undone}");
    assert!(login_has_node(root, "badge"));
    agent_write(
        root,
        json!([badge_fill_op("#00FF00")]),
        "agent fills the badge",
    );
    let bytes = login_bytes(root);
    let body = old_redo(&data, &undone, &ops, "delete badge", true);
    let (status, refused) = step(&app, "/api/redo", &body).await;
    assert_eq!(status, 409, "{refused}");
    assert_eq!(login_bytes(root), bytes);
    assert!(login_has_node(root, "badge"));
}

fn badge_move_op(parent: &str, index: Option<u64>) -> Value {
    let mut op = json!({"op": "node.mv", "screen": "login", "id": "badge", "parent": parent});
    if let Some(index) = index {
        op["index"] = json!(index);
    }
    op
}

#[tokio::test]
async fn undo_of_an_added_node_the_agent_moved_is_refused_and_the_node_stays_where_the_agent_put_it()
 {
    for target in [
        badge_move_op("spacer", None),
        badge_move_op("root", Some(0)),
    ] {
        let project = temp_project("basic");
        let root = project.path();
        let app = router_for_root(root, "tok");
        let ops = json!([badge_op()]);
        let data = editor_write(&app, ops.clone(), "add badge").await;
        agent_write(root, json!([target]), "agent moves the badge");
        let bytes = login_bytes(root);
        let (status, refused) = step(&app, "/api/undo", &data["undo"]).await;
        assert_eq!(status, 409, "{refused}");
        assert_eq!(login_bytes(root), bytes);
        assert!(login_has_node(root, "badge"));
    }
}

#[tokio::test]
async fn redo_of_a_delete_the_agent_moved_into_its_own_frame_is_refused_and_the_frame_keeps_it() {
    let project = temp_project("basic");
    let root = project.path();
    let app = router_for_root(root, "tok");
    agent_write(root, json!([badge_op()]), "agent adds a badge");
    let ops = json!([{"op": "node.rm", "screen": "login", "id": "badge"}]);
    let data = editor_write(&app, ops.clone(), "delete badge").await;
    let (status, undone) = step(&app, "/api/undo", &data["undo"]).await;
    assert_eq!(status, 200, "{undone}");
    agent_write(
        root,
        json!([
            {"op": "node.add", "screen": "login", "parent": "root",
             "node": {"id": "box", "type": "frame"}},
            badge_move_op("box", None)
        ]),
        "agent frames the badge",
    );
    let bytes = login_bytes(root);
    let (status, refused) = step(&app, "/api/redo", &undone["data"]["redo"]).await;
    assert_eq!(status, 409, "{refused}");
    assert_eq!(login_bytes(root), bytes);
    assert!(login_has_node(root, "badge"));
}

#[tokio::test]
async fn undo_of_an_added_node_still_applies_when_the_agent_put_a_sibling_in_before_it_or_moved_it_and_back()
 {
    let project = temp_project("basic");
    let root = project.path();
    let app = router_for_root(root, "tok");
    let data = editor_write(&app, json!([badge_op()]), "add badge").await;
    agent_write(
        root,
        json!([{"op": "node.add", "screen": "login", "parent": "root", "index": 0,
                "node": {"id": "extra", "type": "rect"}}]),
        "agent adds a sibling first",
    );
    let (status, undone) = step(&app, "/api/undo", &data["undo"]).await;
    assert_eq!(status, 200, "{undone}");
    assert!(!login_has_node(root, "badge"));
    assert!(login_has_node(root, "extra"));

    let project = temp_project("basic");
    let root = project.path();
    let app = router_for_root(root, "tok");
    let data = editor_write(&app, json!([badge_op()]), "add badge").await;
    agent_write(
        root,
        json!([badge_move_op("spacer", None), badge_move_op("root", None)]),
        "agent moves it away and back",
    );
    let (status, undone) = step(&app, "/api/undo", &data["undo"]).await;
    assert_eq!(status, 200, "{undone}");
    assert!(!login_has_node(root, "badge"));
}

#[tokio::test]
async fn a_redo_body_without_an_inverse_is_never_replayed_even_when_its_after_is_current() {
    let project = temp_project("basic");
    let root = project.path();
    let app = router_for_root(root, "tok");
    let hi = json!([set_title_op("Hi")]);
    let data = editor_write(&app, hi.clone(), "rename title").await;
    let (status, undone) = step(&app, "/api/undo", &data["undo"]).await;
    assert_eq!(status, 200, "{undone}");
    agent_title(root, "Agent");
    let bytes = login_bytes(root);
    let current = json!({"screens/login.json": protodactyl_model::rev(&bytes)});
    let mut served = undone["data"]["redo"].clone();
    served["after"] = current.clone();
    let mut without = served.clone();
    without.as_object_mut().unwrap().remove("inverse");
    let mut empty = served.clone();
    empty["inverse"] = json!([]);
    let mut null = served.clone();
    null["inverse"] = Value::Null;
    let by_hand = json!({"seq": 1, "label": "rename title", "forward": hi, "after": current});
    for body in [without, empty, null, by_hand] {
        let (status, refused) = step(&app, "/api/redo", &body).await;
        assert_eq!(status, 409, "{body} {refused}");
        assert_eq!(login_bytes(root), bytes);
        assert_eq!(title_text(root), "Agent");
    }
}

#[tokio::test]
async fn an_undo_body_without_forward_or_inverse_never_replays_on_a_current_after() {
    let project = temp_project("basic");
    let root = project.path();
    let app = router_for_root(root, "tok");
    let hi = json!([set_title_op("Hi")]);
    let data = editor_write(&app, hi.clone(), "rename title").await;
    agent_title(root, "Agent");
    let bytes = login_bytes(root);
    let current = json!({"screens/login.json": protodactyl_model::rev(&bytes)});
    let mut served = data["undo"].clone();
    served["after"] = current;
    let mut no_forward = served.clone();
    no_forward.as_object_mut().unwrap().remove("forward");
    let mut empty_forward = served.clone();
    empty_forward["forward"] = json!([]);
    let mut no_inverse = served.clone();
    no_inverse.as_object_mut().unwrap().remove("inverse");
    let mut empty_inverse = served.clone();
    empty_inverse["inverse"] = json!([]);
    for body in [no_forward, empty_forward, no_inverse, empty_inverse] {
        let (status, refused) = step(&app, "/api/undo", &body).await;
        assert!(status == 400 || status == 409, "{body} {status} {refused}");
        assert_eq!(login_bytes(root), bytes);
        assert_eq!(title_text(root), "Agent");
    }
}

fn reformat_login(root: &Path) {
    let path = root.join("design/screens/login.json");
    let value: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let before = fs::read(&path).unwrap();
    fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
    assert_ne!(fs::read(&path).unwrap(), before);
}

#[tokio::test]
async fn an_undo_whose_after_is_stale_is_not_replayed_even_when_forward_and_inverse_still_fit() {
    let project = temp_project("basic");
    let root = project.path();
    let app = router_for_root(root, "tok");
    let data = editor_write(&app, json!([set_title_op("Hi")]), "rename title").await;
    reformat_login(root);
    let (status, undone) = step(&app, "/api/undo", &data["undo"]).await;
    assert_eq!(status, 200, "{undone}");
    assert_eq!(undone["data"]["via"], "narrowed");
    assert_eq!(title_text(root), "Welcome back");
}

#[tokio::test]
async fn a_redo_whose_after_is_stale_is_not_replayed_even_when_forward_and_inverse_still_fit() {
    let project = temp_project("basic");
    let root = project.path();
    let app = router_for_root(root, "tok");
    let data = editor_write(&app, json!([set_title_op("Hi")]), "rename title").await;
    let (status, undone) = step(&app, "/api/undo", &data["undo"]).await;
    assert_eq!(status, 200, "{undone}");
    reformat_login(root);
    let (status, redone) = step(&app, "/api/redo", &undone["data"]["redo"]).await;
    assert_eq!(status, 200, "{redone}");
    assert_eq!(redone["data"]["via"], "narrowed");
    assert_eq!(title_text(root), "Hi");
}

#[tokio::test]
async fn replies_no_longer_carry_the_top_level_inverse_after_history_seq_or_label() {
    let project = temp_project("basic");
    let root = project.path();
    let app = router_for_root(root, "tok");
    let response = post_json(
        &app,
        "/api/ops",
        "tok",
        &json!({"ops": [set_title_op("Hi")], "label": "rename title"}),
    )
    .await;
    let written = body_json(response).await;
    let undo = written["data"]["undo"].clone();
    let undone = body_json(post_json(&app, "/api/undo", "tok", &undo).await).await;
    let redone =
        body_json(post_json(&app, "/api/redo", "tok", &undone["data"]["redo"]).await).await;
    for reply in [&written, &undone, &redone] {
        for key in ["inverse", "after", "historySeq", "label"] {
            assert!(reply["data"].get(key).is_none(), "{key} in {reply}");
        }
    }
}

#[tokio::test]
async fn undo_of_an_added_node_the_agent_moved_to_the_front_with_its_neighbour_is_refused() {
    let project = temp_project("basic");
    let root = project.path();
    let app = router_for_root(root, "tok");
    let data = editor_write(&app, json!([badge_op()]), "add badge").await;
    agent_write(
        root,
        json!([
            badge_move_op("root", Some(0)),
            {"op": "node.mv", "screen": "login", "id": "submit", "parent": "root", "index": 0}
        ]),
        "agent moves the badge and submit to the front",
    );
    let bytes = login_bytes(root);
    let (status, refused) = step(&app, "/api/undo", &data["undo"]).await;
    assert_eq!(status, 409, "{refused}");
    assert_eq!(login_bytes(root), bytes);
    assert!(login_has_node(root, "badge"));
}
