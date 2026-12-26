mod common;

use common::{copy_fixture, json_out, protodactyl};

#[test]
fn render_writes_png_with_density_scale() {
    let d = copy_fixture("basic");
    let v = json_out(
        &protodactyl(d.path())
            .args(["render", "login", "--json"])
            .output()
            .unwrap(),
    );
    assert_eq!(v["data"]["width"], 1082);
    assert_eq!(v["data"]["scale"], 2.625);
    let f = d.path().join("design/.protodactyl/renders/login.png");
    assert!(std::fs::read(&f).unwrap().starts_with(b"\x89PNG"));
}

#[test]
fn render_all_lists_every_screen_and_state() {
    let d = copy_fixture("basic");
    let v = json_out(
        &protodactyl(d.path())
            .args(["render", "--all", "--json"])
            .output()
            .unwrap(),
    );
    let files: Vec<String> = serde_json::from_value(v["data"]["files"].clone()).unwrap();
    assert!(files.windows(2).all(|pair| pair[0] <= pair[1]));
    assert!(files.iter().any(|f| f.ends_with("login@error.png")));
    assert!(files.iter().any(|f| f.ends_with("home.png")));
}

#[test]
fn inspect_json_has_boxes_and_tokens() {
    let d = copy_fixture("basic");
    let v = json_out(
        &protodactyl(d.path())
            .args(["inspect", "login", "--node", "submit", "--json"])
            .output()
            .unwrap(),
    );
    assert_eq!(v["data"]["root"]["id"], "submit");
    assert_eq!(v["data"]["root"]["tokens"]["fill"], "color.primary");
    assert_eq!(v["data"]["root"]["box"][3].as_i64(), Some(48));
}

#[test]
fn render_writes_svg_to_requested_path() {
    let d = copy_fixture("basic");
    let out = d.path().join("artifacts/login.svg");
    let o = protodactyl(d.path())
        .args(["render", "login", "--format", "svg", "--out"])
        .arg(&out)
        .arg("--json")
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0));
    assert!(std::fs::read(&out).unwrap().starts_with(b"<svg"));
}

#[test]
fn inspect_tree_lists_nodes() {
    let d = copy_fixture("basic");
    let o = protodactyl(d.path())
        .args(["inspect", "login", "--format", "tree"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0));
    assert!(
        String::from_utf8(o.stdout)
            .unwrap()
            .contains("submit frame")
    );
}

#[test]
fn inspect_unknown_state_uses_state_not_found() {
    let d = copy_fixture("basic");
    let o = protodactyl(d.path())
        .args(["inspect", "login@missing", "--json"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2));
    assert_eq!(json_out(&o)["error"]["code"], "STATE_NOT_FOUND");
}

#[test]
fn render_missing_asset_fails_cleanly() {
    let d = copy_fixture("render");
    std::fs::remove_file(d.path().join("design/assets/icons/star.svg")).unwrap();
    let o = protodactyl(d.path())
        .args(["render", "effects-cases", "--json"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(10));
    assert!(
        !d.path()
            .join("design/.protodactyl/renders/effects-cases.png")
            .exists()
    );
}

#[test]
fn render_warns_on_missing_font() {
    let d = copy_fixture("render");
    let v = json_out(
        &protodactyl(d.path())
            .args(["render", "font-cases", "--json"])
            .output()
            .unwrap(),
    );
    assert!(v["warnings"].to_string().contains("Roboto"));
    let warning = &v["warnings"][0];
    assert_eq!(warning["severity"], "warning");
    assert_eq!(warning["code"], "FONT_FALLBACK");
    assert_eq!(warning["file"], "protodactyl.json");
    assert!(warning["at"].is_null());
    assert_eq!(
        warning["hint"],
        "declare the font in protodactyl.json fonts"
    );
}

fn insert_hidden_ghost(dir: &std::path::Path) {
    let path = dir.join("design/screens/login.json");
    let mut screen: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let children = screen["root"]["children"].as_array_mut().unwrap();
    let position = children.iter().position(|c| c["id"] == "title").unwrap() + 1;
    children.insert(
        position,
        serde_json::json!({
            "id": "ghost",
            "type": "rect",
            "visible": false,
            "size": {"w": 10, "h": 10}
        }),
    );
    std::fs::write(&path, serde_json::to_vec_pretty(&screen).unwrap()).unwrap();
}

fn find_box<'a>(node: &'a serde_json::Value, id: &str) -> Option<&'a serde_json::Value> {
    if node["id"] == id {
        return Some(node);
    }
    node["children"]
        .as_array()?
        .iter()
        .find_map(|child| find_box(child, id))
}

