mod common;

use std::path::Path;

use common::{copy_fixture, fixture_path, json_out, protodactyl};
use protodactyl_model::{Capture, DiskAssets, Project, ScreenRef};
use protodactyl_render::{RenderOptions, Rendered, encode_png, render_screen};
use serde_json::{Value, json};

const DENSITY: f64 = 2.625;
const NOW: &str = "2026-12-11T10:20:30.987+02:00";
const STAMP: &str = "20261211T082030Z";

fn text_of(node: &protodactyl_model::ResolvedNode, id: &str) -> Option<String> {
    if node.id == id {
        return node.text.clone();
    }
    node.children.iter().find_map(|c| text_of(c, id))
}

fn capture_value(rendered: &Rendered, shift: Option<(&str, f64)>) -> Value {
    let elements: Vec<Value> = rendered
        .layout
        .walk()
        .map(|b| {
            let dx = match shift {
                Some((id, dx)) if id == b.id => dx,
                _ => 0.0,
            };
            json!({
                "id": b.id,
                "nativeType": "div",
                "role": "none",
                "bounds": [b.x + dx, b.y, b.w, b.h],
                "text": text_of(&rendered.resolved.root, &b.id),
                "styleSource": "exact",
                "children": []
            })
        })
        .collect();
    json!({
        "schema": "protodactyl.capture/1",
        "source": "web",
        "adapter": {"name": "protodactyl-web", "version": "0.1.0"},
        "screen": "login",
        "state": "default",
        "device": "pixel-8",
        "viewport": {"width": 412.0, "height": 915.0, "density": DENSITY},
        "image": "capture.png",
        "systemUi": "excluded",
        "elements": elements
    })
}

const SOLID_COLORS: [(&str, &str); 4] = [
    ("root", "#FFFFFF"),
    ("header", "#2563EB"),
    ("button", "#0F172A"),
    ("card", "#2563EB"),
];

fn solid_page(
    rendered: &Rendered,
    offset: Option<(&str, f64)>,
    margin: Option<(&str, f64)>,
) -> String {
    let mut body = String::new();
    for b in rendered.layout.walk().filter(|b| b.id != "root") {
        let color = SOLID_COLORS.iter().find(|(id, _)| *id == b.id).unwrap().1;
        let shift = match offset {
            Some((id, dx)) if id == b.id => format!("position:relative;left:{dx}px;"),
            _ => String::new(),
        };
        let shift = match margin {
            Some((id, dy)) if id == b.id => format!("{shift}margin-top:{dy}px;"),
            _ => shift,
        };
        body.push_str(&format!(
            "<div data-mock-id=\"{}\" style=\"{shift}flex:none;width:{}px;height:{}px;background:{color}\"></div>\n",
            b.id, b.w, b.h
        ));
    }
    format!(
        "<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<style>\nhtml, body {{ margin: 0; padding: 0; }}\n#root {{ box-sizing: border-box; display: flex; flex-direction: column; align-items: flex-start; gap: 16px; padding: 24px; width: {}px; height: {}px; overflow: hidden; background: {}; }}\n</style>\n</head>\n<body>\n<div id=\"root\" data-mock-id=\"root\">\n{body}</div>\n</body>\n</html>\n",
        rendered.layout.width, rendered.layout.height, SOLID_COLORS[0].1
    )
}

fn render_screen_at(root: &Path, screen: &str) -> Rendered {
    let project = Project::load(root).unwrap();
    let assets = DiskAssets::new(root.join("design"));
    let opts = RenderOptions {
        scale: DENSITY,
        frame: false,
        ..RenderOptions::default()
    };
    render_screen(
        &project,
        &ScreenRef::parse(screen).unwrap(),
        None,
        None,
        &assets,
        &opts,
    )
    .unwrap()
}

