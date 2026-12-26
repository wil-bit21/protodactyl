mod common;

use std::path::{Path, PathBuf};

use common::{FakeGradle, copy_fixture, fake_java_home, fixture_path, json_out, protodactyl};
use serde_json::Value;

const HINT_WRAPPER: &str = "run gradle wrapper in the app folder, or copy gradlew, gradlew.bat and gradle/wrapper from another Gradle project";

const BUILD: &str = "plugins {\n    id(\"com.android.application\")\n}\n\nandroid {\n    namespace = \"com.acme\"\n    compileSdk = 36\n}\n\ndependencies {\n    implementation(\"androidx.core:core-ktx:1.15.0\")\n}\n";

const SETTINGS: &str = "pluginManagement {\n    repositories {\n        google()\n    }\n}\ndependencyResolutionManagement {\n    repositories {\n        google()\n        mavenCentral()\n    }\n}\nrootProject.name = \"acme\"\ninclude(\":app\")\n";

const DEP_LINE: &str = "testImplementation(\"dev.protodactyl:protodactyl-compose:0.1.0\")";
const MANIFEST_LINE: &str = "debugImplementation(\"androidx.compose.ui:ui-test-manifest\")";

fn adapter_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../adapters/compose")
}

fn app() -> tempfile::TempDir {
    let d = copy_fixture("compare");
    std::fs::write(d.path().join("settings.gradle.kts"), SETTINGS).unwrap();
    std::fs::create_dir_all(d.path().join("app")).unwrap();
    std::fs::write(d.path().join("app/build.gradle.kts"), BUILD).unwrap();
    d
}

fn add_state(root: &Path, screen: &str, state: &str) {
    let path = root.join(format!("design/screens/{screen}.json"));
    let mut value: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    value["states"] = serde_json::json!({ state: {"overrides": []} });
    std::fs::write(&path, serde_json::to_vec_pretty(&value).unwrap()).unwrap();
}

fn write_test_file(root: &Path, class: &str) {
    let dir = root.join("app/src/test/kotlin/protodactyl");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join(format!("{class}ProtodactylTest.kt")),
        format!("package protodactyl\n\nclass {class}ProtodactylTest\n"),
    )
    .unwrap();
}

fn capture_out(root: &Path, screen_state: &str) -> PathBuf {
    root.join("design/.protodactyl/captures/compose")
        .join(screen_state)
}

fn strings(value: &Value) -> Vec<&str> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect()
}

fn slashes(text: &str) -> String {
    text.replace('\\', "/")
}

fn payload_from(work: &Path, source: &Path, edit: impl Fn(&mut Value)) -> (PathBuf, PathBuf) {
    let mut value: Value =
        serde_json::from_slice(&std::fs::read(source.join("capture.json")).unwrap()).unwrap();
    value["source"] = "compose-host".into();
    value["image"] = "screen.png".into();
    value["adapter"] = serde_json::json!({"name": "protodactyl-compose", "version": "0.1.0"});
    fn none(elements: &mut Value) {
        for element in elements.as_array_mut().unwrap() {
            element["styleSource"] = "none".into();
            element["style"] = serde_json::json!({});
            none(&mut element["children"]);
        }
    }
    none(&mut value["elements"]);
    edit(&mut value);
    let json = work.join("capture.json");
    std::fs::write(&json, serde_json::to_vec_pretty(&value).unwrap()).unwrap();
    let png = work.join("screen.png");
    std::fs::copy(source.join("capture.png"), &png).unwrap();
    (json, png)
}

fn payload(work: &Path) -> (PathBuf, PathBuf) {
    payload_from(work, &fixture_path("compare/captures/clean"), |_| {})
}

fn scaffold(dir: &Path, args: &[&str]) -> (std::process::Output, Value) {
    let mut all = vec!["scaffold", "compose"];
    all.extend_from_slice(args);
    all.push("--json");
    let output = protodactyl(dir).args(all).output().unwrap();
    let v = json_out(&output);
    (output, v)
}

fn read(path: impl AsRef<Path>) -> String {
    std::fs::read_to_string(path).unwrap()
}

fn test_path(root: &Path, class: &str) -> PathBuf {
    root.join(format!(
        "app/src/test/kotlin/protodactyl/{class}ProtodactylTest.kt"
    ))
}

#[test]
fn scaffold_writes_test_class() {
    let d = app();
    add_state(d.path(), "login", "error");
    let (output, v) = scaffold(d.path(), &["login"]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_eq!(
        strings(&v["data"]["files"]),
        vec!["app/src/test/kotlin/protodactyl/LoginProtodactylTest.kt"]
    );
    let text = read(test_path(d.path(), "Login"));
    for needle in [
        "package protodactyl\n",
        "import dev.protodactyl.compose.ProtodactylCaptureRule",
        "import androidx.test.ext.junit.runners.AndroidJUnit4",
        "import org.junit.Rule",
        "import org.junit.Test",
        "import org.junit.runner.RunWith",
        "import org.robolectric.annotation.Config",
        "import org.robolectric.annotation.GraphicsMode",
        "@RunWith(AndroidJUnit4::class)",
        "@GraphicsMode(GraphicsMode.Mode.NATIVE)",
        "@Config(sdk = [34])",
        "class LoginProtodactylTest {",
        "@get:Rule",
        "val protodactyl = ProtodactylCaptureRule(fonts = listOf(\"Inter\"))",
        "@Test",
        "fun capture() {",
        "protodactyl.capture(",
        "\"default\" to { },",
        "\"error\" to { },",
    ] {
        assert!(text.contains(needle), "{needle}\n{text}");
    }
    assert!(text.find("\"default\"").unwrap() < text.find("\"error\"").unwrap());
    assert!(!text.contains("//"), "{text}");
    assert_eq!(read(d.path().join("app/build.gradle.kts")), BUILD);
    assert_eq!(read(d.path().join("settings.gradle.kts")), SETTINGS);
    assert_eq!(v["data"]["wired"], false, "{v}");
    assert_eq!(v["data"]["tagging"], "Modifier.testTag(\"<id>\")", "{v}");
    let next = strings(&v["data"]["next"]);
    assert!(next.contains(&DEP_LINE), "{next:?}");
    assert!(next.contains(&MANIFEST_LINE), "{next:?}");
    assert!(
        next.iter()
            .any(|n| n.contains("isIncludeAndroidResources = true")),
        "{next:?}"
    );
    assert!(next.iter().any(|n| n.contains("includeBuild(")), "{next:?}");
    assert!(next.iter().any(|n| n.contains("mavenLocal()")), "{next:?}");
    assert!(
        next.contains(&"protodactyl capture compose login"),
        "{next:?}"
    );
    let human = protodactyl(d.path())
        .args(["scaffold", "compose", "login", "--force"])
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&human.stdout);
    assert!(stdout.contains("does not compile until"), "{stdout}");
}

