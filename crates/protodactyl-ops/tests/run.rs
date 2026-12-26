use std::collections::BTreeMap;
use std::path::Path;

use protodactyl_model::validate::{Severity, validate};
use protodactyl_model::{ErrorCode, Project};
use protodactyl_ops::refs::references_to_token;
use protodactyl_ops::run::{WriteOpts, run_ops};
use serde_json::json;

fn copy_fixture(name: &str) -> tempfile::TempDir {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(name);
    let dir = tempfile::tempdir().unwrap();
    copy_dir(&source, dir.path());
    dir
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn ops(value: serde_json::Value) -> Vec<protodactyl_ops::Op> {
    serde_json::from_value(value).unwrap()
}

fn write() -> WriteOpts {
    WriteOpts {
        dry_run: false,
        restore: false,
        record: None,
        expect_rev: None,
        replace_assets_prefixes: Vec::new(),
    }
}

fn dry() -> WriteOpts {
    WriteOpts {
        dry_run: true,
        restore: false,
        record: None,
        expect_rev: None,
        replace_assets_prefixes: Vec::new(),
    }
}

const PNG: &[u8] = &[0x89, b'P', b'N', b'G'];
const ASSET: &str = "assets/images/imported/x.png";

fn add_image(src: &str) -> Vec<protodactyl_ops::Op> {
    ops(json!([{
        "op": "node.add", "screen": "login", "parent": "root",
        "node": {"id": "hero", "type": "image", "src": src}
    }]))
}

fn assets(files: &[(&str, &[u8])]) -> BTreeMap<String, Vec<u8>> {
    files
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_vec()))
        .collect()
}

fn design_json_text(root: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    fn walk(dir: &Path, prefix: &str, out: &mut Vec<(String, String)>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
            if entry.file_type().unwrap().is_dir() {
                walk(&entry.path(), &format!("{name}/"), out);
            } else if name.ends_with(".json") {
                out.push((name, std::fs::read_to_string(entry.path()).unwrap()));
            }
        }
    }
    walk(&root.join("design"), "", &mut out);
    out
}

#[test]
fn token_rename_rewrites_every_reference() {
    let dir = copy_fixture("token-refs");
    let project = Project::load(dir.path()).unwrap();
    let before = references_to_token(&project, "color.primary");
    for expected in [
        "tokens.json color.accent",
        "screens/home.json greeting.fill",
        "screens/home.json states.highlight.overrides[0]",
        "components/button.json button.fill",
        "components/button.json variantRules[0]",
    ] {
        assert!(
            before.iter().any(|r| r == expected),
            "{expected} missing from {before:?}"
        );
    }
    let files_before = design_json_text(dir.path());
    assert!(
        files_before
            .iter()
            .any(|(_, text)| text.contains("{color.primary}"))
    );

    run_ops(
        dir.path(),
        ops(json!([{"op":"token.rename","from":"color.primary","to":"color.brand"}])),
        &write(),
        &BTreeMap::new(),
    )
    .unwrap();

    let after = design_json_text(dir.path());
    for (name, text) in &after {
        assert!(!text.contains("{color.primary}"), "{name} still references");
    }
    for expected in ["tokens.json", "screens/home.json", "components/button.json"] {
        let text = &after.iter().find(|(n, _)| n == expected).unwrap().1;
        assert!(text.contains("{color.brand}"), "{expected}");
    }
    let home = &after
        .iter()
        .find(|(n, _)| n == "screens/home.json")
        .unwrap()
        .1;
    assert_eq!(home.matches("{color.brand}").count(), 2);
    let button = &after
        .iter()
        .find(|(n, _)| n == "components/button.json")
        .unwrap()
        .1;
    assert_eq!(button.matches("{color.brand}").count(), 2);
    let tokens = &after.iter().find(|(n, _)| n == "tokens.json").unwrap().1;
    assert_eq!(tokens.matches("{color.brand}").count(), 1);

    let reloaded = Project::load(dir.path()).unwrap();
    assert!(reloaded.tokens.get("color.primary").is_none());
    assert!(reloaded.tokens.get("color.brand").is_some());
    assert!(references_to_token(&reloaded, "color.primary").is_empty());
    assert_eq!(
        references_to_token(&reloaded, "color.brand").len(),
        before.len()
    );
    let diagnostics = validate(&reloaded);
    assert!(
        diagnostics.iter().all(|d| d.severity != Severity::Error),
        "{diagnostics:?}"
    );
}

