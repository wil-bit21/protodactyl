mod common;

use std::path::Path;

use common::{copy_fixture, json_out, protodactyl};
use serde_json::{Value, json};

fn run(dir: &Path, args: &[&str]) -> (i32, Value) {
    let output = protodactyl(dir).args(args).arg("--json").output().unwrap();
    (output.status.code().unwrap(), json_out(&output))
}

fn done(dir: &Path, args: &[&str]) -> Value {
    let (code, value) = run(dir, args);
    assert_eq!(code, 0, "{args:?}: {value}");
    value["data"].clone()
}

fn link(dir: &Path, transition: &str) {
    done(
        dir,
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
    );
}

#[test]
fn a_tap_is_drawn_until_the_transition_ends() {
    let dir = copy_fixture("basic");
    link(dir.path(), "push:400");
    let film = done(dir.path(), &["play", "home/greeting", "--frames", "5"]);
    let times = film["times"].as_array().unwrap();
    assert_eq!(times.len(), 5);
    assert_eq!(times[0], json!(0.0));
    let ms = film["ms"].as_f64().unwrap();
    assert!((490.0..=700.0).contains(&ms), "{ms}");
    assert!(film["width"].as_u64().unwrap() <= 1568);
    let path = dir.path().join(film["file"].as_str().unwrap());
    assert!(std::fs::read(path).unwrap().starts_with(b"\x89PNG"));
}

#[test]
fn a_screen_is_drawn_until_its_entrance_ends() {
    let dir = copy_fixture("basic");
    let still = done(dir.path(), &["play", "home"]);
    done(
        dir.path(),
        &[
            "node",
            "set",
            "home/greeting",
            "motion={\"enter\":{\"type\":\"fade\",\"duration\":700}}",
        ],
    );
    let film = done(dir.path(), &["play", "home"]);
    assert!(film["ms"].as_f64().unwrap() >= 700.0, "{film}");
    assert!(still["ms"].as_f64().unwrap() < 700.0, "{still}");
}

#[test]
fn play_does_not_change_the_project() {
    let dir = copy_fixture("basic");
    link(dir.path(), "expand:300");
    let flows = std::fs::read(dir.path().join("design/flows.json")).unwrap();
    let out = dir.path().join("film.png");
    done(
        dir.path(),
        &[
            "play",
            "home/greeting",
            "--ms",
            "200",
            "--out",
            out.to_str().unwrap(),
        ],
    );
    assert!(out.exists());
    assert_eq!(
        std::fs::read(dir.path().join("design/flows.json")).unwrap(),
        flows
    );
}

#[test]
fn a_node_without_a_link_and_a_bad_scale_are_refused() {
    let dir = copy_fixture("basic");
    let (code, value) = run(dir.path(), &["play", "login/title"]);
    assert_ne!(code, 0);
    let text = value.to_string();
    assert!(text.contains("no flow link"), "{text}");
    let (code, value) = run(dir.path(), &["play", "login", "--scale", "0"]);
    assert_ne!(code, 0);
    assert!(value.to_string().contains("--scale"), "{value}");
}
