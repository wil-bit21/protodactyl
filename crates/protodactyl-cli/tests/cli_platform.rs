mod common;

use std::path::Path;

use common::{copy_fixture, json_out, protodactyl};
use serde_json::{Value, json};

const NOW: &str = "2026-12-11T10:20:30.987+02:00";

fn edit_json(path: &Path, change: impl Fn(&mut Value)) {
    let mut value: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    change(&mut value);
    std::fs::write(path, serde_json::to_vec_pretty(&value).unwrap()).unwrap();
}

fn login_path(dir: &Path) -> std::path::PathBuf {
    dir.join("design/screens/login.json")
}

fn child_mut<'a>(screen: &'a mut Value, id: &str) -> &'a mut Value {
    screen["root"]["children"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|c| c["id"] == id)
        .unwrap()
}

fn with_platform_fields(dir: &Path, device: &str) {
    edit_json(&login_path(dir), |screen| {
        screen["device"] = json!(device);
        child_mut(screen, "title")["platformSet"] =
            json!({ "android": { "fill": "{color.primary}" } });
        let children = screen["root"]["children"].as_array_mut().unwrap();
        children.push(json!({
            "id": "badge", "type": "frame", "platform": "android",
            "size": { "w": 20, "h": 20 }
        }));
        children.push(json!({
            "id": "hairline", "type": "rect", "platform": "ios",
            "size": { "w": "fill", "h": 1 }
        }));
    });
}

fn find<'a>(tree: &'a Value, id: &str) -> Option<&'a Value> {
    if tree["id"] == id {
        return Some(tree);
    }
    tree["children"]
        .as_array()?
        .iter()
        .find_map(|child| find(child, id))
}

fn run(dir: &Path, args: &[&str]) -> (i32, Value) {
    let o = protodactyl(dir).args(args).output().unwrap();
    (o.status.code().unwrap(), json_out(&o))
}

#[test]
fn node_set_notes_platform_set_overlap() {
    let d = copy_fixture("basic");
    with_platform_fields(d.path(), "pixel-8");
    let (code, v) = run(
        d.path(),
        &["node", "set", "login/title", "fill=#123456", "--json"],
    );
    assert_eq!(code, 0, "{v}");
    let note = "\"fill\" is also set for android in platformSet; set platformSet.android.fill too, or unset it";
    assert_eq!(v["data"]["notes"], json!([note]), "{v}");
    let plain = protodactyl(d.path())
        .args(["node", "set", "login/title", "fill={color.primary}"])
        .output()
        .unwrap();
    assert_eq!(plain.status.code(), Some(0));
    let text = String::from_utf8_lossy(&plain.stdout);
    assert!(text.contains(note), "{text}");
    let (code, v) = run(
        d.path(),
        &["node", "set", "login/title", "text=Hello", "--json"],
    );
    assert_eq!(code, 0, "{v}");
    assert!(v["data"].get("notes").is_none(), "{v}");
}

#[test]
fn node_set_platform_set_dotted_path_writes_one_key() {
    let d = copy_fixture("basic");
    let (code, v) = run(
        d.path(),
        &[
            "node",
            "set",
            "login/spacer",
            "platformSet.android.size.h=80",
            "--json",
        ],
    );
    assert_eq!(code, 0, "{v}");
    let screen: Value =
        serde_json::from_slice(&std::fs::read(login_path(d.path())).unwrap()).unwrap();
    let spacer = find(&screen["root"], "spacer").unwrap();
    assert_eq!(
        spacer["platformSet"],
        json!({ "android": { "size.h": 80 } })
    );
    assert_eq!(spacer["size"], json!({ "w": "fill", "h": "fill" }));
    let (code, v) = run(d.path(), &["validate", "--json"]);
    assert_eq!(code, 0, "{v}");
}

