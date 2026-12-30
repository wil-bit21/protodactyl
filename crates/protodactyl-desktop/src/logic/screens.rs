use super::ids::{is_valid_id, slug};
use super::target::{CHANGED_BY_ANOTHER, Edit, Outcome, View, component_path, refuse, screen_path};
use super::value::{children, find, id_of, parent_of, text_at};
use serde_json::{Value, json};

fn edit(op: Value, label: String) -> Edit {
    Edit {
        batch: vec![op],
        label,
    }
}

fn free(prefix: &str, taken: impl Fn(&str) -> bool) -> String {
    (1..)
        .map(|n| format!("{prefix}-{n}"))
        .find(|id| !taken(id))
        .unwrap_or_default()
}

pub fn plan_add(view: &dyn View) -> (Edit, String) {
    let id = free("screen", |id| view.screen(id).is_some());
    let label = format!("add screen {id}");
    (edit(json!({"op": "screen.add", "id": id}), label), id)
}

/// Adds a state under the name that was typed, or the next free one.
pub fn plan_add_state(
    view: &dyn View,
    screen: &str,
    named: &str,
) -> Result<(Edit, String), super::target::Refused> {
    let Some(file) = view.screen(screen) else {
        return refuse(CHANGED_BY_ANOTHER);
    };
    let state = match named {
        "" => free("state", |id| {
            file.get("states")
                .is_some_and(|states| states.get(id).is_some())
        }),
        named => named.to_owned(),
    };
    let label = format!("add state {state} to {screen}");
    let op = json!({"op": "state.add", "screen": screen, "state": state});
    Ok((edit(op, label), state))
}

fn checked(name: &str) -> Result<(), super::target::Refused> {
    if is_valid_id(name) {
        Ok(())
    } else {
        refuse("Use lowercase letters, numbers and dashes, like sign-in.")
    }
}

pub fn plan_rename(view: &dyn View, id: &str, to: &str) -> Outcome {
    checked(to)?;
    if id != to && view.screen(to).is_some() {
        return refuse(format!("A screen named {to} already exists."));
    }
    if id == to {
        return Ok(Edit::default());
    }
    Ok(edit(
        json!({"op": "screen.rename", "id": id, "to": to}),
        format!("rename screen {id} to {to}"),
    ))
}

pub fn plan_remove(id: &str, cascade: bool) -> Edit {
    let mut op = json!({"op": "screen.rm", "id": id});
    if cascade {
        op["cascade"] = json!(true);
    }
    let also = if cascade { " and its links" } else { "" };
    edit(op, format!("delete screen {id}{also}"))
}

pub fn plan_remove_state(screen: &str, state: &str, cascade: bool) -> Edit {
    let mut op = json!({"op": "state.rm", "screen": screen, "state": state});
    if cascade {
        op["cascade"] = json!(true);
    }
    let label = if cascade {
        format!("delete state {state} and its links")
    } else {
        format!("delete state {state} of {screen}")
    };
    edit(op, label)
}

pub fn plan_start(screen: &str, state: Option<&str>) -> Edit {
    let reference = state.map_or(screen.to_owned(), |state| format!("{screen}@{state}"));
    let label = format!("start the flow at {reference}");
    edit(json!({"op": "flow.start", "screen": reference}), label)
}

pub fn plan_set(screen: &str, field: &str, value: Value) -> Edit {
    let noun = if field == "statusBar" {
        "status bar"
    } else {
        field
    };
    edit(
        json!({"op": "screen.set", "screen": screen, "set": {field: value}}),
        format!("change {noun} of {screen}"),
    )
}

/// One change to how the status bar of a screen is drawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BarEdit {
    Style(Option<String>),
    Mode(String, String),
    PerMode(bool),
}

fn next_bar(current: Option<&Value>, edit: &BarEdit, modes: &[String]) -> Value {
    let single = current.and_then(Value::as_str).unwrap_or("auto");
    let by_mode = current.and_then(Value::as_object);
    let expanded = || {
        let each = modes.iter().map(|mode| (mode.clone(), json!(single)));
        by_mode.cloned().unwrap_or_else(|| each.collect())
    };
    match edit {
        BarEdit::Style(style) => json!(style),
        BarEdit::Mode(mode, style) => {
            let mut bars = expanded();
            bars.insert(mode.clone(), json!(style));
            Value::Object(bars)
        }
        BarEdit::PerMode(true) => Value::Object(expanded()),
        BarEdit::PerMode(false) => match by_mode {
            None => current.cloned().unwrap_or(Value::Null),
            Some(bars) => modes
                .iter()
                .find_map(|mode| bars.get(mode))
                .or(bars.values().next())
                .cloned()
                .unwrap_or(json!("auto")),
        },
    }
}

