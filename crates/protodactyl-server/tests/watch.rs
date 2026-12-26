mod common;

use std::collections::BTreeMap;
use std::fs;
use std::net::SocketAddr;
use std::path::Path;
use std::time::Duration;

use common::*;
use futures_util::StreamExt;
use protodactyl_ops::Op;
use protodactyl_ops::run::{WriteOpts, run_ops};
use protodactyl_ops::store::project_rev_on_disk;
use protodactyl_server::watch::{FileKind, classify};
use protodactyl_server::{ServerConfig, bind};
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio::sync::oneshot;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::tungstenite::{Error as WsError, Message};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const TOKEN: &str = "wstoken";

struct Live {
    addr: SocketAddr,
    root: std::path::PathBuf,
    state: protodactyl_server::AppState,
    project: tempfile::TempDir,
    stop: Option<oneshot::Sender<()>>,
    task: tokio::task::JoinHandle<()>,
}

impl Live {
    async fn start() -> Live {
        let project = temp_project("basic");
        let server = bind(ServerConfig {
            root: project.path().to_path_buf(),
            port: Some(0),
            token: Some(TOKEN.to_string()),
            commands: Value::Null,
        })
        .await
        .unwrap();
        Live::run(server, project.path().to_path_buf(), project)
    }

    async fn start_relative() -> Live {
        let parent = tempfile::tempdir().unwrap();
        copy_tree(&fixture_root("basic"), &parent.path().join("proj"));
        let server = protodactyl_server::bind_in(
            parent.path(),
            ServerConfig {
                root: std::path::PathBuf::from("proj"),
                port: Some(0),
                token: Some(TOKEN.to_string()),
                commands: Value::Null,
            },
        )
        .await
        .unwrap();
        let root = parent.path().join("proj");
        Live::run(server, root, parent)
    }

    fn run(
        server: protodactyl_server::Server,
        root: std::path::PathBuf,
        project: tempfile::TempDir,
    ) -> Live {
        let addr = server.addr;
        let state = server.state().clone();
        let (stop, rx) = oneshot::channel::<()>();
        let task = tokio::spawn(async move {
            server
                .run(async {
                    let _ = rx.await;
                })
                .await
                .unwrap();
        });
        Live {
            addr,
            root,
            state,
            project,
            stop: Some(stop),
            task,
        }
    }

    fn design(&self) -> std::path::PathBuf {
        self.root.join("design")
    }

    async fn socket(&self) -> Socket {
        let mut request = format!("ws://{}/ws", self.addr)
            .into_client_request()
            .unwrap();
        request
            .headers_mut()
            .insert("x-protodactyl-token", HeaderValue::from_static(TOKEN));
        let (socket, _) = tokio_tungstenite::connect_async(request).await.unwrap();
        socket
    }

    async fn finish(mut self) {
        let _ = self.stop.take().unwrap().send(());
        let _ = tokio::time::timeout(Duration::from_secs(10), self.task).await;
    }
}

async fn next_json(socket: &mut Socket, wait: Duration) -> Option<Value> {
    loop {
        match tokio::time::timeout(wait, socket.next()).await {
            Ok(Some(Ok(Message::Text(text)))) => return serde_json::from_str(text.as_str()).ok(),
            Ok(Some(Ok(_))) => continue,
            _ => return None,
        }
    }
}

async fn next_of_type(socket: &mut Socket, kind: &str) -> Value {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        let message = next_json(socket, left)
            .await
            .unwrap_or_else(|| panic!("no {kind} message within 10 s"));
        if message["type"] == kind {
            return message;
        }
    }
}

fn node_set(screen: &str, id: &str, key: &str, value: Value) -> Op {
    let mut set = BTreeMap::new();
    set.insert(key.to_string(), value);
    Op::NodeSet {
        screen: screen.to_string(),
        id: id.to_string(),
        set,
    }
}

async fn write_ops(root: &Path, ops: Vec<Op>) {
    let root = root.to_path_buf();
    tokio::task::spawn_blocking(move || {
        let opts = WriteOpts {
            dry_run: false,
            restore: false,
            record: None,
            expect_rev: None,
            replace_assets_prefixes: Vec::new(),
        };
        run_ops(&root, ops, &opts, &BTreeMap::new()).unwrap();
    })
    .await
    .unwrap();
}

fn file_entry<'a>(message: &'a Value, path: &str) -> Option<&'a Value> {
    message["files"]
        .as_array()?
        .iter()
        .find(|entry| entry["path"] == path)
}

