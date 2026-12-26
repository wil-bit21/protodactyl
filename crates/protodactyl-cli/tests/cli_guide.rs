mod common;

use common::{copy_fixture, json_out, protodactyl};
use protodactyl_model::ErrorCode;

const HEADINGS: [&str; 5] = [
    "## Workflow",
    "## Files and IDs",
    "## Editing",
    "## States and modes",
    "## Common errors",
];

fn guide_text(args: &[&str]) -> String {
    let d = tempfile::tempdir().unwrap();
    let o = protodactyl(d.path())
        .arg("guide")
        .args(args)
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0));
    String::from_utf8(o.stdout).unwrap()
}

fn section<'a>(text: &'a str, heading: &str) -> &'a str {
    let start = text
        .find(heading)
        .unwrap_or_else(|| panic!("missing {heading}"));
    let rest = &text[start + heading.len()..];
    match rest.find("\n## ") {
        Some(end) => &rest[..end],
        None => rest,
    }
}

#[test]
fn guide_base_has_sections() {
    let text = guide_text(&[]);
    let mut from = 0;
    for heading in HEADINGS {
        let at = text[from..]
            .find(heading)
            .unwrap_or_else(|| panic!("missing or out of order: {heading}"));
        from += at + heading.len();
    }
}

#[test]
fn guide_target_appends_tagging() {
    let cases: [(&str, &[&str]); 4] = [
        (
            "flutter",
            &[
                "key: const ValueKey('<id>')",
                "Semantics(identifier: '<id>')",
            ],
        ),
        ("compose", &["Modifier.testTag(\"<id>\")"]),
        ("rn", &["testID=\"<id>\""]),
        ("web", &["data-mock-id=\"<id>\""]),
    ];
    for (target, patterns) in cases {
        let text = guide_text(&["--target", target]);
        for pattern in patterns {
            assert!(text.contains(pattern), "{target} missing {pattern}");
        }
        assert!(text.contains("idTagPrefix"), "{target} missing idTagPrefix");
        assert!(
            text.contains("<prefix><id>"),
            "{target} missing prefixed pattern"
        );
        for heading in ["## Tagging", "## Theme export", "## Capture"] {
            assert!(text.contains(heading), "{target} missing {heading}");
        }
        if target == "rn" || target == "web" || target == "flutter" || target == "compose" {
            assert!(
                !text.contains("arrives with the compare milestone"),
                "{target} still has the capture placeholder"
            );
            assert!(text.contains("## Compare"), "{target} missing ## Compare");
            for needle in [
                "--strict",
                "report open",
                "exit 3",
                "tokenExpected",
                "`--capture` folder was unusable",
                "With `--all`, exit 4 only when a failed screen has code `CAPTURE_FAILED`; other per-screen errors give exit 3, and if no screen could run the first error's own code and exit apply.",
                "status: error",
                "Exit 4 takes precedence over exit 3",
            ] {
                assert!(text.contains(needle), "{target} missing {needle}");
            }
        }
        if target == "rn" || target == "web" {
            let import = section(&text[text.rfind("## Import").unwrap()..], "## Import");
            for needle in [
                "--tokens match",
                "--tokens infer",
                "--tokens none",
                "default",
                "design/.protodactyl/imports/",
                "protodactyl token rename",
                "clean only for tagged",
            ] {
                assert!(import.contains(needle), "{target} import missing {needle}");
            }
        }
        if target == "rn" {
            assert!(
                text.contains("protodactyl compare --all --target rn"),
                "rn --url --all must be attributed to compare"
            );
            assert!(!text.contains("and it also works with `--all`"));
            assert!(text.contains("`--route` and `--harness` conflict"));
            assert!(
                text.contains("app/__protodactyl__/<screen>.tsx` route")
                    || text.contains("needs the scaffolded Expo Router route")
            );
        }
        if target == "flutter" {
            let import = section(&text[text.rfind("## Import").unwrap()..], "## Import");
            for needle in [
                "protodactyl import flutter <screen>",
                "protodactyl scaffold flutter <screen>",
                "--state",
                "--tokens match",
                "--tokens infer",
                "--tokens none",
                "design/.protodactyl/imports/",
                "protodactyl token rename",
                "clean only for tagged",
            ] {
                assert!(import.contains(needle), "flutter import missing {needle}");
            }
            for needle in [
                "protodactyl scaffold flutter <screen>",
                "PROTODACTYL_FLUTTER",
                "protodactyl capture flutter",
                "flutter test",
                "design/.protodactyl/captures/flutter/",
                "uses-material-design: true",
                "first 30 and last 30 lines",
                "protodactyl compare <screen[@state]> --target flutter",
                "`AppColors.light` directly",
                "examples/flutter",
                "GoogleFonts.config.allowRuntimeFetching = false",
                "fontFamilyFallback",
                "label, hint, helper and error",
                "OutlineInputBorder",
                "set `ThemeData(fontFamily: ...)`",
                "make mockups the device height",
                "`pump_exception`",
                "RenderFlex overflow",
                "plain `flutter test`",
            ] {
                assert!(text.contains(needle), "flutter missing {needle}");
            }
        }
        if target == "compose" {
            let import = section(&text[text.rfind("## Import").unwrap()..], "## Import");
            for needle in [
                "protodactyl import compose <screen>",
                "protodactyl scaffold compose <screen>",
                "--state",
                "--tokens match",
                "--tokens infer",
                "--tokens none",
                "design/.protodactyl/imports/",
                "protodactyl token rename",
                "clean only for tagged",
                "compose-host",
            ] {
                assert!(import.contains(needle), "compose import missing {needle}");
            }
            for needle in [
                "protodactyl scaffold compose <screen>",
                "--wire",
                "--adapter-path",
                "--maven-local",
                "includeBuild",
                "mavenLocal()",
                "publishToMavenLocal",
                "again after every change to the adapter",
                "`build.gradle`",
                "nothing written",
                "protodactyl capture compose <screen[@state]>",
                "design/.protodactyl/captures/compose/",
                "first run downloads",
                "needs network",
                "daemon survives",
                "./gradlew --stop",
                "20 minutes",
                "@Config(sdk = [34])",
                "ANDROID_HOME",
                "JDK 17",
                "`Icon` without a `contentDescription` has no semantics node",
                "reports it as missing",
                "Dialogs, popups, dropdown menus and bottom sheets are captured",
                "samples them from `screen.png`",
                "warning up to four times the colour tolerance",
                "behind a dialog, popup or sheet window",
                "unless the list is a `scroll` frame in the mockup",
                "A sample is not trusted when the element is mostly covered by its captured children (together they cover more than half its box), when the element sits behind a dialog, popup or sheet window (the capture marks each root with a window number, and the dim of a later window darkens everything in the earlier ones; a screen whose outermost container has no tag is still one window), or when the mockup's colour is semi-transparent.",
                "Captures made by an adapter older than the window numbers carry none, so everything counts as one window and a dialog's dim can cause colour errors: capture again with the current adapter.",
                "Any `targetSdk` works",
                "--no-configuration-cache",
                "`import` checks no fonts",
                "only to a plain `./gradlew testDebugUnitTest` run",
                "must sit in the Gradle root",
                "no `testDebugUnitTest` task",
                "a glyph drawn with `Text` in the default family",
                "`compare --target compose` takes the same flag",
                "protodactyl compare <screen[@state]> --target compose",
                "examples/compose",
                "first 30 and last 30 lines",
                "FontFamily.Default",
                "plain `./gradlew testDebugUnitTest`",
                "capture-error.json",
                "adapters/compose/gradle/libs.versions.toml",
                "Robolectric 4.18.1",
                "role: textfield",
                "reported as `missing`",
                "not visible to the Compose adapter",
                "excluded from the comparison",
                "text-field.json",
                "-3.81",
                "also stops your other idle Gradle daemons",
                "`ANDROID_HOME`, `node`, `git` and `java` (JDK 17, on `PATH` or through `JAVA_HOME`)",
                "Signing in…",
                "one to two minutes per state",
                "five for `examples/compose`",
            ] {
                assert!(text.contains(needle), "compose missing {needle}");
            }
            assert!(!text.contains("arrives with the compare milestone"));
        }
        if target == "web" {
            assert!(text.contains("no `?protodactyl-state=` is appended"));
        }
    }
}

