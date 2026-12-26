mod common;

use std::path::Path;

use common::{copy_fixture, json_out, protodactyl};
use serde_json::{Value, json};

const NOW: &str = "2026-12-11T10:20:30.987+02:00";

fn run(dir: &Path, args: &[&str]) -> (i32, Value) {
    let output = protodactyl(dir).args(args).output().unwrap();
    (output.status.code().unwrap(), json_out(&output))
}

fn text(dir: &Path, args: &[&str]) -> (i32, String, String) {
    let output = protodactyl(dir).args(args).output().unwrap();
    (
        output.status.code().unwrap(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

fn ok(dir: &Path, args: &[&str]) -> Value {
    let (code, value) = run(dir, args);
    assert_eq!(code, 0, "{args:?}: {value}");
    value
}

fn manifest(dir: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(dir.join("design/protodactyl.json")).unwrap()).unwrap()
}

fn warnings(dir: &Path, code: &str) -> Vec<Value> {
    let value = ok(dir, &["validate", "--json"]);
    value["data"]["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["code"] == code)
        .cloned()
        .collect()
}

fn bare_screen(dir: &Path, id: &str, device: &str) {
    let ops = json!([{
        "op": "screen.add",
        "id": id,
        "device": device,
        "root": {
            "id": "root",
            "type": "frame",
            "layout": {"mode": "column", "gap": 8},
            "size": {"w": "fill", "h": "fill"},
            "fill": "#FFFFFF",
            "children": [
                {"id": "greeting", "type": "text", "text": "Hello", "size": {"w": "fill", "h": "hug"}}
            ]
        }
    }]);
    let output = protodactyl(dir)
        .args(["apply", "-", "--json"])
        .write_stdin(ops.to_string())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", json_out(&output));
}

fn boxes(dir: &Path, screen: &str) -> Value {
    ok(dir, &["inspect", screen, "--format", "json", "--json"])["data"]["root"]["children"].clone()
}

fn child_box(children: &Value, id: &str) -> Vec<f64> {
    children
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == id)
        .unwrap_or_else(|| panic!("no child {id} in {children}"))["box"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n.as_f64().unwrap())
        .collect()
}

#[test]
fn init_kit_picks_the_device_of_the_kit() {
    for (args, device) in [
        (vec!["init", "--kit", "ios", "--json"], "iphone-15"),
        (vec!["init", "--kit", "material3", "--json"], "pixel-8"),
        (vec!["init", "--json"], "pixel-8"),
        (
            vec!["init", "--kit", "ios", "--device", "pixel-8", "--json"],
            "pixel-8",
        ),
        (
            vec![
                "init",
                "--kit",
                "material3",
                "--device",
                "iphone-15",
                "--json",
            ],
            "iphone-15",
        ),
    ] {
        let d = tempfile::tempdir().unwrap();
        ok(d.path(), &args);
        assert_eq!(manifest(d.path())["defaultDevice"], device, "{args:?}");
    }
}

#[test]
fn a_screen_made_after_init_kit_ios_is_an_iphone_screen() {
    let d = tempfile::tempdir().unwrap();
    ok(d.path(), &["init", "--kit", "ios", "--json"]);
    ok(d.path(), &["screen", "add", "login", "--json"]);
    let shown = ok(
        d.path(),
        &["inspect", "login", "--format", "json", "--json"],
    );
    assert_eq!(shown["data"]["root"]["box"][2], 393.0, "{shown}");
}

#[test]
fn content_under_the_status_bar_is_a_warning_with_a_command() {
    let d = tempfile::tempdir().unwrap();
    ok(d.path(), &["init", "--kit", "ios", "--json"]);
    bare_screen(d.path(), "login", "iphone-15");
    let found = warnings(d.path(), "CONTENT_UNDER_STATUS_BAR");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0]["severity"], "warning");
    assert_eq!(found[0]["at"], "greeting");
    apply_hint(d.path(), &found[0], "node set login/root safeArea=top");
}

fn apply_hint(dir: &Path, warning: &Value, expected: &str) {
    let hint = warning["hint"].as_str().unwrap();
    assert!(hint.contains(&format!("protodactyl {expected}")), "{hint}");
    let mut args: Vec<&str> = expected.split(' ').collect();
    args.push("--json");
    ok(dir, &args);
    assert!(warnings(dir, "CONTENT_UNDER_STATUS_BAR").is_empty());
}

fn put_screen(dir: &Path, id: &str, root: Value) {
    let ops = json!([{"op": "screen.add", "id": id, "device": "iphone-15", "root": root}]);
    let output = protodactyl(dir)
        .args(["apply", "-", "--json"])
        .write_stdin(ops.to_string())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", json_out(&output));
}

fn words(id: &str) -> Value {
    json!({"id": id, "type": "text", "text": "Hello"})
}

#[test]
fn the_status_bar_hint_clears_a_row_root_and_a_renamed_root() {
    for (mode, root, edges, expected) in [
        ("row", "root", json!([]), "safeArea=top"),
        ("column", "page", json!([]), "safeArea=top"),
        ("row", "page", json!(["bottom"]), "safeArea=top,bottom"),
    ] {
        let d = tempfile::tempdir().unwrap();
        ok(d.path(), &["init", "--json"]);
        put_screen(
            d.path(),
            "s",
            json!({
                "id": root,
                "type": "frame",
                "layout": {"mode": mode},
                "size": {"w": "fill", "h": "fill"},
                "safeArea": edges,
                "children": [words("hello")]
            }),
        );
        let found = warnings(d.path(), "CONTENT_UNDER_STATUS_BAR");
        assert_eq!(found.len(), 1, "{mode} {root}: {found:?}");
        apply_hint(
            d.path(),
            &found[0],
            &format!("node set s/{root} {expected}"),
        );
    }
}

fn shell_words(command: &str) -> Vec<String> {
    let mut words = vec![String::new()];
    let mut quoted = false;
    for c in command.chars() {
        match c {
            '"' => quoted = !quoted,
            ' ' if !quoted => words.push(String::new()),
            _ => words.last_mut().unwrap().push(c),
        }
    }
    words
}

fn run_hint(dir: &Path, warning: &Value) {
    let hint = warning["hint"].as_str().unwrap();
    let start = hint
        .find("protodactyl ")
        .unwrap_or_else(|| panic!("no command in {warning}"));
    let group = hint[start..].split(" ; ").next().unwrap();
    for command in group.split(" then ") {
        let mut args = shell_words(command);
        assert_eq!(args.remove(0), "protodactyl", "{hint}");
        args.push("--json".to_string());
        ok(dir, &args.iter().map(String::as_str).collect::<Vec<_>>());
    }
    let left: Vec<Value> = warnings(dir, "CONTENT_UNDER_STATUS_BAR")
        .into_iter()
        .filter(|w| w["file"] == warning["file"])
        .collect();
    assert!(left.is_empty(), "{hint}: {left:?}");
}

fn column_root(children: Value) -> Value {
    json!({
        "id": "root",
        "type": "frame",
        "layout": {"mode": "column"},
        "size": {"w": "fill", "h": "fill"},
        "children": children
    })
}

