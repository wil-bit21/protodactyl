use super::geometry::LayoutNode;
use super::states::{drop_field, overrides, shown_tree, state_tree};
use super::value::{at, children, find, id_of, present};
use serde_json::{Map, Value, json};

pub const CHANGED_BY_ANOTHER: &str = "Changed by another writer. Your edit was not applied.";
pub const NOT_AVAILABLE_HERE: &str =
    "This change is not available here. Select the base screen to make it.";
pub const LABEL_LIMIT: usize = 80;

pub type Op = Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditTarget {
    pub screen: String,
    pub node: String,
    pub state: Option<String>,
    pub component: Option<String>,
}

impl EditTarget {
    pub fn on(screen: &str, node: &str, state: Option<&str>) -> EditTarget {
        EditTarget {
            screen: screen.into(),
            node: node.into(),
            state: state.map(str::to_owned),
            component: None,
        }
    }

    pub fn inside(component: &str, node: &str) -> EditTarget {
        EditTarget {
            screen: String::new(),
            node: node.into(),
            state: None,
            component: Some(component.into()),
        }
    }

    pub fn with_node(&self, node: &str) -> EditTarget {
        EditTarget {
            node: node.into(),
            ..self.clone()
        }
    }

    pub fn is_plain(&self) -> bool {
        self.state.is_none() && self.component.is_none()
    }

    pub fn allows(&self, action: Action) -> bool {
        self.is_plain()
            || (self.component.is_none() && matches!(action, Action::Add | Action::Remove))
    }

    pub fn path(&self) -> String {
        match &self.component {
            Some(id) => component_path(id),
            None => screen_path(&self.screen),
        }
    }
}

pub fn screen_path(id: &str) -> String {
    format!("screens/{id}.json")
}

