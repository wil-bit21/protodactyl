mod common;

use std::path::{Path, PathBuf};

use protodactyl_model::platform::{component_note, explain_absent, move_note, remove_note};
use protodactyl_model::schema::{FileKind, field_names_at};
use protodactyl_model::validate::{DiagCode, Diagnostic, Severity, validate};
use protodactyl_model::{
    Component, DeviceProfile, PlatformForm, Project, ResolvedNode, Screen, ScreenRef, SizeSpec,
    compare_note, context_note, resolve_screen, set_overlap_notes,
};
use serde_json::{Value, json};

const IPHONE: &str = "iphone-15";
const PIXEL: &str = "pixel-8";

fn shop(children: Vec<Value>, states: Value) -> Value {
    json!({
        "schema": "protodactyl/1",
        "id": "shop",
        "device": IPHONE,
        "root": {
            "id": "root", "type": "frame",
            "layout": { "mode": "column", "gap": 8 },
            "size": { "w": "fill", "h": "fill" },
            "children": children
        },
        "states": states
    })
}

fn project_with(screen: Value, components: Vec<Value>) -> Project {
    let dir = common::copy_fixture("basic");
    let mut project = Project::load(dir.path()).unwrap();
    let screen: Screen = serde_json::from_value(screen).unwrap();
    project.screens.insert("shop".to_string(), screen);
    for component in components {
        let component: Component = serde_json::from_value(component).unwrap();
        project
            .components
            .insert(component.id.as_str().to_string(), component);
    }
    project
}

fn device(project: &Project, id: &str) -> DeviceProfile {
    project.manifest.device(id).unwrap()
}

fn resolve_on(project: &Project, address: &str, device: &str) -> ResolvedNode {
    resolve_screen(
        project,
        &ScreenRef::parse(address).unwrap(),
        None,
        Some(device),
    )
    .unwrap_or_else(|e| panic!("{address} on {device}: {}", e.message))
    .root
}

fn find<'a>(node: &'a ResolvedNode, id: &str) -> Option<&'a ResolvedNode> {
    if node.id == id {
        return Some(node);
    }
    node.children.iter().find_map(|c| find(c, id))
}

fn need<'a>(node: &'a ResolvedNode, id: &str) -> &'a ResolvedNode {
    find(node, id).unwrap_or_else(|| panic!("node {id} not found"))
}

fn errors(project: &Project) -> Vec<Diagnostic> {
    validate(project)
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .collect()
}

fn height(node: &ResolvedNode) -> f64 {
    match node.size.h {
        SizeSpec::Px(px) => px,
        ref other => panic!("not a pixel height: {other:?}"),
    }
}

fn chip() -> Value {
    json!({
        "schema": "protodactyl/1",
        "id": "chip",
        "variants": { "kind": ["a", "b"] },
        "base": {
            "id": "chip", "type": "frame",
            "size": { "w": 100, "h": 40 },
            "children": [
                {
                    "id": "dot", "type": "frame",
                    "size": { "w": 10, "h": 10 },
                    "platformSet": { "android": { "size.h": 30 } }
                },
                {
                    "id": "ripple", "type": "frame", "platform": "android",
                    "size": { "w": 5, "h": 5 }
                },
                {
                    "id": "sheen", "type": "frame", "platform": "ios",
                    "size": { "w": 5, "h": 5 }
                }
            ]
        }
    })
}

fn scroll_list() -> Value {
    json!({
        "id": "list", "type": "frame",
        "size": { "w": "fill", "h": 200 },
        "scroll": { "axis": "y" },
        "platformSet": { "android": { "scroll": null } }
    })
}

fn state_with(target: &str, set: Value) -> Value {
    json!({ "s": { "overrides": [ { "target": target, "set": set } ] } })
}