#[test]
fn token_rename_to_existing_is_duplicate() {
    let dir = copy_fixture("token-refs");
    let before = design_json_text(dir.path());
    let error = run_ops(
        dir.path(),
        ops(json!([{"op":"token.rename","from":"color.primary","to":"color.surface"}])),
        &write(),
        &BTreeMap::new(),
    )
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::DuplicateId);
    assert_eq!(design_json_text(dir.path()), before);
    let error = run_ops(
        dir.path(),
        ops(json!([{"op":"token.rename","from":"color.nope","to":"color.fresh"}])),
        &write(),
        &BTreeMap::new(),
    )
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::TokenNotFound);
}

#[test]
fn run_ops_writes_assets_atomically() {
    let dir = copy_fixture("basic");
    let target = dir.path().join("design").join(ASSET);
    let login = dir.path().join("design/screens/login.json");
    let original = std::fs::read(&login).unwrap();

    let error = run_ops(
        dir.path(),
        add_image("images/imported/missing.png"),
        &write(),
        &assets(&[(ASSET, PNG)]),
    )
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::ValidationFailed);
    assert!(!target.exists());
    assert!(!dir.path().join("design/assets/images/imported").exists());
    assert_eq!(std::fs::read(&login).unwrap(), original);

    let outcome = run_ops(
        dir.path(),
        add_image("images/imported/x.png"),
        &write(),
        &assets(&[(ASSET, PNG)]),
    )
    .unwrap();
    assert_eq!(std::fs::read(&target).unwrap(), PNG);
    assert_ne!(std::fs::read(&login).unwrap(), original);
    let commit = outcome.commit.unwrap();
    assert!(commit.created.iter().any(|p| p == ASSET));
    assert!(commit.changed.iter().any(|p| p == "screens/login.json"));
    let reloaded = Project::load(dir.path()).unwrap();
    assert!(
        validate(&reloaded)
            .iter()
            .all(|d| d.severity != Severity::Error)
    );
    let hero = reloaded.screens["login"].root.find("hero").unwrap();
    assert_eq!(hero.src.as_deref(), Some("images/imported/x.png"));
    assert_eq!(std::fs::read(&target).unwrap(), PNG);
    assert!(
        reloaded
            .design_dir()
            .join("assets/images/imported/x.png")
            .is_file()
    );
}

#[test]
fn extra_file_outside_assets_is_rejected() {
    let dir = copy_fixture("basic");
    for key in [
        "screens/evil.json",
        "assets/../x.png",
        "assets",
        "other/x.png",
    ] {
        let error = run_ops(dir.path(), Vec::new(), &write(), &assets(&[(key, PNG)])).unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidValue, "{key}");
    }
    assert!(!dir.path().join("design/screens/evil.json").exists());
    assert!(!dir.path().join("design/x.png").exists());
}

#[test]
fn existing_asset_with_other_bytes_is_rejected() {
    let dir = copy_fixture("basic");
    let target = dir.path().join("design").join(ASSET);
    std::fs::create_dir_all(target.parent().unwrap()).unwrap();
    std::fs::write(&target, PNG).unwrap();
    let error = run_ops(
        dir.path(),
        Vec::new(),
        &write(),
        &assets(&[(ASSET, b"other")]),
    )
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidValue);
    assert_eq!(
        error.hint.as_deref(),
        Some("asset exists; choose another name")
    );
    assert_eq!(std::fs::read(&target).unwrap(), PNG);
    run_ops(dir.path(), Vec::new(), &write(), &assets(&[(ASSET, PNG)])).unwrap();
    assert_eq!(std::fs::read(&target).unwrap(), PNG);
}

fn write_replacing(prefix: &str) -> WriteOpts {
    WriteOpts {
        dry_run: false,
        restore: false,
        record: None,
        expect_rev: None,
        replace_assets_prefixes: vec![prefix.to_string()],
    }
}

