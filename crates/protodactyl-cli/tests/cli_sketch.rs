mod common;

use common::{json_out, protodactyl};
use serde_json::Value;

const APP: &str = r##"color.primary #E63E00
component dish-card
  row pad=12 gap=12 bg=surface r=lg shadow=sm
    img $photo 72x72 r=md
    col gap=2 grow
      label $title
      caption $meta muted
screen home web-mobile gap=12
  col pad=24,16,8
    title "Hungry, Sam?"
  search-bar "Search dishes"
  chip-row All|Ramen|Tacos
  scroll pad=16 gap=12
    dish-card#ramen ramen "Miso Ramen" "25 min · $12.00" -> dish
    dish-card#tacos tacos "Street Tacos" "30 min"
screen dish web-mobile
  app-bar "Miso Ramen" -> back
  scroll pad=16 gap=16
    img ramen h=200 r=lg
    body "Rich miso broth" muted
    list-row "Extra egg" "Add $1.50" leading=egg
  bar
    btn#add "Add to basket" -> home
"##;

fn project(kit: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    protodactyl(dir.path())
        .args(["init", "--kit", kit, "--target", "web"])
        .assert()
        .code(0);
    dir
}

fn sketch(dir: &tempfile::TempDir, text: &str) -> std::process::Output {
    protodactyl(dir.path())
        .args(["sketch", "-", "--no-render"])
        .write_stdin(text)
        .output()
        .unwrap()
}

fn drawn(dir: &tempfile::TempDir, text: &str) {
    let output = sketch(dir, text);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn refused(dir: &tempfile::TempDir, text: &str) -> String {
    let output = sketch(dir, text);
    assert_eq!(output.status.code(), Some(2));
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn screen(dir: &tempfile::TempDir, id: &str) -> Value {
    let output = protodactyl(dir.path())
        .args(["screen", "show", id, "--json"])
        .output()
        .unwrap();
    json_out(&output)["data"]["screen"].clone()
}

fn node<'a>(tree: &'a Value, id: &str) -> Option<&'a Value> {
    if tree["id"] == id {
        return Some(tree);
    }
    tree["children"]
        .as_array()?
        .iter()
        .find_map(|child| node(child, id))
}

fn child_ids(tree: &Value, id: &str) -> Vec<String> {
    node(tree, id).unwrap()["children"]
        .as_array()
        .unwrap()
        .iter()
        .map(|child| child["id"].as_str().unwrap().to_string())
        .collect()
}

