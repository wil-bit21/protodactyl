mod common;

use common::protodactyl;
use serde_json::Value;

fn list() -> Vec<Value> {
    let dir = tempfile::tempdir().unwrap();
    let output = protodactyl(dir.path())
        .args(["commands", "--json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["ok"], true);
    value["data"].as_array().unwrap().clone()
}

fn find<'a>(commands: &'a [Value], name: &str) -> &'a Value {
    commands
        .iter()
        .find(|command| command["name"] == name)
        .unwrap_or_else(|| panic!("no command {name}"))
}

#[test]
fn commands_json_lists_every_subcommand() {
    let commands = list();
    for name in [
        "node set",
        "token export",
        "compare",
        "serve",
        "render",
        "undo",
        "screen put",
        "device add",
    ] {
        find(&commands, name);
    }
    assert!(commands.len() > 60, "{}", commands.len());
    assert!(commands.iter().all(|command| command["name"] != "commands"));
    assert!(commands.iter().all(|command| command["name"] != "node"));
    assert!(
        commands
            .iter()
            .all(|command| !command["name"].as_str().unwrap().contains("help"))
    );
    let names: Vec<&str> = commands
        .iter()
        .map(|command| command["name"].as_str().unwrap())
        .collect();
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(names, sorted);
}

#[test]
fn writes_is_true_for_writing_commands_only() {
    let commands = list();
    for name in [
        "node set",
        "screen put",
        "token set",
        "undo",
        "redo",
        "migrate",
    ] {
        assert_eq!(find(&commands, name)["writes"], true, "{name}");
    }
    for name in [
        "render",
        "token export",
        "validate",
        "history",
        "compare",
        "serve",
    ] {
        assert_eq!(find(&commands, name)["writes"], false, "{name}");
    }
}

#[test]
fn every_entry_describes_its_arguments() {
    let commands = list();
    for command in &commands {
        let name = command["name"].as_str().unwrap();
        assert!(
            command["about"].as_str().is_some_and(|s| !s.is_empty()),
            "{name}"
        );
        assert!(
            command["usage"]
                .as_str()
                .is_some_and(|s| s.contains("protodactyl")),
            "{name}"
        );
        for arg in command["args"].as_array().unwrap() {
            let kind = arg["kind"].as_str().unwrap();
            assert!(kind == "positional" || kind == "flag", "{name}: {arg}");
            assert!(arg["name"].as_str().is_some_and(|s| !s.is_empty()));
            assert!(arg["required"].is_boolean());
            assert!(arg["help"].is_string());
            assert!(!matches!(
                arg["name"].as_str().unwrap(),
                "json" | "project" | "help" | "version"
            ));
        }
    }
    let node_set = find(&commands, "node set");
    let args = node_set["args"].as_array().unwrap();
    let node = args.iter().find(|a| a["name"] == "node").unwrap();
    assert_eq!(node["kind"], "positional");
    assert_eq!(node["required"], true);
    let expect = args.iter().find(|a| a["name"] == "expect-rev").unwrap();
    assert_eq!(expect["kind"], "flag");
    assert_eq!(expect["required"], false);
    let render = find(&commands, "render");
    let format = render["args"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["name"] == "format")
        .unwrap();
    assert_eq!(format["values"], serde_json::json!(["png", "svg"]));
}

#[test]
fn commands_is_hidden_from_help() {
    let dir = tempfile::tempdir().unwrap();
    let output = protodactyl(dir.path()).arg("--help").output().unwrap();
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(
        !text
            .lines()
            .any(|line| line.trim_start().starts_with("commands")),
        "{text}"
    );
}
