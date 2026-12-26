mod common;

use std::path::Path;

use common::{copy_fixture, json_out, protodactyl};
use serde_json::{Value, json};

struct Row {
    n: usize,
    args: Vec<&'static str>,
    setup: fn(&Path),
    exit: i32,
    code: Option<&'static str>,
    hint: Option<&'static str>,
    check: fn(&Path, &Value),
}

fn nothing(_: &Path) {}

fn pass(_: &Path, _: &Value) {}

fn read_json(path: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

fn write_json(path: &Path, value: &Value) {
    std::fs::write(path, serde_json::to_vec_pretty(value).unwrap()).unwrap();
}

fn with_hero_asset(dir: &Path) {
    let folder = dir.join("design/assets/images");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("hero.png"), b"png").unwrap();
}

fn unbound_label(dir: &Path) {
    let path = dir.join("design/components/button.json");
    let mut component = read_json(&path);
    component["base"]["children"][0]["text"] = json!("{label}");
    write_json(&path, &component);
}

fn icon_with_only_a_name(dir: &Path) {
    let path = dir.join("design/screens/login.json");
    let mut screen = read_json(&path);
    screen["root"]["children"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id": "ic", "type": "icon", "name": "search"}));
    write_json(&path, &screen);
}

fn check_per_mode_token(dir: &Path, _: &Value) {
    let tokens = read_json(&dir.join("design/tokens.json"));
    assert_eq!(
        tokens["color"]["primary"]["$value"],
        json!({"light": "#D9381E", "dark": "#FF6A4D"})
    );
}

fn check_render_warning(_: &Path, v: &Value) {
    let warnings = v["warnings"].to_string();
    assert!(warnings.contains("has no effect without --frame"), "{v}");
    assert!(
        warnings.contains("plain render draws only the screen content"),
        "{v}"
    );
}

fn check_unbound(_: &Path, v: &Value) {
    let warning = v["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["code"] == "UNBOUND_TEXT_BINDING")
        .unwrap_or_else(|| panic!("{v}"));
    assert!(
        warning["hint"].as_str().unwrap().contains("{props.label}"),
        "{v}"
    );
}

fn check_icon_without_source(_: &Path, v: &Value) {
    let warning = v["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["code"] == "ICON_WITHOUT_SOURCE")
        .unwrap_or_else(|| panic!("{v}"));
    assert!(
        warning["hint"]
            .as_str()
            .unwrap()
            .contains("set src to an icon name"),
        "{v}"
    );
}

fn check_schema_node(_: &Path, v: &Value) {
    assert_eq!(v["ok"], true, "{v}");
}

fn rows() -> Vec<Row> {
    let row = |n, args: Vec<&'static str>, exit, code, hint| Row {
        n,
        args,
        setup: nothing,
        exit,
        code,
        hint,
        check: pass,
    };
    vec![
        row(
            1,
            vec![
                "flow", "link", "home", "--on", "tap", "--action", "navigate", "--to", "login",
            ],
            1,
            Some("USAGE"),
            Some("screen/node"),
        ),
        row(
            2,
            vec![
                "flow",
                "link",
                "home/title",
                "--on",
                "title",
                "--action",
                "navigate",
                "--to",
                "login",
            ],
            1,
            Some("USAGE"),
            Some("long-press"),
        ),
        row(
            3,
            vec!["init", "--kit", "x"],
            1,
            Some("USAGE"),
            Some("material3"),
        ),
        Row {
            check: check_schema_node,
            ..row(4, vec!["schema", "node"], 0, None, None)
        },
        row(
            5,
            vec!["screen", "add", "login"],
            2,
            Some("DUPLICATE_ID"),
            Some("screen put"),
        ),
        row(
            6,
            vec!["component", "add", "button-copy.json"],
            2,
            Some("DUPLICATE_ID"),
            Some("component put"),
        ),
        row(
            7,
            vec!["component", "rm", "button"],
            2,
            Some("REFERENCED"),
            Some("component.put"),
        ),
        row(
            8,
            vec![
                "node",
                "add",
                "login",
                "--parent",
                "root",
                "--type",
                "icon",
                "--id",
                "ic",
                "--set",
                "icon=search",
            ],
            2,
            Some("INVALID_PROPERTY"),
            Some("icon nodes take src"),
        ),
        Row {
            setup: with_hero_asset,
            ..row(
                9,
                vec![
                    "node",
                    "add",
                    "login",
                    "--parent",
                    "root",
                    "--type",
                    "image",
                    "--id",
                    "hero",
                    "--set",
                    "src=assets/images/hero.png",
                ],
                2,
                Some("VALIDATION_FAILED"),
                Some("drop the leading \"assets/\""),
            )
        },
        row(
            10,
            vec![
                "node",
                "add",
                "login",
                "--parent",
                "root",
                "--type",
                "icon",
                "--id",
                "ic",
                "--set",
                "src=serch",
            ],
            2,
            Some("VALIDATION_FAILED"),
            Some("\"search\""),
        ),
        row(
            11,
            vec!["node", "mv", "login/email", "--parent", "login/root"],
            0,
            None,
            None,
        ),
        Row {
            check: check_per_mode_token,
            ..row(
                12,
                vec![
                    "token",
                    "set",
                    "color.primary",
                    "{\"light\":\"#D9381E\",\"dark\":\"#FF6A4D\"}",
                ],
                0,
                None,
                None,
            )
        },
        Row {
            check: check_render_warning,
            ..row(13, vec!["render", "login", "--no-system-ui"], 0, None, None)
        },
        Row {
            setup: unbound_label,
            check: check_unbound,
            ..row(14, vec!["validate"], 0, None, None)
        },
        Row {
            setup: icon_with_only_a_name,
            check: check_icon_without_source,
            ..row(15, vec!["validate"], 0, None, None)
        },
        Row {
            setup: nothing,
            ..row(
                16,
                vec!["apply", "bad-op.json"],
                2,
                Some("INVALID_VALUE"),
                Some("see protodactyl schema op node.add"),
            )
        },
    ]
}

#[test]
fn audit_failures_name_the_fix() {
    let mut failures = Vec::new();
    for row in rows() {
        let d = copy_fixture("basic");
        let project = d.path().to_path_buf();
        std::fs::copy(
            project.join("design/components/button.json"),
            project.join("button-copy.json"),
        )
        .unwrap();
        std::fs::write(
            project.join("bad-op.json"),
            r#"[{"op":"node.add","screen":"login","node":{"id":"x","type":"rect"}}]"#,
        )
        .unwrap();
        (row.setup)(&project);
        let out = protodactyl(&project)
            .args(&row.args)
            .arg("--json")
            .output()
            .unwrap();
        let v: Value = match serde_json::from_slice(&out.stdout) {
            Ok(v) => v,
            Err(_) => {
                failures.push(format!("row {}: stdout is not json", row.n));
                continue;
            }
        };
        if out.status.code() != Some(row.exit) {
            failures.push(format!("row {}: exit {:?}: {v}", row.n, out.status.code()));
            continue;
        }
        if let Some(code) = row.code
            && v["error"]["code"] != code
        {
            failures.push(format!("row {}: code is not {code}: {v}", row.n));
        }
        if let Some(hint) = row.hint
            && !v["error"]["hint"]
                .as_str()
                .is_some_and(|text| text.contains(hint))
        {
            failures.push(format!("row {}: hint lacks {hint:?}: {v}", row.n));
        }
        let guard =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (row.check)(&project, &v)));
        if guard.is_err() {
            failures.push(format!("row {}: result check failed", row.n));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn edit_login(dir: &Path, edit: impl FnOnce(&mut Value)) {
    let path = dir.join("design/screens/login.json");
    let mut screen = read_json(&path);
    edit(&mut screen);
    write_json(&path, &screen);
}

fn parse_error(dir: &Path) -> Value {
    let out = protodactyl(dir)
        .args(["validate", "--json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let v = json_out(&out);
    assert_eq!(v["error"]["code"], "PARSE_ERROR", "{v}");
    v
}

fn assert_names(v: &Value, parts: &[&str], hint_parts: &[&str]) {
    let message = v["error"]["message"].as_str().unwrap();
    for part in parts {
        assert!(message.contains(part), "message lacks {part:?}: {v}");
    }
    let hint = v["error"]["hint"].as_str().unwrap_or_default();
    for part in hint_parts {
        assert!(hint.contains(part), "hint lacks {part:?}: {v}");
    }
}

#[test]
fn load_error_names_node_and_field_for_an_unknown_scroll_axis() {
    let d = copy_fixture("basic");
    edit_login(d.path(), |s| {
        s["root"]["children"][0]["scroll"] = json!({"axis": "z"});
    });
    let v = parse_error(d.path());
    assert_names(
        &v,
        &["login.json", "title", "scroll.axis"],
        &["x", "y", "both"],
    );
}

#[test]
fn load_error_names_node_and_field_for_a_non_numeric_offset() {
    let d = copy_fixture("basic");
    edit_login(d.path(), |s| {
        s["root"]["children"][0]["scroll"] = json!({"axis": "y", "y": "far"});
    });
    let v = parse_error(d.path());
    assert_names(&v, &["login.json", "title", "scroll.y"], &["number"]);
}

#[test]
fn load_error_names_node_and_field_for_an_unknown_placeholder_style() {
    let d = copy_fixture("basic");
    edit_login(d.path(), |s| {
        s["root"]["children"][0]["fill"] =
            json!({"type": "placeholder", "seed": "a", "style": "cartoon"});
    });
    let v = parse_error(d.path());
    assert_names(&v, &["login.json", "title", "fill"], &["photo", "avatar"]);
}

#[test]
fn load_error_names_node_and_field_for_strikethrough() {
    let d = copy_fixture("basic");
    edit_login(d.path(), |s| {
        s["root"]["children"][0]["textDecoration"] = json!("strikethrough");
    });
    let v = parse_error(d.path());
    assert_names(
        &v,
        &["login.json", "title", "textDecoration"],
        &["underline", "line-through"],
    );
}

#[test]
fn load_error_names_node_and_field_for_a_missing_placeholder_seed() {
    let d = copy_fixture("basic");
    edit_login(d.path(), |s| {
        s["root"]["children"][0]["fill"] = json!({"type": "placeholder"});
    });
    let v = parse_error(d.path());
    assert_names(&v, &["login.json", "title", "fill"], &["seed"]);
}

#[test]
fn validate_text_prints_the_hint_under_each_diagnostic() {
    let d = copy_fixture("basic");
    icon_with_only_a_name(d.path());
    let out = protodactyl(d.path()).arg("validate").output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(
        stdout.contains("hint: set src to an icon name such as \"search\""),
        "{stdout}"
    );
}

#[test]
fn text_warnings_are_capped_at_ten_with_a_summary() {
    let d = copy_fixture("basic");
    edit_login(d.path(), |s| {
        let children = s["root"]["children"].as_array_mut().unwrap();
        for i in 0..14 {
            children.push(json!({"id": format!("ic-{i}"), "type": "icon"}));
        }
    });
    let out = protodactyl(d.path()).arg("validate").output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert_eq!(
        stderr.matches("warning: ICON_WITHOUT_SOURCE").count(),
        10,
        "{stderr}"
    );
    assert!(stderr.contains("hint: set src to an icon name"), "{stderr}");
    assert!(
        stderr.contains("4 more warnings; run with --json to see all"),
        "{stderr}"
    );
}

#[test]
fn state_node_id_clash_from_node_add_says_to_rename_the_new_node() {
    let d = copy_fixture("basic");
    let added = protodactyl(d.path())
        .args([
            "state",
            "add-node",
            "login",
            "error",
            "--parent",
            "root",
            r#"{"id":"banner","type":"text","text":"x"}"#,
        ])
        .output()
        .unwrap();
    assert_eq!(added.status.code(), Some(0));
    let out = protodactyl(d.path())
        .args([
            "node", "add", "login", "--parent", "root", "--type", "text", "--id", "banner",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let v = json_out(&out);
    assert_eq!(v["error"]["code"], "INVALID_OVERRIDE", "{v}");
    let hint = v["error"]["hint"].as_str().unwrap();
    assert!(hint.contains("rename the node you are adding"), "{hint}");
}

#[test]
fn screen_set_help_lists_status_bar() {
    let d = copy_fixture("basic");
    let out = protodactyl(d.path())
        .args(["screen", "set", "--help"])
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("statusBar"), "{text}");
}

fn clap_json(args: &[&str]) -> (i32, Value) {
    let d = tempfile::tempdir().unwrap();
    let out = protodactyl(d.path())
        .args(args)
        .arg("--json")
        .output()
        .unwrap();
    (out.status.code().unwrap(), json_out(&out))
}

fn assert_clap(args: &[&str], message: &[&str], hint: &[&str]) {
    let (exit, v) = clap_json(args);
    assert_eq!(exit, 1, "{v}");
    assert_eq!(v["error"]["code"], "USAGE", "{v}");
    let text = v["error"]["message"].as_str().unwrap();
    for part in message {
        assert!(text.contains(part), "message lacks {part:?}: {v}");
    }
    let text = v["error"]["hint"].as_str().unwrap_or_default();
    for part in hint {
        assert!(text.contains(part), "hint lacks {part:?}: {v}");
    }
}

#[test]
fn clap_missing_required_argument_names_it_for_four_commands() {
    assert_clap(
        &["screen", "add"],
        &["required arguments were not provided", "<ID>"],
        &[
            "Usage: protodactyl screen add <ID>",
            "run protodactyl screen add --help",
        ],
    );
    assert_clap(
        &["render"],
        &["<SCREEN>"],
        &["Usage: protodactyl render", "run protodactyl render --help"],
    );
    assert_clap(
        &["snippet", "insert", "home"],
        &["<NAME>", "--parent <PARENT>"],
        &[
            "Usage: protodactyl snippet insert",
            "run protodactyl snippet insert --help",
        ],
    );
    assert_clap(
        &["node", "add", "login"],
        &["--parent <PARENT>", "--type <KIND>", "--id <ID>"],
        &[
            "Usage: protodactyl node add",
            "run protodactyl node add --help",
        ],
    );
}

#[test]
fn clap_unknown_argument_gives_usage_and_the_similar_one() {
    assert_clap(
        &["init", "--nme", "x"],
        &["--nme"],
        &[
            "Usage: protodactyl init",
            "a similar argument exists: '--name'",
            "run protodactyl init --help",
        ],
    );
}

#[test]
fn clap_unknown_subcommand_gives_the_similar_one() {
    assert_clap(
        &["flow", "lnk"],
        &["unrecognized subcommand 'lnk'"],
        &[
            "Usage: protodactyl flow",
            "a similar subcommand exists: 'link'",
            "run protodactyl flow --help",
        ],
    );
}

#[test]
fn clap_invalid_value_lists_the_possible_values() {
    assert_clap(
        &["init", "--kit", "x"],
        &["invalid value 'x'", "--kit"],
        &[
            "[possible values: material3, ios]",
            "run protodactyl init --help",
        ],
    );
}

#[test]
fn clap_value_of_the_wrong_type_names_the_argument() {
    assert_clap(
        &["render", "login", "--scale", "abc"],
        &["invalid value 'abc'", "--scale"],
        &["Usage: protodactyl render", "run protodactyl render --help"],
    );
}

#[test]
fn clap_argument_given_twice_names_it() {
    assert_clap(
        &["render", "login", "--frame", "--frame"],
        &["'--frame' cannot be used multiple times"],
        &["Usage: protodactyl render", "run protodactyl render --help"],
    );
}

#[test]
fn clap_conflicting_arguments_name_both() {
    assert_clap(
        &["render", "login", "--all"],
        &["cannot be used with '--all'"],
        &["Usage: protodactyl render", "run protodactyl render --help"],
    );
}

#[test]
fn clap_missing_subcommand_lists_the_available_ones() {
    assert_clap(
        &["screen"],
        &["screen", "subcommand"],
        &[
            "Usage: protodactyl screen",
            "protodactyl screen list",
            "run protodactyl screen --help",
        ],
    );
}

#[test]
fn clap_missing_value_names_the_argument() {
    assert_clap(
        &["screen", "add", "a", "--device"],
        &["--device"],
        &["run protodactyl screen add --help"],
    );
}

#[test]
fn help_and_version_keep_exit_zero_in_json_mode() {
    let d = tempfile::tempdir().unwrap();
    for args in [vec!["--help", "--json"], vec!["--version", "--json"]] {
        let out = protodactyl(d.path()).args(&args).output().unwrap();
        assert_eq!(out.status.code(), Some(0));
        assert!(!out.stdout.is_empty() || !out.stderr.is_empty());
    }
}
