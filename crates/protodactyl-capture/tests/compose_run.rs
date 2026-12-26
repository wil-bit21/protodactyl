use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use protodactyl_capture::compose::{
    ComposeRun, class_name, find_test, java_major, kotlin_string, run_compose, test_class_name,
};
use protodactyl_capture::devserver::process_env;
use protodactyl_model::{DeviceProfile, ErrorCode, builtin_devices};

fn device() -> DeviceProfile {
    builtin_devices()
        .into_iter()
        .find(|d| d.id == "pixel-8")
        .unwrap()
}

fn script(dir: &Path, name: &str, windows: &str, unix: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, if cfg!(windows) { windows } else { unix }).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    path
}

fn gradlew_name() -> &'static str {
    if cfg!(windows) {
        "gradlew.bat"
    } else {
        "gradlew"
    }
}

fn fake_java(version: &str) -> (tempfile::TempDir, BTreeMap<String, String>) {
    let home = tempfile::tempdir().unwrap();
    let bin = home.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    script(
        &bin,
        if cfg!(windows) { "java.bat" } else { "java" },
        &format!("@echo off\r\necho openjdk version \"{version}\" 1>&2\r\n"),
        &format!("#!/bin/sh\necho 'openjdk version \"{version}\"' >&2\n"),
    );
    let mut env = process_env();
    env.insert(
        "JAVA_HOME".to_string(),
        home.path().to_string_lossy().into_owned(),
    );
    (home, env)
}

fn app(test_dir: &str, package: Option<&str>) -> tempfile::TempDir {
    let app = tempfile::tempdir().unwrap();
    std::fs::write(app.path().join("settings.gradle.kts"), "").unwrap();
    let module = app.path().join("app");
    std::fs::create_dir_all(&module).unwrap();
    std::fs::write(module.join("build.gradle.kts"), "").unwrap();
    let tests = module.join(test_dir);
    std::fs::create_dir_all(&tests).unwrap();
    let head = package.map_or(String::new(), |p| format!("package {p}\n\n"));
    std::fs::write(
        tests.join("LoginProtodactylTest.kt"),
        format!("{head}class LoginProtodactylTest\n"),
    )
    .unwrap();
    app
}

fn run_for<'a>(
    app: &'a Path,
    device: &'a DeviceProfile,
    fonts: &'a [String],
    secs: u64,
) -> ComposeRun<'a> {
    ComposeRun {
        app_root: app,
        module: None,
        screen: "login",
        state: "default",
        device,
        fonts,
        out_dir: app.join("design/.protodactyl/captures/compose/login@default"),
        timeout: Duration::from_secs(secs),
        progress: false,
    }
}

#[test]
fn class_name_from_id_table() {
    let table = [
        ("login", "Login"),
        ("login-form", "LoginForm"),
        ("login_form", "LoginForm"),
        ("a.b-c_d", "ABCD"),
        ("2fa", "Screen2fa"),
        ("Home", "Home"),
        ("x", "X"),
        ("sign-in-2", "SignIn2"),
    ];
    for (id, want) in table {
        assert_eq!(class_name(id).unwrap(), want, "{id}");
        assert_eq!(
            test_class_name(id).unwrap(),
            format!("{want}ProtodactylTest")
        );
    }
    assert!(class_name("").is_err());
    assert!(class_name("--").is_err());
}

#[test]
fn state_names_are_escaped() {
    assert_eq!(kotlin_string("plain"), "plain");
    assert_eq!(kotlin_string("a\"b"), "a\\\"b");
    assert_eq!(kotlin_string("a\\b"), "a\\\\b");
    assert_eq!(kotlin_string("$x ${y}"), "\\$x \\${y}");
    assert_eq!(kotlin_string("a\nb\tc\r"), "a\\nb\\tc\\r");
}