#[test]
fn classify_follows_the_ruled_filters() {
    let design = Path::new("/p/design");
    let kind = |rel: &str| classify(design, &design.join(rel));
    assert_eq!(
        kind("screens/login.json"),
        Some(("screens/login.json".to_string(), FileKind::Screen))
    );
    assert_eq!(
        kind("components/button.json"),
        Some(("components/button.json".to_string(), FileKind::Component))
    );
    assert_eq!(kind("tokens.json").unwrap().1, FileKind::Tokens);
    assert_eq!(kind("flows.json").unwrap().1, FileKind::Flows);
    assert_eq!(kind("protodactyl.json").unwrap().1, FileKind::Manifest);
    assert_eq!(kind("assets/img/a.png").unwrap().1, FileKind::Asset);
    assert_eq!(
        kind(".protodactyl/reports/20261211T080000Z-a/report.json"),
        Some((
            ".protodactyl/reports/20261211T080000Z-a".to_string(),
            FileKind::Report
        ))
    );
    assert_eq!(
        kind(".protodactyl/reports/20261211T080000Z-a/mockup.png"),
        Some((
            ".protodactyl/reports/20261211T080000Z-a".to_string(),
            FileKind::Report
        ))
    );
    assert_eq!(
        kind(".protodactyl/imports/20261211T080000Z-a/report.json")
            .unwrap()
            .1,
        FileKind::Import
    );
    assert!(!protodactyl_server::files::readable_key(
        "screens/login.json.42.protodactyl-tmp"
    ));
    for dropped in [
        ".protodactyl/serve.json",
        ".protodactyl/captures/x/shot.png",
        ".protodactyl/reports/20261211T080000Z-a.tmp/report.json",
        "screens/login.json.1234.protodactyl-tmp",
        "screens/.protodactyl-tmp-abc",
        "screens/login.tmp",
        "screens",
        "notes.txt",
        ".protodactyl/other/file.json",
        ".protodactyl",
    ] {
        assert_eq!(kind(dropped), None, "{dropped}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ws_requires_token_and_same_origin() {
    let live = Live::start().await;
    let plain = format!("ws://{}/ws", live.addr);
    match tokio_tungstenite::connect_async(plain.clone()).await {
        Err(WsError::Http(response)) => assert_eq!(response.status(), 403),
        other => panic!("expected 403, got {:?}", other.map(|_| ())),
    }
    let mut request = plain.into_client_request().unwrap();
    request
        .headers_mut()
        .insert("x-protodactyl-token", HeaderValue::from_static("wrong"));
    match tokio_tungstenite::connect_async(request).await {
        Err(WsError::Http(response)) => assert_eq!(response.status(), 403),
        other => panic!("expected 403, got {:?}", other.map(|_| ())),
    }
    let mut request = format!("ws://{}/ws", live.addr)
        .into_client_request()
        .unwrap();
    request
        .headers_mut()
        .insert("x-protodactyl-token", HeaderValue::from_static(TOKEN));
    request
        .headers_mut()
        .insert("origin", HeaderValue::from_static("http://evil.test"));
    match tokio_tungstenite::connect_async(request).await {
        Err(WsError::Http(response)) => assert_eq!(response.status(), 403),
        other => panic!("expected 403, got {:?}", other.map(|_| ())),
    }
    let mut request = format!("ws://{}/ws", live.addr)
        .into_client_request()
        .unwrap();
    request
        .headers_mut()
        .insert("x-protodactyl-token", HeaderValue::from_static(TOKEN));
    request.headers_mut().insert(
        "origin",
        HeaderValue::from_str(&format!("http://127.0.0.1:{}", live.addr.port())).unwrap(),
    );
    assert!(tokio_tungstenite::connect_async(request).await.is_ok());
    live.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ws_receives_changed_with_node_ids() {
    let live = Live::start().await;
    let mut socket = live.socket().await;
    let hello = next_json(&mut socket, Duration::from_secs(10))
        .await
        .unwrap();
    assert_eq!(hello["type"], "hello");
    assert_eq!(
        hello["projectRev"],
        project_rev_on_disk(&live.design()).unwrap()
    );
    write_ops(
        live.project.path(),
        vec![node_set("login", "title", "text", json!("Hi"))],
    )
    .await;
    let changed = next_of_type(&mut socket, "changed").await;
    assert_eq!(changed["source"], "disk");
    assert_eq!(
        changed["projectRev"],
        project_rev_on_disk(&live.design()).unwrap()
    );
    let nodes = changed["nodes"].as_array().unwrap();
    assert_eq!(nodes.len(), 1);
    assert_eq!(nodes[0]["screen"], "login");
    assert_eq!(nodes[0]["ids"], json!(["title"]));
    assert_eq!(nodes[0]["truncated"], false);
    let entry = file_entry(&changed, "screens/login.json").expect("login file entry");
    assert_eq!(entry["kind"], "screen");
    assert_eq!(
        entry["rev"],
        protodactyl_model::rev(&fs::read(live.design().join("screens/login.json")).unwrap())
    );
    live.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn token_and_component_edits_pulse_resolved_nodes() {
    let live = Live::start().await;
    let mut socket = live.socket().await;
    next_of_type(&mut socket, "hello").await;
    write_ops(
        live.project.path(),
        vec![Op::TokenSet {
            path: "color.surface".to_string(),
            value: json!("#EEEEEE"),
            mode: Some("light".to_string()),
            kind: None,
        }],
    )
    .await;
    let changed = next_of_type(&mut socket, "changed").await;
    assert_eq!(
        file_entry(&changed, "tokens.json").unwrap()["kind"],
        "tokens"
    );
    let nodes = changed["nodes"].as_array().unwrap();
    let login = nodes
        .iter()
        .find(|entry| entry["screen"] == "login")
        .expect("login pulsed by a token edit");
    assert!(
        login["ids"]
            .as_array()
            .unwrap()
            .iter()
            .any(|id| id == "root")
    );
    live.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn post_ops_changes_are_reported_as_editor_source() {
    let live = Live::start().await;
    let mut socket = live.socket().await;
    next_of_type(&mut socket, "hello").await;
    let rev = project_rev_on_disk(&live.design()).unwrap();
    let body = json!({
        "ops": [{"op": "annotation.add", "screen": "login", "target": "title", "text": "Via editor"}],
        "expectRev": {"project": rev}
    });
    let (status, value) = http(live.addr, "POST", "/api/ops", TOKEN, Some(&body)).await;
    assert_eq!(status, 200, "{value}");
    let changed = next_of_type(&mut socket, "changed").await;
    assert_eq!(changed["source"], "editor");
    assert_eq!(changed["label"], "editor edit");
    assert_eq!(changed["projectRev"], value["data"]["projectRev"]);
    write_ops(
        live.project.path(),
        vec![node_set("login", "title", "text", json!("Disk edit"))],
    )
    .await;
    let later = next_of_type(&mut socket, "changed").await;
    assert_eq!(later["source"], "disk");
    assert!(later.get("label").is_none());
    live.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn editor_changed_messages_carry_the_gesture_label() {
    let live = Live::start().await;
    let mut socket = live.socket().await;
    next_of_type(&mut socket, "hello").await;
    let body = json!({
        "label": "move title",
        "ops": [{"op": "node.set", "screen": "login", "id": "title", "set": {"text": "Moved"}}]
    });
    let (status, value) = http(live.addr, "POST", "/api/ops", TOKEN, Some(&body)).await;
    assert_eq!(status, 200, "{value}");
    let changed = next_of_type(&mut socket, "changed").await;
    assert_eq!(changed["source"], "editor");
    assert_eq!(changed["label"], "move title");
    live.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn burst_of_writes_is_debounced_and_converges() {
    let live = Live::start().await;
    let mut socket = live.socket().await;
    next_of_type(&mut socket, "hello").await;
    for index in 0..20 {
        write_ops(
            live.project.path(),
            vec![node_set(
                "login",
                "title",
                "text",
                json!(format!("Burst {index}")),
            )],
        )
        .await;
    }
    let mut count = 0;
    let mut last = Value::Null;
    while let Some(message) = next_json(&mut socket, Duration::from_secs(3)).await {
        if message["type"] == "changed" {
            count += 1;
            last = message["projectRev"].clone();
        }
    }
    assert!(count >= 1, "no changed message");
    assert!(count <= 5, "{count} changed messages for one burst");
    assert_eq!(last, project_rev_on_disk(&live.design()).unwrap());
    let (status, project) = http(live.addr, "GET", "/api/project", TOKEN, None).await;
    assert_eq!(status, 200);
    assert_eq!(project["projectRev"], last);
    assert_eq!(
        project["screens"]["login"]["root"]["children"][0]["text"],
        "Burst 19"
    );
    live.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn invalid_file_keeps_last_good_state() {
    let live = Live::start().await;
    let mut socket = live.socket().await;
    next_of_type(&mut socket, "hello").await;
    let (_, before) = http(live.addr, "GET", "/api/project", TOKEN, None).await;
    let good = fs::read(live.design().join("screens/home.json")).unwrap();

    fs::write(live.design().join("screens/home.json"), b"{ \"id\": ").unwrap();
    let invalid = next_of_type(&mut socket, "invalid").await;
    assert_eq!(invalid["file"], "screens/home.json");
    assert!(!invalid["message"].as_str().unwrap().is_empty());
    let (status, during) = http(live.addr, "GET", "/api/project", TOKEN, None).await;
    assert_eq!(status, 200);
    assert_eq!(during, before);

    fs::write(live.design().join("screens/home.json"), b"").unwrap();
    let empty = next_of_type(&mut socket, "invalid").await;
    assert_eq!(empty["file"], "screens/home.json");
    let (_, still) = http(live.addr, "GET", "/api/project", TOKEN, None).await;
    assert_eq!(still, before);
    assert!(still["screens"]["home"].is_object());

    fs::write(live.design().join("screens/home.json"), &good).unwrap();
    let changed = next_of_type(&mut socket, "changed").await;
    assert_eq!(
        changed["projectRev"],
        project_rev_on_disk(&live.design()).unwrap()
    );
    assert!(file_entry(&changed, "screens/home.json").is_some());
    let (_, after) = http(live.addr, "GET", "/api/project", TOKEN, None).await;
    assert_eq!(after["projectRev"], before["projectRev"]);
    live.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn noise_is_dropped_and_report_folders_coalesce() {
    let live = Live::start().await;
    let mut socket = live.socket().await;
    next_of_type(&mut socket, "hello").await;
    let design = live.design();
    fs::create_dir_all(design.join(".protodactyl/captures/x")).unwrap();
    fs::write(design.join(".protodactyl/captures/x/shot.png"), b"png").unwrap();
    fs::write(design.join(".protodactyl/serve.json"), b"{}").unwrap();
    fs::write(design.join("scratch.tmp"), b"x").unwrap();
    assert!(
        next_json(&mut socket, Duration::from_millis(1500))
            .await
            .is_none()
    );

    let report = design.join(".protodactyl/reports/20261211T080000Z-login@default-web");
    fs::create_dir_all(&report).unwrap();
    fs::write(report.join("mockup.png"), b"png").unwrap();
    fs::write(report.join("side-by-side.png"), b"png").unwrap();
    fs::write(report.join("report.json"), b"{\"screen\":\"login\"}").unwrap();
    let changed = next_of_type(&mut socket, "changed").await;
    let files = changed["files"].as_array().unwrap();
    assert_eq!(files.len(), 1, "{files:?}");
    assert_eq!(
        files[0]["path"],
        ".protodactyl/reports/20261211T080000Z-login@default-web"
    );
    assert_eq!(files[0]["kind"], "report");
    assert_eq!(changed["nodes"], json!([]));
    live.finish().await;
}

#[test]
fn rescan_and_error_events_schedule_a_reload() {
    use notify::{Event, EventKind};
    use protodactyl_server::watch::{Signal, signals};
    use std::path::PathBuf;
    assert_eq!(
        signals(Err(notify::Error::generic("overflow"))),
        vec![Signal::Rescan]
    );
    assert_eq!(
        signals(Ok(Event::new(EventKind::Any))),
        vec![Signal::Rescan]
    );
    assert_eq!(
        signals(Ok(Event::new(EventKind::Access(
            notify::event::AccessKind::Any
        )))),
        Vec::<Signal>::new()
    );
    let event = Event::new(EventKind::Any)
        .add_path(PathBuf::from("a"))
        .add_path(PathBuf::from("b"));
    assert_eq!(
        signals(Ok(event)),
        vec![Signal::Path("a".into()), Signal::Path("b".into())]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn shutdown_closes_open_websockets() {
    let mut live = Live::start().await;
    let mut socket = live.socket().await;
    assert!(
        next_json(&mut socket, Duration::from_secs(10))
            .await
            .is_some()
    );
    let _ = live.stop.take().unwrap().send(());
    let finished = tokio::time::timeout(Duration::from_secs(3), &mut live.task).await;
    assert!(finished.is_ok(), "run did not return with a websocket open");
    let ended = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            match socket.next().await {
                None | Some(Err(_)) | Some(Ok(Message::Close(_))) => break,
                Some(Ok(_)) => {}
            }
        }
    })
    .await;
    assert!(ended.is_ok(), "client never saw a close");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn hello_lists_the_files_that_are_invalid_right_now() {
    let live = Live::start().await;
    let mut first = live.socket().await;
    let hello = next_of_type(&mut first, "hello").await;
    assert_eq!(hello["invalid"], json!([]));
    let good = fs::read(live.design().join("screens/home.json")).unwrap();

    fs::write(live.design().join("screens/home.json"), b"{ \"id\": ").unwrap();
    next_of_type(&mut first, "invalid").await;

    let mut late = live.socket().await;
    let hello = next_of_type(&mut late, "hello").await;
    let invalid = hello["invalid"].as_array().unwrap();
    assert_eq!(invalid.len(), 1);
    assert_eq!(invalid[0]["file"], "screens/home.json");
    assert!(!invalid[0]["message"].as_str().unwrap().is_empty());

    fs::write(live.design().join("screens/home.json"), &good).unwrap();
    next_of_type(&mut first, "changed").await;
    let mut after = live.socket().await;
    let hello = next_of_type(&mut after, "hello").await;
    assert_eq!(hello["invalid"], json!([]));
    live.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_watcher_can_start_before_the_server_runs_and_fails_loudly() {
    let missing = tempfile::tempdir().unwrap();
    let mut server = bind(ServerConfig {
        root: missing.path().to_path_buf(),
        port: Some(0),
        token: None,
        commands: Value::Null,
    })
    .await
    .unwrap();
    let error = server.watch().expect_err("no design folder to watch");
    assert_eq!(error.code, protodactyl_model::error::ErrorCode::Io);

    let project = temp_project("basic");
    let mut server = bind(ServerConfig {
        root: project.path().to_path_buf(),
        port: Some(0),
        token: Some(TOKEN.to_string()),
        commands: Value::Null,
    })
    .await
    .unwrap();
    server.watch().unwrap();
    let addr = server.addr;
    let (stop, rx) = oneshot::channel::<()>();
    let task = tokio::spawn(async move {
        server
            .run(async {
                let _ = rx.await;
            })
            .await
            .unwrap();
    });
    let (status, value) = http(addr, "GET", "/api/project", TOKEN, None).await;
    assert_eq!(status, 200);
    assert!(value["screens"]["login"].is_object());
    let _ = stop.send(());
    let _ = tokio::time::timeout(Duration::from_secs(10), task).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn two_writes_in_one_window_never_borrow_each_others_label() {
    let live = Live::start().await;
    let mut socket = live.socket().await;
    next_of_type(&mut socket, "hello").await;
    let first = json!({
        "label": "first",
        "ops": [{"op": "node.set", "screen": "login", "id": "title", "set": {"text": "One"}}]
    });
    let second = json!({
        "label": "second",
        "ops": [{"op": "annotation.add", "screen": "home", "target": "root", "text": "Two"}]
    });
    let (status, _) = http(live.addr, "POST", "/api/ops", TOKEN, Some(&first)).await;
    assert_eq!(status, 200);
    let (status, last) = http(live.addr, "POST", "/api/ops", TOKEN, Some(&second)).await;
    assert_eq!(status, 200);
    let target = last["data"]["projectRev"].clone();
    loop {
        let message = next_of_type(&mut socket, "changed").await;
        let files: Vec<String> = message["files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|file| file["path"].as_str().unwrap().to_string())
            .collect();
        match message["label"].as_str() {
            Some("first") => assert!(files.iter().all(|f| f == "screens/login.json"), "{message}"),
            Some("second") => assert!(files.iter().all(|f| f == "screens/home.json"), "{message}"),
            Some(other) => panic!("unexpected label {other}"),
            None => {}
        }
        if message["projectRev"] == target {
            break;
        }
    }
    live.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_write_that_changes_nothing_does_not_take_over_the_label() {
    let live = Live::start().await;
    let mut socket = live.socket().await;
    next_of_type(&mut socket, "hello").await;
    let real = json!({
        "label": "real edit",
        "ops": [{"op": "node.set", "screen": "login", "id": "title", "set": {"text": "One"}}]
    });
    let nothing = json!({"label": "nothing", "ops": []});
    let (status, _) = http(live.addr, "POST", "/api/ops", TOKEN, Some(&real)).await;
    assert_eq!(status, 200);
    let (status, _) = http(live.addr, "POST", "/api/ops", TOKEN, Some(&nothing)).await;
    assert_eq!(status, 200);
    let changed = next_of_type(&mut socket, "changed").await;
    assert_eq!(changed["source"], "editor");
    assert_eq!(changed["label"], "real edit");
    live.finish().await;
}

async fn changed_within(socket: &mut Socket, wait: Duration) -> Vec<Value> {
    let mut found = Vec::new();
    while let Some(message) = next_json(socket, wait).await {
        if message["type"] == "changed" {
            found.push(message);
        }
    }
    found
}

fn write_asset(root: &Path, name: &str, bytes: &[u8]) {
    let target = root.join("design/assets/images").join(name);
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::write(target, bytes).unwrap();
}

#[test]
fn a_relative_root_is_resolved_against_the_base_directory() {
    use protodactyl_server::state::absolute_in;
    let base = Path::new(if cfg!(windows) { "C:\\work" } else { "/work" });
    let joined = |tail: &str| base.join(tail);
    assert_eq!(absolute_in(base, Path::new("proj")), joined("proj"));
    assert_eq!(absolute_in(base, Path::new(".")), base);
    assert_eq!(absolute_in(base, Path::new("a/../proj")), joined("proj"));
    assert_eq!(absolute_in(base, Path::new("./proj/.")), joined("proj"));
    assert_eq!(
        absolute_in(&joined("deep/er"), Path::new("../proj")),
        joined("deep/proj")
    );
    assert_eq!(absolute_in(base, &joined("abs")), joined("abs"));
}

#[test]
fn state_roots_are_absolute() {
    let state = protodactyl_server::AppState::new(std::path::PathBuf::from("proj"), "t", 1);
    assert!(state.root.is_absolute());
    assert!(state.design_dir().is_absolute());
}

#[cfg(windows)]
#[test]
fn classify_matches_drive_case_and_mixed_slashes() {
    let design = Path::new("C:\\p\\design");
    let hit = |path: &str| classify(design, Path::new(path)).map(|(key, _)| key);
    assert_eq!(
        hit("C:\\p\\design\\tokens.json").as_deref(),
        Some("tokens.json")
    );
    assert_eq!(
        hit("c:\\p\\design\\tokens.json").as_deref(),
        Some("tokens.json")
    );
    assert_eq!(
        hit("C:/p/design/screens/login.json").as_deref(),
        Some("screens/login.json")
    );
    assert_eq!(
        hit("C:\\p\\design/assets/images/a.png").as_deref(),
        Some("assets/images/a.png")
    );
    assert_eq!(hit("C:\\p\\other\\tokens.json"), None);
}

#[test]
fn a_bare_directory_under_assets_is_not_an_asset_change() {
    let dir = tempfile::tempdir().unwrap();
    let design = dir.path().join("design");
    fs::create_dir_all(design.join("assets/fonts")).unwrap();
    fs::write(design.join("assets/fonts/.gitkeep"), b"").unwrap();
    assert_eq!(classify(&design, &design.join("assets/fonts")), None);
    assert_eq!(classify(&design, &design.join("assets")), None);
    assert_eq!(
        classify(&design, &design.join("assets/fonts/.gitkeep")).map(|(key, _)| key),
        Some("assets/fonts/.gitkeep".to_string())
    );
    assert_eq!(
        classify(&design, &design.join("assets/fonts/gone.ttf")).map(|(key, _)| key),
        Some("assets/fonts/gone.ttf".to_string())
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_relative_root_still_reports_screen_token_and_asset_changes() {
    let live = Live::start_relative().await;
    let mut socket = live.socket().await;
    next_of_type(&mut socket, "hello").await;
    write_ops(
        &live.root,
        vec![node_set("login", "title", "text", json!("Relative edit"))],
    )
    .await;
    let message = next_of_type(&mut socket, "changed").await;
    assert!(
        file_entry(&message, "screens/login.json").is_some(),
        "{message}"
    );
    let tokens = live.design().join("tokens.json");
    let text = fs::read_to_string(&tokens)
        .unwrap()
        .replace("#2563EB", "#2563EC");
    fs::write(&tokens, text).unwrap();
    let message = next_of_type(&mut socket, "changed").await;
    assert!(file_entry(&message, "tokens.json").is_some(), "{message}");
    write_asset(&live.root, "new.png", b"png");
    let message = next_of_type(&mut socket, "changed").await;
    assert!(
        file_entry(&message, "assets/images/new.png").is_some(),
        "{message}"
    );
    live.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn one_asset_write_gives_one_changed_message_naming_the_file() {
    let live = Live::start().await;
    fs::create_dir_all(live.design().join("assets/images")).unwrap();
    let mut socket = live.socket().await;
    next_of_type(&mut socket, "hello").await;
    let early = changed_within(&mut socket, Duration::from_millis(900)).await;
    assert!(early.is_empty(), "{early:?}");
    write_asset(&live.root, "one.png", b"png");
    let messages = changed_within(&mut socket, Duration::from_millis(1200)).await;
    assert_eq!(messages.len(), 1, "{messages:?}");
    let files = messages[0]["files"].as_array().unwrap();
    assert_eq!(files.len(), 1, "{messages:?}");
    assert_eq!(files[0]["path"], "assets/images/one.png");
    live.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_removed_asset_is_still_announced() {
    let live = Live::start().await;
    write_asset(&live.root, "gone.png", b"png");
    let mut socket = live.socket().await;
    next_of_type(&mut socket, "hello").await;
    let _ = changed_within(&mut socket, Duration::from_millis(900)).await;
    fs::remove_file(live.design().join("assets/images/gone.png")).unwrap();
    let message = next_of_type(&mut socket, "changed").await;
    let entry =
        file_entry(&message, "assets/images/gone.png").unwrap_or_else(|| panic!("{message}"));
    assert!(entry["rev"].is_null());
    live.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_asset_written_with_the_editors_notes_is_attributed_to_the_editor() {
    let live = Live::start().await;
    fs::create_dir_all(live.design().join("assets/images")).unwrap();
    let mut socket = live.socket().await;
    next_of_type(&mut socket, "hello").await;
    let _ = changed_within(&mut socket, Duration::from_millis(900)).await;
    let root = live.root.clone();
    let result = tokio::task::spawn_blocking(move || {
        let opts = WriteOpts {
            dry_run: false,
            restore: false,
            record: None,
            expect_rev: None,
            replace_assets_prefixes: Vec::new(),
        };
        let mut extra = BTreeMap::new();
        extra.insert("assets/images/mine.png".to_string(), b"png".to_vec());
        run_ops(&root, Vec::new(), &opts, &extra).unwrap()
    })
    .await
    .unwrap();
    let commit = result.commit.unwrap();
    let paths: std::collections::BTreeSet<String> = commit
        .created
        .iter()
        .chain(&commit.changed)
        .cloned()
        .collect();
    assert!(paths.contains("assets/images/mine.png"), "{paths:?}");
    live.state.note_ops(paths, "add image");
    let messages = changed_within(&mut socket, Duration::from_millis(1500)).await;
    assert!(!messages.is_empty());
    for message in &messages {
        assert_eq!(message["source"], "editor", "{message}");
    }
    live.finish().await;
}

#[cfg(windows)]
#[test]
fn a_drive_relative_root_becomes_absolute() {
    use protodactyl_server::state::absolute_in;
    let resolved = absolute_in(Path::new("D:\\work"), Path::new("C:proj"));
    assert!(resolved.is_absolute(), "{resolved:?}");
    assert!(resolved.ends_with("proj"), "{resolved:?}");
    let rooted = absolute_in(Path::new("D:\\work"), Path::new("\\proj"));
    assert_eq!(rooted, Path::new("D:\\proj"));
}

fn login_title(project: &Value) -> String {
    project["screens"]["login"]["root"]["children"][0]["text"]
        .as_str()
        .unwrap()
        .to_string()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_read_right_after_a_disk_write_sees_it() {
    let live = Live::start().await;
    let mut socket = live.socket().await;
    next_of_type(&mut socket, "hello").await;
    write_ops(
        live.project.path(),
        vec![node_set("login", "title", "text", json!("Fresh"))],
    )
    .await;
    let disk = project_rev_on_disk(&live.design()).unwrap();
    let (status, project) = http(live.addr, "GET", "/api/project", TOKEN, None).await;
    assert_eq!(status, 200);
    assert_eq!(login_title(&project), "Fresh");
    assert_eq!(project["projectRev"], disk);
    let (_, validate) = http(live.addr, "GET", "/api/validate", TOKEN, None).await;
    assert_eq!(validate["projectRev"], disk);
    live.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_read_right_after_an_editor_write_sees_it() {
    let live = Live::start().await;
    let mut socket = live.socket().await;
    next_of_type(&mut socket, "hello").await;
    let body = json!({
        "ops": [{"op": "node.set", "screen": "login", "id": "title", "set": {"text": "Editor"}}]
    });
    let (status, value) = http(live.addr, "POST", "/api/ops", TOKEN, Some(&body)).await;
    assert_eq!(status, 200, "{value}");
    let (_, project) = http(live.addr, "GET", "/api/project", TOKEN, None).await;
    assert_eq!(login_title(&project), "Editor");
    assert_eq!(project["projectRev"], value["data"]["projectRev"]);
    live.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_early_read_does_not_hide_or_double_the_change_message() {
    let live = Live::start().await;
    let mut socket = live.socket().await;
    next_of_type(&mut socket, "hello").await;
    write_ops(
        live.project.path(),
        vec![node_set("login", "title", "text", json!("Once"))],
    )
    .await;
    let (_, project) = http(live.addr, "GET", "/api/project", TOKEN, None).await;
    assert_eq!(login_title(&project), "Once");
    let messages = changed_within(&mut socket, Duration::from_millis(1800)).await;
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert_eq!(
        messages[0]["projectRev"],
        project_rev_on_disk(&live.design()).unwrap()
    );
    assert_eq!(messages[0]["nodes"][0]["ids"], json!(["title"]));
    live.finish().await;
}

async fn settled_with_title(live: &Live, socket: &mut Socket, text: &str) -> String {
    write_ops(
        live.project.path(),
        vec![node_set("login", "title", "text", json!(text))],
    )
    .await;
    let messages = changed_within(socket, Duration::from_millis(1500)).await;
    assert!(!messages.is_empty());
    project_rev_on_disk(&live.design()).unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_disk_write_that_takes_an_editor_write_back_at_once_is_still_announced() {
    let live = Live::start().await;
    let mut socket = live.socket().await;
    next_of_type(&mut socket, "hello").await;
    let settled = settled_with_title(&live, &mut socket, "Settled").await;
    let body = json!({
        "ops": [{"op": "node.set", "screen": "login", "id": "title", "set": {"text": "Editor"}}]
    });
    let (status, value) = http(live.addr, "POST", "/api/ops", TOKEN, Some(&body)).await;
    assert_eq!(status, 200, "{value}");
    assert_ne!(value["data"]["projectRev"], json!(settled));
    write_ops(
        live.project.path(),
        vec![node_set("login", "title", "text", json!("Settled"))],
    )
    .await;
    assert_eq!(project_rev_on_disk(&live.design()).unwrap(), settled);
    let messages = changed_within(&mut socket, Duration::from_millis(1800)).await;
    let last = messages.last().expect("the editor was not told");
    assert_eq!(last["projectRev"], json!(settled));
    assert!(file_entry(last, "screens/login.json").is_some());
    live.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_write_taken_back_at_once_is_announced_when_a_reader_saw_it() {
    let live = Live::start().await;
    let mut socket = live.socket().await;
    next_of_type(&mut socket, "hello").await;
    let settled = settled_with_title(&live, &mut socket, "Settled").await;
    write_ops(
        live.project.path(),
        vec![node_set("login", "title", "text", json!("Seen"))],
    )
    .await;
    let (_, project) = http(live.addr, "GET", "/api/project", TOKEN, None).await;
    assert_eq!(login_title(&project), "Seen");
    write_ops(
        live.project.path(),
        vec![node_set("login", "title", "text", json!("Settled"))],
    )
    .await;
    let messages = changed_within(&mut socket, Duration::from_millis(1800)).await;
    let last = messages.last().expect("the reader was not told");
    assert_eq!(last["projectRev"], json!(settled));
    live.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn reads_during_a_burst_of_two_file_writes_are_never_torn() {
    let live = Live::start().await;
    let mut socket = live.socket().await;
    next_of_type(&mut socket, "hello").await;
    let root = live.root.clone();
    let writer = tokio::task::spawn_blocking(move || {
        for index in 0..40 {
            let text = json!(format!("pair {index}"));
            let opts = WriteOpts {
                dry_run: false,
                restore: false,
                record: None,
                expect_rev: None,
                replace_assets_prefixes: Vec::new(),
            };
            run_ops(
                &root,
                vec![
                    node_set("login", "title", "text", text.clone()),
                    node_set("home", "greeting", "text", text),
                ],
                &opts,
                &BTreeMap::new(),
            )
            .unwrap();
        }
    });
    let mut reads = 0;
    while !writer.is_finished() || reads < 20 {
        let (status, project) = http(live.addr, "GET", "/api/project", TOKEN, None).await;
        assert_eq!(status, 200);
        let home = project["screens"]["home"]["root"]["children"]
            .as_array()
            .unwrap()
            .iter()
            .find(|node| node["id"] == "greeting")
            .unwrap()["text"]
            .clone();
        let login = login_title(&project);
        if login.starts_with("pair ") || home.as_str().unwrap().starts_with("pair ") {
            assert_eq!(json!(login), home, "torn read at {reads}");
        }
        reads += 1;
    }
    writer.await.unwrap();
    live.finish().await;
}

async fn write_recorded(root: &Path, ops: Vec<Op>, label: &str) -> u64 {
    use protodactyl_ops::run::{HistorySource, Record};
    let root = root.to_path_buf();
    let label = label.to_string();
    tokio::task::spawn_blocking(move || {
        let opts = WriteOpts {
            dry_run: false,
            restore: false,
            record: Some(Record {
                label,
                source: HistorySource::Cli,
            }),
            expect_rev: None,
            replace_assets_prefixes: Vec::new(),
        };
        run_ops(&root, ops, &opts, &BTreeMap::new())
            .unwrap()
            .history_seq
            .unwrap()
    })
    .await
    .unwrap()
}

fn seqs_of(message: &Value) -> Vec<u64> {
    message["seqs"]
        .as_array()
        .map(|list| list.iter().map(|seq| seq.as_u64().unwrap()).collect())
        .unwrap_or_default()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_changed_message_carries_the_seq_of_the_editor_write() {
    let live = Live::start().await;
    let mut socket = live.socket().await;
    next_of_type(&mut socket, "hello").await;
    let body = json!({
        "label": "rename title",
        "ops": [{"op": "node.set", "screen": "login", "id": "title", "set": {"text": "Seq"}}]
    });
    let (status, value) = http(live.addr, "POST", "/api/ops", TOKEN, Some(&body)).await;
    assert_eq!(status, 200, "{value}");
    let seq = flat(&value["data"])["historySeq"].as_u64().unwrap();
    let changed = next_of_type(&mut socket, "changed").await;
    assert_eq!(changed["source"], "editor");
    assert_eq!(changed["label"], "rename title");
    assert_eq!(changed["seq"], json!(seq));
    assert_eq!(seqs_of(&changed), vec![seq]);
    live.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_undo_and_a_redo_message_carry_the_seq_of_the_step() {
    let live = Live::start().await;
    let mut socket = live.socket().await;
    next_of_type(&mut socket, "hello").await;
    let ops = json!([{"op": "node.set", "screen": "login", "id": "title", "set": {"text": "Seq"}}]);
    let body = json!({"label": "rename title", "ops": ops});
    let (_, written) = http(live.addr, "POST", "/api/ops", TOKEN, Some(&body)).await;
    let data = flat(&written["data"]);
    let first = next_of_type(&mut socket, "changed").await;
    let undo = json!({
        "seq": data["historySeq"], "label": "rename title", "forward": ops,
        "inverse": data["inverse"], "after": data["after"],
    });
    let (status, undone) = http(live.addr, "POST", "/api/undo", TOKEN, Some(&undo)).await;
    assert_eq!(status, 200, "{undone}");
    assert_eq!(undone["data"]["via"], "history");
    let step = flat(&undone["data"])["historySeq"].as_u64().unwrap();
    let second = next_of_type(&mut socket, "changed").await;
    assert_eq!(second["label"], "undo rename title");
    assert_eq!(second["seq"], json!(step));
    assert_eq!(seqs_of(&second), vec![step]);
    assert_eq!(first["seq"], json!(step));
    let redo = json!({
        "seq": step, "label": "rename title", "forward": ops, "after": flat(&undone["data"])["after"],
    });
    let (status, redone) = http(live.addr, "POST", "/api/redo", TOKEN, Some(&redo)).await;
    assert_eq!(status, 200, "{redone}");
    let third = next_of_type(&mut socket, "changed").await;
    assert_eq!(third["label"], "redo rename title");
    assert_eq!(third["seq"], json!(step));
    live.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_cli_side_write_message_carries_the_seq_of_its_history_entry() {
    let live = Live::start().await;
    let mut socket = live.socket().await;
    next_of_type(&mut socket, "hello").await;
    let seq = write_recorded(
        live.project.path(),
        vec![node_set("login", "title", "text", json!("From cli"))],
        "cli title",
    )
    .await;
    let changed = next_of_type(&mut socket, "changed").await;
    assert_eq!(changed["source"], "disk");
    assert_eq!(changed["seq"], json!(seq));
    assert_eq!(seqs_of(&changed), vec![seq]);
    live.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn writes_in_one_window_list_their_seqs_in_order() {
    let live = Live::start().await;
    let mut socket = live.socket().await;
    next_of_type(&mut socket, "hello").await;
    let first = write_recorded(
        live.project.path(),
        vec![node_set("login", "title", "text", json!("One"))],
        "one",
    )
    .await;
    let second = write_recorded(
        live.project.path(),
        vec![node_set("login", "title", "text", json!("Two"))],
        "two",
    )
    .await;
    let mut seen = Vec::new();
    for message in changed_within(&mut socket, Duration::from_millis(1800)).await {
        seen.extend(seqs_of(&message));
    }
    assert_eq!(seen, vec![first, second]);
    live.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_hand_edit_has_no_seq() {
    let live = Live::start().await;
    let mut socket = live.socket().await;
    next_of_type(&mut socket, "hello").await;
    let path = live.design().join("screens/login.json");
    let text = fs::read_to_string(&path).unwrap();
    fs::write(&path, text.replace("Welcome back", "By hand")).unwrap();
    let changed = next_of_type(&mut socket, "changed").await;
    assert_eq!(changed["source"], "disk");
    assert!(changed.get("seq").is_none(), "{changed}");
    assert!(changed.get("seqs").is_none(), "{changed}");
    live.finish().await;
}

fn kinds_of(message: &Value) -> Vec<String> {
    message["kinds"]
        .as_array()
        .map(|list| {
            list.iter()
                .map(|kind| kind.as_str().unwrap().to_string())
                .collect()
        })
        .unwrap_or_default()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn change_messages_tell_a_write_an_undo_and_a_redo_apart() {
    let live = Live::start().await;
    let mut socket = live.socket().await;
    next_of_type(&mut socket, "hello").await;
    let ops =
        json!([{"op": "node.set", "screen": "login", "id": "title", "set": {"text": "Kinds"}}]);
    let body = json!({"label": "rename title", "ops": ops});
    let (_, written) = http(live.addr, "POST", "/api/ops", TOKEN, Some(&body)).await;
    let write = next_of_type(&mut socket, "changed").await;
    assert_eq!(write["kind"], "write");
    assert_eq!(kinds_of(&write), vec!["write"]);
    let (status, undone) = http(
        live.addr,
        "POST",
        "/api/undo",
        TOKEN,
        Some(&written["data"]["undo"]),
    )
    .await;
    assert_eq!(status, 200, "{undone}");
    assert_eq!(undone["data"]["via"], "history");
    let undo = next_of_type(&mut socket, "changed").await;
    assert_eq!(undo["kind"], "undo");
    assert_eq!(kinds_of(&undo), vec!["undo"]);
    assert_eq!(undo["seq"], write["seq"]);
    let (status, redone) = http(
        live.addr,
        "POST",
        "/api/redo",
        TOKEN,
        Some(&undone["data"]["redo"]),
    )
    .await;
    assert_eq!(status, 200, "{redone}");
    let redo = next_of_type(&mut socket, "changed").await;
    assert_eq!(redo["kind"], "redo");
    assert_eq!(kinds_of(&redo), vec!["redo"]);
    live.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_undo_done_as_a_new_write_is_still_an_undo_and_a_cli_write_is_a_write() {
    let live = Live::start().await;
    let mut socket = live.socket().await;
    next_of_type(&mut socket, "hello").await;
    let ops =
        json!([{"op": "node.set", "screen": "login", "id": "title", "set": {"text": "Kinds"}}]);
    let body = json!({"label": "rename title", "ops": ops});
    let (_, written) = http(live.addr, "POST", "/api/ops", TOKEN, Some(&body)).await;
    next_of_type(&mut socket, "changed").await;
    let seq = write_recorded(
        live.project.path(),
        vec![node_set("home", "greeting", "text", json!("Agent"))],
        "agent greeting",
    )
    .await;
    let cli = next_of_type(&mut socket, "changed").await;
    assert_eq!(cli["kind"], "write");
    assert_eq!(cli["seq"], json!(seq));
    let (status, undone) = http(
        live.addr,
        "POST",
        "/api/undo",
        TOKEN,
        Some(&written["data"]["undo"]),
    )
    .await;
    assert_eq!(status, 200, "{undone}");
    assert_eq!(undone["data"]["via"], "inverse");
    let undo = next_of_type(&mut socket, "changed").await;
    assert_eq!(undo["kind"], "undo");
    assert_eq!(undo["seq"], flat(&undone["data"])["historySeq"]);
    live.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_read_behind_a_long_write_lock_answers_from_the_cache_and_says_so_truthfully() {
    let live = Live::start().await;
    let mut socket = live.socket().await;
    next_of_type(&mut socket, "hello").await;
    let (_, before) = http(live.addr, "GET", "/api/project", TOKEN, None).await;
    let held = protodactyl_ops::lock::acquire(&live.design()).unwrap();
    let path = live.design().join("screens/login.json");
    let text = fs::read_to_string(&path).unwrap();
    fs::write(&path, text.replace("Welcome back", "By hand")).unwrap();
    let (status, during) = http(live.addr, "GET", "/api/project", TOKEN, None).await;
    assert_eq!(status, 200);
    assert_eq!(login_title(&during), login_title(&before));
    assert_eq!(during["projectRev"], before["projectRev"]);
    drop(held);
    let _ = changed_within(&mut socket, Duration::from_millis(1500)).await;
    let (_, after) = http(live.addr, "GET", "/api/project", TOKEN, None).await;
    assert_eq!(login_title(&after), "By hand");
    live.finish().await;
}
