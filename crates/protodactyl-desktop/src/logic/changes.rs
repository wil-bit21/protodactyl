//! Which layers differ between two versions of a screen.

use super::value::{children, id_of};
use serde_json::Value;
use std::collections::BTreeMap;

fn own_part(node: &Value) -> Value {
    let mut own = node.clone();
    if let Some(own) = own.as_object_mut() {
        own.remove("children");
    }
    own
}

fn index(node: &Value, parent: &str, into: &mut BTreeMap<String, (String, Value)>) {
    let id = id_of(node).to_owned();
    for child in children(node) {
        index(child, &id, into);
    }
    into.insert(id, (parent.into(), own_part(node)));
}

/// Layers that are new, changed or moved to another parent, and those a changed state is about.
pub fn changed_nodes(before: Option<&Value>, after: &Value) -> Vec<String> {
    let indexed = |file: Option<&Value>| {
        let mut nodes = BTreeMap::new();
        if let Some(root) = file.and_then(|file| file.get("root")) {
            index(root, "", &mut nodes);
        }
        nodes
    };
    let (old, new) = (indexed(before), indexed(Some(after)));
    let mut ids: Vec<String> = new
        .iter()
        .filter(|(id, node)| old.get(*id) != Some(node))
        .map(|(id, _)| id.clone())
        .collect();
    let states = |file: Option<&Value>| file.and_then(|file| file.get("states").cloned());
    let (was, is) = (states(before), states(Some(after)));
    if was != is {
        let old: Vec<Value> = overrides(was.as_ref());
        for entry in overrides(is.as_ref())
            .iter()
            .filter(|entry| !old.contains(entry))
        {
            let own = entry.get("node").and_then(|node| match node {
                Value::String(id) => Some(id.clone()),
                node => node.get("id")?.as_str().map(str::to_owned),
            });
            ids.extend(own.filter(|id| !ids.contains(id)));
        }
    }
    ids
}

fn overrides(states: Option<&Value>) -> Vec<Value> {
    let states = states.and_then(Value::as_object).into_iter().flatten();
    states
        .filter_map(|(_, state)| state.get("overrides")?.as_array())
        .flatten()
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_the_layers_that_differ_are_named() {
        let before = json!({"root": {"id": "root", "children": [
            {"id": "a", "fill": "#111"}, {"id": "b"}, {"id": "c", "children": [{"id": "d"}]}]}});
        let after = json!({"root": {"id": "root", "children": [
            {"id": "a", "fill": "#222"}, {"id": "b", "children": [{"id": "d"}]}, {"id": "c"}, {"id": "e"}]},
            "states": {"off": {"overrides": [{"op": "set", "node": "c"}, {"op": "add", "node": {"id": "f"}}]}}});
        assert_eq!(
            changed_nodes(Some(&before), &after),
            ["a", "d", "e", "c", "f"]
        );
        assert!(changed_nodes(Some(&after), &after).is_empty());
    }
}
