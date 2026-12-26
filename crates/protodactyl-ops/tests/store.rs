use std::collections::BTreeMap;
use std::path::Path;

use protodactyl_model::{ErrorCode, project_rev, rev};
use protodactyl_ops::store::{
    CommitResult, ExpectRev, WritePlan, check_expect, check_plan, commit, diff,
};

fn walkdir(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.extend(walkdir(&path));
        } else {
            out.push(path.to_string_lossy().into_owned());
        }
    }
    out
}

fn plan(writes: &[(&str, &str)], removes: &[&str]) -> WritePlan {
    WritePlan {
        writes: writes
            .iter()
            .map(|(p, c)| (p.to_string(), c.as_bytes().to_vec()))
            .collect(),
        removes: removes.iter().map(|p| p.to_string()).collect(),
    }
}

#[test]
fn commit_writes_and_removes() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("old.json"), "{}\n").unwrap();
    let plan = WritePlan {
        writes: BTreeMap::from([("screens/a.json".into(), b"{}\n".to_vec())]),
        removes: vec!["old.json".into()],
    };
    let r = commit(d.path(), &plan, None).unwrap();
    assert_eq!(r.created, ["screens/a.json"]);
    assert_eq!(r.removed, ["old.json"]);
    assert!(!d.path().join("old.json").exists());
}

#[test]
fn stale_expected_rev_changes_nothing() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("a.json"), "{}\n").unwrap();
    let plan = WritePlan {
        writes: BTreeMap::from([("a.json".into(), b"[]\n".to_vec())]),
        removes: vec![],
    };
    let e = commit(
        d.path(),
        &plan,
        Some(&ExpectRev::File {
            path: "a.json".into(),
            rev: "000000000000".into(),
        }),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::RevConflict);
    assert_eq!(
        std::fs::read_to_string(d.path().join("a.json")).unwrap(),
        "{}\n"
    );
}

#[test]
fn failed_temp_write_leaves_everything_untouched() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("a.json"), "{}\n").unwrap();
    std::fs::write(d.path().join("screens"), "not a dir").unwrap();
    let plan = WritePlan {
        writes: BTreeMap::from([
            ("a.json".into(), b"[]\n".to_vec()),
            ("screens/x.json".into(), b"{}\n".to_vec()),
        ]),
        removes: vec![],
    };
    assert_eq!(
        commit(d.path(), &plan, None).unwrap_err().code,
        ErrorCode::Io
    );
    assert_eq!(
        std::fs::read_to_string(d.path().join("a.json")).unwrap(),
        "{}\n"
    );
    let leftovers: Vec<_> = walkdir(d.path())
        .into_iter()
        .filter(|p| p.ends_with(".protodactyl-tmp"))
        .collect();
    assert!(leftovers.is_empty());
}

#[test]
fn failed_commit_removes_created_folders() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir(d.path().join("components")).unwrap();
    std::fs::write(d.path().join("components").join("x.json"), "{}\n").unwrap();
    let plan = plan(
        &[
            ("screens/a.json", "{}\n"),
            ("components/x.json/y.json", "{}\n"),
        ],
        &[],
    );
    assert_eq!(
        commit(d.path(), &plan, None).unwrap_err().code,
        ErrorCode::Io
    );
    assert!(!d.path().join("screens").exists());
    assert!(
        walkdir(d.path())
            .iter()
            .all(|p| !p.ends_with(".protodactyl-tmp"))
    );
}

#[test]
fn diff_shows_added_lines() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("a.json"), "{\n  \"x\": 1\n}\n").unwrap();
    let plan = WritePlan {
        writes: BTreeMap::from([("a.json".into(), b"{\n  \"x\": 2\n}\n".to_vec())]),
        removes: vec![],
    };
    let out = diff(d.path(), &plan);
    assert!(out.contains("-  \"x\": 1") && out.contains("+  \"x\": 2") && out.contains("b/a.json"));
}

#[test]
fn diff_handles_created_and_removed_files_in_path_order() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("old.json"), "{}\n").unwrap();
    let plan = plan(&[("new.json", "[]\n")], &["old.json"]);
    let out = diff(d.path(), &plan);
    assert!(out.contains("--- a/new.json\n+++ b/new.json\n"));
    assert!(out.contains("+[]"));
    assert!(out.contains("-{}"));
    assert!(out.find("new.json").unwrap() < out.find("old.json").unwrap());
}