#[test]
fn replace_prefix_lets_keys_under_it_overwrite() {
    let dir = copy_fixture("basic");
    let target = dir.path().join("design").join(ASSET);
    std::fs::create_dir_all(target.parent().unwrap()).unwrap();
    std::fs::write(&target, PNG).unwrap();
    run_ops(
        dir.path(),
        Vec::new(),
        &write_replacing("assets/images/imported/"),
        &assets(&[(ASSET, b"other")]),
    )
    .unwrap();
    assert_eq!(std::fs::read(&target).unwrap(), b"other");
}

#[test]
fn replace_prefix_does_not_cover_other_keys() {
    let dir = copy_fixture("basic");
    for (prefix, key) in [
        (
            "assets/images/imported/a/",
            "assets/images/imported/ab/x.png",
        ),
        (
            "assets/images/imported/a",
            "assets/images/imported/ab/x.png",
        ),
        ("assets/images/imported/", "assets/images/other/x.png"),
    ] {
        let target = dir.path().join("design").join(key);
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::write(&target, PNG).unwrap();
        let error = run_ops(
            dir.path(),
            Vec::new(),
            &write_replacing(prefix),
            &assets(&[(key, b"other")]),
        )
        .unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidValue, "{prefix} {key}");
        assert_eq!(
            error.hint.as_deref(),
            Some("asset exists; choose another name")
        );
        assert_eq!(std::fs::read(&target).unwrap(), PNG);
    }
}

#[test]
fn replace_prefix_outside_assets_is_rejected() {
    let dir = copy_fixture("basic");
    let error = run_ops(
        dir.path(),
        Vec::new(),
        &write_replacing("screens/"),
        &assets(&[(ASSET, PNG)]),
    )
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidValue);
}

#[test]
fn replace_prefix_dry_run_writes_nothing() {
    let dir = copy_fixture("basic");
    let target = dir.path().join("design").join(ASSET);
    std::fs::create_dir_all(target.parent().unwrap()).unwrap();
    std::fs::write(&target, PNG).unwrap();
    let mut opts = write_replacing("assets/images/imported/");
    opts.dry_run = true;
    let outcome = run_ops(dir.path(), Vec::new(), &opts, &assets(&[(ASSET, b"other")])).unwrap();
    assert!(
        outcome
            .diff
            .unwrap()
            .contains("binary assets/images/imported/x.png (5 bytes)")
    );
    assert_eq!(std::fs::read(&target).unwrap(), PNG);
}

#[test]
fn dry_run_lists_binary_files() {
    let dir = copy_fixture("basic");
    let outcome = run_ops(
        dir.path(),
        add_image("images/imported/x.png"),
        &dry(),
        &assets(&[(ASSET, PNG)]),
    )
    .unwrap();
    let diff = outcome.diff.unwrap();
    assert!(
        diff.contains("binary assets/images/imported/x.png (4 bytes)"),
        "{diff}"
    );
    assert!(diff.contains("screens/login.json"));
    assert!(outcome.commit.is_none());
    assert!(!dir.path().join("design").join(ASSET).exists());
}

#[test]
fn extra_file_keys_are_hardened() {
    let dir = copy_fixture("basic");
    let bad = [
        r"assets\..\x",
        "/abs/x",
        "C:/x",
        "assets//x",
        "Assets/x.png",
        "assets/a:b",
        "assets/nul",
        "assets/NUL",
        "assets/con.png",
        "assets/com1.txt",
        "assets/lpt9",
        "assets/aux.tar.gz",
        "assets/x.",
        "assets/x ",
        "assets/dir./x.png",
        "assets/foo.json",
        "assets/FOO.JSON",
    ];
    for key in bad {
        let error =
            run_ops(dir.path(), Vec::new(), &write(), &assets(&[(key, PNG)])).expect_err(key);
        assert_eq!(error.code, ErrorCode::InvalidValue, "{key}");
    }
    assert!(!dir.path().join("design/assets").exists());
    run_ops(
        dir.path(),
        Vec::new(),
        &write(),
        &assets(&[("assets/images/imported/a-b.png", PNG)]),
    )
    .unwrap();
    assert_eq!(
        std::fs::read(dir.path().join("design/assets/images/imported/a-b.png")).unwrap(),
        PNG
    );
}

