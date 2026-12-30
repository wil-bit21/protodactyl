mod common;

use std::path::Path;

use common::{json_out, protodactyl, read_tree};
use serde_json::{Value, json};

const SNIPPETS: [&str; 15] = [
    "app-bar",
    "card",
    "chip-row",
    "keyboard",
    "large-title",
    "list-row",
    "search-bar",
    "sheet",
    "skeleton",
    "skeleton-list",
    "spinner",
    "status-pad",
    "tab-bar",
    "text-field",
    "toast",
];

fn run(dir: &Path, args: &[&str]) -> (i32, Value) {
    let output = protodactyl(dir).args(args).output().unwrap();
    (output.status.code().unwrap(), json_out(&output))
}

fn project_with_screen(screen: &str) -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    let (code, v) = run(d.path(), &["init", "--json"]);
    assert_eq!(code, 0, "{v}");
    let (code, v) = run(d.path(), &["screen", "add", screen, "--json"]);
    assert_eq!(code, 0, "{v}");
    d
}

fn write_tokens(dir: &Path, tokens: &Value) {
    let mut bytes = serde_json::to_vec_pretty(tokens).unwrap();
    bytes.push(b'\n');
    std::fs::write(dir.join("design/tokens.json"), bytes).unwrap();
}

fn design(dir: &Path) -> Vec<(String, Vec<u8>)> {
    read_tree(dir.join("design"))
        .into_iter()
        .filter(|(path, _)| !path.starts_with(".protodactyl"))
        .collect()
}

