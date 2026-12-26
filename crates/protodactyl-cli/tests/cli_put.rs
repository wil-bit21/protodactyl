mod common;

use common::{copy_fixture, json_out, protodactyl};
use serde_json::json;

#[test]
fn screen_put_from_stdin_replaces() {
    let d = copy_fixture("basic");
    let screen = json!({"schema": "protodactyl/1", "id": "login",
        "root": {"id": "root", "type": "frame", "children": [{"id": "title", "type": "text", "text": "Hi"}, {"id": "submit", "type": "frame"}]}});
    let o = protodactyl(d.path())
        .args(["screen", "put", "-", "--json"])
        .write_stdin(screen.to_string())
        .output()
        .unwrap();
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stdout)
    );
    let shown = json_out(
        &protodactyl(d.path())
            .args(["screen", "show", "login", "--json"])
            .output()
            .unwrap(),
    );
    assert_eq!(shown["data"]["screen"]["root"]["children"][0]["text"], "Hi");
    assert!(shown["data"]["screen"].get("states").is_none());
}

#[test]
fn screen_put_creates_a_new_screen() {
    let d = copy_fixture("basic");
    let screen =
        json!({"schema": "protodactyl/1", "id": "promo", "root": {"id": "root", "type": "frame"}});
    let o = protodactyl(d.path())
        .args(["screen", "put", "-", "--json"])
        .write_stdin(screen.to_string())
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0));
    assert!(d.path().join("design/screens/promo.json").exists());
}

#[test]
fn component_put_replaces_in_place() {
    let d = copy_fixture("basic");
    let shown = json_out(
        &protodactyl(d.path())
            .args(["component", "show", "button", "--json"])
            .output()
            .unwrap(),
    );
    let mut component = shown["data"]["component"].clone();
    component["base"]["radius"] = json!(999);
    let o = protodactyl(d.path())
        .args(["component", "put", "-", "--json"])
        .write_stdin(component.to_string())
        .output()
        .unwrap();
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stdout)
    );
    let after = std::fs::read_to_string(d.path().join("design/components/button.json")).unwrap();
    assert!(after.contains("999"));
}

#[test]
fn schema_ops_prints_array_schema() {
    let d = copy_fixture("basic");
    let o = protodactyl(d.path())
        .args(["schema", "ops", "--full", "--json"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0));
    let v = json_out(&o);
    assert!(v["data"]["items"]["oneOf"].as_array().unwrap().len() > 25);
}

#[test]
fn schema_op_prints_one_branch_with_example() {
    let d = copy_fixture("basic");
    let o = protodactyl(d.path())
        .args(["schema", "op", "screen.put", "--json"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0));
    let v = json_out(&o);
    assert_eq!(v["data"]["properties"]["op"]["const"], "screen.put");
    assert_eq!(v["data"]["examples"][0]["op"], "screen.put");
}

#[test]
fn schema_op_unknown_name_suggests_the_closest() {
    let d = copy_fixture("basic");
    let o = protodactyl(d.path())
        .args(["schema", "op", "node.sett", "--json"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1));
    assert!(
        json_out(&o)["error"]["hint"]
            .as_str()
            .unwrap()
            .contains("node.set")
    );
}

#[test]
fn schema_node_prints_node_schema() {
    let d = copy_fixture("basic");
    let o = protodactyl(d.path())
        .args(["schema", "node", "--json"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0));
    assert!(json_out(&o)["data"]["properties"]["children"].is_object());
}

#[test]
fn bad_op_error_names_the_op_and_points_at_schema() {
    let d = copy_fixture("basic");
    let o = protodactyl(d.path())
        .args(["apply", "-", "--json"])
        .write_stdin(r#"[{"op":"node.set","screen":"login","id":"title"}]"#)
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2));
    let v = json_out(&o);
    let message = v["error"]["message"].as_str().unwrap();
    assert!(
        message.contains("node.set") && message.contains("set"),
        "{message}"
    );
    assert!(
        v["error"]["hint"]
            .as_str()
            .unwrap()
            .contains("protodactyl schema op node.set")
    );
}

fn put_output(args: &[&str], stdin: &str) -> (std::process::Output, serde_json::Value) {
    let d = copy_fixture("basic");
    let o = protodactyl(d.path())
        .args(args)
        .write_stdin(stdin.to_string())
        .output()
        .unwrap();
    let v = json_out(&o);
    (o, v)
}