#[test]
fn guide_base_mentions_write_flags() {
    let text = guide_text(&[]);
    assert!(text.contains("--dry-run"));
    assert!(text.contains("--expect-rev"));
}

#[test]
fn guide_base_compare_step_uses_compare() {
    let text = guide_text(&[]);
    assert!(!text.contains("Compare: run `protodactyl render"));
    assert!(text.contains("protodactyl compare"));
}

#[test]
fn guide_lists_every_error_code() {
    let text = guide_text(&[]);
    let common = section(&text, "## Common errors");
    let all = [
        ErrorCode::Usage,
        ErrorCode::NoProject,
        ErrorCode::ProjectExists,
        ErrorCode::ParseError,
        ErrorCode::InvalidId,
        ErrorCode::InvalidProperty,
        ErrorCode::InvalidValue,
        ErrorCode::InvalidOverride,
        ErrorCode::ScreenNotFound,
        ErrorCode::StateNotFound,
        ErrorCode::NodeNotFound,
        ErrorCode::TokenNotFound,
        ErrorCode::ComponentNotFound,
        ErrorCode::DeviceNotFound,
        ErrorCode::DuplicateId,
        ErrorCode::Referenced,
        ErrorCode::ValidationFailed,
        ErrorCode::RevConflict,
        ErrorCode::Io,
        ErrorCode::DiffsFound,
        ErrorCode::CaptureFailed,
        ErrorCode::Internal,
    ];
    for code in all {
        match code {
            ErrorCode::Usage
            | ErrorCode::NoProject
            | ErrorCode::ProjectExists
            | ErrorCode::ParseError
            | ErrorCode::InvalidId
            | ErrorCode::InvalidProperty
            | ErrorCode::InvalidValue
            | ErrorCode::InvalidOverride
            | ErrorCode::ScreenNotFound
            | ErrorCode::StateNotFound
            | ErrorCode::NodeNotFound
            | ErrorCode::TokenNotFound
            | ErrorCode::ComponentNotFound
            | ErrorCode::DeviceNotFound
            | ErrorCode::DuplicateId
            | ErrorCode::Referenced
            | ErrorCode::ValidationFailed
            | ErrorCode::RevConflict
            | ErrorCode::Io
            | ErrorCode::DiffsFound
            | ErrorCode::CaptureFailed
            | ErrorCode::Internal => {}
        }
        let name = serde_json::to_value(code).unwrap();
        let name = name.as_str().unwrap();
        let line = format!("- `{name}`:");
        assert!(
            common.lines().any(|l| l.starts_with(&line)),
            "Common errors has no line for {name}"
        );
    }
}

