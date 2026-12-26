mod common;

use std::path::Path;

use common::{copy_dir, copy_fixture, fixture_path, json_out, protodactyl, read_tree};
use serde_json::{Value, json};

const NOW: &str = "2026-12-11T10:20:30.987+02:00";
const STAMP: &str = "20261211T082030Z";

fn touch(root: &Path, files: &[&str]) {
    let root = root.canonicalize().unwrap();
    for file in files {
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "export default function X() { return null }").unwrap();
    }
}

fn project(app_files: &[&str], captured: &[&str]) -> tempfile::TempDir {
    let dir = copy_fixture("import");
    std::fs::remove_file(dir.path().join("design/tokens.json")).unwrap();
    touch(dir.path(), app_files);
    for screen in captured {
        copy_dir(
            &fixture_path("import/captures/welcome"),
            &dir.path().join("capture-root").join(screen),
        );
    }
    dir
}

fn set_params(dir: &Path, params: Value) {
    let path = dir.join("design/protodactyl.json");
    let mut manifest: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    manifest["capture"] = json!({"rn": {"params": params}});
    std::fs::write(path, serde_json::to_vec_pretty(&manifest).unwrap()).unwrap();
}

fn run(dir: &Path, extra: &[&str]) -> (std::process::Output, Value) {
    let mut args = vec![
        "import",
        "rn",
        "--all",
        "--capture-root",
        "capture-root",
        "--json",
    ];
    args.extend_from_slice(extra);
    let output = protodactyl(dir)
        .env("PROTODACTYL_NOW", NOW)
        .args(args)
        .output()
        .unwrap();
    let value = json_out(&output);
    (output, value)
}

fn strings(value: &Value) -> Vec<&str> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect()
}

