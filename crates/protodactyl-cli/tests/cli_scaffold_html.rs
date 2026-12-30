mod common;

use common::{json_out, protodactyl};

const APP: &str = r##"component dish-card
  row pad=12 gap=12 bg=surface r=lg shadow=sm
    img $photo 72x72 r=md
    col gap=2 grow
      label $title
      caption $meta muted lines=1
screen home web-mobile gap=12
  col pad=24,16,8
    title "Hungry <Sam> & co"
  search-bar "Search dishes"
  chip-row All|Ramen
  scroll pad=16 gap=12
    dish-card#ramen ramen "Miso Ramen" "25 min" -> dish
    dish-card#tacos tacos "Street Tacos" "30 min"
screen dish web-mobile
  app-bar "Miso Ramen" -> back
  scroll pad=16 gap=16
    img food/ramen h=200 r=lg
    row gap=8
      icon heart color=primary
      body "Rich miso broth" muted grow
  bar
    btn#add "Add to basket" -> state:empty
edit dish@empty
  - scroll
  + before bar
    col grow center
      headline "Nothing here" center
"##;

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    protodactyl(dir.path())
        .args(["init", "--kit", "ios", "--target", "web"])
        .assert()
        .code(0);
    protodactyl(dir.path())
        .args(["sketch", "-", "--no-render"])
        .write_stdin(APP)
        .assert()
        .code(0);
    dir
}

fn read(dir: &tempfile::TempDir, file: &str) -> String {
    std::fs::read_to_string(dir.path().join(file)).unwrap_or_else(|_| panic!("no {file}"))
}

#[test]
fn every_screen_becomes_a_page_with_shared_styles_tokens_and_fonts() {
    let dir = project();
    let output = protodactyl(dir.path())
        .args(["scaffold", "html", "--json"])
        .output()
        .unwrap();
    let files = json_out(&output)["data"]["files"].clone();
    for file in ["index.html", "dish.html", "screens.css", "tokens.css"] {
        assert!(files.as_array().unwrap().contains(&file.into()), "{files}");
    }
    assert!(dir.path().join("fonts/Inter-Regular.ttf").is_file());
    let home = read(&dir, "index.html");
    assert!(home.starts_with("<!doctype html>\n<html lang=\"en\" data-theme=\"light\">"));
    assert!(home.contains("<title>Home</title>"));
    assert!(home.contains("<link rel=\"stylesheet\" href=\"tokens.css\">"));
    assert!(home.contains("<link rel=\"stylesheet\" href=\"screens.css\">"));
    assert!(home.contains(" data-mock-id=\"hungry-sam-co\">Hungry &lt;Sam&gt; &amp; co</p>"));
    assert!(home.contains("<a class=\"dish-card\" data-mock-id=\"ramen\" href=\"dish.html\">"));
    assert!(home.contains("<div class=\"dish-card\" data-mock-id=\"tacos\">"));
    assert!(home.contains(
        "<p class=\"type-label dish-card-label\" data-mock-id=\"tacos.label\">Street Tacos</p>"
    ));
    assert!(home.contains("role=\"img\" aria-label=\"ramen\""));
    assert!(home.contains(
        "<input class=\"type-body search-bar-placeholder\" data-mock-id=\"search-bar-placeholder\" placeholder=\"Search dishes\">"
    ));
    assert!(!home.contains("role=\"textbox\""));
    assert!(home.contains(
        "<button class=\"chip-row-chip\" data-mock-id=\"chip-row-chip-1\" type=\"button\">"
    ));
    assert!(!home.contains("<script>"));
    let css = read(&dir, "screens.css");
    assert_eq!(css.matches("\n.dish-card {").count(), 1);
    let card = css.split("\n.dish-card {\n").nth(1).unwrap();
    let card = card.split('}').next().unwrap();
    for line in [
        "  display: flex;\n",
        "  align-items: center;\n",
        "  gap: 12px;\n",
        "  padding: 12px;\n",
        "  flex-shrink: 0;\n",
        "  align-self: stretch;\n",
        "  background: var(--color-surface);\n",
        "  border-radius: var(--radius-lg);\n",
        "  box-shadow: var(--elevation-sm);\n",
    ] {
        assert!(card.contains(line), "{line}: {card}");
    }
    assert!(
        css.contains("  white-space: nowrap;\n  overflow: hidden;\n  text-overflow: ellipsis;\n")
    );
    assert!(css.contains("  outline: 1px solid var(--color-primary);\n  outline-offset: -1px;\n"));
    assert!(css.contains("  overflow: hidden auto;\n"));
    assert!(css.contains("  width: 100%;\n  height: 100dvh;\n"));
}