#[test]
fn a_state_that_does_not_fit_the_set_applied_node_is_reported_with_a_true_hint() {
    let project = project_with(
        shop(
            vec![scroll_list()],
            state_with("list", json!({ "scroll.y": 120 })),
        ),
        vec![],
    );
    let found = errors(&project);
    assert_eq!(found.len(), 1, "{found:?}");
    let d = &found[0];
    assert_eq!(d.code, DiagCode::InvalidOverride);
    assert_eq!(d.at.as_deref(), Some("states.s.overrides[0]"));
    assert!(d.message.contains("Android"), "{}", d.message);
    let hint = d.hint.as_deref().unwrap();
    assert!(hint.contains("platformSet.android"), "{hint}");
    assert!(!hint.contains("add \"scroll\""), "{hint}");
}

fn row_set(set: Value) -> Value {
    json!({
        "id": "row", "type": "frame",
        "size": { "w": "fill", "h": 40 },
        "platformSet": { "android": set }
    })
}

fn case_scroll() -> Project {
    project_with(
        shop(
            vec![scroll_list()],
            state_with("list", json!({ "scroll.y": 120 })),
        ),
        vec![],
    )
}

fn case_layout() -> Project {
    let list = json!({
        "id": "list", "type": "frame",
        "layout": { "mode": "column", "gap": 4 },
        "platformSet": { "android": { "layout": null } }
    });
    project_with(
        shop(vec![list], state_with("list", json!({ "layout.gap": 9 }))),
        vec![],
    )
}

fn case_dropped_node() -> Project {
    let apple = json!({
        "id": "apple", "type": "frame", "platform": "ios",
        "size": { "w": 10, "h": 10 },
        "platformSet": { "android": { "size.h": "banana" } }
    });
    project_with(shop(vec![apple], json!({})), vec![])
}

fn case_bad_value() -> Project {
    project_with(
        shop(vec![row_set(json!({ "size": "banana" }))], json!({})),
        vec![],
    )
}

fn case_instance_variant() -> Project {
    let instance = json!({
        "id": "c", "type": "instance", "component": "chip",
        "platformSet": { "android": { "variant.kind": "huge" } }
    });
    project_with(shop(vec![instance], json!({})), vec![chip()])
}

fn case_component_token() -> Project {
    let mut component = chip();
    component["base"]["children"][0]["platformSet"] =
        json!({ "android": { "fill": "{color.nope}" } });
    let instance = json!({ "id": "c", "type": "instance", "component": "chip" });
    project_with(shop(vec![instance], json!({})), vec![component])
}

fn case_state_targets_set() -> Project {
    project_with(
        shop(
            vec![row_set(json!({ "size.h": 80 }))],
            state_with("row", json!({ "platformSet.android.size.h": 90 })),
        ),
        vec![],
    )
}

fn case_state_targets_platform() -> Project {
    project_with(
        shop(
            vec![row_set(json!({ "size.h": 80 }))],
            state_with("row", json!({ "platform": "ios" })),
        ),
        vec![],
    )
}

fn case_children_in_set() -> Project {
    project_with(
        shop(vec![row_set(json!({ "children": [] }))], json!({})),
        vec![],
    )
}

fn case_unknown_key_real() -> Project {
    let mut row = row_set(json!({ "size.h": 50 }));
    row["platformSet"]["web"] = json!({ "size.h": 10 });
    project_with(shop(vec![row], json!({})), vec![])
}

fn bad_cases() -> Vec<(&'static str, Project)> {
    vec![
        ("set against state: scroll null", case_scroll()),
        ("set against state: layout null", case_layout()),
        (
            "platform-only node with a bad set for the other form",
            case_dropped_node(),
        ),
        ("value that is not a size", case_bad_value()),
        (
            "set inside an instance: unknown variant value",
            case_instance_variant(),
        ),
        (
            "set inside a component: unknown token",
            case_component_token(),
        ),
        ("state sets a platformSet path", case_state_targets_set()),
        ("state sets platform", case_state_targets_platform()),
        ("children inside a set", case_children_in_set()),
        ("unknown key", case_unknown_key_real()),
    ]
}

#[test]
fn ten_bad_combinations_are_each_reported_once() {
    for (name, project) in bad_cases() {
        let found = errors(&project);
        assert_eq!(found.len(), 1, "{name}: {found:?}");
    }
}