fn read_json(path: impl AsRef<Path>) -> Value {
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

fn design_tree(dir: &Path) -> Vec<(String, Vec<u8>)> {
    read_tree(dir)
        .into_iter()
        .filter(|(path, _)| {
            !path.starts_with("design/.protodactyl/captures")
                && path != "design/.protodactyl/history.json"
                && path != "design/.protodactyl/write.lock"
        })
        .collect()
}

#[test]
fn all_import_is_one_commit() {
    let dir = project(
        &[
            "app/index.tsx",
            "app/welcome.tsx",
            "app/settings/profile.tsx",
            "app/user/[id].tsx",
            "app/broken.tsx",
            "app/_layout.tsx",
        ],
        &["index", "welcome", "settings-profile", "user-id"],
    );
    set_params(dir.path(), json!({"/user/[id]": {"id": "7"}}));
    let (output, v) = run(dir.path(), &["--tokens", "infer"]);
    assert_eq!(output.status.code(), Some(4), "{v}");
    assert_eq!(v["ok"], true, "{v}");
    let data = &v["data"];
    assert_eq!(
        strings(&data["imported"]),
        vec!["index", "settings-profile", "user-id", "welcome"]
    );
    let skipped = data["skipped"].as_array().unwrap();
    assert_eq!(skipped.len(), 1, "{data}");
    assert_eq!(skipped[0]["screen"], "broken");
    assert_eq!(skipped[0]["route"], "/broken");
    assert!(
        skipped[0]["reason"].as_str().unwrap().contains("capture"),
        "{data}"
    );
    assert_eq!(
        data["report"],
        format!("design/.protodactyl/imports/{STAMP}-all/summary")
    );

    for screen in ["index", "settings-profile", "user-id", "welcome"] {
        let file = dir.path().join(format!("design/screens/{screen}.json"));
        let json = read_json(&file);
        assert_eq!(json["id"], screen);
        assert!(
            dir.path()
                .join(format!("design/assets/images/imported/{screen}/hero.png"))
                .is_file(),
            "{screen}"
        );
        assert!(
            dir.path()
                .join(format!(
                    "design/.protodactyl/imports/{STAMP}-{screen}/report.json"
                ))
                .is_file(),
            "{screen}"
        );
    }
    assert!(!dir.path().join("design/screens/broken.json").exists());
    assert!(
        !dir.path()
            .join("design/assets/images/imported/broken")
            .exists()
    );

    let tokens = std::fs::read_to_string(dir.path().join("design/tokens.json")).unwrap();
    assert!(tokens.contains("\"color\""), "{tokens}");

    let manifest = read_json(dir.path().join("design/protodactyl.json"));
    let rn = &manifest["capture"]["rn"];
    assert_eq!(rn["routes"]["index"], "/");
    assert_eq!(rn["routes"]["welcome"], "/welcome");
    assert_eq!(rn["routes"]["settings-profile"], "/settings/profile");
    assert_eq!(rn["routes"]["user-id"], "/user/7");
    assert!(rn["routes"].get("broken").is_none());
    assert_eq!(rn["params"]["/user/[id]"]["id"], "7");

    let summary = dir
        .path()
        .join(format!("design/.protodactyl/imports/{STAMP}-all/summary"));
    let report = read_json(summary.join("report.json"));
    assert_eq!(
        strings(
            &report["imported"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| r["screen"].clone())
                .collect::<Vec<_>>()
                .into()
        ),
        vec!["index", "settings-profile", "user-id", "welcome"]
    );
    assert_eq!(report["skipped"][0]["screen"], "broken");
    assert!(!report["tokens"]["inferred"].as_array().unwrap().is_empty());
    let md = std::fs::read_to_string(summary.join("report.md")).unwrap();
    for needle in [
        "index",
        "welcome",
        "broken",
        "Inferred tokens",
        "color.primary",
    ] {
        assert!(md.contains(needle), "{needle}: {md}");
    }
    assert!(data["tokens"]["inferred"].as_u64().unwrap() > 0, "{data}");
}

#[test]
fn a_failing_batch_writes_nothing_for_any_screen() {
    let dir = project(&["app/index.tsx", "app/welcome.tsx"], &["index", "welcome"]);
    let clash = dir
        .path()
        .join("design/assets/images/imported/welcome/hero.png");
    std::fs::create_dir_all(clash.parent().unwrap()).unwrap();
    std::fs::write(&clash, b"keep").unwrap();
    let before = design_tree(dir.path());
    let (output, v) = run(dir.path(), &["--tokens", "infer"]);
    assert_ne!(output.status.code(), Some(0), "{v}");
    assert_eq!(v["ok"], false, "{v}");
    assert_eq!(design_tree(dir.path()), before);
    assert!(!dir.path().join("design/screens/index.json").exists());

    std::fs::remove_file(&clash).unwrap();
    std::fs::remove_dir(clash.parent().unwrap()).unwrap();
    let (output, v) = run(dir.path(), &["--tokens", "infer"]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert!(dir.path().join("design/screens/index.json").is_file());
    assert!(dir.path().join("design/screens/welcome.json").is_file());
}

#[test]
fn every_route_failing_is_a_capture_failure_and_writes_nothing() {
    let dir = project(&["app/index.tsx", "app/welcome.tsx"], &[]);
    let before = design_tree(dir.path());
    let (output, v) = run(dir.path(), &[]);
    assert_eq!(output.status.code(), Some(4), "{v}");
    assert_eq!(v["error"]["code"], "CAPTURE_FAILED", "{v}");
    assert_eq!(design_tree(dir.path()), before);
}

#[test]
fn existing_screens_skipped_without_replace() {
    let dir = project(&["app/home.tsx", "app/welcome.tsx"], &["home", "welcome"]);
    let home = dir.path().join("design/screens/home.json");
    let original = std::fs::read(&home).unwrap();

    let (output, v) = run(dir.path(), &[]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_eq!(strings(&v["data"]["imported"]), vec!["welcome"]);
    let skipped = v["data"]["skipped"].as_array().unwrap();
    assert_eq!(skipped.len(), 1, "{v}");
    assert_eq!(skipped[0]["screen"], "home");
    assert_eq!(
        skipped[0]["reason"],
        "screen already exists; pass --replace"
    );
    assert_eq!(std::fs::read(&home).unwrap(), original);
    let manifest = read_json(dir.path().join("design/protodactyl.json"));
    assert!(manifest["capture"]["rn"]["routes"].get("home").is_none());
    assert_eq!(manifest["capture"]["rn"]["routes"]["welcome"], "/welcome");

    let replaced = project(&["app/home.tsx", "app/welcome.tsx"], &["home", "welcome"]);
    let (output, v) = run(replaced.path(), &["--replace"]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_eq!(strings(&v["data"]["imported"]), vec!["home", "welcome"]);
    assert!(v["data"]["skipped"].as_array().unwrap().is_empty());
    let after = std::fs::read(replaced.path().join("design/screens/home.json")).unwrap();
    assert_ne!(after, original);
    let manifest = read_json(replaced.path().join("design/protodactyl.json"));
    assert_eq!(manifest["capture"]["rn"]["routes"]["home"], "/home");
}

#[test]
fn replace_skips_a_referenced_screen_unless_cascade() {
    let dir = project(&["app/home.tsx", "app/welcome.tsx"], &["home", "welcome"]);
    std::fs::write(
        dir.path().join("design/flows.json"),
        "{
  \"schema\": \"protodactyl/1\",
  \"start\": \"home\",
  \"links\": []
}
",
    )
    .unwrap();
    let home = dir.path().join("design/screens/home.json");
    let original = std::fs::read(&home).unwrap();

    let (output, v) = run(dir.path(), &["--replace"]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_eq!(strings(&v["data"]["imported"]), vec!["welcome"]);
    let skipped = v["data"]["skipped"].as_array().unwrap();
    assert_eq!(skipped.len(), 1, "{v}");
    assert_eq!(skipped[0]["screen"], "home");
    assert!(
        skipped[0]["reason"]
            .as_str()
            .unwrap()
            .contains("referenced"),
        "{v}"
    );
    assert_eq!(std::fs::read(&home).unwrap(), original);

    let (output, v) = run(dir.path(), &["--replace", "--cascade"]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_eq!(strings(&v["data"]["imported"]), vec!["home", "welcome"]);
    assert_ne!(std::fs::read(&home).unwrap(), original);
    let flows = std::fs::read_to_string(dir.path().join("design/flows.json")).unwrap();
    assert!(!flows.contains("\"start\""), "{flows}");
}

#[test]
fn the_same_capture_root_twice_gives_identical_output() {
    let files = [
        "app/index.tsx",
        "app/welcome.tsx",
        "app/settings/profile.tsx",
    ];
    let captured = ["index", "welcome", "settings-profile"];
    let first = project(&files, &captured);
    let second = project(&files, &captured);
    let (a, av) = run(first.path(), &["--tokens", "infer"]);
    let (b, bv) = run(second.path(), &["--tokens", "infer"]);
    assert_eq!(a.status.code(), Some(0), "{av}");
    assert_eq!(b.status.code(), Some(0), "{bv}");
    assert_eq!(av["data"], bv["data"]);
    let tree_a = design_tree(first.path());
    assert!(tree_a.len() > 10);
    assert_eq!(tree_a, design_tree(second.path()));

    let third = project(&files, &captured);
    let fourth = project(&files, &captured);
    let (_, dry_a) = run(third.path(), &["--tokens", "infer", "--dry-run"]);
    let (_, dry_b) = run(fourth.path(), &["--tokens", "infer", "--dry-run"]);
    assert!(
        dry_a["data"]["diff"]
            .as_str()
            .unwrap()
            .contains("screens/index.json")
    );
    assert_eq!(dry_a["data"]["diff"], dry_b["data"]["diff"]);
    assert!(!third.path().join("design/screens/index.json").exists());
    assert_eq!(dry_a["data"]["report"], Value::Null);
}

#[test]
fn the_font_note_names_every_text_and_points_to_no_report() {
    for dry in [true, false] {
        let dir = project(&["app/welcome.tsx"], &["welcome"]);
        let path = dir.path().join("capture-root/welcome/capture.json");
        let mut capture = read_json(&path);
        let children = capture["elements"][0]["children"].as_array_mut().unwrap();
        let mut title = children[0].clone();
        title["style"]["fontFamily"] = json!("Arial");
        title["style"]["fontSize"] = json!(14.0);
        title["style"]["lineHeight"] = json!(20.0);
        for i in 0..14 {
            let mut line = title.clone();
            line["id"] = json!(format!("line-{i}"));
            line["bounds"] = json!([24.0, 430.0 + 24.0 * f64::from(i), 172.0, 20.0]);
            children.push(line);
        }
        std::fs::write(&path, serde_json::to_vec_pretty(&capture).unwrap()).unwrap();
        let extra: &[&str] = if dry { &["--dry-run"] } else { &[] };
        let (output, v) = run(dir.path(), extra);
        assert_eq!(output.status.code(), Some(0), "{v}");
        let notes: Vec<&str> = v["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|w| w["message"].as_str())
            .filter(|m| m.starts_with("font not available: "))
            .collect();
        assert_eq!(notes.len(), 1, "{v}");
        assert!(!notes[0].contains("report.md"), "{}", notes[0]);
        for i in 0..14 {
            assert!(notes[0].contains(&format!("line-{i}")), "{i} {}", notes[0]);
        }
    }
}

#[test]
fn usage_errors_for_all() {
    let dir = project(&["app/index.tsx"], &["index"]);
    let cases: [(&[&str], &str); 4] = [
        (&["import", "rn", "--json"], "USAGE"),
        (&["import", "rn", "index", "--all", "--json"], "USAGE"),
        (
            &["import", "rn", "index", "--capture-root", "x", "--json"],
            "USAGE",
        ),
        (&["import", "web", "--all", "--json"], "USAGE"),
    ];
    for (args, code) in cases {
        let output = protodactyl(dir.path()).args(args).output().unwrap();
        assert_eq!(output.status.code(), Some(1), "{args:?}");
        assert_eq!(json_out(&output)["error"]["code"], code, "{args:?}");
    }
    let bare = project(&[], &[]);
    let (output, v) = run(bare.path(), &[]);
    assert_eq!(output.status.code(), Some(1), "{v}");
    assert_eq!(v["error"]["code"], "USAGE");
    assert!(
        v["error"]["message"].as_str().unwrap().contains("app"),
        "{v}"
    );
}

#[test]
fn src_app_is_scanned_when_app_is_absent() {
    let dir = project(
        &["src/app/index.tsx", "src/app/about.tsx"],
        &["index", "about"],
    );
    let (output, v) = run(dir.path(), &[]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_eq!(strings(&v["data"]["imported"]), vec!["index", "about"]);
    let skipped_none = v["data"]["skipped"].as_array().unwrap().is_empty();
    assert!(skipped_none, "{v}");
}

#[test]
fn a_screen_named_all_keeps_its_report_apart_from_the_summary() {
    let dir = project(&["app/index.tsx", "app/all.tsx"], &["index", "all"]);
    let (output, v) = run(dir.path(), &[]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_eq!(
        v["data"]["report"],
        format!("design/.protodactyl/imports/{STAMP}-all/summary")
    );
    let imports = dir.path().join("design/.protodactyl/imports");
    let screen_report = read_json(imports.join(format!("{STAMP}-all/report.json")));
    assert_eq!(screen_report["screen"], "all");
    assert!(screen_report.get("imported").is_none());
    let summary_dir = imports.join(format!("{STAMP}-all/summary"));
    let summary = read_json(summary_dir.join("report.json"));
    assert!(summary.get("imported").is_some());
    assert!(summary.get("screen").is_none());
    for row in summary["imported"].as_array().unwrap() {
        let link = row["report"].as_str().unwrap();
        let linked = read_json(summary_dir.join(link).join("report.json"));
        assert_eq!(linked["screen"], row["screen"], "{link}");
    }
}

#[test]
fn replace_only_overwrites_assets_of_replaced_screens() {
    let stale = |dir: &Path, screen: &str| {
        let path = dir.join(format!("design/assets/images/imported/{screen}/hero.png"));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"stale").unwrap();
        path
    };
    let dir = project(&["app/home.tsx", "app/welcome.tsx"], &["home", "welcome"]);
    let own = stale(dir.path(), "home");
    let (output, v) = run(dir.path(), &["--replace"]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_ne!(std::fs::read(&own).unwrap(), b"stale");

    let dir = project(&["app/home.tsx", "app/welcome.tsx"], &["home", "welcome"]);
    let other = stale(dir.path(), "welcome");
    let before = design_tree(dir.path());
    let (output, v) = run(dir.path(), &["--replace"]);
    assert_ne!(output.status.code(), Some(0), "{v}");
    assert_eq!(v["ok"], false, "{v}");
    assert_eq!(std::fs::read(&other).unwrap(), b"stale");
    assert_eq!(design_tree(dir.path()), before);
}

#[test]
fn all_failing_keeps_every_failure_in_the_error_details() {
    let dir = project(
        &["app/index.tsx", "app/welcome.tsx", "app/(g)/settings.tsx"],
        &[],
    );
    let (output, v) = run(dir.path(), &[]);
    assert_eq!(output.status.code(), Some(4), "{v}");
    assert_eq!(v["error"]["code"], "CAPTURE_FAILED");
    let skipped = v["error"]["details"]["skipped"].as_array().unwrap();
    let screens: Vec<&str> = skipped
        .iter()
        .map(|r| r["screen"].as_str().unwrap())
        .collect();
    assert_eq!(screens, vec!["index", "settings", "welcome"]);
    assert!(skipped.iter().all(|r| r["reason"].as_str().is_some()));
}

#[test]
fn a_route_collision_is_reported_through_the_cli() {
    let dir = project(&["app/index.tsx", "app/(tabs)/index.tsx"], &["index"]);
    let (output, v) = run(dir.path(), &[]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_eq!(strings(&v["data"]["imported"]), vec!["index"]);
    let skipped = v["data"]["skipped"].as_array().unwrap();
    assert_eq!(skipped.len(), 1, "{v}");
    assert_eq!(skipped[0]["file"], "app/index.tsx");
    assert_eq!(
        skipped[0]["reason"],
        "route collision with app/(tabs)/index.tsx"
    );
}

#[test]
fn nested_groups_import_as_the_plain_route() {
    let dir = project(&["app/(a)/(b)/x.tsx"], &["x"]);
    let (output, v) = run(dir.path(), &[]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_eq!(v["data"]["routes"]["x"], "/x");
    let manifest = read_json(dir.path().join("design/protodactyl.json"));
    assert_eq!(manifest["capture"]["rn"]["routes"]["x"], "/x");
}

#[test]
fn tokens_match_in_all_uses_existing_tokens_and_writes_none() {
    let dir = copy_fixture("import");
    touch(dir.path(), &["app/index.tsx", "app/welcome.tsx"]);
    for screen in ["index", "welcome"] {
        copy_dir(
            &fixture_path("import/captures/welcome"),
            &dir.path().join("capture-root").join(screen),
        );
    }
    let tokens_path = dir.path().join("design/tokens.json");
    let tokens_before = std::fs::read(&tokens_path).unwrap();
    let (output, v) = run(dir.path(), &["--tokens", "match"]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_eq!(strings(&v["data"]["imported"]), vec!["index", "welcome"]);
    let tokens = &v["data"]["tokens"];
    assert_eq!(tokens["inferred"], 0, "{v}");
    let seen = tokens["matched"].as_u64().unwrap() + tokens["unmatched"].as_u64().unwrap();
    assert!(seen > 0, "{v}");
    assert_eq!(std::fs::read(&tokens_path).unwrap(), tokens_before);
    let warned = v["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|w| w["code"] == "IMPORT_UNMATCHED_VALUE")
        .count() as u64;
    assert_eq!(warned, tokens["unmatched"].as_u64().unwrap(), "{v}");
}

#[test]
fn a_windows_reserved_route_name_is_skipped() {
    let dir = project(&["app/index.tsx", "app/aux.tsx"], &["index"]);
    let (output, v) = run(dir.path(), &[]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_eq!(strings(&v["data"]["imported"]), vec!["index"]);
    let skipped = v["data"]["skipped"].as_array().unwrap();
    assert_eq!(skipped.len(), 1, "{v}");
    assert_eq!(skipped[0]["file"], "app/aux.tsx");
    assert_eq!(skipped[0]["reason"], "no usable screen id");
    assert!(!dir.path().join("design/screens/aux.json").exists());
}

#[test]
fn a_route_in_a_windows_reserved_folder_is_skipped_and_reported() {
    let dir = project(
        &["app/index.tsx", "app/con/index.tsx", "app/nul/deep.tsx"],
        &["index"],
    );
    let (output, v) = run(dir.path(), &[]);
    assert_eq!(strings(&v["data"]["imported"]), vec!["index"], "{v}");
    let skipped = v["data"]["skipped"].as_array().unwrap();
    assert_eq!(skipped.len(), 2, "{v}");
    assert_eq!(skipped[0]["file"], "app/con/index.tsx");
    assert_eq!(skipped[0]["reason"], "no usable screen id");
    assert_eq!(skipped[1]["screen"], "nul-deep");
    assert_eq!(output.status.code(), Some(4), "{v}");
}

fn skew_viewport(dir: &Path, screen: &str) {
    let path = dir.join("capture-root").join(screen).join("capture.json");
    let mut capture = read_json(&path);
    capture["viewport"]["width"] = json!(400.0);
    std::fs::write(path, serde_json::to_vec_pretty(&capture).unwrap()).unwrap();
}

#[test]
fn a_viewport_mismatch_skips_the_route_and_the_rest_commit() {
    let dir = project(
        &["app/index.tsx", "app/welcome.tsx", "app/odd.tsx"],
        &["index", "welcome", "odd"],
    );
    skew_viewport(dir.path(), "odd");
    let (output, v) = run(dir.path(), &["--tokens", "infer"]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_eq!(v["ok"], true, "{v}");
    assert_eq!(strings(&v["data"]["imported"]), vec!["index", "welcome"]);
    let skipped = v["data"]["skipped"].as_array().unwrap();
    assert_eq!(skipped.len(), 1, "{v}");
    assert_eq!(skipped[0]["screen"], "odd");
    assert!(
        skipped[0]["reason"]
            .as_str()
            .unwrap()
            .contains("does not match device"),
        "{v}"
    );
    assert!(dir.path().join("design/screens/welcome.json").is_file());
    assert!(!dir.path().join("design/screens/odd.json").exists());
}

#[test]
fn a_capture_failure_next_to_a_viewport_mismatch_still_exits_4() {
    let dir = project(
        &["app/index.tsx", "app/odd.tsx", "app/missing.tsx"],
        &["index", "odd"],
    );
    skew_viewport(dir.path(), "odd");
    let (output, v) = run(dir.path(), &[]);
    assert_eq!(output.status.code(), Some(4), "{v}");
    assert_eq!(strings(&v["data"]["imported"]), vec!["index"]);
    assert_eq!(v["data"]["skipped"].as_array().unwrap().len(), 2, "{v}");
}

#[test]
fn nothing_imported_with_a_viewport_mismatch_and_a_capture_failure_exits_4() {
    let dir = project(&["app/odd.tsx", "app/missing.tsx"], &["odd"]);
    skew_viewport(dir.path(), "odd");
    let (output, v) = run(dir.path(), &[]);
    assert_eq!(output.status.code(), Some(4), "{v}");
    assert_eq!(v["error"]["code"], "CAPTURE_FAILED", "{v}");
    assert_eq!(
        v["error"]["details"]["skipped"].as_array().unwrap().len(),
        2
    );
}

#[test]
fn nothing_imported_with_only_a_viewport_mismatch_exits_with_its_own_code() {
    let dir = project(&["app/odd.tsx"], &["odd"]);
    skew_viewport(dir.path(), "odd");
    let (output, v) = run(dir.path(), &[]);
    assert_eq!(output.status.code(), Some(1), "{v}");
    assert_eq!(v["error"]["code"], "USAGE", "{v}");
}

#[test]
fn collisions_and_escaped_strings_reach_the_all_summary() {
    let dir = copy_fixture("import");
    touch(
        dir.path(),
        &["app/my_page.tsx", "app/user/[id].tsx", "app/index.tsx"],
    );
    for screen in ["my-page", "index"] {
        copy_dir(
            &fixture_path("import/captures/welcome"),
            &dir.path().join("capture-root").join(screen),
        );
    }
    let (output, v) = run(dir.path(), &["--tokens", "infer"]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert!(
        v["data"]["tokens"]["collisions"].as_u64().unwrap() > 0,
        "{v}"
    );
    let summary = dir
        .path()
        .join(format!("design/.protodactyl/imports/{STAMP}-all/summary"));
    let json = read_json(summary.join("report.json"));
    let collisions = json["tokens"]["collisions"].as_array().unwrap();
    assert!(!collisions.is_empty(), "{json}");
    let md = std::fs::read_to_string(summary.join("report.md")).unwrap();
    assert!(md.contains("Token collisions"), "{md}");
    for c in collisions {
        let assigned = c["assigned"].as_str().unwrap();
        assert!(
            md.contains(&assigned.replace('_', "\\_")),
            "{assigned}: {md}"
        );
    }
    assert!(md.contains("app/my\\_page.tsx"), "{md}");
    assert!(!md.contains("app/my_page.tsx"), "{md}");
    assert!(md.contains("app/user/\\[id\\].tsx"), "{md}");
    assert!(!md.contains("/[id]"), "{md}");
}
