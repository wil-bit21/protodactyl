use std::collections::{BTreeMap, BTreeSet};

use protodactyl_model::path::apply_set;
use protodactyl_model::schema::FileKind;
use protodactyl_model::{Node, PlatformForm, REFUSED_PATHS, Result};
use serde_json::{Map, Value};

use super::{Ctx, ParamDef, Snippet, expand_value, internal};

const PLATFORM: &str = "platform";
const ADAPTIVE: &str = "adaptive";
const AUTO: &str = "auto";

const AUTO_ICONS: [(&str, &str, &str); 2] = [
    ("leading", "chevron-left", "arrow-left"),
    ("action", "ellipsis", "ellipsis-vertical"),
];

pub(super) fn is_auto(def: &ParamDef, value: &Value) -> bool {
    value == AUTO && def.default == AUTO
}

pub(super) fn expand(snippet: &Snippet, params: &BTreeMap<String, Value>) -> Result<Node> {
    match params.get(PLATFORM).and_then(Value::as_str) {
        Some(ADAPTIVE) => {
            let ios = expand_form(snippet, params, Some(PlatformForm::Ios))?;
            let android = expand_form(snippet, params, Some(PlatformForm::Android))?;
            merge(snippet.name, &ios, &android)
        }
        chosen => expand_form(snippet, params, chosen.and_then(PlatformForm::parse)),
    }
}

fn expand_form(
    snippet: &Snippet,
    params: &BTreeMap<String, Value>,
    form: Option<PlatformForm>,
) -> Result<Node> {
    let mut params = params.clone();
    if let Some(form) = form {
        params.insert(PLATFORM.to_string(), Value::from(form.key()));
        for (name, ios, android) in AUTO_ICONS {
            if let Some(value) = params.get_mut(name)
                && value == AUTO
            {
                *value = Value::from(match form {
                    PlatformForm::Ios => ios,
                    PlatformForm::Android => android,
                });
            }
        }
    }
    let ctx = Ctx {
        params: &params,
        item: None,
    };
    let value = expand_value(&snippet.template, &ctx)?;
    serde_json::from_value(value).map_err(|e| {
        internal(format!(
            "snippet {} expands to an invalid node: {e}",
            snippet.name
        ))
    })
}

fn merge(snippet: &str, ios: &Node, android: &Node) -> Result<Node> {
    let merged = merge_node(snippet, ios, android)?;
    let mut seen = BTreeSet::new();
    if let Some(twice) = merged.walk().find(|node| !seen.insert(node.id.as_str())) {
        return Err(internal(format!(
            "snippet {snippet}: node {:?} sits under different parents on iOS and Android",
            twice.id.as_str()
        )));
    }
    Ok(merged)
}

fn merge_node(snippet: &str, ios: &Node, android: &Node) -> Result<Node> {
    let mut merged = childless(ios);
    let wanted = childless(android);
    let mut set = BTreeMap::new();
    collect_differences("", &fields(&merged)?, &fields(&wanted)?, &mut set);
    if let Some(path) = set
        .keys()
        .find(|path| REFUSED_PATHS.contains(&path.split('.').next().unwrap_or("")))
    {
        return Err(internal(format!(
            "snippet {snippet}: node {:?} cannot differ in {path:?} between iOS and Android",
            ios.id.as_str()
        )));
    }
    if !set.is_empty() {
        let applied = apply_set(&merged, FileKind::Screen, &["root"], &set);
        if applied.ok().as_ref() != Some(&wanted) {
            let paths: Vec<&str> = set.keys().map(String::as_str).collect();
            return Err(internal(format!(
                "snippet {snippet}: node {:?} does not reach its Android form through {}",
                ios.id.as_str(),
                paths.join(", ")
            )));
        }
        merged
            .platform_set
            .insert(PlatformForm::Android.key().to_string(), set);
    }
    merged.children = merge_children(snippet, ios, android)?;
    Ok(merged)
}

fn merge_children(snippet: &str, ios: &Node, android: &Node) -> Result<Vec<Node>> {
    let position = |id: &str| android.children.iter().position(|c| c.id.as_str() == id);
    let mut out = Vec::new();
    let mut taken = 0;
    for child in &ios.children {
        let Some(at) = position(child.id.as_str()) else {
            out.push(only_on(child, PlatformForm::Ios));
            continue;
        };
        if at < taken {
            return Err(internal(format!(
                "snippet {snippet}: the children of {:?} come in another order on Android, at {:?}",
                ios.id.as_str(),
                child.id.as_str()
            )));
        }
        let before = &android.children[taken..at];
        out.extend(before.iter().map(|c| only_on(c, PlatformForm::Android)));
        out.push(merge_node(snippet, child, &android.children[at])?);
        taken = at + 1;
    }
    let rest = &android.children[taken..];
    out.extend(rest.iter().map(|c| only_on(c, PlatformForm::Android)));
    Ok(out)
}

