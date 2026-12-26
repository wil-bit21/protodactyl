mod common;

use std::path::Path;

use common::{copy_fixture, json_out, protodactyl};
use protodactyl_model::{DiskAssets, Project, ScreenRef};
use protodactyl_render::{RenderOptions, encode_png, render_screen};
use serde_json::{Value, json};

const DENSITY: f64 = 2.625;
const NOW: &str = "2026-12-11T10:20:30.987+02:00";

fn element(
    id: &str,
    bounds: [f64; 4],
    style: Value,
    text: Option<&str>,
    kids: Vec<Value>,
) -> Value {
    json!({
        "id": id,
        "nativeType": if text.is_some() { "p" } else { "div" },
        "role": "none",
        "bounds": bounds,
        "text": text,
        "style": style,
        "styleSource": "exact",
        "children": kids
    })
}

fn text_style(size: f64, line: f64) -> Value {
    json!({
        "color": "#0F172A", "fontSize": size, "fontWeight": 400,
        "fontFamily": "Inter", "lineHeight": line
    })
}

fn label(id: &str, bounds: [f64; 4], text: &str) -> Value {
    element(id, bounds, text_style(14.0, 20.0), Some(text), vec![])
}

fn capture_of(root: Value) -> Value {
    json!({
        "schema": "protodactyl.capture/1",
        "source": "web",
        "adapter": {"name": "protodactyl-web", "version": "0.1.0"},
        "screen": "fit",
        "state": "default",
        "device": "pixel-8",
        "viewport": {"width": 412.0, "height": 915.0, "density": DENSITY},
        "image": "capture.png",
        "systemUi": "excluded",
        "elements": [root]
    })
}

fn long_list() -> Value {
    list_of(100, 9.0, 8.0, text_style(6.0, 8.0))
}

fn list_of(count: usize, step: f64, text_height: f64, style: Value) -> Value {
    let rows: Vec<Value> = (0..count)
        .map(|i| {
            let y = step * i as f64;
            element(
                &format!("row-{i}"),
                [0.0, y, 412.0, step],
                json!({"padding": [0, 4, 0, 4]}),
                None,
                vec![element(
                    &format!("row-{i}-t"),
                    [4.0, y, 40.0, text_height],
                    style.clone(),
                    Some("Item"),
                    vec![],
                )],
            )
        })
        .collect();
    let list = element(
        "list",
        [0.0, 0.0, 412.0, step * count as f64],
        json!({"padding": [0, 0, 0, 0]}),
        None,
        rows,
    );
    element(
        "root",
        [0.0, 0.0, 412.0, 915.0],
        json!({"background": "#FFFFFF", "padding": [0, 0, 0, 0]}),
        None,
        vec![list],
    )
}

fn shell() -> Value {
    let side = element(
        "sidebar",
        [0.0, 0.0, 248.0, 915.0],
        json!({"background": "#0F172A", "padding": [24, 16, 24, 16]}),
        None,
        vec![
            label("brand", [16.0, 24.0, 216.0, 20.0], "Acme"),
            label("nav", [16.0, 48.0, 216.0, 20.0], "Orders"),
        ],
    );
    let card = element(
        "card",
        [264.0, 16.0, 120.0, 88.0],
        json!({"background": "#E2E8F0", "padding": [20, 20, 20, 20]}),
        None,
        vec![
            label("label", [284.0, 36.0, 80.0, 20.0], "Revenue"),
            label("value", [284.0, 64.0, 80.0, 20.0], "$48,210"),
        ],
    );
    let main = element(
        "main",
        [248.0, 0.0, 164.0, 915.0],
        json!({"padding": [16, 16, 16, 16]}),
        None,
        vec![card],
    );
    element(
        "root",
        [0.0, 0.0, 412.0, 915.0],
        json!({"background": "#FFFFFF", "padding": [0, 0, 0, 0]}),
        None,
        vec![side, main],
    )
}

