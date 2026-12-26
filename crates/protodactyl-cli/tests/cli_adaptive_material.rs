mod common;

use std::path::Path;

use common::{json_out, protodactyl};
use serde_json::{Value, json};

const PIXEL: &str = "pixel-8";
const IPHONE: &str = "iphone-15";

fn ok(dir: &Path, args: &[&str]) -> Value {
    let output = protodactyl(dir).args(args).output().unwrap();
    let v = json_out(&output);
    assert_eq!(output.status.code(), Some(0), "{args:?}: {v}");
    v["data"].clone()
}

fn project() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    ok(d.path(), &["init", "--json"]);
    ok(
        d.path(),
        &["screen", "add", "s", "--device", IPHONE, "--json"],
    );
    d
}

fn insert(dir: &Path, name: &str, id: &str, sets: &[&str]) {
    let mut args = vec![
        "snippet", "insert", "s", name, "--parent", "root", "--id", id, "--json",
    ];
    for set in sets {
        args.extend(["--set", set]);
    }
    ok(dir, &args);
}

fn with(name: &str, sets: &[&str]) -> tempfile::TempDir {
    let d = project();
    insert(d.path(), "status-pad", "pad", &[]);
    insert(d.path(), name, "it", sets);
    let data = ok(d.path(), &["validate", "--json"]);
    assert_eq!(data["diagnostics"], json!([]), "{name}");
    d
}

fn inspect(dir: &Path, device: &str) -> Value {
    ok(
        dir,
        &[
            "inspect", "s", "--device", device, "--format", "json", "--json",
        ],
    )
}

fn find<'a>(node: &'a Value, id: &str) -> Option<&'a Value> {
    if node["id"] == id {
        return Some(node);
    }
    node["children"]
        .as_array()?
        .iter()
        .find_map(|child| find(child, id))
}

fn has(data: &Value, id: &str) -> bool {
    find(&data["root"], id).is_some()
}

fn need<'a>(data: &'a Value, id: &str) -> &'a Value {
    find(&data["root"], id).unwrap_or_else(|| panic!("no {id} in {data:#}"))
}

fn rect(data: &Value, id: &str) -> [f64; 4] {
    let found = need(data, id)["box"].as_array().unwrap();
    std::array::from_fn(|i| found[i].as_f64().unwrap())
}

fn plain(name: &str, id: &str) -> Value {
    let snippet = protodactyl_ops::snippets::get(name).unwrap();
    let params = [("platform".to_string(), json!("android"))].into();
    let node = protodactyl_ops::snippets::expand(&snippet, "it", &params).unwrap();
    serde_json::to_value(node.find(id).unwrap()).unwrap()
}

fn font(name: &str, id: &str) -> [i64; 3] {
    let style = plain(name, id)["style"].clone();
    ["fontSize", "lineHeight", "fontWeight"].map(|key| style[key].as_i64().unwrap())
}

#[test]
fn list_row_material_geometry() {
    let d = with("list-row", &[]);
    insert(d.path(), "list-row", "one", &["subtitle="]);
    insert(d.path(), "list-row", "face", &["avatar=sam-lee"]);
    let data = inspect(d.path(), PIXEL);
    let row = rect(&data, "it");
    assert_eq!(row[3], 72.0);
    assert_eq!(rect(&data, "one")[3], 56.0);
    assert_eq!(rect(&data, "face")[3], 72.0);
    assert_eq!(rect(&data, "it-leading"), [16.0, row[1] + 24.0, 24.0, 24.0]);
    assert_eq!(rect(&data, "it-leading-icon")[2], 24.0);
    assert_eq!(rect(&data, "it-title")[0], 56.0);
    assert_eq!(rect(&data, "it-title")[2], row[2] - 56.0 - 16.0);
    assert_eq!(rect(&data, "face-leading")[2], 40.0);
    assert_eq!(rect(&data, "face-title")[0], 72.0);
    assert!(!has(&data, "it-chevron") && !has(&data, "it-separator"));
    assert_eq!(font("list-row", "it-title"), [16, 24, 400]);
    assert_eq!(font("list-row", "it-subtitle"), [14, 20, 400]);
    assert!(plain("list-row", "it-leading").get("fill").is_none());
    let ios = inspect(d.path(), IPHONE);
    assert!(has(&ios, "it-chevron") && has(&ios, "it-separator"));
}

fn middle(data: &Value, id: &str) -> f64 {
    let found = rect(data, id);
    found[1] + found[3] / 2.0
}

