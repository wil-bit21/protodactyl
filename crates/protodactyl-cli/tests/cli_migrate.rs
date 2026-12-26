mod common;

use common::{copy_dir, copy_fixture, fixture_path, json_out, protodactyl, read_tree};

#[test]
fn migrate_is_noop_on_current_files() {
    let d = copy_fixture("basic");
    let before = read_tree(d.path());
    for args in [
        vec!["migrate", "--json"],
        vec!["migrate", "--dry-run", "--json"],
    ] {
        let o = protodactyl(d.path()).args(args).output().unwrap();
        assert_eq!(o.status.code(), Some(0));
        let v = json_out(&o);
        assert_eq!(v["data"], serde_json::json!({"migrated": [], "notes": []}));
    }
    assert_eq!(read_tree(d.path()), before);
}

#[test]
fn migrate_rejects_unknown_version() {
    let d = copy_fixture("basic");
    let path = d.path().join("design/screens/home.json");
    let mut doc: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    doc["schema"] = serde_json::json!("protodactyl/9");
    std::fs::write(&path, serde_json::to_vec_pretty(&doc).unwrap()).unwrap();
    let before = read_tree(d.path());
    let o = protodactyl(d.path())
        .args(["migrate", "--json"])
        .output()
        .unwrap();
    assert_ne!(o.status.code(), Some(0));
    let v = json_out(&o);
    assert_eq!(v["error"]["code"], "INVALID_VALUE");
    assert_eq!(
        v["error"]["message"],
        "screens/home.json: unknown schema version \"protodactyl/9\"; this protodactyl supports protodactyl/1"
    );
    assert_eq!(read_tree(d.path()), before);
}

#[test]
fn migrate_rejects_missing_schema_except_tokens() {
    let d = copy_fixture("basic");
    let tokens = d.path().join("design/tokens.json");
    let doc: serde_json::Value = serde_json::from_slice(&std::fs::read(&tokens).unwrap()).unwrap();
    assert!(doc.get("schema").is_none());
    protodactyl(d.path())
        .args(["migrate", "--json"])
        .assert()
        .code(0);
    let path = d.path().join("design/components/button.json");
    let mut doc: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    doc.as_object_mut().unwrap().remove("schema");
    std::fs::write(&path, serde_json::to_vec_pretty(&doc).unwrap()).unwrap();
    let o = protodactyl(d.path())
        .args(["migrate", "--json"])
        .output()
        .unwrap();
    assert_ne!(o.status.code(), Some(0));
    let v = json_out(&o);
    assert_eq!(v["error"]["code"], "INVALID_VALUE");
    assert_eq!(
        v["error"]["message"],
        "components/button.json: missing schema field; this protodactyl supports protodactyl/1"
    );
}

fn notes_of(dir: &std::path::Path) -> Vec<serde_json::Value> {
    let o = protodactyl(dir)
        .args(["migrate", "--json"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0));
    json_out(&o)["data"]["notes"].as_array().unwrap().clone()
}

fn count(notes: &[serde_json::Value], node: &str, change: &str) -> usize {
    notes
        .iter()
        .filter(|note| note["node"] == node && note["change"] == change)
        .count()
}

#[test]
fn migrate_reports_m10_layout_changes() {
    let d = copy_fixture("render");
    let before = read_tree(d.path());
    let notes = notes_of(d.path());
    assert_eq!(read_tree(d.path()), before);
    assert_eq!(count(&notes, "squeeze", "fixed-no-shrink"), 1);
    for node in ["abs-left", "abs-right", "abs-center", "tabbar"] {
        assert_eq!(count(&notes, node, "absolute-fill"), 1, "{node}");
    }
    assert_eq!(count(&notes, "tabbar", "anchor-offset"), 1);
    for n in 1..=3 {
        assert_eq!(
            count(&notes, &format!("chip-{n}-label"), "text-min-content"),
            1
        );
    }
    let squeeze = notes
        .iter()
        .find(|note| note["change"] == "fixed-no-shrink" && note["node"] == "squeeze")
        .unwrap();
    assert_eq!(squeeze["file"], "screens/m10-layout.json");
    let detail = squeeze["detail"].as_str().unwrap();
    assert!(detail.starts_with("children now keep their size and overflow by 74 px"));
    assert!(detail.ends_with("; add scroll or clip"));
    let anchor = notes
        .iter()
        .find(|note| note["change"] == "anchor-offset")
        .unwrap();
    assert!(
        anchor["detail"]
            .as_str()
            .unwrap()
            .contains("did you mean y=10?")
    );
    let human = protodactyl(d.path()).args(["migrate"]).output().unwrap();
    assert!(String::from_utf8_lossy(&human.stdout).contains("fixed-no-shrink"));
}

