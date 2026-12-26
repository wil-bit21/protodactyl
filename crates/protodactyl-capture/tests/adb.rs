use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use protodactyl_capture::adb::{
    AdbDevice, AdbExec, AdbSource, Clock, DeviceCaptureRequest, DeviceCaptured, FakeAdb, Insets,
    ParsedDump, SystemAdb, Timing, capture_device, capture_device_with_clock, dump_is_unready,
    parse_dump, profile_insets, read_density, read_insets, read_screen_size, resolve_device_link,
    resource_id_note, resource_id_partial_note, select_device, shell_quote,
};
use protodactyl_model::manifest::{CaptureConfig, DeviceCaptureConfig, Target};
use protodactyl_model::{
    Capture, CaptureSource, DeviceSettings, Element, ErrorCode, SystemUi, builtin_devices,
};
use serde_json::{Value, json};

fn case(name: &str) -> FakeAdb {
    FakeAdb::new(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/data/adb")
            .join(name),
    )
    .unwrap()
}

fn pick(
    name: &str,
    source: AdbSource,
    serial: Option<&str>,
) -> protodactyl_model::Result<AdbDevice> {
    select_device(&case(name), source, serial)
}

#[test]
fn device_selection_matrix() {
    let none = pick("none", AdbSource::Device, None).unwrap_err();
    assert_eq!(none.code, ErrorCode::CaptureFailed);
    assert!(none.message.contains("no Android device found"));

    let one = pick("one_device", AdbSource::Device, None).unwrap();
    assert_eq!(one.serial, "R5CT123ABC");
    assert_eq!(one.model, "Pixel_7");
    assert_eq!(one.state, "device");

    let two = pick("two_devices", AdbSource::Device, None).unwrap_err();
    assert_eq!(two.code, ErrorCode::Usage);
    assert!(two.message.contains("R5CT123ABC"));
    assert!(two.message.contains("Pixel_7"));
    assert!(two.message.contains("R9ZZ999XYZ"));
    assert!(two.message.contains("Pixel_6"));

    let chosen = pick("two_devices", AdbSource::Device, Some("R9ZZ999XYZ")).unwrap();
    assert_eq!(chosen.model, "Pixel_6");

    let unauthorized = pick("unauthorized", AdbSource::Device, None).unwrap_err();
    assert_eq!(unauthorized.code, ErrorCode::CaptureFailed);
    assert_eq!(
        unauthorized.hint.as_deref(),
        Some("accept the USB debugging prompt on the phone")
    );

    let offline = pick("offline", AdbSource::Device, None).unwrap_err();
    assert_eq!(offline.code, ErrorCode::CaptureFailed);
    assert!(offline.message.contains("offline"));
    assert!(offline.hint.is_some());

    let emulator = pick("mixed", AdbSource::Emulator, None).unwrap();
    assert_eq!(emulator.serial, "emulator-5554");
    assert_eq!(emulator.model, "sdk_gphone64_x86_64");

    let device = pick("mixed", AdbSource::Device, None).unwrap();
    assert_eq!(device.serial, "R5CT123ABC");

    let wrong_kind = pick("mixed", AdbSource::Device, Some("emulator-5554")).unwrap_err();
    assert_eq!(wrong_kind.code, ErrorCode::CaptureFailed);

    let absent = pick("two_devices", AdbSource::Device, Some("nope")).unwrap_err();
    assert_eq!(absent.code, ErrorCode::CaptureFailed);
    assert!(absent.message.contains("nope"));

    let no_emulator = pick("one_device", AdbSource::Emulator, None).unwrap_err();
    assert_eq!(no_emulator.code, ErrorCode::CaptureFailed);
    assert!(no_emulator.message.contains("no Android emulator found"));
}

#[test]
fn the_wrong_kind_of_device_is_named_with_the_flag_to_use() {
    let phone_only = pick("one_device", AdbSource::Emulator, None).unwrap_err();
    assert_eq!(phone_only.code, ErrorCode::CaptureFailed);
    assert_eq!(
        phone_only.message,
        "no Android emulator found, but R5CT123ABC (Pixel_7) is a phone"
    );
    assert_eq!(
        phone_only.hint.as_deref(),
        Some("pass --source device to use the phone, or start an emulator")
    );

    let emulator_only = pick("emulator_only", AdbSource::Device, None).unwrap_err();
    assert_eq!(emulator_only.code, ErrorCode::CaptureFailed);
    assert_eq!(
        emulator_only.message,
        "no Android phone found, but emulator-5554 (sdk_gphone64_x86_64) is an emulator"
    );
    assert_eq!(
        emulator_only.hint.as_deref(),
        Some("pass --source emulator to use the emulator, or connect a phone with USB debugging")
    );

    let other_serial = pick("mixed", AdbSource::Device, Some("emulator-5554")).unwrap_err();
    assert_eq!(
        other_serial.message,
        "emulator-5554 (sdk_gphone64_x86_64) is an emulator, not a phone"
    );
    assert_eq!(
        other_serial.hint.as_deref(),
        Some("pass --source emulator to use it, or pick a phone serial")
    );

    let phone_serial = pick("mixed", AdbSource::Emulator, Some("R5CT123ABC")).unwrap_err();
    assert_eq!(
        phone_serial.message,
        "R5CT123ABC (Pixel_7) is a phone, not an emulator"
    );
    assert_eq!(
        phone_serial.hint.as_deref(),
        Some("pass --source device to use it, or pick an emulator serial")
    );

    let nothing = pick("none", AdbSource::Emulator, None).unwrap_err();
    assert!(nothing.message.contains("no Android device found"));
}

#[test]
fn source_maps_to_capture_source() {
    assert_eq!(AdbSource::Device.capture_source(), CaptureSource::Device);
    assert_eq!(
        AdbSource::Emulator.capture_source(),
        CaptureSource::Emulator
    );
}

fn empty_path_env(dir: &Path) -> BTreeMap<String, String> {
    let mut env = BTreeMap::new();
    env.insert("PATH".to_string(), dir.to_string_lossy().into_owned());
    env
}

fn adb_name() -> &'static str {
    if cfg!(windows) { "adb.exe" } else { "adb" }
}

fn touch(path: &Path) -> PathBuf {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, b"").unwrap();
    path.to_path_buf()
}

#[test]
fn adb_not_found_is_capture_failed() {
    let empty = tempfile::tempdir().unwrap();
    let error = SystemAdb::find(&empty_path_env(empty.path())).unwrap_err();
    assert_eq!(error.code, ErrorCode::CaptureFailed);
    assert_eq!(
        error.hint.as_deref(),
        Some("install Android platform-tools or set PROTODACTYL_ADB")
    );
}

#[test]
fn adb_lookup_follows_the_documented_order() {
    let root = tempfile::tempdir().unwrap();
    let empty = tempfile::tempdir().unwrap();
    let explicit = touch(&root.path().join("explicit").join("my-adb"));
    let home = root.path().join("home");
    let home_adb = touch(&home.join("platform-tools").join(adb_name()));
    let sdk = root.path().join("sdk");
    let sdk_adb = touch(&sdk.join("platform-tools").join(adb_name()));
    let bin = root.path().join("bin");
    let path_adb = touch(&bin.join(adb_name()));

    let mut env = empty_path_env(&bin);
    assert_eq!(SystemAdb::find(&env).unwrap().path(), path_adb);

    env.insert(
        "ANDROID_SDK_ROOT".to_string(),
        sdk.to_string_lossy().into_owned(),
    );
    assert_eq!(SystemAdb::find(&env).unwrap().path(), sdk_adb);

    env.insert(
        "ANDROID_HOME".to_string(),
        home.to_string_lossy().into_owned(),
    );
    assert_eq!(SystemAdb::find(&env).unwrap().path(), home_adb);

    env.insert(
        "PROTODACTYL_ADB".to_string(),
        explicit.to_string_lossy().into_owned(),
    );
    assert_eq!(SystemAdb::find(&env).unwrap().path(), explicit);

    let mut missing = empty_path_env(&bin);
    missing.insert(
        "PROTODACTYL_ADB".to_string(),
        empty.path().join("gone").to_string_lossy().into_owned(),
    );
    let error = SystemAdb::find(&missing).unwrap_err();
    assert_eq!(error.code, ErrorCode::CaptureFailed);
    assert!(error.message.contains("PROTODACTYL_ADB"));
}

#[test]
fn fake_adb_answers_in_sequence_and_records_calls() {
    let adb = case("sequence");
    let timeout = Duration::from_secs(1);
    let dump = ["shell", "uiautomator", "dump", "/sdcard/x.xml"];
    for _ in 0..2 {
        let error = adb.run(Some("R5"), &dump, timeout).unwrap_err();
        assert_eq!(error.code, ErrorCode::CaptureFailed);
        assert!(error.message.contains("idle state"));
    }
    assert_eq!(
        adb.run(None, &dump, timeout).unwrap(),
        b"UI hierarchy dumped"
    );
    assert_eq!(
        adb.run(None, &["exec-out", "cat", "/sdcard/x.xml"], timeout)
            .unwrap(),
        b"<hierarchy rotation=\"0\"/>"
    );
    assert!(
        adb.run(None, &["shell", "rm", "-f", "/sdcard/x.xml"], timeout)
            .unwrap()
            .is_empty()
    );
    let calls = adb.calls();
    assert_eq!(calls.len(), 5);
    assert_eq!(calls[0], dump.map(String::from).to_vec());
    assert_eq!(calls[4][0..3], ["shell", "rm", "-f"].map(String::from));
}

#[test]
fn fake_adb_fails_loudly_on_an_unmatched_call() {
    let adb = case("none");
    let error = adb
        .run(None, &["shell", "getprop"], Duration::from_secs(1))
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::CaptureFailed);
    assert!(error.message.contains("shell getprop"));
    assert_eq!(
        adb.calls(),
        vec![vec!["shell".to_string(), "getprop".to_string()]]
    );
}

#[test]
fn deep_link_is_quoted_for_the_device_shell() {
    let link = "myapp://a?x=1&y='z w'";
    let quoted = shell_quote(link);
    assert_eq!(quoted, r"'myapp://a?x=1&y='\''z w'\'''");
    assert_eq!(shell_quote("plain"), "'plain'");
    assert_eq!(shell_quote(""), "''");

    let adb = FakeAdb::empty();
    let _ = adb.run(
        None,
        &["shell", "am", "start", "-d", &quoted],
        Duration::from_secs(1),
    );
    assert_eq!(adb.calls()[0][4], quoted);
}

