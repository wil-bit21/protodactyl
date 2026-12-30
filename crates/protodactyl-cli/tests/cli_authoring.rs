mod common;

use common::{copy_fixture, json_out, protodactyl};

fn read(d: &tempfile::TempDir, rel: &str) -> Vec<u8> {
    std::fs::read(d.path().join("design").join(rel)).unwrap()
}

#[test]
fn node_add_set_and_show() {
    let d = copy_fixture("basic");
    protodactyl(d.path())
        .args([
            "node",
            "add",
            "home",
            "--parent",
            "root",
            "--type",
            "text",
            "--id",
            "subtitle",
            "--set",
            "text=Today",
            "--set",
            "style={type.body}",
            "--json",
        ])
        .assert()
        .code(0);
    protodactyl(d.path())
        .args([
            "node",
            "set",
            "home/subtitle",
            "fill={color.on-surface}",
            "--json",
        ])
        .assert()
        .code(0);
    let v = json_out(
        &protodactyl(d.path())
            .args(["screen", "show", "home", "--json"])
            .output()
            .unwrap(),
    );
    let kids = v["data"]["screen"]["root"]["children"].as_array().unwrap();
    assert_eq!(kids.last().unwrap()["text"], "Today");
    assert_eq!(v["data"]["rev"].as_str().unwrap().len(), 12);
}

#[test]
fn typo_in_set_suggests_field() {
    let d = copy_fixture("basic");
    let o = protodactyl(d.path())
        .args(["node", "set", "login/root", "layot.gap=8", "--json"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2));
    let v = json_out(&o);
    assert_eq!(v["error"]["code"], "INVALID_PROPERTY");
    assert!(v["error"]["hint"].as_str().unwrap().contains("layout"));
}

#[test]
fn apply_is_atomic() {
    let d = copy_fixture("basic");
    let before = read(&d, "screens/home.json");
    let ops = r#"[{"op":"node.set","screen":"home","id":"greeting","set":{"text":"Yo"}},{"op":"node.rm","screen":"home","id":"ghost","cascade":false}]"#;
    let o = protodactyl(d.path())
        .args(["apply", "-", "--json"])
        .write_stdin(ops)
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2));
    assert_eq!(json_out(&o)["error"]["details"]["opIndex"], 1);
    assert_eq!(read(&d, "screens/home.json"), before);
}

