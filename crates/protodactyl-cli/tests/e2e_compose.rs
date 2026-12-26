mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use common::{copy_dir, protodactyl};

fn example() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/compose")
}

fn adapter() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../adapters/compose")
}

fn versions(path: &Path) -> BTreeMap<String, String> {
    let text = std::fs::read_to_string(path).unwrap();
    let mut out = BTreeMap::new();
    let mut in_versions = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_versions = line == "[versions]";
            continue;
        }
        if !in_versions {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            out.insert(
                key.trim().to_string(),
                value.trim().trim_matches('"').to_string(),
            );
        }
    }
    out
}

fn wrapper_property(root: &Path, key: &str) -> String {
    let text =
        std::fs::read_to_string(root.join("gradle/wrapper/gradle-wrapper.properties")).unwrap();
    text.lines()
        .find_map(|line| line.strip_prefix(&format!("{key}=")))
        .unwrap_or_else(|| panic!("{key} missing in {}", root.display()))
        .to_string()
}

fn files_with(root: &Path, extensions: &[&str], out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        if path.is_dir() {
            if !matches!(
                name.as_str(),
                "build" | ".gradle" | ".kotlin" | ".protodactyl"
            ) {
                files_with(&path, extensions, out);
            }
        } else if path
            .extension()
            .is_some_and(|e| extensions.contains(&e.to_string_lossy().as_ref()))
        {
            out.push(path);
        }
    }
}

#[test]
fn compose_example_tokens_kt_is_current() {
    let dir = tempfile::tempdir().unwrap();
    copy_dir(&example().join("design"), &dir.path().join("design"));
    let out = dir.path().join("regenerated.kt");
    protodactyl(dir.path())
        .args(["token", "export", "--target", "compose", "--out"])
        .arg(&out)
        .assert()
        .code(0);
    assert_eq!(
        std::fs::read_to_string(out).unwrap(),
        std::fs::read_to_string(
            example()
                .join("app/src/main/kotlin/dev/protodactyl/example/ui/theme/ProtodactylTokens.kt")
        )
        .unwrap()
    );
}

#[test]
fn compose_example_pins_match_adapter() {
    let example_pins = versions(&example().join("gradle/libs.versions.toml"));
    let adapter_pins = versions(&adapter().join("gradle/libs.versions.toml"));
    for key in [
        "gradle",
        "agp",
        "kotlin",
        "composeBom",
        "compileSdk",
        "minSdk",
        "protodactylCompose",
    ] {
        let value = example_pins
            .get(key)
            .unwrap_or_else(|| panic!("example pins miss {key}"));
        assert_eq!(Some(value), adapter_pins.get(key), "{key}");
    }
    assert_eq!(
        example_pins.get("targetSdk").map(String::as_str),
        Some("34")
    );
    for key in ["distributionUrl", "distributionSha256Sum"] {
        assert_eq!(
            wrapper_property(&example(), key),
            wrapper_property(&adapter(), key),
            "{key}"
        );
    }
    assert!(wrapper_property(&example(), "distributionUrl").contains("gradle-9.9.4-bin.zip"));
}

#[test]
fn compose_example_uses_include_build_and_pins_sdk_34_in_every_test() {
    let settings = std::fs::read_to_string(example().join("settings.gradle.kts")).unwrap();
    assert!(settings.contains("includeBuild(\"../../adapters/compose\")"));
    let build = std::fs::read_to_string(example().join("app/build.gradle.kts")).unwrap();
    assert!(build.contains("isIncludeAndroidResources = true"));
    assert!(build.contains("debugImplementation(libs.compose.ui.test.manifest)"));
    let mut tests = Vec::new();
    files_with(&example().join("app/src/test"), &["kt"], &mut tests);
    assert!(tests.len() >= 3, "{tests:?}");
    for test in tests {
        let text = std::fs::read_to_string(&test).unwrap();
        assert!(text.contains("@Config(sdk = [34])"), "{}", test.display());
        assert!(
            text.contains("GraphicsMode.Mode.NATIVE"),
            "{}",
            test.display()
        );
    }
}

