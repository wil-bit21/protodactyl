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
fn a_color_that_a_component_wants_filled_in_is_explained() {
    let dir = tempfile::tempdir().unwrap();
    let output = first_sketch(
        &dir,
        "component dish\n  col bg=surface\n    box fill h=140 bg=$tone\n    headline $name\nscreen a web-mobile\n  dish \"Ramen\"\n",
        &["--no-render"],
    );
    assert!(!output.status.success());
    let text = said(&output);
    assert!(
        text.contains("cannot take a color as $tone") && text.contains("only texts and pictures"),
        "{text}"
    );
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
