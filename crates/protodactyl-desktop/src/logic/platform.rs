//! Values a layer has on one platform only.

use super::geometry::LayoutNode;
use super::target::{CHANGED_BY_ANOTHER, FieldChange, Refused, refuse, set, unset};
use super::value::{at, children, id_of, text_at, type_of};
use serde_json::{Map, Value, json};

pub const FORMS: [(&str, &str); 2] = [("ios", "iOS"), ("android", "Android")];

pub fn form_label(form: &str) -> &'static str {
    if form == "ios" { "iOS" } else { "Android" }
}

pub fn other_form(form: &str) -> &'static str {
    if form == "ios" { "android" } else { "ios" }
}

fn own<'a>(node: &'a Value, form: &str) -> Option<&'a Map<String, Value>> {
    at(node, "platformSet")?.get(form)?.as_object()
}

/// The values of one platform, by the property they replace.
pub fn entries(node: &Value, form: &str) -> Vec<(String, Value)> {
    own(node, form)
        .into_iter()
        .flatten()
        .map(|(path, value)| (path.clone(), value.clone()))
        .collect()
}

pub fn read_value(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|_| json!(text))
}

/// Text that reads back as the same value.
pub fn value_text(value: &Value) -> String {
    match value {
        Value::String(text)
            if !text.is_empty() && text.trim() == text && read_value(text) == *value =>
        {
            text.clone()
        }
        other => other.to_string(),
    }
}

fn changed_set(node: &Value, form: &str, change: impl FnOnce(&mut Map<String, Value>)) -> Value {
    let mut all = at(node, "platformSet")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let mut values = own(node, form).cloned().unwrap_or_default();
    change(&mut values);
    all.insert(form.into(), Value::Object(values));
    all.retain(|_, values| values.as_object().is_some_and(|values| !values.is_empty()));
    Value::Object(all)
}

/// Writes a value for one platform. A component only takes the whole set at once.
pub fn set_value(
    node: &Value,
    form: &str,
    path: &str,
    value: Value,
    whole: bool,
    fresh: bool,
) -> Result<Vec<FieldChange>, Refused> {
    let exists = own(node, form).is_some_and(|values| values.contains_key(path));
    if exists && fresh {
        return refuse(format!(
            "{path} already has a value for {}. Change it in the list.",
            form_label(form)
        ));
    }
    if !exists && !fresh {
        return refuse(CHANGED_BY_ANOTHER);
    }
    if !whole {
        return Ok(vec![set(&format!("platformSet.{form}.{path}"), value)]);
    }
    let all = changed_set(node, form, |values| {
        values.insert(path.into(), value);
    });
    Ok(vec![set("platformSet", all)])
}

pub fn unset_value(node: &Value, form: &str, path: &str) -> Vec<FieldChange> {
    if !own(node, form).is_some_and(|values| values.contains_key(path)) {
        return Vec::new();
    }
    let rest = changed_set(node, form, |values| {
        values.remove(path);
    });
    if rest.as_object().is_some_and(Map::is_empty) {
        vec![unset("platformSet")]
    } else {
        vec![set("platformSet", rest)]
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HiddenLayer {
    pub id: String,
    pub name: Option<String>,
    pub kind: String,
}

/// The layers that only exist on the platform that is not being shown.
pub fn hidden_for(root: &Value, form: &str) -> Vec<HiddenLayer> {
    if text_at(root, "platform") == Some(other_form(form)) {
        return vec![HiddenLayer {
            id: id_of(root).into(),
            name: text_at(root, "name")
                .filter(|name| !name.is_empty())
                .map(str::to_owned),
            kind: type_of(root).into(),
        }];
    }
    children(root)
        .iter()
        .flat_map(|child| hidden_for(child, form))
        .collect()
}

/// The layers without those of the platform that is not being shown.
pub fn without_other(node: &LayoutNode, root: &Value, form: &str) -> LayoutNode {
    fn prune(node: &LayoutNode, gone: &[HiddenLayer]) -> LayoutNode {
        let stays =
            |child: &&LayoutNode| !child.hidden || !gone.iter().any(|gone| gone.id == child.id);
        LayoutNode {
            children: node
                .children
                .iter()
                .filter(stays)
                .map(|child| prune(child, gone))
                .collect(),
            ..node.clone()
        }
    }
    match hidden_for(root, form) {
        gone if gone.is_empty() => node.clone(),
        gone => prune(node, &gone),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_survive_being_shown_and_read_back() {
        for value in [
            json!(64),
            json!("fill"),
            json!("64"),
            json!(""),
            json!([1, 2]),
        ] {
            assert_eq!(read_value(&value_text(&value)), value);
        }
        assert_eq!(value_text(&json!("fill")), "fill");
        assert_eq!(value_text(&json!("64")), "\"64\"");
    }

    #[test]
    fn a_new_value_is_added_once_and_an_old_one_is_only_changed() {
        let node = json!({"id": "a", "platformSet": {"ios": {"size.h": 44}}});
        assert_eq!(
            set_value(&node, "android", "size.h", json!(64), false, true),
            Ok(vec![set("platformSet.android.size.h", 64)])
        );
        assert!(set_value(&node, "ios", "size.h", json!(64), false, true).is_err());
        assert!(set_value(&node, "ios", "size.w", json!(64), false, false).is_err());
        assert_eq!(
            set_value(&node, "android", "size.h", json!(64), true, true),
            Ok(vec![set(
                "platformSet",
                json!({"ios": {"size.h": 44}, "android": {"size.h": 64}})
            )])
        );
        assert_eq!(unset_value(&node, "ios", "size.h"), [unset("platformSet")]);
        assert!(unset_value(&node, "android", "size.h").is_empty());
    }

    #[test]
    fn layers_of_the_other_platform_are_listed_once() {
        let root = json!({"id": "root", "type": "frame", "children": [
            {"id": "back", "type": "icon", "platform": "ios"},
            {"id": "bar", "type": "frame", "platform": "android", "name": "Bar",
                "children": [{"id": "in", "type": "text", "platform": "android"}]}]});
        let hidden = hidden_for(&root, "ios");
        assert_eq!(hidden.len(), 1);
        assert_eq!(hidden[0].name.as_deref(), Some("Bar"));
        let shown = crate::logic::tree::merge_hidden(
            &LayoutNode {
                id: "root".into(),
                ..LayoutNode::default()
            },
            Some(&root),
        );
        let ids = |node: &LayoutNode| -> Vec<String> {
            node.children.iter().map(|child| child.id.clone()).collect()
        };
        assert_eq!(ids(&shown), ["back", "bar"]);
        assert_eq!(ids(&without_other(&shown, &root, "ios")), ["back"]);
    }
}