#[test]
fn list_row_without_a_subtitle_centres_its_title() {
    let d = with("list-row", &["subtitle="]);
    for device in [IPHONE, PIXEL] {
        let data = inspect(d.path(), device);
        assert!(!has(&data, "it-subtitle"), "{device}");
        assert_eq!(middle(&data, "it-title"), middle(&data, "it-leading"));
    }
}

#[test]
fn a_subtitle_added_later_comes_with_a_note_that_shows_it() {
    let d = with("list-row", &["subtitle="]);
    insert(d.path(), "list-row", "full", &[]);
    let set = |args: &[&str]| {
        let mut all = vec!["node", "set", "s/it-subtitle"];
        all.extend(args);
        all.push("--json");
        ok(d.path(), &all)
    };
    let hint = "\"it-subtitle\" is hidden, so its text does not show; set visible=true too";
    let dry = set(&["text=Added", "--dry-run"]);
    assert_eq!(dry["notes"], json!([format!("if applied: {hint}")]));
    let told = set(&["text=Added"]);
    assert_eq!(told["notes"], json!([hint]));
    assert!(!has(&inspect(d.path(), PIXEL), "it-subtitle"));
    let fix = hint.split_whitespace().nth_back(1).unwrap();
    assert_eq!(set(&[fix]).get("notes"), None);
    for device in [PIXEL, IPHONE] {
        let data = inspect(d.path(), device);
        assert_eq!(rect(&data, "it")[3], rect(&data, "full")[3], "{device}");
        assert_eq!(need(&data, "it-subtitle")["text"], "Added", "{device}");
    }
    assert_eq!(rect(&inspect(d.path(), PIXEL), "it")[3], 72.0);
    assert_eq!(set(&["text=Again"]).get("notes"), None);
}

#[test]
fn large_title_material_form() {
    let d = with("large-title", &[]);
    let data = inspect(d.path(), PIXEL);
    let bar = rect(&data, "it");
    let title = rect(&data, "it-title");
    assert_eq!(bar[3], 88.0);
    assert_eq!([title[0], title[3]], [16.0, 36.0]);
    assert_eq!(bar[1] + bar[3] - title[1] - title[3], 28.0);
    assert!(!has(&data, "it-bar"));
    assert_eq!(font("large-title", "it-title"), [28, 36, 400]);
}

#[test]
fn large_title_composes_a_screen_top_on_both_platforms() {
    for device in [IPHONE, PIXEL] {
        let d = project();
        insert(d.path(), "app-bar", "bar", &["title="]);
        insert(d.path(), "large-title", "big", &["title=Orders"]);
        let data = inspect(d.path(), device);
        let bar = rect(&data, "bar");
        let big = rect(&data, "big");
        let inset = data["insets"][0].as_f64().unwrap();
        assert_eq!(bar[1] + bar[3], big[1], "{device}");
        assert_eq!(need(&data, "bar-title")["text"], "");
        if device == PIXEL {
            assert_eq!(big[1] + big[3], inset + 152.0);
        }

        let d = project();
        insert(d.path(), "status-pad", "pad", &[]);
        insert(d.path(), "large-title", "big", &["title=Orders"]);
        let data = inspect(d.path(), device);
        assert_eq!(rect(&data, "big")[1], inset, "{device}");
        let below_the_pad = rect(&data, "big-title")[1];

        let d = project();
        insert(d.path(), "large-title", "big", &["title=Orders"]);
        let data = inspect(d.path(), device);
        assert_eq!(rect(&data, "big")[1], 0.0, "{device}");
        assert_eq!(rect(&data, "big-title")[1], below_the_pad, "{device}");
    }
    let description = protodactyl_ops::snippets::get("large-title")
        .unwrap()
        .description;
    for part in ["status-pad", "app-bar with title= left empty"] {
        assert!(description.contains(part), "{description}");
    }
}

#[test]
fn card_material_form() {
    let surface = plain("card", "it-surface");
    assert_eq!(surface["radius"], 12);
    assert_eq!(surface["effects"], json!(["{elevation.sm}"]));
    assert_eq!(surface["fill"], "{color.surface}");
    with("card", &[]);
}