fn address_list(project: &Project) -> Vec<String> {
    let mut all = Vec::new();
    for (stem, screen) in &project.screens {
        all.push(stem.clone());
        all.extend(screen.states.keys().map(|s| format!("{stem}@{s}")));
    }
    all
}

fn resolves_on_both(project: &Project) -> Result<(), String> {
    for address in address_list(project) {
        for device in [IPHONE, PIXEL] {
            resolve_screen(
                project,
                &ScreenRef::parse(&address).unwrap(),
                None,
                Some(device),
            )
            .map_err(|e| format!("{address} on {device}: {}", e.message))?;
        }
    }
    Ok(())
}

fn collect(dir: &Path, into: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        into.push(entry.path());
    }
}

#[test]
fn every_fixture_and_example_that_validates_clean_resolves_on_both_platforms() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut dirs = Vec::new();
    collect(&root.join("fixtures"), &mut dirs);
    collect(&root.join("examples"), &mut dirs);
    let mut checked = 0;
    for dir in dirs {
        let Ok(project) = Project::load(&dir) else {
            continue;
        };
        if !errors(&project).is_empty() {
            continue;
        }
        if let Err(message) = resolves_on_both(&project) {
            panic!("{}: {message}", dir.display());
        }
        checked += 1;
    }
    assert!(checked >= 8, "{checked}");
}

#[test]
fn a_project_that_validates_clean_resolves_on_both_platforms_in_every_state() {
    let project = project_with(
        shop(
            vec![
                row_set(json!({ "size.h": 80 })),
                scroll_list(),
                json!({ "id": "c", "type": "instance", "component": "chip" }),
            ],
            json!({
                "s": { "overrides": [
                    { "target": "row", "set": { "size.h": 120 } },
                    { "target": "list", "set": { "clip": true } }
                ] }
            }),
        ),
        vec![chip()],
    );
    assert!(errors(&project).is_empty(), "{:?}", errors(&project));
    resolves_on_both(&project).unwrap();
    for (name, bad) in bad_cases() {
        if errors(&bad).is_empty() {
            resolves_on_both(&bad).unwrap_or_else(|m| panic!("{name}: {m}"));
        }
    }
}

#[test]
fn a_set_on_a_node_the_filter_removes_does_not_break_the_other_device() {
    let project = case_dropped_node();
    let on_android = resolve_on(&project, "shop", PIXEL);
    assert!(find(&on_android, "apple").is_none());
    let on_ios = resolve_on(&project, "shop", IPHONE);
    assert!(find(&on_ios, "apple").is_some());
    let found = errors(&project);
    assert_eq!(
        found[0].at.as_deref(),
        Some("apple.platformSet.android.size.h")
    );
}

#[test]
fn a_state_may_not_target_platform_or_platform_set() {
    for path in ["platformSet.android.size.h", "platform", "platformSet"] {
        let value = if path == "platform" {
            json!("ios")
        } else if path == "platformSet" {
            json!({})
        } else {
            json!(90)
        };
        let project = project_with(
            shop(
                vec![row_set(json!({ "size.h": 80 }))],
                state_with("row", json!({ path: value })),
            ),
            vec![],
        );
        let found = errors(&project);
        assert_eq!(found.len(), 1, "{path}: {found:?}");
        assert_eq!(found[0].code, DiagCode::InvalidValue, "{path}");
        assert_eq!(
            found[0].at.as_deref(),
            Some("states.s.overrides[0]"),
            "{path}"
        );
        assert_eq!(
            found[0].hint.as_deref(),
            Some(
                "override the field itself in the state: it then applies on both platforms; a per-platform value inside a state is not supported"
            ),
            "{path}"
        );
    }
}

#[test]
fn the_applied_list_names_only_fields_that_come_from_the_set() {
    let screen = shop(
        vec![
            json!({
                "id": "row", "type": "frame",
                "size": { "w": "fill", "h": 40 },
                "platformSet": { "android": { "size.h": 80, "fill": "{color.surface}" } }
            }),
            json!({
                "id": "c", "type": "instance", "component": "chip",
                "platformSet": { "android": { "size.h": 30, "fill": "{color.primary}" } }
            }),
        ],
        state_with("row", json!({ "size.h": 120 })),
    );
    let project = project_with(screen, vec![chip()]);
    let tall = resolve_on(&project, "shop@s", PIXEL);
    assert_eq!(height(need(&tall, "row")), 120.0);
    assert_eq!(need(&tall, "row").platform_set, vec!["fill".to_string()]);
    assert_eq!(need(&tall, "c").platform_set, vec!["size.h".to_string()]);
    let base = resolve_on(&project, "shop", PIXEL);
    assert_eq!(
        need(&base, "row").platform_set,
        vec!["fill".to_string(), "size.h".to_string()]
    );
}

