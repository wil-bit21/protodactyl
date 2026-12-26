mod common;

use common::{copy_fixture, json_out, protodactyl};
use serde_json::{Value, json};

fn run(d: &tempfile::TempDir, args: &[&str]) -> (i32, Value) {
    let o = protodactyl(d.path())
        .args(args)
        .arg("--json")
        .output()
        .unwrap();
    (o.status.code().unwrap(), json_out(&o))
}

fn file(d: &tempfile::TempDir, rel: &str) -> Value {
    serde_json::from_slice(&std::fs::read(d.path().join("design").join(rel)).unwrap()).unwrap()
}

#[test]
fn state_override_creates_a_missing_state() {
    let d = copy_fixture("basic");
    let (code, v) = run(
        &d,
        &[
            "state",
            "override",
            "home",
            "quiet",
            "greeting",
            "text=Hush",
        ],
    );
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["stateCreated"], true, "{v}");
    assert_eq!(
        file(&d, "screens/home.json")["states"]["quiet"]["overrides"],
        json!([{"target": "greeting", "set": {"text": "Hush"}}])
    );
    let (code, v) = run(
        &d,
        &[
            "state",
            "override",
            "home",
            "quiet",
            "greeting",
            "opacity=0.5",
        ],
    );
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["stateCreated"], false, "{v}");
    assert_eq!(
        file(&d, "screens/home.json")["states"]["quiet"]["overrides"],
        json!([{"target": "greeting", "set": {"text": "Hush", "opacity": 0.5}}])
    );
}

#[test]
fn state_override_command_and_op_write_the_same_file_for_the_same_edits() {
    let edits = [
        ("greeting", "size.w=100", json!({"size.w": 100})),
        ("greeting", "text=Hush", json!({"text": "Hush"})),
        ("root", "opacity=0.5", json!({"opacity": 0.5})),
        ("greeting", "size={\"w\":50}", json!({"size": {"w": 50}})),
    ];
    let by_command = copy_fixture("basic");
    let by_op = copy_fixture("basic");
    for (node, pair, set) in edits {
        let (code, v) = run(
            &by_command,
            &["state", "override", "home", "quiet", node, pair],
        );
        assert_eq!(code, 0, "{v}");
        let op = json!([{"op": "state.override", "screen": "home", "state": "quiet",
                         "override": {"target": node, "set": set}}]);
        let ops = by_op.path().join("ops.json");
        std::fs::write(&ops, op.to_string()).unwrap();
        let (code, v) = run(&by_op, &["apply", ops.to_str().unwrap()]);
        assert_eq!(code, 0, "{v}");
    }
    let written = std::fs::read(by_command.path().join("design/screens/home.json")).unwrap();
    assert_eq!(
        written,
        std::fs::read(by_op.path().join("design/screens/home.json")).unwrap()
    );
    assert_eq!(
        file(&by_command, "screens/home.json")["states"]["quiet"]["overrides"],
        json!([
            {"target": "greeting", "set": {"size": {"w": 50}, "text": "Hush"}},
            {"target": "root", "set": {"opacity": 0.5}}
        ])
    );
    let (code, v) = run(
        &by_command,
        &["inspect", "home@quiet", "--node", "greeting"],
    );
    assert_eq!(code, 0, "{v}");
    assert!(v.to_string().contains("\"w\":50"), "{v}");
}

#[test]
fn state_override_dry_run_of_a_missing_state_writes_nothing() {
    let d = copy_fixture("basic");
    let before = file(&d, "screens/home.json");
    let (code, v) = run(
        &d,
        &[
            "state",
            "override",
            "home",
            "quiet",
            "greeting",
            "text=Hush",
            "--dry-run",
        ],
    );
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["stateCreated"], true, "{v}");
    assert_eq!(file(&d, "screens/home.json"), before);
}

#[test]
fn state_override_still_refuses_a_missing_screen_and_a_bad_state_name() {
    let d = copy_fixture("basic");
    let (code, v) = run(
        &d,
        &["state", "override", "nope", "x", "greeting", "text=a"],
    );
    assert_ne!(code, 0);
    assert_eq!(v["error"]["code"], "SCREEN_NOT_FOUND", "{v}");
    let (code, _) = run(
        &d,
        &[
            "state",
            "override",
            "home",
            "Not Valid",
            "greeting",
            "text=a",
        ],
    );
    assert_ne!(code, 0);
}

#[test]
fn state_override_after_a_structural_entry_on_the_same_node_takes_effect() {
    let d = copy_fixture("basic");
    let (code, v) = run(
        &d,
        &[
            "state",
            "add-node",
            "home",
            "quiet",
            "--parent",
            "root",
            r#"{"id":"banner","type":"text","text":"New"}"#,
        ],
    );
    assert_eq!(code, 0, "{v}");
    let (code, v) = run(
        &d,
        &["state", "override", "home", "quiet", "root", "opacity=0.5"],
    );
    assert_eq!(code, 0, "{v}");
    let overrides = file(&d, "screens/home.json")["states"]["quiet"]["overrides"].clone();
    assert_eq!(overrides.as_array().unwrap().len(), 2, "{overrides}");
    assert_eq!(
        overrides[1],
        json!({"target": "root", "set": {"opacity": 0.5}})
    );
}