#[test]
fn java_versions_are_read_from_the_banner() {
    let table = [
        ("openjdk version \"17.0.9\" 2023-10-17\n", Some(17)),
        ("openjdk version \"21\" 2023-09-19\n", Some(21)),
        ("java version \"1.8.0_392\"\n", Some(8)),
        ("openjdk version \"25-ea\" 2025-09-16\n", Some(25)),
        ("openjdk version \"11.0.2\" 2019-01-15\n", Some(11)),
        (
            "Picked up JAVA_TOOL_OPTIONS: -Xmx1g\nopenjdk version \"17.0.1\"\n",
            Some(17),
        ),
        ("nonsense", None),
    ];
    for (text, want) in table {
        assert_eq!(java_major(text), want, "{text}");
    }
}

#[test]
fn finds_test_in_nested_module_and_reads_the_package() {
    let app = tempfile::tempdir().unwrap();
    let module = app.path().join("feature/login");
    std::fs::create_dir_all(module.join("src/test/java/com/acme")).unwrap();
    std::fs::write(module.join("build.gradle"), "").unwrap();
    std::fs::write(
        module.join("src/test/java/com/acme/LoginProtodactylTest.kt"),
        "package com.acme\n\nclass LoginProtodactylTest\n",
    )
    .unwrap();
    let found = find_test(app.path(), "LoginProtodactylTest", None).unwrap();
    assert_eq!(found.module, ":feature:login");
    assert_eq!(found.fqn, "com.acme.LoginProtodactylTest");
    assert!(found.file.ends_with("LoginProtodactylTest.kt"));
}

#[test]
fn test_without_a_package_line_uses_the_bare_class_name() {
    let app = app("src/test/kotlin", None);
    let found = find_test(app.path(), "LoginProtodactylTest", None).unwrap();
    assert_eq!(found.fqn, "LoginProtodactylTest");
    assert_eq!(found.module, ":app");
}

#[test]
fn files_outside_gradle_modules_and_build_outputs_are_ignored() {
    let app = tempfile::tempdir().unwrap();
    let stray = app.path().join("notes/src/test/kotlin");
    std::fs::create_dir_all(&stray).unwrap();
    std::fs::write(
        stray.join("LoginProtodactylTest.kt"),
        "class LoginProtodactylTest\n",
    )
    .unwrap();
    let built = app.path().join("app/build/tmp/src/test/kotlin");
    std::fs::create_dir_all(&built).unwrap();
    std::fs::write(app.path().join("app/build.gradle.kts"), "").unwrap();
    std::fs::write(
        built.join("LoginProtodactylTest.kt"),
        "class LoginProtodactylTest\n",
    )
    .unwrap();
    let error = find_test(app.path(), "LoginProtodactylTest", None).unwrap_err();
    assert_eq!(error.code, ErrorCode::Usage);
}

#[test]
fn two_modules_with_the_test_need_a_module_flag() {
    let app = app("src/test/kotlin/protodactyl", Some("protodactyl"));
    let other = app.path().join("lib/src/test/kotlin");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(app.path().join("lib/build.gradle.kts"), "").unwrap();
    std::fs::write(
        other.join("LoginProtodactylTest.kt"),
        "class LoginProtodactylTest\n",
    )
    .unwrap();
    let error = find_test(app.path(), "LoginProtodactylTest", None).unwrap_err();
    assert_eq!(error.code, ErrorCode::Usage);
    assert!(error.hint.unwrap().contains("--module"));
    let found = find_test(app.path(), "LoginProtodactylTest", Some("lib")).unwrap();
    assert_eq!(found.module, ":lib");
    let found = find_test(app.path(), "LoginProtodactylTest", Some(":app")).unwrap();
    assert_eq!(found.fqn, "protodactyl.LoginProtodactylTest");
}

