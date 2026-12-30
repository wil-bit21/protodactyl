use super::value::{at, id_of, walk};
use serde_json::Value;
use std::collections::BTreeSet;

pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.split('-').all(|part| {
            !part.is_empty()
                && part
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        })
}

pub fn slug(name: &str) -> String {
    let mut slug = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    slug.trim_end_matches('-').to_owned()
}

pub fn collect_ids(root: &Value) -> BTreeSet<String> {
    let mut ids = BTreeSet::new();
    walk(root, &mut |node| {
        let id = id_of(node);
        if !id.is_empty() {
            ids.insert(id.to_owned());
        }
    });
    ids
}

/// Every id a screen uses, including those its states add.
pub fn ids_of_screen(file: &Value) -> BTreeSet<String> {
    let mut ids = file.get("root").map(collect_ids).unwrap_or_default();
    let states = file.get("states").and_then(Value::as_object);
    for state in states.into_iter().flat_map(|states| states.values()) {
        for entry in at(state, "overrides")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            ids.extend(entry.get("node").map(collect_ids).unwrap_or_default());
        }
    }
    ids
}

pub fn next_free_id(taken: &BTreeSet<String>, base: &str) -> String {
    (1..)
        .map(|n| format!("{base}-{n}"))
        .find(|id| !taken.contains(id))
        .unwrap_or_default()
}

pub fn copy_id(taken: &BTreeSet<String>, id: &str) -> String {
    // A copy of a copy counts on instead of growing its name.
    let base = match id.rsplit_once("-copy") {
        Some((base, "")) => base,
        Some((base, tail))
            if tail.strip_prefix('-').is_some_and(|digits| {
                !digits.is_empty() && digits.bytes().all(|digit| digit.is_ascii_digit())
            }) =>
        {
            base
        }
        _ => id,
    };
    let first = format!("{base}-copy");
    if !taken.contains(&first) {
        return first;
    }
    (2..)
        .map(|n| format!("{first}-{n}"))
        .find(|id| !taken.contains(id))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn ids_are_lowercase_words_joined_by_dashes() {
        assert!(is_valid_id("add-to-cart-2"));
        for bad in ["", "Add", "a--b", "-a", "a_b"] {
            assert!(!is_valid_id(bad), "{bad}");
        }
        assert_eq!(slug("  Sign in / up! "), "sign-in-up");
    }

    #[test]
    fn new_ids_skip_those_a_state_adds() {
        let file = json!({
            "root": {"id": "root", "children": [{"id": "rect-1"}, {"id": "a-copy"}]},
            "states": {"empty": {"overrides": [{"op": "add", "target": "root", "node": {"id": "rect-2"}}]}}
        });
        let taken = ids_of_screen(&file);
        assert_eq!(next_free_id(&taken, "rect"), "rect-3");
        assert_eq!(copy_id(&taken, "a"), "a-copy-2");
        assert_eq!(copy_id(&taken, "a-copy"), "a-copy-2");
        assert_eq!(copy_id(&taken, "a-copy-7"), "a-copy-2");
        assert_eq!(copy_id(&taken, "a-copy-b"), "a-copy-b-copy");
    }
}