#[test]
fn migrate_reports_partial_instance_size() {
    let d = copy_fixture("basic");
    protodactyl(d.path())
        .args([
            "component",
            "set",
            "button",
            "base.size={\"h\":56}",
            "--json",
        ])
        .assert()
        .code(0);
    protodactyl(d.path())
        .args(["node", "set", "login/submit", "size={\"w\":200}", "--json"])
        .assert()
        .code(0);
    let notes = notes_of(d.path());
    assert_eq!(count(&notes, "submit", "instance-size-merge"), 1);
}

#[test]
fn fixtures_have_no_m10_layout_notes() {
    let mut projects = Vec::new();
    for entry in std::fs::read_dir(fixture_path("")).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if ["render", "large", "large-project"].contains(&name.as_str()) {
            continue;
        }
        if path.join("design/protodactyl.json").is_file() {
            projects.push(path);
        }
    }
    let examples = fixture_path("../examples");
    for entry in std::fs::read_dir(examples).unwrap() {
        let path = entry.unwrap().path();
        if path.join("design/protodactyl.json").is_file() {
            projects.push(path);
        }
    }
    assert!(projects.len() >= 10);
    for project in projects {
        let d = tempfile::tempdir().unwrap();
        copy_dir(&project.join("design"), &d.path().join("design"));
        assert_eq!(
            notes_of(d.path()),
            Vec::<serde_json::Value>::new(),
            "{}",
            project.display()
        );
    }
}

#[test]
fn large_fixtures_only_get_expected_notes() {
    for (name, allowed) in [
        ("large", vec!["fixed-no-shrink"]),
        ("large-project", vec!["fixed-no-shrink", "text-min-content"]),
    ] {
        let d = copy_fixture(name);
        let notes = notes_of(d.path());
        assert!(
            notes.iter().any(|note| note["change"] == "fixed-no-shrink"),
            "{name}"
        );
        assert!(
            notes
                .iter()
                .all(|note| allowed.contains(&note["change"].as_str().unwrap())),
            "{name}"
        );
        if name == "large-project" {
            assert!(count_kind(&notes, "text-min-content") > 0, "{name}");
        }
    }
}

fn note<'a>(notes: &'a [serde_json::Value], node: &str, change: &str) -> &'a str {
    notes
        .iter()
        .find(|item| item["node"] == node && item["change"] == change)
        .unwrap_or_else(|| panic!("no {change} note for {node}"))["detail"]
        .as_str()
        .unwrap()
}

#[test]
fn every_note_kind_states_old_and_new_numbers_and_a_fix() {
    let d = copy_fixture("render");
    let notes = notes_of(d.path());
    let fill = note(&notes, "abs-left", "absolute-fill");
    assert!(fill.contains("396 px"), "{fill}");
    assert!(fill.contains("was 0 px"), "{fill}");
    assert!(fill.contains("set an explicit w"), "{fill}");
    assert!(fill.contains("leave it to fill"), "{fill}");
    let right = note(&notes, "tabbar", "absolute-fill");
    assert!(
        right.contains("412 px") && right.contains("was 0 px"),
        "{right}"
    );
    let squeeze = note(&notes, "squeeze", "fixed-no-shrink");
    assert!(squeeze.contains("overflow by 74 px"), "{squeeze}");
    assert!(squeeze.contains("add scroll or clip"), "{squeeze}");
    assert!(
        squeeze.contains("pad was 39.4 px high, now 54 px"),
        "{squeeze}"
    );
    let chip = note(&notes, "chip-2-label", "text-min-content");
    assert!(chip.contains("longest word (52.6 px)"), "{chip}");
    assert!(
        chip.contains("set a width or let the parent wrap"),
        "{chip}"
    );
    let anchor = note(&notes, "tabbar", "anchor-offset");
    assert!(anchor.starts_with("constraints.v is bottom"), "{anchor}");
    assert!(anchor.contains("did you mean y=10?"), "{anchor}");
    assert!(anchor.contains("position.y (150)"), "{anchor}");
}