#[test]
fn compose_example_defines_inter_from_res_font() {
    let theme = std::fs::read_to_string(
        example().join("app/src/main/kotlin/dev/protodactyl/example/ui/theme/Theme.kt"),
    )
    .unwrap();
    assert!(theme.contains("val Inter = FontFamily("));
    for weight in ["regular", "medium", "semibold", "bold"] {
        let font = format!("app/src/main/res/font/inter_{weight}.ttf");
        assert!(
            theme.contains(&format!("R.font.inter_{weight}")),
            "{weight}"
        );
        assert!(example().join(&font).is_file(), "{font}");
    }
    let tokens = std::fs::read_to_string(
        example().join("app/src/main/kotlin/dev/protodactyl/example/ui/theme/ProtodactylTokens.kt"),
    )
    .unwrap();
    assert!(tokens.contains("val inter: FontFamily = FontFamily.Default"));
}

fn ignored_nodes(value: &serde_json::Value) -> Vec<&serde_json::Value> {
    let mut out = Vec::new();
    match value {
        serde_json::Value::Object(map) => {
            if map.get("compare").is_some_and(|c| c["ignore"] == true) {
                out.push(value);
            }
            for child in map.values() {
                out.extend(ignored_nodes(child));
            }
        }
        serde_json::Value::Array(items) => {
            for child in items {
                out.extend(ignored_nodes(child));
            }
        }
        _ => {}
    }
    out
}

#[test]
fn compose_example_design_files_are_canonical() {
    use protodactyl_model::{
        Component, Flows, Manifest, Screen, Tokens, from_json_bytes, to_canonical_bytes,
    };
    fn same<T: serde::Serialize + serde::de::DeserializeOwned>(path: &Path) {
        let bytes = std::fs::read(path).unwrap();
        let value: T = from_json_bytes(&bytes, "design").unwrap();
        assert_eq!(
            String::from_utf8(to_canonical_bytes(&value)).unwrap(),
            String::from_utf8(bytes).unwrap(),
            "{} is not canonical",
            path.display()
        );
    }
    let design = example().join("design");
    let tokens = std::fs::read(design.join("tokens.json")).unwrap();
    let value: serde_json::Value = from_json_bytes(&tokens, "tokens").unwrap();
    assert_eq!(
        to_canonical_bytes(&Tokens::from_json(&value).unwrap().to_json()),
        tokens,
        "tokens.json is not canonical"
    );
    same::<Manifest>(&design.join("protodactyl.json"));
    same::<Flows>(&design.join("flows.json"));
    for entry in std::fs::read_dir(design.join("screens")).unwrap() {
        same::<Screen>(&entry.unwrap().path());
    }
    for entry in std::fs::read_dir(design.join("components")).unwrap() {
        same::<Component>(&entry.unwrap().path());
    }
}

#[test]
fn compose_text_field_is_a_component_driven_by_tokens() {
    let component: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(example().join("design/components/text-field.json")).unwrap(),
    )
    .unwrap();
    let text = component.to_string();
    for needle in [
        "{color.outline}",
        "{color.error}",
        "{color.on-surface-variant}",
    ] {
        assert!(text.contains(needle), "{needle}");
    }
    assert!(
        !text.contains("#"),
        "no raw colours in the component: {text}"
    );
    let children = component["base"]["children"].as_array().unwrap();
    let ignored = ignored_nodes(&component);
    assert_eq!(ignored.len(), 1, "exactly one ignored node: {ignored:?}");
    let outline = ignored[0];
    assert_eq!(outline["id"], "box");
    assert_eq!(outline["size"]["h"], 56);
    assert_eq!(outline["position"]["y"], 8);
    assert!(outline["children"].is_null());
    for id in ["label", "helper"] {
        let node = children
            .iter()
            .find(|c| c["id"] == id)
            .unwrap_or_else(|| panic!("{id} is not a direct child of the field"));
        assert!(node["compare"].is_null(), "{id} must be compared");
    }
    let mut others = Vec::new();
    files_with(&example().join("design"), &["json"], &mut others);
    for file in others {
        if file.ends_with("components/text-field.json") {
            continue;
        }
        let value: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert!(
            ignored_nodes(&value).is_empty(),
            "{} carries compare.ignore",
            file.display()
        );
    }
    for screen in ["login", "account"] {
        let screen_text =
            std::fs::read_to_string(example().join(format!("design/screens/{screen}.json")))
                .unwrap();
        assert!(
            screen_text.contains("\"component\": \"text-field\""),
            "{screen}"
        );
        assert!(!screen_text.contains('#'), "{screen} has raw colours");
    }
    let theme = std::fs::read_to_string(
        example().join("app/src/main/kotlin/dev/protodactyl/example/ui/theme/Theme.kt"),
    )
    .unwrap();
    for needle in ["colors.outline", "colors.error", "colors.onSurfaceVariant"] {
        assert!(theme.contains(needle), "{needle}");
    }
}