fn render_png(root: &Path, screen: &str) -> Vec<u8> {
    let project = Project::load(root).unwrap();
    let assets = DiskAssets::new(root.join("design"));
    let opts = RenderOptions {
        scale: DENSITY,
        frame: false,
        ..RenderOptions::default()
    };
    let rendered = render_screen(
        &project,
        &ScreenRef::parse(screen).unwrap(),
        None,
        None,
        &assets,
        &opts,
    )
    .unwrap();
    encode_png(&rendered.image)
}

fn run(dir: &Path, args: &[&str]) -> (std::process::Output, Value) {
    let output = protodactyl(dir)
        .env("PROTODACTYL_NOW", NOW)
        .args(args)
        .output()
        .unwrap();
    let value = json_out(&output);
    (output, value)
}

fn form() -> Value {
    let card = |id: &str, x: f64| {
        element(
            id,
            [x, 16.0, 120.0, 88.0],
            json!({"background": "#E2E8F0", "padding": [20, 20, 20, 20]}),
            None,
            vec![
                label(
                    &format!("{id}-label"),
                    [x + 20.0, 36.0, 80.0, 20.0],
                    "Revenue",
                ),
                label(
                    &format!("{id}-value"),
                    [x + 20.0, 64.0, 80.0, 20.0],
                    "$48,210",
                ),
            ],
        )
    };
    let stats = element(
        "stats",
        [16.0, 16.0, 380.0, 88.0],
        json!({"padding": [0, 0, 0, 0]}),
        None,
        vec![card("one", 16.0), card("two", 152.0)],
    );
    let row = element(
        "row",
        [16.0, 120.0, 380.0, 44.0],
        json!({"background": "#F1F5F9", "padding": [12, 12, 12, 12]}),
        None,
        vec![
            label("order", [28.0, 132.0, 80.0, 20.0], "#1048"),
            label("who", [120.0, 132.0, 160.0, 20.0], "Priya"),
            label("total", [292.0, 132.0, 92.0, 20.0], "$129.00"),
        ],
    );
    let input = element(
        "input",
        [16.0, 206.0, 380.0, 44.0],
        json!({"borderColor": "#CBD5E1", "borderWidth": 1, "padding": [0, 12, 0, 12]}),
        None,
        vec![label(
            "value",
            [28.0, 218.0, 131.03125, 20.0],
            "you@company.com",
        )],
    );
    let field = element(
        "field",
        [16.0, 180.0, 380.0, 70.0],
        json!({"padding": [0, 0, 0, 0]}),
        None,
        vec![
            label("label", [16.0, 180.0, 380.0, 20.0], "Work email"),
            input,
        ],
    );
    element(
        "root",
        [0.0, 0.0, 412.0, 915.0],
        json!({"background": "#FFFFFF", "padding": [16, 16, 16, 16]}),
        None,
        vec![stats, row, field],
    )
}

fn size_of(screen: &Value, id: &str) -> Value {
    fn find<'a>(node: &'a Value, id: &str) -> Option<&'a Value> {
        if node["id"] == id {
            return Some(node);
        }
        node["children"]
            .as_array()?
            .iter()
            .find_map(|c| find(c, id))
    }
    find(&screen["root"], id).unwrap_or_else(|| panic!("no node {id}"))["size"].clone()
}

#[test]
fn cards_fixed_cells_and_a_fixed_input_round_trip_without_errors() {
    let (imported, compared, screen) = round_trip_screen(form());
    assert_clean(&imported, &compared);
    assert_eq!(size_of(&screen, "one")["w"].as_f64(), Some(120.0));
    assert_eq!(size_of(&screen, "two")["w"].as_f64(), Some(120.0));
    assert_eq!(size_of(&screen, "order")["w"].as_f64(), Some(80.0));
    assert_eq!(size_of(&screen, "total")["w"].as_f64(), Some(92.0));
    assert_eq!(size_of(&screen, "who")["w"], json!("fill"));
    assert_eq!(size_of(&screen, "input")["h"].as_f64(), Some(44.0));
    assert_eq!(size_of(&screen, "field")["h"], json!("hug"));
}

