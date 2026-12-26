mod common;

use std::path::{Path, PathBuf};

use common::{
    FakeFlutter, copy_fixture, fake_flutter_name, fixture_path, json_out, path_flutter_name,
    path_with, protodactyl,
};
use protodactyl_render::{Image, decode_png, encode_png};
use serde_json::Value;

const PUBSPEC: &str = "name: acme_app\nenvironment:\n  sdk: ^3.14.3\ndependencies:\n  flutter:\n    sdk: flutter\ndev_dependencies:\n  flutter_test:\n    sdk: flutter\n";

const HINT: &str = "install Flutter and make sure flutter is on PATH, or set PROTODACTYL_FLUTTER";

fn app() -> tempfile::TempDir {
    let d = copy_fixture("compare");
    std::fs::write(d.path().join("pubspec.yaml"), PUBSPEC).unwrap();
    std::fs::create_dir_all(d.path().join("lib")).unwrap();
    std::fs::write(d.path().join("lib/main.dart"), "void main() {}\n").unwrap();
    d
}

fn add_state(root: &Path, screen: &str, state: &str) {
    let path = root.join(format!("design/screens/{screen}.json"));
    let mut value: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    value["states"] = serde_json::json!({ state: {"overrides": []} });
    std::fs::write(&path, serde_json::to_vec_pretty(&value).unwrap()).unwrap();
}

fn write_test_file(root: &Path, screen: &str) {
    let dir = root.join("test/protodactyl");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join(format!(
            "{}_protodactyl_test.dart",
            screen.replace('-', "_")
        )),
        "void main() {}\n",
    )
    .unwrap();
}

fn capture_out(root: &Path, screen_state: &str) -> PathBuf {
    root.join("design/.protodactyl/captures/flutter")
        .join(screen_state)
}

fn payload(work: &Path) -> (PathBuf, PathBuf) {
    let source = fixture_path("compare/captures/clean");
    let mut value: Value =
        serde_json::from_slice(&std::fs::read(source.join("capture.json")).unwrap()).unwrap();
    value["source"] = "flutter-host".into();
    value["image"] = "screen.png".into();
    value["adapter"] = serde_json::json!({"name": "protodactyl_flutter", "version": "0.1.0"});
    let json = work.join("capture.json");
    std::fs::write(&json, serde_json::to_vec_pretty(&value).unwrap()).unwrap();
    let png = work.join("screen.png");
    std::fs::copy(source.join("capture.png"), &png).unwrap();
    (json, png)
}

fn slashes(text: &str) -> String {
    text.replace('\\', "/")
}

fn strings(value: &Value) -> Vec<&str> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect()
}

fn scaffold(dir: &Path, args: &[&str]) -> (std::process::Output, Value) {
    let mut all = vec!["scaffold", "flutter"];
    all.extend_from_slice(args);
    all.push("--json");
    let output = protodactyl(dir).args(all).output().unwrap();
    let v = json_out(&output);
    (output, v)
}