pub fn component_path(id: &str) -> String {
    format!("components/{id}.json")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Add,
    Remove,
    Move,
    Duplicate,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FieldChange {
    Set {
        field: String,
        value: Value,
        reset: bool,
    },
    Unset {
        field: String,
        remove: bool,
    },
}

pub fn set(field: &str, value: impl Into<Value>) -> FieldChange {
    FieldChange::Set {
        field: field.into(),
        value: value.into(),
        reset: false,
    }
}

pub fn unset(field: &str) -> FieldChange {
    FieldChange::Unset {
        field: field.into(),
        remove: false,
    }
}

pub fn remove(field: &str) -> FieldChange {
    FieldChange::Unset {
        field: field.into(),
        remove: true,
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Edit {
    pub batch: Vec<Op>,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused(pub String);

pub type Outcome = Result<Edit, Refused>;

pub fn refuse<T>(reason: impl Into<String>) -> Result<T, Refused> {
    Err(Refused(reason.into()))
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LayoutRequest {
    pub screen: String,
    pub state: Option<String>,
    pub mode: Option<String>,
    pub device: Option<String>,
}

pub trait View {
    fn file(&self, path: &str) -> Option<&Value>;

    /// The layout the screen would have after `tried`, without keeping the change.
    fn lay(&self, request: &LayoutRequest, tried: &[Op]) -> Option<LayoutNode>;

    fn screen(&self, id: &str) -> Option<&Value> {
        self.file(&screen_path(id))
    }

    fn base_node(&self, screen: &str, id: &str) -> Option<&Value> {
        find(self.screen(screen)?.get("root")?, id)
    }

    fn tree(&self, target: &EditTarget) -> Option<Value> {
        match &target.component {
            Some(id) => self.file(&component_path(id))?.get("base").cloned(),
            None => shown_tree(self.screen(&target.screen)?, target.state.as_deref()),
        }
    }

    fn node(&self, target: &EditTarget) -> Option<Value> {
        let tree = match &target.state {
            Some(state) if target.component.is_none() => {
                state_tree(self.screen(&target.screen)?, state)?
            }
            _ => self.tree(target)?,
        };
        find(&tree, &target.node).cloned()
    }
}

fn noun(field: &str) -> String {
    let parts: Vec<&str> = field.split('.').collect();
    match (parts[0], parts.get(1)) {
        ("variant", Some(name)) => return format!("{name} variant"),
        ("props", Some(name)) => return format!("{name} prop"),
        _ => {}
    }
    let known = match parts[..parts.len().min(2)].join(".").as_str() {
        "layout.mode" => "layout mode",
        "layout.gap" => "gap",
        "layout.padding" => "padding",
        "layout.align" => "alignment",
        "layout.justify" => "justify",
        "layout.columns" => "columns",
        "layout.rows" => "rows",
        "size.w" => "width",
        "size.h" => "height",
        "size.minW" => "min width",
        "size.maxW" => "max width",
        "size.minH" => "min height",
        "size.maxH" => "max height",
        "position.x" => "x",
        "position.y" => "y",
        "position.absolute" => "absolute position",
        "constraints.h" => "horizontal constraint",
        "constraints.v" => "vertical constraint",
        "stroke.color" => "stroke color",
        "stroke.width" => "stroke width",
        "stroke.align" => "stroke alignment",
        "stroke.dash" => "stroke dash",
        "fill.angle" => "angle",
        "fill.src" => "image source",
        "fill.fit" => "image fit",
        "fill.seed" => "placeholder seed",
        "fill.label" => "placeholder label",
        "fill.style" => "placeholder style",
        "scroll.axis" => "scroll axis",
        "scroll.x" => "scroll x",
        "scroll.y" => "scroll y",
        "motion.enter" => "appear motion",
        "motion.loop" => "repeat motion",
        "motion.press" => "press motion",
        _ => match parts[0] {
            "src" => "source",
            "fit" => "image fit",
            "style" => "text style",
            "align" => "text alignment",
            "maxLines" => "max lines",
            "overflow" => "text overflow",
            "visible" => "visibility",
            "textDecoration" => "text decoration",
            "safeArea" => "safe area",
            other => return other.to_owned(),
        },
    };
    known.to_owned()
}

pub fn label_for(target: &EditTarget, changes: &[FieldChange]) -> String {
    let sets = changes
        .iter()
        .any(|change| matches!(change, FieldChange::Set { .. }));
    let (verb, field) = match changes.first() {
        None => ("change", "node".to_owned()),
        Some(FieldChange::Set { reset, field, .. }) => {
            (if *reset { "reset" } else { "change" }, noun(field))
        }
        Some(FieldChange::Unset { field, .. }) if sets => ("change", noun(field)),
        Some(FieldChange::Unset { remove, field }) => {
            (if *remove { "remove" } else { "reset" }, noun(field))
        }
    };
    format!("{verb} {field} of {}", target.node)
}

pub fn cut_label(label: &str) -> String {
    label.chars().take(LABEL_LIMIT).collect()
}

pub fn state_label(label: &str, state: &str) -> String {
    let suffix = format!(" in @{state}");
    if label.ends_with(&suffix) {
        return cut_label(label);
    }
    let room = LABEL_LIMIT.saturating_sub(suffix.chars().count());
    let label: String = label.chars().take(room).collect();
    format!("{label}{suffix}")
}

pub fn plan_changes(
    view: &dyn View,
    target: &EditTarget,
    changes: Vec<FieldChange>,
    named: Option<&str>,
) -> Outcome {
    let label = named.map_or_else(|| label_for(target, &changes), str::to_owned);
    if target.component.is_some() {
        component_changes(view, target, changes, label)
    } else if let Some(state) = &target.state {
        state_changes(view, target, state, changes, label)
    } else {
        if view.node(target).is_none() {
            return refuse(CHANGED_BY_ANOTHER);
        }
        Ok(Edit {
            batch: plain_ops(target, changes),
            label,
        })
    }
}

/// Changes worked out from the node as it is now.
pub fn plan_of(
    view: &dyn View,
    target: &EditTarget,
    named: Option<&str>,
    changes: impl FnOnce(&Value) -> Vec<FieldChange>,
) -> Outcome {
    plan_try(view, target, named, |node| Ok(changes(node)))
}

/// The same, for changes that the node may not take.
pub fn plan_try(
    view: &dyn View,
    target: &EditTarget,
    named: Option<&str>,
    changes: impl FnOnce(&Value) -> Result<Vec<FieldChange>, Refused>,
) -> Outcome {
    let Some(node) = view.node(target) else {
        return refuse(CHANGED_BY_ANOTHER);
    };
    plan_changes(view, target, changes(&node)?, named)
}

fn plain_ops(target: &EditTarget, changes: Vec<FieldChange>) -> Vec<Op> {
    let mut sets = Map::new();
    let mut unsets = Vec::new();
    for change in changes {
        match change {
            FieldChange::Set { field, value, .. } => {
                sets.insert(field, value);
            }
            FieldChange::Unset { field, .. } => unsets.push(field),
        }
    }
    let mut batch = Vec::new();
    if !sets.is_empty() {
        batch.push(
            json!({"op": "node.set", "screen": target.screen, "id": target.node, "set": sets}),
        );
    }
    if !unsets.is_empty() {
        batch.push(
            json!({"op": "node.unset", "screen": target.screen, "id": target.node, "keys": unsets}),
        );
    }
    batch
}

fn state_changes(
    view: &dyn View,
    target: &EditTarget,
    state: &str,
    changes: Vec<FieldChange>,
    label: String,
) -> Outcome {
    let label = state_label(&label, state);
    let loaded = view.screen(&target.screen).and_then(|file| {
        let tree = state_tree(file, state)?;
        Some((
            overrides(file, state)?.to_vec(),
            find(&tree, &target.node)?.clone(),
        ))
    });
    let Some((mut list, shown)) = loaded else {
        return refuse(CHANGED_BY_ANOTHER);
    };
    let base = view.base_node(&target.screen, &target.node);
    let mut dropped = false;
    let mut hidden = Map::new();
    let mut sets = Map::new();
    for change in changes {
        match change {
            FieldChange::Set {
                field,
                value,
                reset: false,
            } => {
                sets.insert(field, value);
            }
            FieldChange::Unset {
                field,
                remove: true,
            } => {
                if present(&shown, &field).is_some() {
                    hidden.insert(field, Value::Null);
                }
            }
            FieldChange::Set { field, .. } | FieldChange::Unset { field, .. } => {
                let result = drop_field(&list, &target.node, &field, base);
                if result.dropped {
                    list = result.next;
                    dropped = true;
                }
            }
        }
    }
    hidden.extend(sets);
    let mut batch = Vec::new();
    if dropped {
        batch.push(
            json!({"op": "state.set", "screen": target.screen, "state": state, "overrides": list}),
        );
    }
    if !hidden.is_empty() {
        batch.push(json!({
            "op": "state.override", "screen": target.screen, "state": state,
            "override": {"target": target.node, "set": hidden}
        }));
    }
    Ok(Edit { batch, label })
}

fn index_path(node: &Value, id: &str, path: String) -> Option<String> {
    if id_of(node) == id {
        return Some(path);
    }
    children(node)
        .iter()
        .enumerate()
        .find_map(|(at, child)| index_path(child, id, format!("{path}.children.{at}")))
}

fn unset_default(field: &str) -> Option<Value> {
    Some(match field {
        "stroke.align" => json!("inside"),
        "stroke.dash" | "effects" | "safeArea" => json!([]),
        "position.absolute" | "compare.ignore" => json!(false),
        "scroll.x" | "scroll.y" => json!(0),
        "fill.style" => json!("photo"),
        "platformSet" => json!({}),
        _ => return None,
    })
}

fn unset_entry(node: &Value, field: &str) -> Option<(String, Value)> {
    if let Some((map, name)) = field
        .split_once('.')
        .filter(|(map, _)| matches!(*map, "variant" | "props"))
    {
        let mut rest = node.get(map)?.as_object()?.clone();
        rest.remove(name)?;
        return Some((map.to_owned(), Value::Object(rest)));
    }
    let current = present(node, field)?;
    match unset_default(field) {
        Some(fallback) if *current == fallback => None,
        Some(fallback) => Some((field.to_owned(), fallback)),
        None => Some((field.to_owned(), Value::Null)),
    }
}

fn component_changes(
    view: &dyn View,
    target: &EditTarget,
    changes: Vec<FieldChange>,
    label: String,
) -> Outcome {
    let id = target.component.as_deref().unwrap_or_default();
    let found = view.file(&component_path(id)).and_then(|file| {
        let base = file.get("base")?;
        Some((
            index_path(base, &target.node, "base".into())?,
            find(base, &target.node)?,
        ))
    });
    let Some((path, node)) = found else {
        return refuse(CHANGED_BY_ANOTHER);
    };
    let mut sets = Map::new();
    for change in changes {
        let entry = match change {
            FieldChange::Set { field, value, .. } => Some((field, value)),
            FieldChange::Unset { field, .. } => unset_entry(node, &field),
        };
        if let Some((field, value)) = entry {
            sets.insert(format!("{path}.{field}"), value);
        }
    }
    let batch = if sets.is_empty() {
        Vec::new()
    } else {
        vec![json!({"op": "component.set", "id": id, "set": sets})]
    };
    Ok(Edit { batch, label })
}

pub enum NodeAction {
    Add {
        parent: String,
        node: Value,
    },
    Remove {
        cascade: bool,
    },
    Move {
        parent: String,
        index: Option<usize>,
    },
    Duplicate {
        new_id: String,
    },
}

pub fn plan_action(
    view: &dyn View,
    target: &EditTarget,
    action: NodeAction,
    label: &str,
) -> Outcome {
    let (screen, id) = (&target.screen, &target.node);
    if let Some(state) = target
        .state
        .as_deref()
        .filter(|_| target.component.is_none())
    {
        let Some(tree) = view.screen(screen).and_then(|file| state_tree(file, state)) else {
            return refuse(CHANGED_BY_ANOTHER);
        };
        let entry = match action {
            NodeAction::Add { parent, node } if find(&tree, &parent).is_some() => {
                json!({"op": "add", "target": parent, "node": node})
            }
            NodeAction::Remove { .. } if find(&tree, id).is_some() => {
                json!({"op": "remove", "target": id})
            }
            NodeAction::Move { .. } | NodeAction::Duplicate { .. } => {
                return refuse(NOT_AVAILABLE_HERE);
            }
            _ => return refuse(CHANGED_BY_ANOTHER),
        };
        return Ok(Edit {
            batch: vec![
                json!({"op": "state.override", "screen": screen, "state": state, "override": entry}),
            ],
            label: state_label(label, state),
        });
    }
    if target.component.is_some() {
        return refuse(NOT_AVAILABLE_HERE);
    }
    let op = match action {
        NodeAction::Add { parent, node } => {
            json!({"op": "node.add", "screen": screen, "parent": parent, "node": node})
        }
        NodeAction::Remove { cascade: false } => {
            json!({"op": "node.rm", "screen": screen, "id": id})
        }
        NodeAction::Remove { cascade: true } => {
            json!({"op": "node.rm", "screen": screen, "id": id, "cascade": true})
        }
        NodeAction::Move { parent, index } => {
            let mut op = json!({"op": "node.mv", "screen": screen, "id": id, "parent": parent});
            if let Some(index) = index {
                op["index"] = json!(index);
            }
            op
        }
        NodeAction::Duplicate { new_id } => {
            json!({"op": "node.dup", "screen": screen, "id": id, "newId": new_id})
        }
    };
    Ok(Edit {
        batch: vec![op],
        label: label.to_owned(),
    })
}

/// What a field goes back to when it is reset, where leaving it out is not possible.
fn reset_value(field: &str) -> Option<Value> {
    let fixed = match field {
        "position.x" | "position.y" | "scroll.x" | "scroll.y" => json!(0),
        "constraints.h" => json!("left"),
        "constraints.v" => json!("top"),
        "fill.angle" => json!(180),
        "stroke.color" => json!("#000000"),
        "stroke.width" => json!(1),
        _ => {
            let parts: Vec<&str> = field.split('.').collect();
            let index = |part: &str| part.parse::<usize>().is_ok();
            return match parts[..] {
                ["layout", "padding", side] | ["radius", side] if index(side) => Some(json!(0)),
                ["effects", at, key] if index(at) => match key {
                    "x" | "spread" => Some(json!(0)),
                    "y" => Some(json!(4)),
                    "blur" => Some(json!(8)),
                    "color" => Some(json!("#00000033")),
                    _ => None,
                },
                _ => None,
            };
        }
    };
    Some(fixed)
}

pub fn reset(field: &str) -> FieldChange {
    match reset_value(field) {
        None => unset(field),
        Some(value) => FieldChange::Set {
            field: field.into(),
            value,
            reset: true,
        },
    }
}

/// The value written in the file for a field, which may be a token reference.
pub fn stored<'a>(node: &'a Value, field: &str) -> Option<&'a Value> {
    at(node, field).filter(|value| !value.is_null())
}

#[cfg(test)]
pub mod testing {
    use super::*;
    use std::collections::BTreeMap;

    #[derive(Default)]
    pub struct Files(pub BTreeMap<String, Value>);

    impl Files {
        pub fn screen(root: Value) -> Files {
            Files(BTreeMap::from([(
                "screens/home.json".to_owned(),
                json!({"root": root}),
            )]))
        }

        pub fn with(mut self, path: &str, file: Value) -> Files {
            self.0.insert(path.into(), file);
            self
        }
    }

    impl View for Files {
        fn file(&self, path: &str) -> Option<&Value> {
            self.0.get(path)
        }

        fn lay(&self, _: &LayoutRequest, _: &[Op]) -> Option<LayoutNode> {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::Files;
    use super::*;

    fn files() -> Files {
        Files::default()
            .with(
                "screens/home.json",
                json!({
                    "root": {"id": "root", "type": "frame", "children": [
                        {"id": "a", "type": "text", "text": "Hi", "fill": "#111111"}
                    ]},
                    "states": {"error": {"overrides": [{"target": "a", "set": {"text": "Oops"}}]}}
                }),
            )
            .with(
                "components/card.json",
                json!({"id": "card", "base": {"id": "card", "type": "frame", "children": [
                    {"id": "label", "type": "text", "text": "x", "opacity": 0.5}
                ]}}),
            )
    }

    #[test]
    fn the_base_screen_is_edited_directly() {
        let target = EditTarget::on("home", "a", None);
        let edit = plan_changes(
            &files(),
            &target,
            vec![set("text", "Hello"), unset("fill")],
            None,
        )
        .unwrap();
        assert_eq!(edit.label, "change text of a");
        assert_eq!(
            edit.batch,
            [
                json!({"op": "node.set", "screen": "home", "id": "a", "set": {"text": "Hello"}}),
                json!({"op": "node.unset", "screen": "home", "id": "a", "keys": ["fill"]})
            ]
        );
    }

    #[test]
    fn a_state_edit_becomes_an_override() {
        let target = EditTarget::on("home", "a", Some("error"));
        let edit = plan_changes(&files(), &target, vec![set("fill", "#ff0000")], None).unwrap();
        assert_eq!(edit.label, "change fill of a in @error");
        assert_eq!(
            edit.batch,
            [
                json!({"op": "state.override", "screen": "home", "state": "error",
                "override": {"target": "a", "set": {"fill": "#ff0000"}}})
            ]
        );
        let edit = plan_changes(&files(), &target, vec![unset("text")], None).unwrap();
        assert_eq!(
            edit.batch,
            [json!({"op": "state.set", "screen": "home", "state": "error", "overrides": []})]
        );
        let edit = plan_changes(&files(), &target, vec![remove("fill")], None).unwrap();
        assert_eq!(edit.batch[0]["override"]["set"], json!({"fill": null}));
    }

    #[test]
    fn a_component_edit_addresses_the_node_by_its_place() {
        let target = EditTarget::inside("card", "label");
        let edit = plan_changes(
            &files(),
            &target,
            vec![set("text", "y"), unset("opacity"), unset("fill")],
            None,
        )
        .unwrap();
        assert_eq!(
            edit.batch,
            [json!({"op": "component.set", "id": "card", "set": {
                "base.children.0.text": "y", "base.children.0.opacity": null}})]
        );
    }

    #[test]
    fn states_take_new_layers_but_do_not_move_them() {
        let target = EditTarget::on("home", "a", Some("error"));
        let add = NodeAction::Add {
            parent: "root".into(),
            node: json!({"id": "b"}),
        };
        let edit = plan_action(&files(), &target, add, "draw b").unwrap();
        assert_eq!(edit.batch[0]["override"]["op"], "add");
        let moved = NodeAction::Move {
            parent: "root".into(),
            index: Some(0),
        };
        assert_eq!(
            plan_action(&files(), &target, moved, "move a"),
            refuse(NOT_AVAILABLE_HERE)
        );
    }

    #[test]
    fn long_labels_keep_the_state_at_the_end() {
        let label = state_label(&"x".repeat(200), "error");
        assert_eq!(label.chars().count(), LABEL_LIMIT);
        assert!(label.ends_with(" in @error"));
    }
}
