mod common;

use common::{copy_fixture, fixture_path, json_out, protodactyl, read_tree};

#[test]
fn agent_authors_login_flow_in_one_apply() {
    let d = tempfile::tempdir().unwrap();
    protodactyl(d.path())
        .args(["init", "--name", "Acme Mobile", "--json"])
        .assert()
        .code(0);
    let ops = std::fs::read_to_string(fixture_path("login-e2e/ops.json")).unwrap();
    let applied = protodactyl(d.path())
        .args(["apply", "-", "--json"])
        .write_stdin(ops)
        .output()
        .unwrap();
    assert_eq!(applied.status.code(), Some(0));
    assert_eq!(json_out(&applied)["ok"], true);
    protodactyl(d.path())
        .args(["validate", "--json"])
        .assert()
        .code(0);
    let expected_tree = read_tree(fixture_path("login-e2e/expected/design"));
    let actual_tree: Vec<_> = read_tree(d.path().join("design"))
        .into_iter()
        .filter(|(rel, _)| rel != ".protodactyl" && !rel.starts_with(".protodactyl/"))
        .collect();
    let paths =
        |tree: &[(String, Vec<u8>)]| tree.iter().map(|(p, _)| p.clone()).collect::<Vec<_>>();
    assert_eq!(paths(&actual_tree), paths(&expected_tree));
    for ((rel, actual), (_, expected)) in actual_tree.into_iter().zip(expected_tree) {
        assert_eq!(
            String::from_utf8(actual).unwrap(),
            String::from_utf8(expected).unwrap(),
            "{rel}"
        );
    }
}

#[test]
fn cold_start_budget() {
    let d = copy_fixture("basic");
    protodactyl(d.path())
        .args(["validate", "--json"])
        .assert()
        .code(0);
    let fastest = (0..3)
        .map(|_| {
            let t = std::time::Instant::now();
            protodactyl(d.path())
                .args(["validate", "--json"])
                .assert()
                .code(0);
            t.elapsed()
        })
        .min()
        .unwrap();
    assert!(fastest < std::time::Duration::from_millis(150) * 4);
}