#[test]
fn every_root_shape_gets_a_command_that_clears_the_warning() {
    let shaped = |layout: Value| {
        let mut root = json!({
            "id": "root",
            "type": "frame",
            "size": {"w": "fill", "h": "fill"},
            "children": [words("hello")]
        });
        if !layout.is_null() {
            root["layout"] = layout;
        }
        root
    };
    let mut scrolling = shaped(json!({"mode": "column"}));
    scrolling["scroll"] = json!({"axis": "y"});
    let instance = json!({"id": "root", "type": "instance", "component": "list-cell"});
    for (name, root) in [
        ("frame", column_root(json!([words("hello")]))),
        ("instance", instance),
        (
            "instance of a component with its own root id",
            json!({"id": "root", "type": "instance", "component": "cell"}),
        ),
        ("none", shaped(json!({"mode": "none"}))),
        ("row", shaped(json!({"mode": "row"}))),
        ("column", shaped(json!({"mode": "column"}))),
        ("scroll", scrolling),
        ("no-layout", shaped(Value::Null)),
    ] {
        let d = tempfile::tempdir().unwrap();
        ok(d.path(), &["init", "--kit", "ios", "--json"]);
        add_cell_component(d.path());
        put_screen(d.path(), "s", root);
        let found = warnings(d.path(), "CONTENT_UNDER_STATUS_BAR");
        assert_eq!(found.len(), 1, "{name}: {found:?}");
        run_hint(d.path(), &found[0]);
    }
}

#[test]
fn where_no_single_command_works_the_hint_says_what_to_move() {
    let d = tempfile::tempdir().unwrap();
    ok(d.path(), &["init", "--json"]);
    put_screen(
        d.path(),
        "s",
        json!({
            "id": "page",
            "type": "frame",
            "layout": {"mode": "none"},
            "size": {"w": "fill", "h": "fill"},
            "children": [words("hello"), words("again")]
        }),
    );
    let found = warnings(d.path(), "CONTENT_UNDER_STATUS_BAR");
    run_hint(d.path(), &found[0]);
    let d = tempfile::tempdir().unwrap();
    ok(d.path(), &["init", "--json"]);
    put_screen(
        d.path(),
        "s",
        json!({"id": "page", "type": "text", "text": "Hello"}),
    );
    let found = warnings(d.path(), "CONTENT_UNDER_STATUS_BAR");
    let hint = found[0]["hint"].as_str().unwrap();
    assert!(!hint.contains("protodactyl "), "{hint}");
    assert!(hint.contains("move \"page\""), "{hint}");
    assert!(hint.contains("down by 59 px"), "{hint}");
}

fn projects_under(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    if dir.join("design/protodactyl.json").is_file() {
        out.push(dir.join("design"));
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        if entry.path().is_dir() && name != "node_modules" && name != "build" && name != "target" {
            projects_under(&entry.path(), out);
        }
    }
}

#[test]
fn every_hint_on_the_examples_and_fixtures_clears_its_warning() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut projects = Vec::new();
    for folder in [
        "examples",
        "fixtures",
        "crates/protodactyl-compare/tests/fixtures",
    ] {
        projects_under(&root.join(folder), &mut projects);
    }
    assert!(projects.len() >= 31, "{projects:?}");
    let mut run_count = 0;
    for design in projects {
        let d = tempfile::tempdir().unwrap();
        common::copy_dir(&design, &d.path().join("design"));
        let (_, value) = run(d.path(), &["validate", "--json"]);
        let found: Vec<Value> = value["data"]["diagnostics"]
            .as_array()
            .unwrap_or_else(|| panic!("{design:?}: {value}"))
            .iter()
            .filter(|w| w["code"] == "CONTENT_UNDER_STATUS_BAR")
            .cloned()
            .collect();
        for warning in found {
            run_hint(d.path(), &warning);
            run_count += 1;
        }
    }
    assert!(run_count >= 23, "{run_count}");
}

fn add_state(dir: &Path, screen: &str, state: &str, overrides: Value) {
    let ops =
        json!([{"op": "state.add", "screen": screen, "state": state, "overrides": overrides}]);
    let output = protodactyl(dir)
        .args(["apply", "-", "--json"])
        .write_stdin(ops.to_string())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", json_out(&output));
}

fn safe_area_of(dir: &Path, screen: &str, id: &str) -> Value {
    boxes(dir, screen)
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == id)
        .unwrap_or_else(|| panic!("no child {id}"))["safeArea"]
        .clone()
}

fn banner_over_app_bar(dir: &Path, banner: Value) {
    ok(dir, &["init", "--kit", "ios", "--json"]);
    put_screen(dir, "s", column_root(json!([banner])));
    ok(
        dir,
        &[
            "snippet", "insert", "s", "app-bar", "--parent", "root", "--json",
        ],
    );
}

#[test]
fn a_banner_shown_by_a_state_does_not_take_the_inset_from_the_app_bar() {
    let d = tempfile::tempdir().unwrap();
    let mut banner = words("banner");
    banner["visible"] = json!(false);
    banner_over_app_bar(d.path(), banner);
    assert!(warnings(d.path(), "CONTENT_UNDER_STATUS_BAR").is_empty());
    add_state(
        d.path(),
        "s",
        "offline",
        json!([{"target": "banner", "set": {"visible": true}}]),
    );
    assert_eq!(
        safe_area_of(d.path(), "s@offline", "app-bar"),
        json!(["top"])
    );
    let found = warnings(d.path(), "CONTENT_UNDER_STATUS_BAR");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0]["message"].as_str().unwrap().contains("offline"),
        "{found:?}"
    );
    run_hint(d.path(), &found[0]);
}

#[test]
fn a_state_that_removes_or_hides_the_top_frame_is_checked() {
    for change in [
        json!([{"op": "remove", "target": "app-bar"}]),
        json!([{"target": "app-bar", "set": {"visible": false}}]),
    ] {
        let d = tempfile::tempdir().unwrap();
        ok(d.path(), &["init", "--kit", "ios", "--json"]);
        put_screen(d.path(), "s", column_root(json!([])));
        ok(
            d.path(),
            &[
                "snippet", "insert", "s", "app-bar", "--parent", "root", "--json",
            ],
        );
        ok(
            d.path(),
            &[
                "node",
                "add",
                "s",
                "--parent",
                "root",
                "--type",
                "text",
                "--id",
                "body",
                "--set",
                "text=Body",
                "--json",
            ],
        );
        assert!(warnings(d.path(), "CONTENT_UNDER_STATUS_BAR").is_empty());
        add_state(d.path(), "s", "bare", change.clone());
        let found = warnings(d.path(), "CONTENT_UNDER_STATUS_BAR");
        assert_eq!(found.len(), 1, "{change}: {found:?}");
        assert_eq!(found[0]["at"], "body");
        assert!(
            found[0]["message"].as_str().unwrap().contains("bare"),
            "{found:?}"
        );
        run_hint(d.path(), &found[0]);
    }
}