fn round_trip(root: Value) -> (Value, Value) {
    let (imported, compared, _) = round_trip_screen(root);
    (imported, compared)
}

fn declare_mystery_font(root: &Path) {
    let fonts = root.join("design/assets/fonts");
    std::fs::create_dir_all(&fonts).unwrap();
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../protodactyl-text/fonts/Inter-Bold.ttf"),
        fonts.join("mystery.ttf"),
    )
    .unwrap();
    let file = root.join("design/protodactyl.json");
    let mut manifest: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    manifest["fonts"] = json!([{"family": "Mystery Sans", "files": ["assets/fonts/mystery.ttf"]}]);
    std::fs::write(&file, serde_json::to_vec_pretty(&manifest).unwrap()).unwrap();
}

fn declared_text() -> Value {
    let style = json!({
        "color": "#0F172A", "fontSize": 28.0, "fontWeight": 400,
        "fontFamily": "Mystery Sans", "lineHeight": 34.0
    });
    element(
        "root",
        [0.0, 0.0, 412.0, 915.0],
        json!({"background": "#FFFFFF", "padding": [16, 16, 16, 16]}),
        None,
        vec![
            element(
                "hello",
                [16.0, 16.0, 69.9453125, 34.0],
                style,
                Some("Hello"),
                vec![],
            ),
            label("below", [16.0, 50.0, 380.0, 20.0], "Below"),
        ],
    )
}

#[test]
fn text_in_a_declared_font_is_measured_in_that_font() {
    let (imported, compared, screen) = round_trip_in(declared_text(), &declare_mystery_font);
    assert_clean(&imported, &compared);
    assert_eq!(size_of(&screen, "hello")["w"], json!("hug"), "{imported}");
}

fn round_trip_screen(root: Value) -> (Value, Value, Value) {
    round_trip_in(root, &|_| {})
}

fn round_trip_in(root: Value, prepare: &dyn Fn(&Path)) -> (Value, Value, Value) {
    let dir = copy_fixture("import");
    std::fs::remove_file(dir.path().join("design/tokens.json")).unwrap();
    prepare(dir.path());
    let cap = dir.path().join("captures/fit");
    std::fs::create_dir_all(&cap).unwrap();
    let typed: protodactyl_model::Capture = serde_json::from_value(capture_of(root)).unwrap();
    typed.write(&cap.join("capture.json")).unwrap();
    let width = (412.0 * DENSITY).round() as u32;
    let height = (915.0 * DENSITY).round() as u32;
    let blank = protodactyl_render::Image {
        width,
        height,
        rgba: vec![255; (width * height * 4) as usize],
    };
    std::fs::write(cap.join("capture.png"), encode_png(&blank)).unwrap();
    let (output, imported) = run(
        dir.path(),
        &[
            "import",
            "web",
            "fit",
            "--capture",
            "captures/fit",
            "--json",
            "--tokens",
            "infer",
        ],
    );
    assert_eq!(output.status.code(), Some(0), "{imported}");
    std::fs::write(cap.join("capture.png"), render_png(dir.path(), "fit")).unwrap();
    let (_, compared) = run(
        dir.path(),
        &[
            "compare",
            "--json",
            "fit",
            "--target",
            "web",
            "--capture",
            "captures/fit",
        ],
    );
    let screen: Value =
        serde_json::from_slice(&std::fs::read(dir.path().join("design/screens/fit.json")).unwrap())
            .unwrap();
    (imported, compared, screen)
}

fn errors(compared: &Value) -> Vec<String> {
    compared["data"]["findings"]
        .as_array()
        .map(|f| {
            f.iter()
                .filter(|x| x["severity"] == "error")
                .map(|x| x.to_string())
                .collect()
        })
        .unwrap()
}

fn assert_clean(imported: &Value, compared: &Value) {
    let found = errors(compared);
    assert!(
        found.is_empty(),
        "{} errors: {:?} {imported}",
        found.len(),
        &found[..found.len().min(5)]
    );
}

