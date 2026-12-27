mod common;

use common::{json_out, protodactyl};
use serde_json::Value;

const APP: &str = r##"screen home web-mobile gap=12
  large-title "Hungry, Sam?"
  chip-row All|Ramen|Tacos
  scroll pad=16 gap=12
    body "Miso Ramen" -> dish
screen dish web-mobile
  app-bar "Miso Ramen" -> back
  scroll pad=16 gap=16
    body "Rich miso broth" muted
  bar
    btn#add "Add to basket" -> home
"##;

fn first_sketch(dir: &tempfile::TempDir, text: &str, extra: &[&str]) -> std::process::Output {
    protodactyl(dir.path())
        .args(["sketch", "-", "--kit", "ios", "--target", "web"])
        .args(extra)
        .write_stdin(text)
        .output()
        .unwrap()
}

fn said(output: &std::process::Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn found(text: &str) -> Vec<(String, String)> {
    let dir = tempfile::tempdir().unwrap();
    let output = first_sketch(&dir, text, &["--no-render", "--json"]);
    assert!(output.status.success(), "{}", said(&output));
    json_out(&output)["data"]["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item: &Value| {
            (
                item["code"].as_str().unwrap().to_string(),
                item["at"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

fn one(text: &str, code: &str, at: &str) {
    assert_eq!(found(text), [(code.to_string(), at.to_string())]);
}

#[test]
fn a_first_sketch_creates_the_project_and_a_second_keeps_it() {
    let dir = tempfile::tempdir().unwrap();
    let output = first_sketch(&dir, APP, &[]);
    assert!(output.status.success(), "{}", said(&output));
    let manifest = std::fs::read_to_string(dir.path().join("design/protodactyl.json")).unwrap();
    assert!(manifest.contains("\"web\""), "{manifest}");
    let output = first_sketch(&dir, "edit dish\n  ~ add \"Order\"\n", &[]);
    assert!(output.status.success(), "{}", said(&output));
    assert!(dir.path().join("design/screens/home.json").is_file());
}

#[test]
fn without_a_kit_a_missing_project_is_still_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let output = protodactyl(dir.path())
        .args(["sketch", "-"])
        .write_stdin(APP)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(said(&output).contains("--kit ios"), "{}", said(&output));
    assert!(!dir.path().join("design").exists());
}

#[test]
fn several_changed_screens_share_one_picture() {
    let dir = tempfile::tempdir().unwrap();
    let text = said(&first_sketch(&dir, APP, &[]));
    let renders = dir.path().join("design/.protodactyl/renders");
    assert!(
        text.contains("picture design/.protodactyl/renders/_sheet.png (left to right: dish, home)"),
        "{text}"
    );
    for file in ["_sheet.png", "home.png", "dish.png"] {
        assert!(renders.join(file).is_file(), "{file}");
    }
    let text = said(&first_sketch(&dir, "edit dish\n  ~ add \"Order\"\n", &[]));
    assert!(
        text.contains("picture design/.protodactyl/renders/dish.png"),
        "{text}"
    );
    assert!(!renders.join("_sheet.png").exists());
}

#[test]
fn a_clean_sketch_says_so_in_few_words() {
    let dir = tempfile::tempdir().unwrap();
    let text = said(&first_sketch(&dir, APP, &[]));
    assert!(text.contains("layout checks: no problems"), "{text}");
    assert!(
        text.contains("ids dish: root[app-bar* scroll[rich-miso-broth] bar[add]]"),
        "{text}"
    );
    assert!(text.len() < 520, "{} {text}", text.len());
}

#[test]
fn cut_text_is_found() {
    one(
        "screen a web-mobile\n  col pad=60,16\n    row w=120 h=30 clip\n      headline#cut \"A headline that cannot fit\" lines=1\n",
        "TEXT_CUT",
        "a/cut",
    );
    one(
        "screen a web-mobile\n  col pad=60,16\n    box 120x20 clip bg=surface-container\n      body#cut \"Two or three lines of text in a low box\"\n",
        "TEXT_CUT",
        "a/cut",
    );
}

#[test]
fn text_on_text_is_found_unless_something_painted_lies_between() {
    one(
        "screen a web-mobile\n  col pad=60,16\n    stack h=80\n      body#one \"First text\" abs=0,0\n      body#two \"Second text\" abs=4,4\n",
        "TEXT_OVERLAP",
        "a/two",
    );
    assert_eq!(
        found(
            "screen a web-mobile\n  col pad=60,16\n    stack h=80\n      body \"First text\" abs=0,0\n      box 200x60 bg=surface abs=0,0\n        body \"Second text\"\n"
        ),
        []
    );
}

#[test]
fn content_below_the_screen_is_found_unless_it_scrolls() {
    let rows = "    box h=300 fill bg=surface-container\n".repeat(3);
    let last = "    body#last \"The end\"\n";
    one(
        &format!("screen a web-mobile\n  col pad=60,16 gap=8\n{rows}{last}"),
        "OFF_SCREEN",
        "a/last",
    );
    assert_eq!(
        found(&format!(
            "screen a web-mobile\n  scroll pad=60,16 gap=8\n{rows}{last}"
        )),
        []
    );
}

#[test]
fn hard_to_read_text_is_found_after_a_color_change() {
    let dir = tempfile::tempdir().unwrap();
    assert!(first_sketch(&dir, APP, &["--no-render"]).status.success());
    let text = said(&first_sketch(
        &dir,
        "color.primary #FFF3C4\n",
        &["--no-render"],
    ));
    assert!(text.contains("LOW_CONTRAST dish/add"), "{text}");
}

#[test]
fn validate_reports_overlaps_too() {
    let dir = tempfile::tempdir().unwrap();
    let output = first_sketch(
        &dir,
        "screen a web-mobile\n  col pad=60,16\n    stack h=80\n      body#one \"First text\" abs=0,0\n      body#two \"Second text\" abs=4,4\n",
        &["--no-render"],
    );
    assert!(output.status.success());
    let output = protodactyl(dir.path()).arg("validate").output().unwrap();
    assert!(said(&output).contains("TEXT_OVERLAP"), "{}", said(&output));
    assert_eq!(output.status.code(), Some(0));
}

#[test]
fn context_leaves_a_small_picture() {
    let dir = tempfile::tempdir().unwrap();
    assert!(first_sketch(&dir, APP, &["--no-render"]).status.success());
    protodactyl(dir.path())
        .args(["context", "home"])
        .assert()
        .code(0);
    let png = std::fs::read(dir.path().join("design/.protodactyl/renders/home.png")).unwrap();
    assert_eq!(u32::from_be_bytes(png[16..20].try_into().unwrap()), 390);
}

#[test]
fn a_rounded_card_cuts_the_corners_of_a_picture_that_reaches_its_edge() {
    let dir = tempfile::tempdir().unwrap();
    let output = first_sketch(
        &dir,
        "screen a web-mobile\n  scroll pad=16 gap=12\n    col#card r=lg bg=surface\n      img ramen\n    col#padded r=lg pad=12 bg=surface\n      img ramen\n",
        &["--no-render"],
    );
    assert!(output.status.success(), "{}", said(&output));
    let written = std::fs::read_to_string(dir.path().join("design/screens/a.json")).unwrap();
    assert_eq!(written.matches("\"clip\": true").count(), 1, "{written}");
}

#[test]
fn an_explicit_id_wins_over_the_id_made_from_an_earlier_text() {
    let dir = tempfile::tempdir().unwrap();
    let output = first_sketch(
        &dir,
        "screen a web-mobile\n  row justify=between pad=16\n    headline \"Total\"\n    headline#total \"$14.00\"\n",
        &["--no-render"],
    );
    assert!(output.status.success(), "{}", said(&output));
    assert!(
        said(&output).contains("ids a: root[row[total-2 total]]"),
        "{}",
        said(&output)
    );
}

#[test]
fn the_same_explicit_id_twice_is_still_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let output = first_sketch(
        &dir,
        "screen a web-mobile\n  body#total \"A\"\n  body#total \"B\"\n",
        &["--no-render"],
    );
    assert!(!output.status.success());
    assert!(said(&output).contains("already used"), "{}", said(&output));
}

#[test]
fn each_use_of_a_component_can_fill_in_a_color() {
    let dir = tempfile::tempdir().unwrap();
    let output = first_sketch(
        &dir,
        "component dish\n  col bg=surface\n    box fill h=140 bg=$tone\n    headline $name\nscreen a web-mobile\n  dish \"Ramen\" tone=#F2C9A8\n  dish \"Tacos\" tone=primary\n  dish \"Salad\"\n",
        &["--no-render"],
    );
    assert!(output.status.success(), "{}", said(&output));
    let inspect = |node: &str| {
        let output = protodactyl(dir.path())
            .args(["context", "a", "--target", "web"])
            .output()
            .unwrap();
        String::from_utf8_lossy(&output.stdout).contains(node)
    };
    assert!(inspect("#F2C9A8"));
    assert!(inspect("#E5E7EB"));
    let wrong = protodactyl(dir.path())
        .args(["sketch", "-", "--no-render"])
        .write_stdin("edit a\n  ~ ramen tone=nonsense\n")
        .output()
        .unwrap();
    assert!(!wrong.status.success());
}

#[test]
fn one_use_of_a_component_takes_its_own_background_but_not_its_own_padding() {
    let dir = tempfile::tempdir().unwrap();
    let output = first_sketch(
        &dir,
        "component line\n  row pad=8 bg=surface\n    body $name\nscreen a web-mobile\n  line#one \"One\" bg=#FEF2F2\n  line#two \"Two\"\n",
        &["--no-render"],
    );
    assert!(output.status.success(), "{}", said(&output));
    let read = protodactyl(dir.path())
        .args(["context", "a", "--target", "web"])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&read.stdout).to_uppercase();
    assert_eq!(text.matches("#FEF2F2").count(), 1, "{text}");
    let output = first_sketch(&dir, "edit a\n  ~ one pad=20\n", &["--no-render"]);
    assert!(!output.status.success());
    assert!(said(&output).contains("edit line"), "{}", said(&output));
}

#[test]
fn the_columns_of_a_page_start_at_the_top_and_a_short_row_is_centered() {
    let dir = tempfile::tempdir().unwrap();
    let output = first_sketch(
        &dir,
        "screen a web-desktop\n  row#page h=900\n    col w=200\n      body \"Side\"\n    col grow\n      row#line\n        body \"Main\"\nscreen b web-desktop\n  row#page grow align=center\n    col\n      body \"Main\"\n",
        &["--no-render"],
    );
    assert!(output.status.success(), "{}", said(&output));
    let root = |screen: &str| -> Value {
        let path = dir.path().join(format!("design/screens/{screen}.json"));
        let file: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        file["root"]["children"][0].clone()
    };
    assert_eq!(root("a")["layout"]["align"], "stretch");
    assert_eq!(
        root("a")["children"][1]["children"][0]["layout"]["align"],
        "center"
    );
    assert_eq!(root("b")["layout"]["align"], "center");
}

#[test]
fn a_button_beside_text_hugs_and_two_buttons_share_the_row() {
    let dir = tempfile::tempdir().unwrap();
    let app = "screen a web-mobile\n  row\n    title \"Week\"\n    btn#next \"Next\"\n    btn#wide \"Wide\" grow\n  row\n    btn#no \"No\"\n    btn#yes \"Yes\"\n";
    assert!(first_sketch(&dir, app, &["--no-render"]).status.success());
    let path = dir.path().join("design/screens/a.json");
    let file: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let rows = &file["root"]["children"];
    let width = |row: usize, at: usize| rows[row]["children"][at]["size"]["w"].clone();
    assert_eq!(width(0, 1), "hug");
    assert_eq!(width(0, 2), "fill");
    assert_eq!((width(1, 0), width(1, 1)), ("fill".into(), "fill".into()));
}

#[test]
fn a_large_title_inside_padded_content_is_only_text() {
    for kit in ["ios", "material3"] {
        let dir = tempfile::tempdir().unwrap();
        let output = protodactyl(dir.path())
            .args(["sketch", "-", "--no-render", "--kit", kit])
            .write_stdin("screen a web-mobile\n  col pad=16\n    large-title#sum \"$250\"\n")
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", said(&output));
        let path = dir.path().join("design/screens/a.json");
        let file: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let sum = &file["root"]["children"][0]["children"][0];
        assert_eq!(sum["type"], "text", "{kit}");
        assert_eq!(sum["text"], "$250");
    }
}

#[test]
fn a_bar_stands_on_the_tab_bar_and_not_behind_it() {
    let dir = tempfile::tempdir().unwrap();
    let app = "screen a pixel-8\n  scroll\n    body \"Text\"\n  tab-bar house:Home|user:Me\n  bar\n    btn#go \"Go\"\nscreen b pixel-8\n  scroll\n    body \"Text\"\n  tab-bar house:Home|user:Me\n";
    assert!(first_sketch(&dir, app, &["--no-render"]).status.success());
    let root = |screen: &str| -> Value {
        let path = dir.path().join(format!("design/screens/{screen}.json"));
        let file: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        file["root"].clone()
    };
    let parts = root("a")["children"].clone();
    assert_eq!(parts[1]["id"], "bar");
    assert!(parts[1].get("safeArea").is_none());
    assert_eq!(parts[2]["id"], "tab-bar");
    assert!(parts[2].get("position").is_none());
    assert_eq!(root("b")["children"][1]["position"]["absolute"], true);
    let later = "edit b\n  + into root\n    bar\n      btn#go \"Go\"\n";
    assert!(first_sketch(&dir, later, &["--no-render"]).status.success());
    assert_eq!(root("b")["children"][2]["id"], "tab-bar");
    assert!(root("b")["children"][2].get("position").is_none());
    let wrapped = "screen c pixel-8\n  scroll\n    body \"Text\"\n  col#bottom\n    row#playing pad=8\n      body \"Low Tide\"\n    tab-bar house:Home|user:Me\nscreen d pixel-8\n  scroll\n    body \"Text\"\n  row#playing pad=8\n    body \"Low Tide\"\n  tab-bar house:Home|user:Me\n";
    assert!(
        first_sketch(&dir, wrapped, &["--no-render"])
            .status
            .success()
    );
    let inner = root("c")["children"][1]["children"][1].clone();
    assert_eq!(inner["id"], "tab-bar");
    assert!(inner.get("position").is_none());
    assert!(root("d")["children"][2].get("position").is_none());
}

#[test]
fn a_large_title_on_the_web_stands_clear_of_the_top_edge_without_a_strip() {
    let dir = tempfile::tempdir().unwrap();
    let output = first_sketch(
        &dir,
        "screen a web-mobile\n  large-title \"Hungry?\"\nscreen b iphone-15\n  large-title \"Hungry?\"\nscreen c web-mobile\n  large-title \"Hungry?\" pad=2 bg=surface\n",
        &["--no-render"],
    );
    assert!(output.status.success(), "{}", said(&output));
    let title = |screen: &str| -> Value {
        let path = dir.path().join(format!("design/screens/{screen}.json"));
        let file: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        file["root"]["children"][0].clone()
    };
    assert_eq!(title("a")["layout"]["padding"][0], "{space.md}");
    assert!(title("a").get("fill").is_none_or(Value::is_null));
    assert_eq!(title("b")["layout"]["padding"][0], "{space.xs}");
    assert_eq!(title("c")["layout"]["padding"], 2);
    assert_eq!(title("c")["fill"], "{color.surface}");
}

#[test]
fn a_shared_change_shows_only_the_screens_that_look_different() {
    let dir = tempfile::tempdir().unwrap();
    let app = "component tag\n  row pad=8 bg=surface\n    label $name\nscreen a web-mobile\n  tag \"One\"\nscreen b web-mobile\n  body \"Two\"\n";
    assert!(first_sketch(&dir, app, &[]).status.success());
    let output = first_sketch(&dir, "edit tag\n  ~ root pad=20\n", &[]);
    let text = said(&output);
    assert!(output.status.success(), "{text}");
    assert!(
        text.contains("picture design/.protodactyl/renders/a.png"),
        "{text}"
    );
    assert!(!text.contains("_sheet.png"), "{text}");
}

#[test]
fn the_examples_in_the_notation_are_valid() {
    let prompt = include_str!("../guide/notation.md").replace("\r\n", "\n");
    let example = |start: &str| -> String {
        let from = prompt.find(start).unwrap();
        prompt[from..].split("\n\n").next().unwrap().to_string() + "\n"
    };
    let dir = tempfile::tempdir().unwrap();
    let pothos = "    plant-card#pothos pothos \"Pothos\" \"Shade\" \"In stock\"\nscreen plant ";
    let new = example("color.primary #2F6B4F").replacen("screen plant ", pothos, 1);
    let output = first_sketch(&dir, &new, &["--no-render"]);
    assert!(output.status.success(), "{}", said(&output));
    let output = first_sketch(&dir, &example("color.primary #1D4ED8"), &["--no-render"]);
    assert!(output.status.success(), "{}", said(&output));
}

#[test]
fn a_component_drawn_again_forgets_the_values_it_no_longer_shows() {
    let dir = tempfile::tempdir().unwrap();
    let app = "component dish\n  row\n    box 40x40 bg=$tint\n    label $name\n    caption $time\nscreen a web-mobile\n  dish#one \"Ramen\" \"25 min\" tint=#F2C9A8\nscreen b web-mobile\n  dish#two \"Tacos\" \"30 min\" tint=#A9CDB4\n";
    assert!(first_sketch(&dir, app, &["--no-render"]).status.success());
    let step = "edit dish\n  ~ name color=primary\n  = root\n    col\n      label $name\n";
    let output = first_sketch(&dir, step, &["--no-render"]);
    assert!(output.status.success(), "{}", said(&output));
    for screen in ["a", "b"] {
        let path = dir.path().join(format!("design/screens/{screen}.json"));
        let text = std::fs::read_to_string(path).unwrap();
        assert!(!text.contains("tint") && !text.contains("min"), "{text}");
    }
}

#[test]
fn a_filled_icon_and_the_accent_of_a_kit_are_drawn() {
    let dir = tempfile::tempdir().unwrap();
    let app = "color.primary #B4235A\nscreen a pixel-8\n  icon heart-filled\n  body \"12\" align=end\n  btn#mix \"Shuffle\" kind=tinted\n";
    let output = protodactyl(dir.path())
        .args(["sketch", "-", "--no-render", "--kit", "material3"])
        .write_stdin(app)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", said(&output));
    let tokens = std::fs::read_to_string(dir.path().join("design/tokens.json")).unwrap();
    assert!(!tokens.contains("#E8DEF8") || !tokens.contains("#EADDFF"));
    let output = first_sketch(&dir, "edit a\n  ~ mix color=primary\n", &["--no-render"]);
    assert!(!output.status.success());
}

#[test]
fn a_sheet_is_drawn_over_the_screen_that_opens_it() {
    let dir = tempfile::tempdir().unwrap();
    let app = "screen home iphone-15 bg=#FF0000\n  btn#add \"Add\" -> overlay:pick\nscreen pick iphone-15 bg=#00000080\n  spacer\n  col h=200 bg=surface\n    title \"Pick\"\n";
    assert!(first_sketch(&dir, app, &["--no-render"]).status.success());
    for frame in [None, Some("--frame")] {
        let out = dir.path().join("pick.png");
        let output = protodactyl(dir.path())
            .args(["render", "pick", "--scale", "1", "--out"])
            .arg(&out)
            .args(frame)
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", said(&output));
        let image = protodactyl_render::decode_png(&std::fs::read(&out).unwrap()).unwrap();
        let at = ((image.height / 3 * image.width + image.width / 2) * 4) as usize;
        let pixel = &image.rgba[at..at + 4];
        assert!((126..=128).contains(&pixel[0]), "{pixel:?}");
        assert_eq!(&pixel[1..], [0, 0, 255]);
    }
}