#[test]
fn scaffold_lists_each_project_font_once() {
    let d = app();
    let path = d.path().join("design/tokens.json");
    let mut tokens: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let mut display = tokens["type"]["headline"].clone();
    display["$value"]["fontFamily"] = "Fraunces".into();
    tokens["type"]["display"] = display;
    std::fs::write(&path, serde_json::to_vec_pretty(&tokens).unwrap()).unwrap();
    let (output, v) = scaffold(d.path(), &["login"]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    let text = read(test_path(d.path(), "Login"));
    assert_eq!(text.matches("\"Inter\"").count(), 1, "{text}");
    assert_eq!(text.matches("\"Fraunces\"").count(), 1, "{text}");
    assert!(
        text.contains("ProtodactylCaptureRule(fonts = listOf("),
        "{text}"
    );
}

#[test]
fn scaffold_without_typography_uses_the_plain_rule() {
    let d = app();
    let path = d.path().join("design/tokens.json");
    let mut tokens: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    tokens.as_object_mut().unwrap().remove("type");
    std::fs::write(&path, serde_json::to_vec_pretty(&tokens).unwrap()).unwrap();
    let (output, v) = scaffold(d.path(), &["login"]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    let text = read(test_path(d.path(), "Login"));
    assert!(
        text.contains("val protodactyl = ProtodactylCaptureRule()"),
        "{text}"
    );
}

#[test]
fn scaffold_module_and_package_choose_the_location() {
    let d = app();
    std::fs::create_dir_all(d.path().join("feature/login")).unwrap();
    std::fs::write(d.path().join("feature/login/build.gradle.kts"), BUILD).unwrap();
    let (output, v) = scaffold(
        d.path(),
        &[
            "login",
            "--module",
            ":feature:login",
            "--package",
            "com.acme.shots",
        ],
    );
    assert_eq!(output.status.code(), Some(0), "{v}");
    let file = "feature/login/src/test/kotlin/com/acme/shots/LoginProtodactylTest.kt";
    assert_eq!(strings(&v["data"]["files"]), vec![file]);
    let text = read(d.path().join(file));
    assert!(text.starts_with("package com.acme.shots\n"), "{text}");
}

#[test]
fn scaffold_bad_package_is_usage() {
    let d = app();
    let (output, v) = scaffold(d.path(), &["login", "--package", "com..acme"]);
    assert_eq!(output.status.code(), Some(1), "{v}");
    assert_eq!(v["error"]["code"], "USAGE");
    assert!(!d.path().join("app/src").exists());
}

#[test]
fn scaffold_without_a_gradle_module_is_usage() {
    let d = copy_fixture("compare");
    let (output, v) = scaffold(d.path(), &["login"]);
    assert_eq!(output.status.code(), Some(1), "{v}");
    assert_eq!(v["error"]["code"], "USAGE");
    assert!(
        v["error"]["hint"].as_str().unwrap().contains("--module"),
        "{v}"
    );
}

#[test]
fn scaffold_refuses_overwrite_without_force() {
    let d = app();
    let (output, _) = scaffold(d.path(), &["login"]);
    assert_eq!(output.status.code(), Some(0));
    let path = test_path(d.path(), "Login");
    std::fs::write(&path, "edited").unwrap();
    let (output, v) = scaffold(d.path(), &["login"]);
    assert_eq!(output.status.code(), Some(1), "{v}");
    assert_eq!(v["error"]["code"], "USAGE");
    assert_eq!(read(&path), "edited");
    let (output, v) = scaffold(d.path(), &["login", "--force"]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert!(read(&path).contains("class LoginProtodactylTest"));
}

#[test]
fn scaffold_rejects_a_state_ref() {
    let d = app();
    let (output, v) = scaffold(d.path(), &["login@error"]);
    assert_eq!(output.status.code(), Some(1), "{v}");
    assert_eq!(v["error"]["code"], "USAGE");
}

#[test]
fn scaffold_unknown_screen_gets_default_state_and_a_note() {
    let d = app();
    let (output, v) = scaffold(d.path(), &["nowhere"]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    let text = read(test_path(d.path(), "Nowhere"));
    assert!(text.contains("\"default\" to { },"), "{text}");
    assert_eq!(text.matches(" to { }").count(), 1);
    assert!(
        strings(&v["data"]["notes"])[0].contains("not in design/"),
        "{v}"
    );
}

#[test]
fn hyphenated_and_numeric_ids_get_valid_class_names() {
    let d = app();
    let (output, v) = scaffold(d.path(), &["login-form"]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert!(test_path(d.path(), "LoginForm").is_file());
    let (output, v) = scaffold(d.path(), &["2fa"]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert!(test_path(d.path(), "Screen2fa").is_file());
    assert!(read(test_path(d.path(), "Screen2fa")).contains("class Screen2faProtodactylTest {"));
}

#[test]
fn two_ids_with_one_class_name_fail_the_scaffold() {
    let d = app();
    let source = d.path().join("design/screens/login.json");
    let mut value: Value = serde_json::from_slice(&std::fs::read(&source).unwrap()).unwrap();
    value["id"] = "login-2".into();
    std::fs::write(
        d.path().join("design/screens/login-2.json"),
        serde_json::to_vec_pretty(&value).unwrap(),
    )
    .unwrap();
    value["id"] = "login2".into();
    std::fs::write(
        d.path().join("design/screens/login2.json"),
        serde_json::to_vec_pretty(&value).unwrap(),
    )
    .unwrap();
    let (output, v) = scaffold(d.path(), &["login-2"]);
    assert_eq!(output.status.code(), Some(1), "{v}");
    assert_eq!(v["error"]["code"], "USAGE");
    assert!(
        v["error"]["message"].as_str().unwrap().contains("login2"),
        "{v}"
    );
    assert!(!d.path().join("app/src").exists());
}

fn scaffold_wire(dir: &Path, extra: &[&str]) -> (std::process::Output, Value) {
    let mut args = vec!["login", "--wire"];
    args.extend_from_slice(extra);
    scaffold(dir, &args)
}

#[test]
fn wire_adds_the_dependency_manifest_and_test_options() {
    let d = app();
    let adapter = adapter_dir();
    let (output, v) = scaffold_wire(d.path(), &["--adapter-path", adapter.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_eq!(v["data"]["wired"], true, "{v}");
    let files = strings(&v["data"]["files"]);
    assert!(files.contains(&"app/build.gradle.kts"), "{files:?}");
    assert!(files.contains(&"settings.gradle.kts"), "{files:?}");
    assert_eq!(
        read(d.path().join("app/build.gradle.kts")),
        "plugins {\n    id(\"com.android.application\")\n}\n\nandroid {\n    namespace = \"com.acme\"\n    compileSdk = 36\n    testOptions {\n        unitTests {\n            isIncludeAndroidResources = true\n        }\n    }\n}\n\ndependencies {\n    implementation(\"androidx.core:core-ktx:1.15.0\")\n    testImplementation(\"dev.protodactyl:protodactyl-compose:0.1.0\")\n    debugImplementation(\"androidx.compose.ui:ui-test-manifest\")\n}\n"
    );
    let settings = read(d.path().join("settings.gradle.kts"));
    assert!(settings.starts_with(SETTINGS), "{settings}");
    let added = &settings[SETTINGS.len()..];
    assert!(
        added.starts_with("includeBuild(\"") && added.trim_end().ends_with("adapters/compose\")"),
        "{added}"
    );
    assert!(!added.contains('\\'));
    let next = strings(&v["data"]["next"]);
    assert!(!next.iter().any(|n| n.contains(DEP_LINE)), "{next:?}");
    assert!(
        next.contains(&"protodactyl capture compose login"),
        "{next:?}"
    );
}

#[test]
fn wire_with_maven_local_edits_the_repositories() {
    let d = app();
    let (output, v) = scaffold_wire(d.path(), &["--maven-local"]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    let settings = read(d.path().join("settings.gradle.kts"));
    assert_eq!(
        settings,
        SETTINGS.replace(
            "        mavenCentral()\n    }\n}\nrootProject",
            "        mavenCentral()\n        mavenLocal()\n    }\n}\nrootProject"
        )
    );
    assert!(
        strings(&v["data"]["next"])
            .iter()
            .any(|n| n.contains("publishToMavenLocal")),
        "{v}"
    );
}

#[test]
fn wire_without_a_repository_choice_leaves_settings_alone_and_says_so() {
    let d = app();
    let (output, v) = scaffold_wire(d.path(), &[]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_eq!(read(d.path().join("settings.gradle.kts")), SETTINGS);
    assert!(read(d.path().join("app/build.gradle.kts")).contains(DEP_LINE));
    let next = strings(&v["data"]["next"]);
    assert!(next.iter().any(|n| n.contains("includeBuild(")), "{next:?}");
    assert!(next.iter().any(|n| n.contains("mavenLocal()")), "{next:?}");
}

#[test]
fn scaffold_wire_is_idempotent() {
    let d = app();
    let adapter = adapter_dir();
    let flags = ["--adapter-path", adapter.to_str().unwrap()];
    let (output, v) = scaffold_wire(d.path(), &flags);
    assert_eq!(output.status.code(), Some(0), "{v}");
    let build = read(d.path().join("app/build.gradle.kts"));
    let settings = read(d.path().join("settings.gradle.kts"));
    let (output, v) = scaffold_wire(
        d.path(),
        &["--adapter-path", adapter.to_str().unwrap(), "--force"],
    );
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_eq!(read(d.path().join("app/build.gradle.kts")), build);
    assert_eq!(read(d.path().join("settings.gradle.kts")), settings);
    assert_eq!(
        build.matches("dev.protodactyl:protodactyl-compose").count(),
        1
    );
    assert_eq!(build.matches("ui-test-manifest").count(), 1);
    assert_eq!(build.matches("testOptions").count(), 1);
    assert_eq!(settings.matches("includeBuild(").count(), 1);
    let files = strings(&v["data"]["files"]);
    assert_eq!(
        files,
        vec!["app/src/test/kotlin/protodactyl/LoginProtodactylTest.kt"]
    );
}

#[test]
fn wire_keeps_existing_testoptions() {
    let d = app();
    let build = BUILD.replace(
        "    compileSdk = 36\n",
        "    compileSdk = 36\n    testOptions {\n        unitTests.isIncludeAndroidResources = true\n        animationsDisabled = true\n    }\n",
    );
    std::fs::write(d.path().join("app/build.gradle.kts"), &build).unwrap();
    let (output, v) = scaffold_wire(d.path(), &["--maven-local"]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    let after = read(d.path().join("app/build.gradle.kts"));
    assert_eq!(after.matches("testOptions").count(), 1);
    assert!(after.contains("animationsDisabled = true"));
    assert!(after.contains(DEP_LINE));
}

#[test]
fn wire_refuses_testoptions_that_lack_android_resources() {
    let d = app();
    let build = BUILD.replace(
        "    compileSdk = 36\n",
        "    compileSdk = 36\n    testOptions {\n        animationsDisabled = true\n    }\n",
    );
    std::fs::write(d.path().join("app/build.gradle.kts"), &build).unwrap();
    let (output, v) = scaffold_wire(d.path(), &["--maven-local"]);
    assert_eq!(output.status.code(), Some(1), "{v}");
    assert_eq!(v["error"]["code"], "USAGE");
    assert!(
        v["error"]["hint"]
            .as_str()
            .unwrap()
            .contains("isIncludeAndroidResources = true"),
        "{v}"
    );
    assert_eq!(read(d.path().join("app/build.gradle.kts")), build);
    assert!(!d.path().join("app/src").exists());
}

#[test]
fn wire_refuses_groovy_with_exact_lines() {
    let d = app();
    std::fs::remove_file(d.path().join("app/build.gradle.kts")).unwrap();
    std::fs::write(d.path().join("app/build.gradle"), "dependencies {\n}\n").unwrap();
    let (output, v) = scaffold_wire(d.path(), &["--maven-local"]);
    assert_eq!(output.status.code(), Some(1), "{v}");
    assert_eq!(v["error"]["code"], "USAGE");
    let hint = v["error"]["hint"].as_str().unwrap();
    for line in [
        "testImplementation 'dev.protodactyl:protodactyl-compose:0.1.0'",
        "debugImplementation 'androidx.compose.ui:ui-test-manifest'",
        "unitTests.includeAndroidResources = true",
    ] {
        assert!(hint.contains(line), "{line}\n{hint}");
    }
    assert_eq!(
        read(d.path().join("app/build.gradle")),
        "dependencies {\n}\n"
    );
    assert!(!d.path().join("app/src").exists());
    let (output, v) = scaffold(d.path(), &["login"]);
    assert_eq!(output.status.code(), Some(0), "{v}");
}

#[test]
fn wire_refuses_a_build_file_it_cannot_parse_and_writes_nothing() {
    for (name, build) in [
        (
            "no dependencies block",
            "android {\n    compileSdk = 36\n}\n".to_string(),
        ),
        (
            "one-line block",
            "android {\n    compileSdk = 36\n}\ndependencies { }\n".to_string(),
        ),
        (
            "two dependencies blocks",
            format!("{BUILD}dependencies {{\n}}\n"),
        ),
        ("no android block", "dependencies {\n}\n".to_string()),
    ] {
        let d = app();
        std::fs::write(d.path().join("app/build.gradle.kts"), &build).unwrap();
        let (output, v) = scaffold_wire(d.path(), &["--maven-local"]);
        assert_eq!(output.status.code(), Some(1), "{name}: {v}");
        assert_eq!(v["error"]["code"], "USAGE", "{name}");
        assert!(
            v["error"]["hint"].as_str().unwrap().contains(DEP_LINE),
            "{name}: {v}"
        );
        assert_eq!(read(d.path().join("app/build.gradle.kts")), build, "{name}");
        assert_eq!(
            read(d.path().join("settings.gradle.kts")),
            SETTINGS,
            "{name}"
        );
        assert!(!d.path().join("app/src").exists(), "{name}");
    }
}

#[test]
fn wire_refuses_settings_without_a_repositories_block() {
    let d = app();
    std::fs::write(
        d.path().join("settings.gradle.kts"),
        "rootProject.name = \"acme\"\ninclude(\":app\")\n",
    )
    .unwrap();
    let (output, v) = scaffold_wire(d.path(), &["--maven-local"]);
    assert_eq!(output.status.code(), Some(1), "{v}");
    assert!(
        v["error"]["hint"]
            .as_str()
            .unwrap()
            .contains("mavenLocal()"),
        "{v}"
    );
    assert_eq!(read(d.path().join("app/build.gradle.kts")), BUILD);
    assert!(!d.path().join("app/src").exists());
}

#[test]
fn wire_writes_atomically_and_keeps_crlf() {
    let d = app();
    let crlf = |text: &str| text.replace('\n', "\r\n");
    std::fs::write(d.path().join("app/build.gradle.kts"), crlf(BUILD)).unwrap();
    std::fs::write(d.path().join("settings.gradle.kts"), crlf(SETTINGS)).unwrap();
    let (output, v) = scaffold_wire(d.path(), &["--maven-local"]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    for file in ["app/build.gradle.kts", "settings.gradle.kts"] {
        let text = read(d.path().join(file));
        assert!(!text.replace("\r\n", "").contains('\n'), "{file}: {text:?}");
        assert!(text.contains("\r\n"));
    }
    assert!(read(d.path().join("app/build.gradle.kts")).contains(&format!("    {DEP_LINE}\r\n")));
    let leftovers: Vec<String> = common::read_tree(d.path())
        .into_iter()
        .map(|(name, _)| name)
        .filter(|name| name.ends_with(".tmp"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[test]
fn adapter_path_and_maven_local_exclude_each_other_and_need_wire() {
    let d = app();
    let adapter = adapter_dir();
    let (output, v) = scaffold(
        d.path(),
        &[
            "login",
            "--wire",
            "--maven-local",
            "--adapter-path",
            adapter.to_str().unwrap(),
        ],
    );
    assert_ne!(output.status.code(), Some(0), "{v}");
    let (output, v) = scaffold(d.path(), &["login", "--maven-local"]);
    assert_eq!(output.status.code(), Some(1), "{v}");
    assert_eq!(v["error"]["code"], "USAGE");
    assert!(
        v["error"]["hint"].as_str().unwrap().contains("--wire"),
        "{v}"
    );
    let bad = d.path().join("nothing");
    let (output, v) = scaffold(
        d.path(),
        &["login", "--wire", "--adapter-path", bad.to_str().unwrap()],
    );
    assert_eq!(output.status.code(), Some(1), "{v}");
    assert!(!d.path().join("app/src").exists());
}

fn capture(dir: &Path, java: &Path, args: &[&str]) -> (std::process::Output, Value) {
    let mut all = vec!["capture", "compose"];
    all.extend_from_slice(args);
    all.push("--json");
    let output = protodactyl(dir)
        .env("JAVA_HOME", java)
        .args(all)
        .output()
        .unwrap();
    let v = json_out(&output);
    (output, v)
}

#[test]
fn no_gradlew_is_capture_failed() {
    let d = app();
    write_test_file(d.path(), "Login");
    let java = fake_java_home("17.0.9");
    let (output, v) = capture(d.path(), java.path(), &["login"]);
    assert_eq!(output.status.code(), Some(4), "{v}");
    assert_eq!(v["error"]["code"], "CAPTURE_FAILED");
    assert_eq!(v["error"]["hint"], HINT_WRAPPER, "{v}");
}

#[test]
fn old_jdk_is_capture_failed() {
    let d = app();
    write_test_file(d.path(), "Login");
    FakeGradle::new().install(d.path());
    let java = fake_java_home("11.0.2");
    let (output, v) = capture(d.path(), java.path(), &["login"]);
    assert_eq!(output.status.code(), Some(4), "{v}");
    assert_eq!(v["error"]["code"], "CAPTURE_FAILED");
    assert_eq!(
        v["error"]["message"],
        "JDK 17 or newer is required (found 11.0.2)"
    );
    assert_eq!(v["error"]["hint"], "set JAVA_HOME to a JDK 17");
}

#[test]
fn missing_test_file_is_usage_naming_scaffold() {
    let d = app();
    FakeGradle::new().install(d.path());
    let java = fake_java_home("17.0.9");
    let (output, v) = capture(d.path(), java.path(), &["login"]);
    assert_eq!(output.status.code(), Some(1), "{v}");
    assert_eq!(v["error"]["code"], "USAGE");
    assert!(
        v["error"]["hint"]
            .as_str()
            .unwrap()
            .contains("protodactyl scaffold compose login"),
        "{v}"
    );
}

#[test]
fn capture_passes_system_properties() {
    let d = app();
    write_test_file(d.path(), "Login");
    let java = fake_java_home("17.0.9");
    let work = tempfile::tempdir().unwrap();
    let record = work.path().join("record.txt");
    let (json, png) = payload(work.path());
    let out = capture_out(d.path(), "login@default");
    std::fs::create_dir_all(&out).unwrap();
    for stale in ["screen.png", "capture.json", "capture-error.json"] {
        std::fs::write(out.join(stale), "stale").unwrap();
    }
    FakeGradle::new()
        .record(&record)
        .out(&out)
        .copy(&json, "capture.json")
        .copy(&png, "screen.png")
        .install(d.path());
    let (output, v) = capture(d.path(), java.path(), &["login"]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_eq!(
        v["data"]["dir"],
        "design/.protodactyl/captures/compose/login@default"
    );
    assert_eq!(v["data"]["source"], "compose-host");
    let recorded = read(&record);
    let args = slashes(
        &recorded
            .lines()
            .find(|l| l.starts_with("ARGS="))
            .unwrap()
            .trim()
            .replace('"', ""),
    );
    assert!(
        args.starts_with("ARGS=:app:testDebugUnitTest --tests protodactyl.LoginProtodactylTest"),
        "{args}"
    );
    assert!(
        args.ends_with("--rerun --console=plain --no-configuration-cache"),
        "{args}"
    );
    assert!(!args.contains("--no-daemon"), "{args}");
    assert!(!args.contains("-Dprotodactyl"), "{args}");
    let env_path = slashes(
        recorded
            .lines()
            .find(|l| l.starts_with("ENV="))
            .unwrap()
            .trim()
            .trim_start_matches("ENV="),
    );
    assert!(
        env_path.ends_with("login@default/defines.json"),
        "{env_path}"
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
    assert_eq!(keys, vec!["device", "fonts", "out", "screen", "state"]);
    assert_eq!(defines["screen"], "login");
    assert_eq!(defines["state"], "default");
    assert_eq!(defines["fonts"], serde_json::json!(["Inter"]));
    let out_define = defines["out"].as_str().unwrap();
    assert!(!out_define.contains('\\'), "{out_define}");
    assert!(
        out_define.ends_with("design/.protodactyl/captures/compose/login@default"),
        "{out_define}"
    );
    let device = &defines["device"];
    assert_eq!(device["id"], "pixel-8");
    assert_eq!(device["width"], 412);
    assert_eq!(device["height"], 915);
    assert_eq!(device["density"], 2.625);
    assert_eq!(device["platform"], "android");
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
    assert!(!out.join("defines.json").exists());
    assert_ne!(std::fs::read(out.join("screen.png")).unwrap(), b"stale");
}

#[test]
fn capture_state_goes_into_the_defines_and_module_is_honoured() {
    let d = app();
    add_state(d.path(), "login", "error");
    std::fs::create_dir_all(d.path().join("feature/login")).unwrap();
    std::fs::write(d.path().join("feature/login/build.gradle.kts"), BUILD).unwrap();
    let (output, v) = scaffold(
        d.path(),
        &["login", "--module", "feature:login", "--package", "p"],
    );
    assert_eq!(output.status.code(), Some(0), "{v}");
    let java = fake_java_home("17.0.9");
    let work = tempfile::tempdir().unwrap();
    let record = work.path().join("record.txt");
    let (json, png) = payload_from(work.path(), &fixture_path("compare/captures/clean"), |v| {
        v["state"] = "error".into();
    });
    let out = capture_out(d.path(), "login@error");
    FakeGradle::new()
        .record(&record)
        .out(&out)
        .copy(&json, "capture.json")
        .copy(&png, "screen.png")
        .install(d.path());
    let (output, v) = capture(d.path(), java.path(), &["login@error"]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    let recorded = read(&record);
    assert!(
        recorded.contains("ARGS=:feature:login:testDebugUnitTest --tests p.LoginProtodactylTest"),
        "{recorded}"
    );
    assert!(recorded.contains("\"state\":\"error\""), "{recorded}");
}

#[test]
fn capture_works_from_a_path_with_a_space() {
    let outer = tempfile::tempdir().unwrap();
    let root = outer.path().join("my app");
    common::copy_dir(&fixture_path("compare"), &root);
    std::fs::write(root.join("settings.gradle.kts"), SETTINGS).unwrap();
    std::fs::create_dir_all(root.join("app")).unwrap();
    std::fs::write(root.join("app/build.gradle.kts"), BUILD).unwrap();
    write_test_file(&root, "Login");
    let java = fake_java_home("17.0.9");
    let work = tempfile::tempdir().unwrap();
    let (json, png) = payload(work.path());
    let out = capture_out(&root, "login@default");
    FakeGradle::new()
        .out(&out)
        .copy(&json, "capture.json")
        .copy(&png, "screen.png")
        .install(&root);
    let (output, v) = capture(&root, java.path(), &["login"]);
    assert_eq!(output.status.code(), Some(0), "{v}");
}

#[test]
fn a_run_that_writes_nothing_after_stale_output_is_capture_failed() {
    let d = app();
    write_test_file(d.path(), "Login");
    let java = fake_java_home("17.0.9");
    let out = capture_out(d.path(), "login@default");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("capture.json"), "{}").unwrap();
    std::fs::write(out.join("screen.png"), "stale").unwrap();
    FakeGradle::new().install(d.path());
    let (output, v) = capture(d.path(), java.path(), &["login"]);
    assert_eq!(output.status.code(), Some(4), "{v}");
    assert!(
        v["error"]["message"]
            .as_str()
            .unwrap()
            .contains("wrote no capture"),
        "{v}"
    );
    assert!(!out.join("capture.json").exists());
    assert!(!out.join("screen.png").exists());
}

#[test]
fn failed_test_is_capture_failed_with_head_and_tail() {
    let d = app();
    write_test_file(d.path(), "Login");
    let java = fake_java_home("17.0.9");
    FakeGradle::new().lines(200).exit(1).install(d.path());
    let (output, v) = capture(d.path(), java.path(), &["login"]);
    assert_eq!(output.status.code(), Some(4), "{v}");
    assert_eq!(v["error"]["code"], "CAPTURE_FAILED");
    let log = v["error"]["details"]["log"].as_str().unwrap();
    assert!(log.contains("log line 30"), "{log}");
    assert!(log.contains("log line 200"), "{log}");
    assert!(!log.contains("log line 100\n"), "{log}");
}

#[test]
fn capture_error_file_wins_over_the_log() {
    let d = app();
    write_test_file(d.path(), "Login");
    let java = fake_java_home("17.0.9");
    let work = tempfile::tempdir().unwrap();
    let error = work.path().join("capture-error.json");
    std::fs::write(
        &error,
        r#"{"code":"font_not_applied","message":"font family \"Inter\" is not applied to text \"Hi\"","hint":"build a FontFamily from res/font and use it in the theme typography","summary":"\"Hi\" uses Default"}"#,
    )
    .unwrap();
    let out = capture_out(d.path(), "login@default");
    FakeGradle::new()
        .out(&out)
        .copy(&error, "capture-error.json")
        .lines(5)
        .exit(1)
        .install(d.path());
    let (output, v) = capture(d.path(), java.path(), &["login"]);
    assert_eq!(output.status.code(), Some(4), "{v}");
    assert_eq!(
        v["error"]["message"],
        "font family \"Inter\" is not applied to text \"Hi\""
    );
    assert_eq!(
        v["error"]["hint"],
        "build a FontFamily from res/font and use it in the theme typography"
    );
    assert_eq!(v["error"]["details"]["code"], "font_not_applied");
}

#[test]
fn human_mode_announces_the_run_on_stderr() {
    let d = app();
    write_test_file(d.path(), "Login");
    let java = fake_java_home("17.0.9");
    let work = tempfile::tempdir().unwrap();
    let (json, png) = payload(work.path());
    let out = capture_out(d.path(), "login@default");
    FakeGradle::new()
        .out(&out)
        .copy(&json, "capture.json")
        .copy(&png, "screen.png")
        .install(d.path());
    let output = protodactyl(d.path())
        .env("JAVA_HOME", java.path())
        .args(["capture", "compose", "login"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains(
            "running gradle (first run downloads dependencies and can take several minutes)"
        ),
        "{stderr}"
    );
    let output = protodactyl(d.path())
        .env("JAVA_HOME", java.path())
        .args(["capture", "compose", "login", "--json"])
        .output()
        .unwrap();
    assert!(!String::from_utf8_lossy(&output.stderr).contains("running gradle"));
}

fn compare_with(d: &Path, java: &Path, args: &[&str]) -> (std::process::Output, Value) {
    let mut all = vec!["compare"];
    all.extend_from_slice(args);
    all.push("--json");
    let output = protodactyl(d)
        .env("JAVA_HOME", java)
        .env("PROTODACTYL_NOW", "2026-12-11T10:20:30Z")
        .args(all)
        .output()
        .unwrap();
    let v = json_out(&output);
    (output, v)
}

fn notes(v: &Value) -> Vec<String> {
    v["data"]["notes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n.as_str().unwrap().to_string())
        .collect()
}

#[test]
fn compose_compare_adds_sampling_note() {
    let d = app();
    write_test_file(d.path(), "Login");
    let java = fake_java_home("17.0.9");
    let work = tempfile::tempdir().unwrap();
    let record = work.path().join("record.txt");
    let (json, png) = payload(work.path());
    let out = capture_out(d.path(), "login@default");
    FakeGradle::new()
        .record(&record)
        .out(&out)
        .copy(&json, "capture.json")
        .copy(&png, "screen.png")
        .install(d.path());
    let (output, v) = compare_with(d.path(), java.path(), &["login", "--target", "compose"]);
    assert!(matches!(output.status.code(), Some(0) | Some(3)), "{v}");
    assert_eq!(v["ok"], true, "{v}");
    let notes = notes(&v);
    let note = notes
        .iter()
        .find(|n| n.contains("sampled from pixels"))
        .unwrap_or_else(|| panic!("{notes:?}"));
    assert!(note.contains("fill"), "{note}");
    let report = d.path().join(v["data"]["report"].as_str().unwrap());
    let md = read(report.join("report.md"));
    assert!(md.contains("sampled from pixels"), "{md}");
    let capture = protodactyl_model::Capture::load(&out.join("capture.json")).unwrap();
    assert_eq!(
        capture.source,
        protodactyl_model::CaptureSource::ComposeHost
    );
    let findings = v["data"]["findings"].as_array().unwrap();
    assert!(
        findings
            .iter()
            .all(|f| !(f["kind"] == "color" && f["severity"] == "error")),
        "{findings:?}"
    );
}

#[test]
fn compare_twice_in_a_row_captures_both_times() {
    let d = app();
    write_test_file(d.path(), "Login");
    let java = fake_java_home("17.0.9");
    let work = tempfile::tempdir().unwrap();
    let record = work.path().join("record.txt");
    let (json, png) = payload(work.path());
    let out = capture_out(d.path(), "login@default");
    FakeGradle::new()
        .record(&record)
        .out(&out)
        .copy(&json, "capture.json")
        .copy(&png, "screen.png")
        .install(d.path());
    for _ in 0..2 {
        let (output, v) = compare_with(d.path(), java.path(), &["login", "--target", "compose"]);
        assert!(matches!(output.status.code(), Some(0) | Some(3)), "{v}");
    }
    let recorded = read(&record);
    assert_eq!(recorded.matches("ARGS=").count(), 2, "{recorded}");
    assert_eq!(recorded.matches("--rerun").count(), 2, "{recorded}");
}

fn lazy_compare(remove_dot: bool) -> Vec<String> {
    let d = app();
    write_test_file(d.path(), "Login");
    let java = fake_java_home("17.0.9");
    let work = tempfile::tempdir().unwrap();
    let (json, png) = payload_from(work.path(), &fixture_path("compare/captures/clean"), |v| {
        let root = &mut v["elements"];
        for element in root.as_array_mut().unwrap() {
            if element["id"] == "card" {
                element["nativeType"] = "LazyList".into();
            }
        }
        if remove_dot {
            root.as_array_mut()
                .unwrap()
                .retain(|element| element["id"] != "dot");
        }
    });
    let out = capture_out(d.path(), "login@default");
    FakeGradle::new()
        .out(&out)
        .copy(&json, "capture.json")
        .copy(&png, "screen.png")
        .install(d.path());
    let (output, v) = compare_with(d.path(), java.path(), &["login", "--target", "compose"]);
    assert!(matches!(output.status.code(), Some(0) | Some(3)), "{v}");
    if remove_dot {
        let findings = v["data"]["findings"].as_array().unwrap();
        assert!(
            findings
                .iter()
                .any(|f| f["kind"] == "missing" && f["severity"] != "info"),
            "{findings:?}"
        );
    }
    notes(&v)
}

#[test]
fn compose_compare_lazy_note_appears_with_missing() {
    let notes = lazy_compare(true);
    let count = notes.iter().filter(|n| n.contains("lazy")).count();
    assert_eq!(count, 1, "{notes:?}");
}

#[test]
fn compose_compare_lazy_note_absent_without_missing() {
    let notes = lazy_compare(false);
    assert!(notes.iter().all(|n| !n.contains("lazy")), "{notes:?}");
}

#[test]
fn compare_compose_is_accepted() {
    let d = app();
    let work = tempfile::tempdir().unwrap();
    let (json, png) = payload(work.path());
    let dir = d.path().join("given");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(&json, dir.join("capture.json")).unwrap();
    std::fs::copy(&png, dir.join("screen.png")).unwrap();
    let missing = d.path().join("nowhere");
    let output = protodactyl(d.path())
        .env("JAVA_HOME", &missing)
        .args(["compare", "login", "--target", "compose", "--capture"])
        .arg(&dir)
        .arg("--json")
        .output()
        .unwrap();
    let v = json_out(&output);
    assert!(matches!(output.status.code(), Some(0) | Some(3)), "{v}");
    assert_eq!(v["ok"], true, "{v}");
}

#[test]
fn compare_compose_rejects_web_and_rn_flags() {
    let d = app();
    for flag in [
        vec!["--url", "http://x/"],
        vec!["--route", "/x"],
        vec!["--harness"],
        vec!["--structural"],
    ] {
        let mut args = vec!["compare", "login", "--target", "compose", "--json"];
        args.extend_from_slice(&flag);
        let output = protodactyl(d.path()).args(args).output().unwrap();
        let v = json_out(&output);
        assert_eq!(output.status.code(), Some(1), "{flag:?}: {v}");
        assert_eq!(v["error"]["code"], "USAGE", "{flag:?}");
        assert!(
            v["error"]["message"].as_str().unwrap().contains("compose"),
            "{flag:?}: {v}"
        );
    }
}

#[test]
fn compare_all_compose_runs_once_per_screen_and_state() {
    let d = app();
    add_state(d.path(), "login", "error");
    for name in ["Login", "Page", "Solid"] {
        write_test_file(d.path(), name);
    }
    let java = fake_java_home("17.0.9");
    let work = tempfile::tempdir().unwrap();
    let record = work.path().join("record.txt");
    FakeGradle::new().record(&record).install(d.path());
    let (output, v) = compare_with(d.path(), java.path(), &["--all", "--target", "compose"]);
    assert_eq!(output.status.code(), Some(4), "{v}");
    let recorded = read(&record);
    let runs: Vec<&str> = recorded
        .lines()
        .filter(|l| l.starts_with("ARGS="))
        .collect();
    assert_eq!(runs.len(), 4, "{recorded}");
    for name in ["Login", "Page", "Solid"] {
        assert!(
            runs.iter()
                .any(|r| r.contains(&format!("protodactyl.{name}ProtodactylTest"))),
            "{name}: {recorded}"
        );
    }
    assert_eq!(v["error"]["code"], "CAPTURE_FAILED", "{v}");
}

fn import_app() -> tempfile::TempDir {
    let d = copy_fixture("import");
    std::fs::write(d.path().join("settings.gradle.kts"), SETTINGS).unwrap();
    std::fs::create_dir_all(d.path().join("app")).unwrap();
    std::fs::write(d.path().join("app/build.gradle.kts"), BUILD).unwrap();
    d
}

fn import_payload(work: &Path) -> (PathBuf, PathBuf) {
    payload_from(work, &fixture_path("import/captures/welcome"), |_| {})
}

fn import_compose(dir: &Path, java: &Path, args: &[&str]) -> (std::process::Output, Value) {
    let mut all = vec!["import", "compose"];
    all.extend_from_slice(args);
    all.push("--json");
    let output = protodactyl(dir)
        .env("JAVA_HOME", java)
        .env("PROTODACTYL_NOW", "2026-12-11T10:20:30.987+02:00")
        .args(all)
        .output()
        .unwrap();
    let v = json_out(&output);
    (output, v)
}

#[test]
fn import_compose_needs_scaffold() {
    let d = import_app();
    let java = fake_java_home("17.0.9");
    let work = tempfile::tempdir().unwrap();
    let record = work.path().join("record.txt");
    FakeGradle::new().record(&record).install(d.path());
    let before = common::read_tree(d.path());
    let (output, v) = import_compose(d.path(), java.path(), &["welcome"]);
    assert_eq!(output.status.code(), Some(1), "{v}");
    assert_eq!(v["error"]["code"], "USAGE", "{v}");
    let hint = v["error"]["hint"].as_str().unwrap();
    assert!(
        hint.contains("protodactyl scaffold compose welcome")
            && hint.contains("fill in the screen"),
        "{v}"
    );
    assert!(!record.exists());
    assert_eq!(common::read_tree(d.path()), before);
}

#[test]
fn import_compose_round_trips_fake_capture() {
    let d = import_app();
    write_test_file(d.path(), "Welcome");
    let java = fake_java_home("17.0.9");
    let work = tempfile::tempdir().unwrap();
    let record = work.path().join("record.txt");
    let (json, png) = import_payload(work.path());
    let out = capture_out(d.path(), "welcome@default");
    FakeGradle::new()
        .record(&record)
        .out(&out)
        .copy(&json, "capture.json")
        .copy(&png, "screen.png")
        .install(d.path());
    let manifest = std::fs::read(d.path().join("design/protodactyl.json")).unwrap();
    let (output, v) = import_compose(d.path(), java.path(), &["welcome", "--tokens", "infer"]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_eq!(v["data"]["screen"], "welcome");
    assert!(d.path().join("design/screens/welcome.json").is_file());
    let recorded = read(&record);
    assert_eq!(recorded.matches("ARGS=").count(), 1, "{recorded}");
    assert!(recorded.contains("\"state\":\"default\""), "{recorded}");
    assert_eq!(
        std::fs::read(d.path().join("design/protodactyl.json")).unwrap(),
        manifest
    );
    let report = d.path().join(v["data"]["report"].as_str().unwrap());
    let imported: Value =
        serde_json::from_slice(&std::fs::read(report.join("report.json")).unwrap()).unwrap();
    assert_eq!(imported["source"], "compose-host", "{imported}");
    let output = protodactyl(d.path())
        .args([
            "compare",
            "welcome",
            "--target",
            "compose",
            "--json",
            "--capture",
        ])
        .arg(&out)
        .output()
        .unwrap();
    let v = json_out(&output);
    assert!(matches!(output.status.code(), Some(0) | Some(3)), "{v}");
    let output = protodactyl(d.path())
        .args(["validate", "--json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", json_out(&output));
}

#[test]
fn import_compose_existing_screen_needs_replace_before_gradle_runs() {
    let d = import_app();
    write_test_file(d.path(), "Home");
    let java = fake_java_home("17.0.9");
    let work = tempfile::tempdir().unwrap();
    let record = work.path().join("record.txt");
    FakeGradle::new().record(&record).install(d.path());
    let (output, v) = import_compose(d.path(), java.path(), &["home"]);
    assert_eq!(output.status.code(), Some(2), "{v}");
    assert_eq!(v["error"]["code"], "DUPLICATE_ID", "{v}");
    assert!(!record.exists());
}

#[test]
fn import_compose_failures_keep_the_capture_exit_code_and_write_nothing() {
    let d = import_app();
    write_test_file(d.path(), "Welcome");
    let java = fake_java_home("11.0.2");
    FakeGradle::new().install(d.path());
    let before = common::read_tree(d.path().join("design"));
    let (output, v) = import_compose(d.path(), java.path(), &["welcome"]);
    assert_eq!(output.status.code(), Some(4), "{v}");
    assert_eq!(v["error"]["code"], "CAPTURE_FAILED");
    assert_eq!(common::read_tree(d.path().join("design")), before);
    assert!(!d.path().join("design/screens/welcome.json").exists());
}

#[test]
fn import_compose_with_a_capture_dir_needs_neither_gradle_nor_scaffold() {
    let d = import_app();
    let work = tempfile::tempdir().unwrap();
    let (json, png) = import_payload(work.path());
    let given = d.path().join("given");
    std::fs::create_dir_all(&given).unwrap();
    std::fs::copy(&json, given.join("capture.json")).unwrap();
    std::fs::copy(&png, given.join("screen.png")).unwrap();
    let missing = d.path().join("nowhere");
    let (output, v) = import_compose(
        d.path(),
        &missing,
        &["welcome", "--capture", given.to_str().unwrap()],
    );
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert!(d.path().join("design/screens/welcome.json").is_file());
}

#[test]
fn import_compose_announces_the_run_in_human_mode_only() {
    let d = import_app();
    write_test_file(d.path(), "Welcome");
    let java = fake_java_home("17.0.9");
    let work = tempfile::tempdir().unwrap();
    let (json, png) = import_payload(work.path());
    let out = capture_out(d.path(), "welcome@default");
    FakeGradle::new()
        .out(&out)
        .copy(&json, "capture.json")
        .copy(&png, "screen.png")
        .install(d.path());
    let output = protodactyl(d.path())
        .env("JAVA_HOME", java.path())
        .args(["import", "compose", "welcome"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&output.stderr).contains("running gradle"));
}

#[test]
fn maven_local_only_in_plugin_management_is_not_wired() {
    let d = app();
    let with_plugin = SETTINGS.replace(
        "        google()\n    }\n}\ndependencyResolutionManagement",
        "        google()\n        mavenLocal()\n    }\n}\ndependencyResolutionManagement",
    );
    assert_ne!(with_plugin, SETTINGS);
    std::fs::write(d.path().join("settings.gradle.kts"), &with_plugin).unwrap();
    let (output, v) = scaffold(d.path(), &["login", "--wire", "--maven-local"]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    let settings = read(d.path().join("settings.gradle.kts"));
    let resolution = &settings[settings.find("dependencyResolutionManagement").unwrap()..];
    assert!(resolution.contains("mavenLocal()"), "{settings}");
}

#[test]
fn comments_in_build_files_do_not_count_as_wiring() {
    let d = app();
    let build = "plugins {}\nandroid {\n    // isIncludeAndroidResources = true\n    /* testOptions */\n}\ndependencies {\n    // testImplementation(\"dev.protodactyl:protodactyl-compose:0.1.0\")\n    /* debugImplementation(\"androidx.compose.ui:ui-test-manifest\") */\n}\n";
    std::fs::write(d.path().join("app/build.gradle.kts"), build).unwrap();
    let (output, v) = scaffold(d.path(), &["login", "--wire"]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    let text = read(d.path().join("app/build.gradle.kts"));
    assert!(
        text.contains("    testImplementation(\"dev.protodactyl:protodactyl-compose:0.1.0\")\n"),
        "{text}"
    );
    assert!(
        text.contains("    debugImplementation(\"androidx.compose.ui:ui-test-manifest\")\n"),
        "{text}"
    );
    assert!(
        text.contains("isIncludeAndroidResources = true\n"),
        "{text}"
    );
    assert!(text.lines().any(|l| l.trim() == "unitTests {"), "{text}");
}

#[test]
fn trailing_comments_on_wired_settings_are_still_recognised() {
    let d = app();
    let build = "android {\n    testOptions {\n        unitTests {\n            isIncludeAndroidResources = true // needed\n        }\n    }\n}\ndependencies { // deps\n    testImplementation(\"dev.protodactyl:protodactyl-compose:0.1.0\")\n    debugImplementation(\"androidx.compose.ui:ui-test-manifest\")\n}\n";
    std::fs::write(d.path().join("app/build.gradle.kts"), build).unwrap();
    let (output, v) = scaffold(d.path(), &["login", "--wire"]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_eq!(read(d.path().join("app/build.gradle.kts")), build);
}

#[test]
fn wire_refusal_says_nothing_was_written_and_how_to_proceed() {
    let d = app();
    std::fs::write(d.path().join("app/build.gradle.kts"), "plugins {}\n").unwrap();
    let (output, v) = scaffold(d.path(), &["login", "--wire"]);
    assert_ne!(output.status.code(), Some(0));
    let err = v.to_string();
    assert!(err.contains("test file"), "{err}");
    assert!(err.contains("without --wire"), "{err}");
}

fn defines_of(record: &Path) -> Value {
    let recorded = read(record);
    let begin = recorded.find("DEFINES_BEGIN").unwrap() + "DEFINES_BEGIN".len();
    let end = recorded.find("DEFINES_END").unwrap();
    serde_json::from_str(recorded[begin..end].trim()).unwrap()
}

#[test]
fn import_sends_no_fonts_while_the_project_has_typography_families() {
    let d = import_app();
    let tokens_path = d.path().join("design/tokens.json");
    let mut tokens: Value = serde_json::from_slice(&std::fs::read(&tokens_path).unwrap()).unwrap();
    let source: Value =
        serde_json::from_slice(&std::fs::read(fixture_path("compare/design/tokens.json")).unwrap())
            .unwrap();
    tokens["type"] = source["type"].clone();
    std::fs::write(&tokens_path, serde_json::to_vec_pretty(&tokens).unwrap()).unwrap();
    let (output, v) = scaffold(d.path(), &["welcome"]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert!(
        read(test_path(d.path(), "Welcome")).contains("fonts = listOf(\"Inter\")"),
        "typography families are not in the project"
    );
    let java = fake_java_home("17.0.9");
    let work = tempfile::tempdir().unwrap();
    let record = work.path().join("import.txt");
    let (json, png) = import_payload(work.path());
    let out = capture_out(d.path(), "welcome@default");
    FakeGradle::new()
        .record(&record)
        .out(&out)
        .copy(&json, "capture.json")
        .copy(&png, "screen.png")
        .install(d.path());
    let (output, v) = import_compose(d.path(), java.path(), &["welcome", "--tokens", "infer"]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_eq!(defines_of(&record)["fonts"], serde_json::json!([]));
}

#[test]
fn compare_sends_the_typography_families() {
    let d = app();
    write_test_file(d.path(), "Login");
    let java = fake_java_home("17.0.9");
    let work = tempfile::tempdir().unwrap();
    let record = work.path().join("compare.txt");
    let (json, png) = payload(work.path());
    let out = capture_out(d.path(), "login@default");
    FakeGradle::new()
        .record(&record)
        .out(&out)
        .copy(&json, "capture.json")
        .copy(&png, "screen.png")
        .install(d.path());
    let (output, v) = compare_with(d.path(), java.path(), &["login", "--target", "compose"]);
    assert!(matches!(output.status.code(), Some(0) | Some(3)), "{v}");
    assert_eq!(defines_of(&record)["fonts"], serde_json::json!(["Inter"]));
}

#[test]
fn compare_module_reaches_the_gradle_task_and_other_targets_reject_it() {
    let d = app();
    std::fs::create_dir_all(d.path().join("feature/login")).unwrap();
    std::fs::write(d.path().join("feature/login/build.gradle.kts"), BUILD).unwrap();
    write_test_file(d.path(), "Login");
    let other = d.path().join("feature/login/src/test/kotlin/protodactyl");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(
        other.join("LoginProtodactylTest.kt"),
        "package protodactyl\n\nclass LoginProtodactylTest\n",
    )
    .unwrap();
    let java = fake_java_home("17.0.9");
    let work = tempfile::tempdir().unwrap();
    let record = work.path().join("record.txt");
    let (json, png) = payload(work.path());
    let out = capture_out(d.path(), "login@default");
    FakeGradle::new()
        .record(&record)
        .out(&out)
        .copy(&json, "capture.json")
        .copy(&png, "screen.png")
        .install(d.path());

    let (output, v) = compare_with(d.path(), java.path(), &["login", "--target", "compose"]);
    assert_eq!(output.status.code(), Some(1), "{v}");
    assert_eq!(v["error"]["code"], "USAGE", "{v}");
    assert!(
        v["error"]["hint"].as_str().unwrap().contains("--module"),
        "{v}"
    );
    assert!(!record.exists());

    let (output, v) = compare_with(
        d.path(),
        java.path(),
        &["login", "--target", "compose", "--module", "feature:login"],
    );
    assert!(matches!(output.status.code(), Some(0) | Some(3)), "{v}");
    let recorded = read(&record);
    assert!(
        recorded.contains(":feature:login:testDebugUnitTest"),
        "{recorded}"
    );

    let (output, v) = compare_with(
        d.path(),
        java.path(),
        &["login", "--target", "flutter", "--module", "app"],
    );
    assert_eq!(output.status.code(), Some(1), "{v}");
    assert_eq!(v["error"]["code"], "USAGE", "{v}");
    assert!(
        v["error"]["message"].as_str().unwrap().contains("--module"),
        "{v}"
    );
}

#[test]
fn compare_all_passes_module_to_every_state() {
    let d = app();
    std::fs::create_dir_all(d.path().join("feature/login")).unwrap();
    std::fs::write(d.path().join("feature/login/build.gradle.kts"), BUILD).unwrap();
    for base in ["app", "feature/login"] {
        let dir = d.path().join(base).join("src/test/kotlin/protodactyl");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("LoginProtodactylTest.kt"),
            "package protodactyl\n\nclass LoginProtodactylTest\n",
        )
        .unwrap();
    }
    let java = fake_java_home("17.0.9");
    let work = tempfile::tempdir().unwrap();
    let record = work.path().join("record.txt");
    let (json, png) = payload(work.path());
    let out = capture_out(d.path(), "login@default");
    FakeGradle::new()
        .record(&record)
        .out(&out)
        .copy(&json, "capture.json")
        .copy(&png, "screen.png")
        .install(d.path());
    let (output, v) = compare_with(
        d.path(),
        java.path(),
        &["--all", "--target", "compose", "--module", ":feature:login"],
    );
    assert!(matches!(output.status.code(), Some(0) | Some(3)), "{v}");
    let recorded = read(&record);
    assert!(
        recorded.contains(":feature:login:testDebugUnitTest"),
        "{recorded}"
    );
    assert!(!recorded.contains(":app:testDebugUnitTest"), "{recorded}");
}

#[test]
fn compare_module_with_capture_is_a_usage_error() {
    let d = app();
    let java = fake_java_home("17.0.9");
    let (output, v) = compare_with(
        d.path(),
        java.path(),
        &[
            "login",
            "--target",
            "compose",
            "--capture",
            "somewhere",
            "--module",
            "app",
        ],
    );
    assert_eq!(output.status.code(), Some(1), "{v}");
    assert_eq!(v["error"]["code"], "USAGE", "{v}");
    assert!(
        v["error"]["message"].as_str().unwrap().contains("--module"),
        "{v}"
    );
    assert!(
        v["error"]["hint"].as_str().unwrap().contains("--capture"),
        "{v}"
    );
}