#[test]
fn node_unset_platform_set_dotted_path_removes_one_key() {
    let d = copy_fixture("basic");
    edit_json(&login_path(d.path()), |screen| {
        child_mut(screen, "spacer")["platformSet"] =
            json!({ "android": { "size.h": 80, "visible": false } });
    });
    let (code, v) = run(
        d.path(),
        &[
            "node",
            "unset",
            "login/spacer",
            "platformSet.android.size.h",
            "--json",
        ],
    );
    assert_eq!(code, 0, "{v}");
    let screen: Value =
        serde_json::from_slice(&std::fs::read(login_path(d.path())).unwrap()).unwrap();
    let spacer = find(&screen["root"], "spacer").unwrap();
    assert_eq!(
        spacer["platformSet"],
        json!({ "android": { "visible": false } })
    );
    assert_eq!(spacer["size"], json!({ "w": "fill", "h": "fill" }));
}

#[test]
fn inspect_reports_platform_fields() {
    let d = copy_fixture("basic");
    with_platform_fields(d.path(), "pixel-8");
    let (code, v) = run(d.path(), &["inspect", "login", "--json"]);
    assert_eq!(code, 0, "{v}");
    let root = &v["data"]["root"];
    assert_eq!(find(root, "badge").unwrap()["platform"], "android");
    assert_eq!(find(root, "title").unwrap()["platformSet"], json!(["fill"]));
    assert!(find(root, "hairline").is_none());
    assert!(find(root, "title").unwrap().get("platform").is_none());
    assert!(find(root, "spacer").unwrap().get("platform").is_none());
    assert!(find(root, "spacer").unwrap().get("platformSet").is_none());
    let (code, v) = run(
        d.path(),
        &["inspect", "login", "--device", "iphone-15", "--json"],
    );
    assert_eq!(code, 0, "{v}");
    let root = &v["data"]["root"];
    assert!(find(root, "badge").is_none());
    assert_eq!(find(root, "hairline").unwrap()["platform"], "ios");
    assert!(find(root, "title").unwrap().get("platformSet").is_none());
}

fn context_markdown(dir: &Path) -> String {
    let o = protodactyl(dir)
        .args(["context", "login", "--target", "web"])
        .output()
        .unwrap();
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8_lossy(&o.stdout).into_owned()
}

#[test]
fn context_names_the_form_shown() {
    let d = copy_fixture("basic");
    with_platform_fields(d.path(), "pixel-8");
    let android = "this screen is described for Android (pixel-8); 3 nodes differ on iOS: author the screen on an iOS device, or render with --device iphone-15";
    let text = context_markdown(d.path());
    assert!(text.contains(&format!("- Platform: {android}")), "{text}");
    let badge = text.lines().find(|l| l.contains("badge")).unwrap();
    assert!(badge.contains("exists only on Android"), "{badge}");
    assert!(!text.contains("hairline"), "{text}");
    let (code, v) = run(
        d.path(),
        &[
            "context", "login", "--target", "web", "--format", "json", "--json",
        ],
    );
    assert_eq!(code, 0, "{v}");
    let data = &v["data"];
    assert_eq!(data["header"]["platformNote"], android, "{v}");
    assert_eq!(find(&data["tree"], "badge").unwrap()["platform"], "android");
    assert!(
        find(&data["tree"], "title")
            .unwrap()
            .get("platform")
            .is_none()
    );

    let d = copy_fixture("basic");
    with_platform_fields(d.path(), "iphone-15");
    let ios = "this screen is described for iOS (iphone-15); 3 nodes differ on Android: author the screen on an Android device, or render with --device pixel-8";
    let text = context_markdown(d.path());
    assert!(text.contains(&format!("- Platform: {ios}")), "{text}");
    let hairline = text.lines().find(|l| l.contains("hairline")).unwrap();
    assert!(hairline.contains("exists only on iOS"), "{hairline}");
    let (_, v) = run(
        d.path(),
        &[
            "context", "login", "--target", "web", "--format", "json", "--json",
        ],
    );
    assert_eq!(v["data"]["header"]["platformNote"], ios, "{v}");

    let plain = copy_fixture("basic");
    let text = context_markdown(plain.path());
    assert!(!text.contains("Platform:"), "{text}");
    let (_, v) = run(
        plain.path(),
        &[
            "context", "login", "--target", "web", "--format", "json", "--json",
        ],
    );
    assert!(v["data"]["header"].get("platformNote").is_none());
}