/// A state keeps its own status bar, so there the whole screen is written.
pub fn plan_status_bar(
    view: &dyn View,
    screen: &str,
    state: Option<&str>,
    edit: &BarEdit,
    modes: &[String],
) -> Outcome {
    let Some(file) = view.screen(screen) else {
        return refuse(CHANGED_BY_ANOTHER);
    };
    let label = match state {
        None => format!("change status bar of {screen}"),
        Some(state) => format!("change status bar of {screen} in @{state}"),
    };
    let holder = match state {
        None => Some(file),
        Some(state) => file.get("states").and_then(|states| states.get(state)),
    };
    let Some(holder) = holder else {
        return refuse(CHANGED_BY_ANOTHER);
    };
    let current = holder.get("statusBar").filter(|bar| !bar.is_null());
    let next = next_bar(current, edit, modes);
    let mut batch = Vec::new();
    if next != current.cloned().unwrap_or(Value::Null) {
        batch.push(match state {
            None => json!({"op": "screen.set", "screen": screen, "set": {"statusBar": next}}),
            Some(state) => {
                let mut whole = file.clone();
                if let Some(entry) = whole["states"][state].as_object_mut() {
                    entry.remove("statusBar");
                    if !next.is_null() {
                        entry.insert("statusBar".into(), next);
                    }
                }
                json!({"op": "screen.put", "screen": whole})
            }
        });
    }
    Ok(Edit { batch, label })
}

fn unique_component(view: &dyn View, wanted: &str) -> String {
    let taken = |id: &str| view.file(&component_path(id)).is_some();
    if !taken(wanted) {
        return wanted.to_owned();
    }
    (2..)
        .map(|n| format!("{wanted}-{n}"))
        .find(|id| !taken(id))
        .unwrap_or_default()
}

pub fn plan_new_component(view: &dyn View) -> (Edit, String) {
    let id = unique_component(view, "new-component");
    let base = json!({"id": id, "type": "frame", "size": {"w": 160, "h": 48}});
    let op = json!({"op": "component.add", "component": {"schema": "protodactyl/1", "id": id, "base": base}});
    let label = format!("add component {id}");
    (edit(op, label), id)
}

pub fn plan_make_component(
    view: &dyn View,
    screen: &str,
    node: &str,
) -> Result<(Edit, String), super::target::Refused> {
    let Some(root) = view.screen(screen).and_then(|file| file.get("root")) else {
        return refuse(CHANGED_BY_ANOTHER);
    };
    if id_of(root) == node {
        return refuse("The screen's root cannot become a component.");
    }
    let (Some(own), Some(parent)) = (find(root, node), parent_of(root, node)) else {
        return refuse(CHANGED_BY_ANOTHER);
    };
    let index = children(parent)
        .iter()
        .position(|child| id_of(child) == node)
        .unwrap_or_default();
    let named = text_at(own, "name")
        .map(slug)
        .filter(|name| !name.is_empty());
    let id = unique_component(view, &named.unwrap_or_else(|| slug(node)));
    let mut base = own.clone();
    base["id"] = json!(id);
    let instance = json!({"id": node, "type": "instance", "component": id});
    let batch = vec![
        json!({"op": "component.add", "component": {"schema": "protodactyl/1", "id": id, "base": base}}),
        json!({"op": "node.rm", "screen": screen, "id": node}),
        json!({"op": "node.add", "screen": screen, "parent": id_of(parent), "index": index, "node": instance}),
    ];
    let label = format!("make component {id} from {node}");
    Ok((Edit { batch, label }, id))
}

pub fn plan_remove_component(id: &str) -> Edit {
    edit(
        json!({"op": "component.rm", "id": id}),
        format!("remove component {id}"),
    )
}

/// What still uses a screen or state, in words, and what else would go with it.
pub fn referenced_text(
    kind: &str,
    name: &str,
    references: &[String],
    flows: &Value,
) -> (String, String) {
    let links = flows.get("links").and_then(Value::as_array);
    let mut phrases: Vec<String> = Vec::new();
    let mut seen: Vec<usize> = Vec::new();
    let mut start = false;
    for text in references {
        let index = text
            .split_once("links[")
            .and_then(|(_, rest)| rest.split(']').next()?.parse::<usize>().ok());
        match index {
            Some(index) if seen.contains(&index) => {}
            Some(index) => {
                seen.push(index);
                phrases.push(match links.and_then(|links| links.get(index)) {
                    Some(link) => format!(
                        "the {} link from {}",
                        text_at(link, "on").unwrap_or("tap"),
                        text_at(link, "from").unwrap_or("a node")
                    ),
                    None => format!("link {}", index + 1),
                });
            }
            None if text.contains("start") => start = true,
            None => phrases.push(text.trim_start_matches("flows.json ").to_owned()),
        }
    }
    let mut also = Vec::new();
    match seen.len() {
        0 => {}
        1 => also.push("1 link".to_owned()),
        count => also.push(format!("{count} links")),
    }
    if start {
        phrases.push("the start screen".into());
        also.push("the start screen setting".into());
    }
    let label = if kind == "screen" { "Screen" } else { "State" };
    let also = match also.join(" and ") {
        also if also.is_empty() => also,
        also => format!(" and also {also}"),
    };
    (
        format!("{label} {name} is still used by {}.", phrases.join(" and ")),
        format!("Remove anyway will remove this {kind}{also}."),
    )
}

