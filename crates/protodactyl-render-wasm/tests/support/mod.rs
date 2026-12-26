pub const MANIFEST: &str = include_str!("../../../../fixtures/basic/design/protodactyl.json");
pub const TOKENS: &str = include_str!("../../../../fixtures/basic/design/tokens.json");
pub const FLOWS: &str = include_str!("../../../../fixtures/basic/design/flows.json");
pub const LOGIN: &str = include_str!("../../../../fixtures/basic/design/screens/login.json");
pub const HOME: &str = include_str!("../../../../fixtures/basic/design/screens/home.json");
pub const BUTTON: &str = include_str!("../../../../fixtures/basic/design/components/button.json");
pub const TEXT_FIELD: &str =
    include_str!("../../../../fixtures/basic/design/components/text-field.json");
pub const GOLDEN_LOGIN: &[u8] =
    include_bytes!("../../../protodactyl-render/tests/golden/login@1x.png");

pub fn files_json() -> String {
    format!(
        r#"{{"protodactyl.json":{MANIFEST},"tokens.json":{TOKENS},"flows.json":{FLOWS},"screens/login.json":{LOGIN},"screens/home.json":{HOME},"components/button.json":{BUTTON},"components/text-field.json":{TEXT_FIELD}}}"#
    )
}

pub const GOLDEN_LOGIN_FRAME: &[u8] =
    include_bytes!("../../../protodactyl-render/tests/golden/login.frame@1x.png");
pub const GOLDEN_LOGIN_3X: &[u8] =
    include_bytes!("../../../protodactyl-render/tests/golden/login@3x.png");
pub const GOLDEN_LOGIN_DARK: &[u8] =
    include_bytes!("../../../protodactyl-render/tests/golden/login.dark@1x.png");

pub const STAR_SVG: &[u8] =
    include_bytes!("../../../../fixtures/render/design/assets/icons/star.svg");

pub fn files_with_tile_json() -> String {
    let mut files: serde_json::Value = serde_json::from_str(&files_json()).unwrap();
    files["components/tile.json"] = serde_json::json!({
        "schema": "protodactyl/1",
        "id": "tile",
        "props": {"icon": {"type": "icon", "default": null}},
        "base": {
            "id": "tile",
            "type": "frame",
            "size": {"w": 40, "h": 40},
            "children": [
                {"id": "glyph", "type": "icon", "src": "{props.icon}", "size": {"w": 24, "h": 24}}
            ]
        }
    });
    files["screens/login.json"]["root"]["children"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({
            "id": "tile1",
            "type": "instance",
            "component": "tile",
            "props": {"icon": "icons/star.svg"}
        }));
    files.to_string()
}

pub fn render_design_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/render/design")
}

fn collect_files(
    root: &std::path::Path,
    dir: &std::path::Path,
    out: &mut Vec<(String, std::path::PathBuf)>,
) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect_files(root, &path, out);
        } else {
            let relative = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            out.push((relative, path));
        }
    }
}

pub fn render_project_files_json() -> String {
    let root = render_design_dir();
    let mut found = Vec::new();
    collect_files(&root, &root, &mut found);
    let mut files = serde_json::Map::new();
    for (relative, path) in found {
        if relative.ends_with(".json") && !relative.starts_with("assets/") {
            let text = std::fs::read_to_string(path).unwrap();
            files.insert(relative, serde_json::from_str(&text).unwrap());
        }
    }
    serde_json::Value::Object(files).to_string()
}

pub fn render_project_assets() -> Vec<(String, Vec<u8>)> {
    let root = render_design_dir();
    let mut found = Vec::new();
    collect_files(&root, &root, &mut found);
    found
        .into_iter()
        .filter(|(relative, _)| relative.starts_with("assets/"))
        .map(|(relative, path)| (relative, std::fs::read(path).unwrap()))
        .collect()
}

pub fn read_golden(name: &str) -> Vec<u8> {
    std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../protodactyl-render/tests/golden")
            .join(format!("{name}.png")),
    )
    .unwrap()
}