#[test]
fn compose_example_screens_are_tagged_and_typical() {
    let mut sources = Vec::new();
    files_with(
        &example().join("app/src/main/kotlin"),
        &["kt"],
        &mut sources,
    );
    let all: String = sources
        .iter()
        .map(|p| std::fs::read_to_string(p).unwrap())
        .collect();
    for needle in [
        "TopAppBar(",
        "OutlinedTextField(",
        "supportingText",
        "painterResource(R.drawable.avatar)",
        "ListItem(",
        "Button(",
        "testTag(\"submit\")",
        "enabled = !loading",
        ".height(48.dp)",
    ] {
        assert!(all.contains(needle), "{needle}");
    }
    let patch = std::fs::read_to_string(example().join("e2e/inject-bug.patch")).unwrap();
    assert!(patch.contains("-                    .height(48.dp)"));
    assert!(patch.contains("+                    .height(44.dp)"));
}

#[test]
fn compose_bug_patch_applies_to_the_current_sources() {
    let dir = tempfile::tempdir().unwrap();
    copy_dir(&example().join("app"), &dir.path().join("app"));
    for name in ["inject-bug.patch", "inject-colour-bug.patch"] {
        let patch = example().join("e2e").join(name);
        let status = std::process::Command::new("git")
            .args(["apply", "--check"])
            .arg(&patch)
            .current_dir(dir.path())
            .status();
        match status {
            Ok(status) => assert!(status.success(), "{name} does not apply"),
            Err(_) => assert!(std::env::var_os("CI").is_none(), "git is required in CI"),
        }
    }
}

#[test]
fn compose_e2e_scripts_copy_to_a_spaced_folder_and_skip_build_outputs() {
    let sh = std::fs::read_to_string(example().join("e2e.sh")).unwrap();
    let ps1 = std::fs::read_to_string(example().join("e2e.ps1")).unwrap();
    assert!(sh.contains("protodactyl e2e compose.XXXXXX"));
    assert!(ps1.contains("\"protodactyl e2e compose \""));
    for needle in [
        "--exclude=.gradle",
        "--exclude=.kotlin",
        "--exclude=build",
        "--exclude=.protodactyl",
        "--exclude=local.properties",
        "clean-again.json",
        "inject-bug.patch",
        "import compose promo-banner",
        "gradlew --stop",
        "git apply -R e2e/inject-bug.patch",
        "inject-colour-bug.patch",
        "git apply -R e2e/inject-colour-bug.patch",
        "colour-bug",
        "ANDROID_HOME",
        "command -v",
        "cd / ||",
    ] {
        assert!(sh.contains(needle), "e2e.sh missing {needle}");
    }
    for needle in [
        "/XD .gradle .kotlin build .protodactyl",
        "/XF local.properties",
        "clean-again.json",
        "inject-bug.patch",
        "import compose promo-banner",
        "--stop",
        "git apply -R e2e/inject-bug.patch",
        "inject-colour-bug.patch",
        "git apply -R e2e/inject-colour-bug.patch",
        "colour-bug",
        "$env:ANDROID_HOME",
        "Get-Command",
        "$global:LASTEXITCODE = 0",
        "could not remove",
    ] {
        assert!(ps1.contains(needle), "e2e.ps1 missing {needle}");
    }
}