#[test]
fn missing_gradlew_is_capture_failed_before_anything_runs() {
    let app = app("src/test/kotlin/protodactyl", Some("protodactyl"));
    let (_home, env) = fake_java("17.0.9");
    let device = device();
    let error = run_compose(&run_for(app.path(), &device, &[], 30), &env).unwrap_err();
    assert_eq!(error.code, ErrorCode::CaptureFailed);
    assert!(error.message.contains("gradlew"), "{}", error.message);
    assert!(error.hint.unwrap().contains("wrapper"));
}

#[test]
fn old_jdk_is_capture_failed_naming_the_version() {
    let app = app("src/test/kotlin/protodactyl", Some("protodactyl"));
    script(app.path(), gradlew_name(), "@echo off\r\n", "#!/bin/sh\n");
    let (_home, env) = fake_java("11.0.2");
    let device = device();
    let error = run_compose(&run_for(app.path(), &device, &[], 30), &env).unwrap_err();
    assert_eq!(error.code, ErrorCode::CaptureFailed);
    assert_eq!(error.message, "JDK 17 or newer is required (found 11.0.2)");
    assert_eq!(error.hint.as_deref(), Some("set JAVA_HOME to a JDK 17"));
}

#[test]
fn timeout_kills_the_tree_and_fails_the_capture() {
    let app = app("src/test/kotlin/protodactyl", Some("protodactyl"));
    script(
        app.path(),
        gradlew_name(),
        "@echo off\r\nif \"%1\"==\"--stop\" exit /b 0\r\necho starting\r\nping -n 60 127.0.0.1 >nul\r\n",
        "#!/bin/sh\n[ \"$1\" = \"--stop\" ] && exit 0\necho starting\nsleep 60\n",
    );
    let (_home, env) = fake_java("17.0.9");
    let device = device();
    let started = Instant::now();
    let error = run_compose(&run_for(app.path(), &device, &[], 2), &env).unwrap_err();
    assert!(started.elapsed() < Duration::from_secs(30));
    assert_eq!(error.code, ErrorCode::CaptureFailed);
    assert!(
        error.message.contains("did not finish"),
        "{}",
        error.message
    );
    assert!(
        error.details.unwrap()["log"]
            .as_str()
            .unwrap()
            .contains("starting")
    );
}

fn failing(app: &Path, windows_body: &str, unix_body: &str) {
    script(
        app,
        gradlew_name(),
        &format!("@echo off\r\n{windows_body}exit /b 1\r\n"),
        &format!("#!/bin/sh\n{unix_body}exit 1\n"),
    );
}

#[test]
fn gradle_sdk_missing_has_hint() {
    let app = app("src/test/kotlin/protodactyl", Some("protodactyl"));
    failing(
        app.path(),
        "echo SDK location not found. Define a valid SDK location\r\n",
        "echo 'SDK location not found. Define a valid SDK location'\n",
    );
    let (_home, env) = fake_java("17.0.9");
    let device = device();
    let error = run_compose(&run_for(app.path(), &device, &[], 30), &env).unwrap_err();
    assert_eq!(error.code, ErrorCode::CaptureFailed);
    assert_eq!(
        error.hint.as_deref(),
        Some("set ANDROID_HOME or sdk.dir in local.properties")
    );
}

#[test]
fn unsupported_class_file_has_the_jdk_hint() {
    let app = app("src/test/kotlin/protodactyl", Some("protodactyl"));
    failing(
        app.path(),
        "echo Unsupported class file major version 65\r\n",
        "echo 'Unsupported class file major version 65'\n",
    );
    let (_home, env) = fake_java("17.0.9");
    let device = device();
    let error = run_compose(&run_for(app.path(), &device, &[], 30), &env).unwrap_err();
    assert_eq!(error.hint.as_deref(), Some("set JAVA_HOME to a JDK 17"));
}