fn fake_adb_script(dir: &Path, seconds: u32) -> PathBuf {
    let path = dir.join(if cfg!(windows) {
        "fake-adb.bat"
    } else {
        "fake-adb"
    });
    let body = if cfg!(windows) {
        format!(
            "@echo off\r\nif \"%1\"==\"version\" (echo adb ok& exit /b 0)\r\nping -n {} 127.0.0.1 >nul\r\n",
            seconds + 1
        )
    } else {
        format!(
            "#!/bin/sh\nif [ \"$1\" = version ]; then echo adb ok; exit 0; fi\nsleep {seconds}\n"
        )
    };
    std::fs::write(&path, body).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    path
}

#[test]
fn system_adb_returns_stdout() {
    let dir = tempfile::tempdir().unwrap();
    let adb = SystemAdb::new(fake_adb_script(dir.path(), 5));
    let out = adb
        .run(None, &["version"], Duration::from_secs(20))
        .unwrap();
    assert!(String::from_utf8_lossy(&out).contains("adb ok"));
}

#[test]
fn timeout_kills_only_the_client() {
    let dir = tempfile::tempdir().unwrap();
    let adb = SystemAdb::new(fake_adb_script(dir.path(), 8));
    let started = Instant::now();
    let error = adb
        .run(
            Some("R5CT123ABC"),
            &["shell", "getprop"],
            Duration::from_millis(300),
        )
        .unwrap_err();
    assert!(started.elapsed() < Duration::from_secs(6));
    assert_eq!(error.code, ErrorCode::CaptureFailed);
    assert!(error.message.contains("shell getprop"));
    assert!(error.message.contains("timed out"));
}

fn case_dir(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data/adb")
        .join(name)
}

fn dump_bytes(name: &str) -> Vec<u8> {
    std::fs::read(case_dir(name).join("dump.xml")).unwrap()
}

fn window_text(name: &str) -> String {
    std::fs::read_to_string(case_dir(name).join("window.txt")).unwrap()
}

fn pixel8() -> protodactyl_model::DeviceProfile {
    builtin_devices()
        .into_iter()
        .find(|device| device.id == "pixel-8")
        .unwrap()
}

fn bars(px: f64) -> Insets {
    Insets {
        top: px,
        bottom: px,
        left: 0.0,
        right: 0.0,
    }
}

const SCREEN: (i64, i64) = (1080, 2400);

fn full(xml: &[u8], density: f64, insets: Insets) -> ParsedDump {
    parse_dump(xml, density, insets, SCREEN).unwrap()
}

fn parse(xml: &[u8], density: f64, insets: Insets) -> Vec<Element> {
    full(xml, density, insets).elements
}

fn find<'a>(elements: &'a [Element], id: &str) -> &'a Element {
    elements
        .iter()
        .find(|element| element.id.as_deref() == Some(id))
        .unwrap_or_else(|| panic!("no element with id {id}"))
}

fn ids(elements: &[Element]) -> Vec<Option<&str>> {
    elements
        .iter()
        .map(|element| element.id.as_deref())
        .collect()
}

const DENSITY: f64 = 2.625;

#[test]
fn compose_dump_maps_resource_ids() {
    let elements = parse(&dump_bytes("compose"), DENSITY, bars(63.0));
    assert_eq!(
        ids(&elements),
        vec![
            Some("title"),
            Some("email"),
            Some("remember"),
            Some("submit"),
            Some("footer")
        ]
    );
    let submit = find(&elements, "submit");
    assert_eq!(submit.bounds, Some([24.0, 685.71, 363.43, 57.14]));
    assert_eq!(submit.role, "button");
    assert_eq!(submit.native_type, "Button");
    assert_eq!(submit.text.as_deref(), Some("Submit"));
    assert_eq!(submit.style_source, protodactyl_model::StyleSource::None);
    assert!(submit.visible);
    assert_eq!(submit.window, None);
    let title = find(&elements, "title");
    assert_eq!(title.bounds, Some([24.0, 96.0, 204.57, 40.0]));
    assert_eq!(title.role, "none");
    let email = find(&elements, "email");
    assert_eq!(email.role, "textfield");
    assert_eq!(email.text, None);
    assert_eq!(find(&elements, "remember").role, "switch");
    let footer = find(&elements, "footer");
    assert_eq!(footer.children.len(), 1);
    assert_eq!(footer.children[0].id, None);
    assert_eq!(footer.children[0].text.as_deref(), Some("Terms"));
}

#[test]
fn flutter_dump_maps_semantics_identifier() {
    let xml = dump_bytes("flutter");
    assert!(xml.windows(2).any(|pair| pair == b"\r\n"));
    let elements = parse(&xml, DENSITY, bars(63.0));
    assert_eq!(
        ids(&elements),
        vec![None, Some("email"), None, Some("submit")]
    );
    assert_eq!(elements[0].text.as_deref(), Some("Welcome back"));
    assert_eq!(elements[0].role, "none");
    assert_eq!(find(&elements, "email").text.as_deref(), Some("Email"));
    assert_eq!(find(&elements, "email").role, "textfield");
    assert_eq!(elements[2].text.as_deref(), Some("ok"));
    assert_eq!(elements[2].id, None);
    let submit = find(&elements, "submit");
    assert_eq!(submit.text.as_deref(), Some("Submit"));
    assert_eq!(submit.role, "button");
}

#[test]
fn parser_tolerates_crlf_and_a_trailing_status_line() {
    let xml = b"<?xml version='1.0' encoding='UTF-8' standalone='yes' ?>\r\n<hierarchy rotation=\"0\">\r\n<node class=\"android.widget.Button\" resource-id=\"go\" bounds=\"[0,100][100,200]\" />\r\n</hierarchy>\r\nUI hierchary dumped to: /dev/stdout\r\n";
    let elements = parse(xml, 1.0, Insets::default());
    assert_eq!(ids(&elements), vec![Some("go")]);
    let leading = [b"WARNING: linker\r\n".as_slice(), xml].concat();
    assert_eq!(parse(&leading, 1.0, Insets::default()).len(), 1);
}

#[test]
fn flutter_first_dump_without_semantics_is_not_ready() {
    let empty = std::fs::read(case_dir("flutter").join("dump_empty.xml")).unwrap();
    assert!(dump_is_unready(&empty));
    assert!(dump_is_unready(b"<hierarchy rotation=\"0\"/>"));
    assert!(!dump_is_unready(&dump_bytes("flutter")));
    assert!(!dump_is_unready(&dump_bytes("compose")));
    assert!(!dump_is_unready(&dump_bytes("rn")));
}

#[test]
fn rn_dump_maps_test_id() {
    let elements = parse(&dump_bytes("rn"), DENSITY, bars(63.0));
    assert_eq!(ids(&elements), vec![Some("login-screen")]);
    let screen = &elements[0];
    assert_eq!(screen.native_type, "ReactViewGroup");
    assert_eq!(
        ids(&screen.children),
        vec![Some("title"), Some("email"), Some("logo"), Some("submit")]
    );
    assert_eq!(find(&screen.children, "email").role, "textfield");
    assert_eq!(
        find(&screen.children, "email").text.as_deref(),
        Some("a@b.c")
    );
    assert_eq!(find(&screen.children, "logo").role, "image");
    let submit = find(&screen.children, "submit");
    assert_eq!(submit.role, "none");
    assert_eq!(submit.children[0].text.as_deref(), Some("Submit"));
}

#[test]
fn insets_from_dumpsys() {
    assert_eq!(read_insets(&window_text("compose")), Some(bars(63.0)));
    assert_eq!(
        read_insets(&window_text("compose-no-resource-ids")),
        Some(bars(63.0))
    );
    assert_eq!(read_insets(&window_text("flutter")), Some(bars(63.0)));
    assert_eq!(read_insets(&window_text("rn")), Some(bars(63.0)));
    assert_eq!(read_insets(&window_text("foreign-2400")), Some(bars(66.0)));
    assert_eq!(bars(63.0).safe_area(DENSITY), [24.0, 0.0, 24.0, 0.0]);
}

#[test]
fn insets_older_spellings() {
    let legacy = "  mCurrentFocus=Window{aa u0 p/p.A}\n  Window #3 Window{aa u0 p/p.A}:\n    Cur insets: overscan=[0,0][0,0] content=[0,66][0,132] visible=[0,66][0,132] stable=[10,66][20,132] outsets=[0,0][0,0]\n";
    assert_eq!(
        read_insets(legacy),
        Some(Insets {
            top: 66.0,
            bottom: 132.0,
            left: 10.0,
            right: 20.0
        })
    );
    let rect = "  mCurrentFocus=Window{aa u0 p/p.A}\n  Window #3 Window{aa u0 p/p.A}:\n    mStableInsets=Rect(0, 66 - 0, 132)\n";
    assert_eq!(
        read_insets(rect),
        Some(Insets {
            top: 66.0,
            bottom: 132.0,
            left: 0.0,
            right: 0.0
        })
    );
    let itype = "        InsetsSource type=ITYPE_NAVIGATION_BAR frame=[0,2268][1080,2400] visible=true\n        InsetsSource type=ITYPE_EXTRA_NAVIGATION_BAR frame=[0,0][1080,500] visible=true\n        InsetsSource type=ITYPE_STATUS_BAR frame=[0,0][1080,66] visible=true\n";
    assert_eq!(
        read_insets(itype),
        Some(Insets {
            top: 66.0,
            bottom: 132.0,
            left: 0.0,
            right: 0.0
        })
    );
    let side = "        InsetsSource id=2 type=navigationBars frame=[900,0][1080,1000] visible=true\n        InsetsSource id=1 type=statusBars frame=[0,0][1080,60] visible=true\n";
    assert_eq!(
        read_insets(side),
        Some(Insets {
            top: 60.0,
            bottom: 0.0,
            left: 0.0,
            right: 180.0
        })
    );
}

#[test]
fn insets_unreadable_or_all_zero_is_none() {
    assert_eq!(read_insets("nothing useful here\n"), None);
    assert_eq!(read_insets(""), None);
    let zeros = "  mCurrentFocus=Window{aa u0 p/p.A}\n  Window #3 Window{aa u0 p/p.A}:\n    mStableInsets=Rect(0, 0 - 0, 0)\n    Cur insets: overscan=[0,0][0,0] content=[0,0][0,0] visible=[0,0][0,0] stable=[0,0][0,0] outsets=[0,0][0,0]\n        InsetsSource id=1 type=statusBars frame=[0,0][1080,0] visible=true\n        InsetsSource id=2 type=navigationBars frame=[0,2400][1080,2400] visible=true\n";
    assert_eq!(read_insets(zeros), None);
    let hidden = "        InsetsSource id=1 type=statusBars frame=[0,0][1080,66] visible=false\n";
    assert_eq!(read_insets(hidden), None);
}