#[test]
fn bless_fixtures() {
    if std::env::var("BLESS").as_deref() != Ok("1") {
        return;
    }
    let root = fixture_path("compare");
    let rendered = render_screen_at(&root, "login");
    let png = encode_png(&rendered.image);
    for (name, shift) in [("clean", None), ("shifted", Some(("card", 8.0)))] {
        let dir = root.join("captures").join(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("capture.png"), &png).unwrap();
        let capture: Capture = serde_json::from_value(capture_value(&rendered, shift)).unwrap();
        capture.write(&dir.join("capture.json")).unwrap();
    }
    let solid = render_screen_at(&root, "solid");
    let pages = root.join("pages");
    std::fs::create_dir_all(&pages).unwrap();
    std::fs::write(pages.join("clean.html"), solid_page(&solid, None, None)).unwrap();
    std::fs::write(
        pages.join("offset.html"),
        solid_page(&solid, Some(("button", 12.0)), None),
    )
    .unwrap();
    std::fs::write(
        pages.join("offset-y.html"),
        solid_page(&solid, None, Some(("button", 12.0))),
    )
    .unwrap();
}

#[test]
fn fixtures_match_a_fresh_render() {
    let root = fixture_path("compare");
    let project = Project::load(&root).unwrap();
    let assets = DiskAssets::new(root.join("design"));
    let opts = RenderOptions {
        scale: DENSITY,
        frame: false,
        ..RenderOptions::default()
    };
    let rendered = render_screen(
        &project,
        &ScreenRef::parse("login").unwrap(),
        None,
        None,
        &assets,
        &opts,
    )
    .unwrap();
    let on_disk = protodactyl_render::decode_png(
        &std::fs::read(root.join("captures/clean/capture.png")).unwrap(),
    )
    .unwrap();
    assert!(
        (on_disk.width, on_disk.height) == (rendered.image.width, rendered.image.height)
            && on_disk.rgba == rendered.image.rgba,
        "capture.png is stale: run BLESS=1 cargo test -p protodactyl-cli --locked --test cli_compare bless_fixtures"
    );
}

fn compare(dir: &Path, extra: &[&str]) -> (std::process::Output, Value) {
    let mut args = vec!["compare", "--json"];
    args.extend_from_slice(extra);
    let output = protodactyl(dir)
        .env("PROTODACTYL_NOW", NOW)
        .args(&args)
        .output()
        .unwrap();
    let value = json_out(&output);
    (output, value)
}

#[test]
fn compare_with_given_capture_dir() {
    let d = copy_fixture("compare");
    let (output, v) = compare(
        d.path(),
        &["login", "--target", "web", "--capture", "captures/shifted"],
    );
    assert_eq!(output.status.code(), Some(3), "{v}");
    assert_eq!(v["ok"], true);
    assert!(v["data"]["summary"]["errors"].as_u64().unwrap() > 0);
    assert_eq!(v["data"]["summary"]["pass"], false);
    assert!(!v["data"]["findings"].as_array().unwrap().is_empty());
    let label = v["data"]["report"].as_str().unwrap();
    assert_eq!(
        label,
        format!("design/.protodactyl/reports/{STAMP}-login@default-web")
    );
    let folder = d.path().join(label);
    assert!(folder.is_dir());
    let md = std::fs::read_to_string(folder.join("report.md")).unwrap();
    assert!(md.starts_with("FAIL"), "{md}");
    assert!(folder.join("report.html").is_file());
    let report: Value =
        serde_json::from_slice(&std::fs::read(folder.join("report.json")).unwrap()).unwrap();
    assert_eq!(report["created"], "2026-12-11T08:20:30Z");
}

#[test]
fn clean_capture_exits_0() {
    let d = copy_fixture("compare");
    let (output, v) = compare(
        d.path(),
        &["login", "--target", "web", "--capture", "captures/clean"],
    );
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_eq!(v["ok"], true);
    assert_eq!(v["data"]["summary"]["pass"], true);
    assert_eq!(v["data"]["summary"]["errors"], 0);
}