#[test]
fn unresolved_adapter_has_the_wiring_hint() {
    let app = app("src/test/kotlin/protodactyl", Some("protodactyl"));
    failing(
        app.path(),
        "echo Could not resolve dev.protodactyl:protodactyl-compose:0.1.0\r\n",
        "echo 'Could not resolve dev.protodactyl:protodactyl-compose:0.1.0'\n",
    );
    let (_home, env) = fake_java("17.0.9");
    let device = device();
    let error = run_compose(&run_for(app.path(), &device, &[], 30), &env).unwrap_err();
    let hint = error.hint.unwrap();
    assert!(
        hint.contains("protodactyl scaffold compose login --wire"),
        "{hint}"
    );
}

#[test]
fn failed_test_reports_head_and_tail_and_a_plain_hint() {
    let app = app("src/test/kotlin/protodactyl", Some("protodactyl"));
    failing(
        app.path(),
        "for /L %%i in (1,1,200) do echo log line %%i\r\n",
        "i=1\nwhile [ $i -le 200 ]; do echo \"log line $i\"; i=$((i+1)); done\n",
    );
    let (_home, env) = fake_java("17.0.9");
    let device = device();
    let error = run_compose(&run_for(app.path(), &device, &[], 30), &env).unwrap_err();
    let log = error.details.as_ref().unwrap()["log"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        log.contains("log line 1\n") || log.starts_with("log line 1"),
        "{log}"
    );
    assert!(log.contains("log line 30"), "{log}");
    assert!(!log.contains("log line 31\n"), "{log}");
    assert!(log.contains("log line 171"), "{log}");
    assert!(log.contains("log line 200"), "{log}");
    assert!(!log.contains("log line 100\n"), "{log}");
    assert!(error.hint.unwrap().contains("--rerun"));
}

#[test]
fn font_failure_has_hint_from_error_file() {
    let app = app("src/test/kotlin/protodactyl", Some("protodactyl"));
    let out = app
        .path()
        .join("design/.protodactyl/captures/compose/login@default");
    let error_json = app.path().join("error.json");
    std::fs::write(
        &error_json,
        r#"{"code":"font_not_applied","message":"font family \"Inter\" is not applied to text \"Hello\"","hint":"build a FontFamily from res/font and use it in the theme typography","summary":"\"Hello\" uses Default"}"#,
    )
    .unwrap();
    let copy = if cfg!(windows) {
        format!(
            "@echo off\r\ncopy /Y \"{}\" \"{}\" >nul\r\nexit /b 1\r\n",
            error_json.display().to_string().replace('/', "\\"),
            out.join("capture-error.json")
                .display()
                .to_string()
                .replace('/', "\\")
        )
    } else {
        format!(
            "#!/bin/sh\ncp \"{}\" \"{}\"\nexit 1\n",
            error_json.display(),
            out.join("capture-error.json").display()
        )
    };
    script(app.path(), gradlew_name(), &copy, &copy);
    let (_home, env) = fake_java("17.0.9");
    let device = device();
    let fonts = vec!["Inter".to_string()];
    let error = run_compose(&run_for(app.path(), &device, &fonts, 30), &env).unwrap_err();
    assert_eq!(error.code, ErrorCode::CaptureFailed);
    assert_eq!(
        error.message,
        "font family \"Inter\" is not applied to text \"Hello\""
    );
    assert_eq!(
        error.hint.as_deref(),
        Some("build a FontFamily from res/font and use it in the theme typography")
    );
    assert_eq!(error.details.unwrap()["code"], "font_not_applied");
}

#[test]
fn package_line_stops_at_whitespace_semicolon_or_comment() {
    for (head, want) in [
        (
            "package com.acme // the app\n",
            "com.acme.LoginProtodactylTest",
        ),
        ("package com.acme;\n", "com.acme.LoginProtodactylTest"),
        (
            "package com.acme /* x */\n",
            "com.acme.LoginProtodactylTest",
        ),
        ("package com.acme\t\n", "com.acme.LoginProtodactylTest"),
        ("package `com`.acme\n", "com.acme.LoginProtodactylTest"),
    ] {
        let app = tempfile::tempdir().unwrap();
        let dir = app.path().join("app/src/test/kotlin");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(app.path().join("app/build.gradle.kts"), "").unwrap();
        std::fs::write(
            dir.join("LoginProtodactylTest.kt"),
            format!("{head}\nclass A\n"),
        )
        .unwrap();
        let found = find_test(app.path(), "LoginProtodactylTest", None).unwrap();
        assert_eq!(found.fqn, want, "{head}");
    }
}