#[test]
fn instance_size_merge_suggests_the_field_that_changed_meaning() {
    for (base, over, field) in [
        ("{\"h\":56}", "{\"w\":200}", "\"h\": \"hug\""),
        ("{\"w\":200}", "{\"h\":40}", "\"w\": \"hug\""),
        ("{\"minW\":500}", "{\"h\":40}", "\"minW\""),
    ] {
        let d = copy_fixture("basic");
        protodactyl(d.path())
            .args([
                "component",
                "set",
                "button",
                &format!("base.size={base}"),
                "--json",
            ])
            .assert()
            .code(0);
        protodactyl(d.path())
            .args([
                "node",
                "set",
                "login/submit",
                &format!("size={over}"),
                "--json",
            ])
            .assert()
            .code(0);
        let notes = notes_of(d.path());
        let detail = note(&notes, "submit", "instance-size-merge");
        assert!(detail.contains(field), "{base} {over}: {detail}");
        assert!(
            detail.contains("instance box was ") && detail.contains(" px, now "),
            "{detail}"
        );
        if base == "{\"h\":56}" {
            assert!(detail.contains("was 200x48 px, now 200x56 px"), "{detail}");
        }
        if field.contains("hug") {
            assert!(
                !detail.contains("\"h\": \"hug\"") || base.contains("\"h\""),
                "{detail}"
            );
        }
    }
}

fn add_screen(dir: &std::path::Path, name: &str, doc: serde_json::Value) {
    std::fs::write(
        dir.join(format!("design/screens/{name}.json")),
        serde_json::to_vec_pretty(&doc).unwrap(),
    )
    .unwrap();
}

#[test]
fn short_word_squeezed_by_fixed_siblings_in_an_overflowing_row_gets_a_note() {
    let d = copy_fixture("render");
    add_screen(
        d.path(),
        "fp",
        serde_json::json!({
            "schema": "protodactyl/1", "id": "fp", "device": "pixel-8",
            "root": {"id": "root", "type": "frame", "layout": {"mode": "column"},
                "size": {"w": "fill", "h": "fill"},
                "children": [{"id": "fp-row", "type": "frame", "layout": {"mode": "row"},
                    "size": {"w": 200, "h": 30},
                    "children": [
                        {"id": "fp-a", "type": "frame", "size": {"w": 100, "h": 20}},
                        {"id": "fp-b", "type": "frame", "size": {"w": 100, "h": 20}},
                        {"id": "fp-c", "type": "frame", "size": {"w": 100, "h": 20}},
                        {"id": "hi", "type": "text", "text": "hi"}
                    ]}]}
        }),
    );
    let notes = notes_of(d.path());
    assert_eq!(count(&notes, "hi", "text-min-content"), 1);
    assert_eq!(count(&notes, "fp-row", "fixed-no-shrink"), 1);
    assert_eq!(count(&notes, "chip-1-label", "text-min-content"), 1);
}

#[test]
fn migrate_fails_when_the_project_cannot_load() {
    let d = copy_fixture("render");
    add_screen(
        d.path(),
        "broken",
        serde_json::json!({"schema": "protodactyl/1", "id": "broken", "bogus": true,
            "root": {"id": "root", "type": "frame"}}),
    );
    let o = protodactyl(d.path())
        .args(["migrate", "--json"])
        .output()
        .unwrap();
    assert_ne!(o.status.code(), Some(0));
    let v = json_out(&o);
    assert_eq!(v["ok"], false);
    assert!(v["error"]["code"].is_string());
}

