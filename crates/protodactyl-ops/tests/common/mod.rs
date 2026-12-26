use std::path::Path;

use protodactyl_model::Project;
use protodactyl_ops::Op;
use serde_json::Value;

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

pub fn load_basic() -> (tempfile::TempDir, Project) {
    let dir = copy_fixture("basic");
    let project = Project::load(dir.path()).unwrap();
    (dir, project)
}

#[allow(dead_code)]
pub fn ops(value: Value) -> Vec<Op> {
    serde_json::from_value(value).unwrap()
}
