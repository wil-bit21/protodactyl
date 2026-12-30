use super::value::{at, children, find, find_mut, id_of, number_at, same, text_at};
use serde_json::{Map, Value, json};

fn set_path(node: &mut Value, key: &str, value: &Value) {
    let (path, leaf) = match key.rsplit_once('.') {
        Some((path, leaf)) => (Some(path), leaf),
        None => (None, key),
    };
    let mut current = node;
    for part in path.into_iter().flat_map(|path| path.split('.')) {
        let next = match current {
            Value::Object(map) => {
                if value.is_null() && map.get(part).is_none_or(Value::is_null) {
                    return;
                }
                let entry = map.entry(part).or_insert(Value::Null);
                if entry.is_null() {
                    *entry = json!({});
                }
                Some(entry)
            }
            Value::Array(items) => part.parse::<usize>().ok().and_then(|at| items.get_mut(at)),
            _ => None,
        };
        let Some(next) = next else { return };
        current = next;
    }
    match current {
        Value::Object(map) if value.is_null() => {
            map.remove(leaf);
        }
        Value::Object(map) => {
            map.insert(leaf.to_owned(), value.clone());
        }
        Value::Array(items) => {
            if let Some(entry) = leaf.parse::<usize>().ok().and_then(|at| items.get_mut(at)) {
                *entry = value.clone();
            }
        }
        _ => {}
    }
}

fn siblings_of<'a>(root: &'a mut Value, id: &str) -> Option<&'a mut Vec<Value>> {
    if children(root).iter().any(|child| id_of(child) == id) {
        return root.get_mut("children")?.as_array_mut();
    }
    root.get_mut("children")?
        .as_array_mut()?
        .iter_mut()
        .find_map(|child| siblings_of(child, id))
}

fn apply_override(root: &mut Value, entry: &Value) {
    let target = text_at(entry, "target").unwrap_or_default();
    match text_at(entry, "op").unwrap_or("set") {
        "set" => {
            let Some(node) = find_mut(root, target) else {
                return;
            };
            for (key, value) in entry
                .get("set")
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
            {
                set_path(node, key, value);
            }
        }
        "add" => {
            let (Some(parent), Some(node)) = (find_mut(root, target), entry.get("node")) else {
                return;
            };
            if let Some(map) = parent.as_object_mut() {
                let slot = map.entry("children").or_insert_with(|| json!([]));
                if let Some(items) = slot.as_array_mut() {
                    let index = number_at(entry, "index")
                        .map_or(items.len(), |index| (index as usize).min(items.len()));
                    items.insert(index, node.clone());
                }
            }
        }
        "remove" => {
            if let Some(items) = siblings_of(root, target) {
                items.retain(|child| id_of(child) != target);
            }
        }
        "replace" => {
            if let (Some(items), Some(node)) = (siblings_of(root, target), entry.get("node")) {
                for child in items.iter_mut().filter(|child| id_of(child) == target) {
                    *child = node.clone();
                }
            }
        }
        _ => {}
    }
}

pub fn overrides<'a>(file: &'a Value, state: &str) -> Option<&'a [Value]> {
    let found = file.get("states")?.get(state)?;
    Some(
        found
            .get("overrides")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default(),
    )
}

/// The screen's tree as the state shows it, or none when the state is not in the file.
pub fn state_tree(file: &Value, state: &str) -> Option<Value> {
    let mut tree = file.get("root").filter(|root| root.is_object())?.clone();
    for entry in overrides(file, state)? {
        apply_override(&mut tree, entry);
    }
    Some(tree)
}

pub fn shown_tree(file: &Value, state: Option<&str>) -> Option<Value> {
    state
        .and_then(|state| state_tree(file, state))
        .or_else(|| file.get("root").filter(|root| root.is_object()).cloned())
}