#[test]
fn two_files_with_one_name_in_a_module_are_an_error_naming_both() {
    let app = app("src/test/kotlin/protodactyl", Some("protodactyl"));
    let other = app.path().join("app/src/test/java/other");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(
        other.join("LoginProtodactylTest.kt"),
        "class LoginProtodactylTest\n",
    )
    .unwrap();
    let error = find_test(app.path(), "LoginProtodactylTest", None).unwrap_err();
    assert_eq!(error.code, ErrorCode::Usage);
    assert!(error.message.contains("kotlin"), "{}", error.message);
    assert!(error.message.contains("java"), "{}", error.message);
    assert!(
        error.message.contains("LoginProtodactylTest.kt"),
        "{}",
        error.message
    );
}

#[test]
fn kotlin_compile_errors_get_wiring_and_staleness_hints() {
    let cases = [
        (
            "e: file:///x/LoginProtodactylTest.kt:3:17 Unresolved reference 'protodactyl'.",
            "protodactyl scaffold compose login --wire",
        ),
        (
            "e: file:///x/LoginProtodactylTest.kt:3:17 Unresolved reference 'ProtodactylCaptureRule'.",
            "protodactyl scaffold compose login --wire",
        ),
        (
            "e: file:///x/LoginProtodactylTest.kt:17:36 No parameter with name 'fonts' found.",
            "republish",
        ),
        (
            "e: file:///x/LoginProtodactylTest.kt:17:36 None of the following candidates is applicable: ProtodactylCaptureRule(String?)",
            "republish",
        ),
    ];
    for (line, want) in cases {
        let app = app("src/test/kotlin/protodactyl", Some("protodactyl"));
        let quoted = line.replace('\'', "");
        failing(
            app.path(),
            &format!("echo {quoted}\r\n"),
            &format!("echo \"{quoted}\"\n"),
        );
        let (_home, env) = fake_java("17.0.9");
        let device = device();
        let error = run_compose(&run_for(app.path(), &device, &[], 30), &env).unwrap_err();
        let hint = error.hint.unwrap();
        assert!(hint.contains(want), "{line}: {hint}");
        if want == "republish" {
            assert!(hint.contains("--adapter-path"), "{hint}");
        }
    }
}

#[test]
fn timeout_stops_the_gradle_daemon_best_effort() {
    let app = app("src/test/kotlin/protodactyl", Some("protodactyl"));
    let marker = app.path().join("stopped.txt");
    let win = marker.display().to_string().replace('/', "\\");
    script(
        app.path(),
        gradlew_name(),
        &format!(
            "@echo off\r\nif \"%1\"==\"--stop\" (\r\necho STOP>>\"{win}\"\r\nexit /b 0\r\n)\r\necho starting\r\nping -n 60 127.0.0.1 >nul\r\n"
        ),
        &format!(
            "#!/bin/sh\nif [ \"$1\" = \"--stop\" ]; then echo STOP >> \"{}\"; exit 0; fi\necho starting\nsleep 60\n",
            marker.display()
        ),
    );
    let (_home, env) = fake_java("17.0.9");
    let device = device();
    let started = Instant::now();
    let error = run_compose(&run_for(app.path(), &device, &[], 2), &env).unwrap_err();
    assert!(
        error.message.contains("did not finish"),
        "{}",
        error.message
    );
    assert!(started.elapsed() < Duration::from_secs(40));
    let text = std::fs::read_to_string(&marker).unwrap_or_default();
    assert!(text.contains("STOP"), "{text:?}");
}