fn flows(dir: &tempfile::TempDir) -> String {
    let output = protodactyl(dir.path())
        .args(["flow", "list"])
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn clean(dir: &tempfile::TempDir) {
    let output = protodactyl(dir.path())
        .args(["validate", "--json"])
        .output()
        .unwrap();
    let diagnostics = json_out(&output)["data"]["diagnostics"].clone();
    assert_eq!(diagnostics, serde_json::json!([]), "{diagnostics}");
}

#[test]
fn a_sketch_builds_screens_components_tokens_and_links() {
    let dir = project("ios");
    drawn(&dir, APP);
    clean(&dir);
    let home = screen(&dir, "home");
    assert_eq!(home["device"], "web-mobile");
    assert_eq!(home["name"], "Home");
    assert_eq!(home["root"]["layout"]["gap"], 12);
    assert_eq!(
        child_ids(&home["root"], "root"),
        ["col", "search-bar", "chip-row", "scroll"]
    );
    let title = node(&home["root"], "hungry-sam").unwrap();
    assert_eq!(title["text"], "Hungry, Sam?");
    assert_eq!(title["style"], "{type.title}");
    let ramen = node(&home["root"], "ramen").unwrap();
    assert_eq!(ramen["component"], "dish-card");
    assert_eq!(ramen["props"]["title"], "Miso Ramen");
    assert_eq!(ramen["props"]["meta"], "25 min · $12.00");
    assert_eq!(ramen["props"]["photo"], "placeholder:ramen");
    let text = flows(&dir);
    assert!(text.contains("start: home"), "{text}");
    assert!(
        text.contains("home/ramen: on tap, navigate to dish"),
        "{text}"
    );
    assert!(
        text.contains("dish/app-bar-leading: on tap, go back"),
        "{text}"
    );
    assert!(
        text.contains("dish/add: on tap, navigate to home"),
        "{text}"
    );
}

#[test]
fn a_part_with_its_own_gutter_loses_it_inside_a_padded_parent() {
    let dir = project("ios");
    drawn(
        &dir,
        "screen a\n  search-bar \"Find\"\n  col pad=16\n    search-bar#inner \"Find\"\n",
    );
    let a = screen(&dir, "a");
    let outer = &node(&a["root"], "search-bar").unwrap()["layout"]["padding"];
    assert_eq!(outer[1], "{space.md}");
    assert_eq!(node(&a["root"], "inner").unwrap()["layout"]["padding"], 0);
}

#[test]
fn a_color_change_reaches_every_mode_and_its_tints() {
    let dir = project("ios");
    drawn(&dir, "color.primary #0F766E\n");
    let output = protodactyl(dir.path())
        .args(["token", "list", "--json"])
        .output()
        .unwrap();
    let tokens = json_out(&output)["data"].clone();
    let value = |path: &str| {
        tokens
            .as_array()
            .unwrap()
            .iter()
            .find(|token| token["path"] == path)
            .unwrap()["value"]
            .clone()
    };
    assert_eq!(value("color.primary")["light"], "#0F766E");
    assert_eq!(value("color.primary")["dark"], "#0F766E");
    assert_eq!(value("color.tint")["light"], "#0F766E26");
    assert_eq!(value("color.on-primary")["light"], "#FFFFFF");
}

#[test]
fn edit_steps_change_add_move_remove_and_redraw() {
    let dir = project("ios");
    drawn(&dir, APP);
    drawn(
        &dir,
        r##"edit home
  > chip-row before search-bar
  + after hungry-sam
    body "Free delivery today" muted
  ~ hungry-sam "Hello" color=primary
  ~ tacos "Fish Tacos"
  - ramen
  + first scroll
    dish-card#salad salad "Salad" "20 min" -> dish
edit dish
  ~ add "Add to order" kind=tinted
  = rich-miso-broth
    caption "Broth" lines=2
"##,
    );
    clean(&dir);
    let home = screen(&dir, "home");
    assert_eq!(
        child_ids(&home["root"], "root"),
        ["col", "chip-row", "search-bar", "scroll"]
    );
    assert_eq!(
        child_ids(&home["root"], "col"),
        ["hungry-sam", "free-delivery-today"]
    );
    let title = node(&home["root"], "hungry-sam").unwrap();
    assert_eq!(title["text"], "Hello");
    assert_eq!(title["fill"], "{color.primary}");
    assert_eq!(child_ids(&home["root"], "scroll"), ["salad", "tacos"]);
    assert_eq!(
        node(&home["root"], "tacos").unwrap()["props"]["title"],
        "Fish Tacos"
    );
    let dish = screen(&dir, "dish");
    let add = node(&dish["root"], "add").unwrap();
    assert_eq!(add["props"]["label"], "Add to order");
    assert_eq!(add["variant"]["kind"], "tinted");
    let broth = node(&dish["root"], "rich-miso-broth").unwrap();
    assert_eq!(broth["style"], "{type.caption}");
    assert_eq!(broth["maxLines"], 2);
    let text = flows(&dir);
    assert!(!text.contains("home/ramen"), "{text}");
    assert!(
        text.contains("home/salad: on tap, navigate to dish"),
        "{text}"
    );
}

#[test]
fn a_state_edit_becomes_overrides_and_keeps_the_base_screen() {
    let dir = project("ios");
    drawn(&dir, APP);
    drawn(
        &dir,
        r##"edit dish@empty
  - scroll bar
  ~ app-bar-title "Nothing here"
  + into root
    col grow center gap=16
      headline "Your basket is empty" center
      btn#browse "Browse dishes" -> home
"##,
    );
    clean(&dir);
    let dish = screen(&dir, "dish");
    assert_eq!(
        child_ids(&dish["root"], "root"),
        ["app-bar", "scroll", "bar"]
    );
    let overrides = dish["states"]["empty"]["overrides"].as_array().unwrap();
    let ops: Vec<&str> = overrides
        .iter()
        .map(|ov| ov["op"].as_str().unwrap_or("set"))
        .collect();
    assert_eq!(ops, ["remove", "remove", "set", "add"]);
    assert_eq!(overrides[3]["target"], "root");
    assert_eq!(overrides[3]["index"], 1);
    assert!(flows(&dir).contains("dish/browse: on tap, navigate to home"));
    protodactyl(dir.path())
        .args(["render", "dish@empty", "--scale", "1"])
        .assert()
        .code(0);
    drawn(&dir, "drop dish@empty\n");
    assert!(screen(&dir, "dish")["states"].get("empty").is_none());
    assert!(!flows(&dir).contains("dish/browse"));
}

#[test]
fn a_ready_made_part_wins_over_a_type_style_of_the_same_name() {
    let dir = project("ios");
    drawn(&dir, "screen home iphone-15\n  large-title \"Hungry\"\n");
    clean(&dir);
    let home = screen(&dir, "home");
    assert_eq!(home["root"]["children"][0]["safeArea"][0], "top");
    assert_eq!(
        node(&home["root"], "large-title-title").unwrap()["text"],
        "Hungry"
    );
}

#[test]
fn drawing_a_screen_again_keeps_its_states_and_drops_links_to_removed_elements() {
    let dir = project("ios");
    drawn(&dir, APP);
    drawn(
        &dir,
        "edit dish@busy\n  ~ add \"Adding\"\n  ~ rich-miso-broth hidden\n",
    );
    drawn(
        &dir,
        "screen dish\n  large-title \"Dish\"\n  bar\n    btn#add \"Add\"\n",
    );
    clean(&dir);
    let dish = screen(&dir, "dish");
    assert_eq!(dish["device"], "web-mobile");
    let overrides = dish["states"]["busy"]["overrides"].as_array().unwrap();
    assert_eq!(overrides.len(), 1);
    assert_eq!(overrides[0]["target"], "add");
    let text = flows(&dir);
    assert!(!text.contains("app-bar-leading"), "{text}");
    assert!(
        text.contains("dish/add: on tap, navigate to home"),
        "{text}"
    );
}

#[test]
fn a_component_edit_reaches_every_use() {
    let dir = project("ios");
    drawn(&dir, APP);
    drawn(
        &dir,
        "edit dish-card\n  ~ dish-card pad=8\n  + after caption\n    label $price color=primary\nedit home\n  ~ ramen price=\"$12.00\"\n",
    );
    clean(&dir);
    let output = protodactyl(dir.path())
        .args(["component", "show", "dish-card", "--json"])
        .output()
        .unwrap();
    let component = json_out(&output)["data"]["component"].clone();
    assert_eq!(component["base"]["layout"]["padding"], 8);
    assert_eq!(component["props"]["price"]["type"], "text");
    let home = screen(&dir, "home");
    assert_eq!(
        node(&home["root"], "ramen").unwrap()["props"]["price"],
        "$12.00"
    );
}

#[test]
fn fill_is_full_width_and_padding_on_a_text_adds_a_container() {
    let dir = project("ios");
    drawn(
        &dir,
        "screen a\n  body \"Free\" muted pad=0,16\n  bar\n    btn#go \"Go\" fill\n",
    );
    clean(&dir);
    let a = screen(&dir, "a");
    assert_eq!(child_ids(&a["root"], "root"), ["free-pad", "bar"]);
    let holder = node(&a["root"], "free-pad").unwrap();
    assert_eq!(
        holder["layout"]["padding"],
        serde_json::json!([0, 16, 0, 16])
    );
    assert_eq!(holder["children"][0]["id"], "free");
    let go = node(&a["root"], "go").unwrap();
    assert_eq!(go["size"]["w"], "fill");
    assert_ne!(go["size"]["h"], "fill");
    let said = refused(&dir, "edit a\n  ~ free pad=8\n");
    assert!(
        said.contains("line 2: \"free\" is not a container"),
        "{said}"
    );
    assert!(said.contains("col#free-pad pad=..."), "{said}");
}

#[test]
fn root_names_the_outermost_element_of_a_component() {
    let dir = project("ios");
    drawn(&dir, APP);
    drawn(
        &dir,
        "edit dish-card\n  ~ root gap=8\n  + first root\n    icon heart\n",
    );
    clean(&dir);
    let output = protodactyl(dir.path())
        .args(["component", "show", "dish-card", "--json"])
        .output()
        .unwrap();
    let base = json_out(&output)["data"]["component"]["base"].clone();
    assert_eq!(base["layout"]["gap"], 8);
    assert_eq!(base["children"][0]["type"], "icon");
}

#[test]
fn mistakes_name_the_line_and_suggest_the_fix() {
    let dir = project("ios");
    let unknown = refused(&dir, "screen a\n  colum gap=8\n    body \"Hi\"\n");
    assert!(
        unknown.contains("line 2: unknown element \"colum\""),
        "{unknown}"
    );
    assert!(unknown.contains("did you mean \"col\"?"), "{unknown}");
    let attribute = refused(&dir, "screen a\n  col gapp=8\n");
    assert!(
        attribute.contains("line 2: unknown attribute \"gapp\""),
        "{attribute}"
    );
    assert!(attribute.contains("did you mean \"gap\"?"), "{attribute}");
    let token = refused(&dir, "screen a\n  body \"Hi\" color=primry\n");
    assert!(token.contains("unknown color token \"primry\""), "{token}");
    assert!(token.contains("did you mean \"primary\"?"), "{token}");
    let icon = refused(&dir, "screen a\n  icon hous\n");
    assert!(
        icon.contains("line 2: \"hous\" is not a bundled icon"),
        "{icon}"
    );
    let twice = refused(&dir, "screen a\n  body#x \"A\"\n  body#x \"B\"\n");
    assert!(
        twice.contains("line 3: the id \"x\" is already used here"),
        "{twice}"
    );
    let nested = refused(&dir, "screen a\n  body \"A\"\n    body \"B\"\n");
    assert!(
        nested.contains("line 3: body cannot hold other elements"),
        "{nested}"
    );
    let quote = refused(&dir, "screen a\n  body \"A\n");
    assert!(quote.contains("line 2: a quote is not closed"), "{quote}");
    drawn(&dir, "screen a\n  body \"A\"\n");
    let missing = refused(&dir, "edit a\n  ~ b \"B\"\n");
    assert!(
        missing.contains("line 2: there is no element \"b\""),
        "{missing}"
    );
    let step = refused(&dir, "edit a\n  body \"B\"\n");
    assert!(
        step.contains("line 2: \"body\" does not start an edit"),
        "{step}"
    );
    let top = refused(&dir, "scren a\n");
    assert!(top.contains("line 1: unknown statement \"scren\""), "{top}");
    assert_eq!(child_ids(&screen(&dir, "a")["root"], "root"), ["a"]);
}

#[test]
fn a_failed_sketch_and_a_dry_run_write_nothing() {
    let dir = project("ios");
    refused(&dir, "screen a\n  body \"A\"\nscreen b\n  nope\n");
    let listed = || {
        let output = protodactyl(dir.path())
            .args(["screen", "list", "--json"])
            .output()
            .unwrap();
        json_out(&output)["data"].as_array().unwrap().len()
    };
    assert_eq!(listed(), 0);
    let output = protodactyl(dir.path())
        .args(["sketch", "-", "--dry-run"])
        .write_stdin("screen a\n  body \"A\"\n")
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("screens/a.json"));
    assert_eq!(listed(), 0);
}