fn same_as_base(value: &Value, base: Option<&Value>) -> bool {
    let Some(base) = base else { return false };
    if same(value, base) {
        return true;
    }
    base.is_number()
        && value
            .as_array()
            .is_some_and(|items| !items.is_empty() && items.iter().all(|entry| same(entry, base)))
}

fn base_of_part<'a>(
    base: Option<&'a Value>,
    key: &str,
    rest: &str,
    field: &str,
) -> Option<&'a Value> {
    let base = base?;
    match at(base, key) {
        Some(whole) if whole.is_number() && rest.chars().all(|c| c.is_ascii_digit()) => Some(whole),
        _ => at(base, field),
    }
}

fn under(key: &str, wider: &str) -> bool {
    key.strip_prefix(wider)
        .is_some_and(|rest| rest.starts_with('.'))
}

/// The keys an override sets on `node`, when it sets any.
fn sets_on<'a>(entry: &'a Value, node: &str) -> Option<&'a Map<String, Value>> {
    if text_at(entry, "op").unwrap_or("set") != "set" || text_at(entry, "target") != Some(node) {
        return None;
    }
    entry.get("set")?.as_object()
}

fn reached_into(list: &[Value], node: &str, key: &str, base: Option<&Value>) -> bool {
    let whole = base.and_then(|base| at(base, key));
    if whole.is_some_and(|whole| whole.is_object() || whole.is_array()) {
        return false;
    }
    list.iter()
        .filter_map(|entry| sets_on(entry, node))
        .any(|set| set.keys().any(|other| under(other, key)))
}

fn hides(earlier: &[Value], node: &str, key: &str) -> bool {
    earlier.iter().any(|entry| {
        match text_at(entry, "op").unwrap_or("set") {
            "replace" | "add" => {
                return entry
                    .get("node")
                    .is_some_and(|added| find(added, node).is_some());
            }
            "set" => {}
            _ => return false,
        }
        let Some(set) = entry.get("set") else {
            return false;
        };
        if set.get("children").is_some() && find(set, node).is_some() {
            return true;
        }
        sets_on(entry, node).is_some_and(|set| {
            set.keys()
                .any(|other| other == key || under(other, key) || under(key, other))
        })
    })
}

fn with_set(entry: &Value, set: Map<String, Value>) -> Option<Value> {
    if set.is_empty() {
        return None;
    }
    let mut entry = entry.clone();
    entry["set"] = Value::Object(set);
    Some(entry)
}

fn without_copies(list: &[Value], node: &str, field: &str, base: Option<&Value>) -> Vec<Value> {
    let mut next = Vec::new();
    for entry in list {
        let Some(set) = sets_on(entry, node) else {
            next.push(entry.clone());
            continue;
        };
        let mut kept = set.clone();
        let mut keys: Vec<&String> = set.keys().collect();
        keys.sort();
        for key in keys {
            let copied = under(field, key)
                && same_as_base(&kept[key], base.and_then(|base| at(base, key)))
                && !kept.keys().any(|wider| under(key, wider))
                && !reached_into(list, node, key, base)
                && !hides(&next, node, key);
            if copied {
                kept.remove(key);
            }
        }
        next.extend(with_set(entry, kept));
    }
    next
}

pub struct Dropped {
    pub next: Vec<Value>,
    pub dropped: bool,
    pub blocked: bool,
}