#[test]
fn sheet_material_form() {
    let d = with("sheet", &[]);
    let data = inspect(d.path(), PIXEL);
    assert_eq!(rect(&data, "it-grabber-row")[3], 48.0);
    let grabber = rect(&data, "it-grabber");
    assert_eq!([grabber[2], grabber[3]], [32.0, 4.0]);
    let sheet = rect(&data, "it");
    assert_eq!(sheet[1] + sheet[3], data["height"].as_f64().unwrap());
    let sheet = plain("sheet", "it");
    assert_eq!(sheet["radius"], json!([28, 28, 0, 0]));
    assert_eq!(sheet["effects"], json!(["{elevation.sm}"]));
    assert_eq!(sheet["fill"], "{color.surface-container}");
    assert!(sheet.get("stroke").is_none());
    let grabber = plain("sheet", "it-grabber");
    assert_eq!(grabber["radius"], 2);
    assert_eq!(grabber["fill"], "{color.on-surface-variant}");
    assert_eq!(font("sheet", "it-title"), [22, 28, 400]);
}

#[test]
fn toast_material_form() {
    let d = with("toast", &[]);
    let long = "text=Your order was placed and the kitchen has started to cook it, so you can follow it from the orders tab";
    insert(d.path(), "toast", "two", &[long]);
    let data = inspect(d.path(), PIXEL);
    let width = data["width"].as_f64().unwrap();
    let height = data["height"].as_f64().unwrap();
    let bar = rect(&data, "it");
    assert_eq!([bar[0], bar[2], bar[3]], [12.0, width - 24.0, 48.0]);
    assert_eq!(rect(&data, "it-text")[0], 28.0);
    assert_eq!(rect(&data, "two")[3], 68.0);
    assert_eq!(height - bar[1] - bar[3], 136.0);
    let toast = plain("toast", "it");
    assert_eq!(toast["radius"], 4);
    assert_eq!(toast["effects"], json!(["{elevation.md}"]));
    assert_eq!(toast["fill"], "{color.on-surface}");
    assert_eq!(plain("toast", "it-text")["fill"], "{color.surface}");
    assert_eq!(font("toast", "it-text"), [14, 20, 400]);
}

#[test]
fn toast_never_covers_the_tab_bar_or_the_system_bar() {
    for order in [
        &["toast"][..],
        &["tab-bar", "toast"][..],
        &["toast", "tab-bar"][..],
    ] {
        let d = project();
        for name in order {
            insert(d.path(), name, name, &[]);
        }
        for device in protodactyl_model::builtin_devices() {
            let data = inspect(d.path(), &device.id);
            let toast = rect(&data, "toast");
            let inset = data["insets"][2].as_f64().unwrap();
            let limit = match order.len() {
                1 => data["height"].as_f64().unwrap() - inset,
                _ => rect(&data, "tab-bar")[1],
            };
            let gap = limit - toast[1] - toast[3];
            assert!(gap >= 8.0, "{} {order:?}: {gap}", device.id);
        }
    }
}

#[test]
fn text_field_material_form() {
    let d = with("text-field", &[]);
    let data = inspect(d.path(), PIXEL);
    let field = rect(&data, "it-field");
    assert_eq!([field[0], field[3]], [16.0, 56.0]);
    assert_eq!(rect(&data, "it-container"), field);
    let label = rect(&data, "it-label");
    assert_eq!([label[0] - field[0], label[1] - field[1]], [16.0, 8.0]);
    let value = rect(&data, "it-value");
    assert_eq!([value[0] - field[0], value[1] - field[1]], [16.0, 24.0]);
    let line = rect(&data, "it-indicator");
    assert_eq!([line[0], line[2], line[3]], [field[0], field[2], 1.0]);
    assert_eq!(line[1] + 1.0, field[1] + 56.0);
    let helper = rect(&data, "it-helper");
    assert_eq!([helper[0] - field[0], helper[1] - field[1]], [16.0, 60.0]);
    assert_eq!(rect(&data, "it")[3], 76.0);
    let container = plain("text-field", "it-container");
    assert_eq!(container["radius"], json!([4, 4, 0, 0]));
    assert_eq!(container["fill"], "{color.surface-container}");
    assert_eq!(font("text-field", "it-label"), [12, 16, 400]);
    assert_eq!(font("text-field", "it-value"), [16, 24, 400]);
    assert_eq!(font("text-field", "it-helper"), [12, 16, 400]);
    let ios = inspect(d.path(), IPHONE);
    assert!(!has(&ios, "it-container") && !has(&ios, "it-indicator"));
}