#[test]
fn insets_come_from_the_default_display_and_the_focused_window() {
    let two = "\
  Display: mDisplayId=1 stacks=1
    mCurrentFocus=Window{bb u0 other/other.B}
        InsetsSource id=1 type=statusBars frame=[0,0][800,200] visible=true
  Display: mDisplayId=0 stacks=1
    mCurrentFocus=Window{aa u0 p/p.A}
        InsetsSource id=1 type=statusBars frame=[0,0][1080,63] visible=true
        InsetsSource id=2 type=navigationBars frame=[0,2337][1080,2400] visible=true
";
    assert_eq!(read_insets(two), Some(bars(63.0)));

    let windows = "\
  Display: mDisplayId=0 stacks=1
  mCurrentFocus=Window{aa u0 p/p.A}
  Window #0 Window{cc u0 StatusBar}:
    mDisplayId=0
    Cur insets: overscan=[0,0][0,0] content=[0,40][0,0] visible=[0,0][0,0] stable=[0,40][0,0] outsets=[0,0][0,0]
  Window #1 Window{aa u0 p/p.A}:
    mDisplayId=0
    Cur insets: overscan=[0,0][0,0] content=[0,63][0,63] visible=[0,63][0,63] stable=[0,63][0,63] outsets=[0,0][0,0]
  Window #2 Window{dd u0 other/other.B}:
    mDisplayId=1
    Cur insets: overscan=[0,0][0,0] content=[0,99][0,99] visible=[0,99][0,99] stable=[0,99][0,99] outsets=[0,0][0,0]
";
    assert_eq!(read_insets(windows), Some(bars(63.0)));

    let only_second = "\
  Display: mDisplayId=1 stacks=1
        InsetsSource id=1 type=statusBars frame=[0,0][800,200] visible=true
";
    assert_eq!(read_insets(only_second), None);
}

#[test]
fn insets_fallback_warns() {
    let (insets, warning) = profile_insets(&pixel8(), DENSITY);
    assert_eq!(insets, bars(63.0));
    assert_eq!(warning, "could not read insets; used device profile bars");
}

#[test]
fn no_resource_ids_adds_target_note() {
    let bare = parse(&dump_bytes("compose-no-resource-ids"), DENSITY, bars(63.0));
    assert!(!bare.is_empty());
    assert!(ids(&bare).iter().all(Option::is_none));
    let compose = resource_id_note(Target::Compose, &bare, true).unwrap();
    assert!(compose.contains("testTagsAsResourceId = true"));
    let flutter = resource_id_note(Target::Flutter, &bare, true).unwrap();
    assert!(flutter.contains("Semantics(identifier:"));
    let rn = resource_id_note(Target::Rn, &bare, true).unwrap();
    assert!(rn.contains("testID"));
    assert_eq!(resource_id_note(Target::Web, &bare, true), None);
    assert_eq!(resource_id_note(Target::Compose, &bare, false), None);
    let tagged = parse(&dump_bytes("compose"), DENSITY, bars(63.0));
    assert_eq!(resource_id_note(Target::Compose, &tagged, true), None);
}

#[test]
fn partial_resource_ids_note_has_the_found_count_and_the_fix() {
    let compose = resource_id_partial_note(Target::Compose, 2, 5).unwrap();
    assert_eq!(
        compose,
        "only 2 of 5 tagged elements were found as resource-ids; set `Modifier.semantics { testTagsAsResourceId = true }` on the root so testTag values reach the device dump"
    );
    let flutter = resource_id_partial_note(Target::Flutter, 0, 3).unwrap();
    assert!(flutter.starts_with("only 0 of 3 tagged elements"));
    assert!(flutter.ends_with("use Semantics(identifier: …) on the nodes you tag"));
    let rn = resource_id_partial_note(Target::Rn, 1, 4).unwrap();
    assert!(rn.contains("testID"));
    assert_eq!(resource_id_partial_note(Target::Web, 0, 4), None);
    assert_eq!(resource_id_partial_note(Target::Compose, 0, 0), None);
}

#[test]
fn partial_resource_ids_note_stops_at_exactly_half() {
    assert!(resource_id_partial_note(Target::Compose, 1, 4).is_some());
    assert!(resource_id_partial_note(Target::Compose, 2, 4).is_none());
    assert!(resource_id_partial_note(Target::Compose, 3, 4).is_none());
    assert!(resource_id_partial_note(Target::Compose, 2, 5).is_some());
    assert!(resource_id_partial_note(Target::Compose, 3, 5).is_none());
    assert!(resource_id_partial_note(Target::Compose, 0, 1).is_some());
    assert!(resource_id_partial_note(Target::Compose, 1, 1).is_none());
}

#[test]
fn partial_and_none_notes_share_the_fix_text() {
    let bare = parse(&dump_bytes("compose-no-resource-ids"), DENSITY, bars(63.0));
    for target in [Target::Compose, Target::Flutter, Target::Rn] {
        let none = resource_id_note(target, &bare, true).unwrap();
        let partial = resource_id_partial_note(target, 0, 2).unwrap();
        let fix = none.strip_prefix("no element has a resource-id; ").unwrap();
        assert!(partial.ends_with(fix), "{partial}");
    }
}

#[test]
fn bounds_scale_with_the_device_density() {
    let dir = case_dir("foreign-2400");
    let size = std::fs::read_to_string(dir.join("wm_size.txt")).unwrap();
    let density = std::fs::read_to_string(dir.join("wm_density.txt")).unwrap();
    assert!(size.contains("1080x2400"));
    assert!(density.contains("440"));
    let insets = read_insets(&window_text("foreign-2400")).unwrap();
    assert_eq!(insets, bars(66.0));
    let elements = parse(&dump_bytes("foreign-2400"), 2.75, insets);
    assert_eq!(
        find(&elements, "submit").bounds,
        Some([24.0, 654.55, 344.73, 57.45])
    );
    assert_eq!(
        find(&elements, "title").bounds,
        Some([24.0, 96.0, 194.18, 39.27])
    );
}

fn wrap(inner: &str) -> Vec<u8> {
    format!(
        "<?xml version='1.0' encoding='UTF-8' standalone='yes' ?><hierarchy rotation=\"0\"><node class=\"android.widget.FrameLayout\" bounds=\"[0,0][1080,2400]\" visible-to-user=\"true\">{inner}</node></hierarchy>"
    )
    .into_bytes()
}

#[test]
fn elements_wholly_inside_the_bars_are_dropped() {
    let xml = wrap(
        "<node class=\"android.view.View\" resource-id=\"clock\" bounds=\"[0,0][1080,63]\"/>\
         <node class=\"android.view.View\" resource-id=\"straddle\" bounds=\"[0,0][1080,300]\"/>\
         <node class=\"android.view.View\" resource-id=\"navhint\" bounds=\"[0,2337][1080,2400]\"/>\
         <node class=\"android.view.View\" resource-id=\"left-edge\" bounds=\"[0,500][40,900]\"/>\
         <node class=\"android.view.View\" resource-id=\"right-edge\" bounds=\"[1040,500][1080,900]\"/>",
    );
    let sides = Insets {
        top: 63.0,
        bottom: 63.0,
        left: 40.0,
        right: 40.0,
    };
    let elements = parse(&xml, DENSITY, sides);
    assert_eq!(ids(&elements), vec![Some("straddle")]);
    let no_bars = parse(&xml, DENSITY, Insets::default());
    assert_eq!(no_bars.len(), 5);
}

fn dialog_dump() -> Vec<u8> {
    b"<?xml version='1.0' encoding='UTF-8' standalone='yes' ?><hierarchy rotation=\"0\"><node class=\"android.widget.FrameLayout\" bounds=\"[90,800][990,1600]\"><node class=\"android.widget.TextView\" text=\"Delete?\" resource-id=\"dlg-title\" bounds=\"[120,830][900,900]\"/><node class=\"android.widget.Button\" text=\"Cancel\" resource-id=\"cancel\" bounds=\"[120,1480][500,1580]\"/><node class=\"android.widget.Button\" text=\"Delete\" resource-id=\"confirm\" bounds=\"[600,1480][980,1580]\"/></node></hierarchy>".to_vec()
}

#[test]
fn a_dialog_window_keeps_its_buttons() {
    let sides = Insets {
        top: 63.0,
        bottom: 126.0,
        left: 0.0,
        right: 0.0,
    };
    let elements = parse(&dialog_dump(), DENSITY, sides);
    assert_eq!(
        ids(&elements),
        vec![Some("dlg-title"), Some("cancel"), Some("confirm")]
    );
    let small_screen = parse_dump(&dialog_dump(), DENSITY, sides, (1080, 1600)).unwrap();
    assert_eq!(ids(&small_screen.elements), vec![Some("dlg-title")]);
}

#[test]
fn roles_follow_the_class_table() {
    let xml = wrap(
        "<node class=\"android.widget.CheckBox\" resource-id=\"a\" bounds=\"[0,100][100,200]\"/>\
         <node class=\"android.widget.ToggleButton\" resource-id=\"b\" checkable=\"true\" checked=\"true\" bounds=\"[0,200][100,300]\"/>\
         <node class=\"android.view.View\" resource-id=\"c\" clickable=\"true\" bounds=\"[0,300][100,400]\"/>\
         <node class=\"android.view.View\" resource-id=\"d\" clickable=\"true\" bounds=\"[0,400][100,500]\"><node class=\"android.widget.TextView\" text=\"Hi\" bounds=\"[0,400][100,500]\"/></node>\
         <node class=\"android.widget.ImageView\" resource-id=\"e\" bounds=\"[0,500][100,600]\"/>\
         <node class=\"android.widget.TextView\" text=\"plain\" visible-to-user=\"false\" bounds=\"[0,600][100,700]\"/>\
         <node class=\"android.widget.TextView\" resource-id=\"com.example:id/\" bounds=\"[0,700][100,800]\" content-desc=\"kebab-case\"/>",
    );
    let elements = parse(&xml, DENSITY, Insets::default());
    let roles: Vec<&str> = elements.iter().map(|e| e.role.as_str()).collect();
    assert_eq!(
        roles,
        vec![
            "checkbox", "checkbox", "button", "none", "image", "none", "none"
        ]
    );
    assert_eq!(elements[3].children.len(), 1);
    assert!(!elements[5].visible);
    assert_eq!(elements[5].text.as_deref(), Some("plain"));
    assert_eq!(elements[6].id, None);
    assert_eq!(elements[6].text.as_deref(), Some("kebab-case"));
}