#[test]
fn guide_usage_mentions_missing_ops_file() {
    let text = guide_text(&[]);
    let common = section(&text, "## Common errors");
    let usage = common
        .lines()
        .find(|l| l.starts_with("- `USAGE`:"))
        .expect("USAGE line");
    assert!(usage.contains("ops file"), "{usage}");
    assert!(usage.contains("missing"), "{usage}");
}

#[test]
fn guide_expect_rev_sources_are_documented() {
    let text = guide_text(&[]);
    let editing = section(&text, "## Editing");
    assert!(editing.contains("`data.projectRev`"));
    assert!(editing.contains("`protodactyl validate --json`"));
    assert!(editing.contains("`data.rev`"));
    assert!(editing.contains("`protodactyl screen show <screen> --json`"));
}

#[test]
fn guide_expect_rev_commands_succeed_as_documented() {
    let d = copy_fixture("basic");
    let validated = json_out(
        &protodactyl(d.path())
            .args(["validate", "--json"])
            .output()
            .unwrap(),
    );
    let project_rev = validated["data"]["projectRev"]
        .as_str()
        .unwrap()
        .to_string();
    let wrong = protodactyl(d.path())
        .args([
            "node",
            "set",
            "home/greeting",
            "text=Hey",
            "--expect-rev",
            &project_rev,
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(wrong.status.code(), Some(5));
    assert_eq!(json_out(&wrong)["error"]["code"], "REV_CONFLICT");

    let shown = json_out(
        &protodactyl(d.path())
            .args(["screen", "show", "home", "--json"])
            .output()
            .unwrap(),
    );
    let screen_rev = shown["data"]["rev"].as_str().unwrap().to_string();
    let node = protodactyl(d.path())
        .args([
            "node",
            "set",
            "home/greeting",
            "text=Hey",
            "--expect-rev",
            &screen_rev,
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(node.status.code(), Some(0));

    let revalidated = json_out(
        &protodactyl(d.path())
            .args(["validate", "--json"])
            .output()
            .unwrap(),
    );
    let project_rev = revalidated["data"]["projectRev"]
        .as_str()
        .unwrap()
        .to_string();
    let screen = protodactyl(d.path())
        .args([
            "screen",
            "add",
            "settings",
            "--expect-rev",
            &project_rev,
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(screen.status.code(), Some(0));
}

#[test]
fn guide_json_carries_markdown() {
    let d = tempfile::tempdir().unwrap();
    let o = protodactyl(d.path())
        .args(["--json", "guide"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0));
    let markdown = json_out(&o)["data"]["markdown"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(markdown.contains("## Workflow"));
}

#[test]
fn guide_states_the_import_rulings() {
    let text = guide_text(&[]);
    let editing = section(&text, "## Editing");
    assert!(
        editing.contains("only `IMPORTED_SAMPLED`"),
        "validate lists only IMPORTED_SAMPLED"
    );
    assert!(!editing.contains("`IMPORTED_SAMPLED`, `IMPORT_LOW_CONFIDENCE`"));
    assert!(
        editing
            .contains("`IMPORT_LOW_CONFIDENCE` and `IMPORT_UNMATCHED_VALUE` are import warnings")
    );
    let import = section(&text, "## Import");
    for needle in [
        "always checked against the project rev",
        "the first mode in `tokens.json`",
        "`mode: m`",
        "pass --replace to replace this screen's imported images",
        "Exit 4 if any skipped route failed with `CAPTURE_FAILED`",
        "Windows reserved name",
        "collisions",
    ] {
        assert!(import.contains(needle), "missing in Import: {needle}");
    }
    let compare = section(&text, "## Compare");
    assert!(compare.contains("never reported as extras"), "{compare}");
}

#[test]
fn guide_documents_serve_and_report_open() {
    let text = guide_text(&[]);
    let serve = section(&text, "## Serve");
    for needle in [
        "protodactyl serve",
        "--no-open",
        "4600-4699",
        "127.0.0.1",
        "serve.json",
        "#/compare/",
        "token",
    ] {
        assert!(serve.contains(needle), "missing {needle}");
    }
}

fn fenced_blocks(markdown: &str, info: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut current: Option<Vec<&str>> = None;
    let open = format!("```{info}");
    for line in markdown.lines() {
        let trimmed = line.trim_end();
        match &mut current {
            None => {
                if trimmed == open {
                    current = Some(Vec::new());
                }
            }
            Some(lines) => {
                if trimmed == "```" {
                    blocks.push(lines.join("\n"));
                    current = None;
                } else {
                    lines.push(line);
                }
            }
        }
    }
    blocks
}

fn guide_markdown(args: &[&str]) -> String {
    let d = tempfile::tempdir().unwrap();
    let o = protodactyl(d.path())
        .arg("--json")
        .arg("guide")
        .args(args)
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0));
    json_out(&o)["data"]["markdown"]
        .as_str()
        .unwrap()
        .to_string()
}

#[test]
fn flow_link_help_lists_triggers_and_actions() {
    let d = tempfile::tempdir().unwrap();
    let o = protodactyl(d.path())
        .args(["flow", "link", "--help"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0));
    let text = String::from_utf8(o.stdout).unwrap();
    assert!(text.contains("long-press"), "{text}");
    assert!(text.contains("close-overlay"), "{text}");
}

fn created_screens(blocks: &[String]) -> Vec<String> {
    let mut screens: Vec<String> = Vec::new();
    for block in blocks {
        let ops: Vec<serde_json::Value> = serde_json::from_str(block).unwrap();
        for op in ops {
            match op["op"].as_str().unwrap() {
                "screen.add" => screens.push(op["id"].as_str().unwrap().to_string()),
                "screen.put" => screens.push(op["screen"]["id"].as_str().unwrap().to_string()),
                "screen.rm" => screens.retain(|id| id != op["id"].as_str().unwrap()),
                "screen.rename" => {
                    let from = op["id"].as_str().unwrap();
                    for id in screens.iter_mut().filter(|id| *id == from) {
                        *id = op["to"].as_str().unwrap().to_string();
                    }
                }
                _ => {}
            }
        }
    }
    screens.sort();
    screens.dedup();
    screens
}

#[test]
fn authoring_examples_apply_cleanly() {
    let markdown = guide_markdown(&["--topic", "all"]);
    let blocks = fenced_blocks(&markdown, "json ops");
    assert!(blocks.len() >= 12, "only {} json ops blocks", blocks.len());
    let d = tempfile::tempdir().unwrap();
    let init = protodactyl(d.path())
        .args(["init", "--kit", "ios", "--json"])
        .output()
        .unwrap();
    assert_eq!(init.status.code(), Some(0));
    for (i, block) in blocks.iter().enumerate() {
        let file = d.path().join(format!("block-{i}.json"));
        std::fs::write(&file, block).unwrap();
        let o = protodactyl(d.path())
            .args(["apply", file.to_str().unwrap(), "--json"])
            .output()
            .unwrap();
        assert_eq!(
            o.status.code(),
            Some(0),
            "block {i} failed:\n{block}\n{}",
            String::from_utf8_lossy(&o.stdout)
        );
        let v = json_out(&o);
        assert_eq!(
            v["warnings"],
            serde_json::json!([]),
            "block {i} printed warnings:\n{block}"
        );
        let text = protodactyl(d.path())
            .args(["apply", file.to_str().unwrap(), "--dry-run"])
            .output()
            .unwrap();
        assert!(
            !String::from_utf8_lossy(&text.stderr).contains("warning:"),
            "block {i} printed a warning in text mode: {}",
            String::from_utf8_lossy(&text.stderr)
        );
    }
    let validated = protodactyl(d.path())
        .args(["validate", "--json"])
        .output()
        .unwrap();
    let v = json_out(&validated);
    let errors: Vec<&serde_json::Value> = v["data"]["diagnostics"]
        .as_array()
        .map(|a| a.iter().filter(|x| x["severity"] == "error").collect())
        .unwrap_or_default();
    assert!(errors.is_empty(), "{errors:?}");

    let expected = created_screens(&blocks);
    assert!(expected.len() >= 5, "{expected:?}");
    let listed = json_out(
        &protodactyl(d.path())
            .args(["screen", "list", "--json"])
            .output()
            .unwrap(),
    );
    let listed: Vec<String> = listed["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].as_str().unwrap().to_string())
        .collect();
    for id in &expected {
        assert!(listed.contains(id), "screen {id} is missing: {listed:?}");
        let inspected = json_out(
            &protodactyl(d.path())
                .args(["inspect", id, "--format", "json", "--json"])
                .output()
                .unwrap(),
        );
        let children = inspected["data"]["root"]["children"].as_array().unwrap();
        assert!(!children.is_empty(), "screen {id} has no nodes");
    }

    for mode in ["light", "dark"] {
        let out = d.path().join(format!("renders-{mode}"));
        let rendered = protodactyl(d.path())
            .args([
                "render",
                "--all",
                "--scale",
                "1",
                "--mode",
                mode,
                "--frame",
                "--out-dir",
                out.to_str().unwrap(),
            ])
            .output()
            .unwrap();
        assert_eq!(
            rendered.status.code(),
            Some(0),
            "{mode}: {}",
            String::from_utf8_lossy(&rendered.stderr)
        );
        for id in &expected {
            let png = out.join(format!("{id}.{mode}.png"));
            assert!(
                std::fs::metadata(&png)
                    .map(|m| m.len() > 1000)
                    .unwrap_or(false),
                "{mode}: {id} was not rendered"
            );
        }
    }
    for block in fenced_blocks(&markdown, "json node") {
        serde_json::from_str::<protodactyl_model::Node>(&block)
            .unwrap_or_else(|e| panic!("json node block does not parse: {e}\n{block}"));
    }
}

#[test]
fn guide_topic_layout_prints_only_layout() {
    let layout = guide_markdown(&["--topic", "layout"]);
    assert!(
        layout.contains("## Bottom bars and floating bars"),
        "{layout}"
    );
    assert!(!layout.contains("## Workflow"));
    assert!(!layout.contains("## Bundled icons"));
    assert!(!layout.contains("## Minimal screen"));
    let full = guide_markdown(&["--topic", "all"]);
    assert!(full.contains(layout.trim_end()));
}

#[test]
fn guide_starts_with_start_here() {
    let text = guide_text(&["--topic", "all"]);
    let start = text.find("## Start here").expect("Start here block");
    let workflow = text.find("## Workflow").unwrap();
    assert!(start < workflow);
    let block = &text[start..workflow];
    for needle in [
        "--topic",
        "protodactyl schema ops",
        "protodactyl snippet list",
        "authoring",
        "layout",
        "visuals",
        "--target",
    ] {
        assert!(block.contains(needle), "Start here missing {needle}");
    }
    let order: Vec<usize> = [
        "# Protodactyl agent guide",
        "## Workflow",
        "## Minimal screen",
    ]
    .iter()
    .map(|h| text.find(h).unwrap_or_else(|| panic!("missing {h}")))
    .collect();
    assert!(order.windows(2).all(|w| w[0] < w[1]));
}

#[test]
fn guide_headings_are_unique_and_topics_print_sections() {
    let text = guide_markdown(&["--topic", "all"]);
    let mut seen = std::collections::BTreeSet::new();
    let mut in_fence = false;
    for line in text.lines() {
        if line.trim_end().starts_with("```") {
            in_fence = !in_fence;
        }
        if !in_fence && line.starts_with("## ") {
            assert!(seen.insert(line.trim_end().to_string()), "duplicate {line}");
        }
    }
    for (topic, heading) in [
        ("editing", "## Editing"),
        ("import", "## Import"),
        ("compare", "## Compare"),
        ("serve", "## Serve"),
        ("errors", "## Common errors"),
    ] {
        let t = guide_markdown(&["--topic", topic]);
        assert!(t.starts_with(heading), "{topic}: {t}");
        assert!(!t.contains("## Workflow"), "{topic}");
    }
}

#[test]
fn examples_say_they_are_written_for_the_ios_kit() {
    let phrase = "written for a project made with `protodactyl init --kit ios`";
    let text = guide_text(&[]);
    let start = text.find("## Start here").unwrap();
    let workflow = text.find("## Workflow").unwrap();
    assert!(
        text[start..workflow].contains(phrase),
        "Start here lacks the kit statement"
    );
    assert!(text[start..workflow].contains("Using the examples on another kit"));
    for topic in ["authoring", "layout", "visuals"] {
        let chapter = guide_markdown(&["--topic", topic]);
        let top: String = chapter.chars().take(1200).collect();
        assert!(top.contains(phrase), "{topic} top lacks the kit statement");
    }
    assert!(!text.contains("works as written"));
    let authoring = guide_markdown(&["--topic", "authoring"]);
    let section = section(&authoring, "## Using the examples on another kit");
    for needle in [
        "color.background",
        "type.title-2",
        "type.subhead",
        "tinted",
        "protodactyl token list",
        "protodactyl component list",
    ] {
        assert!(section.contains(needle), "kit section lacks {needle}");
    }
}

#[test]
fn guide_states_the_token_type_and_kit_error_facts() {
    let authoring = guide_markdown(&["--topic", "authoring"]);
    assert!(authoring.contains("a bare number becomes a `dimension`"));
    assert!(authoring.contains("`type: number` or `type: fontWeight`"));
    assert!(!authoring.contains("a number meant as `number` or `fontWeight`, it refuses"));
    let kit = section(&authoring, "## Using the examples on another kit");
    for needle in [
        "`VALIDATION_FAILED` error",
        "`details`",
        "`UNKNOWN_TOKEN`",
        "`UNKNOWN_COMPONENT`",
        "`UNKNOWN_VARIANT_VALUE`",
    ] {
        assert!(kit.contains(needle), "kit section lacks {needle}");
    }
    assert!(!kit.contains("`VALIDATION_FAILED` for a missing token"));
}

#[test]
fn bare_number_token_set_stores_a_dimension() {
    let d = copy_fixture("basic");
    let set = protodactyl(d.path())
        .args(["--json", "token", "set", "weight.n7", "600", "--project"])
        .arg(d.path())
        .output()
        .unwrap();
    assert_eq!(set.status.code(), Some(0));
    let list = protodactyl(d.path())
        .args(["--json", "token", "list", "--project"])
        .arg(d.path())
        .output()
        .unwrap();
    let data = json_out(&list);
    let token = data["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["path"] == "weight.n7")
        .unwrap();
    assert_eq!(token["type"], "dimension");
    let typed = protodactyl(d.path())
        .args([
            "--json",
            "token",
            "set",
            "weight.n8",
            "600",
            "--type",
            "fontWeight",
            "--project",
        ])
        .arg(d.path())
        .output()
        .unwrap();
    assert_eq!(
        typed.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&typed.stdout)
    );
}

const TOPICS: [&str; 9] = [
    "sketch",
    "authoring",
    "layout",
    "visuals",
    "editing",
    "import",
    "compare",
    "serve",
    "errors",
];

#[test]
fn guide_default_prints_only_the_start_here_page_and_lists_every_topic() {
    let text = guide_text(&[]);
    assert!(text.len() < 25_000, "{} bytes", text.len());
    assert!(text.starts_with("# Protodactyl agent guide"));
    assert!(text.contains("## Start here"));
    assert!(!text.contains("## Minimal screen"));
    assert!(!text.contains("## Bottom bars and floating bars"));
    for topic in TOPICS {
        let line = text
            .lines()
            .find(|l| {
                l.contains(&format!("`--topic {topic}`"))
                    || l.trim_start().starts_with(&format!("- {topic}:"))
            })
            .unwrap_or_else(|| panic!("Start here has no line for {topic}"));
        assert!(line.len() > topic.len() + 20, "{line}");
    }
    assert!(text.contains("protodactyl guide --topic <name>"));
    assert!(text.contains("protodactyl guide --topic all"));
}

#[test]
fn guide_topic_all_prints_everything_in_the_old_default_order() {
    let all = guide_text(&["--topic", "all"]);
    let base = guide_text(&[]);
    assert!(all.len() > 80_000, "{} bytes", all.len());
    assert!(all.starts_with(base.trim_end()));
    let order: Vec<usize> = [
        "## Start here",
        "## Minimal screen",
        "## Bottom bars and floating bars",
        "## Bundled icons",
    ]
    .iter()
    .map(|h| all.find(h).unwrap_or_else(|| panic!("missing {h}")))
    .collect();
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{order:?}");
    let all_lf = all.replace("\r\n", "\n");
    for topic in TOPICS {
        let chapter = guide_text(&["--topic", topic]).replace("\r\n", "\n");
        assert!(
            all_lf.contains(chapter.trim_end()),
            "{topic} is not in --topic all"
        );
    }
}

#[test]
fn guide_target_is_appended_to_every_form() {
    let marker = "data-mock-id=\"<id>\"";
    let alone = guide_text(&["--target", "web"]);
    assert!(alone.contains(marker));
    assert!(alone.contains("## Start here"));
    assert!(!alone.contains("## Minimal screen"));
    let with_topic = guide_text(&["--topic", "layout", "--target", "web"]);
    assert!(
        with_topic.contains(marker),
        "--topic dropped the target file"
    );
    assert!(with_topic.contains("## Bottom bars and floating bars"));
    assert!(!with_topic.contains("## Workflow"));
    assert!(with_topic.find("## Bottom bars").unwrap() < with_topic.find(marker).unwrap());
    let all = guide_text(&["--topic", "all", "--target", "web"]);
    assert!(all.contains(marker));
    assert!(all.contains("## Minimal screen"));
    assert!(all.len() > 80_000);
    let plain = guide_text(&["--topic", "layout"]);
    assert!(!plain.contains(marker));
}

#[test]
fn guide_help_and_top_level_help_say_where_to_start() {
    let d = tempfile::tempdir().unwrap();
    let help = protodactyl(d.path())
        .args(["guide", "--help"])
        .output()
        .unwrap();
    let help = String::from_utf8(help.stdout).unwrap();
    for needle in ["all", "Start here", "--target"] {
        assert!(help.contains(needle), "{help}");
    }
    let top = protodactyl(d.path()).arg("--help").output().unwrap();
    let top = String::from_utf8(top.stdout).unwrap();
    assert!(top.contains("Start with: protodactyl guide"), "{top}");
    assert!(top.contains("--topic all"), "{top}");
}

fn inline_commands(text: &str) -> Vec<String> {
    text.split('`')
        .skip(1)
        .step_by(2)
        .filter(|span| span.starts_with("protodactyl "))
        .map(str::to_string)
        .collect()
}

#[test]
fn guide_target_has_device_capture() {
    let cases: [(&str, &[&str]); 3] = [
        ("flutter", &["Semantics(identifier: '<id>')", "ValueKey"]),
        ("compose", &["testTagsAsResourceId = true"]),
        ("rn", &["testID"]),
    ];
    for (target, id_rule) in cases {
        let text = guide_text(&["--target", target]);
        let import = text.rfind("## Import").unwrap();
        let heading = text.rfind("## Device capture").unwrap_or_else(|| {
            panic!("{target} has no ## Device capture");
        });
        assert!(heading > import, "{target}: Device capture before Import");
        let body = section(&text[heading..], "## Device capture");
        for needle in [
            "protodactyl device add --from-adb",
            "--id",
            "--serial",
            "--source device",
            "--source emulator",
            "--device ",
            "--as-is",
            "capture.device.links.",
            "capture.device.links.login@error",
            "protodactyl-state",
            "PROTODACTYL_ADB",
            "ANDROID_HOME",
            "USB debugging",
            "DEVICE_CAPTURE",
            "active window",
            "font sizes are not checked",
            "night mode",
            "--mode",
            "cannot be combined with `--capture`",
            "idTagPrefix",
            "Keep an ordinary app open and unlocked",
        ] {
            assert!(
                body.contains(needle),
                "{target} device capture missing {needle}"
            );
        }
        for needle in id_rule {
            assert!(body.contains(needle), "{target} id rule missing {needle}");
        }
        let target_flag = format!("protodactyl capture {target} ");
        assert!(body.contains(&target_flag), "{target}: no capture example");
        assert!(
            body.contains(&format!(
                "protodactyl compare home --target {target} --source device"
            )),
            "{target}: no compare example"
        );

        let d = copy_fixture("basic");
        let mut ran_config = false;
        for command in inline_commands(body) {
            if command.contains('<') || command.contains("...") {
                continue;
            }
            let words: Vec<&str> = command.split_whitespace().skip(1).collect();
            if words.starts_with(&["config", "set"]) {
                let o = protodactyl(d.path())
                    .args(&words)
                    .arg("--json")
                    .output()
                    .unwrap();
                assert_eq!(o.status.code(), Some(0), "{target}: {command}");
                ran_config = true;
            } else {
                let o = protodactyl(d.path())
                    .args(&words)
                    .arg("--help")
                    .output()
                    .unwrap();
                assert_eq!(
                    o.status.code(),
                    Some(0),
                    "{target}: {command}\n{}",
                    String::from_utf8_lossy(&o.stderr)
                );
            }
        }
        assert!(ran_config, "{target}: no config set example ran");
        let manifest: serde_json::Value = serde_json::from_slice(
            &std::fs::read(d.path().join("design/protodactyl.json")).unwrap(),
        )
        .unwrap();
        assert!(
            manifest["capture"]["device"]["links"]
                .as_object()
                .is_some_and(|links| !links.is_empty()),
            "{target}: the config example did not write a link"
        );
    }
}

#[test]
fn guide_base_explains_the_device_capture_codes() {
    let text = guide_text(&[]);
    let common = section(&text, "## Common errors");
    let warning = common
        .lines()
        .find(|l| l.starts_with("- `DEVICE_CAPTURE`:"))
        .expect("no DEVICE_CAPTURE line");
    assert!(warning.contains("--source"), "{warning}");
    let failed = common
        .lines()
        .find(|l| l.starts_with("- `CAPTURE_FAILED`:"))
        .unwrap();
    for needle in ["adb devices", "unauthorized", "the dump failed"] {
        assert!(failed.contains(needle), "CAPTURE_FAILED misses {needle}");
    }
    for needle in ["did not settle", "--as-is"] {
        assert!(
            !failed.contains(needle),
            "CAPTURE_FAILED still has {needle}"
        );
    }
}