#[test]
fn put_parse_errors_carry_a_schema_hint_and_one_location() {
    let screen_cases = [
        r#"{"schema":"protodactyl/1","id":"x","root":{"id":"root","type":"frame","chldren":[]}}"#,
        r#"{"schema":"protodactyl/1","id":"x"}"#,
        r#"{"schema":"protodactyl/1","id":"x","root":{"id":"root","type":"blob"}}"#,
    ];
    for case in screen_cases {
        let (o, v) = put_output(&["screen", "put", "-", "--json"], case);
        assert_eq!(o.status.code(), Some(2), "{case}");
        let hint = v["error"]["hint"].as_str().unwrap_or_default();
        assert!(
            hint.contains("protodactyl schema node") && hint.contains("schema screen"),
            "{case}: {hint}"
        );
        let message = v["error"]["message"].as_str().unwrap();
        assert!(message.matches("at line").count() <= 1, "{message}");
    }
    let component_cases = [
        r#"{"schema":"protodactyl/1","id":"x","base":{"id":"x","type":"frame","chldren":[]}}"#,
        r#"{"schema":"protodactyl/1","id":"x"}"#,
        r#"{"schema":"protodactyl/1","id":"x","base":{"id":"x","type":"blob"}}"#,
    ];
    for case in component_cases {
        let (o, v) = put_output(&["component", "put", "-", "--json"], case);
        assert_eq!(o.status.code(), Some(2), "{case}");
        let hint = v["error"]["hint"].as_str().unwrap_or_default();
        assert!(
            hint.contains("protodactyl schema node") && hint.contains("schema component"),
            "{case}: {hint}"
        );
        let message = v["error"]["message"].as_str().unwrap();
        assert!(message.matches("at line").count() <= 1, "{message}");
    }
}

#[test]
fn put_dry_run_writes_nothing() {
    let d = copy_fixture("basic");
    let before = std::fs::read(d.path().join("design/screens/login.json")).unwrap();
    let screen = json!({"schema": "protodactyl/1", "id": "login",
        "root": {"id": "root", "type": "frame", "children": [{"id": "submit", "type": "frame"}]}});
    let o = protodactyl(d.path())
        .args(["screen", "put", "-", "--dry-run", "--json"])
        .write_stdin(screen.to_string())
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0));
    assert!(
        json_out(&o)["data"]["diff"]
            .as_str()
            .unwrap()
            .contains("login")
    );
    assert_eq!(
        std::fs::read(d.path().join("design/screens/login.json")).unwrap(),
        before
    );
}

#[test]
fn put_with_stale_expect_rev_is_a_rev_conflict() {
    let d = copy_fixture("basic");
    let screen = json!({"schema": "protodactyl/1", "id": "login",
        "root": {"id": "root", "type": "frame", "children": [{"id": "submit", "type": "frame"}]}});
    let before = std::fs::read(d.path().join("design/screens/login.json")).unwrap();
    let o = protodactyl(d.path())
        .args([
            "screen",
            "put",
            "-",
            "--expect-rev",
            "000000000000",
            "--json",
        ])
        .write_stdin(screen.to_string())
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(5));
    assert_eq!(json_out(&o)["error"]["code"], "REV_CONFLICT");
    assert_eq!(
        std::fs::read(d.path().join("design/screens/login.json")).unwrap(),
        before
    );
}

#[test]
fn put_that_breaks_a_reference_is_rejected_and_writes_nothing() {
    let d = copy_fixture("basic");
    let before = std::fs::read(d.path().join("design/screens/login.json")).unwrap();
    let screen = json!({"schema": "protodactyl/1", "id": "login",
        "root": {"id": "root", "type": "frame"}});
    let o = protodactyl(d.path())
        .args(["screen", "put", "-", "--json"])
        .write_stdin(screen.to_string())
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2));
    assert_eq!(json_out(&o)["error"]["code"], "VALIDATION_FAILED");
    assert_eq!(
        std::fs::read(d.path().join("design/screens/login.json")).unwrap(),
        before
    );
}

#[test]
fn schema_op_without_or_with_a_far_off_name_lists_valid_names() {
    let d = copy_fixture("basic");
    for args in [
        vec!["schema", "op", "--json"],
        vec!["schema", "op", "zzzzzzzzzzzz", "--json"],
    ] {
        let o = protodactyl(d.path()).args(&args).output().unwrap();
        assert_eq!(o.status.code(), Some(1));
        let hint = json_out(&o)["error"]["hint"].as_str().unwrap().to_string();
        assert!(
            hint.contains("screen.put") && hint.contains("node.set"),
            "{hint}"
        );
    }
}

#[test]
fn schema_unknown_kind_lists_every_kind() {
    let d = copy_fixture("basic");
    let o = protodactyl(d.path())
        .args(["schema", "nonsense", "--json"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1));
    let hint = json_out(&o)["error"]["hint"].as_str().unwrap().to_string();
    for word in ["manifest", "capture", "node", "ops", "op <name>"] {
        assert!(hint.contains(word), "{hint}");
    }
}

#[test]
fn schema_name_with_a_kind_other_than_op_is_a_usage_error() {
    let d = copy_fixture("basic");
    let o = protodactyl(d.path())
        .args(["schema", "screen", "extra", "--json"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1));
    assert!(
        json_out(&o)["error"]["message"]
            .as_str()
            .unwrap()
            .contains("extra")
    );
}

#[test]
fn schema_op_tokens_put_points_at_the_tokens_schema() {
    let d = copy_fixture("basic");
    let o = protodactyl(d.path())
        .args(["schema", "op", "tokens.put", "--json"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0));
    assert!(
        json_out(&o)["data"]["description"]
            .as_str()
            .unwrap()
            .contains("protodactyl schema tokens")
    );
}