#[test]
fn validate_reports_platform_errors_with_hints() {
    let d = copy_fixture("basic");
    edit_json(&login_path(d.path()), |screen| {
        screen["root"]["platform"] = json!("ios");
        child_mut(screen, "spacer")["platformSet"] = json!({
            "web": { "size.h": 10 },
            "android": { "type": "text", "bogus": 1 }
        });
    });
    let (code, v) = run(d.path(), &["validate", "--json"]);
    assert_eq!(code, 2, "{v}");
    let diagnostics = v["error"]["details"]["diagnostics"]
        .as_array()
        .or_else(|| v["data"]["diagnostics"].as_array())
        .unwrap_or_else(|| panic!("{v}"));
    let at = |at: &str| {
        diagnostics
            .iter()
            .find(|d| d["at"] == at)
            .unwrap_or_else(|| panic!("no diagnostic at {at}: {v}"))
    };
    let root = at("root.platform");
    assert_eq!(root["code"], "INVALID_VALUE");
    assert_eq!(
        root["hint"],
        "the screen root exists on every platform; put platform on a child"
    );
    assert_eq!(root["details"]["node"], "login/root");
    let web = at("spacer.platformSet.web");
    assert_eq!(web["code"], "INVALID_VALUE");
    assert_eq!(web["hint"], "platformSet keys are ios and android");
    assert_eq!(web["details"]["node"], "login/spacer");
    let refused = at("spacer.platformSet.android.type");
    assert_eq!(refused["code"], "INVALID_VALUE");
    assert!(
        refused["message"]
            .as_str()
            .unwrap()
            .starts_with("platformSet.android: ")
    );
    assert_eq!(
        refused["hint"],
        "platformSet changes properties; to keep a node on one platform only, use \"platform\": \"android\""
    );
    let bogus = at("spacer.platformSet.android.bogus");
    assert_eq!(bogus["code"], "INVALID_VALUE");
    assert!(
        bogus["message"]
            .as_str()
            .unwrap()
            .contains("unknown property")
    );
    assert!(bogus["hint"].is_string());
}

fn screen_bytes(dir: &Path) -> Vec<u8> {
    std::fs::read(login_path(dir)).unwrap()
}

#[test]
fn node_set_dry_run_note_says_would_and_writes_nothing() {
    let d = copy_fixture("basic");
    with_platform_fields(d.path(), "pixel-8");
    let before = screen_bytes(d.path());
    let (code, v) = run(
        d.path(),
        &[
            "node",
            "set",
            "login/title",
            "fill=#123456",
            "--dry-run",
            "--json",
        ],
    );
    assert_eq!(code, 0, "{v}");
    assert_eq!(
        v["data"]["notes"],
        json!([
            "\"fill\" would still be set for android in platformSet; set platformSet.android.fill too, or unset it"
        ]),
        "{v}"
    );
    assert_eq!(screen_bytes(d.path()), before);
}

#[test]
fn an_absent_node_is_explained_by_inspect_and_render_highlight() {
    let d = copy_fixture("basic");
    with_platform_fields(d.path(), "iphone-15");
    let (code, v) = run(d.path(), &["inspect", "login", "--node", "badge", "--json"]);
    assert_eq!(code, 2, "{v}");
    let message = v["error"]["message"].as_str().unwrap();
    assert!(message.contains("\"badge\" exists only on Android"), "{v}");
    assert!(message.contains("iphone-15"), "{v}");
    assert!(!message.contains("not found"), "{v}");
    let hint = v["error"]["hint"].as_str().unwrap();
    assert!(hint.contains("--device pixel-8"), "{v}");
    assert!(!hint.contains("validate"), "{v}");
    let (code, v) = run(
        d.path(),
        &["render", "login", "--highlight", "badge", "--json"],
    );
    assert_eq!(code, 2, "{v}");
    let message = v["error"]["message"].as_str().unwrap();
    assert!(message.contains("\"badge\" exists only on Android"), "{v}");
    assert!(!message.contains("no node badge"), "{v}");
    let hint = v["error"]["hint"].as_str().unwrap();
    assert!(hint.contains("--device pixel-8"), "{v}");
    assert!(!hint.contains("validate"), "{v}");
    let (code, v) = run(
        d.path(),
        &[
            "inspect", "login", "--node", "badge", "--device", "pixel-8", "--json",
        ],
    );
    assert_eq!(code, 0, "{v}");
    let (code, v) = run(d.path(), &["inspect", "login", "--node", "ghost", "--json"]);
    assert_eq!(code, 2, "{v}");
    assert!(
        v["error"]["message"].as_str().unwrap().contains("ghost"),
        "{v}"
    );
}