#[test]
fn a_thin_strip_above_a_header_does_not_take_its_inset() {
    for height in [0, 1, 8] {
        let d = tempfile::tempdir().unwrap();
        ok(d.path(), &["init", "--kit", "ios", "--json"]);
        let logo = json!({"id": "logo", "type": "rect", "size": {"w": 40, "h": 40}});
        put_column_screen(
            d.path(),
            "s",
            false,
            json!([
                {"id": "divider", "type": "rect", "size": {"w": "fill", "h": height}},
                column("header", true, json!([logo]))
            ]),
        );
        assert_eq!(
            safe_area_of(d.path(), "s", "header"),
            json!(["top"]),
            "{height}"
        );
    }
}

fn tall(id: &str, width: Value, height: Value) -> Value {
    json!({"id": id, "type": "rect", "fill": "#C9A27E", "size": {"w": width, "h": height}})
}

fn logo() -> Value {
    tall("logo", json!(40), json!(40))
}

#[test]
fn a_header_in_a_wrap_grid_or_row_keeps_its_inset() {
    for layout in [
        json!({"mode": "wrap"}),
        json!({"mode": "row"}),
        json!({"mode": "grid", "columns": 1}),
    ] {
        for width in [json!(100), json!("fill")] {
            let d = tempfile::tempdir().unwrap();
            ok(d.path(), &["init", "--kit", "ios", "--json"]);
            let mut header = column("header", true, json!([logo()]));
            header["size"] = json!({"w": "fill", "h": "hug"});
            let mut root = column_root(json!([tall("picture", width, json!(200)), header]));
            root["layout"] = layout.clone();
            put_screen(d.path(), "s", root);
            assert_eq!(
                safe_area_of(d.path(), "s", "header"),
                json!(["top"]),
                "{layout}"
            );
        }
    }
}

#[test]
fn only_a_proven_tall_sibling_takes_the_inset_from_a_header() {
    let mut hidden = tall("above", json!("fill"), json!(200));
    hidden["visible"] = json!(false);
    let tall_words = json!({"id": "above", "type": "text", "text": "a\nb\nc\nd\ne\nf"});
    let hug_card = column(
        "above",
        false,
        json!([tall("inner", json!("fill"), json!(200))]),
    );
    for (name, above, justify, expected) in [
        ("hidden", hidden, "start", json!(["top"])),
        ("text", tall_words, "start", json!(["top"])),
        ("hug", hug_card, "start", json!(["top"])),
        (
            "fill",
            tall("above", json!("fill"), json!("fill")),
            "start",
            json!(["top"]),
        ),
        (
            "short",
            tall("above", json!("fill"), json!(58)),
            "start",
            json!(["top"]),
        ),
        (
            "end",
            tall("above", json!("fill"), json!(200)),
            "end",
            json!(["top"]),
        ),
        (
            "exact",
            tall("above", json!("fill"), json!(59)),
            "start",
            Value::Null,
        ),
    ] {
        let d = tempfile::tempdir().unwrap();
        ok(d.path(), &["init", "--kit", "ios", "--json"]);
        let mut root = column_root(json!([above, column("header", true, json!([logo()]))]));
        root["layout"]["justify"] = json!(justify);
        put_screen(d.path(), "s", root);
        assert_eq!(safe_area_of(d.path(), "s", "header"), expected, "{name}");
    }
}

#[test]
fn a_logo_or_a_floating_label_under_the_status_bar_is_reported() {
    let floating = json!({
        "id": "label",
        "type": "text",
        "text": "New",
        "position": {"x": 10, "y": 4, "absolute": true}
    });
    for (node, id) in [(logo(), "logo"), (floating, "label")] {
        let d = tempfile::tempdir().unwrap();
        ok(d.path(), &["init", "--kit", "ios", "--json"]);
        put_screen(d.path(), "s", column_root(json!([node])));
        let found = warnings(d.path(), "CONTENT_UNDER_STATUS_BAR");
        assert_eq!(found.len(), 1, "{id}: {found:?}");
        assert_eq!(found[0]["at"], id);
        run_hint(d.path(), &found[0]);
    }
}

fn put_screen_on(dir: &Path, device: &str, root: Value) {
    let ops = json!([{"op": "screen.add", "id": "s", "device": device, "root": root}]);
    let output = protodactyl(dir)
        .args(["apply", "-", "--json"])
        .write_stdin(ops.to_string())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", json_out(&output));
}

fn only_on(platform: &str, id: &str, height: u32) -> Value {
    let mut node = tall(id, json!("fill"), json!(height));
    node["platform"] = json!(platform);
    node
}

fn message(warning: &Value) -> &str {
    warning["message"].as_str().unwrap()
}

#[test]
fn content_covered_on_the_other_platform_only_is_reported() {
    for (device, padded, bare_device) in [
        ("iphone-15", "ios", "pixel-8"),
        ("pixel-8", "android", "iphone-15"),
    ] {
        let d = tempfile::tempdir().unwrap();
        ok(d.path(), &["init", "--json"]);
        put_screen_on(
            d.path(),
            device,
            column_root(json!([only_on(padded, "pad", 59), words("hello")])),
        );
        let found = warnings(d.path(), "CONTENT_UNDER_STATUS_BAR");
        assert_eq!(found.len(), 1, "{device}: {found:?}");
        assert_eq!(found[0]["at"], "hello", "{device}");
        assert!(message(&found[0]).contains(bare_device), "{found:?}");
        run_hint(d.path(), &found[0]);
    }
}

#[test]
fn every_state_is_checked_on_both_platforms() {
    let d = tempfile::tempdir().unwrap();
    ok(d.path(), &["init", "--json"]);
    put_screen_on(
        d.path(),
        "iphone-15",
        column_root(json!([
            only_on("ios", "pad", 59),
            only_on("android", "strip", 24),
            words("hello")
        ])),
    );
    assert!(warnings(d.path(), "CONTENT_UNDER_STATUS_BAR").is_empty());
    add_state(
        d.path(),
        "s",
        "offline",
        json!([{"target": "strip", "set": {"visible": false}}]),
    );
    let found = warnings(d.path(), "CONTENT_UNDER_STATUS_BAR");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(message(&found[0]).contains("in state offline"), "{found:?}");
    assert!(message(&found[0]).contains("pixel-8"), "{found:?}");
    run_hint(d.path(), &found[0]);
}

#[test]
fn a_state_covered_on_both_platforms_is_named_once() {
    let d = tempfile::tempdir().unwrap();
    ok(d.path(), &["init", "--json"]);
    put_screen_on(
        d.path(),
        "iphone-15",
        column_root(json!([
            tall("pad", json!("fill"), json!(59)),
            only_on("android", "strip", 24),
            words("hello")
        ])),
    );
    add_state(
        d.path(),
        "s",
        "offline",
        json!([{"target": "pad", "set": {"visible": false}},
               {"target": "strip", "set": {"visible": false}}]),
    );
    let found = warnings(d.path(), "CONTENT_UNDER_STATUS_BAR");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(
        message(&found[0]).matches("offline").count(),
        1,
        "{found:?}"
    );
}

