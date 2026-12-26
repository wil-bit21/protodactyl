mod common;

use std::path::Path;

use common::{json_out, protodactyl};
use serde_json::{Value, json};

fn run(dir: &Path, args: &[&str]) -> (i32, Value) {
    let output = protodactyl(dir).args(args).output().unwrap();
    (output.status.code().unwrap(), json_out(&output))
}

fn apply(dir: &Path, ops: &Value) -> (i32, Value) {
    let output = protodactyl(dir)
        .args(["apply", "-", "--json"])
        .write_stdin(ops.to_string())
        .output()
        .unwrap();
    (output.status.code().unwrap(), json_out(&output))
}

fn text(dir: &Path, args: &[&str], stdin: Option<&str>) -> (i32, String, String) {
    let mut command = protodactyl(dir);
    command.args(args);
    if let Some(stdin) = stdin {
        command.write_stdin(stdin.to_string());
    }
    let output = command.output().unwrap();
    (
        output.status.code().unwrap(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

fn scroll_project() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    assert_eq!(run(d.path(), &["init", "--json"]).0, 0);
    let (code, v) = apply(
        d.path(),
        &json!([{
            "op": "screen.add",
            "id": "home",
            "root": {
                "id": "root",
                "type": "frame",
                "layout": {"mode": "column"},
                "size": {"w": "fill", "h": "fill"},
                "children": [{
                    "id": "feed",
                    "type": "frame",
                    "layout": {"mode": "column", "gap": 8},
                    "scroll": {"axis": "y"},
                    "size": {"w": "fill", "h": 300},
                    "children": [
                        {"id": "spacer", "type": "rect", "size": {"w": "fill", "h": 2000}}
                    ]
                }]
            }
        }]),
    );
    assert_eq!(code, 0, "{v}");
    d
}

fn bad_vector(id: &str) -> Value {
    json!({"id": id, "type": "vector", "src": "M 0 0 L zz", "size": {"w": 24, "h": 24}})
}

fn screens_bytes(dir: &Path) -> Vec<u8> {
    std::fs::read(dir.join("design/screens/home.json")).unwrap()
}

fn assert_refused(dir: &Path, ops: Value, node: &str) {
    let before = screens_bytes(dir);
    let (code, v) = apply(dir, &ops);
    assert_eq!(code, 2, "{v}");
    let rendered = v.to_string();
    assert!(rendered.contains(node), "{rendered}");
    assert!(rendered.contains("src"), "{rendered}");
    assert!(rendered.contains("screens/home.json"), "{rendered}");
    assert_eq!(screens_bytes(dir), before);
}

#[test]
fn bad_vector_on_screen_is_refused_at_write_time() {
    let d = scroll_project();
    assert_refused(
        d.path(),
        json!([{"op": "node.add", "screen": "home", "parent": "root", "node": bad_vector("x6")}]),
        "x6",
    );
}

#[test]
fn bad_vector_scrolled_out_of_view_is_refused_at_write_time() {
    let d = scroll_project();
    assert_refused(
        d.path(),
        json!([{"op": "node.add", "screen": "home", "parent": "feed", "node": bad_vector("far")}]),
        "far",
    );
}

#[test]
fn bad_vector_added_by_a_state_override_is_refused_at_write_time() {
    let d = scroll_project();
    assert_eq!(
        apply(
            d.path(),
            &json!([{"op": "state.add", "screen": "home", "state": "busy"}])
        )
        .0,
        0
    );
    assert_refused(
        d.path(),
        json!([{
            "op": "state.override",
            "screen": "home",
            "state": "busy",
            "override": {"op": "add", "target": "root", "node": bad_vector("late")}
        }]),
        "late",
    );
}

fn hand_edit(dir: &Path, edit: impl FnOnce(&mut Value)) {
    let path = dir.join("design/screens/home.json");
    let mut screen: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    edit(&mut screen);
    std::fs::write(path, serde_json::to_vec_pretty(&screen).unwrap()).unwrap();
}

fn diagnostics(dir: &Path) -> Vec<Value> {
    let (code, v) = run(dir, &["validate", "--json"]);
    assert_eq!(code, 2, "{v}");
    v["error"]["details"]["diagnostics"]
        .as_array()
        .unwrap()
        .clone()
}

#[test]
fn validate_reports_vector_path_data_the_renderer_rejects() {
    let cases: [(&str, Value); 4] = [
        ("unparseable", json!("M 0 0 L zz")),
        ("no segments", json!("   ")),
        ("zero area", json!("M 0 0 L 10 0")),
        ("only a move", json!("M 5 5")),
    ];
    for (label, src) in cases {
        let d = scroll_project();
        hand_edit(d.path(), |screen| {
            screen["root"]["children"][0]["children"]
                .as_array_mut()
                .unwrap()
                .push(
                    json!({"id": "far", "type": "vector", "src": src, "size": {"w": 24, "h": 24}}),
                );
        });
        let found = diagnostics(d.path());
        let hit = found
            .iter()
            .find(|x| {
                x["code"] == "INVALID_VALUE" && x["at"].as_str().unwrap_or("").contains("far")
            })
            .unwrap_or_else(|| panic!("{label}: {found:?}"));
        assert_eq!(hit["severity"], "error", "{label}");
        assert!(
            hit["at"].as_str().unwrap().ends_with("far.src"),
            "{label}: {hit}"
        );
        assert!(
            hit["file"].as_str().unwrap().ends_with("screens/home.json"),
            "{label}: {hit}"
        );
        assert!(hit["hint"].as_str().unwrap().len() > 10, "{label}: {hit}");
    }
}

#[test]
fn a_stroked_line_and_a_real_path_are_valid_vectors() {
    let d = scroll_project();
    hand_edit(d.path(), |screen| {
        let children = screen["root"]["children"][0]["children"]
            .as_array_mut()
            .unwrap();
        children.push(json!({
            "id": "line", "type": "vector", "src": "M 0 0 L 10 0",
            "stroke": {"color": "#000000", "width": 2}, "size": {"w": 24, "h": 24}
        }));
        children.push(json!({
            "id": "tri", "type": "vector", "src": "M 0 0 L 10 0 L 5 8 Z",
            "fill": "#000000", "size": {"w": 24, "h": 24}
        }));
    });
    let (code, v) = run(d.path(), &["validate", "--json"]);
    assert_eq!(code, 0, "{v}");
}

#[test]
fn bad_vector_in_a_hand_edited_state_override_is_reported() {
    let d = scroll_project();
    assert_eq!(
        apply(
            d.path(),
            &json!([{"op": "state.add", "screen": "home", "state": "busy"}])
        )
        .0,
        0
    );
    hand_edit(d.path(), |screen| {
        screen["states"]["busy"]["overrides"] = json!([
            {"op": "add", "target": "root", "node": bad_vector("late")}
        ]);
    });
    let found = diagnostics(d.path());
    assert!(
        found.iter().any(
            |x| x["code"] == "INVALID_VALUE" && x["message"].as_str().unwrap().contains("late")
        ),
        "{found:?}"
    );
}

#[test]
fn validate_reports_unknown_icon_and_asset_for_nodes_scrolled_out_of_view() {
    let d = scroll_project();
    hand_edit(d.path(), |screen| {
        let children = screen["root"]["children"][0]["children"]
            .as_array_mut()
            .unwrap();
        children.push(json!({"id": "far-icon", "type": "icon", "src": "shopping-cartt", "size": {"w": 24, "h": 24}}));
        children.push(json!({"id": "far-image", "type": "image", "src": "photos/missing.png", "size": {"w": 24, "h": 24}}));
    });
    let found = diagnostics(d.path());
    for (code, at) in [
        ("UNKNOWN_ICON", "far-icon.src"),
        ("UNKNOWN_ASSET", "far-image.src"),
    ] {
        assert!(
            found
                .iter()
                .any(|x| x["code"] == code && x["at"] == at && x["severity"] == "error"),
            "{code}: {found:?}"
        );
    }
}

#[test]
fn render_failure_on_a_vector_names_the_screen_and_hints_at_validate() {
    let d = scroll_project();
    hand_edit(d.path(), |screen| {
        screen["root"]["children"]
            .as_array_mut()
            .unwrap()
            .push(bad_vector("x6"));
    });
    let (code, _, stderr) = text(d.path(), &["render", "home", "--out", "x.png"], None);
    assert_eq!(code, 2);
    assert!(stderr.contains("x6"), "{stderr}");
    assert!(stderr.contains("home"), "{stderr}");
    assert!(stderr.contains("protodactyl validate"), "{stderr}");
}

fn warning_codes(v: &Value) -> Vec<String> {
    v["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["code"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn bare_number_token_set_warns_that_the_type_was_inferred() {
    let d = tempfile::tempdir().unwrap();
    assert_eq!(run(d.path(), &["init", "--json"]).0, 0);
    let (code, v) = apply(
        d.path(),
        &json!([{"op": "token.set", "path": "type.w", "value": 600}]),
    );
    assert_eq!(code, 0, "{v}");
    let warning = v["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["code"] == "TOKEN_TYPE_INFERRED")
        .unwrap_or_else(|| panic!("{v}"));
    assert_eq!(warning["severity"], "warning");
    let message = warning["message"].as_str().unwrap();
    assert!(
        message.contains("type.w") && message.contains("dimension"),
        "{message}"
    );
    let hint = warning["hint"].as_str().unwrap();
    for word in ["type", "dimension", "number", "fontWeight"] {
        assert!(hint.contains(word), "{hint}");
    }

    let (code, v) = apply(
        d.path(),
        &json!([{"op": "token.set", "path": "type.w", "value": 700}]),
    );
    assert_eq!(code, 0, "{v}");
    assert!(
        !warning_codes(&v).contains(&"TOKEN_TYPE_INFERRED".to_string()),
        "{v}"
    );

    let (code, v) = apply(
        d.path(),
        &json!([
            {"op": "token.set", "path": "weight.bold", "type": "fontWeight", "value": 700},
            {"op": "token.set", "path": "space.page", "type": "dimension", "value": 16},
            {"op": "token.set", "path": "color.x", "value": "#112233"}
        ]),
    );
    assert_eq!(code, 0, "{v}");
    assert!(
        !warning_codes(&v).contains(&"TOKEN_TYPE_INFERRED".to_string()),
        "{v}"
    );
}

#[test]
fn token_set_command_warns_in_text_and_json_and_type_silences_it() {
    let d = tempfile::tempdir().unwrap();
    assert_eq!(run(d.path(), &["init", "--json"]).0, 0);
    let (code, _, stderr) = text(d.path(), &["token", "set", "type.w", "600"], None);
    assert_eq!(code, 0);
    assert!(stderr.contains("TOKEN_TYPE_INFERRED"), "{stderr}");
    assert!(stderr.contains("type.w"), "{stderr}");
    let (code, v) = run(d.path(), &["token", "set", "type.v", "600", "--json"]);
    assert_eq!(code, 0, "{v}");
    assert!(
        warning_codes(&v).contains(&"TOKEN_TYPE_INFERRED".to_string()),
        "{v}"
    );
    let (code, v) = run(
        d.path(),
        &[
            "token",
            "set",
            "type.u",
            "600",
            "--type",
            "fontWeight",
            "--json",
        ],
    );
    assert_eq!(code, 0, "{v}");
    assert!(
        !warning_codes(&v).contains(&"TOKEN_TYPE_INFERRED".to_string()),
        "{v}"
    );
}

#[test]
fn schema_ops_prints_one_line_per_op_and_points_at_schema_op() {
    let d = tempfile::tempdir().unwrap();
    let (code, stdout, _) = text(d.path(), &["schema", "ops"], None);
    assert_eq!(code, 0);
    let names = protodactyl_ops::op::op_names();
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), names.len() + 1, "{stdout}");
    assert!(stdout.len() < 8_000, "{} bytes", stdout.len());
    for (line, name) in lines.iter().zip(&names) {
        assert!(line.starts_with(name), "{line}");
        assert!(line[name.len()..].trim().len() > 10, "{line}");
    }
    assert!(
        lines
            .last()
            .unwrap()
            .contains("protodactyl schema op <name>")
    );
}

#[test]
fn schema_ops_json_is_an_array_of_op_and_summary() {
    let d = tempfile::tempdir().unwrap();
    let (code, v) = run(d.path(), &["schema", "ops", "--json"]);
    assert_eq!(code, 0, "{v}");
    let rows = v["data"].as_array().unwrap();
    let names = protodactyl_ops::op::op_names();
    assert_eq!(rows.len(), names.len());
    for (row, name) in rows.iter().zip(&names) {
        assert_eq!(row["op"], *name);
        assert!(row["summary"].as_str().unwrap().len() > 10, "{row}");
        assert_eq!(row.as_object().unwrap().len(), 2);
    }
}

#[test]
fn schema_ops_full_is_the_complete_json_schema() {
    let d = tempfile::tempdir().unwrap();
    let (code, stdout, _) = text(d.path(), &["schema", "ops", "--full"], None);
    assert_eq!(code, 0);
    assert!(stdout.len() > 60_000, "{} bytes", stdout.len());
    let expected = serde_json::to_string_pretty(&protodactyl_ops::op::ops_schema()).unwrap();
    assert_eq!(stdout.trim_end(), expected);
    let (code, v) = run(d.path(), &["schema", "ops", "--full", "--json"]);
    assert_eq!(code, 0);
    assert!(v["data"]["items"]["oneOf"].as_array().unwrap().len() > 25);
}

fn tag_tree(bad: &str) -> Value {
    json!({
        "id": "root",
        "type": "frame",
        "children": [{
            "id": "info",
            "type": "frame",
            "children": [{
                "id": "tags",
                "type": "frame",
                "children": [
                    {"id": "tag-a", "type": "text", "text": "a"},
                    {"id": "tag-b", "type": "text", "text": "b"},
                    {"id": bad, "type": "text", "text": "c"}
                ]
            }]
        }]
    })
}

fn assert_id_error(dir: &Path, ops: Value, expect_path: &str) {
    let (code, v) = apply(dir, &ops);
    assert_eq!(code, 2, "{v}");
    let error = &v["error"];
    let message = error["message"].as_str().unwrap();
    assert!(message.contains("tag-comfort food"), "{message}");
    assert!(message.contains(expect_path), "{message}");
    assert_eq!(error["details"]["path"], expect_path, "{error}");
    let hint = error["hint"].as_str().unwrap();
    assert!(
        hint.contains("lowercase letters and digits separated by single hyphens"),
        "{hint}"
    );
}

#[test]
fn a_bad_id_nested_in_a_tree_names_its_path_and_the_id_rule() {
    let d = scroll_project();
    assert_id_error(
        d.path(),
        json!([{"op": "screen.add", "id": "other", "root": tag_tree("tag-comfort food")}]),
        "root.info.tags.children[2]",
    );
    assert_id_error(
        d.path(),
        json!([{
            "op": "node.add",
            "screen": "home",
            "parent": "root",
            "node": tag_tree("tag-comfort food")["children"][0]
        }]),
        "node.tags.children[2]",
    );
    assert_id_error(
        d.path(),
        json!([{
            "op": "component.put",
            "component": {"schema": "protodactyl/1", "id": "tagbox", "base": tag_tree("tag-comfort food")}
        }]),
        "component.base.info.tags.children[2]",
    );
    assert_eq!(
        apply(
            d.path(),
            &json!([{"op": "state.add", "screen": "home", "state": "busy"}])
        )
        .0,
        0
    );
    assert_id_error(
        d.path(),
        json!([{
            "op": "state.override",
            "screen": "home",
            "state": "busy",
            "override": {"op": "add", "target": "root", "node": tag_tree("tag-comfort food")}
        }]),
        "override.node.info.tags.children[2]",
    );
    assert_id_error(
        d.path(),
        json!([{
            "op": "state.override",
            "screen": "home",
            "state": "busy",
            "override": {"op": "replace", "target": "feed", "node": tag_tree("tag-comfort food")}
        }]),
        "override.node.info.tags.children[2]",
    );
}

#[test]
fn a_bad_top_level_node_id_names_the_op_field() {
    let d = scroll_project();
    let (code, v) = apply(
        d.path(),
        &json!([{
            "op": "node.add", "screen": "home", "parent": "root",
            "node": {"id": "tag-comfort food", "type": "rect"}
        }]),
    );
    assert_eq!(code, 2, "{v}");
    assert_eq!(v["error"]["details"]["path"], "node");
    assert!(v["error"]["message"].as_str().unwrap().contains("at node"));
}

#[test]
fn write_command_warnings_name_the_file_and_node_like_validate() {
    let d = tempfile::tempdir().unwrap();
    assert_eq!(run(d.path(), &["init", "--kit", "ios", "--json"]).0, 0);
    assert_eq!(run(d.path(), &["screen", "add", "home", "--json"]).0, 0);
    let ops = json!([{
        "op": "node.add", "screen": "home", "parent": "root",
        "node": {"id": "card", "type": "rect", "fill": "#FFFFFF", "size": {"w": 10, "h": 10}}
    }])
    .to_string();
    let (code, _, stderr) = text(d.path(), &["apply", "-"], Some(&ops));
    assert_eq!(code, 0);
    let lines: Vec<&str> = stderr.lines().collect();
    let first = lines
        .iter()
        .position(|l| l.starts_with("warning: RAW_VALUE_HAS_TOKEN: "))
        .unwrap_or_else(|| panic!("{stderr}"));
    assert_eq!(
        lines[first + 1],
        "  at: screens/home.json card.fill",
        "{stderr}"
    );
    assert!(lines[first + 2].starts_with("  hint: "), "{stderr}");
    let (_, stdout, _) = text(d.path(), &["validate"], None);
    assert!(
        stdout.contains("warning RAW_VALUE_HAS_TOKEN screens/home.json card.fill:"),
        "{stdout}"
    );
    let (code, v) = run(
        d.path(),
        &["node", "set", "home/card", "fill=#FFFFFF", "--json"],
    );
    assert_eq!(code, 0, "{v}");
    let w = v["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["code"] == "RAW_VALUE_HAS_TOKEN")
        .unwrap();
    assert_eq!(w["file"], "screens/home.json");
    assert_eq!(w["at"], "card.fill");
    let (_, _, stderr) = text(
        d.path(),
        &["node", "set", "home/card", "fill=#FFFFFF"],
        None,
    );
    assert!(
        stderr.contains("  at: screens/home.json card.fill"),
        "{stderr}"
    );
}

fn guide_all() -> String {
    let (code, stdout, _) = text(
        tempfile::tempdir().unwrap().path(),
        &["guide", "--topic", "all"],
        None,
    );
    assert_eq!(code, 0);
    stdout.replace("\r\n", "\n")
}

fn ops_blocks(guide: &str) -> Vec<Value> {
    let mut blocks = Vec::new();
    let mut rest = guide;
    while let Some(at) = rest.find("```json ops\n") {
        let body = &rest[at + "```json ops\n".len()..];
        let end = body.find("\n```").unwrap();
        blocks.push(serde_json::from_str::<Value>(&body[..end]).unwrap());
        rest = &body[end..];
    }
    blocks
}

#[test]
fn tab_bar_selected_counts_from_one_in_help_and_guide_and_the_example_matches() {
    let d = tempfile::tempdir().unwrap();
    for name in ["tab-bar", "chip-row"] {
        let (code, stdout, _) = text(d.path(), &["snippet", "show", name], None);
        assert_eq!(code, 0);
        assert!(stdout.contains("counting from 1"), "{stdout}");
        assert!(stdout.contains("0 is refused"), "{stdout}");
    }
    let guide = guide_all();
    assert!(guide.contains("`selected` on `tab-bar` and `chip-row` counts from 1, not 0"));
    let mut checked = 0;
    for block in ops_blocks(&guide) {
        for op in block.as_array().unwrap() {
            if op["snippet"] == "tab-bar" && op["params"]["items"].is_array() {
                let items = op["params"]["items"].as_array().unwrap();
                let selected = op["params"]["selected"].as_u64().unwrap() as usize;
                assert_eq!(items[selected - 1]["label"], "Home");
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 1);
    assert!(guide.contains("`\"selected\": 1` on the tab bar is its first tab, Home"));
    let project = tempfile::tempdir().unwrap();
    assert_eq!(run(project.path(), &["init", "--json"]).0, 0);
    assert_eq!(run(project.path(), &["screen", "add", "s", "--json"]).0, 0);
    let (code, _, stderr) = text(
        project.path(),
        &[
            "snippet",
            "insert",
            "s",
            "tab-bar",
            "--parent",
            "root",
            "--set",
            "selected=0",
        ],
        None,
    );
    assert_ne!(code, 0);
    assert!(stderr.contains("1 to 4"), "{stderr}");
}

fn component_project() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    assert_eq!(run(d.path(), &["init", "--json"]).0, 0);
    let component = json!({
        "schema": "protodactyl/1",
        "id": "rest-card",
        "base": {
            "id": "rest-card",
            "type": "frame",
            "layout": {"mode": "column"},
            "children": [
                {"id": "rc-photo", "type": "rect", "size": {"w": 100, "h": 50}},
                {
                    "id": "rc-body",
                    "type": "frame",
                    "layout": {"mode": "row"},
                    "children": [
                        {"id": "rc-title", "type": "text", "text": "Title"},
                        {"id": "rc-heart", "type": "rect", "fill": "#FF0000", "size": {"w": 8, "h": 8}}
                    ]
                }
            ]
        }
    });
    let (code, _, stderr) = text(
        d.path(),
        &["component", "add", "-"],
        Some(&component.to_string()),
    );
    assert_eq!(code, 0, "{stderr}");
    d
}

fn component_file(dir: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(dir.join("design/components/rest-card.json")).unwrap())
        .unwrap()
}

#[test]
fn component_set_addresses_a_node_by_id() {
    let d = component_project();
    let (code, v) = run(
        d.path(),
        &[
            "component",
            "set",
            "rest-card",
            "--node",
            "rc-heart",
            "fill=\"#00FF00\"",
            "size.w=12",
            "--json",
        ],
    );
    assert_eq!(code, 0, "{v}");
    let file = component_file(d.path());
    let heart = &file["base"]["children"][1]["children"][1];
    assert_eq!(heart["fill"], "#00FF00");
    assert_eq!(heart["size"]["w"], 12);
    assert_eq!(file["base"]["children"][1]["children"][0]["text"], "Title");

    let (code, _) = run(
        d.path(),
        &[
            "component",
            "set",
            "rest-card",
            "--node",
            "rest-card",
            "layout.gap=4",
            "--json",
        ],
    );
    assert_eq!(code, 0);
    assert_eq!(component_file(d.path())["base"]["layout"]["gap"], 4);

    let (code, v) = run(
        d.path(),
        &[
            "component",
            "set",
            "rest-card",
            "base.children.1.children.0.text=\"Hello\"",
            "--json",
        ],
    );
    assert_eq!(code, 0, "{v}");
    assert_eq!(
        component_file(d.path())["base"]["children"][1]["children"][0]["text"],
        "Hello"
    );
}

#[test]
fn component_set_node_with_an_unknown_id_lists_the_ids() {
    let d = component_project();
    let before = std::fs::read(d.path().join("design/components/rest-card.json")).unwrap();
    let (code, stdout, stderr) = text(
        d.path(),
        &[
            "component",
            "set",
            "rest-card",
            "--node",
            "rc-hart",
            "fill=\"#00FF00\"",
        ],
        None,
    );
    assert_ne!(code, 0, "{stdout}");
    for id in ["rest-card", "rc-photo", "rc-body", "rc-title", "rc-heart"] {
        assert!(stderr.contains(id), "{stderr}");
    }
    assert!(stderr.contains("rc-heart"), "did you mean: {stderr}");
    assert_eq!(
        std::fs::read(d.path().join("design/components/rest-card.json")).unwrap(),
        before
    );
}

#[test]
fn component_set_help_documents_node() {
    let d = tempfile::tempdir().unwrap();
    let (code, stdout, _) = text(d.path(), &["component", "set", "--help"], None);
    assert_eq!(code, 0);
    assert!(stdout.contains("--node"), "{stdout}");
    assert!(stdout.contains("node id"), "{stdout}");
    let guide = guide_all();
    assert!(guide.contains("component set <id> --node <node-id>"));
}

#[test]
fn render_scale_help_says_what_the_default_is_and_what_scale_1_is_for() {
    let d = tempfile::tempdir().unwrap();
    let (code, stdout, _) = text(d.path(), &["render", "--help"], None);
    assert_eq!(code, 0);
    let line = stdout
        .lines()
        .position(|l| l.contains("--scale"))
        .map(|at| {
            stdout
                .lines()
                .skip(at)
                .take(3)
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap();
    assert!(line.contains("default is the device density"), "{line}");
    assert!(line.contains("--scale 1"), "{line}");
    assert!(line.contains("small"), "{line}");
}

fn errors_section(guide: &str) -> String {
    let at = guide.find("## Common errors").unwrap();
    let rest = &guide[at..];
    match rest[3..].find("\n## ") {
        Some(end) => rest[..end + 3].to_string(),
        None => rest.to_string(),
    }
}

#[test]
fn guide_names_the_commands_that_list_a_components_props_and_variants() {
    let guide = guide_all();
    assert!(
        !guide.contains(
            "`protodactyl schema op node.add` and `protodactyl component show <id>` list"
        )
    );
    assert!(
        guide.contains(
            "`protodactyl schema op node.add` shows only the generic fields of an instance"
        )
    );
    assert!(
        guide
            .contains("`protodactyl component list` lists each component's props and variant axes")
    );
    assert!(guide.contains("`protodactyl component show <id>` prints the whole component"));
    let d = tempfile::tempdir().unwrap();
    assert_eq!(run(d.path(), &["init", "--kit", "ios", "--json"]).0, 0);
    let (_, schema, _) = text(d.path(), &["schema", "op", "node.add"], None);
    assert!(
        !schema.contains("\"filled\""),
        "node.add schema knows no component variants"
    );
    let (code, list, _) = text(d.path(), &["component", "list"], None);
    assert_eq!(code, 0);
    let row = list.lines().find(|l| l.starts_with("button")).unwrap();
    assert!(row.contains("label") && row.contains("kind"), "{row}");
    assert!(
        !row.contains("filled"),
        "list shows axes, not values: {row}"
    );
    let (code, v) = run(d.path(), &["component", "show", "button", "--json"]);
    assert_eq!(code, 0);
    let component = &v["data"]["component"];
    assert!(component["props"]["label"].is_object(), "{component}");
    assert!(
        component["variants"]["kind"]
            .as_array()
            .unwrap()
            .contains(&json!("filled")),
        "{component}"
    );
}

#[test]
fn guide_lists_unknown_icon_as_an_error_not_a_warning() {
    let guide = guide_all();
    let errors = errors_section(&guide);
    let split = errors.find("Warnings do not fail a command").unwrap();
    let (before, after) = errors.split_at(split);
    let line = before
        .lines()
        .find(|l| l.starts_with("- `UNKNOWN_ICON`"))
        .unwrap_or_else(|| panic!("{errors}"));
    assert!(line.contains("error"), "{line}");
    assert!(!after.contains("`UNKNOWN_ICON`"), "{after}");
    assert!(after.contains("`TOKEN_TYPE_INFERRED`"), "{after}");
    let d = scroll_project();
    hand_edit(d.path(), |screen| {
        screen["root"]["children"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id": "bad-icon", "type": "icon", "src": "shopping-cartt"}));
    });
    let found = diagnostics(d.path());
    let hit = found.iter().find(|x| x["code"] == "UNKNOWN_ICON").unwrap();
    assert_eq!(hit["severity"], "error");
}

#[test]
fn guide_says_app_bar_already_pads_the_status_bar() {
    let guide = guide_all();
    assert!(guide.contains("`app-bar` already pads the status bar"));
    assert!(guide.contains("the inset is counted once, not twice"));
    let d = tempfile::tempdir().unwrap();
    assert_eq!(run(d.path(), &["init", "--json"]).0, 0);
    for (screen, pad) in [("alone", false), ("both", true)] {
        let (code, v) = run(
            d.path(),
            &["screen", "add", screen, "--device", "iphone-15", "--json"],
        );
        assert_eq!(code, 0, "{v}");
        let mut names = vec!["app-bar"];
        if pad {
            names.insert(0, "status-pad");
        }
        for name in names {
            let (code, v) = run(
                d.path(),
                &[
                    "snippet", "insert", screen, name, "--parent", "root", "--json",
                ],
            );
            assert_eq!(code, 0, "{v}");
        }
    }
    let boxes = |screen: &str, id: &str| -> Vec<f64> {
        let (code, v) = run(d.path(), &["inspect", screen, "--format", "json", "--json"]);
        assert_eq!(code, 0);
        v["data"]["root"]["children"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == id)
            .unwrap()["box"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n.as_f64().unwrap())
            .collect()
    };
    let alone = boxes("alone", "app-bar");
    let both_bar = boxes("both", "app-bar");
    let both_pad = boxes("both", "status-pad");
    assert_eq!(alone[1], 0.0);
    assert!(
        alone[3] > 56.0,
        "app-bar alone already includes the inset: {alone:?}"
    );
    assert_eq!(both_bar[3], alone[3] - both_pad[3]);
    assert_eq!(both_bar[1], both_pad[3]);
    assert!(both_pad[3] > 0.0);
}

#[test]
fn redo_of_a_creating_write_and_undo_of_screen_rm_say_created() {
    let d = tempfile::tempdir().unwrap();
    assert_eq!(run(d.path(), &["init", "--json"]).0, 0);
    assert_eq!(run(d.path(), &["screen", "add", "x", "--json"]).0, 0);
    let (code, stdout, _) = text(d.path(), &["undo"], None);
    assert_eq!(code, 0);
    assert!(stdout.contains("removed screens/x.json"), "{stdout}");
    let (code, stdout, _) = text(d.path(), &["redo"], None);
    assert_eq!(code, 0);
    assert!(stdout.contains("created screens/x.json"), "{stdout}");
    assert!(!stdout.contains("changed screens/x.json"), "{stdout}");
    assert_eq!(run(d.path(), &["screen", "rm", "x", "--json"]).0, 0);
    let (code, stdout, _) = text(d.path(), &["undo"], None);
    assert_eq!(code, 0);
    assert!(stdout.contains("created screens/x.json"), "{stdout}");
    assert!(!stdout.contains("changed screens/x.json"), "{stdout}");
    let (code, v) = run(d.path(), &["redo", "--json"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["removed"], json!(["screens/x.json"]));
    let (code, v) = run(d.path(), &["undo", "--json"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["changed"], json!(["screens/x.json"]));
    assert_eq!(v["data"]["created"], json!(["screens/x.json"]));

    assert_eq!(
        run(d.path(), &["screen", "set", "x", "name=Edited", "--json"]).0,
        0
    );
    let (_, stdout, _) = text(d.path(), &["undo"], None);
    assert!(stdout.contains("changed screens/x.json"), "{stdout}");
    assert!(!stdout.contains("created"), "{stdout}");
}

#[test]
fn redo_beyond_the_redo_stack_hints_at_what_can_be_redone() {
    let d = tempfile::tempdir().unwrap();
    assert_eq!(run(d.path(), &["init", "--json"]).0, 0);
    assert_eq!(run(d.path(), &["screen", "add", "x", "--json"]).0, 0);
    assert_eq!(run(d.path(), &["undo", "--json"]).0, 0);
    let (code, v) = run(d.path(), &["redo", "--steps", "9", "--json"]);
    assert_eq!(code, 1, "{v}");
    let hint = v["error"]["hint"].as_str().unwrap();
    assert!(hint.contains("redone"), "{hint}");
    assert!(!hint.contains("undone"), "{hint}");
    assert_eq!(run(d.path(), &["redo", "--json"]).0, 0);
    let (code, v) = run(d.path(), &["redo", "--json"]);
    assert_eq!(code, 1);
    assert!(
        v["error"]["hint"].as_str().unwrap().contains("redone"),
        "{v}"
    );
    let (code, v) = run(d.path(), &["undo", "--steps", "9", "--json"]);
    assert_eq!(code, 1);
    assert!(
        v["error"]["hint"].as_str().unwrap().contains("undone"),
        "{v}"
    );
}

#[test]
fn node_add_given_a_json_positional_hints_at_apply() {
    let d = scroll_project();
    let (code, _, stderr) = text(
        d.path(),
        &["node", "add", "home", r#"{"id":"x","type":"rect"}"#],
        None,
    );
    assert_eq!(code, 1);
    assert!(stderr.contains("node add takes --type"), "{stderr}");
    assert!(stderr.contains("--id"), "{stderr}");
    assert!(stderr.contains("--set"), "{stderr}");
    assert!(stderr.contains("apply"), "{stderr}");
    assert!(stderr.contains("node.add"), "{stderr}");
    let (code, _, stderr) = text(d.path(), &["node", "add", "home", "--bogus"], None);
    assert_eq!(code, 1);
    assert!(!stderr.contains("node add takes --type"), "{stderr}");
}