fn fail(dir: &Path, args: &[&str]) -> (i32, String, String) {
    let output = protodactyl(dir).args(args).output().unwrap();
    (
        output.status.code().unwrap(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

#[test]
fn snippet_list_has_params_and_descriptions() {
    let d = tempfile::tempdir().unwrap();
    let (code, v) = run(d.path(), &["snippet", "list", "--json"]);
    assert_eq!(code, 0, "{v}");
    let rows = v["data"].as_array().unwrap();
    let names: Vec<&str> = rows.iter().map(|r| r["name"].as_str().unwrap()).collect();
    assert_eq!(names, SNIPPETS);
    for row in rows {
        assert!(row["description"].as_str().unwrap().len() > 20, "{row}");
        assert!(row["params"].is_array());
    }
    let tab_bar = rows.iter().find(|r| r["name"] == "tab-bar").unwrap();
    assert_eq!(tab_bar["params"], json!(["items", "platform", "selected"]));

    let (code, stdout, _) = fail(d.path(), &["snippet", "list"]);
    assert_eq!(code, 0);
    assert!(stdout.contains("tab-bar"));
    assert!(
        stdout.contains("[params: items, platform, selected]"),
        "{stdout}"
    );
}

#[test]
fn snippet_show_prints_params_tokens_and_the_default_node() {
    let d = tempfile::tempdir().unwrap();
    let (code, v) = run(d.path(), &["snippet", "show", "tab-bar", "--json"]);
    assert_eq!(code, 0, "{v}");
    let data = &v["data"];
    assert_eq!(data["name"], "tab-bar");
    assert!(data["description"].as_str().unwrap().contains("tab"));
    assert_eq!(data["params"]["selected"]["default"], 1);
    assert_eq!(data["params"]["items"]["kind"], "list");
    assert_eq!(
        data["params"]["items"]["default"].as_array().unwrap().len(),
        4
    );
    assert!(
        data["tokens"]
            .as_array()
            .unwrap()
            .contains(&json!("color.primary"))
    );
    assert_eq!(data["node"]["id"], "tab-bar");
    assert_eq!(data["node"]["safeArea"], json!(["bottom"]));

    let (code, stdout, _) = fail(d.path(), &["snippet", "show", "tab-bar"]);
    assert_eq!(code, 0);
    assert!(stdout.contains("selected (number, default 1)"), "{stdout}");
    assert!(stdout.contains("\"id\": \"tab-bar-item-1\""), "{stdout}");

    let (code, _, stderr) = fail(d.path(), &["snippet", "show", "tabbar"]);
    assert_eq!(code, 2);
    assert!(stderr.contains("tab-bar"), "{stderr}");
}

#[test]
fn snippet_insert_adds_missing_tokens() {
    let d = project_with_screen("login");
    let only_primary = json!({
        "$modes": ["light", "dark"],
        "color": {"primary": {"$type": "color", "$value": {"light": "#2563EB", "dark": "#60A5FA"}}}
    });
    write_tokens(d.path(), &only_primary);
    let (code, v) = run(
        d.path(),
        &[
            "snippet", "insert", "login", "card", "--parent", "root", "--json",
        ],
    );
    assert_eq!(code, 0, "{v}");
    let added: Vec<&str> = v["data"]["addedTokens"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t.as_str().unwrap())
        .collect();
    assert!(added.contains(&"elevation.md"), "{added:?}");
    assert!(added.contains(&"color.surface"), "{added:?}");
    assert!(!added.contains(&"color.primary"));
    assert_eq!(v["data"]["screen"], "login");
    assert_eq!(v["data"]["id"], "card");
    assert!(v["data"]["projectRev"].as_str().unwrap().len() >= 8);
    let tokens = std::fs::read_to_string(d.path().join("design/tokens.json")).unwrap();
    assert!(tokens.contains("elevation"));
    let (code, v) = run(
        d.path(),
        &[
            "snippet",
            "insert",
            "login",
            "status-pad",
            "--parent",
            "root",
            "--index",
            "0",
            "--json",
        ],
    );
    assert_eq!(code, 0, "{v}");
    let (code, v) = run(d.path(), &["validate", "--json"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["diagnostics"], json!([]));
}

#[test]
fn undo_and_redo_restore_screen_and_tokens_byte_for_byte() {
    let d = project_with_screen("login");
    write_tokens(d.path(), &json!({"$modes": ["light", "dark"]}));
    let before = design(d.path());
    let (code, v) = run(
        d.path(),
        &[
            "snippet", "insert", "login", "tab-bar", "--parent", "root", "--json",
        ],
    );
    assert_eq!(code, 0, "{v}");
    let after = design(d.path());
    assert_ne!(after, before);
    let changed: Vec<&str> = after
        .iter()
        .filter(|entry| !before.contains(entry))
        .map(|(path, _)| path.as_str())
        .collect();
    assert!(changed.contains(&"tokens.json"), "{changed:?}");
    assert!(changed.contains(&"screens/login.json"), "{changed:?}");

    let (code, v) = run(d.path(), &["undo", "--json"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(design(d.path()), before);

    let (code, v) = run(d.path(), &["redo", "--json"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(design(d.path()), after);

    let (_, history) = run(d.path(), &["history", "--json"]);
    assert_eq!(history["data"]["undo"][0]["label"], "snippet insert login");
}

#[test]
fn dry_run_writes_nothing_and_still_reports_tokens() {
    let d = project_with_screen("login");
    write_tokens(d.path(), &json!({"$modes": ["light", "dark"]}));
    let before = design(d.path());
    let (code, v) = run(
        d.path(),
        &[
            "snippet",
            "insert",
            "login",
            "toast",
            "--parent",
            "root",
            "--dry-run",
            "--json",
        ],
    );
    assert_eq!(code, 0, "{v}");
    assert!(v["data"]["diff"].as_str().unwrap().contains("toast"));
    assert!(
        v["data"]["addedTokens"]
            .as_array()
            .unwrap()
            .contains(&json!("elevation.md"))
    );
    assert_eq!(design(d.path()), before);
}

#[test]
fn second_insert_needs_a_new_id_and_a_clash_says_so() {
    let d = project_with_screen("home");
    let args = [
        "snippet",
        "insert",
        "home",
        "search-bar",
        "--parent",
        "root",
    ];
    let (code, v) = run(d.path(), &[&args[..], &["--json"]].concat());
    assert_eq!(code, 0, "{v}");
    let (code, v) = run(d.path(), &[&args[..], &["--json"]].concat());
    assert_eq!(code, 2, "{v}");
    assert_eq!(v["error"]["code"], "DUPLICATE_ID");
    assert!(
        v["error"]["message"]
            .as_str()
            .unwrap()
            .contains("search-bar")
    );
    assert!(v["error"]["hint"].as_str().unwrap().contains("--id"));
    let (code, v) = run(
        d.path(),
        &[&args[..], &["--id", "search-two", "--json"]].concat(),
    );
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["id"], "search-two");
    let (code, v) = run(d.path(), &["validate", "--json"]);
    assert_eq!(code, 0, "{v}");
}

#[test]
fn agent_mistakes_get_messages_that_say_what_to_change() {
    let d = project_with_screen("home");
    let cases: [(&[&str], i32, &[&str]); 8] = [
        (
            &["snippet", "insert", "home", "tabbar", "--parent", "root"],
            2,
            &["\"tab-bar\"", "snippets: app-bar"],
        ),
        (
            &[
                "snippet",
                "insert",
                "home",
                "app-bar",
                "--parent",
                "root",
                "--set",
                "titel=Home",
            ],
            2,
            &[
                "titel",
                "did you mean \"title\"",
                "params: action, leading, platform, title",
            ],
        ),
        (
            &[
                "snippet",
                "insert",
                "home",
                "tab-bar",
                "--parent",
                "root",
                "--set",
                "selected=9",
            ],
            2,
            &["selected", "1 to 4", "items has 4 entries"],
        ),
        (
            &[
                "snippet",
                "insert",
                "home",
                "tab-bar",
                "--parent",
                "root",
                "--set",
                "items=Home,Search",
            ],
            2,
            &["items", "list", "--set 'items=["],
        ),
        (
            &[
                "snippet",
                "insert",
                "home",
                "app-bar",
                "--parent",
                "root",
                "--set",
                "leading=back",
            ],
            2,
            &["leading", "chevron-left"],
        ),
        (
            &["snippet", "insert", "home", "app-bar", "--parent", "nope"],
            2,
            &["nope"],
        ),
        (
            &[
                "snippet", "insert", "missing", "app-bar", "--parent", "root",
            ],
            2,
            &["missing"],
        ),
        (
            &[
                "snippet",
                "insert",
                "home",
                "tab-bar",
                "--parent",
                "root",
                "--set",
                "selected=two",
            ],
            2,
            &["selected", "number", "--set selected=2"],
        ),
    ];
    for (args, exit, needles) in cases {
        let (code, _, stderr) = fail(d.path(), args);
        assert_eq!(code, exit, "{args:?}: {stderr}");
        for needle in needles {
            assert!(
                stderr.contains(needle),
                "{args:?} lacks {needle:?}: {stderr}"
            );
        }
    }
    let (code, _, stderr) = fail(
        d.path(),
        &["snippet", "insert", "home", "app-bar", "--parent", "root"],
    );
    assert_eq!(code, 0, "{stderr}");
    let (code, _, stderr) = fail(
        d.path(),
        &["snippet", "insert", "home", "app-bar", "--parent", "root"],
    );
    assert_eq!(code, 2);
    assert!(stderr.contains("already exists"), "{stderr}");
    assert!(stderr.contains("--id app-bar-2"), "{stderr}");
}

#[test]
fn a_text_node_cannot_be_the_parent() {
    let d = project_with_screen("home");
    let (code, v) = run(
        d.path(),
        &[
            "node", "add", "home", "--parent", "root", "--type", "text", "--id", "label", "--json",
        ],
    );
    assert_eq!(code, 0, "{v}");
    let before = design(d.path());
    let (code, v) = run(
        d.path(),
        &[
            "snippet", "insert", "home", "toast", "--parent", "label", "--json",
        ],
    );
    assert_eq!(code, 2, "{v}");
    assert_eq!(v["error"]["code"], "INVALID_VALUE");
    assert!(v["error"]["hint"].as_str().unwrap().contains("frame"));
    assert_eq!(design(d.path()), before);
}

#[test]
fn parent_may_carry_the_screen_prefix() {
    let d = project_with_screen("home");
    let (code, v) = run(
        d.path(),
        &[
            "snippet",
            "insert",
            "home",
            "toast",
            "--parent",
            "home/root",
            "--json",
        ],
    );
    assert_eq!(code, 0, "{v}");
    let (code, v) = run(
        d.path(),
        &[
            "snippet",
            "insert",
            "home",
            "card",
            "--parent",
            "other/root",
            "--json",
        ],
    );
    assert_eq!(code, 1, "{v}");
}

#[test]
fn projects_with_other_mode_names_get_one_value_and_a_note() {
    let d = project_with_screen("home");
    write_tokens(d.path(), &json!({"$modes": ["day", "night"]}));
    let (code, v) = run(
        d.path(),
        &[
            "snippet",
            "insert",
            "home",
            "search-bar",
            "--parent",
            "root",
            "--json",
        ],
    );
    assert_eq!(code, 0, "{v}");
    let notes = v["data"]["notes"].as_array().unwrap();
    assert!(
        notes[0].as_str().unwrap().contains("day, night"),
        "{notes:?}"
    );
    assert!(notes[0].as_str().unwrap().contains("--mode"));
    let tokens: Value =
        serde_json::from_slice(&std::fs::read(d.path().join("design/tokens.json")).unwrap())
            .unwrap();
    assert_eq!(
        tokens["color"]["surface-container"]["$value"],
        json!("#E9EEF4")
    );
    let (code, v) = run(d.path(), &["validate", "--json"]);
    assert_eq!(code, 0, "{v}");
}

#[test]
fn every_snippet_inserts_into_a_starter_project_and_renders() {
    let d = project_with_screen("s");
    let (code, v) = run(d.path(), &["screen", "add", "waiting", "--json"]);
    assert_eq!(code, 0, "{v}");
    let (code, v) = run(
        d.path(),
        &["node", "set", "waiting/root", "safeArea=top", "--json"],
    );
    assert_eq!(code, 0, "{v}");
    for name in SNIPPETS {
        let screen = match name {
            "skeleton-list" | "spinner" => "waiting",
            _ => "s",
        };
        let (code, v) = run(
            d.path(),
            &[
                "snippet", "insert", screen, name, "--parent", "root", "--json",
            ],
        );
        assert_eq!(code, 0, "{name}: {v}");
        assert_eq!(v["data"]["addedTokens"], json!([]), "{name}: {v}");
    }
    let (code, v) = run(d.path(), &["validate", "--json"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["diagnostics"], json!([]), "{v}");
    for frame in [false, true] {
        let out = d
            .path()
            .join(if frame { "framed.png" } else { "plain.png" });
        let mut args = vec!["render", "s", "--out", out.to_str().unwrap(), "--json"];
        if frame {
            args.push("--frame");
        }
        let (code, v) = run(d.path(), &args);
        assert_eq!(code, 0, "{v}");
        assert!(std::fs::metadata(&out).unwrap().len() > 1000);
    }
}

#[test]
fn every_snippet_inserts_into_every_kit_and_renders() {
    for (kit, device) in [
        (None, "iphone-15"),
        (Some("material3"), "pixel-8"),
        (Some("ios"), "iphone-15"),
    ] {
        let d = tempfile::tempdir().unwrap();
        let mut init = vec!["init", "--json"];
        if let Some(kit) = kit {
            init.extend(["--kit", kit]);
        }
        let (code, v) = run(d.path(), &init);
        assert_eq!(code, 0, "{kit:?}: {v}");
        let (code, v) = run(
            d.path(),
            &["screen", "add", "s", "--device", device, "--json"],
        );
        assert_eq!(code, 0, "{kit:?}: {v}");
        for name in SNIPPETS {
            let (code, v) = run(
                d.path(),
                &["snippet", "insert", "s", name, "--parent", "root", "--json"],
            );
            assert_eq!(code, 0, "{kit:?} {name}: {v}");
            assert_eq!(v["data"]["addedTokens"], json!([]), "{kit:?} {name}: {v}");
        }
        let (code, v) = run(d.path(), &["validate", "--json"]);
        assert_eq!(code, 0, "{kit:?}: {v}");
        let own: Vec<&Value> = v["data"]["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|item| item["code"] != "OFF_SCREEN" && item["code"] != "TEXT_OVERLAP")
            .collect();
        assert!(own.is_empty(), "{kit:?}: {own:?}");
        for mode in ["light", "dark"] {
            let out = d.path().join(format!("{mode}.png"));
            let (code, v) = run(
                d.path(),
                &[
                    "render",
                    "s",
                    "--frame",
                    "--mode",
                    mode,
                    "--out",
                    out.to_str().unwrap(),
                    "--json",
                ],
            );
            assert_eq!(code, 0, "{kit:?} {mode}: {v}");
            assert!(std::fs::metadata(&out).unwrap().len() > 1000);
        }
    }
}

#[test]
fn sheet_snippet_has_a_visible_edge_in_every_kit_and_mode() {
    for kit in [None, Some("material3"), Some("ios")] {
        let d = tempfile::tempdir().unwrap();
        let mut init = vec!["init", "--json"];
        if let Some(kit) = kit {
            init.extend(["--kit", kit]);
        }
        assert_eq!(run(d.path(), &init).0, 0);
        assert_eq!(run(d.path(), &["screen", "add", "s", "--json"]).0, 0);
        let (code, v) = run(
            d.path(),
            &[
                "snippet", "insert", "s", "sheet", "--parent", "root", "--json",
            ],
        );
        assert_eq!(code, 0, "{v}");
        let project = protodactyl_model::Project::load(d.path()).unwrap();
        let screen: Value =
            serde_json::from_slice(&std::fs::read(d.path().join("design/screens/s.json")).unwrap())
                .unwrap();
        let sheet = screen["root"]["children"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["id"] == "sheet")
            .unwrap();
        let strip = |v: &Value| {
            v.as_str()
                .unwrap()
                .trim_matches(|c| c == '{' || c == '}')
                .to_string()
        };
        let fill = strip(&sheet["fill"]);
        assert!(
            sheet["stroke"]["width"].as_f64().unwrap_or(0.0) >= 1.0,
            "{kit:?}"
        );
        let stroke = strip(&sheet["stroke"]["color"]);
        for mode in ["light", "dark"] {
            let sheet_fill = project.tokens.resolve(&fill, Some(mode)).unwrap();
            for screen in ["color.surface", "color.background"] {
                if let Ok(screen_fill) = project.tokens.resolve(screen, Some(mode)) {
                    assert_ne!(sheet_fill, screen_fill, "{kit:?} {mode} vs {screen}");
                }
            }
            let edge = project.tokens.resolve(&stroke, Some(mode)).unwrap();
            assert_ne!(edge, sheet_fill, "{kit:?} {mode} stroke equals fill");
        }
    }
}

#[test]
fn snippet_insert_op_has_an_example_in_the_schema() {
    let d = tempfile::tempdir().unwrap();
    let (code, v) = run(d.path(), &["schema", "op", "snippet.insert", "--json"]);
    assert_eq!(code, 0, "{v}");
    let example = &v["data"]["examples"][0];
    assert_eq!(example["op"], "snippet.insert");
    assert_eq!(example["snippet"], "tab-bar");
}

fn find_box(node: &Value, id: &str) -> Option<Vec<f64>> {
    if node["id"] == id {
        return Some(
            node["box"]
                .as_array()?
                .iter()
                .map(|v| v.as_f64().unwrap())
                .collect(),
        );
    }
    node["children"]
        .as_array()?
        .iter()
        .find_map(|child| find_box(child, id))
}

fn inspect(dir: &Path, screen: &str) -> Value {
    let (code, v) = run(dir, &["inspect", screen, "--format", "json", "--json"]);
    assert_eq!(code, 0, "{v}");
    v["data"].clone()
}

fn project_on(device: &str) -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    run(d.path(), &["init", "--json"]);
    let (code, v) = run(
        d.path(),
        &["screen", "add", "home", "--device", device, "--json"],
    );
    assert_eq!(code, 0, "{v}");
    d
}

#[test]
fn bottom_snippets_sit_at_the_bottom_of_a_blank_screen() {
    for device in ["iphone-15", "pixel-8"] {
        for name in ["tab-bar", "keyboard", "toast", "sheet"] {
            let d = project_on(device);
            let (code, v) = run(
                d.path(),
                &[
                    "snippet", "insert", "home", name, "--parent", "root", "--json",
                ],
            );
            assert_eq!(code, 0, "{v}");
            let data = inspect(d.path(), "home");
            let height = data["height"].as_f64().unwrap();
            let top_inset = data["insets"][0].as_f64().unwrap();
            let b = find_box(&data["root"], name).unwrap();
            assert!(
                b[1] >= top_inset,
                "{device} {name}: {b:?} overlaps the status bar"
            );
            if name == "toast" {
                assert!(
                    b[1] + b[3] < height && b[1] + b[3] > height - 140.0,
                    "{device} {b:?}"
                );
            } else {
                assert_eq!(b[1] + b[3], height, "{device} {name}: {b:?}");
            }
        }
    }
}

#[test]
fn stacked_snippets_share_one_left_edge_and_the_card_shadow_is_not_clipped() {
    let d = project_on("iphone-15");
    for name in [
        "app-bar",
        "large-title",
        "chip-row",
        "list-row",
        "search-bar",
        "text-field",
        "card",
    ] {
        let (code, v) = run(
            d.path(),
            &[
                "snippet", "insert", "home", name, "--parent", "root", "--json",
            ],
        );
        assert_eq!(code, 0, "{name}: {v}");
    }
    let data = inspect(d.path(), "home");
    let width = data["width"].as_f64().unwrap();
    for id in [
        "app-bar-leading-icon",
        "large-title-title",
        "chip-row-chip-1",
        "list-row-leading",
        "search-bar-pill",
        "text-field-label",
        "card-surface",
    ] {
        let b = find_box(&data["root"], id).unwrap();
        assert_eq!(b[0], 16.0, "{id}: {b:?}");
    }
    let card = find_box(&data["root"], "card-surface").unwrap();
    assert!(
        card[0] >= 16.0 && card[0] + card[2] <= width - 16.0,
        "{card:?}"
    );
    let (code, v) = run(d.path(), &["validate", "--json"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["diagnostics"], json!([]));
}

#[test]
fn list_row_takes_an_avatar_instead_of_an_icon() {
    let d = project_on("iphone-15");
    let (code, v) = run(
        d.path(),
        &[
            "snippet",
            "insert",
            "home",
            "status-pad",
            "--parent",
            "root",
            "--json",
        ],
    );
    assert_eq!(code, 0, "{v}");
    let (code, v) = run(
        d.path(),
        &[
            "snippet",
            "insert",
            "home",
            "list-row",
            "--parent",
            "root",
            "--set",
            "avatar=sam-lee",
            "--set",
            "title=Sam Lee",
            "--json",
        ],
    );
    assert_eq!(code, 0, "{v}");
    let data = inspect(d.path(), "home");
    let b = find_box(&data["root"], "list-row-leading").unwrap();
    assert_eq!((b[2], b[3]), (40.0, 40.0));
    assert!(find_box(&data["root"], "list-row-leading-icon").is_none());
    let text = serde_json::to_string(&data).unwrap();
    assert!(text.contains("sam-lee"), "{text}");
    assert!(text.contains("avatar"), "{text}");
    let (code, v) = run(d.path(), &["validate", "--json"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["diagnostics"], json!([]));
    let out = d.path().join("a.png");
    let (code, v) = run(
        d.path(),
        &["render", "home", "--out", out.to_str().unwrap(), "--json"],
    );
    assert_eq!(code, 0, "{v}");
    let (code, v) = run(d.path(), &["snippet", "show", "list-row", "--json"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["params"]["avatar"]["kind"], "text");
}

fn luma(rgba: &[u8], width: u32, x: u32, y: u32) -> f64 {
    let i = ((y * width + x) * 4) as usize;
    0.2126 * f64::from(rgba[i]) + 0.7152 * f64::from(rgba[i + 1]) + 0.0722 * f64::from(rgba[i + 2])
}

#[test]
fn card_snippet_separates_from_the_screen_in_every_kit_and_mode() {
    for kit in [Some("ios"), Some("material3")] {
        let d = tempfile::tempdir().unwrap();
        let mut init = vec!["init", "--json"];
        if let Some(kit) = kit {
            init.extend(["--kit", kit]);
        }
        assert_eq!(run(d.path(), &init).0, 0);
        assert_eq!(run(d.path(), &["screen", "add", "s", "--json"]).0, 0);
        let (code, v) = run(
            d.path(),
            &[
                "snippet", "insert", "s", "card", "--parent", "root", "--json",
            ],
        );
        assert_eq!(code, 0, "{v}");
        let tree = inspect(d.path(), "s");
        let b = find_box(&tree["root"], "card-surface").unwrap();
        for mode in ["light", "dark"] {
            let out = d.path().join(format!("{mode}.png"));
            let (code, v) = run(
                d.path(),
                &[
                    "render",
                    "s",
                    "--scale",
                    "1",
                    "--mode",
                    mode,
                    "--out",
                    out.to_str().unwrap(),
                    "--json",
                ],
            );
            assert_eq!(code, 0, "{v}");
            let image = protodactyl_render::decode_png(&std::fs::read(&out).unwrap()).unwrap();
            let card_x = (b[0] + b[2] - 8.0) as u32;
            let card_y = (b[1] + b[3] - 8.0) as u32;
            let card = luma(&image.rgba, image.width, card_x, card_y);
            let behind = luma(&image.rgba, image.width, image.width / 2, image.height - 4);
            assert!(
                (card - behind).abs() >= 8.0,
                "{kit:?} {mode}: card luma {card:.1} vs screen luma {behind:.1}"
            );
        }
    }
}