#[test]
fn an_unresolved_photo_request_reaches_the_compare_warnings() {
    let d = copy_fixture("compare");
    let path = d.path().join("design/screens/login.json");
    let mut login: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let args = ["login", "--target", "web", "--capture", "captures/clean"];
    let photo = |src: &str| {
        json!({
            "id": "shot", "type": "image", "src": src, "size": {"w": 40, "h": 40},
            "position": {"x": 0, "y": 0, "absolute": true}
        })
    };
    let (_, clean) = compare(d.path(), &args);
    assert_eq!(clean["warnings"], json!([]), "{clean}");
    let children = login["root"]["children"].as_array_mut().unwrap();
    children.push(photo("photo:ramen"));
    std::fs::write(&path, login.to_string()).unwrap();
    let (_, v) = compare(d.path(), &args);
    let found = v["warnings"].as_array().unwrap();
    assert_eq!(found.len(), 1, "{v}");
    assert_eq!(found[0]["code"], "UNKNOWN_PHOTO");
    assert_eq!(found[0]["severity"], "warning");
    assert_eq!(found[0]["file"], "screens/login.json");
    let message = found[0]["message"].as_str().unwrap();
    assert!(
        message.starts_with("UNKNOWN_PHOTO at login/shot: "),
        "{message}"
    );
    *login["root"]["children"]
        .as_array_mut()
        .unwrap()
        .last_mut()
        .unwrap() = photo("photo:food/ramen");
    std::fs::write(&path, login.to_string()).unwrap();
    let (_, v) = compare(d.path(), &args);
    assert_eq!(v["warnings"], json!([]), "{v}");
}

#[test]
fn human_formats_print_report_or_path() {
    let d = copy_fixture("compare");
    let base = [
        "compare",
        "login",
        "--target",
        "web",
        "--capture",
        "captures/clean",
    ];
    let md = protodactyl(d.path())
        .env("PROTODACTYL_NOW", NOW)
        .args(base)
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&md.stdout).starts_with("PASS"));
    let json = protodactyl(d.path())
        .env("PROTODACTYL_NOW", NOW)
        .args(base)
        .args(["--format", "json"])
        .output()
        .unwrap();
    let report: Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(report["schema"], "protodactyl.report/1");
    let html = protodactyl(d.path())
        .env("PROTODACTYL_NOW", NOW)
        .args(base)
        .args(["--format", "html"])
        .output()
        .unwrap();
    assert!(
        String::from_utf8_lossy(&html.stdout)
            .trim()
            .ends_with("report.html")
    );
}

#[test]
fn missing_capture_dir_is_capture_failed() {
    let d = copy_fixture("compare");
    let (output, v) = compare(
        d.path(),
        &["login", "--target", "web", "--capture", "captures/nope"],
    );
    assert_eq!(output.status.code(), Some(4), "{v}");
    assert_eq!(v["error"]["code"], "CAPTURE_FAILED");
}

#[test]
fn missing_capture_png_is_capture_failed() {
    let d = copy_fixture("compare");
    std::fs::remove_file(d.path().join("captures/clean/capture.png")).unwrap();
    let (output, v) = compare(
        d.path(),
        &["login", "--target", "web", "--capture", "captures/clean"],
    );
    assert_eq!(output.status.code(), Some(4), "{v}");
    assert_eq!(v["error"]["code"], "CAPTURE_FAILED");
}

#[test]
fn corrupt_capture_png_is_capture_failed() {
    let d = copy_fixture("compare");
    std::fs::write(d.path().join("captures/clean/capture.png"), b"not a png").unwrap();
    let (output, v) = compare(
        d.path(),
        &["login", "--target", "web", "--capture", "captures/clean"],
    );
    assert_eq!(output.status.code(), Some(4), "{v}");
}

#[test]
fn capture_for_another_screen_is_capture_failed() {
    let d = copy_fixture("compare");
    let (output, v) = compare(
        d.path(),
        &["page", "--target", "web", "--capture", "captures/clean"],
    );
    assert_eq!(output.status.code(), Some(4), "{v}");
    assert!(v["error"]["message"].as_str().unwrap().contains("login"));
}

#[test]
fn system_ui_capture_skips_pixel_diff_with_note() {
    let d = copy_fixture("compare");
    let path = d.path().join("captures/clean/capture.json");
    let text = std::fs::read_to_string(&path)
        .unwrap()
        .replace("\"systemUi\": \"excluded\"", "\"systemUi\": \"included\"");
    assert!(text.contains("included"));
    std::fs::write(&path, text).unwrap();
    let (output, v) = compare(
        d.path(),
        &["login", "--target", "web", "--capture", "captures/clean"],
    );
    assert_eq!(output.status.code(), Some(0), "{v}");
    let folder = d.path().join(v["data"]["report"].as_str().unwrap());
    let report: Value =
        serde_json::from_slice(&std::fs::read(folder.join("report.json")).unwrap()).unwrap();
    let notes = report["notes"].to_string();
    assert!(notes.contains("systemUi"), "{notes}");
    assert!(!folder.join("overlay.png").exists());
}