#[test]
fn context_leaves_out_flows_and_annotations_of_absent_nodes() {
    let d = copy_fixture("basic");
    with_platform_fields(d.path(), "iphone-15");
    edit_json(&login_path(d.path()), |screen| {
        child_mut(screen, "submit")["platform"] = json!("android");
    });
    let (code, v) = run(
        d.path(),
        &["annotation", "add", "login/badge", "needs a pill", "--json"],
    );
    assert_eq!(code, 0, "{v}");
    let (code, v) = run(
        d.path(),
        &["annotation", "add", "login/title", "keep short", "--json"],
    );
    assert_eq!(code, 0, "{v}");
    let ios = context_markdown(d.path());
    assert!(ios.contains("keep short"), "{ios}");
    assert!(!ios.contains("needs a pill"), "{ios}");
    assert!(!ios.contains("Outgoing"), "{ios}");
    edit_json(&login_path(d.path()), |screen| {
        screen["device"] = json!("pixel-8");
    });
    let android = context_markdown(d.path());
    assert!(android.contains("needs a pill"), "{android}");
    assert!(android.contains("keep short"), "{android}");
    assert!(android.contains("Outgoing"), "{android}");
}

#[test]
fn state_override_of_platform_paths_is_refused() {
    let d = copy_fixture("basic");
    with_platform_fields(d.path(), "pixel-8");
    let (code, v) = run(d.path(), &["state", "add", "login", "fresh", "--json"]);
    assert_eq!(code, 0, "{v}");
    let before = screen_bytes(d.path());
    for pair in ["platformSet.android.fill=#ff0000", "platform=ios"] {
        let (code, v) = run(
            d.path(),
            &[
                "state", "override", "login", "fresh", "title", pair, "--json",
            ],
        );
        assert_eq!(code, 2, "{pair}: {v}");
        let hint = v["error"]["hint"].as_str().unwrap();
        assert!(hint.contains("states.fresh.overrides[0]"), "{v}");
        assert!(hint.contains("a state cannot change"), "{v}");
        assert!(
            hint.contains("override the field itself in the state"),
            "{v}"
        );
        assert_eq!(screen_bytes(d.path()), before, "{pair}");
    }
    let (code, v) = run(
        d.path(),
        &[
            "state",
            "override",
            "login",
            "fresh",
            "title",
            "fill=#ff0000",
            "--json",
        ],
    );
    assert_eq!(code, 0, "{v}");
}

#[test]
fn node_set_that_changes_nothing_prints_no_note() {
    let d = copy_fixture("basic");
    with_platform_fields(d.path(), "pixel-8");
    let args = ["node", "set", "login/title", "fill=#123456", "--json"];
    let (code, v) = run(d.path(), &args);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["notes"].as_array().map(Vec::len), Some(1), "{v}");
    let before = screen_bytes(d.path());
    let (code, v) = run(d.path(), &args);
    assert_eq!(code, 0, "{v}");
    assert_eq!(screen_bytes(d.path()), before);
    assert!(v["data"].get("notes").is_none(), "{v}");
    let plain = protodactyl(d.path())
        .args(["node", "set", "login/title", "fill=#123456"])
        .output()
        .unwrap();
    assert_eq!(plain.status.code(), Some(0));
    let text = String::from_utf8_lossy(&plain.stdout);
    assert!(!text.contains("note:"), "{text}");
}