fn scroll_dump(rows: &str) -> Vec<u8> {
    wrap(&format!(
        "<node class=\"android.widget.ScrollView\" scrollable=\"true\" bounds=\"[0,63][1080,2337]\">{rows}</node>\
         <node class=\"android.view.View\" resource-id=\"outside\" bounds=\"[0,2000][1080,2337]\"/>"
    ))
}

#[test]
fn a_row_cut_at_the_scroll_edge_is_clipped() {
    let xml = scroll_dump(
        "<node class=\"android.view.View\" resource-id=\"row-a\" bounds=\"[0,100][1080,300]\"/>\
         <node class=\"android.view.View\" resource-id=\"row-b\" bounds=\"[0,2200][1080,2337]\"/>",
    );
    let parsed = full(&xml, 1.0, Insets::default());
    assert_eq!(
        ids(&parsed.elements),
        vec![Some("row-a"), Some("row-b"), Some("outside")]
    );
    assert_eq!(parsed.clipped, vec![vec![1usize]]);
}

#[test]
fn a_row_fully_inside_is_not_clipped() {
    let xml = scroll_dump(
        "<node class=\"android.view.View\" resource-id=\"row-a\" bounds=\"[0,100][1080,300]\"/>\
         <node class=\"android.view.View\" resource-id=\"row-b\" bounds=\"[0,300][1000,2000]\"/>",
    );
    assert!(full(&xml, 1.0, Insets::default()).clipped.is_empty());
    assert!(
        full(&dump_bytes("compose"), DENSITY, bars(63.0))
            .clipped
            .is_empty()
    );
}

#[test]
fn clipping_is_measured_on_the_y_axis_and_counted_once() {
    let xml = scroll_dump(
        "<node class=\"android.view.View\" resource-id=\"wide\" bounds=\"[500,100][1080,300]\"/>\
         <node class=\"android.view.View\" resource-id=\"card\" bounds=\"[0,2000][1080,2337]\">\
         <node class=\"android.widget.Button\" resource-id=\"card-button\" bounds=\"[0,2200][1080,2337]\"/>\
         </node>",
    );
    let parsed = full(&xml, 1.0, Insets::default());
    assert_eq!(parsed.clipped, vec![vec![1usize]]);
    assert_eq!(parsed.elements[1].children.len(), 1);
}

#[test]
fn an_element_dropped_under_a_bar_is_not_clipped() {
    let xml = scroll_dump(
        "<node class=\"android.view.View\" resource-id=\"under-nav\" bounds=\"[0,2300][1080,2337]\"/>\
         <node class=\"android.view.View\" resource-id=\"row-b\" bounds=\"[0,2000][1080,2337]\"/>",
    );
    let sides = Insets {
        top: 0.0,
        bottom: 126.0,
        left: 0.0,
        right: 0.0,
    };
    let parsed = full(&xml, 1.0, sides);
    assert_eq!(ids(&parsed.elements), vec![Some("row-b"), Some("outside")]);
    assert_eq!(parsed.clipped, vec![vec![0usize]]);
}

#[test]
fn clipped_paths_follow_promoted_children() {
    let xml = wrap(
        "<node class=\"android.view.View\" bounds=\"[0,63][1080,2337]\"><node class=\"android.view.View\" resource-id=\"holder\" bounds=\"[0,63][1080,2337]\"><node class=\"android.widget.ScrollView\" scrollable=\"true\" bounds=\"[0,100][1080,1000]\"><node class=\"android.view.View\" resource-id=\"r1\" bounds=\"[0,200][1080,400]\"/><node class=\"android.view.View\" resource-id=\"r2\" bounds=\"[0,800][1080,1000]\"/></node></node></node>",
    );
    let parsed = full(&xml, 1.0, Insets::default());
    assert_eq!(parsed.elements[0].children.len(), 2);
    assert_eq!(parsed.clipped, vec![vec![0usize, 1]]);
}

#[test]
fn unreadable_dumps_are_capture_failed() {
    let error = parse_dump(
        b"ERROR: could not get idle state.",
        DENSITY,
        bars(63.0),
        SCREEN,
    )
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::CaptureFailed);
    let error = parse_dump(b"<hierarchy><node", DENSITY, bars(63.0), SCREEN).unwrap_err();
    assert_eq!(error.code, ErrorCode::CaptureFailed);
}

#[test]
fn a_dump_without_nodes_is_a_failed_capture_with_a_hint() {
    for xml in [
        b"<hierarchy rotation=\"0\"/>".as_slice(),
        b"<?xml version='1.0' ?><hierarchy rotation=\"0\"></hierarchy>".as_slice(),
    ] {
        let error = parse_dump(xml, DENSITY, bars(63.0), SCREEN).unwrap_err();
        assert_eq!(error.code, ErrorCode::CaptureFailed);
        assert!(error.message.contains("no UI"));
        let hint = error.hint.unwrap();
        assert!(hint.contains("unlock"));
        assert!(hint.contains("retry"));
    }
}

const DUMP_PATH: &str = "/sdcard/protodactyl-dump.xml";

#[test]
fn fixtures_answer_through_the_fake() {
    let timeout = Duration::from_secs(1);
    let dump = ["shell", "uiautomator", "dump", DUMP_PATH];
    let cat = ["exec-out", "cat", DUMP_PATH];
    let rm = ["shell", "rm", "-f", DUMP_PATH];
    for name in [
        "compose",
        "compose-no-resource-ids",
        "flutter",
        "rn",
        "foreign-2400",
    ] {
        let raw = std::fs::read_to_string(case_dir(name).join("calls.json")).unwrap();
        let json: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(json["recorded"], false, "{name}");
        let adb = case(name);
        let size = adb.run(None, &["shell", "wm", "size"], timeout).unwrap();
        assert!(String::from_utf8_lossy(&size).contains("1080x2400"));
        adb.run(None, &["shell", "wm", "density"], timeout).unwrap();
        let window = adb
            .run(None, &["shell", "dumpsys", "window"], timeout)
            .unwrap();
        assert!(
            read_insets(&String::from_utf8_lossy(&window)).is_some(),
            "{name}"
        );
        adb.run(None, &dump, timeout).unwrap();
        let mut bytes = adb.run(None, &cat, timeout).unwrap();
        if name == "flutter" {
            assert!(dump_is_unready(&bytes));
            adb.run(None, &dump, timeout).unwrap();
            bytes = adb.run(None, &cat, timeout).unwrap();
            assert!(!dump_is_unready(&bytes));
        }
        assert!(!parse(&bytes, DENSITY, bars(63.0)).is_empty(), "{name}");
        adb.run(None, &rm, timeout).unwrap();
    }
}

const DEVICE_LINK: &str = "myapp://login?protodactyl-state=error&x=1&note='a b'&p=100%";
const DEVICE_LINK_QUOTED: &str =
    "'myapp://login?protodactyl-state=error&x=1&note='\\''a b'\\''&p=100%'";
const OPEN_ARGS: [&str; 8] = [
    "shell",
    "am",
    "start",
    "-W",
    "-a",
    "android.intent.action.VIEW",
    "-d",
    "<link>",
];
const RM_ARGS: [&str; 4] = ["shell", "rm", "-f", DUMP_PATH];
const DUMP_ARGS: [&str; 4] = ["shell", "uiautomator", "dump", DUMP_PATH];

struct Flow {
    _dir: tempfile::TempDir,
    adb: FakeAdb,
}

fn device_flow(edit: impl FnOnce(&Path, &mut Vec<Value>)) -> Flow {
    let dir = tempfile::tempdir().unwrap();
    let source = case_dir("device-flow");
    for entry in std::fs::read_dir(&source).unwrap() {
        let entry = entry.unwrap();
        std::fs::copy(entry.path(), dir.path().join(entry.file_name())).unwrap();
    }
    let mut calls: Value =
        serde_json::from_slice(&std::fs::read(source.join("calls.json")).unwrap()).unwrap();
    let list = calls["calls"].as_array_mut().unwrap();
    edit(dir.path(), list);
    std::fs::write(dir.path().join("calls.json"), calls.to_string()).unwrap();
    let adb = FakeAdb::new(dir.path()).unwrap();
    Flow { _dir: dir, adb }
}

fn replace(calls: &mut [Value], args: &[&str], entry: Value) {
    let at = calls
        .iter()
        .position(|call| call["args"] == json!(args))
        .unwrap_or_else(|| panic!("no entry for {args:?}"));
    calls[at] = entry;
}

fn open_link(link: &str) -> Vec<String> {
    let mut args: Vec<String> = OPEN_ARGS.iter().map(|arg| arg.to_string()).collect();
    args[7] = shell_quote(link);
    args
}

fn with_link(calls: &mut Vec<Value>, link: &str) {
    calls.insert(
        6,
        json!({"args": open_link(link), "text": "Starting: Intent { act=android.intent.action.VIEW }\nStatus: ok\n"}),
    );
}

fn phone(serial: &str) -> AdbDevice {
    AdbDevice {
        serial: serial.to_string(),
        model: "Pixel_7".to_string(),
        state: "device".to_string(),
    }
}

fn request(link: Option<&str>, as_is: bool) -> DeviceCaptureRequest {
    DeviceCaptureRequest {
        screen: "login".to_string(),
        state: "error".to_string(),
        link: link.map(str::to_string),
        as_is,
        profile: pixel8(),
        timing: Timing::instant(),
    }
}

fn run(flow: &Flow, link: Option<&str>, as_is: bool) -> protodactyl_model::Result<DeviceCaptured> {
    capture_device(&flow.adb, &phone("R5CT123ABC"), &request(link, as_is))
}

fn call_names(adb: &FakeAdb) -> Vec<String> {
    adb.calls().iter().map(|call| call.join(" ")).collect()
}

fn count(adb: &FakeAdb, args: &[&str]) -> usize {
    adb.calls().iter().filter(|call| *call == args).count()
}

