mod common;

use common::load_basic;
use protodactyl_ops::op::{op_names, ops_schema};
use protodactyl_ops::{Op, apply_ops};
use serde_json::{Value, json};

fn setup(name: &str) -> Vec<Value> {
    match name {
        "component.rm" => vec![
            json!({"op": "node.rm", "screen": "login", "id": "email", "cascade": true}),
            json!({"op": "node.rm", "screen": "login", "id": "password", "cascade": true}),
        ],
        _ => Vec::new(),
    }
}

#[test]
fn schema_ops_every_branch_has_a_valid_example() {
    let schema = ops_schema();
    let branches = schema["items"]["oneOf"].as_array().unwrap();
    assert_eq!(branches.len(), op_names().len());
    for branch in branches {
        let name = branch["properties"]["op"]["const"].as_str().unwrap();
        let example = branch["examples"][0].clone();
        assert!(
            example.is_object(),
            "op {name:?} has no entry in data/op-examples.json; add an example that applies to fixtures/basic"
        );
        assert_eq!(
            example["op"], name,
            "example for {name:?} has the wrong op tag"
        );
        let op: Op = serde_json::from_value(example.clone())
            .unwrap_or_else(|e| panic!("example for {name:?} does not parse: {e}"));
        let (_dir, mut project) = load_basic();
        for pre in setup(name) {
            apply_ops(&mut project, &[serde_json::from_value(pre).unwrap()]).unwrap();
        }
        apply_ops(&mut project, &[op])
            .unwrap_or_else(|e| panic!("example for {name:?} does not apply: {}", e.message));
        let errors: Vec<_> = protodactyl_model::validate::validate(&project)
            .into_iter()
            .filter(|d| d.severity == protodactyl_model::validate::Severity::Error)
            .collect();
        assert!(
            errors.is_empty(),
            "example for {name:?} applies but fails validation: {errors:?}"
        );
    }
}

#[test]
fn schema_ops_names_are_sorted_and_complete() {
    let names = op_names();
    assert_eq!(names.len(), 33, "{names:?}");
    assert!(names.contains(&"snippet.insert"));
    assert!(names.contains(&"state.override"));
    let mut sorted = names.clone();
    sorted.sort_unstable();
    assert_eq!(names, sorted);
    for put in [
        "screen.put",
        "component.put",
        "tokens.put",
        "flows.put",
        "manifest.put",
    ] {
        assert!(names.contains(&put), "{put}");
    }
}

#[test]
fn all_ops_lines_equal_the_examples() {
    for src in include_str!("data/all-ops.jsonl").lines() {
        let line: Value = serde_json::from_str(src).unwrap();
        let name = line["op"].as_str().unwrap();
        assert_eq!(
            Some(line.clone()),
            protodactyl_ops::op::op_example(name),
            "all-ops.jsonl line for {name:?} differs from data/op-examples.json"
        );
    }
}
