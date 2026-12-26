mod common;

use std::path::{Path, PathBuf};

use common::{copy_fixture, json_out, protodactyl};
use serde_json::{Value, json};

const NOW: &str = "2026-12-11T10:20:30.987+02:00";
const DEVICE_LINE: &str = "R58M123ABC            device usb:1-1 product:panther model:Pixel_7a device:panther transport_id:1";
const CUTOUT_LINE: &str = "  mDisplayCutout=DisplayCutout{insets=Rect(0, 90 - 0, 0) boundingRect={Bounds=[Rect(0, 0 - 0, 0), Rect(498, 0 - 582, 84), Rect(0, 0 - 0, 0), Rect(0, 0 - 0, 0)]} waterfall=Insets{left=0, top=0, right=0, bottom=0}}\n";
const DUMP_PATH: &str = "/sdcard/protodactyl-dump.xml";

fn adb_case(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../protodactyl-capture/tests/data/adb")
        .join(name)
}

fn shell(args: &[&str]) -> Vec<String> {
    let mut all = vec!["shell".to_string()];
    all.extend(args.iter().map(|a| a.to_string()));
    all
}

struct Phone {
    case: &'static str,
    dpi: u32,
    model: &'static str,
    font_scale: Option<&'static str>,
    night: bool,
    links: Vec<String>,
    devices: String,
    cutout: bool,
    window_line: Option<String>,
    empty_first: bool,
}

impl Phone {
    fn new(case: &'static str) -> Phone {
        Phone {
            case,
            dpi: 420,
            model: "Pixel 7a",
            font_scale: Some("1.0"),
            night: false,
            links: Vec::new(),
            devices: format!("List of devices attached\n{DEVICE_LINE}\n\n"),
            cutout: false,
            window_line: None,
            empty_first: false,
        }
    }

    fn link(mut self, link: &str) -> Phone {
        self.links.push(link.to_string());
        self
    }

    fn night(mut self) -> Phone {
        self.night = true;
        self
    }

    fn write(&self) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let case = adb_case(self.case);
        let mut window = std::fs::read_to_string(case.join("window.txt")).unwrap();
        if self.cutout {
            window = window.replacen(
                "  mCurrentFocus=",
                &format!("{CUTOUT_LINE}  mCurrentFocus="),
                1,
            );
        }
        if let Some(line) = &self.window_line {
            window = window.replacen(
                "  mCurrentFocus=",
                &format!("  {line}\n  mCurrentFocus="),
                1,
            );
        }
        std::fs::write(dir.path().join("window.txt"), window).unwrap();
        let out = |name: &str| case.join(name).to_string_lossy().into_owned();
        let png = adb_case("device-flow").join("screen.png");
        let mut calls: Vec<Value> = vec![
            json!({"args": ["devices", "-l"], "text": self.devices}),
            json!({"args": shell(&["wm", "size"]), "text": "Physical size: 1080x2400\n"}),
            json!({"args": shell(&["wm", "density"]), "text": format!("Physical density: {}\n", self.dpi)}),
            json!({"args": shell(&["getprop", "ro.build.version.release"]), "text": "14\n"}),
            json!({"args": shell(&["getprop", "ro.build.version.sdk"]), "text": "34\n"}),
            json!({"args": shell(&["getprop", "ro.product.model"]), "text": format!("{}\n", self.model)}),
            json!({"args": shell(&["cmd", "uimode", "night"]), "text": if self.night { "Night mode: yes\n" } else { "Night mode: no\n" }}),
            json!({"args": shell(&["dumpsys", "window"]), "out": "window.txt"}),
            json!({"args": shell(&["rm", "-f", DUMP_PATH]), "text": ""}),
            json!({"args": ["exec-out", "screencap", "-p"], "out": png.to_string_lossy()}),
        ];
        calls.push(match self.font_scale {
            Some(scale) => json!({
                "args": shell(&["settings", "get", "system", "font_scale"]),
                "text": format!("{scale}\n")
            }),
            None => json!({
                "args": shell(&["settings", "get", "system", "font_scale"]),
                "fail": "no settings provider"
            }),
        });
        for link in &self.links {
            calls.push(json!({
                "args": shell(&[
                    "am", "start", "-W", "-a", "android.intent.action.VIEW", "-d",
                    &format!("'{link}'"),
                ]),
                "text": "Starting: Intent\nStatus: ok\n"
            }));
        }
        let dump = shell(&["uiautomator", "dump", DUMP_PATH]);
        if self.empty_first {
            calls.push(json!({"args": dump, "text": "UI hierchary dumped\n", "times": 1}));
            calls.push(json!({
                "args": ["exec-out", "cat", DUMP_PATH],
                "out": out("dump_empty.xml"),
                "times": 1
            }));
        }
        calls.push(json!({"args": dump, "text": "UI hierchary dumped\n"}));
        calls.push(json!({"args": ["exec-out", "cat", DUMP_PATH], "out": out("dump.xml")}));
        std::fs::write(
            dir.path().join("calls.json"),
            serde_json::to_vec_pretty(&json!({ "calls": calls })).unwrap(),
        )
        .unwrap();
        dir
    }
}

fn fixture_arg(dir: &tempfile::TempDir) -> String {
    dir.path().to_string_lossy().into_owned()
}

fn guarded(project: &Path) -> assert_cmd::Command {
    let mut command = protodactyl(project);
    command.env("PROTODACTYL_ADB", project.join("no-such-adb-guard"));
    command
}

fn run(project: &Path, args: &[&str]) -> (std::process::Output, Value) {
    let output = guarded(project)
        .env("PROTODACTYL_NOW", NOW)
        .args(args)
        .arg("--json")
        .output()
        .unwrap();
    let value = json_out(&output);
    (output, value)
}