#[test]
fn deep_link_then_capture() {
    let flow = device_flow(|_, calls| with_link(calls, DEVICE_LINK));
    let captured = run(&flow, Some(DEVICE_LINK), false).unwrap();
    let quoted = DEVICE_LINK_QUOTED;
    let expected = vec![
        "shell wm size".to_string(),
        "shell wm density".to_string(),
        "shell getprop ro.build.version.release".to_string(),
        "shell getprop ro.build.version.sdk".to_string(),
        "shell settings get system font_scale".to_string(),
        "shell cmd uimode night".to_string(),
        format!("shell am start -W -a android.intent.action.VIEW -d {quoted}"),
        "shell dumpsys window".to_string(),
        "shell dumpsys window".to_string(),
        format!("shell uiautomator dump {DUMP_PATH}"),
        format!("exec-out cat {DUMP_PATH}"),
        format!("shell rm -f {DUMP_PATH}"),
        "exec-out screencap -p".to_string(),
    ];
    assert_eq!(call_names(&flow.adb), expected);
    assert_eq!(
        flow.adb.calls()[6][7],
        DEVICE_LINK_QUOTED,
        "the link is one single-quoted argument"
    );
    let png = std::fs::read(case_dir("device-flow").join("screen.png")).unwrap();
    assert_eq!(captured.png, png);
    assert_eq!(captured.capture.screen, "login");
    assert_eq!(captured.capture.state, "error");
    assert_eq!(captured.capture.device, "pixel-8");
    assert_eq!(captured.capture.source, CaptureSource::Device);
    assert_eq!(captured.capture.image.as_deref(), Some("capture.png"));
    assert!(captured.warnings.is_empty(), "{:?}", captured.warnings);
    let adapter = captured.capture.adapter.unwrap();
    assert_eq!(adapter.name, "protodactyl-adb");
    assert_eq!(
        adapter.framework_version.as_deref(),
        Some("Android 14 (API 34)")
    );
}

#[test]
fn as_is_skips_link() {
    let flow = device_flow(|_, _| {});
    let captured = run(&flow, Some(DEVICE_LINK), true).unwrap();
    assert!(
        flow.adb
            .calls()
            .iter()
            .all(|call| !call.contains(&"am".to_string())),
        "{:?}",
        call_names(&flow.adb)
    );
    assert_eq!(count(&flow.adb, &RM_ARGS), 1);
    assert_eq!(captured.capture.state, "error");
    let no_link = run(&flow, None, true).unwrap();
    assert_eq!(no_link.capture, captured.capture);
}

#[test]
fn missing_link_is_usage() {
    let flow = device_flow(|_, _| {});
    let error = run(&flow, None, false).unwrap_err();
    assert_eq!(error.code, ErrorCode::Usage);
    assert_eq!(
        error.message,
        "no deep link for login@error; add capture.device.links or pass --as-is to capture what is on screen now"
    );
    assert_eq!(
        error.hint.unwrap(),
        "for example protodactyl config set capture.device.links.login@error=myapp://login, with a deep link your app handles that opens the screen"
    );
    assert!(flow.adb.calls().is_empty());
}

#[test]
fn a_missing_link_for_the_default_state_names_the_plain_screen_key() {
    let flow = device_flow(|_, _| {});
    let mut req = request(None, false);
    req.state = "default".to_string();
    let error = capture_device(&flow.adb, &phone("R5CT123ABC"), &req).unwrap_err();
    assert_eq!(
        error.hint.unwrap(),
        "for example protodactyl config set capture.device.links.login=myapp://login, with a deep link your app handles that opens the screen"
    );
}

#[test]
fn font_scale_and_night_mode_recorded() {
    let flow = device_flow(|_, _| {});
    let captured = run(&flow, None, true).unwrap();
    let info = captured.capture.device_info.clone().unwrap();
    assert_eq!(info.font_scale, 1.3);
    assert!(info.night_mode);
    let written = serde_json::to_value(&captured.capture).unwrap();
    assert_eq!(written["deviceInfo"]["fontScale"], json!(1.3));
    assert_eq!(written["deviceInfo"]["nightMode"], json!(true));

    let scheduled = |value: &str| {
        vec![format!(
            "night mode is scheduled ({value}); pass --mode dark on compare if the phone is dark now"
        )]
    };
    for (font, night, scale, on, warnings) in [
        ("null\n", "Night mode: no\n", 1.0, false, Vec::new()),
        ("\n", "Night mode: auto\n", 1.0, false, scheduled("auto")),
        (
            "0.85\n",
            "Night mode: custom\n",
            0.85,
            false,
            scheduled("custom"),
        ),
        ("2\n", "Night mode: yes\n", 2.0, true, Vec::new()),
    ] {
        let flow = device_flow(|_, calls| {
            replace(
                calls,
                &["shell", "settings", "get", "system", "font_scale"],
                json!({"args": ["shell", "settings", "get", "system", "font_scale"], "text": font}),
            );
            replace(
                calls,
                &["shell", "cmd", "uimode", "night"],
                json!({"args": ["shell", "cmd", "uimode", "night"], "text": night}),
            );
        });
        let captured = run(&flow, None, true).unwrap();
        assert_eq!(captured.warnings, warnings, "{font:?} {night:?}");
        let info = captured.capture.device_info.unwrap();
        assert_eq!(
            (info.font_scale, info.night_mode),
            (scale, on),
            "{font:?} {night:?}"
        );
    }
}

#[test]
fn unreadable_settings_fall_back_with_a_warning() {
    let flow = device_flow(|_, calls| {
        replace(
            calls,
            &["shell", "settings", "get", "system", "font_scale"],
            json!({"args": ["shell", "settings", "get", "system", "font_scale"], "text": "garbage"}),
        );
        replace(
            calls,
            &["shell", "cmd", "uimode", "night"],
            json!({"args": ["shell", "cmd", "uimode", "night"], "fail": "cmd: not found"}),
        );
    });
    let captured = run(&flow, None, true).unwrap();
    let info = captured.capture.device_info.unwrap();
    assert_eq!((info.font_scale, info.night_mode), (1.0, false));
    assert_eq!(captured.warnings.len(), 2, "{:?}", captured.warnings);
}

#[test]
fn dump_retries_then_fails_and_cleans_up() {
    let flow = device_flow(|_, calls| {
        replace(
            calls,
            &DUMP_ARGS,
            json!({"args": DUMP_ARGS, "fail": "ERROR: could not get idle state."}),
        );
    });
    let error = run(&flow, None, true).unwrap_err();
    assert_eq!(error.code, ErrorCode::CaptureFailed);
    assert!(
        error.message.contains("uiautomator dump"),
        "{}",
        error.message
    );
    assert!(error.hint.is_some());
    assert_eq!(count(&flow.adb, &DUMP_ARGS), 3);
    let calls = flow.adb.calls();
    assert_eq!(calls.last().unwrap(), &RM_ARGS);
    assert_eq!(count(&flow.adb, &RM_ARGS), 1);
    assert!(!call_names(&flow.adb).contains(&"exec-out screencap -p".to_string()));
}

#[test]
fn dump_that_recovers_is_retried() {
    let flow = device_flow(|_, calls| {
        calls.insert(
            7,
            json!({"args": DUMP_ARGS, "text": "ERROR: could not get idle state.", "times": 1}),
        );
        calls.insert(
            8,
            json!({"args": DUMP_ARGS, "fail": "adb: device busy", "times": 1}),
        );
    });
    let captured = run(&flow, None, true).unwrap();
    assert_eq!(count(&flow.adb, &DUMP_ARGS), 3);
    assert_eq!(count(&flow.adb, &RM_ARGS), 1);
    assert!(!captured.capture.elements.is_empty());
}

#[test]
fn an_unready_dump_is_retried_then_fails() {
    let flow = device_flow(|dir, _| {
        std::fs::write(
            dir.join("dump.xml"),
            b"<?xml version='1.0'?><hierarchy rotation=\"0\"></hierarchy>",
        )
        .unwrap();
    });
    let error = run(&flow, None, true).unwrap_err();
    assert_eq!(error.code, ErrorCode::CaptureFailed);
    assert_eq!(count(&flow.adb, &DUMP_ARGS), 3);
    assert_eq!(count(&flow.adb, &["exec-out", "cat", DUMP_PATH]), 3);
    assert_eq!(flow.adb.calls().last().unwrap(), &RM_ARGS);
}

#[test]
fn cleanup_runs_on_every_failure_path() {
    const CAT: [&str; 3] = ["exec-out", "cat", DUMP_PATH];
    type Edit = Box<dyn FnOnce(&Path, &mut Vec<Value>)>;
    let cases: Vec<(&str, Edit)> = vec![
        (
            "cat fails",
            Box::new(|_, calls| {
                replace(calls, &CAT, json!({"args": CAT, "fail": "closed"}));
            }),
        ),
        (
            "dump is not xml",
            Box::new(|dir, _| std::fs::write(dir.join("dump.xml"), b"not xml at all").unwrap()),
        ),
        (
            "screencap fails",
            Box::new(|_, calls| {
                replace(
                    calls,
                    &["exec-out", "screencap", "-p"],
                    json!({"args": ["exec-out", "screencap", "-p"], "fail": "closed"}),
                );
            }),
        ),
    ];
    for (name, edit) in cases {
        let flow = device_flow(edit);
        let error = run(&flow, None, true).unwrap_err();
        assert_eq!(error.code, ErrorCode::CaptureFailed, "{name}");
        assert_eq!(count(&flow.adb, &RM_ARGS), 1, "{name}");
    }
}

#[test]
fn a_failing_remove_does_not_hide_the_capture() {
    let flow = device_flow(|_, calls| {
        replace(
            calls,
            &RM_ARGS,
            json!({"args": RM_ARGS, "fail": "read-only"}),
        );
    });
    assert!(run(&flow, None, true).is_ok());
}

#[test]
fn a_failing_remove_does_not_replace_the_real_error() {
    let flow = device_flow(|_, calls| {
        replace(
            calls,
            &RM_ARGS,
            json!({"args": RM_ARGS, "fail": "read-only"}),
        );
        replace(
            calls,
            &DUMP_ARGS,
            json!({"args": DUMP_ARGS, "fail": "no space"}),
        );
    });
    let error = run(&flow, None, true).unwrap_err();
    assert!(error.message.contains("no space"), "{}", error.message);
}

