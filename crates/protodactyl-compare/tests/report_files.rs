use std::fs;
use std::path::{Path, PathBuf};

use protodactyl_compare::{
    Finding, FindingKind, Report, ReportImages, ReportInputs, Severity, Summary, report_dir_name,
    write_report, write_summary,
};
use protodactyl_model::{AdapterInfo, Target};
use protodactyl_render::{Image, decode_png};
use serde_json::{Value, json};

const CREATED: &str = "2026-12-08T10:00:00Z";

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let path = std::env::temp_dir().join(format!("protodactyl-report-files-{name}"));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Scratch(path)
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.0.join(rel)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn finding(
    severity: Severity,
    kind: FindingKind,
    node: &str,
    expected: Value,
    actual: Value,
    hint: &str,
) -> Finding {
    Finding {
        severity,
        kind,
        node: Some(node.to_string()),
        expected,
        actual,
        delta: None,
        token_expected: None,
        token_actual: None,
        hint: hint.to_string(),
        element_index: None,
        slot: None,
        explained: [false; 2],
    }
}

fn sample_report() -> Report {
    let mut color = finding(
        Severity::Warn,
        FindingKind::Color,
        "title",
        json!("#111111"),
        json!("#222222"),
        "text colour differs",
    );
    color.token_expected = Some("color.text".to_string());
    Report {
        schema: "protodactyl.report/1".to_string(),
        screen: "login".to_string(),
        state: "default".to_string(),
        target: Target::Web,
        mode: Some("light".to_string()),
        device: "pixel-8".to_string(),
        created: CREATED.to_string(),
        summary: Summary {
            errors: 2,
            warnings: 1,
            infos: 1,
            matched_by_id: 11,
            matched_by_heuristic: 1,
            missing: 1,
            match_rate: 12.0 / 13.0,
            pass: false,
        },
        findings: vec![
            finding(
                Severity::Error,
                FindingKind::Position,
                "submit",
                json!(24),
                json!(32),
                "submit is 8px lower than the mockup",
            ),
            finding(
                Severity::Error,
                FindingKind::Missing,
                "banner",
                json!("present"),
                Value::Null,
                "node `banner` | not found",
            ),
            color,
            finding(
                Severity::Info,
                FindingKind::Missing,
                "cta",
                json!("data-protodactyl-id=\"cta\""),
                Value::Null,
                "tag `cta` in code",
            ),
        ],
        notes: vec![
            "structural capture: bounds unavailable for rn-structural elements".to_string(),
        ],
    }
}

fn image(value: u8) -> Image {
    Image {
        width: 4,
        height: 3,
        rgba: [value, value, value, 255].repeat(12),
    }
}

fn images() -> ReportImages {
    ReportImages {
        side_by_side: image(10),
        overlay: image(20),
        heatmap: image(30),
    }
}

fn inputs(scratch: &Scratch) -> ReportInputs {
    let dir = scratch.path("capture");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("capture.json"),
        b"{\"schema\":\"protodactyl.capture/1\"}\n",
    )
    .unwrap();
    ReportInputs {
        capture_dir: dir,
        adapter: Some(AdapterInfo {
            name: "protodactyl-web".to_string(),
            version: "0.3.0".to_string(),
            framework_version: None,
        }),
        mockup_rev: "rev-mockup".to_string(),
        project_rev: "rev-project".to_string(),
        mockup: image(1),
        capture: Some(image(2)),
    }
}

fn write(scratch: &Scratch, report: &Report) -> PathBuf {
    let design = scratch.path("design");
    write_report(&design, report, Some(images()), &inputs(scratch)).unwrap()
}

fn read(dir: &Path, name: &str) -> String {
    fs::read_to_string(dir.join(name)).unwrap()
}

#[test]
fn report_dir_name_uses_created() {
    let scratch = Scratch::new("dir-name");
    let report = sample_report();
    assert_eq!(
        report_dir_name(&report).unwrap(),
        "20261208T100000Z-login@default-web"
    );
    let dir = write(&scratch, &report);
    assert_eq!(
        dir,
        scratch
            .path("design")
            .join(".protodactyl")
            .join("reports")
            .join("20261208T100000Z-login@default-web")
    );
    assert!(
        dir.file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("20261208T100000Z-login@default-web")
    );
}

#[test]
fn empty_state_is_named_default() {
    let mut report = sample_report();
    report.state = String::new();
    assert_eq!(
        report_dir_name(&report).unwrap(),
        "20261208T100000Z-login@default-web"
    );
}