#[test]
fn scaffold_writes_test_and_next_steps() {
    let d = app();
    add_state(d.path(), "login", "error");
    let (output, v) = scaffold(d.path(), &["login"]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_eq!(
        strings(&v["data"]["files"]),
        vec!["test/protodactyl/login_protodactyl_test.dart"]
    );
    let text = std::fs::read_to_string(
        d.path()
            .join("test/protodactyl/login_protodactyl_test.dart"),
    )
    .unwrap();
    assert!(
        text.contains("import 'package:protodactyl_flutter/protodactyl_flutter.dart';"),
        "{text}"
    );
    assert!(!text.contains("acme_app"), "{text}");
    assert!(text.contains("protodactylCapture("), "{text}");
    assert!(text.contains("name: 'login'"), "{text}");
    assert!(
        text.contains("'default': () => const Placeholder(),"),
        "{text}"
    );
    assert!(
        text.contains("'error': () => const Placeholder(),"),
        "{text}"
    );
    assert!(text.find("'default'").unwrap() < text.find("'error'").unwrap());
    assert_eq!(
        std::fs::read_to_string(d.path().join("pubspec.yaml")).unwrap(),
        PUBSPEC
    );
    let next = strings(&v["data"]["next"]);
    assert!(
        next.iter()
            .any(|n| n.starts_with("flutter pub add --dev protodactyl_flutter --path ")),
        "{next:?}"
    );
    assert!(next.iter().any(|n| n.contains("--git-url")), "{next:?}");
    assert!(
        next.contains(&"protodactyl capture flutter login"),
        "{next:?}"
    );
    assert_eq!(v["data"]["tagging"], "key: const ValueKey('<id>')", "{v}");
}

#[test]
fn scaffold_never_imports_the_app() {
    let d = app();
    let (output, v) = scaffold(d.path(), &["login"]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    let text = std::fs::read_to_string(
        d.path()
            .join("test/protodactyl/login_protodactyl_test.dart"),
    )
    .unwrap();
    assert!(!text.contains("acme_app"), "{text}");
}

#[test]
fn scaffold_without_pubspec_is_usage() {
    let d = copy_fixture("compare");
    let (output, v) = scaffold(d.path(), &["login"]);
    assert_eq!(output.status.code(), Some(1), "{v}");
    assert_eq!(v["error"]["code"], "USAGE");
    assert!(!d.path().join("test").exists());
}

#[test]
fn scaffold_unknown_screen_gets_default_state_and_a_note() {
    let d = app();
    let output = protodactyl(d.path())
        .args(["scaffold", "flutter", "brand-new", "--json"])
        .output()
        .unwrap();
    let v = json_out(&output);
    assert_eq!(output.status.code(), Some(0), "{v}");
    let notes = strings(&v["data"]["notes"]);
    assert_eq!(notes.len(), 1, "{v}");
    assert!(notes[0].contains("brand-new"), "{notes:?}");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains(notes[0]),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = std::fs::read_to_string(
        d.path()
            .join("test/protodactyl/brand_new_protodactyl_test.dart"),
    )
    .unwrap();
    assert_eq!(text.matches("const Placeholder()").count(), 1, "{text}");
    assert!(text.contains("name: 'brand-new'"), "{text}");
}

#[test]
fn hyphenated_screen_is_scaffolded_and_captured_under_one_file_name() {
    let d = app();
    let (output, v) = scaffold(d.path(), &["brand-new"]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_eq!(
        strings(&v["data"]["files"]),
        vec!["test/protodactyl/brand_new_protodactyl_test.dart"]
    );
    assert!(
        !d.path()
            .join("test/protodactyl/brand-new_protodactyl_test.dart")
            .exists()
    );
    let mut screen: Value =
        serde_json::from_slice(&std::fs::read(d.path().join("design/screens/login.json")).unwrap())
            .unwrap();
    screen["id"] = "brand-new".into();
    std::fs::write(
        d.path().join("design/screens/brand-new.json"),
        serde_json::to_vec_pretty(&screen).unwrap(),
    )
    .unwrap();
    let bin = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let record = work.path().join("record.txt");
    let (json, png) = payload(work.path());
    let out = capture_out(d.path(), "brand-new@default");
    let fake = FakeFlutter::new()
        .record(&record)
        .out(&out)
        .copy(&json, "capture.json")
        .copy(&png, "screen.png")
        .install(bin.path(), fake_flutter_name());
    let (output, v) = capture(d.path(), &fake, &["brand-new"]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    let recorded = std::fs::read_to_string(&record).unwrap();
    assert!(
        recorded.contains("test/protodactyl/brand_new_protodactyl_test.dart"),
        "{recorded}"
    );
}

#[test]
fn scaffold_known_screen_has_no_note() {
    let d = app();
    let (output, v) = scaffold(d.path(), &["login"]);
    assert!(v["data"].get("notes").is_none(), "{v}");
    assert!(!String::from_utf8_lossy(&output.stderr).contains("note"));
}

#[test]
fn scaffold_refuses_overwrite_without_force() {
    let d = app();
    let (first, v) = scaffold(d.path(), &["login"]);
    assert_eq!(first.status.code(), Some(0), "{v}");
    let target = d
        .path()
        .join("test/protodactyl/login_protodactyl_test.dart");
    std::fs::write(&target, "edited\n").unwrap();
    let (second, v) = scaffold(d.path(), &["login"]);
    assert_eq!(second.status.code(), Some(1), "{v}");
    assert_eq!(v["error"]["code"], "USAGE");
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "edited\n");
    let (third, v) = scaffold(d.path(), &["login", "--force"]);
    assert_eq!(third.status.code(), Some(0), "{v}");
    assert!(
        std::fs::read_to_string(&target)
            .unwrap()
            .contains("protodactylCapture(")
    );
}

#[test]
fn scaffold_rejects_a_state_ref() {
    let d = app();
    let (output, v) = scaffold(d.path(), &["login@error"]);
    assert_eq!(output.status.code(), Some(1), "{v}");
    assert_eq!(v["error"]["code"], "USAGE");
}

#[test]
fn scaffold_adapter_path_edits_pubspec() {
    let d = app();
    let adapter = tempfile::tempdir().unwrap();
    std::fs::write(
        adapter.path().join("pubspec.yaml"),
        "name: protodactyl_flutter\n",
    )
    .unwrap();
    let arg = adapter.path().to_string_lossy().into_owned();
    let (output, v) = scaffold(d.path(), &["login", "--adapter-path", &arg]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert!(
        strings(&v["data"]["files"]).contains(&"pubspec.yaml"),
        "{v}"
    );
    let pubspec = std::fs::read_to_string(d.path().join("pubspec.yaml")).unwrap();
    assert_eq!(pubspec.matches("dev_dependencies:").count(), 1, "{pubspec}");
    assert!(
        pubspec.contains("  protodactyl_flutter:\n    path: \""),
        "{pubspec}"
    );
    assert!(
        pubspec.contains("  flutter_test:\n    sdk: flutter\n"),
        "{pubspec}"
    );
    let next = strings(&v["data"]["next"]);
    assert_eq!(next[0], "flutter pub get", "{next:?}");
    assert!(!next.iter().any(|n| n.contains("pub add")), "{next:?}");
    let (again, v) = scaffold(d.path(), &["login", "--adapter-path", &arg, "--force"]);
    assert_eq!(again.status.code(), Some(0), "{v}");
    let pubspec = std::fs::read_to_string(d.path().join("pubspec.yaml")).unwrap();
    assert_eq!(
        pubspec.matches("protodactyl_flutter:").count(),
        1,
        "{pubspec}"
    );
}

#[test]
fn scaffold_adapter_path_adds_a_section_when_there_is_none() {
    let d = app();
    std::fs::write(
        d.path().join("pubspec.yaml"),
        "name: acme_app\ndependencies:\n  flutter:\n    sdk: flutter\n",
    )
    .unwrap();
    let adapter = tempfile::tempdir().unwrap();
    std::fs::write(
        adapter.path().join("pubspec.yaml"),
        "name: protodactyl_flutter\n",
    )
    .unwrap();
    let arg = adapter.path().to_string_lossy().into_owned();
    let (output, v) = scaffold(d.path(), &["login", "--adapter-path", &arg]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    let pubspec = std::fs::read_to_string(d.path().join("pubspec.yaml")).unwrap();
    assert!(
        pubspec.contains("\ndev_dependencies:\n  protodactyl_flutter:\n    path: \""),
        "{pubspec}"
    );
}

#[test]
fn scaffold_refuses_a_dev_dependencies_section_it_cannot_edit() {
    let d = app();
    let flow = "name: acme_app\ndev_dependencies: {flutter_test: {sdk: flutter}}\n";
    std::fs::write(d.path().join("pubspec.yaml"), flow).unwrap();
    let adapter = tempfile::tempdir().unwrap();
    std::fs::write(
        adapter.path().join("pubspec.yaml"),
        "name: protodactyl_flutter\n",
    )
    .unwrap();
    let arg = adapter.path().to_string_lossy().into_owned();
    let (output, v) = scaffold(d.path(), &["login", "--adapter-path", &arg]);
    assert_eq!(output.status.code(), Some(1), "{v}");
    assert_eq!(v["error"]["code"], "USAGE");
    let hint = slashes(v["error"]["hint"].as_str().unwrap());
    assert!(
        hint.starts_with("run flutter pub add --dev protodactyl_flutter --path ")
            && hint.contains("protodactyl_flutter"),
        "{hint}"
    );
    assert_eq!(
        std::fs::read_to_string(d.path().join("pubspec.yaml")).unwrap(),
        flow
    );
    assert!(!d.path().join("test/protodactyl").exists());
}

#[test]
fn scaffold_edits_a_four_space_pubspec_atomically() {
    let d = app();
    std::fs::write(
        d.path().join("pubspec.yaml"),
        "name: acme_app\ndev_dependencies:   # test only\n    flutter_test:\n        sdk: flutter\n",
    )
    .unwrap();
    let adapter = tempfile::tempdir().unwrap();
    std::fs::write(
        adapter.path().join("pubspec.yaml"),
        "name: protodactyl_flutter\n",
    )
    .unwrap();
    let arg = adapter.path().to_string_lossy().into_owned();
    let (output, v) = scaffold(d.path(), &["login", "--adapter-path", &arg]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    let pubspec = std::fs::read_to_string(d.path().join("pubspec.yaml")).unwrap();
    assert!(
        pubspec.contains(
            "dev_dependencies:   # test only\n    protodactyl_flutter:\n        path: \""
        ),
        "{pubspec}"
    );
    assert!(!d.path().join("pubspec.yaml.protodactyl.tmp").exists());
}

#[test]
fn scaffold_adapter_path_without_pubspec_is_usage() {
    let d = app();
    let adapter = tempfile::tempdir().unwrap();
    let arg = adapter.path().to_string_lossy().into_owned();
    let (output, v) = scaffold(d.path(), &["login", "--adapter-path", &arg]);
    assert_eq!(output.status.code(), Some(1), "{v}");
    assert_eq!(v["error"]["code"], "USAGE");
    assert!(!d.path().join("test/protodactyl").exists());
}

fn capture(dir: &Path, flutter: &Path, args: &[&str]) -> (std::process::Output, Value) {
    let mut all = vec!["capture", "flutter"];
    all.extend_from_slice(args);
    all.push("--json");
    let output = protodactyl(dir)
        .env("PROTODACTYL_FLUTTER", flutter)
        .args(all)
        .output()
        .unwrap();
    let v = json_out(&output);
    (output, v)
}

#[test]
fn no_flutter_is_capture_failed() {
    let d = app();
    write_test_file(d.path(), "login");
    let missing = d.path().join("nowhere").join(path_flutter_name());
    let (output, v) = capture(d.path(), &missing, &["login"]);
    assert_eq!(output.status.code(), Some(4), "{v}");
    assert_eq!(v["error"]["code"], "CAPTURE_FAILED");
    assert_eq!(v["error"]["hint"], HINT, "{v}");
}

#[test]
fn no_flutter_on_path_is_capture_failed() {
    let d = app();
    write_test_file(d.path(), "login");
    let empty = tempfile::tempdir().unwrap();
    let output = protodactyl(d.path())
        .env("PATH", empty.path())
        .env_remove("PROTODACTYL_FLUTTER")
        .args(["capture", "flutter", "login", "--json"])
        .output()
        .unwrap();
    let v = json_out(&output);
    assert_eq!(output.status.code(), Some(4), "{v}");
    assert_eq!(v["error"]["hint"], HINT, "{v}");
}

#[test]
fn flutter_on_path_is_found_and_a_missing_override_does_not_fall_through() {
    let d = app();
    write_test_file(d.path(), "login");
    let bin = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let record = work.path().join("record.txt");
    let (json, png) = payload(work.path());
    let out = capture_out(d.path(), "login@default");
    FakeFlutter::new()
        .record(&record)
        .out(&out)
        .copy(&json, "capture.json")
        .copy(&png, "screen.png")
        .install(bin.path(), path_flutter_name());
    let run = |override_path: Option<&Path>| {
        let mut command = protodactyl(d.path());
        command
            .env("PATH", path_with(bin.path()))
            .args(["capture", "flutter", "login", "--json"]);
        match override_path {
            Some(path) => command.env("PROTODACTYL_FLUTTER", path),
            None => command.env_remove("PROTODACTYL_FLUTTER"),
        };
        let output = command.output().unwrap();
        let v = json_out(&output);
        (output, v)
    };
    let (output, v) = run(None);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert!(record.is_file());
    std::fs::remove_file(&record).unwrap();
    let (output, v) = run(Some(&d.path().join("missing").join(path_flutter_name())));
    assert_eq!(output.status.code(), Some(4), "{v}");
    assert!(!record.exists());
}

#[test]
fn missing_test_file_is_usage_naming_scaffold() {
    let d = app();
    let bin = tempfile::tempdir().unwrap();
    let fake = FakeFlutter::new().install(bin.path(), fake_flutter_name());
    let (output, v) = capture(d.path(), &fake, &["login"]);
    assert_eq!(output.status.code(), Some(1), "{v}");
    assert_eq!(v["error"]["code"], "USAGE");
    assert!(
        v["error"]["hint"]
            .as_str()
            .unwrap()
            .contains("protodactyl scaffold flutter login"),
        "{v}"
    );
}

#[test]
fn capture_passes_dart_defines() {
    let d = app();
    write_test_file(d.path(), "login");
    let bin = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let record = work.path().join("record.txt");
    let (json, png) = payload(work.path());
    let out = capture_out(d.path(), "login@default");
    std::fs::create_dir_all(&out).unwrap();
    for stale in ["screen.png", "capture.json", "capture-error.json"] {
        std::fs::write(out.join(stale), "stale").unwrap();
    }
    let fake = FakeFlutter::new()
        .record(&record)
        .out(&out)
        .copy(&json, "capture.json")
        .copy(&png, "screen.png")
        .install(bin.path(), fake_flutter_name());
    let (output, v) = capture(d.path(), &fake, &["login"]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_eq!(
        v["data"]["dir"],
        "design/.protodactyl/captures/flutter/login@default"
    );
    let recorded = std::fs::read_to_string(&record).unwrap();
    let args = slashes(
        &recorded
            .lines()
            .find(|l| l.starts_with("ARGS="))
            .unwrap()
            .trim()
            .replace('"', ""),
    );
    let defines_path = slashes(&out.join("defines.json").to_string_lossy());
    assert_eq!(
        args,
        format!(
            "ARGS=test test/protodactyl/login_protodactyl_test.dart --suppress-analytics --dart-define-from-file={defines_path} --reporter expanded"
        )
    );
    assert!(recorded.contains("SUPPRESS=true"), "{recorded}");
    let cwd = slashes(
        recorded
            .lines()
            .find(|l| l.starts_with("CWD="))
            .unwrap()
            .trim()
            .trim_start_matches("CWD="),
    );
    let want = slashes(&d.path().canonicalize().unwrap().to_string_lossy());
    assert!(
        want.trim_start_matches("//?/")
            .eq_ignore_ascii_case(cwd.trim_start_matches("//?/")),
        "{cwd} vs {want}"
    );
    let begin = recorded.find("DEFINES_BEGIN").unwrap() + "DEFINES_BEGIN".len();
    let end = recorded.find("DEFINES_END").unwrap();
    let defines: Value = serde_json::from_str(recorded[begin..end].trim()).unwrap();
    let mut keys: Vec<&str> = defines
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort();
    assert_eq!(
        keys,
        vec![
            "PROTODACTYL_DEVICE_JSON",
            "PROTODACTYL_OUT",
            "PROTODACTYL_SCREEN",
            "PROTODACTYL_STATE"
        ]
    );
    assert_eq!(defines["PROTODACTYL_SCREEN"], "login");
    assert_eq!(defines["PROTODACTYL_STATE"], "default");
    let out_define = defines["PROTODACTYL_OUT"].as_str().unwrap();
    assert!(!out_define.contains('\\'), "{out_define}");
    assert!(
        out_define.ends_with("design/.protodactyl/captures/flutter/login@default"),
        "{out_define}"
    );
    let device: Value =
        serde_json::from_str(defines["PROTODACTYL_DEVICE_JSON"].as_str().unwrap()).unwrap();
    assert_eq!(device["id"], "pixel-8");
    assert_eq!(device["width"], 412);
    assert_eq!(device["height"], 915);
    assert_eq!(device["density"], 2.625);
    assert_eq!(device["platform"], "android");
    assert!(!out.join("defines.json").exists());
    assert!(!out.join("capture-error.json").exists());
    assert_ne!(std::fs::read(out.join("screen.png")).unwrap(), b"stale");
}

#[test]
fn capture_state_goes_into_the_defines() {
    let d = app();
    add_state(d.path(), "login", "error");
    write_test_file(d.path(), "login");
    let bin = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let record = work.path().join("record.txt");
    let out = capture_out(d.path(), "login@error");
    let fake = FakeFlutter::new()
        .record(&record)
        .out(&out)
        .install(bin.path(), fake_flutter_name());
    let (output, v) = capture(d.path(), &fake, &["login@error"]);
    assert_eq!(output.status.code(), Some(4), "{v}");
    let recorded = std::fs::read_to_string(&record).unwrap();
    let begin = recorded.find("DEFINES_BEGIN").unwrap() + "DEFINES_BEGIN".len();
    let end = recorded.find("DEFINES_END").unwrap();
    let defines: Value = serde_json::from_str(recorded[begin..end].trim()).unwrap();
    assert_eq!(defines["PROTODACTYL_STATE"], "error", "{recorded}");
}

#[test]
fn stale_outputs_are_removed_before_the_run() {
    let d = app();
    write_test_file(d.path(), "login");
    let bin = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let (json, png) = payload(work.path());
    let out = capture_out(d.path(), "login@default");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::copy(&json, out.join("capture.json")).unwrap();
    std::fs::copy(&png, out.join("screen.png")).unwrap();
    std::fs::write(out.join("capture-error.json"), "{}").unwrap();
    let fake = FakeFlutter::new().install(bin.path(), fake_flutter_name());
    let (output, v) = capture(d.path(), &fake, &["login"]);
    assert_eq!(output.status.code(), Some(4), "{v}");
    assert_eq!(v["error"]["code"], "CAPTURE_FAILED");
    assert!(!out.join("capture.json").exists());
    assert!(!out.join("screen.png").exists());
    assert!(!out.join("capture-error.json").exists());
}

#[test]
fn failed_test_is_capture_failed_with_log() {
    let d = app();
    write_test_file(d.path(), "login");
    let bin = tempfile::tempdir().unwrap();
    let fake = FakeFlutter::new()
        .lines(100)
        .exit(1)
        .install(bin.path(), fake_flutter_name());
    let (output, v) = capture(d.path(), &fake, &["login"]);
    assert_eq!(output.status.code(), Some(4), "{v}");
    assert_eq!(v["error"]["code"], "CAPTURE_FAILED");
    let log = v["error"]["details"]["log"].as_str().unwrap();
    let lines: Vec<&str> = log.lines().map(str::trim).collect();
    assert!(lines.contains(&"log line 1"), "{log}");
    assert!(lines.contains(&"log line 30"), "{log}");
    assert!(!lines.contains(&"log line 31"), "{log}");
    assert!(!lines.contains(&"log line 70"), "{log}");
    assert!(lines.contains(&"log line 71"), "{log}");
    assert!(lines.contains(&"log line 100"), "{log}");
    assert!(
        v["error"]["hint"]
            .as_str()
            .unwrap()
            .contains("flutter test"),
        "{v}"
    );
}

#[test]
fn short_log_is_kept_whole() {
    let d = app();
    write_test_file(d.path(), "login");
    let bin = tempfile::tempdir().unwrap();
    let fake = FakeFlutter::new()
        .lines(10)
        .exit(1)
        .install(bin.path(), fake_flutter_name());
    let (_, v) = capture(d.path(), &fake, &["login"]);
    let log = v["error"]["details"]["log"].as_str().unwrap();
    assert_eq!(
        log.lines().filter(|l| l.contains("log line")).count(),
        10,
        "{log}"
    );
}

#[test]
fn capture_error_file_wins_over_the_log() {
    let codes = [
        "font_not_loaded",
        "unknown_state",
        "pump_exception",
        "pending_timer",
        "bad_defines",
        "harness_error",
    ];
    for code in codes {
        let d = app();
        write_test_file(d.path(), "login");
        let bin = tempfile::tempdir().unwrap();
        let work = tempfile::tempdir().unwrap();
        let error = work.path().join("capture-error.json");
        let body = serde_json::json!({
            "code": code,
            "message": format!("message for {code}"),
            "hint": format!("hint for {code}"),
            "summary": format!("summary for {code}\nsecond line"),
        });
        std::fs::write(&error, body.to_string()).unwrap();
        let out = capture_out(d.path(), "login@default");
        let fake = FakeFlutter::new()
            .out(&out)
            .copy(&error, "capture-error.json")
            .lines(5)
            .exit(1)
            .install(bin.path(), fake_flutter_name());
        let (output, v) = capture(d.path(), &fake, &["login"]);
        assert_eq!(output.status.code(), Some(4), "{code}: {v}");
        assert_eq!(v["error"]["code"], "CAPTURE_FAILED", "{code}");
        assert_eq!(v["error"]["message"], format!("message for {code}"), "{v}");
        assert_eq!(v["error"]["hint"], format!("hint for {code}"), "{v}");
        assert_eq!(v["error"]["details"]["code"], code, "{v}");
        assert_eq!(
            v["error"]["details"]["summary"],
            format!("summary for {code}\nsecond line"),
            "{v}"
        );
        assert!(v["error"]["details"].get("log").is_none(), "{v}");
    }
}

#[test]
fn unreadable_capture_error_falls_back_to_the_log() {
    let d = app();
    write_test_file(d.path(), "login");
    let bin = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let error = work.path().join("capture-error.json");
    std::fs::write(&error, "not json").unwrap();
    let out = capture_out(d.path(), "login@default");
    let fake = FakeFlutter::new()
        .out(&out)
        .copy(&error, "capture-error.json")
        .lines(3)
        .exit(1)
        .install(bin.path(), fake_flutter_name());
    let (_, v) = capture(d.path(), &fake, &["login"]);
    assert!(
        v["error"]["details"]["log"]
            .as_str()
            .unwrap()
            .contains("log line 3"),
        "{v}"
    );
}

#[test]
fn passing_run_without_capture_is_capture_failed() {
    let d = app();
    write_test_file(d.path(), "login");
    let bin = tempfile::tempdir().unwrap();
    let fake = FakeFlutter::new()
        .lines(2)
        .install(bin.path(), fake_flutter_name());
    let (output, v) = capture(d.path(), &fake, &["login"]);
    assert_eq!(output.status.code(), Some(4), "{v}");
    assert!(
        v["error"]["message"]
            .as_str()
            .unwrap()
            .contains("no capture"),
        "{v}"
    );
}

#[test]
fn human_mode_announces_the_run_on_stderr() {
    let d = app();
    write_test_file(d.path(), "login");
    let bin = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let (json, png) = payload(work.path());
    let out = capture_out(d.path(), "login@default");
    let fake = FakeFlutter::new()
        .out(&out)
        .copy(&json, "capture.json")
        .copy(&png, "screen.png")
        .install(bin.path(), fake_flutter_name());
    let human = protodactyl(d.path())
        .env("PROTODACTYL_FLUTTER", &fake)
        .args(["capture", "flutter", "login"])
        .output()
        .unwrap();
    assert_eq!(human.status.code(), Some(0));
    let stderr = String::from_utf8_lossy(&human.stderr);
    assert!(
        stderr.contains("running flutter test (first run can be slow)"),
        "{stderr}"
    );
    let machine = protodactyl(d.path())
        .env("PROTODACTYL_FLUTTER", &fake)
        .args(["capture", "flutter", "login", "--json"])
        .output()
        .unwrap();
    assert_eq!(machine.status.code(), Some(0));
    assert!(
        !String::from_utf8_lossy(&machine.stderr).contains("running flutter test"),
        "{}",
        String::from_utf8_lossy(&machine.stderr)
    );
}

#[test]
fn compare_flutter_reads_the_capture() {
    let d = app();
    write_test_file(d.path(), "login");
    let bin = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let record = work.path().join("record.txt");
    let (json, png) = payload(work.path());
    let out = capture_out(d.path(), "login@default");
    let fake = FakeFlutter::new()
        .record(&record)
        .out(&out)
        .copy(&json, "capture.json")
        .copy(&png, "screen.png")
        .install(bin.path(), fake_flutter_name());
    let output = protodactyl(d.path())
        .env("PROTODACTYL_FLUTTER", &fake)
        .env("PROTODACTYL_NOW", "2026-12-11T10:20:30Z")
        .args(["compare", "login", "--target", "flutter", "--json"])
        .output()
        .unwrap();
    let v = json_out(&output);
    assert!(matches!(output.status.code(), Some(0) | Some(3)), "{v}");
    assert_eq!(v["ok"], true, "{v}");
    assert_eq!(v["data"]["screen"], "login");
    let report = d.path().join(v["data"]["report"].as_str().unwrap());
    assert!(report.join("report.json").is_file());
    let recorded = std::fs::read_to_string(&record).unwrap();
    assert_eq!(recorded.matches("ARGS=").count(), 1, "{recorded}");
    let capture = protodactyl_model::Capture::load(&out.join("capture.json")).unwrap();
    assert_eq!(
        capture.source,
        protodactyl_model::CaptureSource::FlutterHost
    );
}

#[test]
fn compare_flutter_with_a_given_capture_dir_does_not_run_flutter() {
    let d = app();
    let work = tempfile::tempdir().unwrap();
    let (json, png) = payload(work.path());
    let dir = d.path().join("given");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(&json, dir.join("capture.json")).unwrap();
    std::fs::copy(&png, dir.join("screen.png")).unwrap();
    let output = protodactyl(d.path())
        .env("PROTODACTYL_FLUTTER", d.path().join("missing"))
        .args(["compare", "login", "--target", "flutter", "--capture"])
        .arg(&dir)
        .arg("--json")
        .output()
        .unwrap();
    let v = json_out(&output);
    assert!(matches!(output.status.code(), Some(0) | Some(3)), "{v}");
    assert_eq!(v["ok"], true, "{v}");
}

#[test]
fn compare_flutter_rejects_web_and_rn_flags() {
    let d = app();
    for flag in [
        vec!["--url", "http://x/"],
        vec!["--route", "/x"],
        vec!["--harness"],
        vec!["--structural"],
    ] {
        let mut args = vec!["compare", "login", "--target", "flutter", "--json"];
        args.extend_from_slice(&flag);
        let output = protodactyl(d.path()).args(args).output().unwrap();
        let v = json_out(&output);
        assert_eq!(output.status.code(), Some(1), "{flag:?}: {v}");
        assert_eq!(v["error"]["code"], "USAGE", "{flag:?}");
    }
}

#[test]
fn compare_all_flutter_runs_once_per_screen_and_state() {
    let d = app();
    add_state(d.path(), "login", "error");
    for name in ["login", "page", "solid"] {
        write_test_file(d.path(), name);
    }
    let bin = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let record = work.path().join("record.txt");
    let fake = FakeFlutter::new()
        .record(&record)
        .install(bin.path(), fake_flutter_name());
    let output = protodactyl(d.path())
        .env("PROTODACTYL_FLUTTER", &fake)
        .args(["compare", "--all", "--target", "flutter", "--json"])
        .output()
        .unwrap();
    let v = json_out(&output);
    assert_eq!(output.status.code(), Some(4), "{v}");
    let recorded = slashes(&std::fs::read_to_string(&record).unwrap());
    let runs: Vec<&str> = recorded
        .lines()
        .filter(|l| l.starts_with("ARGS="))
        .collect();
    assert_eq!(runs.len(), 4, "{recorded}");
    for name in ["login", "page", "solid"] {
        assert!(
            runs.iter()
                .any(|r| r.contains(&format!("test/protodactyl/{name}_protodactyl_test.dart"))),
            "{name}: {recorded}"
        );
    }
    assert_eq!(v["error"]["code"], "CAPTURE_FAILED", "{v}");
}

fn widen(png: &[u8]) -> Vec<u8> {
    let image = decode_png(png).unwrap();
    let width = image.width as usize;
    let mut rgba = Vec::with_capacity((width + 1) * image.height as usize * 4);
    for row in image.rgba.chunks(width * 4) {
        rgba.extend_from_slice(row);
        rgba.extend_from_slice(&[255, 255, 255, 255]);
    }
    encode_png(&Image {
        width: image.width + 1,
        height: image.height,
        rgba,
    })
}

fn size_notes(dir: &Path, capture_dir: &Path) -> Vec<String> {
    let output = protodactyl(dir)
        .args(["compare", "login", "--target", "flutter", "--capture"])
        .arg(capture_dir)
        .arg("--json")
        .output()
        .unwrap();
    let v = json_out(&output);
    assert!(matches!(output.status.code(), Some(0) | Some(3)), "{v}");
    v["data"]["notes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n.as_str().unwrap().to_string())
        .filter(|n| n.contains("capture image size"))
        .collect()
}

#[test]
fn one_pixel_png_mismatch_gives_a_report_note() {
    let d = app();
    let work = tempfile::tempdir().unwrap();
    let (json, png) = payload(work.path());
    let exact = d.path().join("exact");
    std::fs::create_dir_all(&exact).unwrap();
    std::fs::copy(&json, exact.join("capture.json")).unwrap();
    std::fs::copy(&png, exact.join("screen.png")).unwrap();
    assert!(size_notes(d.path(), &exact).is_empty());
    let wide = d.path().join("wide");
    std::fs::create_dir_all(&wide).unwrap();
    std::fs::copy(&json, wide.join("capture.json")).unwrap();
    std::fs::write(
        wide.join("screen.png"),
        widen(&std::fs::read(&png).unwrap()),
    )
    .unwrap();
    let notes = size_notes(d.path(), &wide);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(
        notes[0].contains("differs from the mockup") && notes[0].contains("pixel diff was skipped"),
        "{notes:?}"
    );
}

fn import_app() -> tempfile::TempDir {
    let d = copy_fixture("import");
    std::fs::write(d.path().join("pubspec.yaml"), PUBSPEC).unwrap();
    d
}

fn import_payload(work: &Path) -> (PathBuf, PathBuf) {
    let source = fixture_path("import/captures/welcome");
    let mut value: Value =
        serde_json::from_slice(&std::fs::read(source.join("capture.json")).unwrap()).unwrap();
    value["source"] = "flutter-host".into();
    value["image"] = "screen.png".into();
    value["adapter"] = serde_json::json!({"name": "protodactyl_flutter", "version": "0.1.0"});
    let json = work.join("capture.json");
    std::fs::write(&json, serde_json::to_vec_pretty(&value).unwrap()).unwrap();
    let png = work.join("screen.png");
    std::fs::copy(source.join("capture.png"), &png).unwrap();
    (json, png)
}

fn import_flutter(dir: &Path, flutter: &Path, args: &[&str]) -> (std::process::Output, Value) {
    let mut all = vec!["import", "flutter"];
    all.extend_from_slice(args);
    all.push("--json");
    let output = protodactyl(dir)
        .env("PROTODACTYL_FLUTTER", flutter)
        .env("PROTODACTYL_NOW", "2026-12-11T10:20:30.987+02:00")
        .args(all)
        .output()
        .unwrap();
    let v = json_out(&output);
    (output, v)
}

#[test]
fn import_flutter_needs_scaffold() {
    let d = import_app();
    let bin = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let record = work.path().join("record.txt");
    let fake = FakeFlutter::new()
        .record(&record)
        .install(bin.path(), fake_flutter_name());
    let before = common::read_tree(d.path());
    let (output, v) = import_flutter(d.path(), &fake, &["welcome"]);
    assert_eq!(output.status.code(), Some(1), "{v}");
    assert_eq!(v["error"]["code"], "USAGE", "{v}");
    let hint = v["error"]["hint"].as_str().unwrap();
    assert!(
        hint.contains("protodactyl scaffold flutter welcome")
            && hint.contains("fill in the widget"),
        "{v}"
    );
    assert!(!record.exists());
    assert_eq!(common::read_tree(d.path()), before);
}

#[test]
fn import_flutter_from_fake_capture_round_trips() {
    let d = import_app();
    write_test_file(d.path(), "welcome");
    let bin = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let record = work.path().join("record.txt");
    let (json, png) = import_payload(work.path());
    let out = capture_out(d.path(), "welcome@default");
    let fake = FakeFlutter::new()
        .record(&record)
        .out(&out)
        .copy(&json, "capture.json")
        .copy(&png, "screen.png")
        .install(bin.path(), fake_flutter_name());
    let manifest = std::fs::read(d.path().join("design/protodactyl.json")).unwrap();
    let (output, v) = import_flutter(d.path(), &fake, &["welcome", "--tokens", "infer"]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_eq!(v["data"]["screen"], "welcome");
    assert!(d.path().join("design/screens/welcome.json").is_file());
    let recorded = std::fs::read_to_string(&record).unwrap();
    assert_eq!(recorded.matches("ARGS=").count(), 1, "{recorded}");
    assert!(
        recorded.contains("\"PROTODACTYL_STATE\":\"default\""),
        "{recorded}"
    );
    assert_eq!(
        std::fs::read(d.path().join("design/protodactyl.json")).unwrap(),
        manifest
    );
    let report = d.path().join(v["data"]["report"].as_str().unwrap());
    let imported: Value =
        serde_json::from_slice(&std::fs::read(report.join("report.json")).unwrap()).unwrap();
    assert_eq!(imported["source"], "flutter-host", "{imported}");
    assert!(report.join("report.md").is_file());
    let output = protodactyl(d.path())
        .args([
            "compare",
            "welcome",
            "--target",
            "flutter",
            "--json",
            "--capture",
        ])
        .arg(&out)
        .output()
        .unwrap();
    let v = json_out(&output);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_eq!(v["data"]["summary"]["errors"], 0, "{v}");
    let output = protodactyl(d.path())
        .args(["validate", "--json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", json_out(&output));
}

#[test]
fn import_flutter_state_goes_to_the_harness_and_imports_as_default() {
    let d = import_app();
    write_test_file(d.path(), "welcome");
    let bin = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let record = work.path().join("record.txt");
    let (json, png) = import_payload(work.path());
    let mut value: Value = serde_json::from_slice(&std::fs::read(&json).unwrap()).unwrap();
    value["state"] = "error".into();
    std::fs::write(&json, serde_json::to_vec_pretty(&value).unwrap()).unwrap();
    let out = capture_out(d.path(), "welcome@error");
    let fake = FakeFlutter::new()
        .record(&record)
        .out(&out)
        .copy(&json, "capture.json")
        .copy(&png, "screen.png")
        .install(bin.path(), fake_flutter_name());
    let (output, v) = import_flutter(d.path(), &fake, &["welcome", "--state", "error"]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    let recorded = std::fs::read_to_string(&record).unwrap();
    assert!(
        recorded.contains("\"PROTODACTYL_STATE\":\"error\""),
        "{recorded}"
    );
    assert!(out.join("capture.json").is_file());
    let screen: Value = serde_json::from_slice(
        &std::fs::read(d.path().join("design/screens/welcome.json")).unwrap(),
    )
    .unwrap();
    assert!(
        screen["states"].as_object().is_none_or(|s| s.is_empty()),
        "{screen}"
    );
}

#[test]
fn import_flutter_with_a_capture_dir_needs_neither_flutter_nor_scaffold() {
    let d = import_app();
    let work = tempfile::tempdir().unwrap();
    let (json, png) = import_payload(work.path());
    let given = d.path().join("given");
    std::fs::create_dir_all(&given).unwrap();
    std::fs::copy(&json, given.join("capture.json")).unwrap();
    std::fs::copy(&png, given.join("screen.png")).unwrap();
    let missing = d.path().join("nowhere").join(path_flutter_name());
    let (output, v) = import_flutter(
        d.path(),
        &missing,
        &["welcome", "--capture", given.to_str().unwrap()],
    );
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert!(d.path().join("design/screens/welcome.json").is_file());
}

#[test]
fn import_flutter_existing_screen_needs_replace_before_flutter_runs() {
    let d = import_app();
    write_test_file(d.path(), "home");
    let bin = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let record = work.path().join("record.txt");
    let fake = FakeFlutter::new()
        .record(&record)
        .install(bin.path(), fake_flutter_name());
    let (output, v) = import_flutter(d.path(), &fake, &["home"]);
    assert_eq!(output.status.code(), Some(2), "{v}");
    assert_eq!(v["error"]["code"], "DUPLICATE_ID", "{v}");
    assert!(!record.exists());
}

#[test]
fn import_flutter_failures_keep_the_capture_exit_code_and_write_nothing() {
    let d = import_app();
    write_test_file(d.path(), "welcome");
    let before = common::read_tree(d.path().join("design"));
    let missing = d.path().join("nowhere").join(path_flutter_name());
    let (output, v) = import_flutter(d.path(), &missing, &["welcome"]);
    assert_eq!(output.status.code(), Some(4), "{v}");
    assert_eq!(v["error"]["code"], "CAPTURE_FAILED");
    assert_eq!(v["error"]["hint"], HINT, "{v}");
    assert_eq!(common::read_tree(d.path().join("design")), before);
    assert!(!d.path().join("design/screens/welcome.json").exists());
}

#[test]
fn import_flutter_announces_the_run_in_human_mode_only() {
    let d = import_app();
    write_test_file(d.path(), "welcome");
    let bin = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let (json, png) = import_payload(work.path());
    let out = capture_out(d.path(), "welcome@default");
    let fake = FakeFlutter::new()
        .out(&out)
        .copy(&json, "capture.json")
        .copy(&png, "screen.png")
        .install(bin.path(), fake_flutter_name());
    let output = protodactyl(d.path())
        .env("PROTODACTYL_FLUTTER", &fake)
        .args(["import", "flutter", "welcome"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("running flutter test"), "{stderr}");
}