#[test]
fn capture_keeps_full_screen_geometry() {
    let flow = device_flow(|_, _| {});
    let captured = run(&flow, None, true).unwrap();
    let capture = captured.capture;
    let density = 420.0 / 160.0;
    assert_eq!(capture.viewport.density, density);
    assert_eq!(capture.viewport.width, 1080.0 / density);
    assert_eq!(capture.viewport.height, 2400.0 / density);
    assert!((capture.viewport.width * density - 1080.0).abs() < 1e-9);
    assert!((capture.viewport.height * density - 2400.0).abs() < 1e-9);
    assert_ne!(capture.viewport.width.fract(), 0.0);
    assert_eq!(capture.viewport.safe_area, Some([24.0, 0.0, 24.0, 0.0]));
    assert_eq!(capture.system_ui, SystemUi::Cropped);
    assert_eq!(
        find(&capture.elements, "title").bounds,
        Some([24.0, 96.0, 204.57, 40.0])
    );
    assert_eq!(
        find(&capture.elements, "submit").bounds,
        Some([24.0, 685.71, 363.43, 57.14])
    );
    let again = Capture::from_bytes(
        &protodactyl_model::to_canonical_bytes(&capture),
        "capture.json",
    )
    .unwrap();
    assert!((again.viewport.height - capture.viewport.height).abs() < 1e-9);
    assert_eq!(again.viewport.safe_area, capture.viewport.safe_area);
    assert_eq!(again.elements, capture.elements);
    assert_eq!(again.device_info, capture.device_info);
}

#[test]
fn parsed_elements_are_stored_unchanged() {
    let flow = device_flow(|_, _| {});
    let captured = run(&flow, None, true).unwrap();
    let dump = std::fs::read(case_dir("device-flow").join("dump.xml")).unwrap();
    let parsed = parse_dump(&dump, 2.625, bars(63.0), (1080, 2400)).unwrap();
    assert_eq!(captured.capture.elements, parsed.elements);
}

#[test]
fn unreadable_insets_fall_back_to_the_profile_with_a_warning() {
    let flow =
        device_flow(|dir, _| std::fs::write(dir.join("window.txt"), "nothing useful\n").unwrap());
    let captured = run(&flow, None, true).unwrap();
    assert_eq!(
        captured.warnings,
        vec![protodactyl_capture::adb::INSETS_FALLBACK_WARNING]
    );
    assert_eq!(
        captured.capture.viewport.safe_area,
        Some([24.0, 0.0, 24.0, 0.0])
    );
}

#[test]
fn a_screen_that_does_not_settle_warns_and_goes_on() {
    let flow = device_flow(|dir, calls| {
        let text = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();
        let base = text("window.txt");
        let calls_ref = calls;
        let mut entries = Vec::new();
        for index in 0..12 {
            let name = format!("window{index}.txt");
            std::fs::write(
                dir.join(&name),
                format!("{base}\n  mCurrentFocus=Window{{{index:x}abc u0 com.example/.Main}}\n"),
            )
            .unwrap();
            entries.push(json!({"args": ["shell", "dumpsys", "window"], "out": name, "times": 1}));
        }
        for (offset, entry) in entries.into_iter().enumerate() {
            calls_ref.insert(offset, entry);
        }
    });
    let captured = run(&flow, None, true).unwrap();
    assert!(
        captured
            .warnings
            .iter()
            .any(|warning| warning.contains("settle")),
        "{:?}",
        captured.warnings
    );
    assert_eq!(count(&flow.adb, &["shell", "dumpsys", "window"]), 2);
}

#[test]
fn the_wait_for_idle_stops_after_two_equal_polls() {
    let flow = device_flow(|_, _| {});
    run(&flow, None, true).unwrap();
    assert_eq!(count(&flow.adb, &["shell", "dumpsys", "window"]), 2);
}

#[test]
fn override_size_and_density_win() {
    let flow = device_flow(|dir, _| {
        std::fs::write(
            dir.join("wm_size.txt"),
            "Physical size: 1440x3200\nOverride size: 1080x2400\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("wm_density.txt"),
            "Physical density: 560\nOverride density: 420\n",
        )
        .unwrap();
    });
    let captured = run(&flow, None, true).unwrap();
    assert_eq!(captured.capture.viewport.density, 2.625);
    assert!(captured.warnings.is_empty(), "{:?}", captured.warnings);
}

#[test]
fn image_size_wins_over_wm_size_with_a_warning() {
    let flow = device_flow(|dir, _| {
        std::fs::write(dir.join("wm_size.txt"), "Physical size: 1080x2340\n").unwrap();
    });
    let captured = run(&flow, None, true).unwrap();
    assert!(
        captured.warnings.contains(
            &"screencap is 1080x2400 px but wm size reports 1080x2340; using the image size"
                .to_string()
        ),
        "{:?}",
        captured.warnings
    );
    assert_eq!(captured.capture.viewport.height * 2.625, 2400.0);
}

#[test]
fn a_rotated_screen_is_not_a_size_mismatch() {
    let flow = device_flow(|dir, _| {
        std::fs::write(dir.join("wm_size.txt"), "Physical size: 2400x1080\n").unwrap();
    });
    let captured = run(&flow, None, true).unwrap();
    assert!(captured.warnings.is_empty(), "{:?}", captured.warnings);
}

#[test]
fn an_unusable_density_or_size_is_capture_failed() {
    for (name, text) in [
        ("wm_density.txt", "Physical density: abc\n"),
        ("wm_density.txt", "Physical density: 0\n"),
        ("wm_density.txt", ""),
        ("wm_size.txt", "nothing\n"),
    ] {
        let flow = device_flow(|dir, _| std::fs::write(dir.join(name), text).unwrap());
        let error = run(&flow, None, true).unwrap_err();
        assert_eq!(error.code, ErrorCode::CaptureFailed, "{name} {text:?}");
        assert!(error.hint.is_some(), "{name} {text:?}");
        assert_eq!(count(&flow.adb, &DUMP_ARGS), 0, "{name} {text:?}");
    }
}

#[test]
fn a_bad_screenshot_is_capture_failed() {
    fn png_with(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
        bytes.extend_from_slice(&13u32.to_be_bytes());
        bytes.extend_from_slice(b"IHDR");
        bytes.extend_from_slice(&width.to_be_bytes());
        bytes.extend_from_slice(&height.to_be_bytes());
        bytes.extend_from_slice(&[8, 2, 0, 0, 0, 0, 0, 0, 0]);
        bytes
    }
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("empty", Vec::new()),
        ("text", b"error: closed".to_vec()),
        ("truncated", b"\x89PNG\r\n\x1a\n\0\0".to_vec()),
        ("zero width", png_with(0, 2400)),
        ("zero height", png_with(1080, 0)),
    ];
    for (name, bytes) in cases {
        let flow = device_flow(|dir, _| std::fs::write(dir.join("screen.png"), &bytes).unwrap());
        let error = run(&flow, None, true).unwrap_err();
        assert_eq!(error.code, ErrorCode::CaptureFailed, "{name}");
        assert!(
            error.message.contains("screencap"),
            "{name}: {}",
            error.message
        );
        assert_eq!(count(&flow.adb, &RM_ARGS), 1, "{name}");
    }
}

#[test]
fn a_crlf_mangled_screenshot_is_refused() {
    let flow = device_flow(|dir, _| {
        let mut bytes = std::fs::read(dir.join("screen.png")).unwrap();
        bytes.splice(4..5, *b"\r\n");
        std::fs::write(dir.join("screen.png"), bytes).unwrap();
    });
    let error = run(&flow, None, true).unwrap_err();
    assert_eq!(error.code, ErrorCode::CaptureFailed);
}

#[test]
fn a_deep_link_that_opens_nothing_is_capture_failed() {
    let flow = device_flow(|_, calls| {
        calls.insert(
            6,
            json!({"args": open_link(DEVICE_LINK), "text": "Error: Activity not started, unable to resolve Intent { act=android.intent.action.VIEW dat=myapp://login }\n"}),
        );
    });
    let error = run(&flow, Some(DEVICE_LINK), false).unwrap_err();
    assert_eq!(error.code, ErrorCode::CaptureFailed);
    assert!(error.message.contains(DEVICE_LINK), "{}", error.message);
    assert!(error.hint.is_some());
    assert_eq!(count(&flow.adb, &DUMP_ARGS), 0);
}

#[test]
fn an_emulator_serial_gives_an_emulator_capture() {
    let flow = device_flow(|_, _| {});
    let captured =
        capture_device(&flow.adb, &phone("emulator-5554"), &request(None, true)).unwrap();
    assert_eq!(captured.capture.source, CaptureSource::Emulator);
}

#[test]
fn clipped_elements_are_counted_in_the_capture() {
    let rows = r#"<node index="0" text="" resource-id="" class="android.widget.ScrollView" package="p" content-desc="" checkable="false" clickable="false" enabled="true" scrollable="true" visible-to-user="true" bounds="[0,300][1080,1000]"><node index="0" text="One" resource-id="" class="android.widget.TextView" package="p" content-desc="" checkable="false" clickable="false" enabled="true" scrollable="false" visible-to-user="true" bounds="[0,300][1080,700]"/><node index="1" text="Two" resource-id="" class="android.widget.TextView" package="p" content-desc="" checkable="false" clickable="false" enabled="true" scrollable="false" visible-to-user="true" bounds="[0,700][1080,900]"/><node index="2" text="Three" resource-id="" class="android.widget.TextView" package="p" content-desc="" checkable="false" clickable="false" enabled="true" scrollable="false" visible-to-user="true" bounds="[0,900][1080,1000]"/></node>"#;
    let xml = String::from_utf8(wrap(rows)).unwrap();
    let expected = parse_dump(xml.as_bytes(), 2.625, bars(63.0), (1080, 2400))
        .unwrap()
        .clipped
        .len() as u32;
    assert!(expected > 0);
    let flow = device_flow(|dir, _| std::fs::write(dir.join("dump.xml"), &xml).unwrap());
    let captured = run(&flow, None, true).unwrap();
    let info = captured.capture.device_info.unwrap();
    assert_eq!(info.clipped_elements, expected);
    let plain = flow_plain_info();
    assert_eq!(plain.clipped_elements, 0);
}

fn flow_plain_info() -> DeviceSettings {
    let flow = device_flow(|_, _| {});
    run(&flow, None, true).unwrap().capture.device_info.unwrap()
}