fn only_on(node: &Node, form: PlatformForm) -> Node {
    let mut only = node.clone();
    only.platform = Some(form);
    only
}

fn childless(node: &Node) -> Node {
    let mut alone = node.clone();
    alone.children.clear();
    alone
}

fn fields(node: &Node) -> Result<Map<String, Value>> {
    match serde_json::to_value(node) {
        Ok(Value::Object(map)) => Ok(map),
        _ => Err(internal(format!("node {:?} is not an object", node.id))),
    }
}

fn collect_differences(
    prefix: &str,
    ios: &Map<String, Value>,
    android: &Map<String, Value>,
    out: &mut BTreeMap<String, Value>,
) {
    let keys: BTreeSet<&String> = ios.keys().chain(android.keys()).collect();
    for key in keys {
        let path = format!("{prefix}{key}");
        match (ios.get(key), android.get(key)) {
            (left, right) if left == right => {}
            (Some(Value::Object(left)), Some(Value::Object(right))) => {
                collect_differences(&format!("{path}."), left, right, out);
            }
            (_, right) => {
                out.insert(path, right.cloned().unwrap_or(Value::Null));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn snippet(ios: Value, android: Value) -> Snippet {
        Snippet {
            name: "probe",
            description: String::new(),
            params: BTreeMap::new(),
            tokens: Vec::new(),
            template: json!({ "$switch": "platform", "ios": ios, "android": android }),
        }
    }

    fn adaptive(ios: Value, android: Value) -> Result<Node> {
        let params = BTreeMap::from([(PLATFORM.to_string(), json!(ADAPTIVE))]);
        expand(&snippet(ios, android), &params)
    }

    fn frame(id: &str, children: Value) -> Value {
        json!({ "id": id, "type": "frame", "children": children })
    }

    #[test]
    fn refused_path_in_a_merge_is_an_internal_error() {
        let error = adaptive(
            frame("root", json!([{ "id": "a", "type": "frame" }])),
            frame("root", json!([{ "id": "a", "type": "rect" }])),
        )
        .unwrap_err();
        assert_eq!(error.code, protodactyl_model::ErrorCode::Internal);
        for part in ["probe", "\"a\"", "\"type\""] {
            assert!(error.message.contains(part), "{}", error.message);
        }
    }

    #[test]
    fn a_node_that_moves_or_changes_order_is_an_internal_error() {
        let leaf = |id: &str| json!({ "id": id, "type": "frame" });
        let moved = adaptive(
            frame("root", json!([frame("box", json!([leaf("a")]))])),
            frame("root", json!([frame("box", json!([])), leaf("a")])),
        )
        .unwrap_err();
        assert!(moved.message.contains("different parents"));
        let swapped = adaptive(
            frame("root", json!([leaf("a"), leaf("b")])),
            frame("root", json!([leaf("b"), leaf("a")])),
        )
        .unwrap_err();
        assert!(swapped.message.contains("another order"));
    }

    #[test]
    fn platform_only_nodes_sit_after_the_shared_node_they_follow() {
        let leaf = |id: &str| json!({ "id": id, "type": "frame" });
        let node = adaptive(
            frame("root", json!([leaf("a"), leaf("i"), leaf("b")])),
            frame("root", json!([leaf("a"), leaf("d"), leaf("b"), leaf("e")])),
        )
        .unwrap();
        let ids: Vec<&str> = node.children.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["a", "i", "d", "b", "e"]);
        assert_eq!(node.children[1].platform, Some(PlatformForm::Ios));
        assert_eq!(node.children[2].platform, Some(PlatformForm::Android));
        assert_eq!(node.children[3].platform, None);
    }

    #[test]
    fn a_property_missing_on_android_is_unset_there() {
        let node = adaptive(
            json!({ "id": "a", "type": "frame", "fill": "#ffffff", "size": { "w": 10, "h": 4 } }),
            json!({ "id": "a", "type": "frame", "size": { "w": 10, "h": 8 } }),
        )
        .unwrap();
        assert_eq!(
            serde_json::to_value(&node.platform_set).unwrap(),
            json!({ "android": { "fill": null, "size.h": 8 } })
        );
    }
}