#[test]
fn invalid_now_is_rejected() {
    let d = copy_fixture("compare");
    let output = protodactyl(d.path())
        .env("PROTODACTYL_NOW", "yesterday")
        .args([
            "compare",
            "login",
            "--target",
            "web",
            "--capture",
            "captures/clean",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(json_out(&output)["error"]["code"], "INVALID_VALUE");
}

#[test]
fn all_rejects_url_and_capture() {
    let d = copy_fixture("compare");
    for flag in [["--url", "http://x/"], ["--capture", "captures/clean"]] {
        let output = protodactyl(d.path())
            .args(["compare", "--all", "--target", "web", "--json"])
            .args(flag)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1), "{flag:?}");
        assert_eq!(json_out(&output)["error"]["code"], "USAGE");
    }
}

#[test]
fn capture_without_url_is_usage() {
    let d = copy_fixture("compare");
    let output = protodactyl(d.path())
        .args(["capture", "web", "login", "--json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let v = json_out(&output);
    assert_eq!(v["error"]["code"], "USAGE");
    assert!(
        v["error"]["hint"]
            .as_str()
            .unwrap()
            .contains("pass --url or run protodactyl scaffold web login --url")
    );
}

#[test]
fn scaffold_web_records_url_and_returns_tagging() {
    let d = copy_fixture("compare");
    let output = protodactyl(d.path())
        .args([
            "scaffold",
            "web",
            "login",
            "--url",
            "http://localhost:3000/login",
            "--json",
        ])
        .output()
        .unwrap();
    let v = json_out(&output);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_eq!(v["data"]["tagging"], "data-mock-id=\"<id>\"");
    let nodes = v["data"]["nodes"].as_array().unwrap();
    assert!(nodes.iter().any(|n| n == "title"));
    let manifest = std::fs::read_to_string(d.path().join("design/protodactyl.json")).unwrap();
    assert!(manifest.contains("\"web\""));
    assert!(manifest.contains("http://localhost:3000/login"));
    let again = protodactyl(d.path())
        .args(["scaffold", "web", "login@x", "--url", "u", "--json"])
        .output()
        .unwrap();
    assert_eq!(again.status.code(), Some(2));
    assert_eq!(json_out(&again)["error"]["code"], "STATE_NOT_FOUND");
}

#[test]
fn scaffold_web_unknown_screen_fails() {
    let d = copy_fixture("compare");
    let output = protodactyl(d.path())
        .args(["scaffold", "web", "nope", "--url", "http://x/", "--json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(json_out(&output)["error"]["code"], "SCREEN_NOT_FOUND");
}

fn make_report(d: &Path, name: &str) {
    let dir = d.join("design/.protodactyl/reports").join(name);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("report.html"), "<html></html>").unwrap();
}

#[test]
fn report_open_no_open_prints_newest() {
    let d = copy_fixture("compare");
    make_report(d.path(), "20261211T080000Z-login@default-web");
    make_report(d.path(), "20261211T090000Z-page@default-web");
    std::fs::create_dir_all(
        d.path()
            .join("design/.protodactyl/reports/20261212T000000Z-all-web"),
    )
    .unwrap();
    let output = protodactyl(d.path())
        .args(["report", "open", "--no-open", "--json"])
        .output()
        .unwrap();
    let v = json_out(&output);
    assert_eq!(output.status.code(), Some(0), "{v}");
    let path = v["data"]["path"].as_str().unwrap().replace('\\', "/");
    assert!(
        path.ends_with("20261211T090000Z-page@default-web/report.html"),
        "{path}"
    );
    let named = protodactyl(d.path())
        .args([
            "report",
            "open",
            "design/.protodactyl/reports/20261211T080000Z-login@default-web",
            "--no-open",
        ])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&named.stdout).replace('\\', "/");
    assert!(
        text.trim()
            .ends_with("20261211T080000Z-login@default-web/report.html"),
        "{text}"
    );
}

#[test]
fn report_open_without_reports_is_an_error() {
    let d = copy_fixture("compare");
    let output = protodactyl(d.path())
        .args(["report", "open", "--no-open", "--json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(json_out(&output)["error"]["code"], "USAGE");
}

fn page_url() -> String {
    let path = fixture_path("../crates/protodactyl-capture/tests/data/page.html");
    let canonical = path.canonicalize().unwrap();
    let text = canonical.to_string_lossy().replace('\\', "/");
    format!(
        "file:///{}",
        text.trim_start_matches("//?/").trim_start_matches('/')
    )
}

#[test]
#[ignore]
fn capture_web_from_file_url() {
    let d = copy_fixture("compare");
    let url = page_url();
    let output = protodactyl(d.path())
        .args(["capture", "web", "page", "--url", &url, "--json"])
        .output()
        .unwrap();
    let v = json_out(&output);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert!(v["data"]["elements"].as_u64().unwrap() >= 3, "{v}");
    let dir = d
        .path()
        .join("design/.protodactyl/captures/web/page@default");
    assert_eq!(
        v["data"]["dir"],
        "design/.protodactyl/captures/web/page@default"
    );
    assert!(dir.join("capture.png").is_file());
    let capture = Capture::load(&dir.join("capture.json")).unwrap();
    assert_eq!(capture.screen, "page");
    assert_eq!(capture.adapter.as_ref().unwrap().name, "protodactyl-web");
    assert!(
        capture
            .elements
            .iter()
            .any(|e| e.id.as_deref() == Some("submit"))
    );
}

fn error_findings(v: &Value) -> Vec<(String, String)> {
    v["data"]["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["severity"] == "error")
        .map(|f| {
            (
                f["kind"].as_str().unwrap().to_string(),
                f["node"].as_str().unwrap_or_default().to_string(),
            )
        })
        .collect()
}

#[test]
#[ignore]
fn edge_clean_page_passes() {
    let d = copy_fixture("compare");
    let scaffold = protodactyl(d.path())
        .args([
            "scaffold",
            "web",
            "solid",
            "--url",
            "pages/clean.html",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(scaffold.status.code(), Some(0));
    let (output, v) = compare(d.path(), &["solid", "--target", "web"]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert_eq!(v["data"]["summary"]["errors"], 0, "{v}");
    assert_eq!(v["data"]["summary"]["matchedById"], 4, "{v}");
    assert_eq!(v["data"]["summary"]["pass"], true);
}

#[test]
#[ignore]
fn edge_offset_page_reports_exact_errors() {
    let d = copy_fixture("compare");
    let (output, v) = compare(
        d.path(),
        &["solid", "--target", "web", "--url", "pages/offset.html"],
    );
    assert_eq!(output.status.code(), Some(3), "{v}");
    assert_eq!(v["ok"], true);
    assert_eq!(
        error_findings(&v),
        vec![("position".to_string(), "button".to_string())],
        "{v}"
    );
}

#[test]
#[ignore]
fn edge_vertical_offset_page_exits_3() {
    let d = copy_fixture("compare");
    let (output, v) = compare(
        d.path(),
        &["solid", "--target", "web", "--url", "pages/offset-y.html"],
    );
    assert_eq!(output.status.code(), Some(3), "{v}");
    assert_eq!(v["data"]["summary"]["pass"], false, "{v}");
    assert_eq!(
        error_findings(&v),
        vec![("spacing".to_string(), "button".to_string())],
        "{v}"
    );
}

fn set_web_urls(dir: &Path, pairs: &[(&str, &str)]) {
    let path = dir.join("design/protodactyl.json");
    let mut manifest: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let web: serde_json::Map<String, Value> = pairs
        .iter()
        .map(|(k, v)| (k.to_string(), Value::String(v.to_string())))
        .collect();
    manifest["capture"] = json!({"web": web});
    std::fs::write(&path, serde_json::to_vec_pretty(&manifest).unwrap()).unwrap();
}

#[test]
#[ignore]
fn edge_all_continues_past_a_failing_screen() {
    let d = copy_fixture("compare");
    set_web_urls(
        d.path(),
        &[
            ("solid", "pages/clean.html"),
            ("page", "pages/offset.html"),
            ("login", "pages/missing.html"),
        ],
    );
    let (output, v) = compare(d.path(), &["--all", "--target", "web"]);
    assert_eq!(output.status.code(), Some(4), "{v}");
    assert_eq!(v["ok"], true);
    assert_eq!(v["data"]["summary"]["screens"], 3);
    assert_eq!(v["data"]["summary"]["reported"], 2);
    assert_eq!(v["data"]["summary"]["errored"], 1);
    let rows = v["data"]["reports"].as_array().unwrap();
    let status = |screen: &str| {
        rows.iter()
            .find(|r| r["screen"] == screen)
            .map(|r| r["status"].as_str().unwrap().to_string())
            .unwrap()
    };
    assert_eq!(status("solid"), "ok");
    assert_eq!(status("page"), "ok");
    assert_eq!(status("login"), "error");
    let failed = rows.iter().find(|r| r["screen"] == "login").unwrap();
    assert_eq!(failed["error"]["code"], "CAPTURE_FAILED");
    let reports = d.path().join("design/.protodactyl/reports");
    let folders: Vec<String> = std::fs::read_dir(&reports)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        folders
            .iter()
            .filter(|n| n.contains("@default-web"))
            .count(),
        2,
        "{folders:?}"
    );
    let summary = folders.iter().find(|n| n.ends_with("-all-web")).unwrap();
    let value: Value =
        serde_json::from_slice(&std::fs::read(reports.join(summary).join("summary.json")).unwrap())
            .unwrap();
    let rows = value["reports"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows.iter().filter(|r| r["status"] == "error").count(), 1);
}

#[test]
fn all_with_no_runnable_screen_returns_the_first_error() {
    let d = copy_fixture("compare");
    let output = protodactyl(d.path())
        .env("PROTODACTYL_BROWSER", "Z:/nowhere/browser.exe")
        .args(["compare", "--all", "--target", "web", "--json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let v = json_out(&output);
    assert_eq!(v["ok"], false);
    assert_eq!(v["error"]["code"], "USAGE");
    assert!(
        v["error"]["message"]
            .as_str()
            .unwrap()
            .contains("no page URL"),
        "{v}"
    );
}

fn device_fixture(edit: impl Fn(&mut Value)) -> tempfile::TempDir {
    let d = copy_fixture("compare");
    let path = d.path().join("captures/clean/capture.json");
    let mut capture: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    capture["source"] = json!("device");
    capture["systemUi"] = json!("cropped");
    capture["viewport"]["safeArea"] = json!([24, 0, 48, 0]);
    capture["deviceInfo"] = json!({"fontScale": 1.0, "nightMode": false});
    edit(&mut capture);
    std::fs::write(&path, serde_json::to_vec_pretty(&capture).unwrap()).unwrap();
    d
}

fn device_report(d: &Path, extra: &[&str]) -> (std::process::Output, Value, std::path::PathBuf) {
    let mut args = vec!["login", "--target", "web", "--capture", "captures/clean"];
    args.extend_from_slice(extra);
    let (output, v) = compare(d, &args);
    let folder = d.join(v["data"]["report"].as_str().unwrap_or("none"));
    (output, v, folder)
}

fn notes_of(v: &Value) -> Vec<String> {
    v["data"]["notes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n.as_str().unwrap().to_string())
        .collect()
}

fn make_sampled(capture: &mut Value) {
    fn walk(elements: &mut Value) {
        for element in elements.as_array_mut().unwrap() {
            element["styleSource"] = json!("none");
            walk(&mut element["children"]);
        }
    }
    walk(&mut capture["elements"]);
}

#[test]
fn cropped_capture_keeps_pixel_diff() {
    let d = device_fixture(|_| {});
    let (output, v, folder) = device_report(d.path(), &[]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    let notes = notes_of(&v);
    assert!(
        notes.iter().all(|n| !n.contains("pixel diff skipped")),
        "{notes:#?}"
    );
    assert!(
        notes.contains(&"font sizes are not checked on device captures".to_string()),
        "{notes:#?}"
    );
    let report: Value =
        serde_json::from_slice(&std::fs::read(folder.join("report.json")).unwrap()).unwrap();
    assert_eq!(report["summary"]["pass"], true, "{report}");

    let changed = device_fixture(|_| {});
    let png = changed.path().join("captures/clean/capture.png");
    let mut image = protodactyl_render::decode_png(&std::fs::read(&png).unwrap()).unwrap();
    let width = image.width as usize;
    for y in 500..700 {
        for x in 100..300 {
            let i = (y * width + x) * 4;
            image.rgba[i..i + 4].copy_from_slice(&[220, 20, 20, 255]);
        }
    }
    std::fs::write(&png, encode_png(&image)).unwrap();
    let (output, v, _) = device_report(changed.path(), &[]);
    assert_eq!(output.status.code(), Some(0), "{v}");
    assert!(
        v["data"]["findings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["kind"] == "visual"),
        "{v}"
    );
}

#[test]
fn compare_device_reports_with_sampling_note() {
    let d = device_fixture(make_sampled);
    let (_, v, _) = device_report(d.path(), &[]);
    let notes = notes_of(&v);
    assert!(
        notes.iter().any(|n| n.contains("sampled from pixels")),
        "{notes:#?}"
    );
}

fn pin_screen(d: &Path, mode: Option<&str>) {
    let path = d.join("design/screens/login.json");
    let mut screen: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    match mode {
        Some(mode) => screen["mode"] = json!(mode),
        None => {
            screen.as_object_mut().unwrap().remove("mode");
        }
    }
    std::fs::write(&path, serde_json::to_vec_pretty(&screen).unwrap()).unwrap();
}

fn set_modes(d: &Path, modes: &[&str]) {
    let path = d.join("design/tokens.json");
    let mut value: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    value["$modes"] = json!(modes);
    std::fs::write(&path, serde_json::to_vec_pretty(&value).unwrap()).unwrap();
}

fn mode_of(folder: &Path) -> Value {
    let report: Value =
        serde_json::from_slice(&std::fs::read(folder.join("report.json")).unwrap()).unwrap();
    report["mode"].clone()
}

fn night(c: &mut Value) {
    c["deviceInfo"]["nightMode"] = json!(true);
}

const NIGHT_PIN_NOTE: &str =
    "the phone is in night mode but screen login is pinned to light; compared in light";

#[test]
fn mode_precedence_1_the_user_flag_beats_pin_and_night_mode() {
    let d = device_fixture(night);
    pin_screen(d.path(), Some("light"));
    let (_, v, folder) = device_report(d.path(), &["--mode", "dark"]);
    assert_eq!(mode_of(&folder), "dark", "{v}");
    assert!(notes_of(&v).iter().all(|n| !n.contains("night mode")));
    let other = device_fixture(night);
    let (_, v, folder) = device_report(other.path(), &["--mode", "light"]);
    assert_eq!(mode_of(&folder), "light", "{v}");
}

#[test]
fn mode_precedence_2_a_pinned_screen_beats_night_mode() {
    let d = device_fixture(night);
    pin_screen(d.path(), Some("light"));
    let (_, v, folder) = device_report(d.path(), &[]);
    assert_eq!(mode_of(&folder), "light", "{v}");
    let notes = notes_of(&v);
    assert!(notes.contains(&NIGHT_PIN_NOTE.to_string()), "{notes:#?}");
    assert!(
        notes.iter().all(|n| !n.contains("rendered in dark mode")),
        "{notes:#?}"
    );

    let d = device_fixture(night);
    pin_screen(d.path(), Some("dark"));
    let (_, v, folder) = device_report(d.path(), &[]);
    assert_eq!(mode_of(&folder), "dark", "{v}");
    assert!(notes_of(&v).iter().all(|n| !n.contains("pinned")));

    let d = device_fixture(|_| {});
    pin_screen(d.path(), Some("dark"));
    let (_, v, folder) = device_report(d.path(), &[]);
    assert_eq!(mode_of(&folder), "dark", "{v}");
    assert!(notes_of(&v).iter().all(|n| !n.contains("night mode")));
}

#[test]
fn mode_precedence_3_night_mode_beats_the_default() {
    let d = device_fixture(night);
    pin_screen(d.path(), None);
    let (_, v, folder) = device_report(d.path(), &[]);
    assert_eq!(mode_of(&folder), "dark", "{v}");
    let notes = notes_of(&v);
    assert!(
        notes
            .iter()
            .any(|n| n.contains("night mode") && n.contains("rendered in dark mode")),
        "{notes:#?}"
    );
}

#[test]
fn mode_precedence_4_the_default_applies_without_a_flag_a_pin_or_night_mode() {
    let d = device_fixture(|_| {});
    pin_screen(d.path(), None);
    set_modes(d.path(), &["dark", "light"]);
    let (_, v, folder) = device_report(d.path(), &[]);
    assert_eq!(mode_of(&folder), "dark", "{v}");
    assert!(notes_of(&v).iter().all(|n| !n.contains("night mode")));

    let d = device_fixture(|_| {});
    pin_screen(d.path(), None);
    let (_, v, folder) = device_report(d.path(), &[]);
    assert_eq!(mode_of(&folder), "light", "{v}");
}

#[test]
fn night_mode_without_a_dark_mode_in_the_project_says_so() {
    let d = device_fixture(night);
    pin_screen(d.path(), None);
    let tokens = d.path().join("design/tokens.json");
    let mut value: Value = serde_json::from_slice(&std::fs::read(&tokens).unwrap()).unwrap();
    value["$modes"] = json!(["light"]);
    fn strip(value: &mut Value) {
        match value {
            Value::Object(map) => {
                map.remove("dark");
                map.values_mut().for_each(strip);
            }
            Value::Array(items) => items.iter_mut().for_each(strip),
            _ => {}
        }
    }
    strip(&mut value);
    std::fs::write(&tokens, serde_json::to_vec_pretty(&value).unwrap()).unwrap();
    let (_, v, folder) = device_report(d.path(), &[]);
    assert_eq!(mode_of(&folder), "light", "{v}");
    let notes = notes_of(&v);
    assert!(
        notes
            .iter()
            .any(|n| n.contains("night mode") && n.contains("no dark mode")),
        "{notes:#?}"
    );
}

#[test]
fn a_device_capture_without_resource_ids_gets_the_target_note() {
    let d = device_fixture(|c| {
        fn drop_ids(elements: &mut Value) {
            for element in elements.as_array_mut().unwrap() {
                element["id"] = Value::Null;
                drop_ids(&mut element["children"]);
            }
        }
        drop_ids(&mut c["elements"]);
    });
    let (_, v) = compare(
        d.path(),
        &[
            "login",
            "--target",
            "compose",
            "--capture",
            "captures/clean",
        ],
    );
    let notes = notes_of(&v);
    assert!(
        notes
            .iter()
            .any(|n| n.starts_with("no element has a resource-id")
                && n.contains("testTagsAsResourceId")),
        "{notes:#?}"
    );
}

fn id_note_with_ids_kept(keep: usize) -> Option<String> {
    let d = device_fixture(|c| {
        let elements = c["elements"].as_array_mut().unwrap();
        for element in elements.iter_mut().skip(keep) {
            element["id"] = Value::Null;
        }
    });
    let (_, v) = compare(
        d.path(),
        &[
            "login",
            "--target",
            "compose",
            "--capture",
            "captures/clean",
        ],
    );
    notes_of(&v).into_iter().find(|n| n.contains("resource-id"))
}

const COMPOSE_FIX: &str = "set `Modifier.semantics { testTagsAsResourceId = true }` on the root so testTag values reach the device dump";

#[test]
fn partial_resource_ids_note_has_the_exact_text_and_the_half_boundary() {
    assert_eq!(
        id_note_with_ids_kept(0).unwrap(),
        format!("no element has a resource-id; {COMPOSE_FIX}")
    );
    assert_eq!(
        id_note_with_ids_kept(1).unwrap(),
        format!("only 1 of 3 tagged elements were found as resource-ids; {COMPOSE_FIX}")
    );
    for keep in 2..=6 {
        assert_eq!(id_note_with_ids_kept(keep), None, "{keep}");
    }
}

#[test]
fn a_device_capture_with_resource_ids_gets_no_such_note() {
    let d = device_fixture(|_| {});
    let (_, v) = compare(
        d.path(),
        &[
            "login",
            "--target",
            "compose",
            "--capture",
            "captures/clean",
        ],
    );
    assert!(notes_of(&v).iter().all(|n| !n.contains("resource-id")));
}

#[test]
fn a_web_capture_never_gets_device_notes() {
    let d = copy_fixture("compare");
    let (_, v) = compare(
        d.path(),
        &[
            "login",
            "--target",
            "compose",
            "--capture",
            "captures/clean",
        ],
    );
    let notes = notes_of(&v);
    assert!(
        notes.iter().all(|n| !n.contains("resource-id")
            && !n.contains("night mode")
            && !n.contains("device captures")),
        "{notes:#?}"
    );
}