#[test]
fn text_output_caps_notes_per_kind_and_json_stays_complete() {
    let d = copy_fixture("large-project");
    let notes = notes_of(d.path());
    let total = count_kind(&notes, "fixed-no-shrink");
    assert!(total > 10, "{total}");
    let o = protodactyl(d.path()).args(["migrate"]).output().unwrap();
    assert_eq!(o.status.code(), Some(0));
    let text = String::from_utf8_lossy(&o.stdout).to_string();
    let shown = text
        .lines()
        .filter(|line| line.contains(": fixed-no-shrink: "))
        .count();
    assert_eq!(shown, 10);
    let more = format!(
        "and {} more fixed-no-shrink notes; use --json to list all",
        total - 10
    );
    assert!(text.contains(&more), "{text}");
}

fn count_kind(notes: &[serde_json::Value], change: &str) -> usize {
    notes.iter().filter(|note| note["change"] == change).count()
}

#[test]
fn scroll_containers_get_no_fixed_no_shrink_note() {
    let d = copy_fixture("render");
    let notes = notes_of(d.path());
    assert!(
        notes
            .iter()
            .all(|note| note["file"] != "screens/m10-scroll.json"),
        "{notes:?}"
    );
}

#[test]
fn nodes_whose_box_did_not_change_get_no_note() {
    let d = copy_fixture("render");
    let word = |id: &str, text: &str| serde_json::json!({"id": id, "type": "text", "text": text});
    add_screen(
        d.path(),
        "probes",
        serde_json::json!({
            "schema": "protodactyl/1", "id": "probes", "device": "pixel-8",
            "root": {"id": "root", "type": "frame", "layout": {"mode": "column"},
                "size": {"w": "fill", "h": "fill"},
                "children": [
                    {"id": "col", "type": "frame", "layout": {"mode": "column"},
                        "size": {"w": 200, "h": 60},
                        "children": [word("ta1", "Alpha"), word("ta2", "Bravo"), word("ta3", "Delta"), word("ta4", "Gamma")]},
                    {"id": "scol", "type": "frame", "layout": {"mode": "column"},
                        "scroll": {"axis": "y"}, "size": {"w": "fill", "h": 100},
                        "children": [word("sa1", "Alpha"), word("sa2", "Bravo"), word("sa3", "Delta"),
                            word("sa4", "Gamma"), word("sa5", "Sigma"), word("sa6", "Omega")]},
                    {"id": "srow", "type": "frame", "layout": {"mode": "row"},
                        "scroll": {"axis": "x"}, "size": {"w": 80, "h": 30},
                        "children": [
                            {"id": "sr-box", "type": "frame", "size": {"w": 200, "h": 20}},
                            word("sr-hello", "Hello")]},
                    {"id": "same", "type": "frame", "layout": {"mode": "none"},
                        "size": {"w": 200, "h": 100},
                        "children": [{"id": "same-fill", "type": "frame",
                            "position": {"x": 0, "y": 0}, "size": {"w": "fill", "h": 20},
                            "children": [{"id": "same-inner", "type": "frame", "size": {"w": 200, "h": 20}}]}]}
                ]}
        }),
    );
    let notes = notes_of(d.path());
    let probes: Vec<_> = notes
        .iter()
        .filter(|note| note["file"] == "screens/probes.json")
        .collect();
    assert!(probes.is_empty(), "{probes:?}");
}

#[test]
fn instance_size_merge_is_skipped_when_the_box_is_the_same() {
    let d = copy_fixture("basic");
    protodactyl(d.path())
        .args([
            "component",
            "set",
            "button",
            "base.size={\"h\":48}",
            "--json",
        ])
        .assert()
        .code(0);
    protodactyl(d.path())
        .args(["node", "set", "login/submit", "size={\"w\":200}", "--json"])
        .assert()
        .code(0);
    let notes = notes_of(d.path());
    assert_eq!(
        count(&notes, "submit", "instance-size-merge"),
        0,
        "{notes:?}"
    );
}