#[test]
fn folder_has_every_file_and_no_temp_leftovers() {
    let scratch = Scratch::new("files");
    let dir = write(&scratch, &sample_report());
    let mut names: Vec<String> = fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(
        names,
        [
            "capture.json",
            "capture.png",
            "heatmap.png",
            "inputs.json",
            "mockup.png",
            "overlay.png",
            "report.html",
            "report.json",
            "report.md",
            "side-by-side.png",
        ]
    );
    for png in [
        "capture.png",
        "heatmap.png",
        "mockup.png",
        "overlay.png",
        "side-by-side.png",
    ] {
        let decoded = decode_png(&fs::read(dir.join(png)).unwrap()).unwrap();
        assert_eq!((decoded.width, decoded.height), (4, 3));
    }
    assert_eq!(
        read(&dir, "capture.json"),
        "{\"schema\":\"protodactyl.capture/1\"}\n"
    );
}

#[test]
fn inputs_json_records_provenance() {
    let scratch = Scratch::new("inputs");
    let dir = write(&scratch, &sample_report());
    let value: Value = serde_json::from_str(&read(&dir, "inputs.json")).unwrap();
    assert_eq!(value["adapter"]["name"], "protodactyl-web");
    assert_eq!(value["adapter"]["version"], "0.3.0");
    assert_eq!(value["mockupRev"], "rev-mockup");
    assert_eq!(value["projectRev"], "rev-project");
    assert_eq!(value["captureDir"], "capture");
    assert!(
        value["files"]
            .as_array()
            .unwrap()
            .contains(&json!("capture.json"))
    );
}

#[test]
fn report_json_is_canonical_and_complete() {
    let scratch = Scratch::new("json");
    let dir = write(&scratch, &sample_report());
    let text = read(&dir, "report.json");
    let value: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(value["schema"], "protodactyl.report/1");
    assert_eq!(value["created"], CREATED);
    assert_eq!(value["findings"][2]["tokenExpected"], "color.text");
    assert_eq!(value["findings"][2]["tokenActual"], Value::Null);
    assert_eq!(value["findings"][3]["kind"], "missing");
    assert_eq!(value["findings"][3]["severity"], "info");
    assert!(text.ends_with('\n'));
}

#[test]
fn markdown_matches_golden() {
    let scratch = Scratch::new("golden");
    let dir = write(&scratch, &sample_report());
    let actual = read(&dir, "report.md");
    let golden = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/expected/report.md");
    if std::env::var("BLESS").as_deref() == Ok("1") {
        fs::write(&golden, &actual).unwrap();
    }
    let expected = fs::read_to_string(&golden).unwrap().replace("\r\n", "\n");
    assert_eq!(actual, expected);
}

#[test]
fn markdown_groups_info_apart_from_real_missing() {
    let scratch = Scratch::new("groups");
    let dir = write(&scratch, &sample_report());
    let md = read(&dir, "report.md");
    let errors = md.find("## Errors").unwrap();
    let infos = md.find("## Info").unwrap();
    let banner = md.find("| error | missing | banner").unwrap();
    let cta = md.find("| info | missing | cta").unwrap();
    assert!(errors < banner && banner < infos && infos < cta);
}