#[test]
fn inspect_pairs_nodes_by_id_when_a_hidden_node_comes_first() {
    let d = copy_fixture("basic");
    insert_hidden_ghost(d.path());
    let whole = json_out(
        &protodactyl(d.path())
            .args(["inspect", "login", "--json"])
            .output()
            .unwrap(),
    );
    let root = &whole["data"]["root"];
    assert!(find_box(root, "ghost").is_none());
    let email = find_box(root, "email").unwrap();
    assert_eq!(email["type"], "frame");
    assert!(!email["children"].as_array().unwrap().is_empty());
    let spacer = find_box(root, "spacer").unwrap();
    assert!(spacer["tokens"].get("layout.gap").is_none());
    let submit = find_box(root, "submit").unwrap();
    assert_eq!(submit["tokens"]["fill"], "color.primary");

    let single = json_out(
        &protodactyl(d.path())
            .args(["inspect", "login", "--node", "submit", "--json"])
            .output()
            .unwrap(),
    );
    assert_eq!(single["data"]["root"]["id"], "submit");
    assert_eq!(single["data"]["root"]["tokens"]["fill"], "color.primary");
    assert_eq!(single["data"]["root"]["box"][3].as_i64(), Some(48));

    let tree = protodactyl(d.path())
        .args(["inspect", "login", "--format", "tree"])
        .output()
        .unwrap();
    let text = String::from_utf8(tree.stdout).unwrap();
    assert!(text.contains("submit frame"));
    assert!(!text.contains("ghost"));
}

#[test]
fn inspect_succeeds_when_an_image_asset_is_missing() {
    let d = copy_fixture("render");
    std::fs::remove_file(d.path().join("design/assets/icons/star.svg")).unwrap();
    std::fs::remove_file(d.path().join("design/assets/images/photo.png")).unwrap();
    let o = protodactyl(d.path())
        .args(["inspect", "effects-cases", "--json"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0));
    let v = json_out(&o);
    assert!(find_box(&v["data"]["root"], "star").is_some());
}

fn error_code(output: &std::process::Output) -> String {
    json_out(output)["error"]["code"]
        .as_str()
        .unwrap()
        .to_string()
}

#[test]
fn svg_rejects_frame_and_no_system_ui() {
    let d = copy_fixture("basic");
    for flag in ["--frame", "--no-system-ui"] {
        let o = protodactyl(d.path())
            .args(["render", "login", "--format", "svg", flag, "--json"])
            .output()
            .unwrap();
        assert_ne!(o.status.code(), Some(0), "{flag}");
        assert_eq!(error_code(&o), "INVALID_VALUE", "{flag}");
        assert_eq!(
            json_out(&o)["error"]["message"],
            "--frame and --no-system-ui apply to png output only"
        );
    }
    assert!(!d.path().join("design/.protodactyl").exists());
}

#[test]
fn svg_size_follows_scale_without_rasterising() {
    let d = copy_fixture("basic");
    let out = d.path().join("login.svg");
    let o = protodactyl(d.path())
        .args([
            "render", "login", "--format", "svg", "--scale", "2", "--out",
        ])
        .arg(&out)
        .arg("--json")
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0));
    let v = json_out(&o);
    let svg = String::from_utf8(std::fs::read(&out).unwrap()).unwrap();
    let width = v["data"]["width"].as_u64().unwrap();
    let height = v["data"]["height"].as_u64().unwrap();
    assert!(svg.contains(&format!("width=\"{width}\" height=\"{height}\"")));
}

#[test]
fn out_extension_selects_the_format_when_none_is_given() {
    let d = copy_fixture("basic");
    let svg = d.path().join("a.svg");
    let png = d.path().join("a.png");
    assert_eq!(
        protodactyl(d.path())
            .args(["render", "login", "--out"])
            .arg(&svg)
            .output()
            .unwrap()
            .status
            .code(),
        Some(0)
    );
    assert_eq!(
        protodactyl(d.path())
            .args(["render", "login", "--out"])
            .arg(&png)
            .output()
            .unwrap()
            .status
            .code(),
        Some(0)
    );
    assert!(std::fs::read(&svg).unwrap().starts_with(b"<svg"));
    assert!(std::fs::read(&png).unwrap().starts_with(b"\x89PNG"));
}

#[test]
fn out_extension_contradicting_explicit_format_is_invalid() {
    let d = copy_fixture("basic");
    let out = d.path().join("a.svg");
    let o = protodactyl(d.path())
        .args(["render", "login", "--format", "png", "--json", "--out"])
        .arg(&out)
        .output()
        .unwrap();
    assert_ne!(o.status.code(), Some(0));
    assert_eq!(error_code(&o), "INVALID_VALUE");
    let message = json_out(&o)["error"]["message"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        message.ends_with("a.svg does not match --format png"),
        "{message}"
    );
    assert!(message.starts_with("--out "));
    assert!(!out.exists());
}