#[test]
fn compose_example_sources_have_no_comment_lines() {
    let mut files = Vec::new();
    files_with(
        &example(),
        &["kt", "kts", "xml", "toml", "sh", "ps1", "mjs", "properties"],
        &mut files,
    );
    assert!(files.len() > 10);
    for file in files {
        if file.ends_with("gradle/wrapper/gradle-wrapper.properties") {
            continue;
        }
        let text = std::fs::read_to_string(&file).unwrap();
        for (n, line) in text.lines().enumerate() {
            let line = line.trim_start();
            let ext = file.extension().unwrap().to_string_lossy().to_string();
            let hash = matches!(ext.as_str(), "sh" | "ps1" | "toml" | "properties");
            let slash = matches!(ext.as_str(), "kt" | "kts" | "mjs");
            let shebang = n == 0 && line.starts_with("#!");
            assert!(
                !(hash && line.starts_with('#') && !shebang)
                    && !(slash && (line.starts_with("//") || line.starts_with("/*")))
                    && !(ext == "xml" && line.starts_with("<!--")),
                "{}:{}: {line}",
                file.display(),
                n + 1
            );
        }
    }
}

fn run_check(mode: &str, json: &str) -> Option<bool> {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("report.json");
    std::fs::write(&file, json).unwrap();
    let status = std::process::Command::new("node")
        .arg(example().join("e2e/check.mjs"))
        .arg(mode)
        .arg(&file)
        .stderr(std::process::Stdio::null())
        .status()
        .ok()?;
    Some(status.success())
}

#[test]
fn compose_bug_check_pins_a_single_submit_size_error() {
    let finding = |node: &str, delta: f64, expected: f64, actual: f64, verb: &str| {
        format!(
            r#"{{"kind":"size","node":"{node}","severity":"error","delta":{{"h":{delta},"w":-0.19}},"expected":{{"h":{expected},"w":364}},"actual":{{"h":{actual},"w":363.81}},"hint":"{verb} height of `{node}` by 4"}}"#
        )
    };
    let wrap = |findings: &[String]| {
        format!(
            r#"{{"data":{{"findings":[{}],"summary":{{"errors":{}}}}}}}"#,
            findings.join(","),
            findings.len()
        )
    };
    let submit = finding("submit", -3.81, 48.0, 44.19, "increase");
    let spacer = finding("spacer", 3.81, 595.0, 598.81, "decrease");
    let Some(accepted) = run_check("bug", &wrap(std::slice::from_ref(&submit))) else {
        assert!(
            std::env::var_os("CI").is_none(),
            "node is required to run examples/compose/e2e/check.mjs in CI"
        );
        eprintln!(
            "SKIPPED compose_bug_check_pins_a_single_submit_size_error: node is not installed"
        );
        return;
    };
    assert!(accepted);
    let rejected = |label: &str, json: String| {
        assert_eq!(run_check("bug", &json), Some(false), "{label}");
    };
    rejected("two findings", wrap(&[spacer, submit.clone()]));
    rejected(
        "wrong node",
        wrap(&[submit.replace("\"submit\"", "\"title\"")]),
    );
    rejected(
        "wrong kind",
        wrap(&[submit.replace("\"size\"", "\"position\"")]),
    );
    rejected(
        "warning severity",
        wrap(&[submit.replace("\"error\"", "\"warn\"")]),
    );
    rejected(
        "delta -6",
        wrap(&[finding("submit", -6.0, 48.0, 42.0, "increase")]),
    );
    rejected(
        "delta -3.5",
        wrap(&[finding("submit", -3.5, 48.0, 44.5, "increase")]),
    );
    rejected(
        "delta -4.3",
        wrap(&[finding("submit", -4.3, 48.0, 43.7, "increase")]),
    );
    let edge = wrap(&[finding("submit", -4.2, 48.0, 43.8, "increase")]);
    assert_eq!(run_check("bug", &edge), Some(true));
}