#[test]
fn markdown_and_html_escape_user_text() {
    let scratch = Scratch::new("escape");
    let mut report = sample_report();
    report.findings[0].node = Some("<script>alert(1)</script>".to_string());
    report.findings[0].expected = json!("<script>alert(2)</script>");
    report.findings[0].hint = "a|b <img src=x onerror=alert(3)>".to_string();
    report.notes = vec!["<script>alert(4)</script>".to_string()];
    let dir = write(&scratch, &report);
    let html = read(&dir, "report.html");
    assert!(!html.contains("alert(1)</script>"));
    assert!(!html.contains("<script>alert"));
    assert!(!html.contains("<img src=x"));
    assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
    let md = read(&dir, "report.md");
    assert!(!md.contains("<script>"));
    assert!(!md.contains("<img"));
    assert!(md.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
    assert!(md.contains("a\\|b"));
}

#[test]
fn html_has_no_external_urls() {
    let scratch = Scratch::new("html");
    let dir = write(&scratch, &sample_report());
    let html = read(&dir, "report.html");
    for banned in [
        "http:",
        "https:",
        "//",
        "url(",
        "@import",
        "<link",
        "@font-face",
    ] {
        assert!(!html.contains(banned), "found {banned}");
    }
    for local in [
        "side-by-side.png",
        "capture.png",
        "mockup.png",
        "heatmap.png",
    ] {
        assert!(
            html.contains(&format!("src=\"{local}\"")),
            "missing {local}"
        );
    }
    for color in [
        "#0A0A0A", "#111111", "#EDEDED", "#F26B6B", "#E8B04B", "#6BA4F2",
    ] {
        assert!(html.contains(color), "missing {color}");
    }
    assert!(html.contains("type=\"range\""));
    assert!(!html.contains("<!--"));
}

#[test]
fn html_colours_findings_by_severity_and_groups_them() {
    let scratch = Scratch::new("html-groups");
    let dir = write(&scratch, &sample_report());
    let html = read(&dir, "report.html");
    assert!(html.contains("class=\"finding error\""));
    assert!(html.contains("class=\"finding warn\""));
    assert!(html.contains("class=\"finding info\""));
    let errors = html.find("<h3>Errors").unwrap();
    let info = html.find("<h3>Info").unwrap();
    assert!(errors < info);
}

#[test]
fn structural_capture_without_images_still_writes() {
    let scratch = Scratch::new("structural");
    let mut inputs = inputs(&scratch);
    inputs.capture = None;
    let dir = write_report(&scratch.path("design"), &sample_report(), None, &inputs).unwrap();
    assert!(dir.join("mockup.png").exists());
    assert!(!dir.join("capture.png").exists());
    assert!(!dir.join("heatmap.png").exists());
    let html = read(&dir, "report.html");
    assert!(!html.contains("capture.png"));
    assert!(!html.contains("<script>"));
    let md = read(&dir, "report.md");
    assert!(!md.contains("capture.png"));
}

#[test]
fn missing_capture_json_is_an_error() {
    let scratch = Scratch::new("no-capture");
    let mut inputs = inputs(&scratch);
    inputs.capture_dir = scratch.path("nowhere");
    assert!(write_report(&scratch.path("design"), &sample_report(), None, &inputs).is_err());
}

#[test]
fn output_is_byte_identical_for_the_same_input() {
    let a = Scratch::new("determinism-a");
    let b = Scratch::new("determinism-b");
    let dir_a = write(&a, &sample_report());
    let dir_b = write(&b, &sample_report());
    for name in [
        "report.json",
        "report.md",
        "report.html",
        "inputs.json",
        "capture.json",
        "mockup.png",
        "capture.png",
        "side-by-side.png",
        "overlay.png",
        "heatmap.png",
    ] {
        assert_eq!(
            fs::read(dir_a.join(name)).unwrap(),
            fs::read(dir_b.join(name)).unwrap(),
            "{name}"
        );
    }
    let again = write(&a, &sample_report());
    assert_eq!(again, dir_a);
    assert_eq!(
        fs::read(dir_a.join("report.json")).unwrap(),
        fs::read(dir_b.join("report.json")).unwrap()
    );
}

#[test]
fn summary_lists_every_report() {
    let scratch = Scratch::new("summary");
    let design = scratch.path("design");
    let first = sample_report();
    let mut second = sample_report();
    second.screen = "home".to_string();
    second.state = "loading".to_string();
    second.summary.errors = 0;
    second.summary.warnings = 0;
    second.summary.pass = true;
    second.summary.match_rate = 1.0;
    let dir_first = write_report(&design, &first, Some(images()), &inputs(&scratch)).unwrap();
    let dir_second = write_report(&design, &second, Some(images()), &inputs(&scratch)).unwrap();
    let dir = write_summary(
        &design,
        &[(first, dir_first.clone()), (second, dir_second.clone())],
    )
    .unwrap();
    assert_eq!(
        dir.file_name().unwrap().to_string_lossy(),
        "20261208T100000Z-all-web"
    );
    let value: Value = serde_json::from_str(&read(&dir, "summary.json")).unwrap();
    assert_eq!(value["total"], 2);
    assert_eq!(value["failed"], 1);
    assert_eq!(value["pass"], false);
    let rows = value["reports"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["screen"], "home");
    assert_eq!(rows[0]["state"], "loading");
    assert_eq!(rows[1]["screen"], "login");
    assert_eq!(
        rows[1]["report"],
        format!(
            "../{}/report.json",
            dir_first.file_name().unwrap().to_string_lossy()
        )
    );
    let md = read(&dir, "summary.md");
    assert!(md.starts_with("FAIL · 2 reports · 1 failed"));
    assert!(md.contains("| home | loading | PASS | 0 | 0 | 100% |"));
    assert!(md.contains("| login | default | FAIL | 2 | 1 | 92% |"));
    assert!(
        md.contains(
            &dir_second
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned()
        )
    );
}

#[test]
fn summary_of_nothing_is_an_error() {
    let scratch = Scratch::new("summary-empty");
    assert!(write_summary(&scratch.path("design"), &[]).is_err());
}

#[test]
fn capture_dir_inside_design_is_recorded_relative() {
    let scratch = Scratch::new("inputs-inside");
    let design = scratch.path("design");
    let capture_dir = design.join("captures").join("login");
    fs::create_dir_all(&capture_dir).unwrap();
    fs::write(
        capture_dir.join("capture.json"),
        b"{}
",
    )
    .unwrap();
    let mut inputs = inputs(&scratch);
    inputs.capture_dir = capture_dir;
    let dir = write_report(&design, &sample_report(), None, &inputs).unwrap();
    let value: Value = serde_json::from_str(&read(&dir, "inputs.json")).unwrap();
    assert_eq!(value["captureDir"], "captures/login");
    let text = read(&dir, "inputs.json");
    let root = scratch.0.to_string_lossy().replace("\\", "/");
    assert!(!text.contains(root.as_str()));
}

#[test]
fn structural_rerun_leaves_no_stale_images() {
    let scratch = Scratch::new("stale");
    let first = write(&scratch, &sample_report());
    assert!(first.join("heatmap.png").exists());
    let mut structural = inputs(&scratch);
    structural.capture = None;
    let second =
        write_report(&scratch.path("design"), &sample_report(), None, &structural).unwrap();
    assert_eq!(first, second);
    for gone in [
        "capture.png",
        "side-by-side.png",
        "overlay.png",
        "heatmap.png",
    ] {
        assert!(!second.join(gone).exists(), "{gone} is stale");
    }
    let leftovers: Vec<String> = fs::read_dir(second.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(leftovers, ["20261208T100000Z-login@default-web"]);
}

#[test]
fn header_fields_are_escaped_in_both_formats() {
    let scratch = Scratch::new("header-escape");
    let mut report = sample_report();
    report.screen = "<b>screen</b>".to_string();
    report.state = "<i>state</i>".to_string();
    report.device = "<u>device</u>".to_string();
    report.mode = Some("<s>mode</s>".to_string());
    let dir = write(&scratch, &report);
    let html = read(&dir, "report.html");
    let md = read(&dir, "report.md");
    for raw in ["<b>", "<i>", "<u>", "<s>"] {
        assert!(!html.contains(raw), "html {raw}");
        assert!(!md.contains(raw), "md {raw}");
    }
    for escaped in [
        "&lt;b&gt;screen&lt;/b&gt;",
        "&lt;i&gt;state&lt;/i&gt;",
        "&lt;u&gt;device&lt;/u&gt;",
        "&lt;s&gt;mode&lt;/s&gt;",
    ] {
        assert!(html.contains(escaped), "html {escaped}");
        assert!(md.contains(escaped), "md {escaped}");
    }
}

#[test]
fn created_must_be_rfc3339_utc_seconds() {
    let scratch = Scratch::new("created");
    for bad in [
        "2026-12-08T10:00:00.5Z",
        "2026-12-08T10:00:00+01:00",
        "2026-12-08 10:00:00Z",
        "../../x",
        "",
    ] {
        let mut report = sample_report();
        report.created = bad.to_string();
        assert!(report_dir_name(&report).is_err(), "{bad}");
        assert!(
            write_report(&scratch.path("design"), &report, None, &inputs(&scratch)).is_err(),
            "{bad}"
        );
    }
}

#[test]
fn summary_rejects_mixed_targets() {
    let scratch = Scratch::new("mixed");
    let design = scratch.path("design");
    let first = sample_report();
    let mut second = sample_report();
    second.target = Target::Rn;
    let a = write_report(&design, &first, None, &inputs(&scratch)).unwrap();
    let b = write_report(&design, &second, None, &inputs(&scratch)).unwrap();
    assert!(write_summary(&design, &[(first, a), (second, b)]).is_err());
}

#[test]
fn summary_links_are_url_escaped() {
    let scratch = Scratch::new("summary-escape");
    let design = scratch.path("design");
    let report = sample_report();
    let dir = write_summary(&design, &[(report, PathBuf::from("some dir/a b(1)"))]).unwrap();
    let md = read(&dir, "summary.md");
    assert!(md.contains("(../a%20b%281%29/report.md)"), "{md}");
}

#[test]
fn markdown_notes_keep_backticks_as_written() {
    let scratch = Scratch::new("backticks");
    let mut report = sample_report();
    report.notes =
        vec!["resolved with zero insets because the capture carries no `safeArea`".to_string()];
    let dir = write(&scratch, &report);
    let md = read(&dir, "report.md");
    assert!(md.contains("no `safeArea`"), "{md}");
}