#[test]
fn hundred_row_list_round_trips_without_errors() {
    let (imported, compared) = round_trip(long_list());
    assert_clean(&imported, &compared);
}

#[test]
fn hairline_rows_round_trip_without_errors() {
    for hairline in [1.0 / 3.0, 0.5] {
        let list = list_of(60, 8.0 + hairline, 8.0, text_style(6.0, 8.0));
        let (imported, compared) = round_trip(list);
        assert_clean(&imported, &compared);
    }
}

#[test]
fn rows_with_a_fractional_text_height_round_trip_without_errors() {
    let style = json!({
        "color": "#0F172A", "fontSize": 13.0, "fontWeight": 400, "fontFamily": "Inter"
    });
    for height in [15.6, 16.4] {
        let (imported, compared) = round_trip(list_of(40, height, height, style.clone()));
        assert_clean(&imported, &compared);
    }
}

#[test]
fn a_button_in_a_missing_font_round_trips_and_a_bare_text_is_an_error() {
    let button = element(
        "submit",
        [16.0, 16.0, 200.0, 48.0],
        json!({
            "color": "#FFFFFF", "fontSize": 14.0, "fontWeight": 500, "lineHeight": 20.02,
            "fontFamily": "Mystery Sans", "background": "#2563EB"
        }),
        Some("Submit"),
        vec![],
    );
    let bare = element(
        "bare",
        [16.0, 80.0, 380.0, 48.0],
        json!({
            "color": "#0F172A", "fontSize": 14.0, "fontWeight": 400, "lineHeight": 20.0,
            "fontFamily": "Mystery Sans", "padding": [0, 0, 28, 0]
        }),
        Some("Acme Store"),
        vec![],
    );
    let root = element(
        "root",
        [0.0, 0.0, 412.0, 915.0],
        json!({"background": "#FFFFFF", "padding": [16, 16, 16, 16]}),
        None,
        vec![button, bare],
    );
    let (imported, compared, screen) = round_trip_screen(root);
    assert_eq!(size_of(&screen, "submit")["h"], json!("hug"));
    assert_eq!(size_of(&screen, "submit")["minH"].as_f64(), Some(48.0));
    assert_eq!(size_of(&screen, "bare")["h"], json!("hug"));
    let found = errors(&compared);
    assert_eq!(found.len(), 1, "{found:?} {imported}");
    assert!(found[0].contains("\"bare\""), "{found:?}");
}

fn arial_page(count: usize) -> Value {
    let text = "Your card was declined. Check the number, the expiry date and the billing address, then try the payment again. If it fails twice, contact your bank before you retry, because more attempts may lock the card.";
    let blocks = (0..count)
        .map(|i| {
            let coloured = i % 2 == 0;
            let pad = if coloured { 12.0 } else { 0.0 };
            let mut style = json!({
                "color": "#0F172A", "fontSize": 14.0, "fontWeight": 400, "fontFamily": "Arial",
                "padding": [pad, pad, pad, pad]
            });
            if coloured {
                style["background"] = json!("#FEE2E2");
            }
            let y = 16.0 + 136.0 * i as f64;
            let bounds = [16.0, y, 236.0 + 2.0 * pad, 96.0 + 2.0 * pad];
            element(&format!("block-{i}"), bounds, style, Some(text), vec![])
        })
        .collect();
    element(
        "root",
        [0.0, 0.0, 412.0, 915.0],
        json!({"background": "#FFFFFF", "padding": [16, 16, 16, 16]}),
        None,
        blocks,
    )
}