#[test]
fn node_mv_and_rm_tell_what_changes_for_the_other_platform() {
    let d = copy_fixture("basic");
    with_platform_fields(d.path(), "pixel-8");
    let (code, v) = run(
        d.path(),
        &[
            "node",
            "mv",
            "login/title",
            "--parent",
            "badge",
            "--dry-run",
            "--json",
        ],
    );
    assert_eq!(code, 0, "{v}");
    let note =
        "\"title\" now exists only on Android because \"badge\" does; it no longer appears on iOS";
    assert_eq!(
        v["data"]["notes"],
        json!([format!("if applied: {note}")]),
        "{v}"
    );
    let (code, v) = run(
        d.path(),
        &["node", "mv", "login/title", "--parent", "badge", "--json"],
    );
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["notes"], json!([note]), "{v}");
    let (code, v) = run(d.path(), &["node", "rm", "login/badge", "--json"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(
        v["data"]["notes"],
        json!([
            "removed \"badge\" together with title; they existed only on Android, so iOS is unchanged"
        ]),
        "{v}"
    );
    let (code, v) = run(d.path(), &["node", "rm", "login/spacer", "--json"]);
    assert_eq!(code, 0, "{v}");
    assert!(v["data"].get("notes").is_none(), "{v}");
}

#[test]
fn compose_compare_notes_ios_form() {
    let d = copy_fixture("compare");
    edit_json(&login_path(d.path()), |screen| {
        screen["device"] = json!("iphone-15");
        screen["root"]["children"]
            .as_array_mut()
            .unwrap()
            .push(json!({
                "id": "droid", "type": "frame", "platform": "android",
                "size": { "w": 10, "h": 10 }
            }));
    });
    let compare = |dir: &Path, extra: &[&str]| {
        let mut args = vec![
            "compare",
            "login",
            "--target",
            "compose",
            "--capture",
            "captures/clean",
            "--json",
        ];
        args.extend_from_slice(extra);
        let o = protodactyl(dir)
            .env("PROTODACTYL_NOW", NOW)
            .args(&args)
            .output()
            .unwrap();
        let v = json_out(&o);
        let notes: Vec<String> = v["data"]["notes"]
            .as_array()
            .unwrap_or_else(|| panic!("{v}"))
            .iter()
            .map(|n| n.as_str().unwrap().to_string())
            .collect();
        notes
    };
    let note =
        |device: &str| format!("the mockup is compared in its iOS form; pass --device {device}");
    let notes = compare(d.path(), &[]);
    assert!(notes.contains(&note("pixel-8")), "{notes:#?}");
    assert!(
        notes.iter().all(|n| !n.contains("acme-tablet")),
        "{notes:#?}"
    );
    edit_json(&d.path().join("captures/clean/capture.json"), |capture| {
        capture["device"] = json!("iphone-15")
    });
    let notes = compare(d.path(), &[]);
    assert!(notes.contains(&note("acme-tablet")), "{notes:#?}");
    edit_json(&d.path().join("captures/clean/capture.json"), |capture| {
        capture["device"] = json!("pixel-8")
    });
    let notes = compare(d.path(), &["--device", "pixel-8"]);
    assert!(
        notes
            .iter()
            .all(|n| !n.contains("compared in its iOS form")),
        "{notes:#?}"
    );
    edit_json(&d.path().join("design/protodactyl.json"), |manifest| {
        manifest["devices"] = json!([]);
    });
    let notes = compare(d.path(), &[]);
    assert!(notes.contains(&note("pixel-8")), "{notes:#?}");
    let plain = copy_fixture("compare");
    edit_json(&login_path(plain.path()), |screen| {
        screen["device"] = json!("iphone-15");
    });
    let notes = compare(plain.path(), &[]);
    assert!(
        notes
            .iter()
            .all(|n| !n.contains("compared in its iOS form")),
        "{notes:#?}"
    );
}