#[test]
fn the_command_renders_what_changed_and_lists_ids() {
    let dir = project("ios");
    let output = protodactyl(dir.path())
        .args(["sketch", "-"])
        .write_stdin(APP)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(output.status.success(), "{text}");
    for file in ["home.png", "dish.png"] {
        assert!(text.contains(&format!("rendered design/.protodactyl/renders/{file}")));
        assert!(
            dir.path()
                .join("design/.protodactyl/renders")
                .join(file)
                .is_file()
        );
    }
    assert!(text.contains("ids of home:"), "{text}");
    assert!(text.contains("    chip-row (+"), "{text}");
    assert!(text.contains("      ramen (dish-card)"), "{text}");
    let output = protodactyl(dir.path())
        .args(["sketch", "-"])
        .write_stdin("edit dish\n  ~ add \"Order\"\n")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(
        text.contains("rendered design/.protodactyl/renders/dish.png"),
        "{text}"
    );
    assert!(!text.contains("home.png"), "{text}");
    assert!(!text.contains("ids of"), "{text}");
    let output = protodactyl(dir.path())
        .args(["sketch", "--ids", "dish"])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(text.contains("      add (button)"), "{text}");
}

#[test]
fn a_sketch_is_one_undo_step() {
    let dir = project("ios");
    drawn(&dir, APP);
    drawn(&dir, "edit dish\n  ~ add \"Order\"\nedit home\n  - tacos\n");
    protodactyl(dir.path()).arg("undo").assert().code(0);
    let dish = screen(&dir, "dish");
    assert_eq!(
        node(&dish["root"], "add").unwrap()["props"]["label"],
        "Add to basket"
    );
    assert!(node(&screen(&dir, "home")["root"], "tacos").is_some());
}