#[test]
fn a_screen_without_platform_fields_is_checked_on_its_own_device_only() {
    let d = tempfile::tempdir().unwrap();
    ok(d.path(), &["init", "--json"]);
    put_screen_on(
        d.path(),
        "pixel-8",
        column_root(json!([
            tall("pad", json!("fill"), json!(24)),
            words("hello")
        ])),
    );
    assert!(warnings(d.path(), "CONTENT_UNDER_STATUS_BAR").is_empty());
}

#[test]
fn the_move_hint_reaches_below_the_taller_bar_of_the_two_platforms() {
    let d = tempfile::tempdir().unwrap();
    ok(d.path(), &["init", "--json"]);
    let label = json!({
        "id": "label",
        "type": "text",
        "text": "New",
        "position": {"x": 10, "y": 4, "absolute": true}
    });
    put_screen_on(
        d.path(),
        "pixel-8",
        column_root(json!([
            tall("pad", json!("fill"), json!(59)),
            only_on("android", "strip", 8),
            label
        ])),
    );
    let found = warnings(d.path(), "CONTENT_UNDER_STATUS_BAR");
    assert_eq!(found.len(), 1, "{found:?}");
    let hint = found[0]["hint"].as_str().unwrap();
    assert!(hint.contains("position.y=59"), "{hint}");
    run_hint(d.path(), &found[0]);
}

#[test]
fn no_one_screen_command_when_the_platforms_need_different_ones() {
    let dark_on_android = json!({"android": {"fill": "#222222"}});
    let bold_on_android = json!({"android": {"opacity": 0.5}});
    for (component_set, instance_set) in [
        (dark_on_android, Value::Null),
        (Value::Null, bold_on_android),
    ] {
        let d = tempfile::tempdir().unwrap();
        ok(d.path(), &["init", "--kit", "ios", "--json"]);
        add_cell_component(d.path());
        let path = d.path().join("design/components/cell.json");
        let mut cell: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        if !component_set.is_null() {
            cell["base"]["platformSet"] = component_set;
        }
        std::fs::write(&path, serde_json::to_vec_pretty(&cell).unwrap()).unwrap();
        let mut root = json!({"id": "root", "type": "instance", "component": "cell"});
        if !instance_set.is_null() {
            root["platformSet"] = instance_set;
        }
        put_screen(d.path(), "s", root);
        let found = warnings(d.path(), "CONTENT_UNDER_STATUS_BAR");
        assert_eq!(found.len(), 1, "{found:?}");
        let hint = found[0]["hint"].as_str().unwrap();
        assert!(!hint.contains("node set"), "{hint}");
        assert!(hint.contains("component set cell"), "{hint}");
        run_hint(d.path(), &found[0]);
    }
}

#[test]
fn a_backdrop_or_clipped_content_under_the_status_bar_is_not_reported() {
    let d = tempfile::tempdir().unwrap();
    ok(d.path(), &["init", "--kit", "ios", "--json"]);
    put_screen(
        d.path(),
        "s",
        column_root(json!([tall("picture", json!("fill"), json!(200))])),
    );
    assert!(warnings(d.path(), "CONTENT_UNDER_STATUS_BAR").is_empty());
    let mut scroller = column(
        "body",
        false,
        json!([tall("picture", json!("fill"), json!(200)), words("far")]),
    );
    scroller["size"] = json!({"w": "fill", "h": 300});
    scroller["scroll"] = json!({"axis": "y", "y": 200});
    put_screen(
        d.path(),
        "t",
        column_root(json!([tall("top", json!("fill"), json!(100)), scroller])),
    );
    assert!(warnings(d.path(), "CONTENT_UNDER_STATUS_BAR").is_empty());
}

fn add_cell_component(dir: &Path) {
    let component = json!({
        "schema": "protodactyl/1",
        "id": "cell",
        "base": {
            "id": "cell-root",
            "type": "frame",
            "layout": {"mode": "column"},
            "size": {"w": "fill", "h": "hug"},
            "fill": "#EEEEEE",
            "children": [{"id": "cell-title", "type": "text", "text": "Cell"}]
        }
    });
    let output = protodactyl(dir)
        .args(["component", "add", "-", "--json"])
        .write_stdin(component.to_string())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", json_out(&output));
}

fn rendered(dir: &Path, screen: &str) -> Vec<u8> {
    let out = dir.join(format!("{screen}.png"));
    ok(
        dir,
        &[
            "render",
            screen,
            "--scale",
            "1",
            "--out",
            out.to_str().unwrap(),
            "--json",
        ],
    );
    std::fs::read(out).unwrap()
}

#[test]
fn the_first_hint_for_an_instance_root_changes_only_that_screen() {
    let d = tempfile::tempdir().unwrap();
    ok(d.path(), &["init", "--kit", "ios", "--json"]);
    add_cell_component(d.path());
    let instance = json!({"id": "root", "type": "instance", "component": "cell"});
    put_screen(d.path(), "s", instance);
    put_screen(
        d.path(),
        "other",
        column_root(json!([
            tall("picture", json!("fill"), json!(200)),
            {"id": "used", "type": "instance", "component": "cell"}
        ])),
    );
    let before = rendered(d.path(), "other");
    let found = warnings(d.path(), "CONTENT_UNDER_STATUS_BAR");
    assert_eq!(found.len(), 1, "{found:?}");
    let hint = found[0]["hint"].as_str().unwrap();
    let (_, second) = hint.split_once(" ; ").unwrap_or_else(|| panic!("{hint}"));
    assert!(
        second.contains("every use of component \"cell\" (2 uses)"),
        "{hint}"
    );
    assert!(
        second.contains("protodactyl component set cell --node cell-root safeArea=top"),
        "{hint}"
    );
    run_hint(d.path(), &found[0]);
    assert_eq!(rendered(d.path(), "other"), before, "{hint}");
}

#[test]
fn the_one_screen_hint_keeps_the_instance_props_and_variant() {
    let d = tempfile::tempdir().unwrap();
    ok(d.path(), &["init", "--kit", "ios", "--json"]);
    let component = json!({
        "schema": "protodactyl/1",
        "id": "tag",
        "props": {"label": {"type": "text", "default": "Tag"}},
        "variants": {"muted": [false, true]},
        "base": {
            "id": "tag",
            "type": "frame",
            "layout": {"mode": "column"},
            "size": {"w": "fill", "h": "hug"},
            "children": [{"id": "tag-label", "type": "text", "text": "{props.label}"}]
        }
    });
    let output = protodactyl(d.path())
        .args(["component", "add", "-", "--json"])
        .write_stdin(component.to_string())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", json_out(&output));
    put_screen(
        d.path(),
        "s",
        json!({
            "id": "root",
            "type": "instance",
            "component": "tag",
            "props": {"label": "Pay now"},
            "variant": {"muted": true}
        }),
    );
    let found = warnings(d.path(), "CONTENT_UNDER_STATUS_BAR");
    run_hint(d.path(), &found[0]);
    let shown = ok(d.path(), &["screen", "show", "s", "--json"]).to_string();
    assert!(shown.contains("\"label\":\"Pay now\""), "{shown}");
    assert!(shown.contains("\"muted\":true"), "{shown}");
}

