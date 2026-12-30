mod common;

use std::path::Path;

use common::{copy_fixture, json_out, protodactyl};
use serde_json::{Value, json};

fn run(dir: &Path, args: &[&str]) -> (i32, Value) {
    let output = protodactyl(dir).args(args).arg("--json").output().unwrap();
    (output.status.code().unwrap(), json_out(&output))
}

fn text(dir: &Path, args: &[&str]) -> String {
    let output = protodactyl(dir).args(args).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{args:?}");
    String::from_utf8(output.stdout).unwrap()
}

fn file(dir: &Path, path: &str) -> Value {
    serde_json::from_slice(&std::fs::read(dir.join("design").join(path)).unwrap()).unwrap()
}

#[test]
fn flow_link_takes_type_time_easing_and_direction() {
    let dir = copy_fixture("basic");
    let link = |transition: &str| {
        run(
            dir.path(),
            &[
                "flow",
                "link",
                "home/greeting",
                "--on",
                "tap",
                "--action",
                "navigate",
                "--to",
                "login",
                "--transition",
                transition,
            ],
        )
    };
    let (code, value) = link("push:300:spring:up");
    assert_eq!(code, 0, "{value}");
    let links = file(dir.path(), "flows.json")["links"].clone();
    let added = links
        .as_array()
        .unwrap()
        .iter()
        .find(|link| link["from"] == "home/greeting")
        .unwrap()
        .clone();
    assert_eq!(
        added["transition"],
        json!({"type": "push", "duration": 300, "easing": "spring", "direction": "up"})
    );
    let listed = text(dir.path(), &["flow", "list"]);
    assert!(
        listed.contains("spring") && listed.contains("up"),
        "{listed}"
    );
    for (wrong, near) in [("pusch", "push"), ("push:300:sprng", "spring")] {
        let (code, value) = link(wrong);
        assert_eq!(code, 1, "{value}");
        assert_eq!(value["error"]["code"], "USAGE", "{value}");
        let hint = value["error"]["hint"].as_str().unwrap();
        assert!(hint.contains(near), "{hint}");
    }
}

#[test]
fn node_set_and_undo_change_motion() {
    let dir = copy_fixture("basic");
    let before = file(dir.path(), "screens/home.json");
    let (code, value) = run(
        dir.path(),
        &[
            "node",
            "set",
            "home/greeting",
            "motion={\"enter\":{\"type\":\"fade\"}}",
        ],
    );
    assert_eq!(code, 0, "{value}");
    let (code, value) = run(
        dir.path(),
        &[
            "node",
            "set",
            "home/greeting",
            "motion.enter.duration=400",
            "motion.press=scale",
        ],
    );
    assert_eq!(code, 0, "{value}");
    let sketch = text(dir.path(), &["inspect", "home", "--format", "sketch"]);
    assert!(sketch.contains("enter=fade:400 press=scale"), "{sketch}");
    let brief = text(dir.path(), &["context", "home", "--target", "web"]);
    assert!(brief.contains("enter fade 400 ms"), "{brief}");
    let (code, value) = run(
        dir.path(),
        &["node", "set", "home/greeting", "motion.loop.duration=400"],
    );
    assert_ne!(code, 0);
    let hint = value["error"]["hint"].as_str().unwrap();
    assert!(hint.contains("motion.loop={"), "{hint}");
    text(dir.path(), &["undo"]);
    text(dir.path(), &["undo"]);
    assert_eq!(file(dir.path(), "screens/home.json"), before);
}

#[test]
fn a_printed_sketch_draws_the_same_motion_again() {
    let dir = copy_fixture("basic");
    let drawn = "screen list\n  col#rows enter=slide-up:300:stagger=60\n    text#one \"One\" -> login modal:350:spring\n    text#two \"Two\" -> state:busy smart:400\n  icon#spin loader loop=spin:800 press=ripple\nedit list@busy\n  ~ spin loop=none enter=fade\n";
    let draw = |text: &str| {
        protodactyl(dir.path())
            .args(["sketch", "-", "--no-render"])
            .write_stdin(text.to_string())
            .assert()
            .code(0);
    };
    draw(drawn);
    let flows = file(dir.path(), "flows.json");
    let screen = file(dir.path(), "screens/list.json");
    let printed = text(dir.path(), &["inspect", "list", "--format", "sketch"]);
    for part in [
        "enter=slide-up:300:stagger=60",
        "-> login modal:350:spring",
        "-> state:busy smart:400",
        "loop=spin:800 press=ripple",
    ] {
        assert!(printed.contains(part), "{part}: {printed}");
    }
    draw(&format!(
        "drop list\n{}",
        printed.replace("\nstate list@", "\nedit list@")
    ));
    assert_eq!(
        file(dir.path(), "screens/list.json")["root"],
        screen["root"]
    );
    let of = |flows: &Value| {
        let mut links: Vec<String> = flows["links"]
            .as_array()
            .unwrap()
            .iter()
            .map(Value::to_string)
            .collect();
        links.sort();
        links
    };
    assert_eq!(of(&file(dir.path(), "flows.json")), of(&flows));
}