#[test]
fn device_info_is_optional_in_the_contract() {
    let flow = device_flow(|_, _| {});
    let mut capture = run(&flow, None, true).unwrap().capture;
    let with = serde_json::to_value(&capture).unwrap();
    assert!(with["deviceInfo"].get("clippedElements").is_none());
    capture.device_info = None;
    let without = serde_json::to_value(&capture).unwrap();
    assert!(without.get("deviceInfo").is_none());
    let parsed: Capture = serde_json::from_value(without).unwrap();
    assert!(parsed.device_info.is_none());
    let old: DeviceSettings =
        serde_json::from_value(json!({"fontScale": 1, "nightMode": false})).unwrap();
    assert_eq!(old.clipped_elements, 0);
}

#[test]
fn device_links_config_round_trips_and_is_skipped_when_empty() {
    let empty = CaptureConfig::default();
    assert!(empty.is_empty());
    assert!(
        serde_json::to_value(&empty)
            .unwrap()
            .get("device")
            .is_none()
    );
    let config: CaptureConfig = serde_json::from_value(json!({
        "device": {"links": {"login": "myapp://login", "login@error": "myapp://login?e=1"}}
    }))
    .unwrap();
    assert!(!config.is_empty());
    assert_eq!(config.device.links.len(), 2);
    assert_eq!(
        serde_json::to_value(&config).unwrap()["device"]["links"]["login"],
        "myapp://login"
    );
    assert!(DeviceCaptureConfig::default().is_empty());
    assert!(serde_json::from_value::<CaptureConfig>(json!({"device": {"nope": 1}})).is_err());
}

#[test]
fn link_for_a_state_follows_the_web_rule() {
    let mut links = std::collections::BTreeMap::new();
    links.insert("login".to_string(), "myapp://login".to_string());
    links.insert(
        "login@error".to_string(),
        "myapp://login/special".to_string(),
    );
    links.insert("home".to_string(), "myapp://home?tab=1".to_string());
    links.insert("plain".to_string(), "myapp://plain#top".to_string());
    assert_eq!(
        resolve_device_link(&links, "login", "error").as_deref(),
        Some("myapp://login/special")
    );
    assert_eq!(
        resolve_device_link(&links, "login", "default").as_deref(),
        Some("myapp://login")
    );
    assert_eq!(
        resolve_device_link(&links, "login", "empty").as_deref(),
        Some("myapp://login?protodactyl-state=empty")
    );
    assert_eq!(
        resolve_device_link(&links, "home", "a b").as_deref(),
        Some("myapp://home?tab=1&protodactyl-state=a%20b")
    );
    assert_eq!(
        resolve_device_link(&links, "plain", "x").as_deref(),
        Some("myapp://plain?protodactyl-state=x#top")
    );
    assert_eq!(resolve_device_link(&links, "other", "default"), None);
    assert_eq!(resolve_device_link(&links, "other", "error"), None);
}

#[test]
fn a_link_with_every_special_character_is_one_literal_argument() {
    let link = "myapp://a b?x=1&y='z'&p=100%";
    let flow = device_flow(|_, calls| with_link(calls, link));
    run(&flow, Some(link), false).unwrap();
    let open = flow
        .adb
        .calls()
        .into_iter()
        .find(|call| call.get(1).map(String::as_str) == Some("am"))
        .unwrap();
    assert_eq!(open.len(), 8);
    assert_eq!(open[7], r"'myapp://a b?x=1&y='\''z'\''&p=100%'");
}

#[test]
fn a_task_brought_to_the_front_is_not_an_error() {
    let flow = device_flow(|_, calls| {
        calls.insert(
            6,
            json!({"args": open_link(DEVICE_LINK), "text": "Starting: Intent { act=android.intent.action.VIEW }\nWarning: Activity not started, its current task has been brought to the front\nStatus: ok\n"}),
        );
    });
    let captured = run(&flow, Some(DEVICE_LINK), false).unwrap();
    assert_eq!(count(&flow.adb, &DUMP_ARGS), 1);
    assert!(captured.warnings.is_empty(), "{:?}", captured.warnings);
}

#[test]
fn timing_defaults_are_the_ruled_values() {
    let timing = Timing::default();
    assert_eq!(timing.settle, Duration::from_secs(1));
    assert_eq!(timing.idle_poll, Duration::from_millis(300));
    assert_eq!(timing.idle_max, Duration::from_secs(10));
    assert_eq!(timing.retry, Duration::from_secs(1));
    let instant = Timing::instant();
    assert_eq!(instant.settle, Duration::ZERO);
    assert_eq!(instant.idle_poll, Duration::ZERO);
    assert_eq!(instant.idle_max, Duration::ZERO);
    assert_eq!(instant.retry, Duration::ZERO);
}

struct FakeClock {
    base: Instant,
    offset: std::sync::Mutex<Duration>,
}

impl FakeClock {
    fn new() -> FakeClock {
        FakeClock {
            base: Instant::now(),
            offset: std::sync::Mutex::new(Duration::ZERO),
        }
    }

    fn advance(&self, by: Duration) {
        *self.offset.lock().unwrap() += by;
    }

    fn elapsed(&self) -> Duration {
        *self.offset.lock().unwrap()
    }
}

impl Clock for FakeClock {
    fn now(&self) -> Instant {
        self.base + self.elapsed()
    }

    fn sleep(&self, duration: Duration) {
        self.advance(duration);
    }
}

struct SlowPolls<'a> {
    inner: &'a FakeAdb,
    clock: &'a FakeClock,
    cost: Duration,
}

impl AdbExec for SlowPolls<'_> {
    fn run(
        &self,
        serial: Option<&str>,
        args: &[&str],
        timeout: Duration,
    ) -> protodactyl_model::Result<Vec<u8>> {
        if args == ["shell", "dumpsys", "window"] {
            self.clock.advance(self.cost);
        }
        self.inner.run(serial, args, timeout)
    }
}

fn never_settling() -> Flow {
    device_flow(|dir, calls| {
        let base = std::fs::read_to_string(dir.join("window.txt")).unwrap();
        for index in 0..60 {
            let name = format!("window{index}.txt");
            std::fs::write(
                dir.join(&name),
                format!("{base}\n  mCurrentFocus=Window{{{index:x}abc u0 com.example/.Main}}\n"),
            )
            .unwrap();
            calls.insert(
                index,
                json!({"args": ["shell", "dumpsys", "window"], "out": name, "times": 1}),
            );
        }
    })
}

fn slow_capture(flow: &Flow, timing: Timing, cost: Duration) -> (DeviceCaptured, FakeClock) {
    let clock = FakeClock::new();
    let slow = SlowPolls {
        inner: &flow.adb,
        clock: &clock,
        cost,
    };
    let mut req = request(None, true);
    req.timing = timing;
    let captured = capture_device_with_clock(&slow, &phone("R5CT123ABC"), &req, &clock).unwrap();
    (captured, clock)
}

#[test]
fn the_idle_wait_is_bounded_by_time_not_by_polls() {
    let flow = never_settling();
    let (captured, clock) = slow_capture(&flow, Timing::default(), Duration::from_secs(2));
    let polls = count(&flow.adb, &["shell", "dumpsys", "window"]);
    assert_eq!(polls, 5);
    assert!(
        captured
            .warnings
            .contains(&"the screen did not settle within 10 s; captured it as it was".to_string()),
        "{:?}",
        captured.warnings
    );
    let spent = clock.elapsed();
    assert!(spent >= Duration::from_secs(10), "{spent:?}");
    assert!(spent < Duration::from_secs(20), "{spent:?}");
}

#[test]
fn the_warning_names_the_configured_limit() {
    let flow = never_settling();
    let timing = Timing {
        idle_max: Duration::from_secs(4),
        ..Timing::default()
    };
    let (captured, _) = slow_capture(&flow, timing, Duration::from_secs(2));
    assert_eq!(count(&flow.adb, &["shell", "dumpsys", "window"]), 2);
    assert!(
        captured
            .warnings
            .contains(&"the screen did not settle within 4 s; captured it as it was".to_string()),
        "{:?}",
        captured.warnings
    );
}

#[test]
fn a_slow_but_settled_screen_does_not_warn() {
    let flow = device_flow(|_, _| {});
    let (captured, _) = slow_capture(&flow, Timing::default(), Duration::from_secs(8));
    assert_eq!(count(&flow.adb, &["shell", "dumpsys", "window"]), 2);
    assert!(captured.warnings.is_empty(), "{:?}", captured.warnings);
}

fn emulator_api37() -> FakeAdb {
    case("emulator-api37")
}

fn emulator() -> AdbDevice {
    AdbDevice {
        serial: "emulator-5554".to_string(),
        model: "sdk_gphone16k_x86_64".to_string(),
        state: "device".to_string(),
    }
}

fn count_elements(elements: &[Element]) -> usize {
    elements
        .iter()
        .map(|element| 1 + count_elements(&element.children))
        .sum()
}

fn find_id<'a>(elements: &'a [Element], id: &str) -> Option<&'a Element> {
    elements.iter().find_map(|element| {
        if element.id.as_deref() == Some(id) {
            Some(element)
        } else {
            find_id(&element.children, id)
        }
    })
}

fn find_text<'a>(elements: &'a [Element], text: &str) -> Option<&'a Element> {
    elements.iter().find_map(|element| {
        if element.text.as_deref() == Some(text) {
            Some(element)
        } else {
            find_text(&element.children, text)
        }
    })
}

#[test]
fn the_recorded_emulator_fixture_is_marked_recorded() {
    let raw = std::fs::read_to_string(case_dir("emulator-api37").join("calls.json")).unwrap();
    let json: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(json["recorded"], true);
}

#[test]
fn a_real_emulator_is_listed_and_selected() {
    let adb = emulator_api37();
    let found = select_device(&adb, AdbSource::Emulator, None).unwrap();
    assert_eq!(found, emulator());
    let named = select_device(&adb, AdbSource::Emulator, Some("emulator-5554")).unwrap();
    assert_eq!(named.serial, "emulator-5554");
    assert!(select_device(&adb, AdbSource::Device, None).is_err());
}

#[test]
fn real_size_and_density_answers_are_read() {
    let adb = emulator_api37();
    assert_eq!(
        read_screen_size(&adb, "emulator-5554").unwrap(),
        (1344, 2992)
    );
    assert_eq!(read_density(&adb, "emulator-5554").unwrap(), 3.0);
}