fn picture(fit: &str, height: u32) -> Value {
    json!({
        "id": "picture",
        "type": "image",
        "src": "placeholder:picture",
        "fit": fit,
        "size": {"w": "fill", "h": height}
    })
}

#[test]
fn a_screen_wide_box_is_a_background_only_when_it_paints_past_the_bar() {
    for (name, node, warned) in [
        ("contain logo", picture("contain", 40), true),
        ("tall contain image", picture("contain", 200), true),
        ("short cover image", picture("cover", 40), true),
        (
            "progress bar",
            tall("picture", json!("fill"), json!(4)),
            true,
        ),
        ("rect", tall("picture", json!("fill"), json!(40)), true),
        ("hero photo", picture("cover", 300), false),
        ("stretched hero", picture("fill", 300), false),
        (
            "status tint",
            tall("picture", json!("fill"), json!(59)),
            false,
        ),
    ] {
        let d = tempfile::tempdir().unwrap();
        ok(d.path(), &["init", "--kit", "ios", "--json"]);
        put_screen(d.path(), "s", column_root(json!([node])));
        let found = warnings(d.path(), "CONTENT_UNDER_STATUS_BAR");
        assert_eq!(found.len(), usize::from(warned), "{name}: {found:?}");
        if warned {
            run_hint(d.path(), &found[0]);
        }
    }
}

fn row_colour(png: &[u8], y: u32) -> [u8; 4] {
    let image = protodactyl_render::decode_png(png).unwrap();
    let start = (y * image.width * 4) as usize;
    let row = &image.rgba[start..start + image.width as usize * 4];
    let mut counts = std::collections::HashMap::<[u8; 4], usize>::new();
    for chunk in row.chunks(4).filter(|p| p[3] == 255) {
        *counts.entry(chunk.try_into().unwrap()).or_default() += 1;
    }
    counts.into_iter().max_by_key(|(_, n)| *n).unwrap().0
}

#[test]
fn the_one_screen_hint_continues_the_component_background_under_the_bar() {
    for fill in ["#111111", "{color.primary}"] {
        let d = tempfile::tempdir().unwrap();
        ok(d.path(), &["init", "--kit", "ios", "--json"]);
        let component = json!({
            "schema": "protodactyl/1",
            "id": "night",
            "base": {
                "id": "night",
                "type": "frame",
                "layout": {"mode": "column"},
                "size": {"w": "fill", "h": "fill"},
                "fill": fill,
                "children": [{"id": "night-title", "type": "text", "text": "Night"}]
            }
        });
        let output = protodactyl(d.path())
            .args(["component", "add", "-", "--json"])
            .write_stdin(component.to_string())
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(0), "{}", json_out(&output));
        let instance = json!({"id": "root", "type": "instance", "component": "night"});
        put_screen(d.path(), "s", instance);
        put_screen(
            d.path(),
            "other",
            column_root(json!([
                tall("picture", json!("fill"), json!(200)),
                {"id": "used", "type": "instance", "component": "night"}
            ])),
        );
        let other = rendered(d.path(), "other");
        let painted = row_colour(&rendered(d.path(), "s"), 200);
        let found = warnings(d.path(), "CONTENT_UNDER_STATUS_BAR");
        run_hint(d.path(), &found[0]);
        let after = rendered(d.path(), "s");
        for y in 0..59 {
            assert_eq!(row_colour(&after, y), painted, "{fill} row {y}");
        }
        assert_eq!(rendered(d.path(), "other"), other, "{fill}");
    }
}

#[test]
fn a_negative_gap_in_a_wrapper_does_not_prove_room_above_a_header() {
    let d = tempfile::tempdir().unwrap();
    ok(d.path(), &["init", "--kit", "ios", "--json"]);
    let mut wrapper = column(
        "wrapper",
        false,
        json!([column("pad", true, json!([])), strip("thin")]),
    );
    wrapper["layout"]["gap"] = json!(-58);
    put_screen(
        d.path(),
        "s",
        column_root(json!([wrapper, column("header", true, json!([logo()]))])),
    );
    assert_eq!(safe_area_of(d.path(), "s", "header"), json!(["top"]));
}

#[test]
fn the_component_wide_hint_counts_places_through_other_components() {
    let d = tempfile::tempdir().unwrap();
    ok(d.path(), &["init", "--kit", "ios", "--json"]);
    add_cell_component(d.path());
    let list = json!({
        "schema": "protodactyl/1",
        "id": "list",
        "base": {
            "id": "list",
            "type": "frame",
            "layout": {"mode": "column"},
            "size": {"w": "fill", "h": "hug"},
            "children": [{"id": "row", "type": "instance", "component": "cell"}]
        }
    });
    let output = protodactyl(d.path())
        .args(["component", "add", "-", "--json"])
        .write_stdin(list.to_string())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", json_out(&output));
    put_screen(
        d.path(),
        "s",
        json!({"id": "root", "type": "instance", "component": "cell"}),
    );
    for screen in ["a", "b", "c"] {
        put_screen(
            d.path(),
            screen,
            column_root(json!([
                tall("picture", json!("fill"), json!(200)),
                {"id": "items", "type": "instance", "component": "list"}
            ])),
        );
    }
    let found = warnings(d.path(), "CONTENT_UNDER_STATUS_BAR");
    let hint = found[0]["hint"].as_str().unwrap();
    assert!(hint.contains("(4 uses)"), "{hint}");
}

#[test]
fn words_for_an_instance_root_name_a_node_the_screen_has() {
    let d = tempfile::tempdir().unwrap();
    ok(d.path(), &["init", "--kit", "ios", "--json"]);
    add_cell_component(d.path());
    put_screen(
        d.path(),
        "s",
        json!({"id": "root", "type": "instance", "component": "cell"}),
    );
    add_state(
        d.path(),
        "s",
        "faded",
        json!([{"target": "root", "set": {"opacity": 0.5}}]),
    );
    let found = warnings(d.path(), "CONTENT_UNDER_STATUS_BAR");
    let hint = found[0]["hint"].as_str().unwrap();
    assert!(hint.contains("move \"root\""), "{hint}");
    assert!(!hint.contains("move \"root."), "{hint}");
}

#[test]
fn the_component_wide_command_names_the_real_base_node() {
    let d = tempfile::tempdir().unwrap();
    ok(d.path(), &["init", "--kit", "ios", "--json"]);
    add_cell_component(d.path());
    put_screen(
        d.path(),
        "s",
        json!({"id": "root", "type": "instance", "component": "cell"}),
    );
    ok(
        d.path(),
        &[
            "component",
            "set",
            "cell",
            "--node",
            "cell-root",
            "safeArea=top",
            "--json",
        ],
    );
    assert!(warnings(d.path(), "CONTENT_UNDER_STATUS_BAR").is_empty());
}