#[test]
fn states_links_icons_and_photos_are_written() {
    let dir = project();
    protodactyl(dir.path())
        .args([
            "scaffold",
            "html",
            "--out",
            "web",
            "--stylesheet",
            "styles.css",
        ])
        .assert()
        .code(0);
    let dish = read(&dir, "web/dish.html");
    assert!(dish.contains("<link rel=\"stylesheet\" href=\"styles.css\">"));
    assert!(dish.contains("data-mock-id=\"app-bar-leading\" href=\"index.html\""));
    assert!(dish.contains("data-mock-id=\"add\" href=\"dish.html?state=empty\""));
    assert!(dish.contains("<svg class=\"icon\" data-mock-id=\"icon\" viewBox=\"0 0 24 24\""));
    assert!(dish.contains("stroke=\"currentColor\""));
    let (base, state) = dish.split_once("<template data-state=\"empty\">").unwrap();
    assert!(base.contains("Rich miso broth") && !base.contains("Nothing here"));
    assert!(state.contains("Nothing here") && !state.contains("Rich miso broth"));
    assert!(state.contains("</template>\n<script>"));
    let source = dish.split("<img").nth(1).unwrap();
    let source = source.split("src=\"").nth(1).unwrap();
    let source = source.split('"').next().unwrap();
    assert!(source.starts_with("images/"), "{source}");
    assert!(
        std::fs::metadata(dir.path().join("web").join(source))
            .unwrap()
            .len()
            > 1000
    );
    assert!(dir.path().join("web/fonts/Inter-Bold.ttf").is_file());
    let manifest = read(&dir, "design/protodactyl.json");
    assert!(
        manifest.contains("\"home\": \"web/index.html\""),
        "{manifest}"
    );
    assert!(manifest.contains("\"dish@empty\": \"web/dish.html?state=empty\""));
}

#[test]
fn changed_pages_and_recorded_addresses_are_kept_unless_forced() {
    let dir = project();
    let run = |extra: &[&str]| {
        protodactyl(dir.path())
            .args(["scaffold", "html"])
            .args(extra)
            .output()
            .unwrap()
    };
    assert!(run(&[]).status.success());
    assert!(run(&[]).status.success());
    protodactyl(dir.path())
        .args(["scaffold", "web", "home", "--url", "http://localhost:3000/"])
        .assert()
        .code(0);
    std::fs::write(dir.path().join("index.html"), "mine").unwrap();
    let refused = run(&[]);
    assert_eq!(refused.status.code(), Some(1));
    let said = String::from_utf8_lossy(&refused.stderr).into_owned();
    assert!(said.contains("index.html would be overwritten"), "{said}");
    assert!(said.contains("--force"), "{said}");
    assert_eq!(read(&dir, "index.html"), "mine");
    assert!(run(&["--out", "other"]).status.success());
    assert!(read(&dir, "design/protodactyl.json").contains("\"home\": \"http://localhost:3000/\""));
    assert!(run(&["--force"]).status.success());
    assert!(read(&dir, "index.html").starts_with("<!doctype html>"));
    assert!(read(&dir, "design/protodactyl.json").contains("\"home\": \"index.html\""));
    for bad in [
        &["--out", "design/web"][..],
        &["--stylesheet", "tokens.css"],
        &["--stylesheet", "a.txt"],
    ] {
        assert_eq!(run(bad).status.code(), Some(1), "{bad:?}");
    }
}

