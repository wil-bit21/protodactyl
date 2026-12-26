use std::path::{Path, PathBuf};

use protodactyl_model::schema::{FileKind, schema_for};
use protodactyl_model::{Capture, CaptureSource, StyleSource, SystemUi};
use serde_json::Value;

fn adapter() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../adapters/flutter")
}

fn sample_path() -> PathBuf {
    adapter().join("test/data/sample.capture.json")
}

fn walk(elements: &[Value], visit: &mut dyn FnMut(&Value)) {
    for element in elements {
        visit(element);
        walk(
            element["children"].as_array().expect("children array"),
            visit,
        );
    }
}

#[test]
fn flutter_sample_capture_loads() {
    let capture = Capture::load(&sample_path()).expect("sample loads");
    assert_eq!(capture.source, CaptureSource::FlutterHost);
    assert_eq!(capture.system_ui, SystemUi::Excluded);
    assert_eq!(capture.image.as_deref(), Some("screen.png"));
    assert_eq!(
        capture.adapter.as_ref().unwrap().name,
        "protodactyl_flutter"
    );
    assert_eq!(capture.viewport.density, 2.625);
    assert_eq!(capture.elements.len(), 1);
    assert!(capture.elements[0].bounds.is_some());
    assert!(capture.elements[0].style_source == StyleSource::Exact);
}

#[test]
fn flutter_sample_has_int_weights_and_four_number_bounds() {
    let raw: Value =
        serde_json::from_slice(&std::fs::read(sample_path()).unwrap()).expect("valid json");
    let mut seen = 0;
    let mut weights = 0;
    walk(raw["elements"].as_array().unwrap(), &mut |element| {
        seen += 1;
        let bounds = element["bounds"].as_array().expect("bounds array");
        assert_eq!(bounds.len(), 4);
        assert!(bounds.iter().all(Value::is_number));
        if let Some(weight) = element["style"].get("fontWeight") {
            weights += 1;
            assert!(weight.is_u64(), "fontWeight must be an int: {weight}");
        }
    });
    assert!(seen >= 4);
    assert!(weights >= 2);
}

#[test]
fn flutter_sample_elements_survive_the_loader() {
    let capture = Capture::load(&sample_path()).unwrap();
    let mut count = 0;
    fn walk_model(elements: &[protodactyl_model::Element], count: &mut usize) {
        for element in elements {
            *count += 1;
            let bounds = element.bounds.expect("flutter-host elements have bounds");
            assert!(bounds.iter().all(|v| v.is_finite()));
            walk_model(&element.children, count);
        }
    }
    walk_model(&capture.elements, &mut count);
    assert!(count >= 4);
}

fn committed_schema() -> Value {
    serde_json::from_slice(&std::fs::read(adapter().join("test/data/capture.schema.json")).unwrap())
        .expect("schema copy is json")
}

fn copy_is_current(copy: &Value, current: &Value) -> bool {
    copy == current
}

#[test]
fn flutter_schema_copy_matches_protodactyl_schema_capture() {
    assert!(
        copy_is_current(&committed_schema(), &schema_for(FileKind::Capture)),
        "stale copy: run `protodactyl schema capture > adapters/flutter/test/data/capture.schema.json`"
    );
}

#[test]
fn flutter_schema_copy_guard_detects_drift() {
    let copy = committed_schema();
    let current = schema_for(FileKind::Capture);
    assert!(copy_is_current(&copy, &current));

    let mut title = current.clone();
    title["title"] = Value::String("other".to_string());
    assert!(!copy_is_current(&copy, &title));

    let mut required = current.clone();
    let list = required["required"].as_array_mut().expect("required list");
    assert!(list.iter().any(|v| v == "elements"));
    list.retain(|v| v != "elements");
    assert!(!copy_is_current(&copy, &required));

    let mut extra = current.clone();
    extra["required"]
        .as_array_mut()
        .unwrap()
        .push(Value::String("invented".to_string()));
    assert!(!copy_is_current(&copy, &extra));

    let mut typed = current.clone();
    assert_eq!(typed["properties"]["screen"]["type"], "string");
    typed["properties"]["screen"]["type"] = Value::String("integer".to_string());
    assert!(!copy_is_current(&copy, &typed));

    let mut removed = current.clone();
    removed["properties"]
        .as_object_mut()
        .unwrap()
        .remove("elements");
    assert!(!copy_is_current(&copy, &removed));
}

fn source_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if !matches!(name.as_str(), ".dart_tool" | "build" | ".protodactyl") {
                source_files(&path, out);
            }
        } else if matches!(
            path.extension().and_then(|e| e.to_str()),
            Some("dart" | "yaml" | "tmpl")
        ) {
            out.push(path);
        }
    }
}

fn comment_lines(text: &str) -> Vec<usize> {
    text.lines()
        .enumerate()
        .filter(|(_, line)| {
            let t = line.trim_start();
            t.starts_with("//") || t.starts_with("/*") || t.starts_with('*') || t.starts_with('#')
        })
        .map(|(i, _)| i + 1)
        .collect()
}

#[test]
fn flutter_sources_have_no_comment_lines() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    source_files(&root.join("adapters/flutter"), &mut files);
    source_files(&root.join("examples/flutter"), &mut files);
    source_files(
        &root.join("crates/protodactyl-cli/templates/flutter"),
        &mut files,
    );
    assert!(files.len() >= 8, "found only {} files", files.len());
    let mut offenders = Vec::new();
    for file in &files {
        let text = std::fs::read_to_string(file).unwrap();
        for line in comment_lines(&text) {
            offenders.push(format!("{}:{line}", file.display()));
        }
    }
    assert!(offenders.is_empty(), "comment lines: {offenders:?}");
}

#[test]
fn comment_scan_flags_comment_lines() {
    assert_eq!(comment_lines("a\n  // x\nb\n# y\n/* z"), vec![2, 4, 5]);
    assert!(comment_lines("final url = 'http://x';\nkey: value").is_empty());
}