#[test]
fn rewrite_token_count_matches_references() {
    let dir = copy_fixture("token-refs");
    let mut project = Project::load(dir.path()).unwrap();
    let expected = references_to_token(&project, "color.primary").len();
    assert_eq!(expected, 5);
    let rewritten =
        protodactyl_ops::refs::rewrite_token(&mut project, "color.primary", "color.brand").unwrap();
    assert_eq!(rewritten, expected);
}

fn rename_edge(from: &str, to: &str) -> (tempfile::TempDir, protodactyl_model::Result<()>) {
    let dir = copy_fixture("token-rename-edge");
    let result = run_ops(
        dir.path(),
        ops(json!([{"op":"token.rename","from":from,"to":to}])),
        &write(),
        &BTreeMap::new(),
    )
    .map(|_| ());
    (dir, result)
}

#[test]
fn token_rename_rewrites_composite_and_per_mode_aliases_and_moves_meta() {
    let dir = copy_fixture("token-rename-edge");
    let project = Project::load(dir.path()).unwrap();
    let before = references_to_token(&project, "color.primary");
    assert!(before.iter().any(|r| r == "tokens.json type.tinted"));
    assert!(before.iter().any(|r| r == "tokens.json color.hover"));
    let (dir, result) = rename_edge("color.primary", "color.brand");
    result.unwrap();
    let text = std::fs::read_to_string(dir.path().join("design/tokens.json")).unwrap();
    assert!(!text.contains("{color.primary}"));
    assert_eq!(text.matches("{color.brand}").count(), 3);
    let reloaded = Project::load(dir.path()).unwrap();
    let json = reloaded.tokens.to_json();
    assert_eq!(json["color"]["brand"]["$description"], "Brand colour");
    assert!(json["color"].get("primary").is_none());
    assert_eq!(
        reloaded
            .tokens
            .resolve("color.hover", Some("light"))
            .unwrap(),
        json!("#2563EB")
    );
    assert_eq!(
        json["type"]["tinted"]["$value"]["color"],
        json!("{color.brand}")
    );
}

#[test]
fn token_rename_emptying_a_group_drops_it() {
    let (dir, result) = rename_edge("radius.md", "shape.round");
    result.unwrap();
    let json: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(dir.path().join("design/tokens.json")).unwrap(),
    )
    .unwrap();
    assert!(json.get("radius").is_none());
    assert!(json["shape"]["round"].is_object());
}

#[test]
fn token_rename_into_own_descendant_is_rejected_and_changes_nothing() {
    let dir = copy_fixture("token-rename-edge");
    let before = design_json_text(dir.path());
    let (dir2, result) = rename_edge("space.sm", "space.sm.x");
    let error = result.unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidValue);
    assert_eq!(design_json_text(dir2.path()), before);
}

#[test]
fn token_rename_from_a_group_is_token_not_found_with_hint() {
    let (_dir, result) = rename_edge("color", "paint");
    let error = result.unwrap_err();
    assert_eq!(error.code, ErrorCode::TokenNotFound);
    assert_eq!(
        error.hint.as_deref(),
        Some("color is a group; rename its tokens one by one")
    );
}

#[test]
fn several_replace_prefixes_each_cover_only_their_own_keys() {
    let dir = copy_fixture("basic");
    let keys = [
        "assets/images/imported/a/x.png",
        "assets/images/imported/b/x.png",
        "assets/images/imported/c/x.png",
    ];
    for key in keys {
        let target = dir.path().join("design").join(key);
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::write(&target, PNG).unwrap();
    }
    let opts = WriteOpts {
        dry_run: false,
        restore: false,
        record: None,
        expect_rev: None,
        replace_assets_prefixes: vec![
            "assets/images/imported/a/".to_string(),
            "assets/images/imported/b/".to_string(),
        ],
    };
    let error = run_ops(
        dir.path(),
        Vec::new(),
        &opts,
        &assets(&[(keys[0], b"new"), (keys[2], b"new")]),
    )
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidValue);
    run_ops(
        dir.path(),
        Vec::new(),
        &opts,
        &assets(&[(keys[0], b"new"), (keys[1], b"new")]),
    )
    .unwrap();
    for (key, expected) in [(keys[0], &b"new"[..]), (keys[1], b"new"), (keys[2], PNG)] {
        assert_eq!(
            std::fs::read(dir.path().join("design").join(key)).unwrap(),
            expected,
            "{key}"
        );
    }
}