pub fn screen_ids(files: &std::collections::BTreeMap<String, Value>, folder: &str) -> Vec<String> {
    files
        .keys()
        .filter_map(|path| {
            path.strip_prefix(folder)?
                .strip_prefix('/')?
                .strip_suffix(".json")
                .map(str::to_owned)
        })
        .collect()
}

pub fn exists(view: &dyn View, screen: &str, state: Option<&str>) -> bool {
    view.file(&screen_path(screen)).is_some_and(|file| {
        state.is_none_or(|state| {
            file.get("states")
                .is_some_and(|states| states.get(state).is_some())
        })
    })
}

#[cfg(test)]
mod tests {
    use super::super::target::testing::Files;
    use super::*;

    fn files() -> Files {
        Files::default().with(
            "screens/screen-1.json",
            json!({"root": {"id": "root", "children": [{"id": "a"}, {"id": "hero", "name": "Hero Card", "type": "frame"}]},
                "states": {"state-1": {}}}),
        )
    }

    #[test]
    fn new_screens_and_states_take_free_names() {
        assert_eq!(plan_add(&files()).1, "screen-2");
        assert_eq!(
            plan_add_state(&files(), "screen-1", "").unwrap().1,
            "state-2"
        );
        assert!(plan_add_state(&files(), "gone", "").is_err());
    }

    #[test]
    fn a_rename_needs_a_free_valid_name() {
        assert!(plan_rename(&files(), "screen-1", "Sign In").is_err());
        assert!(plan_rename(&files(), "other", "screen-1").is_err());
        let edit = plan_rename(&files(), "screen-1", "sign-in").unwrap();
        assert_eq!(
            edit.batch[0],
            json!({"op": "screen.rename", "id": "screen-1", "to": "sign-in"})
        );
    }

    #[test]
    fn a_layer_becomes_a_component_in_its_place() {
        let (edit, id) = plan_make_component(&files(), "screen-1", "hero").unwrap();
        assert_eq!(id, "hero-card");
        assert_eq!(edit.batch[2]["index"], 1);
        assert_eq!(edit.batch[2]["node"]["component"], "hero-card");
        assert!(plan_make_component(&files(), "screen-1", "root").is_err());
    }

    #[test]
    fn references_read_as_a_sentence() {
        let flows = json!({"links": [{"from": "home/buy", "on": "tap"}]});
        let references = [
            "flows.json links[0].to".to_owned(),
            "flows.json start".to_owned(),
        ];
        assert_eq!(
            referenced_text("screen", "cart", &references, &flows),
            (
                "Screen cart is still used by the tap link from home/buy and the start screen.".into(),
                "Remove anyway will remove this screen and also 1 link and the start screen setting.".into()
            )
        );
    }

    #[test]
    fn a_status_bar_is_set_as_a_whole_per_mode_and_per_state() {
        let view = Files::default().with(
            "screens/home.json",
            json!({"id": "home", "statusBar": "light", "root": {"id": "root"}, "states": {"empty": {"overrides": []}}}),
        );
        let modes = ["day".to_owned(), "night".to_owned()];
        let plan = |state, edit| plan_status_bar(&view, "home", state, &edit, &modes).unwrap();
        let each = plan(None, BarEdit::PerMode(true));
        let bars = json!({"day": "light", "night": "light"});
        assert_eq!(each.batch[0]["set"]["statusBar"], bars);
        let one = plan(None, BarEdit::Mode("night".into(), "dark".into()));
        assert_eq!(one.batch[0]["set"]["statusBar"]["night"], "dark");
        assert!(plan(None, BarEdit::PerMode(false)).batch.is_empty());
        let own = plan(Some("empty"), BarEdit::Style(Some("dark".into())));
        assert_eq!(
            own.batch[0]["screen"]["states"]["empty"]["statusBar"],
            "dark"
        );
        assert_eq!(own.batch[0]["screen"]["statusBar"], "light");
    }
}