#[test]
fn an_id_in_a_state_override_is_refused_and_a_hand_written_one_is_reported() {
    let d = copy_fixture("basic");
    let path = d.path().join("design/screens/home.json");
    let before = std::fs::read(&path).unwrap();
    let (code, v) = run(
        &d,
        &["state", "override", "home", "quiet", "greeting", "id=hello"],
    );
    assert_ne!(code, 0, "{v}");
    assert!(
        v.to_string().contains("a state cannot change the id"),
        "{v}"
    );
    assert_eq!(std::fs::read(&path).unwrap(), before);
    let mut screen = file(&d, "screens/home.json");
    screen["states"]["quiet"] =
        json!({"overrides": [{"target": "greeting", "set": {"id": "hello"}}]});
    std::fs::write(&path, serde_json::to_vec_pretty(&screen).unwrap()).unwrap();
    let (code, v) = run(&d, &["validate"]);
    assert_ne!(code, 0, "{v}");
    assert!(v.to_string().contains("states.quiet.overrides[0]"), "{v}");
}

fn leading_height(d: &tempfile::TempDir, device: &str) -> Value {
    let (code, v) = run(
        d,
        &[
            "inspect",
            "m11-adaptive@busy",
            "--node",
            "app-bar-leading",
            "--device",
            device,
        ],
    );
    assert_eq!(code, 0, "{v}");
    v["data"]["root"]["size"]["h"].clone()
}

#[test]
fn a_field_with_a_value_per_platform_is_one_entry_in_a_state_and_holds_on_both() {
    let d = copy_fixture("adaptive");
    for pair in [
        "size.h=50",
        "opacity=0.9",
        "size={\"w\":44,\"h\":55}",
        "size.h=60",
    ] {
        let (code, v) = run(
            &d,
            &[
                "state",
                "override",
                "m11-adaptive",
                "busy",
                "app-bar-leading",
                pair,
            ],
        );
        assert_eq!(code, 0, "{v}");
    }
    assert_eq!(
        file(&d, "screens/m11-adaptive.json")["states"]["busy"]["overrides"],
        json!([{"target": "app-bar-leading",
                "set": {"size": {"w": 44, "h": 55}, "size.h": 60, "opacity": 0.9}}])
    );
    assert_eq!(leading_height(&d, "iphone-15"), json!(60));
    assert_eq!(leading_height(&d, "pixel-8"), json!(60));

    let before = file(&d, "screens/m11-adaptive.json");
    let (code, v) = run(
        &d,
        &[
            "state",
            "override",
            "m11-adaptive",
            "busy",
            "app-bar-leading",
            "platformSet.android.size.h=70",
        ],
    );
    assert_ne!(code, 0, "{v}");
    assert!(v.to_string().contains("per platform"), "{v}");
    assert_eq!(file(&d, "screens/m11-adaptive.json"), before);
}

fn link(d: &tempfile::TempDir, extra: &[&str]) -> (i32, Value) {
    let mut args = vec!["flow", "link", "home/greeting"];
    args.extend_from_slice(extra);
    run(d, &args)
}

fn greeting_link(d: &tempfile::TempDir) -> Value {
    file(d, "flows.json")["links"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["from"] == "home/greeting")
        .cloned()
        .unwrap_or(Value::Null)
}

#[test]
fn flow_link_delay_writes_what_the_editor_form_writes() {
    let d = copy_fixture("basic");
    let (code, v) = link(
        &d,
        &[
            "--on",
            "after-delay",
            "--action",
            "navigate",
            "--to",
            "login",
            "--delay",
            "1500",
        ],
    );
    assert_eq!(code, 0, "{v}");
    assert_eq!(
        greeting_link(&d),
        json!({"from": "home/greeting", "on": "after-delay", "action": "navigate", "to": "login", "delay": 1500})
    );
}

#[test]
fn flow_link_delay_is_refused_on_other_triggers_and_for_bad_numbers() {
    let d = copy_fixture("basic");
    let (code, v) = link(
        &d,
        &[
            "--on", "tap", "--action", "navigate", "--to", "login", "--delay", "1500",
        ],
    );
    assert_eq!(code, 1, "{v}");
    assert!(
        v["error"]["hint"].as_str().unwrap().contains("after-delay"),
        "{v}"
    );
    assert_eq!(greeting_link(&d), Value::Null);
    let o = protodactyl(d.path())
        .args([
            "flow",
            "link",
            "home/greeting",
            "--on",
            "after-delay",
            "--action",
            "back",
            "--delay",
            "soon",
        ])
        .output()
        .unwrap();
    assert_ne!(o.status.code(), Some(0));
}

#[test]
fn flow_link_help_explains_the_delay() {
    let d = tempfile::tempdir().unwrap();
    let o = protodactyl(d.path())
        .args(["flow", "link", "--help"])
        .output()
        .unwrap();
    let text = String::from_utf8(o.stdout).unwrap();
    assert!(text.contains("--delay <MS>"), "{text}");
    assert!(text.contains("after-delay"), "{text}");
}