#[test]
fn commit_reports_revs_and_project_rev_over_disk() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("keep.json"), "{}\n").unwrap();
    std::fs::create_dir(d.path().join(".protodactyl")).unwrap();
    std::fs::write(d.path().join(".protodactyl").join("cache.json"), "x").unwrap();
    std::fs::write(d.path().join("note.txt"), "x").unwrap();
    let plan = plan(&[("screens/a.json", "[]\n")], &[]);
    let r: CommitResult = commit(d.path(), &plan, None).unwrap();
    assert_eq!(r.revs["screens/a.json"], rev(b"[]\n"));
    let expected = project_rev(&BTreeMap::from([
        ("keep.json".to_string(), b"{}\n".to_vec()),
        ("screens/a.json".to_string(), b"[]\n".to_vec()),
    ]));
    assert_eq!(r.project_rev, expected);
    let json = serde_json::to_value(&r).unwrap();
    assert!(json.get("projectRev").is_some());
}

#[test]
fn project_expect_rev_is_checked_and_missing_file_is_empty() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("a.json"), "{}\n").unwrap();
    let plan = plan(&[("a.json", "[]\n")], &[]);
    let e = commit(d.path(), &plan, Some(&ExpectRev::Project("bad".into()))).unwrap_err();
    assert_eq!(e.code, ErrorCode::RevConflict);
    assert_eq!(e.details.as_ref().unwrap()["path"], "project");
    let current = project_rev(&BTreeMap::from([("a.json".to_string(), b"{}\n".to_vec())]));
    commit(d.path(), &plan, Some(&ExpectRev::Project(current))).unwrap();

    let create = self::plan(&[("b.json", "{}\n")], &[]);
    let e = commit(
        d.path(),
        &create,
        Some(&ExpectRev::File {
            path: "b.json".into(),
            rev: "abc".into(),
        }),
    )
    .unwrap_err();
    assert_eq!(e.details.as_ref().unwrap()["actual"], "");
    commit(
        d.path(),
        &create,
        Some(&ExpectRev::File {
            path: "b.json".into(),
            rev: String::new(),
        }),
    )
    .unwrap();
}

#[test]
fn write_plan_between_finds_changes_and_removals() {
    let before = BTreeMap::from([
        ("same.json".to_string(), b"1".to_vec()),
        ("changed.json".to_string(), b"1".to_vec()),
        ("gone.json".to_string(), b"1".to_vec()),
    ]);
    let after = BTreeMap::from([
        ("same.json".to_string(), b"1".to_vec()),
        ("changed.json".to_string(), b"2".to_vec()),
        ("new.json".to_string(), b"3".to_vec()),
    ]);
    let p = WritePlan::between(&before, &after);
    assert_eq!(
        p.writes.keys().collect::<Vec<_>>(),
        ["changed.json", "new.json"]
    );
    assert_eq!(p.removes, ["gone.json"]);
}

#[test]
fn overwrite_is_reported_as_changed_even_for_non_json_paths() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("a.json"), "{}\n").unwrap();
    std::fs::write(d.path().join("note.txt"), "x").unwrap();
    let p = plan(&[("a.json", "[]\n"), ("note.txt", "y")], &[]);
    let r = commit(d.path(), &p, None).unwrap();
    assert_eq!(r.changed, ["a.json", "note.txt"]);
    assert!(r.created.is_empty());
}

#[test]
fn matching_expect_revs_succeed() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("a.json"), "{}\n").unwrap();
    let file = ExpectRev::File {
        path: "a.json".into(),
        rev: rev(b"{}\n"),
    };
    commit(d.path(), &plan(&[("a.json", "[]\n")], &[]), Some(&file)).unwrap();
    let current = project_rev(&BTreeMap::from([("a.json".to_string(), b"[]\n".to_vec())]));
    let project = ExpectRev::Project(current);
    commit(d.path(), &plan(&[("a.json", "1\n")], &[]), Some(&project)).unwrap();
}

#[test]
fn removing_a_missing_file_is_skipped() {
    let d = tempfile::tempdir().unwrap();
    let r = commit(d.path(), &plan(&[], &["ghost.json"]), None).unwrap();
    assert!(r.removed.is_empty());
}

#[test]
fn unsafe_paths_are_rejected_before_anything_is_written() {
    let bad_paths = [
        "../x.json",
        "C:/x.json",
        "a\\b.json",
        "screens//a.json",
        "./a.json",
        "",
    ];
    for bad in bad_paths {
        let d = tempfile::tempdir().unwrap();
        let p = plan(&[("ok.json", "{}\n"), (bad, "{}\n")], &[]);
        assert_eq!(
            check_plan(&p).unwrap_err().code,
            ErrorCode::InvalidValue,
            "{bad}"
        );
        assert_eq!(
            commit(d.path(), &p, None).unwrap_err().code,
            ErrorCode::InvalidValue,
            "{bad}"
        );
        assert!(walkdir(d.path()).is_empty(), "{bad}");
        let r = plan(&[], &[bad]);
        assert_eq!(
            commit(d.path(), &r, None).unwrap_err().code,
            ErrorCode::InvalidValue,
            "{bad}"
        );
        let e = ExpectRev::File {
            path: bad.into(),
            rev: String::new(),
        };
        let empty = plan(&[], &[]);
        assert_eq!(
            commit(d.path(), &empty, Some(&e)).unwrap_err().code,
            ErrorCode::InvalidValue,
            "{bad}"
        );
    }
}