#[test]
fn compose_clean_check_rejects_a_failing_report() {
    let report = |screen: &str, state: &str, errors: u32, warnings: u32, infos: u32| {
        format!(
            r#"{{"screen":"{screen}","state":"{state}","status":"ok","summary":{{"pass":{},"errors":{errors},"warnings":{warnings},"infos":{infos},"missing":0,"matchedByHeuristic":0}}}}"#,
            errors == 0
        )
    };
    let set = |reports: Vec<String>| {
        format!(
            r#"{{"data":{{"reports":[{}],"summary":{{"errored":0}}}}}}"#,
            reports.join(",")
        )
    };
    let names = [
        ("account", "default"),
        ("home", "default"),
        ("login", "default"),
        ("login", "error"),
        ("login", "loading"),
    ];
    let good = || {
        names
            .iter()
            .map(|(s, st)| report(s, st, 0, 0, 0))
            .collect::<Vec<_>>()
    };
    let Some(accepted) = run_check("clean", &set(good())) else {
        assert!(std::env::var_os("CI").is_none(), "node is required in CI");
        return;
    };
    assert!(accepted);
    let with = |at: usize, replacement: String| {
        let mut reports = good();
        reports[at] = replacement;
        set(reports)
    };
    assert_eq!(
        run_check("clean", &with(3, report("login", "error", 1, 0, 0))),
        Some(false)
    );
    assert_eq!(
        run_check("clean", &with(3, report("login", "error", 0, 1, 0))),
        Some(false)
    );
    assert_eq!(
        run_check("clean", &with(3, report("login", "error", 0, 0, 1))),
        Some(false)
    );
    assert_eq!(
        run_check("clean", &with(4, report("login", "default", 0, 0, 0))),
        Some(false)
    );
    let mut four = good();
    four.pop();
    assert_eq!(run_check("clean", &set(four)), Some(false));
}

#[test]
fn compose_import_check_pins_the_imported_screen() {
    let good =
        r#"{"ok":true,"data":{"screen":"promo-banner","report":"design/.protodactyl/imports/x"}}"#;
    let other = r#"{"ok":true,"data":{"screen":"other","report":"design/.protodactyl/imports/x"}}"#;
    let failed = r#"{"ok":false,"error":{"code":"CAPTURE_FAILED"}}"#;
    let Some(accepted) = run_check("import", good) else {
        assert!(std::env::var_os("CI").is_none(), "node is required in CI");
        return;
    };
    assert!(accepted);
    assert_eq!(run_check("import", other), Some(false));
    assert_eq!(run_check("import", failed), Some(false));
}

#[test]
fn compose_example_pins_line_endings_and_ships_the_font_licence() {
    let attributes = std::fs::read_to_string(example().join(".gitattributes")).unwrap();
    let rules: Vec<&str> = attributes.lines().map(str::trim).collect();
    assert!(rules.contains(&"*.bat text eol=crlf"), "{rules:?}");
    assert!(rules.contains(&"*.jar binary"), "{rules:?}");
    let adapter_rules = std::fs::read_to_string(adapter().join(".gitattributes")).unwrap();
    assert_eq!(attributes, adapter_rules);
    let licence = std::fs::read_to_string(example().join("OFL.txt")).unwrap();
    assert!(licence.contains("SIL OPEN FONT LICENSE"), "{licence}");
}

#[test]
fn compose_colour_bug_check_pins_one_sampled_submit_colour_error() {
    let finding = |node: &str, severity: &str, sampled: &str| {
        format!(
            r##"{{"kind":"color","node":"{node}","severity":"{severity}","actual":{{"color":"#FF0000"{sampled}}}}}"##
        )
    };
    let wrap = |findings: &[String], errors: usize| {
        format!(
            r#"{{"data":{{"findings":[{}],"summary":{{"errors":{errors}}}}}}}"#,
            findings.join(",")
        )
    };
    let good = finding("submit", "error", r#","sampled":true"#);
    let Some(accepted) = run_check("colour-bug", &wrap(std::slice::from_ref(&good), 1)) else {
        assert!(
            std::env::var_os("CI").is_none(),
            "node is required to run examples/compose/e2e/check.mjs in CI"
        );
        eprintln!("SKIPPED compose_colour_bug_check: node is not installed");
        return;
    };
    assert!(accepted);
    let rejected = |label: &str, json: String| {
        assert_eq!(run_check("colour-bug", &json), Some(false), "{label}");
    };
    rejected(
        "warning only",
        wrap(&[finding("submit", "warn", r#","sampled":true"#)], 0),
    );
    rejected("not sampled", wrap(&[finding("submit", "error", "")], 1));
    rejected(
        "wrong node",
        wrap(&[finding("title", "error", r#","sampled":true"#)], 1),
    );
    rejected("two errors", wrap(&[good.clone(), good.clone()], 2));
}