#[test]
fn the_resolver_refuses_refused_paths_inside_a_set() {
    for (path, value) in [
        ("platform", json!("ios")),
        ("type", json!("text")),
        ("id", json!("zz")),
    ] {
        let project = project_with(
            shop(vec![row_set(json!({ path: value }))], json!({})),
            vec![],
        );
        let error = resolve_screen(
            &project,
            &ScreenRef::parse("shop").unwrap(),
            None,
            Some(PIXEL),
        )
        .unwrap_err();
        assert!(
            error.message.contains("platformSet.android"),
            "{}",
            error.message
        );
        assert!(error.message.contains(path), "{}", error.message);
    }
}

#[test]
fn value_diagnostics_sit_at_the_path_and_hints_do_not_repeat_the_input() {
    let project = project_with(
        shop(vec![row_set(json!({ "fill": "{color.nope}" }))], json!({})),
        vec![],
    );
    let found = errors(&project);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].at.as_deref(), Some("row.platformSet.android.fill"));
    let nested = project_with(
        shop(vec![row_set(json!({ "platformSet": {} }))], json!({})),
        vec![],
    );
    let found = errors(&nested);
    assert_eq!(found.len(), 1, "{found:?}");
    let hint = found[0].hint.as_deref().unwrap();
    assert!(hint.contains("cannot contain platformSet"), "{hint}");
    let kids = project_with(
        shop(vec![row_set(json!({ "children": [] }))], json!({})),
        vec![],
    );
    let hint = errors(&kids)[0].hint.clone().unwrap();
    assert!(hint.contains("put platform on the child nodes"), "{hint}");
}

#[test]
fn an_absent_node_is_explained() {
    let project = project_with(
        shop(
            vec![json!({
                "id": "pill", "type": "frame", "platform": "android",
                "size": { "w": 10, "h": 10 }
            })],
            json!({}),
        ),
        vec![],
    );
    let sref = ScreenRef::parse("shop").unwrap();
    let error = explain_absent(&project, &sref, &device(&project, IPHONE), "pill").unwrap();
    assert!(
        error.message.contains("exists only on Android"),
        "{}",
        error.message
    );
    assert!(error.message.contains(IPHONE), "{}", error.message);
    assert!(!error.message.contains("not found"), "{}", error.message);
    let hint = error.hint.as_deref().unwrap();
    assert!(
        hint.contains("--device pixel-8") && hint.contains("Android"),
        "{hint}"
    );
    assert!(explain_absent(&project, &sref, &device(&project, PIXEL), "pill").is_none());
    assert!(explain_absent(&project, &sref, &device(&project, IPHONE), "ghost").is_none());
}