#[test]
fn absolute_and_overlaid_frames_keep_their_own_inset() {
    let d = tempfile::tempdir().unwrap();
    ok(d.path(), &["init", "--kit", "ios", "--json"]);
    let picture = json!({"id": "picture", "type": "rect", "size": {"w": "fill", "h": 200}});
    let mut floating = column("floating", true, json!([strip("floating-strip")]));
    floating["position"] = json!({"x": 0, "y": 0, "absolute": true});
    let overlay = json!({
        "id": "overlay",
        "type": "frame",
        "layout": {"mode": "none"},
        "size": {"w": "fill", "h": 300},
        "children": [column("modal", true, json!([strip("modal-strip")]))]
    });
    put_column_screen(d.path(), "s", false, json!([picture, floating, overlay]));
    let root =
        ok(d.path(), &["inspect", "s", "--format", "json", "--json"])["data"]["root"].clone();
    assert_eq!(height_of(&root, "floating"), Some(69.0), "{root}");
    assert_eq!(height_of(&root, "modal"), Some(69.0), "{root}");
}

#[test]
fn the_font_cases_fixture_gets_a_hint_that_clears_it() {
    let d = copy_fixture("render");
    let found: Vec<Value> = warnings(d.path(), "CONTENT_UNDER_STATUS_BAR")
        .into_iter()
        .filter(|w| w["file"] == "screens/font-cases.json")
        .collect();
    assert_eq!(found.len(), 1, "{found:?}");
    let hint = found[0]["hint"].as_str().unwrap();
    let command = "node set font-cases/root layout.mode=row safeArea=top";
    assert!(hint.contains(&format!("protodactyl {command}")), "{hint}");
    let mut args: Vec<&str> = command.split(' ').collect();
    args.push("--json");
    ok(d.path(), &args);
    assert!(
        warnings(d.path(), "CONTENT_UNDER_STATUS_BAR")
            .iter()
            .all(|w| w["file"] != "screens/font-cases.json")
    );
}

#[test]
fn a_large_title_below_other_content_reserves_nothing() {
    let d = tempfile::tempdir().unwrap();
    ok(d.path(), &["init", "--kit", "ios", "--json"]);
    ok(d.path(), &["screen", "add", "below", "--json"]);
    ok(d.path(), &["screen", "add", "first", "--json"]);
    ok(
        d.path(),
        &[
            "node",
            "add",
            "below",
            "--parent",
            "root",
            "--type",
            "rect",
            "--id",
            "picture",
            "--set",
            "size={\"w\":\"fill\",\"h\":200}",
            "--json",
        ],
    );
    for screen in ["below", "first"] {
        ok(
            d.path(),
            &[
                "snippet",
                "insert",
                screen,
                "large-title",
                "--parent",
                "root",
                "--json",
            ],
        );
    }
    let below = child_box(&boxes(d.path(), "below"), "large-title");
    let first = child_box(&boxes(d.path(), "first"), "large-title");
    assert_eq!(below[1], 200.0, "{below:?}");
    assert_eq!(below[3], first[3] - 59.0, "{below:?} {first:?}");
}

#[test]
fn inspect_and_context_report_the_inset_only_where_layout_applies_it() {
    let d = tempfile::tempdir().unwrap();
    ok(d.path(), &["init", "--kit", "ios", "--json"]);
    ok(d.path(), &["screen", "add", "both", "--json"]);
    for name in ["status-pad", "app-bar"] {
        ok(
            d.path(),
            &[
                "snippet", "insert", "both", name, "--parent", "root", "--json",
            ],
        );
    }
    let children = boxes(d.path(), "both");
    let edges = |id: &str| {
        children
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == id)
            .unwrap()["safeArea"]
            .clone()
    };
    assert_eq!(edges("status-pad"), json!(["top"]));
    assert_eq!(edges("app-bar"), Value::Null);
    let (_, tree, _) = text(d.path(), &["inspect", "both"]);
    assert_eq!(tree.matches("safe top+59").count(), 1, "{tree}");
    let (code, brief, stderr) = text(d.path(), &["context", "both", "--target", "web"]);
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(
        brief.matches("env(safe-area-inset-top)").count(),
        1,
        "{brief}"
    );
    let json = ok(
        d.path(),
        &[
            "context", "both", "--target", "web", "--format", "json", "--json",
        ],
    )
    .to_string();
    assert_eq!(json.matches("\"safeArea\":[\"top\"]").count(), 1, "{json}");
}

#[test]
fn compare_links_resolve_from_a_folder_inside_the_project() {
    let d = copy_fixture("compare");
    let inside = d.path().join("design");
    let output = protodactyl(&inside)
        .env("PROTODACTYL_NOW", NOW)
        .args([
            "compare",
            "login",
            "--target",
            "web",
            "--capture",
            "../captures/shifted",
        ])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(3));
    let out = String::from_utf8_lossy(&output.stdout).into_owned();
    let folder = ".protodactyl/reports/20261211T082030Z-login@default-web";
    assert!(
        out.lines().any(|l| l == format!("report: {folder}")),
        "{out}"
    );
    assert!(inside.join(folder).join("side-by-side.png").is_file());
}

#[test]
fn content_under_the_status_bar_is_silent_when_the_inset_is_reserved() {
    let d = tempfile::tempdir().unwrap();
    ok(d.path(), &["init", "--kit", "ios", "--json"]);
    ok(d.path(), &["screen", "add", "bar", "--json"]);
    ok(
        d.path(),
        &[
            "snippet", "insert", "bar", "app-bar", "--parent", "root", "--json",
        ],
    );
    ok(d.path(), &["screen", "add", "title", "--json"]);
    ok(
        d.path(),
        &[
            "snippet",
            "insert",
            "title",
            "large-title",
            "--parent",
            "root",
            "--set",
            "title=Welcome back",
            "--json",
        ],
    );
    ok(
        d.path(),
        &["screen", "add", "web", "--device", "web-desktop", "--json"],
    );
    ok(
        d.path(),
        &[
            "snippet",
            "insert",
            "web",
            "large-title",
            "--parent",
            "root",
            "--json",
        ],
    );
    assert!(warnings(d.path(), "CONTENT_UNDER_STATUS_BAR").is_empty());
}

#[test]
fn the_by_hand_walk_through_has_no_status_bar_warning_and_clears_the_inset() {
    let d = tempfile::tempdir().unwrap();
    ok(d.path(), &["init", "--kit", "ios", "--json"]);
    ok(
        d.path(),
        &["screen", "add", "login", "--name", "Log in", "--json"],
    );
    ok(
        d.path(),
        &[
            "snippet",
            "insert",
            "login",
            "large-title",
            "--parent",
            "root",
            "--set",
            "title=Welcome back",
            "--json",
        ],
    );
    ok(
        d.path(),
        &[
            "snippet", "insert", "login", "keyboard", "--parent", "root", "--json",
        ],
    );
    assert!(warnings(d.path(), "CONTENT_UNDER_STATUS_BAR").is_empty());
    let children = boxes(d.path(), "login");
    let title = child_box(&children, "large-title");
    assert_eq!(title[1], 0.0);
    assert!(title[3] >= 59.0 + 28.0, "{title:?}");
}

