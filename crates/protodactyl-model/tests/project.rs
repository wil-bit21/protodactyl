mod common;

use common::copy_fixture;
use protodactyl_model::{ErrorCode, Project, project_rev, rev};

#[test]
fn rev_is_sha256_prefix() {
    assert_eq!(rev(b"abc"), "ba7816bf8f01");
}

#[test]
fn discover_walks_up_and_fails_clearly() {
    let dir = copy_fixture("basic");
    let nested = dir.path().join("src/deep/er");
    std::fs::create_dir_all(&nested).unwrap();
    assert_eq!(Project::discover(&nested).unwrap(), dir.path());
    let empty = tempfile::tempdir().unwrap();
    let e = Project::discover(empty.path()).unwrap_err();
    assert_eq!(e.code, ErrorCode::NoProject);
    assert!(e.hint.unwrap().contains("protodactyl init"));
}

#[test]
fn loads_fixture_and_files_equal_original() {
    let dir = copy_fixture("basic");
    let p = Project::load(dir.path()).unwrap();
    assert_eq!(p.screens.len(), 2);
    assert_eq!(p.components.len(), 2);
    assert_eq!(p.files(), p.original);
}

#[test]
fn loads_crlf_checkout() {
    let dir = copy_fixture("basic");
    let f = dir.path().join("design/screens/login.json");
    let s = std::fs::read_to_string(&f).unwrap().replace('\n', "\r\n");
    std::fs::write(&f, s).unwrap();
    let p = Project::load(dir.path()).unwrap();
    assert_ne!(
        p.files()["screens/login.json"],
        p.original["screens/login.json"]
    );
    assert!(!p.files()["screens/login.json"].contains(&b'\r'));
}

#[test]
fn project_rev_changes_with_any_file() {
    let dir = copy_fixture("basic");
    let p = Project::load(dir.path()).unwrap();
    let mut files = p.files();
    let before = project_rev(&files);
    files.get_mut("flows.json").unwrap().push(b' ');
    assert_ne!(before, project_rev(&files));
}

#[test]
fn missing_optional_files_default_and_stay_out_of_original() {
    let dir = copy_fixture("basic");
    std::fs::remove_file(dir.path().join("design/tokens.json")).unwrap();
    std::fs::remove_file(dir.path().join("design/flows.json")).unwrap();
    std::fs::write(dir.path().join("design/screens/.gitkeep"), b"").unwrap();
    let p = Project::load(dir.path()).unwrap();
    assert!(p.tokens.entries().is_empty());
    assert!(p.flows.links.is_empty() && p.flows.start.is_none());
    assert!(!p.original.contains_key("tokens.json"));
    assert!(!p.original.contains_key("flows.json"));
    assert!(p.files().contains_key("tokens.json"));
    assert!(p.files().contains_key("flows.json"));
}

#[test]
fn lookup_errors_list_sorted_ids() {
    let dir = copy_fixture("basic");
    let p = Project::load(dir.path()).unwrap();
    let e = p.screen("nope").unwrap_err();
    assert_eq!(e.code, ErrorCode::ScreenNotFound);
    assert_eq!(e.hint.unwrap(), "existing screens: home, login");
    let e = p.component("nope").unwrap_err();
    assert_eq!(e.code, ErrorCode::ComponentNotFound);
    assert!(e.hint.unwrap().starts_with("existing components: "));
    assert!(p.screen("login").is_ok());
    let mut p = p;
    p.screens.clear();
    assert_eq!(
        p.screen_mut("x").unwrap_err().hint.unwrap(),
        "no screens yet"
    );
}

#[test]
fn discover_resolves_relative_starts() {
    let dir = copy_fixture("basic");
    let nested = dir.path().join("src/deep");
    std::fs::create_dir_all(&nested).unwrap();
    let expected = std::fs::canonicalize(dir.path()).unwrap();
    let original = std::env::current_dir().unwrap();

    std::env::set_current_dir(&nested).unwrap();
    let dot = Project::discover(std::path::Path::new(".")).unwrap();
    std::env::set_current_dir(dir.path().join("src")).unwrap();
    let relative = Project::discover(std::path::Path::new("deep")).unwrap();
    std::env::set_current_dir(original).unwrap();

    assert!(dot.is_absolute() && relative.is_absolute());
    assert_eq!(std::fs::canonicalize(dot).unwrap(), expected);
    assert_eq!(std::fs::canonicalize(relative).unwrap(), expected);
}

#[test]
fn load_without_manifest_is_no_project() {
    let empty = tempfile::tempdir().unwrap();
    let e = Project::load(empty.path()).unwrap_err();
    assert_eq!(e.code, ErrorCode::NoProject);
    assert!(e.hint.unwrap().contains("protodactyl init"));
}