#[test]
fn invalid_result_is_not_written() {
    let d = copy_fixture("basic");
    let before = read(&d, "screens/home.json");
    let o = protodactyl(d.path())
        .args([
            "node",
            "set",
            "home/greeting",
            "fill={color.nope}",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2));
    let v = json_out(&o);
    assert_eq!(v["error"]["code"], "VALIDATION_FAILED");
    assert!(
        !v["error"]["details"]["diagnostics"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(read(&d, "screens/home.json"), before);
}

#[test]
fn invalid_result_is_rejected_even_on_dry_run() {
    let d = copy_fixture("basic");
    let o = protodactyl(d.path())
        .args([
            "node",
            "set",
            "home/greeting",
            "fill={color.nope}",
            "--dry-run",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2));
    assert_eq!(json_out(&o)["error"]["code"], "VALIDATION_FAILED");
}

#[test]
fn dry_run_returns_diff_only() {
    let d = copy_fixture("basic");
    let before = read(&d, "screens/home.json");
    let v = json_out(
        &protodactyl(d.path())
            .args([
                "node",
                "set",
                "home/greeting",
                "text=Hey",
                "--dry-run",
                "--json",
            ])
            .output()
            .unwrap(),
    );
    assert!(
        v["data"]["diff"]
            .as_str()
            .unwrap()
            .contains("+        \"text\": \"Hey\"")
    );
    assert_eq!(read(&d, "screens/home.json"), before);
}

#[test]
fn stale_rev_is_exit_5() {
    let d = copy_fixture("basic");
    let o = protodactyl(d.path())
        .args([
            "node",
            "set",
            "home/greeting",
            "text=Hey",
            "--expect-rev",
            "000000000000",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(5));
    assert_eq!(json_out(&o)["error"]["code"], "REV_CONFLICT");
}

#[test]
fn rm_referenced_node_lists_references() {
    let d = copy_fixture("basic");
    let o = protodactyl(d.path())
        .args(["node", "rm", "login/submit", "--json"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2));
    assert!(
        json_out(&o)["error"]["details"]["references"]
            .to_string()
            .contains("flows.json")
    );
    protodactyl(d.path())
        .args(["node", "rm", "login/submit", "--cascade", "--json"])
        .assert()
        .code(0);
}

#[test]
fn token_set_and_list() {
    let d = copy_fixture("basic");
    protodactyl(d.path())
        .args(["token", "set", "color.accent", "#F97316", "--json"])
        .assert()
        .code(0);
    let v = json_out(
        &protodactyl(d.path())
            .args(["token", "list", "--mode", "dark", "--json"])
            .output()
            .unwrap(),
    );
    assert!(
        v["data"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["path"] == "color.accent" && t["resolved"] == "#F97316")
    );
    let primary = v["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["path"] == "color.primary")
        .unwrap();
    assert_eq!(primary["value"]["light"], "#2563EB");
    assert_eq!(primary["resolved"], "#60A5FA");
    assert_eq!(primary["type"], "color");
}

#[test]
fn state_override_merges_by_target() {
    let d = copy_fixture("basic");
    protodactyl(d.path())
        .args(["state", "add", "home", "busy", "--json"])
        .assert()
        .code(0);
    protodactyl(d.path())
        .args([
            "state",
            "override",
            "home",
            "busy",
            "greeting",
            "text=Wait",
            "--json",
        ])
        .assert()
        .code(0);
    protodactyl(d.path())
        .args([
            "state",
            "override",
            "home",
            "busy",
            "greeting",
            "visible=true",
            "text=Hold",
            "--json",
        ])
        .assert()
        .code(0);
    let v = json_out(
        &protodactyl(d.path())
            .args(["screen", "show", "home", "--json"])
            .output()
            .unwrap(),
    );
    let overrides = v["data"]["screen"]["states"]["busy"]["overrides"]
        .as_array()
        .unwrap();
    assert_eq!(overrides.len(), 1);
    assert_eq!(overrides[0]["target"], "greeting");
    assert_eq!(overrides[0]["set"]["text"], "Hold");
    assert_eq!(overrides[0]["set"]["visible"], true);
}

#[test]
fn screen_rename_uses_file_scoped_expect_rev() {
    let d = copy_fixture("basic");
    let o = protodactyl(d.path())
        .args([
            "screen",
            "rename",
            "home",
            "dashboard",
            "--expect-rev",
            "000000000000",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(5));
    assert_eq!(
        json_out(&o)["error"]["details"]["path"],
        "screens/home.json"
    );
    let shown = json_out(
        &protodactyl(d.path())
            .args(["screen", "show", "home", "--json"])
            .output()
            .unwrap(),
    );
    let rev = shown["data"]["rev"].as_str().unwrap().to_string();
    protodactyl(d.path())
        .args([
            "screen",
            "rename",
            "home",
            "dashboard",
            "--expect-rev",
            &rev,
            "--json",
        ])
        .assert()
        .code(0);
    assert!(d.path().join("design/screens/dashboard.json").exists());
    assert!(!d.path().join("design/screens/home.json").exists());
}

#[test]
fn apply_reads_a_file_path() {
    let d = copy_fixture("basic");
    let file = d.path().join("ops.json");
    std::fs::write(
        &file,
        r#"[{"op":"node.set","screen":"home","id":"greeting","set":{"text":"From file"}}]"#,
    )
    .unwrap();
    protodactyl(d.path())
        .args(["apply", file.to_str().unwrap(), "--json"])
        .assert()
        .code(0);
    assert!(
        String::from_utf8(read(&d, "screens/home.json"))
            .unwrap()
            .contains("From file")
    );
}

#[test]
fn apply_reports_the_failing_op_index_for_bad_op_shape() {
    let d = copy_fixture("basic");
    let ops = r#"[{"op":"flow.start","screen":"home"},{"op":"nope"}]"#;
    let o = protodactyl(d.path())
        .args(["apply", "-", "--json"])
        .write_stdin(ops)
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2));
    let v = json_out(&o);
    assert_eq!(v["error"]["code"], "INVALID_VALUE");
    assert_eq!(v["error"]["details"]["opIndex"], 1);
}

#[test]
fn device_list_marks_sources() {
    let d = copy_fixture("basic");
    let v = json_out(
        &protodactyl(d.path())
            .args(["device", "list", "--json"])
            .output()
            .unwrap(),
    );
    let devices = v["data"].as_array().unwrap();
    let first_project = devices
        .iter()
        .position(|x| x["source"] == "project")
        .unwrap();
    assert!(
        devices[..first_project]
            .iter()
            .all(|x| x["source"] == "builtin")
    );
    assert!(
        devices[first_project..]
            .iter()
            .all(|x| x["source"] == "project")
    );
    assert!(
        devices
            .iter()
            .any(|x| x["id"] == "pixel-8" && x["source"] == "builtin")
    );
    assert_eq!(devices[first_project]["id"], "acme-tablet");
}

#[test]
fn node_set_without_a_node_is_usage() {
    let d = copy_fixture("basic");
    let o = protodactyl(d.path())
        .args(["node", "set", "home", "text=Hi", "--json"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1));
    let v = json_out(&o);
    assert_eq!(v["error"]["code"], "USAGE");
    assert!(v["error"]["hint"].as_str().unwrap().contains("screen/node"));
}

#[test]
fn pair_without_equals_is_usage() {
    let d = copy_fixture("basic");
    let o = protodactyl(d.path())
        .args(["node", "set", "home/greeting", "text", "--json"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1));
}

#[test]
fn bad_node_type_lists_valid_types() {
    let d = copy_fixture("basic");
    let o = protodactyl(d.path())
        .args([
            "node", "add", "home", "--parent", "root", "--type", "blob", "--id", "x", "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2));
    let v = json_out(&o);
    assert_eq!(v["error"]["code"], "INVALID_VALUE");
    assert!(v["error"]["hint"].as_str().unwrap().contains("frame"));
}

#[test]
fn flow_link_with_transition_and_bad_transition() {
    let d = copy_fixture("basic");
    protodactyl(d.path())
        .args([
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
            "slide:300",
            "--json",
        ])
        .assert()
        .code(0);
    let flows = json_out(
        &protodactyl(d.path())
            .args(["flow", "list", "--json"])
            .output()
            .unwrap(),
    );
    assert!(flows["data"]["links"].to_string().contains("slide"));
    let o = protodactyl(d.path())
        .args([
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
            "slide:fast",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1));
}

#[test]
fn component_add_from_stdin_and_show() {
    let d = copy_fixture("basic");
    let shown = json_out(
        &protodactyl(d.path())
            .args(["component", "show", "button", "--json"])
            .output()
            .unwrap(),
    );
    let mut component = shown["data"]["component"].clone();
    assert_eq!(shown["data"]["rev"].as_str().unwrap().len(), 12);
    component["id"] = "chip".into();
    component["variantRules"] = serde_json::json!([]);
    protodactyl(d.path())
        .args(["component", "add", "-", "--json"])
        .write_stdin(component.to_string())
        .assert()
        .code(0);
    assert!(d.path().join("design/components/chip.json").exists());
    let bad = protodactyl(d.path())
        .args(["component", "add", "-", "--json"])
        .write_stdin("{nope")
        .output()
        .unwrap();
    assert_eq!(bad.status.code(), Some(2));
}

#[test]
fn human_write_prints_one_line_per_file() {
    let d = copy_fixture("basic");
    let o = protodactyl(d.path())
        .args(["node", "set", "home/greeting", "text=Hey"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0));
    let text = String::from_utf8(o.stdout).unwrap();
    assert!(text.starts_with("wrote screens/home.json (rev "));
    assert_eq!(text.lines().count(), 1);
}

#[test]
fn screen_list_and_annotations() {
    let d = copy_fixture("basic");
    protodactyl(d.path())
        .args(["annotation", "add", "home/greeting", "check copy", "--json"])
        .assert()
        .code(0);
    protodactyl(d.path())
        .args(["annotation", "rm", "home/greeting", "--json"])
        .assert()
        .code(0);
    let v = json_out(
        &protodactyl(d.path())
            .args(["screen", "list", "--json"])
            .output()
            .unwrap(),
    );
    let screens = v["data"].as_array().unwrap();
    assert!(
        screens
            .iter()
            .any(|s| s["id"] == "home" && s["device"] == "pixel-8")
    );
}

#[test]
fn dry_run_checks_expect_rev() {
    let d = copy_fixture("basic");
    let before = read(&d, "screens/home.json");
    let o = protodactyl(d.path())
        .args([
            "node",
            "set",
            "home/greeting",
            "text=Hey",
            "--dry-run",
            "--expect-rev",
            "000000000000",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(5));
    assert_eq!(json_out(&o)["error"]["code"], "REV_CONFLICT");
    let rev = protodactyl_rev(&before);
    let v = json_out(
        &protodactyl(d.path())
            .args([
                "node",
                "set",
                "home/greeting",
                "text=Hey",
                "--dry-run",
                "--expect-rev",
                &rev,
                "--json",
            ])
            .output()
            .unwrap(),
    );
    assert_eq!(v["ok"], true);
    assert!(v["data"]["diff"].as_str().unwrap().contains("Hey"));
    assert_eq!(read(&d, "screens/home.json"), before);
}

fn protodactyl_rev(bytes: &[u8]) -> String {
    protodactyl_model::rev(bytes)
}

#[test]
fn multi_segment_node_address_is_usage() {
    let d = copy_fixture("basic");
    let o = protodactyl(d.path())
        .args(["node", "set", "home/root.greeting", "text=Hi", "--json"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1));
    let v = json_out(&o);
    assert_eq!(v["error"]["code"], "USAGE");
    assert!(
        v["error"]["hint"]
            .as_str()
            .unwrap()
            .contains("unique per screen")
    );
}

#[test]
fn apply_dry_run_returns_diff_and_writes_nothing() {
    let d = copy_fixture("basic");
    let before = read(&d, "screens/home.json");
    let ops = r#"[{"op":"node.set","screen":"home","id":"greeting","set":{"text":"Yo"}}]"#;
    let v = json_out(
        &protodactyl(d.path())
            .args(["apply", "-", "--dry-run", "--json"])
            .write_stdin(ops)
            .output()
            .unwrap(),
    );
    assert!(v["data"]["diff"].as_str().unwrap().contains("Yo"));
    assert_eq!(read(&d, "screens/home.json"), before);
}

#[test]
fn node_mv_dup_and_token_rm() {
    let d = copy_fixture("basic");
    protodactyl(d.path())
        .args([
            "node", "add", "home", "--parent", "root", "--type", "frame", "--id", "box", "--json",
        ])
        .assert()
        .code(0);
    protodactyl(d.path())
        .args([
            "node",
            "mv",
            "home/greeting",
            "--parent",
            "box",
            "--index",
            "0",
            "--json",
        ])
        .assert()
        .code(0);
    protodactyl(d.path())
        .args(["node", "dup", "home/box", "box-copy", "--json"])
        .assert()
        .code(0);
    let v = json_out(
        &protodactyl(d.path())
            .args(["screen", "show", "home", "--json"])
            .output()
            .unwrap(),
    );
    let kids = v["data"]["screen"]["root"]["children"].as_array().unwrap();
    assert_eq!(kids.len(), 2);
    assert_eq!(kids[0]["id"], "box");
    assert_eq!(kids[0]["children"][0]["id"], "greeting");
    assert_eq!(kids[1]["id"], "box-copy");
    protodactyl(d.path())
        .args(["token", "set", "color.accent", "#F97316", "--json"])
        .assert()
        .code(0);
    protodactyl(d.path())
        .args(["token", "rm", "color.accent", "--json"])
        .assert()
        .code(0);
    let list = json_out(
        &protodactyl(d.path())
            .args(["token", "list", "--json"])
            .output()
            .unwrap(),
    );
    assert!(
        !list["data"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["path"] == "color.accent")
    );
}

#[test]
fn token_list_resolved_is_null_for_a_broken_alias() {
    let d = copy_fixture("basic");
    let path = d.path().join("design/tokens.json");
    let mut tokens: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    tokens["color"]["broken"] = serde_json::json!({"$type": "color", "$value": "{color.missing}"});
    std::fs::write(&path, tokens.to_string()).unwrap();
    let v = json_out(
        &protodactyl(d.path())
            .args(["token", "list", "--json"])
            .output()
            .unwrap(),
    );
    let broken = v["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["path"] == "color.broken")
        .unwrap();
    assert_eq!(broken["value"], "{color.missing}");
    assert!(broken["resolved"].is_null());
}

#[test]
fn screen_set_writes_mode_and_notes() {
    let d = copy_fixture("basic");
    protodactyl(d.path())
        .args([
            "screen",
            "set",
            "home",
            "mode=dark",
            "notes=Landing page",
            "--json",
        ])
        .assert()
        .code(0);
    let v = json_out(
        &protodactyl(d.path())
            .args(["screen", "show", "home", "--json"])
            .output()
            .unwrap(),
    );
    assert_eq!(v["data"]["screen"]["mode"], "dark");
    assert_eq!(v["data"]["screen"]["notes"], "Landing page");
    let o = protodactyl(d.path())
        .args(["screen", "set", "home", "root.fill=x", "--json"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2));
    assert_eq!(json_out(&o)["error"]["code"], "INVALID_VALUE");
}

#[test]
fn validate_project_rev_satisfies_apply_expect_rev() {
    let d = copy_fixture("basic");
    let v = json_out(
        &protodactyl(d.path())
            .args(["validate", "--json"])
            .output()
            .unwrap(),
    );
    let rev = v["data"]["projectRev"].as_str().unwrap().to_string();
    assert_eq!(rev.len(), 12);
    let shown = json_out(
        &protodactyl(d.path())
            .args(["screen", "show", "home", "--json"])
            .output()
            .unwrap(),
    );
    assert_eq!(shown["data"]["projectRev"], rev.as_str());
    let component = json_out(
        &protodactyl(d.path())
            .args(["component", "show", "button", "--json"])
            .output()
            .unwrap(),
    );
    assert_eq!(component["data"]["projectRev"], rev.as_str());
    let ops = r#"[{"op":"node.set","screen":"home","id":"greeting","set":{"text":"Yo"}}]"#;
    protodactyl(d.path())
        .args(["apply", "-", "--json", "--expect-rev", &rev])
        .write_stdin(ops)
        .assert()
        .code(0);
    let o = protodactyl(d.path())
        .args(["apply", "-", "--json", "--expect-rev", &rev])
        .write_stdin(ops)
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(5));
    let v = json_out(&o);
    assert_eq!(v["error"]["code"], "REV_CONFLICT");
    assert!(
        v["error"]["hint"]
            .as_str()
            .unwrap()
            .contains("protodactyl validate --json")
    );
}

#[test]
fn token_set_keeps_dtcg_metadata_and_malformed_tokens_name_the_file() {
    let d = copy_fixture("basic");
    let path = d.path().join("design/tokens.json");
    let mut tokens: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    tokens["color"]["$description"] = "brand colors".into();
    tokens["color"]["primary"]["$description"] = "main brand color".into();
    tokens["color"]["primary"]["$extensions"] = serde_json::json!({"org.example": {"id": 7}});
    std::fs::write(&path, serde_json::to_vec_pretty(&tokens).unwrap()).unwrap();
    protodactyl(d.path())
        .args(["token", "set", "space.xl", "32", "--json"])
        .assert()
        .code(0);
    let after: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(after["color"]["$description"], "brand colors");
    assert_eq!(
        after["color"]["primary"]["$description"],
        "main brand color"
    );
    assert_eq!(
        after["color"]["primary"]["$extensions"]["org.example"]["id"],
        7
    );
    std::fs::write(&path, r#"{"$modes": ["light"], "color": {"x": 5}}"#).unwrap();
    let o = protodactyl(d.path())
        .args(["validate", "--json"])
        .output()
        .unwrap();
    let v = json_out(&o);
    assert!(
        v["error"]["message"]
            .as_str()
            .unwrap()
            .contains("tokens.json")
    );
}

#[test]
fn state_rm_cascade_flag_removes_references() {
    let d = copy_fixture("basic");
    protodactyl(d.path())
        .args([
            "flow",
            "link",
            "home/greeting",
            "--on",
            "tap",
            "--action",
            "navigate",
            "--to",
            "login@loading",
            "--json",
        ])
        .assert()
        .code(0);
    let o = protodactyl(d.path())
        .args(["state", "rm", "login", "loading", "--json"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2));
    assert_eq!(json_out(&o)["error"]["code"], "REFERENCED");
    protodactyl(d.path())
        .args(["state", "rm", "login", "loading", "--cascade", "--json"])
        .assert()
        .code(0);
}

#[test]
fn pre_existing_errors_do_not_block_unrelated_writes() {
    let d = copy_fixture("basic");
    let path = d.path().join("design/protodactyl.json");
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    manifest["fonts"] =
        serde_json::json!([{"family": "Inter", "files": ["assets/fonts/missing.ttf"]}]);
    std::fs::write(&path, serde_json::to_vec_pretty(&manifest).unwrap()).unwrap();
    let o = protodactyl(d.path())
        .args(["node", "set", "home/greeting", "text=Hi", "--json"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0));
    let v = json_out(&o);
    let warnings = v["warnings"].as_array().unwrap();
    assert!(
        warnings
            .iter()
            .any(|w| w["code"] == "MISSING_FONT" && w["severity"] == "error")
    );
    let o = protodactyl(d.path())
        .args([
            "node",
            "set",
            "home/greeting",
            "fill={color.nope}",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2));
    let v = json_out(&o);
    assert_eq!(v["error"]["code"], "VALIDATION_FAILED");
    assert_eq!(
        v["error"]["message"],
        "change rejected: it would add 1 validation error(s)"
    );
}

#[test]
fn stale_and_invalid_change_reports_rev_conflict() {
    let d = copy_fixture("basic");
    let o = protodactyl(d.path())
        .args([
            "node",
            "set",
            "home/greeting",
            "fill={color.nope}",
            "--expect-rev",
            "000000000000",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(5));
    assert_eq!(json_out(&o)["error"]["code"], "REV_CONFLICT");
}

#[test]
fn missing_input_file_is_a_usage_error_naming_the_path() {
    let d = copy_fixture("basic");
    let cases: [&[&str]; 3] = [
        &["apply", "nope.json"],
        &["component", "add", "nope.json"],
        &["device", "add", "nope.json"],
    ];
    for args in cases {
        let o = protodactyl(d.path())
            .args(args)
            .arg("--json")
            .output()
            .unwrap();
        assert_eq!(o.status.code(), Some(1), "{args:?}");
        let v = json_out(&o);
        assert_eq!(v["error"]["code"], "USAGE");
        assert!(
            v["error"]["message"]
                .as_str()
                .unwrap()
                .contains("nope.json")
        );
    }
}

#[test]
fn token_rename_rewrites_references_and_reports_count() {
    let d = copy_fixture("token-refs");
    let out = json_out(
        &protodactyl(d.path())
            .args(["token", "rename", "color.primary", "color.brand", "--json"])
            .assert()
            .code(0)
            .get_output()
            .clone(),
    );
    assert_eq!(out["data"]["from"], "color.primary");
    assert_eq!(out["data"]["to"], "color.brand");
    assert_eq!(out["data"]["references"], 5);
    for rel in ["tokens.json", "screens/home.json", "components/button.json"] {
        let text = String::from_utf8(read(&d, rel)).unwrap();
        assert!(!text.contains("{color.primary}"), "{rel}");
    }
    protodactyl(d.path())
        .args(["validate", "--json"])
        .assert()
        .code(0);
    protodactyl(d.path())
        .args(["token", "rename", "color.brand", "color.surface", "--json"])
        .assert()
        .code(2);
}

#[test]
fn token_rename_emptying_a_group_drops_it_in_the_file() {
    let d = copy_fixture("token-refs");
    protodactyl(d.path())
        .args(["token", "rename", "radius.md", "shape.round", "--json"])
        .assert()
        .code(0);
    let tokens: serde_json::Value = serde_json::from_slice(&read(&d, "tokens.json")).unwrap();
    assert!(tokens.get("radius").is_none());
    assert!(tokens["shape"]["round"].is_object());
    protodactyl(d.path())
        .args(["token", "rename", "color", "paint", "--json"])
        .assert()
        .code(2);
}

#[test]
fn node_mv_accepts_screen_prefixed_parent() {
    let d = copy_fixture("basic");
    protodactyl(d.path())
        .args([
            "node",
            "mv",
            "login/email",
            "--parent",
            "login/root",
            "--index",
            "0",
            "--json",
        ])
        .assert()
        .code(0);
    let o = protodactyl(d.path())
        .args([
            "node",
            "mv",
            "login/email",
            "--parent",
            "home/root",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1));
    let v = json_out(&o);
    assert_eq!(v["error"]["code"], "USAGE");
    assert_eq!(
        v["error"]["message"],
        "parent \"home/root\" is on another screen"
    );
    assert_eq!(
        v["error"]["hint"],
        "--parent takes a node id on the same screen, for example root or home/root"
    );
}

#[test]
fn anchor_offset_warning_reaches_render_inspect_and_context() {
    let d = copy_fixture("render");
    let expected = "tabbar: constraints.v is bottom, so position.y (150) is the distance from the parent's bottom edge; did you mean y=10?";
    for args in [
        vec!["render", "m10-layout"],
        vec!["inspect", "m10-layout"],
        vec!["context", "m10-layout", "--format", "json"],
    ] {
        let mut json_args = args.clone();
        json_args.push("--json");
        let o = protodactyl(d.path()).args(&json_args).output().unwrap();
        assert_eq!(o.status.code(), Some(0), "{args:?}");
        let v = json_out(&o);
        let hits: Vec<_> = v["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|w| w["code"] == "ANCHOR_OFFSET_LARGE")
            .collect();
        assert_eq!(hits.len(), 1, "{args:?}: {hits:?}");
        assert_eq!(hits[0]["message"], expected, "{args:?}");
        assert_eq!(hits[0]["at"], "m10-layout/tabbar", "{args:?}");
        assert_eq!(hits[0]["file"], "screens/m10-layout.json", "{args:?}");
        let o = protodactyl(d.path()).args(&args).output().unwrap();
        assert_eq!(o.status.code(), Some(0), "{args:?}");
        let stderr = String::from_utf8_lossy(&o.stderr).to_string();
        let line = format!("warning: ANCHOR_OFFSET_LARGE: {expected}");
        assert_eq!(
            stderr.lines().filter(|l| *l == line).count(),
            1,
            "{args:?}: {stderr}"
        );
        assert!(
            !String::from_utf8_lossy(&o.stdout).contains("warning: ANCHOR"),
            "{args:?}"
        );
    }
}

fn state_cli(d: &tempfile::TempDir, args: &[&str]) -> (i32, serde_json::Value) {
    let mut all = vec!["state"];
    all.extend_from_slice(args);
    all.push("--json");
    let o = protodactyl(d.path()).args(&all).output().unwrap();
    (o.status.code().unwrap(), json_out(&o))
}

fn login_text(d: &tempfile::TempDir) -> String {
    String::from_utf8(read(d, "screens/login.json")).unwrap()
}

#[test]
fn state_add_node_cli() {
    let d = copy_fixture("basic");
    let (code, v) = state_cli(
        &d,
        &[
            "add-node",
            "login",
            "promo",
            "--parent",
            "root",
            "--index",
            "1",
            r#"{"id":"banner","type":"rect"}"#,
        ],
    );
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["stateCreated"], true);
    let text = login_text(&d);
    assert!(text.contains("\"op\": \"add\""), "{text}");
    assert!(text.contains("\"promo\""));
    let (code, v) = state_cli(
        &d,
        &[
            "add-node",
            "login",
            "promo",
            "--parent",
            "root",
            r#"{"id":"banner-2","type":"rect"}"#,
        ],
    );
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["stateCreated"], false);
}

#[test]
fn state_remove_and_replace_node_cli_with_inline_json_and_files() {
    let d = copy_fixture("basic");
    let (code, v) = state_cli(&d, &["remove-node", "login", "slim", "spacer"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["stateCreated"], true);
    std::fs::write(
        d.path().join("title.json"),
        r#"{"id":"title-2","type":"text","text":"Hello"}"#,
    )
    .unwrap();
    let (code, v) = state_cli(
        &d,
        &["replace-node", "login", "slim", "title", "@title.json"],
    );
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["stateCreated"], false);
    let text = login_text(&d);
    assert!(text.contains("\"op\": \"remove\""));
    assert!(text.contains("\"op\": \"replace\""));
    assert!(!text.contains("\"op\": \"set\""));
    let o = protodactyl(d.path())
        .args(["inspect", "login@slim", "--format", "json", "--json"])
        .output()
        .unwrap();
    let v = json_out(&o);
    let tree = v["data"].to_string();
    assert!(tree.contains("\"title-2\""));
    assert!(!tree.contains("\"spacer\""));
}

#[test]
fn state_node_commands_honour_dry_run() {
    let d = copy_fixture("basic");
    let before = read(&d, "screens/login.json");
    let (code, v) = state_cli(
        &d,
        &[
            "add-node",
            "login",
            "promo",
            "--parent",
            "root",
            r#"{"id":"banner","type":"rect"}"#,
            "--dry-run",
        ],
    );
    assert_eq!(code, 0, "{v}");
    assert!(v["data"]["diff"].as_str().unwrap().contains("banner"));
    assert_eq!(read(&d, "screens/login.json"), before);
}

#[test]
fn state_add_node_mistakes_say_what_to_change() {
    let d = copy_fixture("basic");
    let before = read(&d, "screens/login.json");
    let node = r#"{"id":"banner","type":"rect"}"#;

    let (code, v) = state_cli(
        &d,
        &["add-node", "login", "promo", "--parent", "rooot", node],
    );
    assert_eq!(code, 2, "{v}");
    assert_eq!(v["error"]["code"], "INVALID_OVERRIDE");
    assert!(v["error"]["hint"].as_str().unwrap().contains("\"root\""));

    let (code, v) = state_cli(
        &d,
        &[
            "add-node",
            "login",
            "promo",
            "--parent",
            "root",
            r#"{"type":"rect"}"#,
        ],
    );
    assert_eq!(code, 2, "{v}");
    assert!(v["error"]["message"].as_str().unwrap().contains("id"));
    assert!(
        v["error"]["hint"]
            .as_str()
            .unwrap()
            .contains("protodactyl schema node")
    );

    let (code, v) = state_cli(
        &d,
        &[
            "add-node",
            "login",
            "promo",
            "--parent",
            "root",
            r#"{"id":"email","type":"rect"}"#,
        ],
    );
    assert_eq!(code, 2, "{v}");
    let hint = v["error"]["hint"].to_string() + &v["error"]["message"].to_string();
    assert!(
        hint.contains("\\\"email\\\" already exists in state promo"),
        "{hint}"
    );

    let (code, v) = state_cli(
        &d,
        &[
            "add-node", "login", "promo", "--parent", "root", "--index", "99", node,
        ],
    );
    assert_eq!(code, 2, "{v}");
    assert!(
        v["error"]["message"]
            .as_str()
            .unwrap()
            .contains("index 99 is past the end of \"root\"")
    );

    let (code, v) = state_cli(&d, &["remove-node", "login", "promo", "root"]);
    assert_eq!(code, 2, "{v}");
    assert!(
        v["error"]["message"]
            .as_str()
            .unwrap()
            .contains("the root node cannot be removed")
    );

    let (code, v) = state_cli(
        &d,
        &[
            "replace-node",
            "login",
            "promo",
            "title",
            r#"{"id":"email","type":"text"}"#,
        ],
    );
    assert_eq!(code, 2, "{v}");
    assert!(
        v["error"]["message"]
            .as_str()
            .unwrap()
            .contains("\"email\" already exists in state promo")
    );

    let (code, v) = state_cli(&d, &["remove-node", "login", "promo", "button"]);
    assert_eq!(code, 2, "{v}");
    assert!(
        v["error"]["message"]
            .as_str()
            .unwrap()
            .contains("instance children are changed through props and variants")
    );

    assert_eq!(read(&d, "screens/login.json"), before);
}

#[test]
fn applying_a_hand_written_structural_override_reports_the_mistake() {
    let d = copy_fixture("basic");
    let before = read(&d, "screens/login.json");
    let run = |ops: &str| {
        let o = protodactyl(d.path())
            .args(["apply", "-", "--json"])
            .write_stdin(ops.to_string())
            .output()
            .unwrap();
        (o.status.code().unwrap(), json_out(&o))
    };
    let (code, v) = run(
        r#"[{"op":"state.override","screen":"login","state":"x","override":{"op":"delete","target":"title"}}]"#,
    );
    assert_ne!(code, 0);
    let message = v["error"]["message"].to_string();
    for choice in ["set", "add", "remove", "replace"] {
        assert!(message.contains(choice), "{message}");
    }
    let (code, v) = run(
        r#"[{"op":"state.override","screen":"login","state":"x","override":{"op":"add","target":"root"}}]"#,
    );
    assert_eq!(code, 2, "{v}");
    assert!(
        v["error"]["message"]
            .as_str()
            .unwrap()
            .contains("add needs \"node\"")
    );
    assert_eq!(read(&d, "screens/login.json"), before);
}

#[test]
fn inspect_and_render_show_the_added_node_only_in_its_state() {
    let d = copy_fixture("basic");
    let (code, v) = state_cli(
        &d,
        &[
            "add-node",
            "login",
            "promo",
            "--parent",
            "root",
            "--index",
            "1",
            r##"{"id":"banner","type":"rect","size":{"w":"fill","h":40},"fill":"#ff0000"}"##,
        ],
    );
    assert_eq!(code, 0, "{v}");
    let inspect = |reference: &str| {
        let o = protodactyl(d.path())
            .args(["inspect", reference, "--format", "json", "--json"])
            .output()
            .unwrap();
        assert_eq!(o.status.code(), Some(0), "{reference}");
        json_out(&o)["data"].to_string()
    };
    let promo = inspect("login@promo");
    assert!(promo.contains("\"banner\""));
    assert!(promo.contains("364"));
    assert!(!inspect("login").contains("\"banner\""));
    let render = |reference: &str, out: &str| {
        let o = protodactyl(d.path())
            .args(["render", reference, "--out", out, "--json"])
            .output()
            .unwrap();
        assert_eq!(o.status.code(), Some(0), "{reference}");
        std::fs::read(d.path().join(out)).unwrap()
    };
    let base = render("login", "base.png");
    let promo = render("login@promo", "promo.png");
    assert_ne!(base, promo);
}

#[test]
fn migrate_runs_clean_on_a_project_with_a_structural_override() {
    let d = copy_fixture("basic");
    let (code, v) = state_cli(&d, &["remove-node", "login", "slim", "spacer"]);
    assert_eq!(code, 0, "{v}");
    let o = protodactyl(d.path())
        .args(["migrate", "--json"])
        .output()
        .unwrap();
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
}

#[test]
fn schema_op_state_override_prints_an_example() {
    let d = copy_fixture("basic");
    let o = protodactyl(d.path())
        .args(["schema", "op", "state.override"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0));
    let text = String::from_utf8(o.stdout).unwrap();
    assert!(text.contains("\"state.override\""));
    assert!(text.contains("skeleton"));
}

#[test]
fn scaffold_and_context_of_a_state_include_added_nodes_and_leave_out_removed_ones() {
    let d = copy_fixture("basic");
    let (code, v) = state_cli(
        &d,
        &[
            "add-node",
            "login",
            "promo",
            "--parent",
            "root",
            "--index",
            "1",
            r#"{"id":"banner","type":"frame","name":"Promo banner","size":{"w":"fill","h":40}}"#,
        ],
    );
    assert_eq!(code, 0, "{v}");
    let (code, v) = state_cli(&d, &["remove-node", "login", "promo", "submit"]);
    assert_eq!(code, 0, "{v}");
    let o = protodactyl(d.path())
        .args([
            "scaffold",
            "web",
            "login@promo",
            "--url",
            "http://localhost:3000/login",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0));
    let nodes = json_out(&o)["data"]["nodes"].to_string();
    assert!(nodes.contains("\"banner\""), "{nodes}");
    assert!(!nodes.contains("\"submit\""), "{nodes}");
    let o = protodactyl(d.path())
        .args(["context", "login@promo", "--format", "json", "--json"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0));
    let v = json_out(&o);
    let nodes = v["data"]["tagging"]["nodes"].to_string();
    assert!(nodes.contains("\"banner\""), "{nodes}");
    assert!(!nodes.contains("\"submit\""), "{nodes}");
    let o = protodactyl(d.path())
        .args(["context", "login", "--json"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0));
    let text = json_out(&o)["data"].to_string();
    assert!(text.contains("banner"), "{text}");
}

#[test]
fn node_json_that_names_an_existing_file_hints_at_the_at_sign() {
    let d = copy_fixture("basic");
    std::fs::write(
        d.path().join("node.json"),
        r#"{"id":"banner","type":"rect"}"#,
    )
    .unwrap();
    let (code, v) = state_cli(
        &d,
        &[
            "add-node",
            "login",
            "promo",
            "--parent",
            "root",
            "node.json",
        ],
    );
    assert_eq!(code, 2, "{v}");
    assert!(
        v["error"]["hint"]
            .as_str()
            .unwrap()
            .contains("write @node.json")
    );
    let (code, v) = state_cli(
        &d,
        &[
            "add-node",
            "login",
            "promo",
            "--parent",
            "root",
            "@node.json",
        ],
    );
    assert_eq!(code, 0, "{v}");
}

fn assert_invalid_override(code: i32, v: &serde_json::Value, what: &str) {
    assert_eq!(code, 2, "{what}: {v}");
    assert_eq!(v["error"]["code"], "INVALID_OVERRIDE", "{what}: {v}");
}

#[test]
fn every_invalid_structural_override_is_invalid_override_on_the_command_path() {
    let d = copy_fixture("basic");
    let node = r#"{"id":"banner","type":"rect"}"#;
    let cases: Vec<Vec<&str>> = vec![
        vec!["add-node", "login", "promo", "--parent", "emial", node],
        vec![
            "add-node",
            "login",
            "promo",
            "--parent",
            "root",
            r#"{"id":"email","type":"rect"}"#,
        ],
        vec![
            "add-node", "login", "promo", "--parent", "root", "--index", "99", node,
        ],
        vec!["add-node", "login", "promo", "--parent", "title", node],
        vec!["add-node", "login", "promo", "--parent", "email", node],
        vec![
            "add-node",
            "login",
            "promo",
            "--parent",
            "root",
            r#"{"id":"x","type":"frame","children":[{"id":"x","type":"rect"}]}"#,
        ],
        vec!["remove-node", "login", "promo", "root"],
        vec!["remove-node", "login", "promo", "emial"],
        vec!["remove-node", "login", "promo", "button"],
        vec!["replace-node", "login", "promo", "root", node],
        vec![
            "replace-node",
            "login",
            "promo",
            "title",
            r#"{"id":"email","type":"text"}"#,
        ],
    ];
    for args in cases {
        let (code, v) = state_cli(&d, &args);
        assert_invalid_override(code, &v, &args.join(" "));
    }
}

#[test]
fn every_invalid_structural_override_is_invalid_override_on_the_apply_path() {
    let d = copy_fixture("basic");
    let cases = [
        r#"{"op":"add","target":"root"}"#,
        r#"{"op":"replace","target":"title"}"#,
        r#"{"op":"remove","target":"title","index":1}"#,
        r#"{"op":"remove","target":"title","set":{"text":"x"}}"#,
        r#"{"op":"remove","target":"title","node":{"id":"x","type":"rect"}}"#,
        r#"{"target":"title","set":{}}"#,
        r#"{"op":"remove","target":"root"}"#,
        r#"{"op":"add","target":"root","node":{"id":"email","type":"rect"}}"#,
        r#"{"op":"add","target":"title","node":{"id":"x","type":"rect"}}"#,
        r#"{"op":"remove","target":"nope"}"#,
        r#"{"op":"delete","target":"title"}"#,
    ];
    for ov in cases {
        let ops =
            format!(r#"[{{"op":"state.override","screen":"login","state":"x","override":{ov}}}]"#);
        let o = protodactyl(d.path())
            .args(["apply", "-", "--json"])
            .write_stdin(ops)
            .output()
            .unwrap();
        assert_invalid_override(o.status.code().unwrap(), &json_out(&o), ov);
    }
    let ops = r#"[{"op":"state.override","screen":"login","state":"x","override":{"op":"remove","target":"title"}},{"op":"state.override","screen":"login","state":"x","override":{"target":"title","set":{"text":"a"}}}]"#;
    let o = protodactyl(d.path())
        .args(["apply", "-", "--json"])
        .write_stdin(ops)
        .output()
        .unwrap();
    assert_invalid_override(o.status.code().unwrap(), &json_out(&o), "set after remove");
}

#[test]
fn a_mistyped_target_on_a_style_only_override_keeps_node_not_found() {
    let d = copy_fixture("basic");
    let ops = r#"[{"op":"state.override","screen":"login","state":"x","override":{"target":"emial","set":{"visible":false}}}]"#;
    let o = protodactyl(d.path())
        .args(["apply", "-", "--json"])
        .write_stdin(ops)
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2));
    assert_eq!(json_out(&o)["error"]["code"], "NODE_NOT_FOUND");
}

#[test]
fn screen_put_with_an_invalid_structural_override_is_invalid_override() {
    let d = copy_fixture("basic");
    let mut screen: serde_json::Value =
        serde_json::from_slice(&read(&d, "screens/login.json")).unwrap();
    screen["states"]["bad"] = serde_json::json!({"overrides": [
        {"op": "add", "target": "root", "node": {"id": "email", "type": "rect"}}
    ]});
    std::fs::write(d.path().join("login-new.json"), screen.to_string()).unwrap();
    let o = protodactyl(d.path())
        .args(["screen", "put", "login-new.json", "--json"])
        .output()
        .unwrap();
    assert_invalid_override(o.status.code().unwrap(), &json_out(&o), "screen put");
}

#[test]
fn state_add_node_accepts_a_rect_parent_and_refuses_leaf_kinds() {
    let d = copy_fixture("basic");
    let (code, v) = state_cli(
        &d,
        &[
            "add-node",
            "login",
            "promo",
            "--parent",
            "root",
            r##"{"id":"card","type":"rect","size":{"w":"fill","h":80},"fill":"#eeeeee"}"##,
        ],
    );
    assert_eq!(code, 0, "{v}");
    let (code, v) = state_cli(
        &d,
        &[
            "add-node",
            "login",
            "promo",
            "--parent",
            "card",
            r##"{"id":"card-dot","type":"ellipse","size":{"w":10,"h":10},"fill":"#ff0000"}"##,
        ],
    );
    assert_eq!(code, 0, "{v}");
    let o = protodactyl(d.path())
        .args(["inspect", "login@promo", "--format", "json", "--json"])
        .output()
        .unwrap();
    assert!(json_out(&o)["data"].to_string().contains("card-dot"));
    let o = protodactyl(d.path())
        .args([
            "render",
            "login@promo",
            "--out",
            "rect-parent.png",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0));
    for (parent, kind) in [("title", "text"), ("email", "instance")] {
        let (code, v) = state_cli(
            &d,
            &[
                "add-node",
                "login",
                "promo",
                "--parent",
                parent,
                r#"{"id":"zz","type":"rect"}"#,
            ],
        );
        assert_invalid_override(code, &v, kind);
        assert!(v["error"]["message"].as_str().unwrap().contains(kind));
    }
}