#[test]
fn status_pad_then_app_bar_reserves_the_inset_once() {
    let d = tempfile::tempdir().unwrap();
    ok(d.path(), &["init", "--kit", "ios", "--json"]);
    ok(d.path(), &["screen", "add", "both", "--json"]);
    ok(d.path(), &["screen", "add", "alone", "--json"]);
    for name in ["status-pad", "app-bar"] {
        ok(
            d.path(),
            &[
                "snippet", "insert", "both", name, "--parent", "root", "--json",
            ],
        );
    }
    ok(
        d.path(),
        &[
            "snippet", "insert", "alone", "app-bar", "--parent", "root", "--json",
        ],
    );
    let both = boxes(d.path(), "both");
    let pad = child_box(&both, "status-pad");
    let bar = child_box(&both, "app-bar");
    let alone = child_box(&boxes(d.path(), "alone"), "app-bar");
    assert_eq!(pad[3], 59.0, "{pad:?}");
    assert_eq!(bar[1], pad[3]);
    assert_eq!(bar[3], 56.0, "{bar:?}");
    assert_eq!(alone[3], 59.0 + 56.0, "{alone:?}");
    assert_eq!(pad[3] + bar[3], alone[3]);
}

fn put_column_screen(dir: &Path, id: &str, root_safe_area: bool, children: Value) {
    let mut root = json!({
        "id": "root",
        "type": "frame",
        "layout": {"mode": "column"},
        "size": {"w": "fill", "h": "fill"},
        "children": children
    });
    if root_safe_area {
        root["safeArea"] = json!(["top"]);
    }
    let ops = json!([{"op": "screen.add", "id": id, "device": "iphone-15", "root": root}]);
    let output = protodactyl(dir)
        .args(["apply", "-", "--json"])
        .write_stdin(ops.to_string())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", json_out(&output));
}

fn column(id: &str, safe_area: bool, children: Value) -> Value {
    let mut frame = json!({
        "id": id,
        "type": "frame",
        "layout": {"mode": "column"},
        "size": {"w": "fill", "h": "hug"},
        "children": children
    });
    if safe_area {
        frame["safeArea"] = json!(["top"]);
    }
    frame
}

fn strip(id: &str) -> Value {
    json!({"id": id, "type": "frame", "size": {"w": "fill", "h": 10}})
}

fn height_of(node: &Value, id: &str) -> Option<f64> {
    if node["id"] == id {
        return node["box"][3].as_f64();
    }
    node["children"]
        .as_array()?
        .iter()
        .find_map(|child| height_of(child, id))
}

#[test]
fn the_top_inset_is_counted_once_across_nested_frames() {
    let d = tempfile::tempdir().unwrap();
    ok(d.path(), &["init", "--kit", "ios", "--json"]);
    let header = |id: &str| column(id, true, json!([strip(&format!("{id}-strip"))]));
    put_column_screen(
        d.path(),
        "wrapped-later",
        false,
        json!([
            header("first"),
            column("body", false, json!([header("second")]))
        ]),
    );
    put_column_screen(
        d.path(),
        "wrapped-earlier",
        false,
        json!([
            column("body", false, json!([header("first")])),
            header("second")
        ]),
    );
    put_column_screen(d.path(), "padded-root", true, json!([header("second")]));
    for screen in ["wrapped-later", "wrapped-earlier", "padded-root"] {
        let root = ok(d.path(), &["inspect", screen, "--format", "json", "--json"])["data"]["root"]
            .clone();
        assert_eq!(height_of(&root, "second"), Some(10.0), "{screen}: {root}");
    }
    put_column_screen(d.path(), "plain", false, json!([header("second")]));
    let root = ok(
        d.path(),
        &["inspect", "plain", "--format", "json", "--json"],
    )["data"]["root"]
        .clone();
    assert_eq!(height_of(&root, "second"), Some(69.0), "{root}");
}

#[test]
fn the_first_flow_link_sets_the_start() {
    let d = tempfile::tempdir().unwrap();
    ok(d.path(), &["init", "--json"]);
    ok(d.path(), &["screen", "add", "home", "--json"]);
    ok(d.path(), &["screen", "add", "dish", "--json"]);
    ok(
        d.path(),
        &[
            "node", "add", "home", "--parent", "root", "--type", "frame", "--id", "card", "--json",
        ],
    );
    let (code, stdout, _) = text(
        d.path(),
        &[
            "flow",
            "link",
            "home/card",
            "--on",
            "tap",
            "--action",
            "navigate",
            "--to",
            "dish",
            "--dry-run",
        ],
    );
    assert_eq!(code, 0, "{stdout}");
    assert!(
        stdout.contains("would set the start screen to home"),
        "{stdout}"
    );
    let flows = std::fs::read_to_string(d.path().join("design/flows.json")).unwrap();
    assert!(!flows.contains("\"home\""), "{flows}");
    let (code, stdout, _) = text(
        d.path(),
        &[
            "flow",
            "link",
            "home/card",
            "--on",
            "tap",
            "--action",
            "navigate",
            "--to",
            "dish",
        ],
    );
    assert_eq!(code, 0, "{stdout}");
    assert!(stdout.contains("set the start screen to home"), "{stdout}");
    assert!(stdout.contains("flow start"), "{stdout}");
    let listed = ok(d.path(), &["flow", "list", "--json"]);
    assert_eq!(listed["data"]["start"], "home");
    ok(d.path(), &["screen", "add", "basket", "--json"]);
    ok(
        d.path(),
        &[
            "node", "add", "dish", "--parent", "root", "--type", "frame", "--id", "pay", "--json",
        ],
    );
    let (code, stdout, _) = text(
        d.path(),
        &[
            "flow", "link", "dish/pay", "--on", "tap", "--action", "navigate", "--to", "basket",
        ],
    );
    assert_eq!(code, 0, "{stdout}");
    assert!(!stdout.contains("start screen"), "{stdout}");
    assert_eq!(
        ok(d.path(), &["flow", "list", "--json"])["data"]["start"],
        "home"
    );
}

#[test]
fn validate_hints_at_flow_start_when_links_have_no_start() {
    let d = tempfile::tempdir().unwrap();
    ok(d.path(), &["init", "--json"]);
    ok(d.path(), &["screen", "add", "home", "--json"]);
    ok(d.path(), &["screen", "add", "dish", "--json"]);
    ok(
        d.path(),
        &[
            "node", "add", "home", "--parent", "root", "--type", "frame", "--id", "card", "--json",
        ],
    );
    let flows = json!({
        "schema": "protodactyl/1",
        "links": [{"from": "home/card", "on": "tap", "action": "navigate", "to": "dish"}]
    });
    std::fs::write(d.path().join("design/flows.json"), flows.to_string()).unwrap();
    let found = warnings(d.path(), "FLOW_START_MISSING");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0]["hint"]
            .as_str()
            .unwrap()
            .contains("protodactyl flow start home"),
        "{found:?}"
    );
    ok(d.path(), &["flow", "start", "home", "--json"]);
    assert!(warnings(d.path(), "FLOW_START_MISSING").is_empty());
}