#[test]
fn the_differ_count_counts_real_differences() {
    let empty = project_with(
        shop(
            vec![{
                let mut row = row_set(json!({}));
                row["platformSet"]["web"] = json!({ "size.h": 3 });
                row
            }],
            json!({}),
        ),
        vec![],
    );
    let phone = device(&empty, IPHONE);
    assert_eq!(
        context_note(&empty, &empty.screens["shop"], &phone, None),
        None
    );

    let container = project_with(
        shop(
            vec![json!({
                "id": "box", "type": "frame", "platform": "android",
                "children": [
                    { "id": "a", "type": "frame" },
                    { "id": "b", "type": "frame" }
                ]
            })],
            json!({}),
        ),
        vec![],
    );
    let note = context_note(&container, &container.screens["shop"], &phone, None).unwrap();
    assert!(note.contains("3 nodes differ on Android"), "{note}");

    let four = project_with(
        shop(
            (1..=4)
                .map(|i| json!({ "id": format!("c{i}"), "type": "instance", "component": "chip" }))
                .collect(),
            json!({}),
        ),
        vec![chip()],
    );
    let note = context_note(&four, &four.screens["shop"], &phone, None).unwrap();
    assert!(note.contains("3 nodes differ on Android"), "{note}");

    let stated = project_with(
        shop(
            vec![json!({ "id": "x", "type": "frame" })],
            json!({
                "s": { "overrides": [ {
                    "op": "add", "target": "root",
                    "node": { "id": "y", "type": "frame", "platform": "android" }
                } ] }
            }),
        ),
        vec![],
    );
    assert_eq!(
        context_note(&stated, &stated.screens["shop"], &phone, None),
        None
    );
    let note = context_note(&stated, &stated.screens["shop"], &phone, Some("s")).unwrap();
    assert!(note.contains("1 node differs on Android"), "{note}");
}

#[test]
fn a_component_context_names_the_form_shown() {
    let project = project_with(shop(vec![], json!({})), vec![chip()]);
    let pixel = device(&project, PIXEL);
    let note = component_note(&project, "chip", &pixel).unwrap();
    assert!(note.contains("Android form"), "{note}");
    assert!(note.contains(PIXEL), "{note}");
    assert!(note.contains("3 nodes differ on iOS"), "{note}");
    let plain = project_with(shop(vec![], json!({})), vec![]);
    assert!(component_note(&plain, "button", &device(&plain, PIXEL)).is_none());
}

#[test]
fn the_schema_lists_exactly_the_two_keys() {
    let names = field_names_at(FileKind::Screen, &["root", "platformSet"]);
    assert_eq!(names, vec!["android".to_string(), "ios".to_string()]);
}

#[test]
fn the_accessor_is_typed() {
    let project = project_with(
        shop(vec![row_set(json!({ "size.h": 80 }))], json!({})),
        vec![],
    );
    let row = project.screens["shop"].root.find("row").unwrap();
    assert!(row.platform_set_for(PlatformForm::Android).is_some());
    assert!(row.platform_set_for(PlatformForm::Ios).is_none());
}

#[test]
fn the_compare_note_prefers_the_capture_device() {
    let mut project = project_with(
        shop(
            vec![json!({ "id": "d", "type": "frame", "platform": "android" })],
            json!({}),
        ),
        vec![],
    );
    project.manifest.devices.push(
        serde_json::from_value(json!({
            "id": "acme-tablet", "width": 800, "height": 1280, "density": 2, "platform": "android"
        }))
        .unwrap(),
    );
    let phone = device(&project, IPHONE);
    let pass = |project: &Project, capture: Option<&str>| {
        compare_note(project, "shop", &phone, capture).unwrap()
    };
    assert!(pass(&project, Some("pixel-8")).ends_with("--device pixel-8"));
    assert!(pass(&project, Some("acme-tablet")).ends_with("--device acme-tablet"));
    assert!(pass(&project, None).ends_with("--device acme-tablet"));
    assert!(pass(&project, Some("iphone-15")).ends_with("--device acme-tablet"));
    assert!(pass(&project, Some("no-such")).ends_with("--device acme-tablet"));
    project.manifest.devices.clear();
    assert!(pass(&project, None).ends_with("--device pixel-8"));
}