#[test]
fn keyboard_adaptive_follows_device() {
    let d = with("keyboard", &[]);
    let android = inspect(d.path(), PIXEL);
    let ios = inspect(d.path(), IPHONE);
    assert_eq!(rect(&android, "it")[3], 280.0);
    assert_eq!(rect(&ios, "it")[3], 291.0);
    for (id, on_ios, on_android) in [
        ("it-space", true, true),
        ("it-numbers", true, true),
        ("it-key-q", true, true),
        ("it-emoji", true, false),
        ("it-return", true, false),
        ("it-comma", false, true),
        ("it-enter", false, true),
    ] {
        assert_eq!(
            (has(&ios, id), has(&android, id)),
            (on_ios, on_android),
            "{id}"
        );
    }
}

#[test]
fn card_defaults_to_food_photo() {
    let d = with("card", &[]);
    for device in [IPHONE, PIXEL] {
        let data = inspect(d.path(), device);
        let image = need(&data, "it-image");
        assert_eq!(image["photo"]["category"], "food", "{image:#}");
    }
    let file = std::fs::read_to_string(d.path().join("design/screens/s.json")).unwrap();
    assert!(file.contains("\"photo:food/miso-ramen\""), "{file}");
    let photo = need(&inspect(d.path(), PIXEL), "it-image")["photo"].clone();
    assert!(
        photo["title"].as_str().unwrap().contains("ramen"),
        "{photo}"
    );
}

fn drawn(dir: &Path, device: &str) -> protodactyl_render::Image {
    let out = dir.join("drawn.png");
    ok(
        dir,
        &[
            "render",
            "s",
            "--device",
            device,
            "--scale",
            "1",
            "--out",
            out.to_str().unwrap(),
            "--json",
        ],
    );
    protodactyl_render::decode_png(&std::fs::read(out).unwrap()).unwrap()
}

#[test]
fn a_default_card_draws_a_ramen_photo() {
    for device in [IPHONE, PIXEL] {
        let d = with("card", &[]);
        let data = inspect(d.path(), device);
        let photo = need(&data, "it-image")["photo"].clone();
        assert!(
            photo["title"].as_str().unwrap().contains("ramen"),
            "{photo}"
        );
        let by_default = drawn(d.path(), device);
        let [x, y, w, h] = rect(&data, "it-image").map(|value| value as u32);
        let mut colours = std::collections::HashSet::new();
        for row in y + 20..y + h - 20 {
            for column in x + 20..x + w - 20 {
                let at = ((row * by_default.width + column) * 4) as usize;
                colours.insert(by_default.rgba[at..at + 4].to_vec());
            }
        }
        assert!(colours.len() > 2000, "{device}: {}", colours.len());
        let pinned = format!("src=photo:{}", photo["id"].as_str().unwrap());
        ok(d.path(), &["node", "set", "s/it-image", &pinned, "--json"]);
        assert!(drawn(d.path(), device).rgba == by_default.rgba, "{device}");
    }
}

#[test]
fn card_seed_follows_title() {
    let d = project();
    insert(d.path(), "status-pad", "pad", &[]);
    for (id, title) in [
        ("a", "title=Smash Burger"),
        ("b", "title=Ramen Bowl"),
        ("c", "title=Ça va?"),
    ] {
        insert(d.path(), "card", id, &[title]);
    }
    let file = std::fs::read_to_string(d.path().join("design/screens/s.json")).unwrap();
    for seed in ["smash-burger", "ramen-bowl", "a-va"] {
        assert!(file.contains(&format!("\"photo:food/{seed}\"")), "{file}");
    }
    let data = ok(d.path(), &["validate", "--json"]);
    assert_eq!(data["diagnostics"], json!([]));
}

#[test]
fn card_category_none_draws_a_placeholder() {
    let d = with("card", &["category=none"]);
    let file = std::fs::read_to_string(d.path().join("design/screens/s.json")).unwrap();
    assert!(file.contains("\"placeholder:miso-ramen\""), "{file}");
    assert!(!file.contains("photo:"), "{file}");
    with("card", &["category=none", "title=寿司"]);
}

#[test]
fn card_params_say_what_they_do() {
    let d = project();
    let data = ok(d.path(), &["snippet", "show", "card", "--json"]);
    assert_eq!(
        data["params"]["category"]["description"],
        "photo category for the card image; none draws a placeholder"
    );
    assert_eq!(
        data["params"]["seed"]["description"],
        "photo seed; defaults to the title, so cards with different titles get different photos; pin photo:<id> on the image to keep one"
    );
}
