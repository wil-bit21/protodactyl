mod common;

use common::{json_out, protodactyl};
use serde_json::{Value, json};

const HOME: &str = "screen home web-mobile\n  col pad=16\n    title#hello \"Hello\"\nscreen about web-mobile\n  title \"About\"\n";

fn sketch(dir: &std::path::Path, text: &str) {
    let output = protodactyl(dir)
        .args(["sketch", "-", "--no-render", "--kit", "ios"])
        .write_stdin(text.to_string())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn git(dir: &std::path::Path, args: &[&str]) {
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success());
}

fn committed() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    sketch(dir.path(), HOME);
    git(dir.path(), &["init", "-q"]);
    git(dir.path(), &["add", "-A"]);
    git(dir.path(), &["commit", "-qm", "design"]);
    dir
}

#[test]
fn diff_shows_only_what_changed_since_the_commit() {
    let dir = committed();
    let same = protodactyl(dir.path()).arg("diff").output().unwrap();
    assert!(String::from_utf8_lossy(&same.stdout).contains("no screen differs from HEAD"));
    sketch(
        dir.path(),
        "drop about\nedit home\n  ~ hello \"Hi\"\nscreen new web-mobile\n  title \"New\"\n",
    );
    let output = protodactyl(dir.path())
        .args(["diff", "--json"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let screens = json_out(&output)["data"]["screens"].clone();
    let kinds: Vec<(&str, &str)> = screens
        .as_array()
        .unwrap()
        .iter()
        .map(|s| (s["screen"].as_str().unwrap(), s["change"].as_str().unwrap()))
        .collect();
    assert_eq!(
        kinds,
        [("about", "removed"), ("home", "changed"), ("new", "added")]
    );
    let lines = screens[1]["lines"].to_string();
    assert!(lines.contains("Hello") && lines.contains("Hi"), "{lines}");
    let picture = screens[1]["picture"].as_str().unwrap();
    assert!(dir.path().join(picture).is_file());
}

#[test]
fn diff_refuses_a_version_that_is_not_there_or_looks_like_an_option() {
    let dir = committed();
    for rev in ["nosuch", "--output=x"] {
        let output = protodactyl(dir.path())
            .args(["diff", "--", rev])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
    }
    assert!(!dir.path().join("x").exists());
}

fn talk(dir: &std::path::Path, messages: &[Value]) -> Vec<Value> {
    let input: String = messages.iter().map(|m| format!("{m}\n")).collect();
    let output = protodactyl(dir)
        .arg("mcp")
        .write_stdin(input)
        .output()
        .unwrap();
    assert!(output.status.success());
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn call(id: u32, name: &str, args: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": name, "arguments": args}})
}

#[test]
fn mcp_draws_reads_and_shows_a_design() {
    let dir = tempfile::tempdir().unwrap();
    let replies = talk(
        dir.path(),
        &[
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18"}}),
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
            call(
                3,
                "sketch",
                json!({"sketch": HOME, "kit": "ios", "target": "web"}),
            ),
            call(4, "read", json!({"screen": "home"})),
            call(5, "picture", json!({"screen": "home"})),
            call(6, "read", json!({"screen": "--help"})),
            call(7, "nothing", json!({})),
        ],
    );
    assert_eq!(replies.len(), 7);
    assert_eq!(replies[0]["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(replies[1]["result"]["tools"].as_array().unwrap().len(), 8);
    assert_eq!(replies[2]["result"]["isError"], false);
    let read = replies[3]["result"]["content"][0]["text"].as_str().unwrap();
    assert!(read.contains("title#hello \"Hello\""), "{read}");
    assert_eq!(replies[4]["result"]["content"][0]["mimeType"], "image/png");
    assert_eq!(replies[5]["result"]["isError"], true);
    assert_eq!(replies[6]["error"]["code"], -32602);
}

#[test]
fn a_screen_reads_back_as_a_sketch_with_its_real_structure() {
    let dir = tempfile::tempdir().unwrap();
    sketch(
        dir.path(),
        "component line\n  row bg=$tint\n    body $name\nscreen home web-mobile\n  col\n    col\n      line#one \"One\" tint=#F2C9A8\n    col\n      list-row \"Only a title\"\n",
    );
    let read = protodactyl(dir.path())
        .args(["inspect", "home", "--format", "sketch"])
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&read.stdout);
    assert!(said.contains("col#col-2"), "{said}");
    assert!(said.contains("line#one name=One tint=#F2C9A8"), "{said}");
    assert!(said.contains("bg=$tint"), "{said}");
    assert!(!said.contains("Supporting text"), "{said}");
}
