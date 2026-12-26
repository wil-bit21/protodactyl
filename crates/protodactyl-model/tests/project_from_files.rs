use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use protodactyl_model::{ErrorCode, Project};

fn basic_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/basic")
}

#[test]
fn from_files_matches_load() {
    let loaded = Project::load(&basic_root()).unwrap();
    let built = Project::from_files(loaded.original.clone(), PathBuf::from("memory")).unwrap();
    assert_eq!(built.files(), loaded.files());
    assert_eq!(built.original, loaded.original);
    assert_eq!(built.root, PathBuf::from("memory"));
    assert_eq!(
        built.screens.keys().collect::<Vec<_>>(),
        loaded.screens.keys().collect::<Vec<_>>()
    );
    assert_eq!(
        built.components.keys().collect::<Vec<_>>(),
        loaded.components.keys().collect::<Vec<_>>()
    );
}

#[test]
fn from_files_without_manifest_is_no_project() {
    let error = Project::from_files(BTreeMap::new(), PathBuf::from("memory")).unwrap_err();
    assert_eq!(error.code, ErrorCode::NoProject);
}

#[test]
fn from_files_defaults_tokens_and_flows() {
    let loaded = Project::load(&basic_root()).unwrap();
    let mut files = BTreeMap::new();
    files.insert(
        "protodactyl.json".to_string(),
        loaded.original["protodactyl.json"].clone(),
    );
    let built = Project::from_files(files, PathBuf::from("memory")).unwrap();
    assert!(built.screens.is_empty());
    assert!(built.flows.links.is_empty());
}

#[test]
fn from_files_reports_parse_errors_with_the_file_name() {
    let loaded = Project::load(&basic_root()).unwrap();
    let mut files = loaded.original.clone();
    files.insert("screens/login.json".to_string(), b"{".to_vec());
    let error = Project::from_files(files, PathBuf::from("memory")).unwrap_err();
    assert_eq!(error.code, ErrorCode::ParseError);
    assert!(error.message.contains("screens/login.json"));
}

#[test]
fn from_files_ignores_unrelated_keys() {
    let loaded = Project::load(&basic_root()).unwrap();
    let mut files = loaded.original.clone();
    files.insert("screens/notes.txt".to_string(), b"x".to_vec());
    files.insert("screens/a/b.json".to_string(), b"{".to_vec());
    let built = Project::from_files(files, PathBuf::from("memory")).unwrap();
    assert_eq!(built.screens.len(), loaded.screens.len());
}