fn read_json(path: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

fn set_link(project: &Path, assignment: &str) {
    let (output, v) = run(project, &["config", "set", assignment]);
    assert_eq!(output.status.code(), Some(0), "{v}");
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
fn capture_device_with_fixture() {
    let d = copy_fixture("basic");
    set_link(d.path(), "capture.device.links.login=myapp://login");
    let phone = Phone::new("compose").link("myapp://login").write();
    let (output, v) = run(
        d.path(),
        &[
            "capture",
            "compose",
            "login",
            "--source",
            "device",
            "--adb-fixture",
            &fixture_arg(&phone),
        ],
    );
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_eq!(v["data"]["source"], "device");
    assert_eq!(
        v["data"]["dir"],
        "design/.protodactyl/captures/compose/login@default"
    );
    assert!(v["data"]["elements"].as_u64().unwrap() >= 4, "{v}");
    assert_eq!(v["warnings"], json!([]), "{v}");
    let folder = d
        .path()
        .join("design/.protodactyl/captures/compose/login@default");
    let capture = read_json(&folder.join("capture.json"));
    assert_eq!(capture["source"], "device");
    assert_eq!(capture["systemUi"], "cropped");
    assert_eq!(capture["screen"], "login");
    assert_eq!(capture["state"], "default");
    assert_eq!(capture["device"], "pixel-8");
    assert_eq!(capture["image"], "capture.png");
    assert_eq!(capture["viewport"]["density"], 2.625);
    assert_eq!(capture["deviceInfo"]["fontScale"], 1.0);
    assert_eq!(capture["deviceInfo"]["nightMode"], false);
    assert_eq!(
        std::fs::read(folder.join("capture.png")).unwrap(),
        std::fs::read(adb_case("device-flow").join("screen.png")).unwrap()
    );
}

#[test]
fn capture_device_writes_into_each_targets_folder() {
    for (target, kind, case, empty_first) in [
        ("flutter", "flutter", "flutter", true),
        ("compose", "compose", "compose", false),
        ("rn", "rn", "rn", false),
    ] {
        let d = copy_fixture("basic");
        set_link(d.path(), "capture.device.links.login=myapp://login");
        let mut phone = Phone::new(case).link("myapp://login");
        phone.empty_first = empty_first;
        let phone = phone.write();
        let (output, v) = run(
            d.path(),
            &[
                "capture",
                target,
                "login",
                "--source",
                "device",
                "--adb-fixture",
                &fixture_arg(&phone),
            ],
        );
        assert_eq!(output.status.code(), Some(0), "{target}: {v}");
        assert!(
            d.path()
                .join(format!(
                    "design/.protodactyl/captures/{kind}/login@default/capture.json"
                ))
                .is_file(),
            "{target}: {v}"
        );
    }
}

#[test]
fn an_emulator_serial_gives_an_emulator_capture() {
    let d = copy_fixture("basic");
    let mut phone = Phone::new("compose");
    phone.devices =
        "List of devices attached\nemulator-5554 device product:sdk model:sdk_gphone64 device:emu64 transport_id:1\n"
            .to_string();
    let phone = phone.write();
    let (output, v) = run(
        d.path(),
        &[
            "capture",
            "compose",
            "login",
            "--source",
            "emulator",
            "--as-is",
            "--adb-fixture",
            &fixture_arg(&phone),
        ],
    );
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_eq!(v["data"]["source"], "emulator");
    let capture = read_json(
        &d.path()
            .join("design/.protodactyl/captures/compose/login@default/capture.json"),
    );
    assert_eq!(capture["source"], "emulator");
}

#[test]
fn the_device_flag_and_its_alias_choose_the_profile() {
    for flag in ["--device", "--device-profile"] {
        let d = copy_fixture("basic");
        let phone = Phone::new("compose").write();
        let (output, v) = run(
            d.path(),
            &[
                "capture",
                "compose",
                "login",
                "--source",
                "device",
                "--as-is",
                flag,
                "iphone-15",
                "--adb-fixture",
                &fixture_arg(&phone),
            ],
        );
        assert_eq!(output.status.code(), Some(0), "{flag}: {v}");
        let capture = read_json(
            &d.path()
                .join("design/.protodactyl/captures/compose/login@default/capture.json"),
        );
        assert_eq!(capture["device"], "iphone-15", "{flag}");
    }
}

#[test]
fn an_unknown_device_profile_is_device_not_found() {
    let d = copy_fixture("compare");
    let phone = Phone::new("compose").write();
    let (output, v) = run(
        d.path(),
        &[
            "capture",
            "compose",
            "login",
            "--source",
            "device",
            "--as-is",
            "--device",
            "nope",
            "--adb-fixture",
            &fixture_arg(&phone),
        ],
    );
    assert_eq!(output.status.code(), Some(2), "{v}");
    assert_eq!(v["error"]["code"], "DEVICE_NOT_FOUND", "{v}");
    let hint = v["error"]["hint"].as_str().unwrap();
    assert!(
        hint.contains("pixel-8") && hint.contains("acme-tablet"),
        "{hint}"
    );
    assert!(hint.contains("protodactyl device add --from-adb"), "{hint}");
}

#[test]
fn capture_warnings_are_printed_as_device_capture() {
    let d = copy_fixture("basic");
    let mut phone = Phone::new("compose");
    phone.font_scale = None;
    let phone = phone.write();
    let (output, v) = run(
        d.path(),
        &[
            "capture",
            "compose",
            "login",
            "--source",
            "device",
            "--as-is",
            "--adb-fixture",
            &fixture_arg(&phone),
        ],
    );
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_eq!(warning_codes(&v), vec!["DEVICE_CAPTURE"], "{v}");
    assert!(
        v["warnings"][0]["message"]
            .as_str()
            .unwrap()
            .contains("font scale"),
        "{v}"
    );
}

#[test]
fn a_missing_link_is_usage_before_any_adb_call() {
    let d = copy_fixture("basic");
    let empty = tempfile::tempdir().unwrap();
    std::fs::write(empty.path().join("calls.json"), "[]").unwrap();
    let (output, v) = run(
        d.path(),
        &[
            "capture",
            "compose",
            "login",
            "--source",
            "device",
            "--adb-fixture",
            &fixture_arg(&empty),
        ],
    );
    assert_eq!(output.status.code(), Some(1), "{v}");
    assert_eq!(v["error"]["code"], "USAGE");
    let hint = v["error"]["hint"].as_str().unwrap();
    assert!(hint.contains("capture.device.links"), "{hint}");
    assert!(hint.contains("login"), "{hint}");
}

#[test]
fn as_is_needs_no_link() {
    let d = copy_fixture("basic");
    let phone = Phone::new("compose").write();
    let (output, v) = run(
        d.path(),
        &[
            "capture",
            "compose",
            "login",
            "--source",
            "device",
            "--as-is",
            "--adb-fixture",
            &fixture_arg(&phone),
        ],
    );
    assert_eq!(output.status.code(), Some(0), "{v}");
}

#[test]
fn config_sets_device_link() {
    let d = copy_fixture("basic");
    set_link(
        d.path(),
        "capture.device.links.login@error=myapp://login?protodactyl-state=error",
    );
    let manifest = read_json(&d.path().join("design/protodactyl.json"));
    assert_eq!(
        manifest["capture"]["device"]["links"]["login@error"],
        "myapp://login?protodactyl-state=error"
    );
}

#[test]
fn a_state_uses_its_own_link_else_the_screen_link_with_the_state() {
    let d = copy_fixture("basic");
    set_link(d.path(), "capture.device.links.login=myapp://login?x=1&y=2");
    set_link(
        d.path(),
        "capture.device.links.login@error=myapp://login/error",
    );
    let own = Phone::new("compose").link("myapp://login/error").write();
    let (output, v) = run(
        d.path(),
        &[
            "capture",
            "compose",
            "login@error",
            "--source",
            "device",
            "--adb-fixture",
            &fixture_arg(&own),
        ],
    );
    assert_eq!(output.status.code(), Some(0), "{v}");
    let derived = Phone::new("compose")
        .link("myapp://login?x=1&y=2&protodactyl-state=loading")
        .write();
    let (output, v) = run(
        d.path(),
        &[
            "capture",
            "compose",
            "login@loading",
            "--source",
            "device",
            "--adb-fixture",
            &fixture_arg(&derived),
        ],
    );
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert!(
        d.path()
            .join("design/.protodactyl/captures/compose/login@loading/capture.json")
            .is_file()
    );
}

#[test]
fn adb_errors_carry_hints() {
    let d = copy_fixture("basic");
    let cases: [(&str, &[&str]); 3] = [
        (
            "List of devices attached\n\n",
            &["USB debugging", "emulator"],
        ),
        (
            "List of devices attached\nAAA device model:A\nBBB device model:B\n",
            &["--serial"],
        ),
        (
            "List of devices attached\nAAA unauthorized model:A\n",
            &["USB debugging prompt"],
        ),
    ];
    for (devices, needles) in cases {
        let mut phone = Phone::new("compose");
        phone.devices = devices.to_string();
        let phone = phone.write();
        let (output, v) = run(
            d.path(),
            &[
                "capture",
                "compose",
                "login",
                "--source",
                "device",
                "--as-is",
                "--adb-fixture",
                &fixture_arg(&phone),
            ],
        );
        assert_ne!(output.status.code(), Some(0), "{v}");
        let hint = v["error"]["hint"].as_str().unwrap_or_default();
        for needle in needles {
            assert!(hint.contains(needle), "{devices:?}: {hint:?}");
        }
    }
}

#[test]
fn a_failing_adb_step_gets_a_hint() {
    let d = copy_fixture("basic");
    let phone = Phone::new("compose").write();
    let calls = phone.path().join("calls.json");
    let mut value = read_json(&calls);
    let entries = value["calls"].as_array_mut().unwrap();
    entries.retain(|e| e["args"] != json!(["shell", "wm", "size"]));
    entries.push(json!({"args": ["shell", "wm", "size"], "fail": "device offline"}));
    std::fs::write(&calls, serde_json::to_vec(&value).unwrap()).unwrap();
    let (output, v) = run(
        d.path(),
        &[
            "capture",
            "compose",
            "login",
            "--source",
            "device",
            "--as-is",
            "--adb-fixture",
            &fixture_arg(&phone),
        ],
    );
    assert_eq!(output.status.code(), Some(4), "{v}");
    assert_eq!(v["error"]["code"], "CAPTURE_FAILED");
    assert!(
        !v["error"]["hint"].as_str().unwrap_or_default().is_empty(),
        "{v}"
    );
}

#[test]
fn adb_not_found_names_the_places_it_looks() {
    let d = copy_fixture("basic");
    let empty = tempfile::tempdir().unwrap();
    let output = protodactyl(d.path())
        .env("PATH", empty.path())
        .env_remove("PROTODACTYL_ADB")
        .env_remove("ANDROID_HOME")
        .env_remove("ANDROID_SDK_ROOT")
        .args([
            "capture", "compose", "login", "--source", "device", "--as-is", "--json",
        ])
        .output()
        .unwrap();
    let v = json_out(&output);
    assert_eq!(output.status.code(), Some(4), "{v}");
    assert_eq!(v["error"]["message"], "adb was not found");
    let hint = v["error"]["hint"].as_str().unwrap();
    for needle in ["PROTODACTYL_ADB", "ANDROID_HOME", "PATH"] {
        assert!(hint.contains(needle), "{hint}");
    }
}

#[test]
fn the_adb_guard_stops_a_source_command_without_a_fixture() {
    let d = copy_fixture("basic");
    let output = protodactyl(d.path())
        .env("PROTODACTYL_ADB", d.path().join("no-such-adb"))
        .args([
            "capture", "compose", "login", "--source", "device", "--as-is", "--json",
        ])
        .output()
        .unwrap();
    let v = json_out(&output);
    assert_eq!(output.status.code(), Some(4), "{v}");
    assert!(
        v["error"]["message"]
            .as_str()
            .unwrap()
            .contains("PROTODACTYL_ADB"),
        "{v}"
    );
}

fn empty_fixture() -> tempfile::TempDir {
    let empty = tempfile::tempdir().unwrap();
    std::fs::write(empty.path().join("calls.json"), "[]").unwrap();
    empty
}

fn assert_usage(args: &[&str], flags: &[&str], hint_needle: &str) {
    let d = copy_fixture("compare");
    let empty = empty_fixture();
    let fixture = fixture_arg(&empty);
    let mut all: Vec<&str> = args.to_vec();
    if all.contains(&"--source") {
        all.extend(["--adb-fixture", &fixture]);
    }
    let output = guarded(d.path()).args(&all).arg("--json").output().unwrap();
    let v = json_out(&output);
    assert_eq!(output.status.code(), Some(1), "{args:?}: {v}");
    assert_eq!(v["error"]["code"], "USAGE", "{args:?}: {v}");
    let message = v["error"]["message"].as_str().unwrap();
    for flag in flags {
        assert!(message.contains(flag), "{args:?}: {message}");
    }
    let hint = v["error"]["hint"].as_str().unwrap_or_default();
    assert!(!hint.starts_with("Usage:"), "{args:?}: {hint}");
    assert!(hint.contains(hint_needle), "{args:?}: {hint}");
}

macro_rules! usage_case {
    ($name:ident, [$($arg:expr),+], [$($flag:expr),+], $needle:expr) => {
        #[test]
        fn $name() {
            assert_usage(&[$($arg),+], &[$($flag),+], $needle);
        }
    };
}

usage_case!(
    capture_source_with_url,
    [
        "capture", "rn", "login", "--source", "device", "--url", "http://x"
    ],
    ["--source", "--url"],
    "drop one of them"
);
usage_case!(
    capture_source_with_route,
    [
        "capture", "rn", "login", "--source", "device", "--route", "/login"
    ],
    ["--source", "--route"],
    "drop one of them"
);
usage_case!(
    capture_source_with_harness,
    ["capture", "rn", "login", "--source", "device", "--harness"],
    ["--source", "--harness"],
    "drop one of them"
);
usage_case!(
    capture_source_with_structural,
    [
        "capture",
        "rn",
        "login",
        "--source",
        "device",
        "--structural"
    ],
    ["--source", "--structural"],
    "drop one of them"
);
usage_case!(
    capture_source_with_module,
    [
        "capture", "compose", "login", "--source", "device", "--module", "app"
    ],
    ["--source", "--module"],
    "drop one of them"
);
usage_case!(
    capture_source_with_mode,
    [
        "capture", "compose", "login", "--source", "device", "--mode", "dark"
    ],
    ["--source", "--mode"],
    "night mode decides"
);
usage_case!(
    capture_serial_without_source,
    ["capture", "compose", "login", "--serial", "abc"],
    ["--serial", "--source"],
    "--source device"
);
usage_case!(
    capture_as_is_without_source,
    ["capture", "flutter", "login", "--as-is"],
    ["--as-is", "--source"],
    "--source device"
);
usage_case!(
    capture_fixture_without_source,
    ["capture", "compose", "login", "--adb-fixture", "x"],
    ["--source"],
    "--source device"
);
usage_case!(
    compare_source_with_capture,
    [
        "compare",
        "login",
        "--source",
        "device",
        "--capture",
        "captures/clean"
    ],
    ["--source", "--capture"],
    "drop one of them"
);
usage_case!(
    compare_source_with_structural,
    ["compare", "login", "--source", "device", "--structural"],
    ["--source", "--structural"],
    "drop one of them"
);
usage_case!(
    compare_source_with_route,
    [
        "compare", "login", "--source", "device", "--route", "/login"
    ],
    ["--source", "--route"],
    "drop one of them"
);
usage_case!(
    compare_source_with_harness,
    ["compare", "login", "--source", "device", "--harness"],
    ["--source", "--harness"],
    "drop one of them"
);
usage_case!(
    compare_source_with_url,
    [
        "compare", "login", "--source", "device", "--url", "http://x"
    ],
    ["--source", "--url"],
    "drop one of them"
);
usage_case!(
    compare_source_with_module,
    ["compare", "login", "--source", "device", "--module", "app"],
    ["--source", "--module"],
    "drop one of them"
);
usage_case!(
    compare_as_is_with_all,
    ["compare", "--all", "--source", "device", "--as-is"],
    ["--as-is", "--all"],
    "one screen"
);
usage_case!(
    compare_serial_without_source,
    ["compare", "login", "--serial", "abc"],
    ["--serial", "--source"],
    "--source device"
);
usage_case!(
    compare_as_is_without_source,
    ["compare", "login", "--as-is"],
    ["--as-is", "--source"],
    "--source device"
);
usage_case!(
    compare_fixture_without_source,
    ["compare", "login", "--adb-fixture", "x"],
    ["--source"],
    "--source device"
);
usage_case!(
    compare_source_on_the_web_target,
    ["compare", "login", "--target", "web", "--source", "device"],
    ["--source", "--target"],
    "--target flutter"
);

#[test]
fn the_fixture_flag_and_the_alias_are_hidden() {
    let d = copy_fixture("basic");
    for args in [
        vec!["capture", "compose", "--help"],
        vec!["compare", "--help"],
        vec!["device", "add", "--help"],
    ] {
        let output = protodactyl(d.path()).args(&args).output().unwrap();
        let text = String::from_utf8_lossy(&output.stdout).to_string();
        assert!(!text.contains("adb-fixture"), "{args:?}\n{text}");
        assert!(!text.contains("device-profile"), "{args:?}\n{text}");
    }
    let output = protodactyl(d.path())
        .args(["commands", "--json"])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout).to_string();
    assert!(!text.contains("adb-fixture"), "{text}");
    assert!(!text.contains("device-profile"), "{text}");
}

fn add_from_adb(project: &Path, phone: &Phone, extra: &[&str]) -> (std::process::Output, Value) {
    let dir = phone.write();
    let mut args = vec!["device", "add", "--from-adb", "--adb-fixture"];
    let fixture = fixture_arg(&dir);
    args.push(&fixture);
    args.extend_from_slice(extra);
    run(project, &args)
}

fn profile(project: &Path, id: &str) -> Value {
    let manifest = read_json(&project.join("design/protodactyl.json"));
    manifest["devices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["id"] == id)
        .cloned()
        .unwrap_or(Value::Null)
}

#[test]
fn device_add_from_adb() {
    let d = copy_fixture("compare");
    let mut phone = Phone::new("compose");
    phone.cutout = true;
    let (output, v) = add_from_adb(d.path(), &phone, &[]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    let device = profile(d.path(), "pixel-7a");
    assert_eq!(device["platform"], "android", "{device}");
    assert_eq!(device["density"], 2.625);
    assert!((device["width"].as_f64().unwrap() - 1080.0 / 2.625).abs() < 1e-9);
    assert!((device["height"].as_f64().unwrap() - 2400.0 / 2.625).abs() < 1e-9);
    assert_eq!(device["safeArea"], json!([24, 0, 24, 0]));
    assert_eq!(device["statusBar"], 24);
    assert_eq!(device["navBar"], 24);
    assert_eq!(device["navStyle"], "gesture");
    assert_eq!(device["cutout"], "punch-hole");
    assert_eq!(v["data"]["device"]["id"], "pixel-7a");
    let (output, listed) = run(d.path(), &["device", "list"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(
        listed["data"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x["id"] == "pixel-7a" && x["source"] == "project")
    );
}

#[test]
fn device_add_from_adb_without_a_cutout_and_with_buttons() {
    let d = copy_fixture("compare");
    let phone = Phone::new("compose").write();
    let window = phone.path().join("window.txt");
    let text = std::fs::read_to_string(&window)
        .unwrap()
        .replace("[0,63][0,63]", "[0,63][0,126]");
    std::fs::write(&window, text).unwrap();
    let fixture = fixture_arg(&phone);
    let (output, v) = run(
        d.path(),
        &[
            "device",
            "add",
            "--from-adb",
            "--id",
            "my-phone",
            "--adb-fixture",
            &fixture,
        ],
    );
    assert_eq!(output.status.code(), Some(0), "{v}");
    let device = profile(d.path(), "my-phone");
    assert_eq!(device["cutout"], "none", "{device}");
    assert_eq!(device["navBar"], 48, "{device}");
    assert_eq!(device["navStyle"], "buttons");
}

#[test]
fn device_add_from_adb_honours_dry_run_and_duplicates() {
    let d = copy_fixture("compare");
    let before = std::fs::read(d.path().join("design/protodactyl.json")).unwrap();
    let phone = Phone::new("compose");
    let (output, v) = add_from_adb(d.path(), &phone, &["--dry-run"]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert!(v["data"]["diff"].as_str().unwrap().contains("pixel-7a"));
    assert_eq!(
        std::fs::read(d.path().join("design/protodactyl.json")).unwrap(),
        before
    );
    let (output, v) = add_from_adb(d.path(), &phone, &[]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    let (output, v) = add_from_adb(d.path(), &phone, &[]);
    assert_eq!(output.status.code(), Some(2), "{v}");
    assert_eq!(v["error"]["code"], "DUPLICATE_ID");
    assert!(v["error"]["hint"].as_str().unwrap().contains("--id"), "{v}");
    let (output, v) = add_from_adb(d.path(), &phone, &["--id", "pixel-7a-b"]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_ne!(profile(d.path(), "pixel-7a-b"), Value::Null);
}

#[test]
fn device_add_from_adb_rejects_a_model_that_is_a_builtin_id() {
    let d = copy_fixture("compare");
    let mut phone = Phone::new("compose");
    phone.model = "Pixel 8";
    let (output, v) = add_from_adb(d.path(), &phone, &[]);
    assert_eq!(v["error"]["code"], "DUPLICATE_ID", "{v}");
    assert_eq!(output.status.code(), Some(2));
    assert!(v["error"]["hint"].as_str().unwrap().contains("--id"));
}

#[test]
fn device_add_needs_exactly_one_of_file_and_from_adb() {
    let d = copy_fixture("compare");
    std::fs::write(
        d.path().join("device.json"),
        r#"{"id":"acme-phone","width":400,"height":800,"density":2,"platform":"android"}"#,
    )
    .unwrap();
    let cases: Vec<(Vec<&str>, &str)> = vec![
        (vec!["device", "add"], "FILE"),
        (
            vec!["device", "add", "device.json", "--from-adb"],
            "--from-adb",
        ),
        (
            vec!["device", "add", "device.json", "--id", "x"],
            "--from-adb",
        ),
        (
            vec!["device", "add", "device.json", "--serial", "x"],
            "--from-adb",
        ),
    ];
    for (args, needle) in cases {
        let (output, v) = run(d.path(), &args);
        assert_eq!(output.status.code(), Some(1), "{args:?}: {v}");
        assert_eq!(v["error"]["code"], "USAGE", "{args:?}: {v}");
        assert!(
            v["error"]["message"].as_str().unwrap().contains(needle)
                || v["error"]["hint"].as_str().unwrap().contains(needle),
            "{args:?}: {v}"
        );
    }
    let (output, v) = run(d.path(), &["device", "add", "device.json"]);
    assert_eq!(output.status.code(), Some(0), "{v}");
}

#[test]
fn device_add_from_adb_profile_matches_capture() {
    let d = copy_fixture("compare");
    let (output, v) = add_from_adb(d.path(), &Phone::new("compose"), &[]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    let phone = Phone::new("compose").link("myapp://login").write();
    set_link(d.path(), "capture.device.links.login=myapp://login");
    let (_, v) = run(
        d.path(),
        &[
            "compare",
            "login",
            "--target",
            "compose",
            "--source",
            "device",
            "--device",
            "pixel-7a",
            "--adb-fixture",
            &fixture_arg(&phone),
        ],
    );
    assert_eq!(v["ok"], true, "{v}");
    let findings = v["data"]["findings"].as_array().unwrap();
    assert!(
        findings
            .iter()
            .all(|f| !(f["kind"] == "size" && f["node"] == "root")),
        "{findings:#?}"
    );
    let notes = v["data"]["notes"].as_array().unwrap();
    assert!(
        notes
            .iter()
            .all(|n| !n.as_str().unwrap().contains("pixel diff was skipped")),
        "{notes:#?}"
    );
}

#[test]
fn foreign_viewport_is_mismatch() {
    let d = copy_fixture("compare");
    let mut phone = Phone::new("foreign-2400");
    phone.dpi = 440;
    let phone = phone.write();
    let (_, v) = run(
        d.path(),
        &[
            "compare",
            "login",
            "--target",
            "compose",
            "--source",
            "device",
            "--as-is",
            "--adb-fixture",
            &fixture_arg(&phone),
        ],
    );
    assert_eq!(v["ok"], true, "{v}");
    let findings = v["data"]["findings"].as_array().unwrap();
    let root = findings
        .iter()
        .find(|f| f["kind"] == "size" && f["node"] == "root")
        .unwrap_or_else(|| panic!("{findings:#?}"));
    assert_eq!(root["severity"], "error");
    assert_eq!(
        root["hint"],
        "the phone is 392.727x872.727 dp but the mockup device pixel-8 is 412x915; run protodactyl device add --from-adb and compare with --device <new id>"
    );
}

fn set_modes_and_unpin(project: &Path) {
    let path = project.join("design/screens/login.json");
    let mut screen = read_json(&path);
    screen.as_object_mut().unwrap().remove("mode");
    std::fs::write(&path, serde_json::to_vec_pretty(&screen).unwrap()).unwrap();
}

fn report_mode(project: &Path, v: &Value) -> Value {
    let folder = project.join(v["data"]["report"].as_str().unwrap());
    read_json(&folder.join("report.json"))["mode"].clone()
}

#[test]
fn compare_source_device_end_to_end() {
    let d = copy_fixture("compare");
    set_modes_and_unpin(d.path());
    set_link(d.path(), "capture.device.links.login=myapp://login");
    let mut phone = Phone::new("compose").link("myapp://login").night();
    phone.font_scale = None;
    let phone = phone.write();
    let fixture = fixture_arg(&phone);
    let base = [
        "compare",
        "login",
        "--target",
        "compose",
        "--source",
        "device",
        "--adb-fixture",
        fixture.as_str(),
    ];
    let (output, v) = run(d.path(), &base);
    assert_eq!(v["ok"], true, "{v}");
    let code = output.status.code().unwrap();
    assert_eq!(
        code,
        if v["data"]["summary"]["pass"] == true {
            0
        } else {
            3
        },
        "{v}"
    );
    assert_eq!(report_mode(d.path(), &v), "dark", "{v}");
    let notes: Vec<String> = v["data"]["notes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n.as_str().unwrap().to_string())
        .collect();
    assert!(
        notes.contains(&"font sizes are not checked on device captures".to_string()),
        "{notes:#?}"
    );
    assert!(
        notes
            .iter()
            .any(|n| n.contains("could not read the font scale")),
        "{notes:#?}"
    );
    assert_eq!(
        notes
            .iter()
            .filter(|n| n.contains("could not read the font scale"))
            .count(),
        1
    );
    assert!(
        d.path()
            .join("design/.protodactyl/captures/compose/login@default/capture.json")
            .is_file()
    );

    let mut flagged = base.to_vec();
    flagged.extend(["--mode", "light"]);
    let (_, v) = run(d.path(), &flagged);
    assert_eq!(report_mode(d.path(), &v), "light", "{v}");

    let day = Phone::new("compose").link("myapp://login").write();
    let day_fixture = fixture_arg(&day);
    let (_, v) = run(
        d.path(),
        &[
            "compare",
            "login",
            "--target",
            "compose",
            "--source",
            "device",
            "--adb-fixture",
            &day_fixture,
        ],
    );
    assert_eq!(report_mode(d.path(), &v), "light", "{v}");
}

#[test]
fn compare_all_with_a_source_captures_every_screen() {
    let d = copy_fixture("compare");
    for screen in ["login", "page", "solid"] {
        set_link(
            d.path(),
            &format!("capture.device.links.{screen}=myapp://{screen}"),
        );
    }
    let mut phone = Phone::new("compose");
    for screen in ["login", "page", "solid"] {
        phone = phone.link(&format!("myapp://{screen}"));
    }
    let phone = phone.write();
    let (output, v) = run(
        d.path(),
        &[
            "compare",
            "--all",
            "--target",
            "compose",
            "--source",
            "device",
            "--adb-fixture",
            &fixture_arg(&phone),
        ],
    );
    assert_eq!(v["ok"], true, "{v}");
    assert_ne!(output.status.code(), Some(4), "{v}");
    assert_eq!(v["data"]["summary"]["screens"], 3, "{v}");
    assert_eq!(v["data"]["summary"]["errored"], 0, "{v}");
}

#[test]
fn compare_without_a_link_is_usage_and_names_the_screen() {
    let d = copy_fixture("compare");
    let empty = tempfile::tempdir().unwrap();
    std::fs::write(empty.path().join("calls.json"), "[]").unwrap();
    let (output, v) = run(
        d.path(),
        &[
            "compare",
            "login",
            "--target",
            "compose",
            "--source",
            "device",
            "--adb-fixture",
            &fixture_arg(&empty),
        ],
    );
    assert_eq!(output.status.code(), Some(1), "{v}");
    assert!(
        v["error"]["message"].as_str().unwrap().contains("login"),
        "{v}"
    );
}

const EMPTY_CUTOUT: &str = "mDisplayCutout=DisplayCutout{insets=Rect(0, 0 - 0, 0) boundingRect={Bounds=[Rect(0, 0 - 0, 0), Rect(0, 0 - 0, 0), Rect(0, 0 - 0, 0), Rect(0, 0 - 0, 0)]} waterfall=Insets{left=0, top=0, right=0, bottom=0}}";
const NOTCH_CUTOUT: &str = "mDisplayCutout=DisplayCutout{insets=Rect(0, 90 - 0, 0) boundingRect={Bounds=[Rect(0, 0 - 0, 0), Rect(300, 0 - 780, 90), Rect(0, 0 - 0, 0), Rect(0, 0 - 0, 0)]} waterfall=Insets{left=0, top=0, right=0, bottom=0}}";

fn cutout_warnings(v: &Value) -> usize {
    v["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|w| {
            w["code"] == "DEVICE_CAPTURE" && w["message"].as_str().unwrap().contains("cutout")
        })
        .count()
}

#[test]
fn an_unrecognised_cutout_is_stored_as_none_with_a_warning() {
    let d = copy_fixture("compare");
    let (_, v) = add_from_adb(d.path(), &Phone::new("compose"), &[]);
    assert_eq!(v["ok"], true, "{v}");
    assert_eq!(profile(d.path(), "pixel-7a")["cutout"], "none");
    assert_eq!(cutout_warnings(&v), 1, "{v}");
    let hint = v["warnings"][0]["hint"].as_str().unwrap();
    assert!(
        hint.contains("design/protodactyl.json") && hint.contains("punch-hole"),
        "{hint}"
    );

    let d = copy_fixture("compare");
    let mut notch = Phone::new("compose");
    notch.window_line = Some(NOTCH_CUTOUT.to_string());
    let (_, v) = add_from_adb(d.path(), &notch, &[]);
    assert_eq!(profile(d.path(), "pixel-7a")["cutout"], "none");
    assert_eq!(cutout_warnings(&v), 1, "{v}");
}

#[test]
fn a_clear_no_cutout_and_a_punch_hole_give_no_cutout_warning() {
    let d = copy_fixture("compare");
    let mut none = Phone::new("compose");
    none.window_line = Some(EMPTY_CUTOUT.to_string());
    let (_, v) = add_from_adb(d.path(), &none, &[]);
    assert_eq!(v["ok"], true, "{v}");
    assert_eq!(profile(d.path(), "pixel-7a")["cutout"], "none");
    assert_eq!(cutout_warnings(&v), 0, "{v}");

    let d = copy_fixture("compare");
    let mut hole = Phone::new("compose");
    hole.cutout = true;
    let (_, v) = add_from_adb(d.path(), &hole, &[]);
    assert_eq!(profile(d.path(), "pixel-7a")["cutout"], "punch-hole");
    assert_eq!(cutout_warnings(&v), 0, "{v}");
}

#[test]
fn the_wrong_kind_of_device_is_named_with_the_flag_to_use() {
    let d = copy_fixture("basic");
    let both = "List of devices attached\nR58M123ABC device model:Pixel_7a\nemulator-5554 device model:sdk_gphone64\n";
    let cases: [(&str, Vec<&str>, &str, &str); 4] = [
        (
            "List of devices attached\nR58M123ABC device usb:1-1 model:Pixel_7a\n",
            vec!["--source", "emulator"],
            "R58M123ABC (Pixel_7a) is a phone",
            "--source device",
        ),
        (
            "List of devices attached\nemulator-5554 device model:sdk_gphone64\n",
            vec!["--source", "device"],
            "emulator-5554 (sdk_gphone64) is an emulator",
            "--source emulator",
        ),
        (
            both,
            vec!["--source", "device", "--serial", "emulator-5554"],
            "emulator-5554 (sdk_gphone64) is an emulator, not a phone",
            "--source emulator",
        ),
        (
            both,
            vec!["--source", "emulator", "--serial", "R58M123ABC"],
            "R58M123ABC (Pixel_7a) is a phone, not an emulator",
            "--source device",
        ),
    ];
    for (devices, flags, message, hint) in cases {
        let mut phone = Phone::new("compose");
        phone.devices = devices.to_string();
        let phone = phone.write();
        let fixture_dir = fixture_arg(&phone);
        let mut args = vec![
            "capture",
            "compose",
            "login",
            "--as-is",
            "--adb-fixture",
            &fixture_dir,
        ];
        args.extend(flags);
        let (output, v) = run(d.path(), &args);
        assert_eq!(output.status.code(), Some(4), "{v}");
        assert!(
            v["error"]["message"].as_str().unwrap().contains(message),
            "{v}"
        );
        assert!(v["error"]["hint"].as_str().unwrap().contains(hint), "{v}");
    }
}

#[test]
fn compare_all_without_every_link_is_usage_and_captures_nothing() {
    let d = copy_fixture("compare");
    set_link(d.path(), "capture.device.links.login=myapp://login");
    let phone = Phone::new("compose").link("myapp://login").write();
    let (output, v) = run(
        d.path(),
        &[
            "compare",
            "--all",
            "--target",
            "compose",
            "--source",
            "device",
            "--adb-fixture",
            &fixture_arg(&phone),
        ],
    );
    assert_eq!(output.status.code(), Some(1), "{v}");
    assert_eq!(v["error"]["code"], "USAGE");
    let message = v["error"]["message"].as_str().unwrap();
    assert!(
        message.contains("page") && message.contains("solid"),
        "{message}"
    );
    assert!(!message.contains("login"), "{message}");
    let hint = v["error"]["hint"].as_str().unwrap();
    assert!(
        hint.contains("protodactyl config set capture.device.links.page="),
        "{hint}"
    );
    assert!(!d.path().join("design/.protodactyl/captures").exists());
    assert!(!d.path().join("design/.protodactyl/reports").exists());
}

#[test]
fn a_real_android_17_emulator_gives_bars_and_a_punch_hole() {
    let d = copy_fixture("compare");
    let fixture = adb_case("emulator-api37").to_string_lossy().into_owned();
    let (output, v) = run(
        d.path(),
        &["device", "add", "--from-adb", "--adb-fixture", &fixture],
    );
    assert_eq!(output.status.code(), Some(0), "{v}");
    let device = profile(d.path(), "sdk-gphone16k-x86-64");
    assert_eq!(device["width"].as_f64(), Some(448.0), "{device}");
    assert_eq!(device["density"].as_f64(), Some(3.0), "{device}");
    assert_eq!(device["safeArea"], json!([53, 0, 24, 0]), "{device}");
    assert_eq!(device["statusBar"].as_f64(), Some(53.0), "{device}");
    assert_eq!(device["navBar"].as_f64(), Some(24.0), "{device}");
    assert_eq!(device["navStyle"], "gesture", "{device}");
    assert_eq!(device["cutout"], "punch-hole", "{device}");
    assert_eq!(cutout_warnings(&v), 0, "{v}");
}

fn api37_with(edit: impl FnOnce(String) -> String) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let source = adb_case("emulator-api37");
    for entry in std::fs::read_dir(&source).unwrap() {
        let entry = entry.unwrap();
        std::fs::copy(entry.path(), dir.path().join(entry.file_name())).unwrap();
    }
    let window = std::fs::read_to_string(source.join("window.txt")).unwrap();
    std::fs::write(dir.path().join("window.txt"), edit(window)).unwrap();
    dir
}

fn with_focus(text: &str, focus: &str) -> String {
    text.split_inclusive('\n')
        .map(|line| {
            if line.trim_start().starts_with("mCurrentFocus=") {
                format!("  {focus}\n")
            } else {
                line.to_string()
            }
        })
        .collect()
}

fn hidden_bar(text: String) -> String {
    let replaced = text.replace(
        "type=statusBars frame=[0,0][1344,159] visible=true",
        "type=statusBars frame=[0,0][0,0] visible=false",
    );
    assert_ne!(replaced, text);
    replaced
}

const SETTINGS_WINDOW: &str =
    "com.android.settings/com.android.settings.Settings$DisplaySettingsActivity";

fn capture_emulator(project: &Path, dir: &tempfile::TempDir) -> (std::process::Output, Value) {
    run(
        project,
        &[
            "capture",
            "compose",
            "login",
            "--source",
            "emulator",
            "--as-is",
            "--adb-fixture",
            &fixture_arg(dir),
        ],
    )
}

fn warning_messages(v: &Value) -> Vec<String> {
    v["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["message"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn a_capture_reports_the_window_in_front() {
    let d = copy_fixture("basic");
    let phone = api37_with(|text| text);
    let (output, v) = capture_emulator(d.path(), &phone);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_eq!(v["data"]["window"], SETTINGS_WINDOW, "{v}");
    assert_eq!(v["warnings"], json!([]), "{v}");
}

#[test]
fn a_locked_phone_is_captured_with_a_warning_naming_the_keyguard() {
    let d = copy_fixture("basic");
    let phone = api37_with(|text| with_focus(&text, "mCurrentFocus=Window{4f1a2b u0 Keyguard}"));
    let (output, v) = capture_emulator(d.path(), &phone);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_eq!(v["data"]["window"], "Keyguard", "{v}");
    assert_eq!(warning_codes(&v), vec!["DEVICE_CAPTURE"], "{v}");
    assert_eq!(
        warning_messages(&v),
        vec![
            "the screen in front is Keyguard, not an app; unlock the phone and open the app, then capture again"
        ]
    );
}

#[test]
fn a_focus_line_that_cannot_be_read_gives_no_window_and_no_warning() {
    let d = copy_fixture("basic");
    let phone = api37_with(|text| with_focus(&text, "mCurrentFocus=Window{"));
    let (output, v) = capture_emulator(d.path(), &phone);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert!(v["data"].get("window").is_none(), "{v}");
    assert_eq!(v["warnings"], json!([]), "{v}");
}

#[test]
fn compare_source_carries_the_window_warning_into_the_notes() {
    let d = copy_fixture("compare");
    let phone = api37_with(|text| with_focus(&text, "mCurrentFocus=Window{4f1a2b u0 Keyguard}"));
    let (_, v) = run(
        d.path(),
        &[
            "compare",
            "login",
            "--target",
            "compose",
            "--source",
            "emulator",
            "--as-is",
            "--adb-fixture",
            &fixture_arg(&phone),
        ],
    );
    assert_eq!(v["ok"], true, "{v}");
    let notes: Vec<&str> = v["data"]["notes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n.as_str().unwrap())
        .collect();
    assert_eq!(
        notes
            .iter()
            .filter(|n| n.contains("the screen in front is Keyguard"))
            .count(),
        1,
        "{notes:#?}"
    );
}

const HIDDEN_PROFILE_WARNING: &str = "the status bar was hidden when the phone was read (top inset 0), so the profile has no status bar";

#[test]
fn device_add_warns_about_a_hidden_status_bar_and_still_writes_the_profile() {
    let d = copy_fixture("compare");
    let phone = api37_with(hidden_bar);
    let (output, v) = run(
        d.path(),
        &[
            "device",
            "add",
            "--from-adb",
            "--adb-fixture",
            &fixture_arg(&phone),
        ],
    );
    assert_eq!(output.status.code(), Some(0), "{v}");
    let device = profile(d.path(), "sdk-gphone16k-x86-64");
    assert_eq!(device["safeArea"], json!([0, 0, 24, 0]), "{device}");
    assert!(device.get("statusBar").is_none(), "{device}");
    assert_eq!(warning_codes(&v), vec!["DEVICE_CAPTURE"], "{v}");
    assert_eq!(warning_messages(&v), vec![HIDDEN_PROFILE_WARNING]);
    let hint = v["warnings"][0]["hint"].as_str().unwrap();
    assert!(
        hint.starts_with("keep an ordinary app with a visible status bar in front"),
        "{hint}"
    );
}

#[test]
fn device_add_with_a_visible_status_bar_has_no_warning() {
    let d = copy_fixture("compare");
    let phone = api37_with(|text| text);
    let (output, v) = run(
        d.path(),
        &[
            "device",
            "add",
            "--from-adb",
            "--adb-fixture",
            &fixture_arg(&phone),
        ],
    );
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_eq!(v["warnings"], json!([]), "{v}");
}

#[test]
fn the_missing_link_hint_is_a_command_that_works() {
    let d = copy_fixture("basic");
    let empty = empty_fixture();
    let (output, v) = run(
        d.path(),
        &[
            "capture",
            "compose",
            "login",
            "--source",
            "device",
            "--adb-fixture",
            &fixture_arg(&empty),
        ],
    );
    assert_eq!(output.status.code(), Some(1), "{v}");
    let hint = v["error"]["hint"].as_str().unwrap();
    let command = "protodactyl config set capture.device.links.login=myapp://login";
    assert!(hint.contains(command), "{hint}");
    let assignment = command.strip_prefix("protodactyl config set ").unwrap();
    set_link(d.path(), assignment);
}

#[test]
fn a_compare_of_a_stored_capture_with_an_unknown_device_gets_the_device_hint() {
    let d = copy_fixture("compare");
    let (output, v) = run(
        d.path(),
        &[
            "compare",
            "login",
            "--target",
            "web",
            "--capture",
            "captures/clean",
            "--device",
            "nope",
        ],
    );
    assert_eq!(output.status.code(), Some(2), "{v}");
    assert_eq!(v["error"]["code"], "DEVICE_NOT_FOUND", "{v}");
    let hint = v["error"]["hint"].as_str().unwrap();
    assert!(
        hint.contains("pixel-8") && hint.contains("acme-tablet"),
        "{hint}"
    );
    assert!(hint.contains("protodactyl device add --from-adb"), "{hint}");
}

#[test]
fn a_bad_device_flag_outside_a_project_is_usage_on_every_capture_target() {
    let empty = tempfile::tempdir().unwrap();
    for target in ["flutter", "compose", "rn"] {
        let (output, v) = run(
            empty.path(),
            &["capture", target, "login", "--serial", "emulator-5554"],
        );
        assert_eq!(output.status.code(), Some(1), "{target}: {v}");
        assert_eq!(v["error"]["code"], "USAGE", "{target}: {v}");
        assert!(
            v["error"]["message"].as_str().unwrap().contains("--serial"),
            "{target}: {v}"
        );
    }
}

const ROUND_UPPER_CUTOUT: &str = "mDisplayCutout=DisplayCutout{insets=Rect(0, 90 - 0, 0) boundingRect={Bounds=[Rect(0, 0 - 0, 0), Rect(480, 0 - 600, 60), Rect(0, 0 - 0, 0), Rect(0, 0 - 0, 0)]} waterfall=Insets{left=0, top=0, right=0, bottom=0} cutoutPathParserInfo={CutoutPathParserInfo{displayWidth=1080 displayHeight=2400 cutoutSpec={M 540,60 A 42,42 0 0 0 456,60 A 42,42 0 0 0 540,60 Z @left} rotation={0}}}}";
const NOTCH_PATH_CUTOUT: &str = "mDisplayCutout=DisplayCutout{insets=Rect(0, 90 - 0, 0) boundingRect={Bounds=[Rect(0, 0 - 0, 0), Rect(398, 0 - 682, 84), Rect(0, 0 - 0, 0), Rect(0, 0 - 0, 0)]} waterfall=Insets{left=0, top=0, right=0, bottom=0} cutoutPathParserInfo={CutoutPathParserInfo{displayWidth=1080 displayHeight=2400 cutoutSpec={M 0,0 L 284,0 L 264,84 L 20,84 Z @left} rotation={0}}}}";

#[test]
fn an_uppercase_circle_with_repeated_arcs_is_a_punch_hole() {
    let d = copy_fixture("compare");
    let mut hole = Phone::new("compose");
    hole.window_line = Some(ROUND_UPPER_CUTOUT.to_string());
    let (_, v) = add_from_adb(d.path(), &hole, &[]);
    assert_eq!(v["ok"], true, "{v}");
    assert_eq!(profile(d.path(), "pixel-7a")["cutout"], "punch-hole");
    assert_eq!(cutout_warnings(&v), 0, "{v}");
}

#[test]
fn a_centred_top_rect_with_a_notch_path_is_none_with_the_warning() {
    let d = copy_fixture("compare");
    let mut notch = Phone::new("compose");
    notch.window_line = Some(NOTCH_PATH_CUTOUT.to_string());
    let (_, v) = add_from_adb(d.path(), &notch, &[]);
    assert_eq!(v["ok"], true, "{v}");
    assert_eq!(profile(d.path(), "pixel-7a")["cutout"], "none");
    assert_eq!(cutout_warnings(&v), 1, "{v}");
}

fn emu_profile(project: &Path, phone: &tempfile::TempDir) {
    let (output, v) = run(
        project,
        &[
            "device",
            "add",
            "--from-adb",
            "--id",
            "emu37",
            "--adb-fixture",
            &fixture_arg(phone),
        ],
    );
    assert_eq!(output.status.code(), Some(0), "{v}");
}

const STORED: &str = "design/.protodactyl/captures/compose/login@default";

fn capture_on(project: &Path, phone: &tempfile::TempDir, device: Option<&str>) {
    let fixture = fixture_arg(phone);
    let mut args = vec![
        "capture",
        "compose",
        "login",
        "--source",
        "emulator",
        "--as-is",
        "--adb-fixture",
        fixture.as_str(),
    ];
    if let Some(device) = device {
        args.extend(["--device", device]);
    }
    let (output, v) = run(project, &args);
    assert_eq!(output.status.code(), Some(0), "{v}");
}

fn stored_compare(project: &Path, extra: &[&str]) -> Value {
    let mut args = vec![
        "compare",
        "login",
        "--target",
        "compose",
        "--capture",
        STORED,
    ];
    args.extend_from_slice(extra);
    let (_, v) = run(project, &args);
    assert_eq!(v["ok"], true, "{v}");
    v
}

fn root_size(v: &Value) -> Option<Value> {
    v["data"]["findings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["kind"] == "size" && f["node"] == "root")
        .cloned()
}

fn has_profile_note(v: &Value) -> bool {
    v["data"]["notes"].as_array().unwrap().iter().any(|n| {
        n.as_str().unwrap() == "compared on device emu37, the profile this capture was taken with"
    })
}

#[test]
fn a_stored_device_capture_is_compared_on_the_profile_it_was_taken_with() {
    let d = copy_fixture("compare");
    let phone = api37_with(|text| text);
    emu_profile(d.path(), &phone);
    capture_on(d.path(), &phone, Some("emu37"));
    let v = stored_compare(d.path(), &[]);
    assert_eq!(root_size(&v), None, "{v}");
    assert!(has_profile_note(&v), "{v}");
}

#[test]
fn an_explicit_device_wins_over_the_capture_profile() {
    let d = copy_fixture("compare");
    let phone = api37_with(|text| text);
    emu_profile(d.path(), &phone);
    capture_on(d.path(), &phone, Some("emu37"));
    let v = stored_compare(d.path(), &["--device", "pixel-8"]);
    let root = root_size(&v).unwrap_or_else(|| panic!("{v}"));
    assert_eq!(root["severity"], "error");
    assert!(!has_profile_note(&v), "{v}");
}

#[test]
fn a_capture_of_a_deleted_profile_keeps_todays_behaviour_with_the_hint() {
    let d = copy_fixture("compare");
    let phone = api37_with(|text| text);
    emu_profile(d.path(), &phone);
    capture_on(d.path(), &phone, Some("emu37"));
    let path = d.path().join("design/protodactyl.json");
    let mut manifest = read_json(&path);
    manifest["devices"]
        .as_array_mut()
        .unwrap()
        .retain(|device| device["id"] != "emu37");
    std::fs::write(&path, serde_json::to_vec_pretty(&manifest).unwrap()).unwrap();
    let v = stored_compare(d.path(), &[]);
    let root = root_size(&v).unwrap_or_else(|| panic!("{v}"));
    assert!(!has_profile_note(&v), "{v}");
    let hint = root["hint"].as_str().unwrap();
    assert!(
        hint.ends_with("run protodactyl device add --from-adb and compare with --device <new id>"),
        "{hint}"
    );
}

#[test]
fn a_matching_profile_under_another_id_is_named_in_the_hint() {
    let d = copy_fixture("compare");
    let phone = api37_with(|text| text);
    emu_profile(d.path(), &phone);
    capture_on(d.path(), &phone, None);
    let v = stored_compare(d.path(), &[]);
    let root = root_size(&v).unwrap_or_else(|| panic!("{v}"));
    let hint = root["hint"].as_str().unwrap();
    assert!(hint.contains("compare with --device emu37"), "{hint}");
    assert!(!hint.contains("device add"), "{hint}");
}

#[test]
fn compare_source_without_a_device_names_the_matching_profile_too() {
    let d = copy_fixture("compare");
    let phone = api37_with(|text| text);
    emu_profile(d.path(), &phone);
    let (_, v) = run(
        d.path(),
        &[
            "compare",
            "login",
            "--target",
            "compose",
            "--source",
            "emulator",
            "--as-is",
            "--adb-fixture",
            &fixture_arg(&phone),
        ],
    );
    assert_eq!(v["ok"], true, "{v}");
    let root = root_size(&v).unwrap_or_else(|| panic!("{v}"));
    let hint = root["hint"].as_str().unwrap();
    assert!(hint.contains("compare with --device emu37"), "{hint}");
    assert!(!has_profile_note(&v), "{v}");
}