/// Takes one field out of a state's overrides, so the base value shows again.
pub fn drop_field(list: &[Value], node: &str, field: &str, base: Option<&Value>) -> Dropped {
    let mut next = Vec::new();
    let (mut dropped, mut blocked) = (false, false);
    for entry in list {
        let Some(set) = sets_on(entry, node) else {
            next.push(entry.clone());
            continue;
        };
        let mut kept = set.clone();
        let mut touched = false;
        for key in set.keys() {
            if key == field || under(key, field) {
                kept.remove(key);
                touched = true;
            } else if under(field, key) {
                let rest = &field[key.len() + 1..];
                let Some(part) = at(&kept[key], rest) else {
                    continue;
                };
                let Some(wanted) = base_of_part(base, key, rest, field) else {
                    blocked = true;
                    continue;
                };
                if same_as_base(part, Some(wanted)) {
                    continue;
                }
                let wanted = wanted.clone();
                if let Some(whole) = kept.get_mut(key) {
                    set_path(whole, rest, &wanted);
                }
                touched = true;
            }
        }
        if !touched {
            next.push(entry.clone());
            continue;
        }
        dropped = true;
        next.extend(with_set(entry, kept));
    }
    if dropped {
        next = without_copies(&next, node, field, base);
    }
    Dropped {
        next,
        dropped,
        blocked,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Overridden {
    pub shown: bool,
    pub resettable: bool,
}

pub fn overridden(file: &Value, state: &str, node: &str, field: &str) -> Overridden {
    let Some(list) = overrides(file, state) else {
        return Overridden::default();
    };
    let base = file.get("root").and_then(|root| find(root, node));
    let result = drop_field(list, node, field, base);
    Overridden {
        shown: result.dropped || result.blocked,
        resettable: result.dropped,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file() -> Value {
        json!({
            "root": {"id": "root", "type": "frame", "children": [
                {"id": "a", "type": "text", "text": "Hi", "size": {"w": 10, "h": 20}},
                {"id": "b", "type": "rect"}
            ]},
            "states": {"error": {"overrides": [
                {"target": "a", "set": {"text": "Oops", "size.w": 30, "position.x": 4}},
                {"op": "add", "target": "root", "index": 0, "node": {"id": "c", "type": "rect"}},
                {"op": "remove", "target": "b"}
            ]}}
        })
    }

    #[test]
    fn a_state_shows_its_overrides_over_the_base() {
        let tree = state_tree(&file(), "error").unwrap();
        let ids: Vec<&str> = children(&tree).iter().map(id_of).collect();
        assert_eq!(ids, ["c", "a"]);
        let a = find(&tree, "a").unwrap();
        assert_eq!(a["text"], "Oops");
        assert_eq!(a["size"], json!({"w": 30, "h": 20}));
        assert_eq!(a["position"], json!({"x": 4}));
        assert!(state_tree(&file(), "gone").is_none());
    }

    #[test]
    fn null_takes_a_key_away() {
        let mut node = json!({"id": "a", "fill": "#fff"});
        set_path(&mut node, "fill", &Value::Null);
        set_path(&mut node, "stroke.width", &Value::Null);
        assert_eq!(node, json!({"id": "a"}));
    }

    #[test]
    fn resetting_a_field_drops_only_that_override() {
        let file = file();
        let base = find(&file["root"], "a");
        let list = overrides(&file, "error").unwrap();
        let result = drop_field(list, "a", "size.w", base);
        assert!(result.dropped);
        assert_eq!(
            result.next[0]["set"],
            json!({"text": "Oops", "position.x": 4})
        );
        assert!(!drop_field(list, "a", "size.h", base).dropped);
    }

    #[test]
    fn resetting_part_of_a_whole_value_restores_the_base_part() {
        let list = [json!({"target": "a", "set": {"size": {"w": 30, "h": 25}}})];
        let base = json!({"id": "a", "size": {"w": 10, "h": 20}});
        let result = drop_field(&list, "a", "size.w", Some(&base));
        assert_eq!(result.next[0]["set"], json!({"size": {"w": 10, "h": 25}}));
        let result = drop_field(&result.next, "a", "size.h", Some(&base));
        assert!(
            result.next.is_empty(),
            "a copy of the base is not an override"
        );
    }

    #[test]
    fn a_part_the_base_lacks_cannot_be_reset() {
        let list = [json!({"target": "b", "set": {"size": {"w": 30, "h": 25}}})];
        let base = json!({"id": "b"});
        let result = drop_field(&list, "b", "size.w", Some(&base));
        assert!(result.blocked && !result.dropped);
    }
}