#[test]
fn the_same_sketch_works_on_the_material_kit() {
    let dir = project("material3");
    let app = APP.replace("web-mobile", "pixel-8");
    drawn(&dir, &app);
    clean(&dir);
    drawn(
        &dir,
        "edit home\n  + into scroll\n    row gap=8\n      icon heart color=primary\n      body \"Saved\" grow\n      btn \"Open\" kind=tonal hug\n",
    );
    clean(&dir);
    protodactyl(dir.path())
        .args(["render", "--all", "--scale", "1"])
        .assert()
        .code(0);
}

fn export(dir: &tempfile::TempDir, extra: &[&str]) -> String {
    let output = protodactyl(dir.path())
        .args(["token", "export", "--out", "app/theme/tokens.css"])
        .args(extra)
        .output()
        .unwrap();
    assert!(output.status.success());
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn the_web_theme_file_carries_the_mockup_font() {
    let dir = project("ios");
    let fonts = dir.path().join("app/theme/fonts");
    let css = || std::fs::read_to_string(dir.path().join("app/theme/tokens.css")).unwrap();
    export(&dir, &["--no-fonts"]);
    assert!(css().starts_with(":root {"));
    assert!(!fonts.exists());
    let printed = export(&dir, &["--dry-run"]);
    assert!(printed.starts_with("@font-face { font-family: \"Inter\"; font-weight: 400;"));
    assert!(!fonts.exists());
    let said = export(&dir, &[]);
    assert!(
        said.contains("wrote 4 font files to app/theme/fonts"),
        "{said}"
    );
    let text = css();
    for (weight, file) in [
        (400, "Regular"),
        (500, "Medium"),
        (600, "SemiBold"),
        (700, "Bold"),
    ] {
        let rule = format!(
            "@font-face {{ font-family: \"Inter\"; font-weight: {weight}; font-style: normal; src: url(\"fonts/Inter-{file}.ttf\"); }}"
        );
        assert!(text.contains(&rule), "{rule}");
        let bytes = std::fs::read(fonts.join(format!("Inter-{file}.ttf"))).unwrap();
        assert!(bytes.len() > 100_000);
    }
    assert!(text.contains("\n:root {"));
    protodactyl(dir.path())
        .args([
            "token",
            "export",
            "--target",
            "rn",
            "--out",
            "app/rn/tokens.ts",
        ])
        .assert()
        .code(0);
    assert!(!dir.path().join("app/rn/fonts").exists());
}