#[test]
fn overlap_notes_name_keys_that_exist() {
    let project = project_with(
        shop(
            vec![row_set(json!({ "size.h": 80, "fill": "{color.surface}" }))],
            json!({}),
        ),
        vec![],
    );
    let row = project.screens["shop"].root.find("row").unwrap();
    let paths = |p: &[&str]| p.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let notes = set_overlap_notes(row, &paths(&["fill"]), false);
    assert_eq!(
        notes,
        vec!["\"fill\" is also set for android in platformSet; set platformSet.android.fill too, or unset it".to_string()]
    );
    let notes = set_overlap_notes(row, &paths(&["size"]), false);
    assert_eq!(notes.len(), 1);
    assert!(notes[0].contains("platformSet.android.size.h"), "{notes:?}");
    assert!(
        !notes[0].contains("platformSet.android.size too"),
        "{notes:?}"
    );
    let notes = set_overlap_notes(row, &paths(&["fill"]), true);
    assert!(
        notes[0].contains("would still be set for android"),
        "{notes:?}"
    );
    let mut web = row.clone();
    web.platform_set
        .insert("web".to_string(), Default::default());
    web.platform_set
        .get_mut("web")
        .unwrap()
        .insert("text".to_string(), json!("x"));
    let notes = set_overlap_notes(&web, &paths(&["text"]), false);
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn moving_into_and_removing_a_platform_only_container_tells_the_other_platform() {
    let project = project_with(
        shop(
            vec![
                json!({ "id": "shared", "type": "frame" }),
                json!({ "id": "apple", "type": "frame", "platform": "ios" }),
                json!({
                    "id": "box", "type": "frame", "platform": "android",
                    "children": [ { "id": "inner", "type": "frame" } ]
                }),
            ],
            json!({}),
        ),
        vec![],
    );
    let screen = &project.screens["shop"];
    let note = move_note(screen, "shared", "box").unwrap();
    assert!(
        note.contains("shared") && note.contains("only on Android"),
        "{note}"
    );
    assert!(note.contains("iOS"), "{note}");
    let note = move_note(screen, "apple", "box").unwrap();
    assert!(note.contains("exists on neither platform"), "{note}");
    assert!(move_note(screen, "apple", "root").is_none());
    assert!(move_note(screen, "shared", "root").is_none());
    assert!(move_note(screen, "inner", "root").is_some());
    let note = remove_note(screen, "box").unwrap();
    assert!(note.contains("inner") && note.contains("iOS"), "{note}");
    assert!(remove_note(screen, "shared").is_none());
}

#[test]
fn paths_that_work_only_together_are_accepted() {
    let set = json!({ "layout.gap": 5, "layout.mode": "column", "size.h": 80 });
    let project = project_with(shop(vec![row_set(set)], json!({})), vec![]);
    let found = errors(&project);
    assert!(found.is_empty(), "{found:?}");
    resolves_on_both(&project).unwrap();
}

#[test]
fn values_of_paths_that_work_only_together_are_still_checked() {
    let set = json!({ "layout.gap": "{space.nope}", "layout.mode": "column" });
    let project = project_with(shop(vec![row_set(set)], json!({})), vec![]);
    let found = errors(&project);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].at.as_deref(), Some("row.platformSet.android"));
    assert!(found[0].message.contains("space.nope"), "{found:?}");
}

#[test]
fn paths_that_clash_in_one_set_are_reported_at_the_set() {
    let mut row = row_set(json!({ "layout": null, "layout.gap": 5 }));
    row["layout"] = json!({ "mode": "column", "gap": 2 });
    let on_screen = project_with(shop(vec![row.clone()], json!({})), vec![]);
    let mut component = chip();
    component["base"]["children"]
        .as_array_mut()
        .unwrap()
        .push(row);
    let in_unused_component = project_with(shop(vec![], json!({})), vec![component]);
    for project in [on_screen, in_unused_component] {
        let found = errors(&project);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].at.as_deref(), Some("row.platformSet.android"));
        let hint = found[0].hint.as_deref().unwrap();
        assert!(hint.contains("layout, layout.gap"), "{hint}");
        assert!(!hint.contains("protodactyl validate"), "{hint}");
    }
}

#[test]
fn the_same_bad_value_on_both_platforms_is_reported_on_both() {
    let mut row = row_set(json!({ "fill": "{color.nope}" }));
    row["platformSet"]["ios"] = json!({ "fill": "{color.nope}" });
    let project = project_with(shop(vec![row], json!({})), vec![]);
    let places: Vec<String> = errors(&project).into_iter().filter_map(|d| d.at).collect();
    assert_eq!(
        places,
        ["row.platformSet.android.fill", "row.platformSet.ios.fill"]
    );
}