#[test]
fn check_expect_reports_conflicts_and_guards_paths() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(
        d.path().join("a.json"),
        "{}
",
    )
    .unwrap();
    let stale = ExpectRev::File {
        path: "a.json".into(),
        rev: "000000000000".into(),
    };
    assert_eq!(
        check_expect(d.path(), &stale).unwrap_err().code,
        ErrorCode::RevConflict
    );
    let good = ExpectRev::File {
        path: "a.json".into(),
        rev: rev(b"{}
"),
    };
    check_expect(d.path(), &good).unwrap();
    let escape = ExpectRev::File {
        path: "../a.json".into(),
        rev: rev(b"{}
"),
    };
    assert_eq!(
        check_expect(d.path(), &escape).unwrap_err().code,
        ErrorCode::InvalidValue
    );
}

#[test]
fn project_rev_on_disk_matches_commit_result() {
    let d = tempfile::tempdir().unwrap();
    let r = commit(d.path(), &plan(&[("screens/a.json", "{}\n")], &[]), None).unwrap();
    assert_eq!(
        protodactyl_ops::store::project_rev_on_disk(d.path()).unwrap(),
        r.project_rev
    );
}

#[test]
fn case_only_rename_keeps_the_file() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir(d.path().join("screens")).unwrap();
    std::fs::write(d.path().join("screens/About.json"), "old\n").unwrap();
    commit(
        d.path(),
        &plan(&[("screens/about.json", "new\n")], &["screens/About.json"]),
        None,
    )
    .unwrap();
    let names: Vec<String> = std::fs::read_dir(d.path().join("screens"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["about.json".to_string()]);
    assert_eq!(
        std::fs::read_to_string(d.path().join("screens/about.json")).unwrap(),
        "new\n"
    );
}

#[test]
fn temp_file_names_are_per_process() {
    let d = tempfile::tempdir().unwrap();
    let blocker = d
        .path()
        .join(format!("a.json.{}.protodactyl-tmp", std::process::id()));
    std::fs::create_dir(&blocker).unwrap();
    let err = commit(d.path(), &plan(&[("a.json", "{}\n")], &[]), None).unwrap_err();
    assert_eq!(err.code, ErrorCode::Io);
    assert!(!d.path().join("a.json").exists());
}

#[test]
fn write_order_puts_assets_before_everything_else() {
    let plan = plan(
        &[
            ("a-first.json", "{}"),
            ("assets/b.png", "x"),
            ("assets/a.png", "x"),
            ("screens/z.json", "{}"),
            ("zzz.json", "{}"),
        ],
        &[],
    );
    let order = protodactyl_ops::store::write_order(&plan);
    assert_eq!(
        order,
        [
            "assets/a.png",
            "assets/b.png",
            "a-first.json",
            "screens/z.json",
            "zzz.json"
        ]
    );
}

#[test]
fn removing_a_reserved_name_is_allowed_but_writing_one_is_not() {
    for name in ["aux", "con", "nul", "com1", "lpt9", "AUX"] {
        let key = format!("screens/{name}.json");
        assert!(check_plan(&plan(&[], &[key.as_str()])).is_ok(), "{key}");
        let error = check_plan(&plan(&[(key.as_str(), "{}\n")], &[])).unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidValue, "{key}");
        assert!(
            error
                .hint
                .as_deref()
                .unwrap_or_default()
                .contains("reserved"),
            "{key}: {:?}",
            error.hint
        );
    }
    let d = tempfile::tempdir().unwrap();
    let removal = plan(&[], &["screens/aux.json"]);
    assert!(commit(d.path(), &removal, None).unwrap().removed.is_empty());
    let expect = ExpectRev::File {
        path: "screens/nul.json".into(),
        rev: rev(b""),
    };
    assert_ne!(
        check_expect(d.path(), &expect).err().map(|e| e.code),
        Some(ErrorCode::InvalidValue)
    );
    for bad in [
        "screens/../x.json",
        "screens/a.",
        "screens/a b ",
        "screens/a\\b.json",
    ] {
        assert_eq!(
            check_plan(&plan(&[], &[bad])).unwrap_err().code,
            ErrorCode::InvalidValue,
            "{bad}"
        );
    }
}
