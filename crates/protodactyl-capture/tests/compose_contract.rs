use std::path::{Path, PathBuf};

use protodactyl_model::schema::{FileKind, schema_for};
use protodactyl_model::{Capture, CaptureSource, StyleSource, SystemUi};
use serde_json::Value;

fn adapter() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../adapters/compose")
}

fn resources() -> PathBuf {
    adapter().join("protodactyl-compose/src/test/resources")
}

fn sample_path() -> PathBuf {
    resources().join("sample.capture.json")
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

fn sample_raw() -> Value {
    serde_json::from_slice(&std::fs::read(sample_path()).unwrap()).expect("valid json")
}

#[test]
fn compose_sample_capture_loads() {
    let capture = Capture::load(&sample_path()).expect("sample loads");
    assert_eq!(capture.source, CaptureSource::ComposeHost);
    assert_eq!(capture.system_ui, SystemUi::Excluded);
    assert_eq!(capture.image.as_deref(), Some("screen.png"));
    let adapter = capture.adapter.as_ref().unwrap();
    assert_eq!(adapter.name, "protodactyl-compose");
    assert!(
        adapter
            .framework_version
            .as_deref()
            .unwrap()
            .starts_with("compose-ui ")
    );
    assert_eq!(capture.viewport.density, 2.625);
    assert!(!capture.elements.is_empty());
    assert!(
        capture
            .elements
            .iter()
            .any(|e| e.style_source == StyleSource::Exact)
    );
}

#[test]
fn compose_sample_has_null_keys_int_weights_and_four_number_bounds() {
    let raw = sample_raw();
    let mut seen = 0;
    let mut weights = 0;
    let mut null_ids = 0;
    let mut null_texts = 0;
    walk(raw["elements"].as_array().unwrap(), &mut |element| {
        seen += 1;
        let object = element.as_object().unwrap();
        assert!(object.contains_key("id"));
        assert!(object.contains_key("text"));
        if element["id"].is_null() {
            null_ids += 1;
        }
        if element["text"].is_null() {
            null_texts += 1;
        }
        let bounds = element["bounds"].as_array().expect("bounds array");
        assert_eq!(bounds.len(), 4);
        assert!(bounds.iter().all(Value::is_number));
        assert!(object.get("visible").is_none_or(|v| v == false));
        if let Some(weight) = element["style"].get("fontWeight") {
            weights += 1;
            assert!(weight.is_u64(), "fontWeight must be an int: {weight}");
        }
    });
    assert!(seen >= 4);
    assert!(weights >= 2);
    assert!(null_ids >= 1);
    assert!(null_texts >= 1);
}

#[test]
fn compose_sample_elements_survive_the_loader() {
    let capture = Capture::load(&sample_path()).unwrap();
    let mut count = 0;
    fn walk_model(elements: &[protodactyl_model::Element], count: &mut usize) {
        for element in elements {
            *count += 1;
            let bounds = element.bounds.expect("compose-host elements have bounds");
            assert!(bounds.iter().all(|v| v.is_finite()));
            walk_model(&element.children, count);
        }
    }
    walk_model(&capture.elements, &mut count);
    assert!(count >= 4);
}

fn committed_schema() -> Value {
    serde_json::from_slice(&std::fs::read(resources().join("capture.schema.json")).unwrap())
        .expect("schema copy is json")
}

fn copy_is_current(copy: &Value, current: &Value) -> bool {
    copy == current
}

#[test]
fn compose_schema_copy_matches_protodactyl_schema_capture() {
    assert!(
        copy_is_current(&committed_schema(), &schema_for(FileKind::Capture)),
        "stale copy: run `protodactyl schema capture > adapters/compose/protodactyl-compose/src/test/resources/capture.schema.json`"
    );
}

#[test]
fn compose_schema_copy_guard_detects_drift() {
    let copy = committed_schema();
    let current = schema_for(FileKind::Capture);
    assert!(copy_is_current(&copy, &current));

    let mut required = current.clone();
    let list = required["required"].as_array_mut().expect("required list");
    assert!(list.iter().any(|v| v == "elements"));
    list.retain(|v| v != "elements");
    assert!(!copy_is_current(&copy, &required));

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
            if !matches!(
                name.as_str(),
                ".gradle" | ".kotlin" | "build" | ".protodactyl" | ".idea"
            ) {
                source_files(&path, out);
            }
        } else if matches!(
            path.extension().and_then(|e| e.to_str()),
            Some("kt" | "kts" | "xml" | "toml" | "properties" | "tmpl")
        ) && name != "gradle-wrapper.properties"
        {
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

fn kotlin_comment_lines(text: &str) -> Vec<usize> {
    let mut found = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let mut in_string = false;
        let mut escaped = false;
        let mut previous = '\0';
        for ch in line.chars() {
            if in_string {
                if escaped {
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == '"' {
                    in_string = false;
                }
            } else if ch == '"' {
                in_string = true;
            } else if ch == '/' && previous == '/' {
                found.push(index + 1);
                break;
            }
            previous = ch;
        }
    }
    found
}

#[test]
fn compose_sources_have_no_comment_lines() {
    let mut files = Vec::new();
    source_files(&adapter(), &mut files);
    assert!(files.len() >= 8, "found only {} files", files.len());
    let mut offenders = Vec::new();
    for file in &files {
        let text = std::fs::read_to_string(file).unwrap();
        for line in comment_lines(&text) {
            offenders.push(format!("{}:{line}", file.display()));
        }
        if matches!(
            file.extension().and_then(|e| e.to_str()),
            Some("kt" | "kts")
        ) {
            for line in kotlin_comment_lines(&text) {
                offenders.push(format!("{}:{line}", file.display()));
            }
        }
    }
    assert!(offenders.is_empty(), "comment lines: {offenders:?}");
}

#[test]
fn comment_scan_flags_comment_lines() {
    assert_eq!(comment_lines("a\n  // x\nb\n# y\n/* z"), vec![2, 4, 5]);
    assert!(comment_lines("val url = \"http://x\"\nkey=value").is_empty());
}

#[test]
fn kotlin_scan_flags_trailing_comments_but_not_urls_in_strings() {
    assert_eq!(
        kotlin_comment_lines("val a = 1 // note\nval b = 2"),
        vec![1]
    );
    assert!(kotlin_comment_lines("val u = \"http://x\"\nval p = \"a//b\"").is_empty());
    assert_eq!(kotlin_comment_lines("val s = \"q\\\"\" // c"), vec![1]);
    assert_eq!(kotlin_comment_lines("x\n  // y"), vec![2]);
}