fn font_warnings(imported: &Value) -> Vec<String> {
    imported["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|w| w["message"].as_str())
        .filter(|m| m.starts_with("font not available: "))
        .map(str::to_string)
        .collect()
}

#[test]
fn text_in_a_missing_font_is_whole_and_compare_reports_its_size() {
    let (imported, compared, screen) = round_trip_screen(arial_page(4));
    assert!(!screen.to_string().contains("maxLines"), "{screen}");
    let found = errors(&compared);
    for i in 0..4 {
        let id = format!("\"block-{i}\"");
        assert!(
            found.iter().any(|e| e.contains(&id) && e.contains("size")),
            "{id} {found:?}"
        );
    }
    let notes = font_warnings(&imported);
    assert_eq!(notes.len(), 1, "{imported}");
    for part in ["Arial", "block-0", "block-3", "design/protodactyl.json"] {
        assert!(notes[0].contains(part), "{part}: {}", notes[0]);
    }
}

#[test]
fn the_font_note_is_printed_before_every_other_warning() {
    let dir = copy_fixture("import");
    let cap = dir.path().join("captures/fit");
    std::fs::create_dir_all(&cap).unwrap();
    let typed: protodactyl_model::Capture =
        serde_json::from_value(capture_of(arial_page(14))).unwrap();
    typed.write(&cap.join("capture.json")).unwrap();
    let (width, height) = (
        (412.0 * DENSITY) as usize,
        (915.0 * DENSITY).round() as usize,
    );
    let blank = protodactyl_render::Image {
        width: width as u32,
        height: height as u32,
        rgba: vec![255; width * height * 4],
    };
    std::fs::write(cap.join("capture.png"), encode_png(&blank)).unwrap();
    let import = ["import", "web", "fit", "--capture", "captures/fit"];
    for dry in [true, false] {
        let output = protodactyl(dir.path())
            .env("PROTODACTYL_NOW", NOW)
            .args(import)
            .args(dry.then_some("--dry-run"))
            .output()
            .unwrap();
        let shown = [output.stdout, output.stderr].concat();
        let text = String::from_utf8(shown).unwrap();
        let warnings: Vec<&str> = text
            .lines()
            .filter(|l| l.starts_with("warning: "))
            .collect();
        assert!(warnings.len() > 1, "{text}");
        assert!(warnings[0].contains("font not available: "), "{text}");
        for i in 0..14 {
            assert!(warnings[0].contains(&format!("block-{i}")), "{i} {text}");
        }
        assert!(!warnings[0].contains("report.md"), "{text}");
    }
}

#[test]
fn a_long_list_of_missing_font_texts_is_printed_whole() {
    let (imported, _, _) = round_trip_screen(arial_page(14));
    let notes = font_warnings(&imported);
    assert_eq!(notes.len(), 1, "{imported}");
    assert!(notes[0].contains("14 text nodes"), "{}", notes[0]);
    for i in 0..14 {
        assert!(notes[0].contains(&format!("block-{i}")), "{i} {}", notes[0]);
    }
    assert!(!notes[0].contains("report.md"), "{}", notes[0]);
}

fn arial_buttons(share: f64) -> Value {
    let labels = [
        ("save", "Save", 68.0),
        ("remove", "Delete project", 129.0),
        ("cart", "Add to cart", 111.0),
    ];
    let buttons = labels
        .iter()
        .enumerate()
        .map(|(i, (id, text, needs))| {
            element(
                id,
                [16.0, 16.0 + 48.0 * i as f64, needs * share, 36.0],
                json!({
                    "color": "#FFFFFF", "fontSize": 14.0, "fontWeight": 600, "lineHeight": 20.0,
                    "fontFamily": "Arial", "background": "#2563EB", "padding": [8, 16, 8, 16]
                }),
                Some(text),
                vec![],
            )
        })
        .collect();
    element(
        "root",
        [0.0, 0.0, 412.0, 915.0],
        json!({"background": "#FFFFFF", "padding": [16, 16, 16, 16]}),
        None,
        buttons,
    )
}

#[test]
fn ordinary_buttons_in_a_missing_font_grow_and_compare_reports_their_width() {
    let (imported, compared, screen) = round_trip_screen(arial_buttons(0.94));
    assert!(!screen.to_string().contains("maxLines"), "{screen}");
    let findings = compared["data"]["findings"].as_array().unwrap();
    assert_eq!(size_of(&screen, "save")["h"].as_f64(), Some(36.0));
    for id in ["remove", "cart"] {
        assert_eq!(size_of(&screen, id)["h"].as_f64(), Some(36.0));
        let size = findings
            .iter()
            .find(|f| f["kind"] == "size" && f["node"] == id)
            .unwrap_or_else(|| panic!("{id} {findings:?}"));
        assert_eq!(size["delta"]["h"].as_f64(), Some(0.0), "{size}");
    }
    let notes = font_warnings(&imported);
    assert!(!notes[0].contains("cut short"), "{}", notes[0]);
}

#[test]
fn a_label_that_is_still_cut_is_named_when_the_import_prints() {
    let (imported, _, screen) = round_trip_screen(arial_buttons(0.7));
    assert!(screen.to_string().contains("maxLines"), "{screen}");
    let notes = font_warnings(&imported);
    let cut = notes[0].split("cut short").nth(1).unwrap_or_default();
    for id in ["save", "remove", "cart"] {
        assert!(cut.contains(id), "{id} {}", notes[0]);
    }
}

#[test]
fn a_button_with_letter_spacing_keeps_its_height_and_is_named_in_the_report() {
    for height in [32.0, 36.0] {
        let button = element(
            "review",
            [16.0, 16.0, 178.77, height],
            json!({
                "color": "#FFFFFF", "fontSize": 14.0, "fontWeight": 400, "lineHeight": 20.0,
                "fontFamily": "Inter", "background": "#2563EB", "padding": [0, 16, 0, 16]
            }),
            Some("Quarterly review notes"),
            vec![],
        );
        let bar = element(
            "bar",
            [16.0, 16.0, 380.0, height],
            json!({"padding": [0, 0, 0, 0]}),
            None,
            vec![button],
        );
        let root = element(
            "root",
            [0.0, 0.0, 412.0, 915.0],
            json!({"background": "#FFFFFF", "padding": [16, 16, 16, 16]}),
            None,
            vec![bar],
        );
        let (imported, compared, screen) = round_trip_screen(root);
        assert_eq!(size_of(&screen, "review")["h"].as_f64(), Some(height));
        assert_eq!(size_of(&screen, "review")["w"], json!("hug"));
        let findings = compared["data"]["findings"].as_array().unwrap();
        let sizes: Vec<&Value> = findings.iter().filter(|f| f["kind"] == "size").collect();
        assert_eq!(sizes.len(), 1, "{findings:?} {imported}");
        assert_eq!(sizes[0]["node"], json!("review"), "{findings:?}");
        assert_eq!(sizes[0]["delta"]["h"].as_f64(), Some(0.0), "{findings:?}");
        assert!(
            !findings.iter().any(|f| f["kind"] == "position"),
            "{findings:?}"
        );
    }
}

#[test]
fn text_that_wraps_only_in_the_tool_is_an_error_in_compare() {
    let row = element(
        "row",
        [16.0, 16.0, 380.0, 40.0],
        json!({"background": "#F1F5F9", "padding": [10, 10, 10, 10]}),
        None,
        vec![label(
            "tight",
            [26.0, 26.0, 270.0, 20.0],
            "Quarterly review notes for the new regions",
        )],
    );
    let root = element(
        "root",
        [0.0, 0.0, 412.0, 915.0],
        json!({"background": "#FFFFFF", "padding": [16, 16, 16, 16]}),
        None,
        vec![row],
    );
    let (imported, compared, screen) = round_trip_screen(root);
    assert_eq!(size_of(&screen, "tight")["h"], json!("hug"), "{imported}");
    let found = errors(&compared);
    assert!(
        found.iter().any(|e| e.contains("\"tight\"")),
        "{found:?} {imported}"
    );
}

#[test]
fn fixed_sidebar_and_card_round_trip_without_errors() {
    let (imported, compared) = round_trip(shell());
    assert_clean(&imported, &compared);
}