#[test]
#[ignore]
fn edge_generated_pages_match_the_mockup() {
    let dir = project();
    protodactyl(dir.path())
        .args(["scaffold", "html"])
        .assert()
        .code(0);
    let output = protodactyl(dir.path())
        .args(["compare", "--all", "--target", "web", "--json"])
        .output()
        .unwrap();
    let value = json_out(&output);
    assert_eq!(output.status.code(), Some(0), "{value}");
    let rows = value["data"]["reports"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    for row in rows {
        assert_eq!(row["summary"]["errors"], 0, "{row}");
        assert_eq!(row["summary"]["warnings"], 0, "{row}");
    }
}

#[test]
#[ignore]
fn edge_pages_can_be_written_and_checked_in_one_command() {
    let dir = project();
    let output = protodactyl(dir.path())
        .args(["scaffold", "html", "--check"])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    assert_eq!(output.status.code(), Some(0), "{text}");
    assert!(
        text.contains("checked: all 3 pages match the mockup"),
        "{text}"
    );
    assert!(text.contains("no outside request"), "{text}");
}

#[test]
#[ignore]
fn edge_pages_with_one_stylesheet_match_the_mockup() {
    let dir = project();
    protodactyl(dir.path())
        .args(["scaffold", "html", "--check", "--one-stylesheet"])
        .assert()
        .code(0);
}

#[test]
fn the_tokens_can_live_in_the_shared_stylesheet() {
    let dir = project();
    let args = [
        "scaffold",
        "html",
        "--stylesheet",
        "styles.css",
        "--one-stylesheet",
    ];
    for _ in 0..2 {
        protodactyl(dir.path()).args(args).assert().code(0);
    }
    let css = read(&dir, "styles.css");
    assert!(css.contains("--color-primary:"));
    assert!(css.contains("@font-face"));
    assert_eq!(css.matches("box-sizing: border-box").count(), 1);
    assert!(!dir.path().join("tokens.css").exists());
    let home = read(&dir, "index.html");
    assert_eq!(home.matches("rel=\"stylesheet\"").count(), 1);
}

const MOVING: &str = r##"screen home web-mobile
  app-bar "Orders"
  col#list pad=16 gap=12 enter=slide-up:300:stagger=60
    box#a h=60 w=fill bg=surface-container r=md -> order
    box#b h=60 w=fill bg=surface-container r=md press=scale -> order
  row#track h=4 bg=surface-container
    box#bar 80x4 bg=primary loop=slide
  row#busy pad=16 gap=16
    spinner
    box#shine 100x20 bg=surface-container loop=shimmer
    box#hop 20x20 bg=primary loop=bounce enter=pop
screen order web-mobile
  app-bar "Order" -> back
  col pad=16 gap=12
    box#knob 40x40 bg=primary r=full -> state:on
edit order@on
  ~ knob w=80 h=80
"##;

fn moving() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    protodactyl(dir.path())
        .args(["init", "--kit", "ios", "--target", "web"])
        .assert()
        .code(0);
    protodactyl(dir.path())
        .args(["sketch", "-", "--no-render"])
        .write_stdin(MOVING)
        .assert()
        .code(0);
    dir
}

#[test]
fn generated_pages_move_like_the_mockup() {
    let dir = moving();
    protodactyl(dir.path())
        .args(["scaffold", "html"])
        .assert()
        .code(0);
    let home = read(&dir, "index.html");
    assert!(
        home.contains("data-mock-id=\"a\" style=\"--i: 0\""),
        "{home}"
    );
    assert!(
        home.contains("data-mock-id=\"b\" style=\"--i: 1\""),
        "{home}"
    );
    assert!(home.contains(" press-scale\""), "{home}");
    assert!(home.contains("<script src=\"motion.js\"></script>"));
    let css = read(&dir, "screens.css");
    for part in [
        "  animation: enter-slide-up 300ms cubic-bezier(0.05, 0.7, 0.1, 1) calc(0ms + var(--i) * 60ms) backwards;\n",
        "loop-spin 1000ms linear 0ms infinite",
        "@keyframes enter-slide-up",
        "@keyframes loop-shimmer",
        ".press-scale:active",
        "@view-transition { navigation: auto; }",
        "@media (prefers-reduced-motion: reduce)",
    ] {
        assert!(css.contains(part), "{part}: {css}");
    }
    assert_eq!(css.matches("@keyframes loop-spin").count(), 1);
    let script = read(&dir, "motion.js");
    for part in [
        "\"index order\": {",
        "\"kind\":\"push\"",
        "\"order order\": {",
        "\"kind\":\"smart\"",
    ] {
        assert!(script.contains(part), "{part}: {script}");
    }
}

#[test]
fn pages_without_links_or_motion_get_no_motion_code() {
    let dir = tempfile::tempdir().unwrap();
    protodactyl(dir.path())
        .args([
            "sketch",
            "-",
            "--no-render",
            "--kit",
            "ios",
            "--target",
            "web",
        ])
        .write_stdin("screen home web-mobile\n  title \"Hi\"\n")
        .assert()
        .code(0);
    protodactyl(dir.path())
        .args(["scaffold", "html"])
        .assert()
        .code(0);
    assert!(!dir.path().join("motion.js").exists());
    assert!(!read(&dir, "screens.css").contains("@"));
}

#[test]
#[ignore]
fn edge_moving_pages_are_compared_at_rest() {
    let dir = moving();
    let output = protodactyl(dir.path())
        .args(["scaffold", "html", "--check"])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    assert_eq!(output.status.code(), Some(0), "{text}");
    assert!(
        text.contains("checked: all 3 pages match the mockup"),
        "{text}"
    );
}