#[test]
fn an_absent_node_is_explained_inside_components_and_only_in_the_state_that_adds_it() {
    let project = project_with(
        shop(
            vec![
                json!({ "id": "c", "type": "instance", "component": "chip" }),
                json!({ "id": "x", "type": "frame", "visible": false }),
            ],
            json!({
                "s": { "overrides": [ {
                    "op": "add", "target": "root",
                    "node": { "id": "y", "type": "frame", "platform": "android" }
                } ] }
            }),
        ),
        vec![chip()],
    );
    let phone = device(&project, IPHONE);
    let ask = |address: &str, id: &str| {
        explain_absent(&project, &ScreenRef::parse(address).unwrap(), &phone, id)
    };
    let error = ask("shop", "c.ripple").unwrap();
    assert!(
        error
            .message
            .contains("\"c.ripple\" exists only on Android"),
        "{}",
        error.message
    );
    assert!(ask("shop", "c.sheen").is_none());
    assert!(ask("shop", "c.ghost").is_none());
    assert!(ask("shop", "x").is_none());
    assert!(ask("shop@s", "y").is_some());
    assert!(ask("shop", "y").is_none());
}

#[test]
fn the_applied_list_leaves_out_component_paths_the_instance_overrides() {
    let mut component = chip();
    component["base"]["platformSet"] =
        json!({ "android": { "size.h": 60, "size.w": 90, "opacity": 0.5, "fill": "#ff0000" } });
    let project = project_with(
        shop(
            vec![
                json!({
                    "id": "own", "type": "instance", "component": "chip",
                    "size": { "h": 20 }, "opacity": 1
                }),
                json!({
                    "id": "both", "type": "instance", "component": "chip",
                    "platformSet": { "android": { "size.h": 25 } }
                }),
            ],
            json!({}),
        ),
        vec![component],
    );
    let root = resolve_on(&project, "shop", PIXEL);
    assert_eq!(height(need(&root, "own")), 20.0);
    assert_eq!(need(&root, "own").platform_set, ["fill", "size.w"]);
    assert_eq!(height(need(&root, "both")), 25.0);
    assert_eq!(
        need(&root, "both").platform_set,
        ["fill", "opacity", "size.h", "size.w"]
    );
}

#[test]
fn a_set_broken_by_a_variant_rule_gets_a_hint_that_says_so() {
    let mut component = chip();
    component["base"]["children"][0]["layout"] = json!({ "mode": "row" });
    component["base"]["children"][0]["platformSet"] = json!({ "android": { "layout.gap": 4 } });
    component["variantRules"] =
        json!([{ "when": { "kind": "b" }, "target": "dot", "set": { "layout": null } }]);
    let instance = json!({
        "id": "c", "type": "instance", "component": "chip", "variant": { "kind": "b" }
    });
    let project = project_with(shop(vec![instance], json!({})), vec![component]);
    let found = errors(&project);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].message.contains("on Android"), "{found:?}");
    assert!(found[0].message.contains("\"dot\""), "{found:?}");
    let hint = found[0].hint.as_deref().unwrap();
    assert!(hint.contains("variant rule"), "{hint}");
    assert!(!hint.contains("run protodactyl validate"), "{hint}");
}

#[test]
fn the_differ_count_leaves_out_sets_that_change_nothing() {
    let phone_note = |children: Vec<Value>| {
        let project = project_with(shop(children, json!({})), vec![chip()]);
        context_note(
            &project,
            &project.screens["shop"],
            &device(&project, IPHONE),
            None,
        )
    };
    assert_eq!(phone_note(vec![row_set(json!({ "size.h": 40 }))]), None);
    let mut same = row_set(json!({ "size.h": 80 }));
    same["platformSet"]["ios"] = json!({ "size.h": 80 });
    assert_eq!(phone_note(vec![same]), None);
    let instance = |set: Value| {
        json!({
            "id": "c", "type": "instance", "component": "chip",
            "platformSet": { "android": set }
        })
    };
    let note = phone_note(vec![instance(json!({ "fill": "#ff0000" }))]).unwrap();
    assert!(note.contains("3 nodes differ"), "{note}");
    let note = phone_note(vec![instance(json!({ "size.h": 70 }))]).unwrap();
    assert!(note.contains("4 nodes differ"), "{note}");
}