#[test]
fn context_and_compare_without_a_target_say_what_to_do() {
    let d = tempfile::tempdir().unwrap();
    ok(d.path(), &["init", "--kit", "ios", "--json"]);
    ok(d.path(), &["screen", "add", "home", "--json"]);
    for command in [["context", "home"], ["compare", "home"]] {
        let (code, _, stderr) = text(d.path(), &command);
        assert_eq!(code, 1, "{stderr}");
        assert!(
            stderr.contains("--target flutter|compose|rn|web"),
            "{stderr}"
        );
        assert!(
            stderr.contains("protodactyl config set targets="),
            "{stderr}"
        );
    }
    let (code, value) = run(d.path(), &["context", "home", "--json"]);
    assert_eq!(code, 1);
    assert!(
        value["error"]["hint"]
            .as_str()
            .unwrap()
            .contains("protodactyl config set targets="),
        "{value}"
    );
}

#[test]
fn the_default_target_the_hint_names_works() {
    let d = tempfile::tempdir().unwrap();
    ok(d.path(), &["init", "--kit", "ios", "--json"]);
    ok(d.path(), &["screen", "add", "home", "--json"]);
    ok(d.path(), &["config", "set", "targets=web", "--json"]);
    assert_eq!(manifest(d.path())["targets"], json!(["web"]));
    let (code, stdout, stderr) = text(d.path(), &["context", "home"]);
    assert_eq!(code, 0, "{stderr}");
    assert!(stdout.contains("home"), "{stdout}");
}

#[test]
fn one_configured_target_is_used() {
    let d = tempfile::tempdir().unwrap();
    ok(d.path(), &["init", "--target", "web", "--json"]);
    ok(d.path(), &["screen", "add", "home", "--json"]);
    let (code, _, stderr) = text(d.path(), &["context", "home"]);
    assert_eq!(code, 0, "{stderr}");
}

#[test]
fn compare_text_prints_the_report_folder_and_plain_hints() {
    let d = copy_fixture("compare");
    let output = protodactyl(d.path())
        .env("PROTODACTYL_NOW", NOW)
        .args([
            "compare",
            "login",
            "--target",
            "web",
            "--capture",
            "captures/shifted",
        ])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(3));
    let out = String::from_utf8_lossy(&output.stdout).into_owned();
    let folder = "design/.protodactyl/reports/20261211T082030Z-login@default-web";
    assert!(
        out.lines().any(|l| l == format!("report: {folder}")),
        "{out}"
    );
    assert!(
        out.contains(&format!("![side-by-side]({folder}/side-by-side.png)")),
        "{out}"
    );
    assert!(out.contains(&format!("]({folder}/report.json)")), "{out}");
    assert!(!out.contains("\\`"), "{out}");
    assert!(d.path().join(folder).join("side-by-side.png").is_file());
    let on_disk = std::fs::read_to_string(d.path().join(folder).join("report.md")).unwrap();
    assert!(on_disk.contains("![side-by-side](side-by-side.png)"));
    assert!(on_disk.contains("\\`"));
}

#[test]
fn serve_help_names_the_real_port_rule() {
    let (code, stdout, _) = text(Path::new("."), &["serve", "--help"]);
    assert_eq!(code, 0);
    assert!(stdout.contains("4600"), "{stdout}");
    assert!(stdout.contains("4699"), "{stdout}");
    assert!(!stdout.contains("chosen by the system"), "{stdout}");
}

#[test]
fn flow_list_prints_words_in_text_mode_and_json_is_unchanged() {
    let d = tempfile::tempdir().unwrap();
    ok(d.path(), &["init", "--json"]);
    ok(d.path(), &["screen", "add", "home", "--json"]);
    ok(d.path(), &["screen", "add", "dish", "--json"]);
    ok(
        d.path(),
        &[
            "node", "add", "home", "--parent", "root", "--type", "frame", "--id", "card", "--json",
        ],
    );
    ok(
        d.path(),
        &[
            "flow",
            "link",
            "home/card",
            "--on",
            "tap",
            "--action",
            "navigate",
            "--to",
            "dish",
            "--transition",
            "push:250",
            "--json",
        ],
    );
    let (code, stdout, _) = text(d.path(), &["flow", "list"]);
    assert_eq!(code, 0);
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines[0], "start: home", "{stdout}");
    assert_eq!(
        lines[1], "home/card: on tap, navigate to dish (push, 250 ms)",
        "{stdout}"
    );
    assert_eq!(lines.len(), 2, "{stdout}");
    let (code, json) = run(d.path(), &["flow", "list", "--json"]);
    assert_eq!(code, 0);
    assert_eq!(json["data"]["start"], "home");
    assert_eq!(json["data"]["links"][0]["from"], "home/card");
    let empty = tempfile::tempdir().unwrap();
    ok(empty.path(), &["init", "--json"]);
    let (_, stdout, _) = text(empty.path(), &["flow", "list"]);
    assert!(stdout.starts_with("start: none"), "{stdout}");
    assert!(stdout.contains("no links"), "{stdout}");
}

#[test]
fn both_kits_accept_the_documented_button_variant() {
    for kit in ["ios", "material3"] {
        let d = tempfile::tempdir().unwrap();
        ok(d.path(), &["init", "--kit", kit, "--json"]);
        let screen = |variant: &str| {
            json!({
                "schema": "protodactyl/1",
                "id": "login",
                "root": {
                    "id": "root",
                    "type": "frame",
                    "layout": {"mode": "column"},
                    "size": {"w": "fill", "h": "fill"},
                    "children": [{
                        "id": "submit",
                        "type": "instance",
                        "component": "button",
                        "variant": {"kind": variant},
                        "props": {"label": "Sign in"}
                    }]
                }
            })
            .to_string()
        };
        let accepted = protodactyl(d.path())
            .args(["screen", "put", "-", "--json"])
            .write_stdin(screen("filled"))
            .output()
            .unwrap();
        assert_eq!(
            accepted.status.code(),
            Some(0),
            "{kit}: {}",
            json_out(&accepted)
        );
        let refused = protodactyl(d.path())
            .args(["screen", "put", "-", "--json"])
            .write_stdin(screen("primary"))
            .output()
            .unwrap();
        assert_eq!(refused.status.code(), Some(2));
        let message = json_out(&refused).to_string();
        assert!(message.contains("filled"), "{kit}: {message}");
        assert!(message.contains("available values"), "{kit}: {message}");
    }
}

#[test]
fn the_guide_names_start_target_inset_and_kit_devices() {
    let d = tempfile::tempdir().unwrap();
    let (code, stdout, _) = text(d.path(), &["guide", "--topic", "all"]);
    assert_eq!(code, 0);
    assert!(stdout.contains("flow start"), "flow start");
    assert!(stdout.contains("config set targets="), "default target");
    assert!(stdout.contains("CONTENT_UNDER_STATUS_BAR"), "warning code");
    assert!(stdout.contains("FLOW_START_MISSING"), "warning code");
    assert!(
        stdout.contains("`iphone-15` for the `ios` kit"),
        "kit device"
    );
    assert!(
        stdout.contains("`status-pad` or an `app-bar`"),
        "one of the two"
    );
}