#[test]
fn real_window_state_gives_the_bar_insets() {
    let window = window_text("emulator-api37");
    assert_eq!(
        read_insets(&window),
        Some(Insets {
            top: 159.0,
            bottom: 72.0,
            left: 0.0,
            right: 0.0
        })
    );
    assert!(window.contains(
        "mCurrentFocus=Window{12cb1b3 u0 com.android.settings/com.android.settings.Settings$DisplaySettingsActivity}"
    ));
    assert!(window.contains("Display: mDisplayId=0 (organized)"));
    assert!(window.contains("type=statusBars frame=[0,0][1344,159] visible=true"));
    assert!(window.contains("type=navigationBars frame=[0,2920][1344,2992] visible=true"));
}

#[test]
fn a_hidden_status_bar_source_leaves_no_top_inset() {
    let window = window_text("emulator-api37").replace(
        "type=statusBars frame=[0,0][1344,159] visible=true",
        "type=statusBars frame=[0,0][0,0] visible=false",
    );
    assert_eq!(
        read_insets(&window),
        Some(Insets {
            top: 0.0,
            bottom: 72.0,
            left: 0.0,
            right: 0.0
        })
    );
}

#[test]
fn the_real_dump_is_ready_and_parses() {
    let xml = dump_bytes("emulator-api37");
    assert!(!dump_is_unready(&xml));
    let insets = Insets {
        top: 159.0,
        bottom: 72.0,
        left: 0.0,
        right: 0.0,
    };
    let parsed = parse_dump(&xml, 3.0, insets, (1344, 2992)).unwrap();
    assert!(count_elements(&parsed.elements) >= 30);
    let brightness = find_text(&parsed.elements, "Brightness").unwrap();
    assert_eq!(brightness.bounds, Some([24.0, 133.0, 408.0, 19.0]));
    assert_eq!(brightness.id.as_deref(), Some("title"));
    let size = find_text(&parsed.elements, "Display size & text").unwrap();
    assert_eq!(size.bounds, Some([32.0, 582.67, 130.0, 21.67]));
    let switch = find_id(&parsed.elements, "switchWidget").unwrap();
    assert_eq!(switch.role, "switch");
    assert_eq!(switch.bounds, Some([364.0, 504.33, 52.0, 48.0]));
    assert_eq!(switch.text.as_deref(), Some("Dark theme"));
    assert_eq!(
        find_text(&parsed.elements, "Navigate up").unwrap().role,
        "button"
    );
}

#[test]
fn a_real_emulator_capture_replays() {
    let adb = emulator_api37();
    let request = DeviceCaptureRequest {
        screen: "home".to_string(),
        state: "default".to_string(),
        link: None,
        as_is: true,
        profile: pixel8(),
        timing: Timing::instant(),
    };
    let captured = capture_device(&adb, &emulator(), &request).unwrap();
    assert!(captured.warnings.is_empty(), "{:?}", captured.warnings);
    let capture = captured.capture;
    assert_eq!(capture.source, CaptureSource::Emulator);
    assert_eq!(capture.system_ui, SystemUi::Cropped);
    assert_eq!(capture.viewport.width, 448.0);
    assert_eq!(capture.viewport.density, 3.0);
    assert!((capture.viewport.height - 2992.0 / 3.0).abs() < 1e-9);
    assert_eq!(capture.viewport.safe_area, Some([53.0, 0.0, 24.0, 0.0]));
    assert_eq!(
        capture.adapter.unwrap().framework_version.as_deref(),
        Some("Android 17 (API 37)")
    );
    let info = capture.device_info.unwrap();
    assert_eq!(info.font_scale, 1.0);
    assert!(!info.night_mode);
    assert!(count_elements(&capture.elements) >= 30);
    let png = std::fs::read(case_dir("emulator-api37").join("screen.png")).unwrap();
    assert_eq!(captured.png, png);
    assert_eq!(
        &captured.png[16..24],
        &[0, 0, 5, 0x40, 0, 0, 0x0b, 0xb0],
        "1344x2992"
    );
    let top: Vec<_> = adb
        .calls()
        .iter()
        .map(|call| call.join(" "))
        .filter(|call| call.contains("dumpsys") || call.contains("screencap"))
        .collect();
    assert_eq!(
        top,
        vec![
            "shell dumpsys window",
            "shell dumpsys window",
            "exec-out screencap -p"
        ]
    );
}

struct Edited {
    _dir: tempfile::TempDir,
    adb: FakeAdb,
}

fn emulator_with_window(edit: impl FnOnce(String) -> String) -> Edited {
    let dir = tempfile::tempdir().unwrap();
    let source = case_dir("emulator-api37");
    for entry in std::fs::read_dir(&source).unwrap() {
        let entry = entry.unwrap();
        std::fs::copy(entry.path(), dir.path().join(entry.file_name())).unwrap();
    }
    let window = edit(window_text("emulator-api37"));
    std::fs::write(dir.path().join("window.txt"), window).unwrap();
    let adb = FakeAdb::new(dir.path()).unwrap();
    Edited { _dir: dir, adb }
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

fn focused(focus: &str) -> Edited {
    emulator_with_window(|text| with_focus(&text, focus))
}

fn emulator_request(profile: protodactyl_model::DeviceProfile) -> DeviceCaptureRequest {
    DeviceCaptureRequest {
        screen: "home".to_string(),
        state: "default".to_string(),
        link: None,
        as_is: true,
        profile,
        timing: Timing::instant(),
    }
}

fn capture_emulator(edited: &Edited, profile: protodactyl_model::DeviceProfile) -> DeviceCaptured {
    capture_device(&edited.adb, &emulator(), &emulator_request(profile)).unwrap()
}

#[test]
fn a_system_surface_in_front_is_named_and_warned_about() {
    for (line, name) in [
        (
            "mCurrentFocus=Window{4f1a2b u0 NotificationShade}",
            "NotificationShade",
        ),
        ("mCurrentFocus=Window{4f1a2b u0 Keyguard}", "Keyguard"),
        ("mCurrentFocus=Window{4f1a2b u0 StatusBar}", "StatusBar"),
        (
            "mCurrentFocus=Window{4f1a2b u0 android/com.android.internal.app.ResolverActivity}",
            "android/com.android.internal.app.ResolverActivity",
        ),
        (
            "mCurrentFocus=Window{4f1a2b u0 com.android.intentresolver/com.android.intentresolver.ChooserActivity}",
            "com.android.intentresolver/com.android.intentresolver.ChooserActivity",
        ),
        ("mCurrentFocus=null", "null"),
    ] {
        let captured = capture_emulator(&focused(line), pixel8());
        assert_eq!(captured.window.as_deref(), Some(name), "{line}");
        assert_eq!(
            captured.warnings,
            vec![format!(
                "the screen in front is {name}, not an app; unlock the phone and open the app, then capture again"
            )],
            "{line}"
        );
    }
}

#[test]
fn a_focused_app_is_reported_without_a_warning() {
    let captured = capture_emulator(&emulator_with_window(|text| text), pixel8());
    assert_eq!(
        captured.window.as_deref(),
        Some("com.android.settings/com.android.settings.Settings$DisplaySettingsActivity")
    );
    assert!(captured.warnings.is_empty(), "{:?}", captured.warnings);
}

#[test]
fn a_focus_line_that_cannot_be_parsed_reports_no_window_and_no_warning() {
    for line in [
        "mCurrentFocus=Window{",
        "mCurrentFocus=Window{}",
        "mCurrentFocus=Window{4f1a2b}",
        "mCurrentFocus=garbage",
        "mCurrentFocus=",
    ] {
        let captured = capture_emulator(&focused(line), pixel8());
        assert_eq!(captured.window, None, "{line}");
        assert!(
            captured.warnings.is_empty(),
            "{line}: {:?}",
            captured.warnings
        );
    }
    let without = emulator_with_window(|text| {
        text.split_inclusive('\n')
            .filter(|line| !line.contains("mCurrentFocus="))
            .collect()
    });
    let captured = capture_emulator(&without, pixel8());
    assert_eq!(captured.window, None);
    assert!(captured.warnings.is_empty(), "{:?}", captured.warnings);
}

const HIDDEN_BAR_WARNING: &str = "the status bar was hidden when the screen was read (top inset 0); if the app shows a status bar, capture again once it is visible";
const STATUS_BAR_VISIBLE: &str = "type=statusBars frame=[0,0][1344,159] visible=true";

fn hidden_bar(text: String) -> String {
    text.replace(
        STATUS_BAR_VISIBLE,
        "type=statusBars frame=[0,0][0,0] visible=false",
    )
}

fn without_bar_source(text: String) -> String {
    let replaced = text.replace(
        STATUS_BAR_VISIBLE,
        "type=captionBar frame=[0,0][1344,159] visible=true",
    );
    assert_ne!(replaced, text);
    replaced
}

#[test]
fn a_hidden_status_bar_warns_in_a_capture() {
    let captured = capture_emulator(&emulator_with_window(hidden_bar), pixel8());
    assert_eq!(captured.warnings, vec![HIDDEN_BAR_WARNING]);
    assert_eq!(
        captured.capture.viewport.safe_area,
        Some([0.0, 0.0, 24.0, 0.0])
    );
}

#[test]
fn a_hidden_status_bar_warns_even_when_the_profile_has_none() {
    let mut profile = pixel8();
    profile.status_bar = 0.0;
    let captured = capture_emulator(&emulator_with_window(hidden_bar), profile);
    assert_eq!(captured.warnings, vec![HIDDEN_BAR_WARNING]);
}

#[test]
fn a_zero_top_inset_warns_when_the_profile_has_a_status_bar() {
    let captured = capture_emulator(&emulator_with_window(without_bar_source), pixel8());
    assert_eq!(captured.warnings, vec![HIDDEN_BAR_WARNING]);
}

#[test]
fn a_zero_top_inset_with_nothing_hidden_and_no_profile_bar_is_quiet() {
    let mut profile = pixel8();
    profile.status_bar = 0.0;
    let captured = capture_emulator(&emulator_with_window(without_bar_source), profile);
    assert!(captured.warnings.is_empty(), "{:?}", captured.warnings);
}

#[test]
fn a_visible_status_bar_gives_no_hidden_bar_warning() {
    let captured = capture_emulator(&emulator_with_window(|text| text), pixel8());
    assert!(captured.warnings.is_empty(), "{:?}", captured.warnings);
    assert_eq!(
        captured.capture.viewport.safe_area,
        Some([53.0, 0.0, 24.0, 0.0])
    );
}
