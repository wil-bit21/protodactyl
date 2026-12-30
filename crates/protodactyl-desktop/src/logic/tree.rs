use super::drop::{DropAnchor, instance_refusal, is_container, refuse_target};
use super::geometry::LayoutNode;
use super::value::{children, find, id_of, parent_of, text_at, type_of};
use serde_json::Value;
use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub id: String,
    pub name: Option<String>,
    pub kind: String,
    pub depth: usize,
    pub has_children: bool,
    pub expanded: bool,
    pub hidden: bool,
    /// Scrolled out of view, unless a layer above it says so already.
    pub offscreen: bool,
    /// The only platform it exists on.
    pub platform: Option<String>,
    /// Only the open state has it.
    pub added: bool,
}

/// The layers a state adds to its screen.
pub fn added_ids(screen: Option<&Value>, state: Option<&str>) -> BTreeSet<String> {
    fn collect(node: &Value, base: Option<&Value>, ids: &mut BTreeSet<String>) {
        if base.is_none_or(|base| find(base, id_of(node)).is_none()) {
            ids.insert(id_of(node).into());
        }
        for child in children(node) {
            collect(child, base, ids);
        }
    }
    let mut ids = BTreeSet::new();
    let overrides = screen.zip(state).and_then(|(screen, state)| {
        screen
            .get("states")?
            .get(state)?
            .get("overrides")?
            .as_array()
    });
    for entry in overrides.into_iter().flatten() {
        let Some(node) = entry.get("node").filter(|node| node.is_object()) else {
            continue;
        };
        match text_at(entry, "op") {
            Some("add") => collect(node, None, &mut ids),
            Some("replace") => {
                collect(node, screen.and_then(|screen| screen.get("root")), &mut ids)
            }
            _ => {}
        }
    }
    ids
}

fn hidden_node(raw: &Value) -> LayoutNode {
    LayoutNode {
        id: id_of(raw).into(),
        kind: text_at(raw, "type").unwrap_or("frame").into(),
        hidden: true,
        children: children(raw).iter().map(hidden_node).collect(),
        ..LayoutNode::default()
    }
}

/// Puts the layers the layout leaves out back in their place, marked hidden.
pub fn merge_hidden(node: &LayoutNode, raw: Option<&Value>) -> LayoutNode {
    let kept = raw.filter(|raw| {
        id_of(raw) == node.id && type_of(raw) != "instance" && !children(raw).is_empty()
    });
    let Some(raw) = kept else {
        return node.clone();
    };
    let mut merged: Vec<LayoutNode> = children(raw)
        .iter()
        .map(|entry| {
            node.children
                .iter()
                .find(|child| child.id == id_of(entry))
                .map_or_else(
                    || hidden_node(entry),
                    |child| merge_hidden(child, Some(entry)),
                )
        })
        .collect();
    let listed = |id: &str| children(raw).iter().any(|entry| id_of(entry) == id);
    merged.extend(
        node.children
            .iter()
            .filter(|child| !listed(&child.id))
            .cloned(),
    );
    LayoutNode {
        children: merged,
        ..node.clone()
    }
}

pub fn visible_rows(
    root: &LayoutNode,
    raw: Option<&Value>,
    collapsed: &BTreeSet<String>,
    added: &BTreeSet<String>,
) -> Vec<Row> {
    fn walk(
        node: &LayoutNode,
        raw: Option<&Value>,
        depth: usize,
        away: bool,
        sets: (&BTreeSet<String>, &BTreeSet<String>),
        rows: &mut Vec<Row>,
    ) {
        let (collapsed, added) = sets;
        let expanded = !collapsed.contains(&node.id);
        let own = raw.and_then(|raw| find(raw, &node.id));
        rows.push(Row {
            id: node.id.clone(),
            name: own.and_then(|own| text_at(own, "name")).map(str::to_owned),
            kind: node.kind.clone(),
            depth,
            has_children: !node.children.is_empty(),
            expanded,
            hidden: node.hidden,
            offscreen: node.offscreen && !away,
            platform: node
                .platform
                .as_deref()
                .or(own.and_then(|own| text_at(own, "platform")))
                .map(str::to_owned),
            added: added.contains(&node.id),
        });
        if expanded {
            for child in &node.children {
                walk(child, own, depth + 1, away || node.offscreen, sets, rows);
            }
        }
    }
    let mut rows = Vec::new();
    walk(root, raw, 0, false, (collapsed, added), &mut rows);
    rows
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zone {
    Before,
    After,
    Into,
}

pub fn zone_for(fraction: f64, raw: Option<&Value>) -> Zone {
    let holds = raw.is_some_and(|raw| is_container(raw) || type_of(raw) == "instance");
    match (holds, fraction) {
        (false, f) if f < 0.5 => Zone::Before,
        (false, _) => Zone::After,
        (true, f) if f < 0.25 => Zone::Before,
        (true, f) if f > 0.75 => Zone::After,
        _ => Zone::Into,
    }
}

/// Where a dragged row lands: nothing when it is dropped on itself.
pub fn drop_for_row(
    root: &Value,
    dragged: &str,
    target: &str,
    zone: Zone,
) -> Result<Option<(String, DropAnchor)>, String> {
    if target == dragged {
        return Ok(None);
    }
    if zone == Zone::Into {
        return match refuse_target(root, dragged, target) {
            Some(reason) => Err(reason),
            None => Ok(Some((target.into(), DropAnchor::End))),
        };
    }
    let Some(parent) = parent_of(root, target) else {
        return Err(match target.split_once('.') {
            Some((owner, _)) => instance_refusal(owner),
            None => "Drop inside the screen".into(),
        });
    };
    if let Some(reason) = refuse_target(root, dragged, id_of(parent)) {
        return Err(reason);
    }
    let anchor = if zone == Zone::Before {
        DropAnchor::Before(target.into())
    } else {
        let mut after = children(parent)
            .iter()
            .map(id_of)
            .filter(|id| *id != dragged)
            .skip_while(|id| *id != target);
        after.next();
        after
            .next()
            .map_or(DropAnchor::End, |next| DropAnchor::Before(next.into()))
    };
    Ok(Some((id_of(parent).into(), anchor)))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arrow {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Nav {
    Select(String),
    Collapse(String),
    Expand(String),
    Stay,
}

pub fn navigate(rows: &[Row], current: Option<&str>, key: Arrow) -> Nav {
    let Some(first) = rows.first() else {
        return Nav::Stay;
    };
    let index = current.and_then(|current| rows.iter().position(|row| row.id == current));
    let Some(index) = index else {
        return Nav::Select(first.id.clone());
    };
    let row = &rows[index];
    let select = |at: usize| Nav::Select(rows[at].id.clone());
    match key {
        Arrow::Down => select((index + 1).min(rows.len() - 1)),
        Arrow::Up => select(index.saturating_sub(1)),
        Arrow::Right if !row.has_children => Nav::Stay,
        Arrow::Right if !row.expanded => Nav::Expand(row.id.clone()),
        Arrow::Right => select(index + 1),
        Arrow::Left if row.has_children && row.expanded => Nav::Collapse(row.id.clone()),
        Arrow::Left => rows[..index]
            .iter()
            .rposition(|above| above.depth < row.depth)
            .map_or(Nav::Stay, select),
    }
}

pub fn ancestors(root: &LayoutNode, id: &str) -> Vec<String> {
    let mut path = Vec::new();
    let mut at = root.parent_of(id);
    while let Some(node) = at {
        path.push(node.id.clone());
        at = root.parent_of(&node.id);
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn raw() -> Value {
        json!({"id": "root", "type": "frame", "children": [
            {"id": "a", "type": "rect", "visible": false},
            {"id": "box", "type": "frame", "name": "Box", "children": [{"id": "in", "type": "text"}]},
            {"id": "card", "type": "instance"}
        ]})
    }

    fn layout() -> LayoutNode {
        let node = |id: &str, children| LayoutNode {
            id: id.into(),
            children,
            ..LayoutNode::default()
        };
        node(
            "root",
            vec![
                node("box", vec![node("in", vec![])]),
                node("card", vec![node("card.title", vec![])]),
            ],
        )
    }

    fn rows(collapsed: &[&str]) -> Vec<Row> {
        let raw = raw();
        let collapsed = collapsed.iter().map(|id| id.to_string()).collect();
        let shown = merge_hidden(&layout(), Some(&raw));
        visible_rows(&shown, Some(&raw), &collapsed, &BTreeSet::new())
    }

    #[test]
    fn layers_only_a_state_has_are_marked() {
        let screen = json!({"root": raw(), "states": {"off": {"overrides": [
            {"op": "add", "parent": "root", "node": {"id": "new", "children": [{"id": "deep"}]}},
            {"op": "replace", "node": {"id": "box", "children": [{"id": "other"}]}},
            {"op": "set", "node": "a", "set": {"fill": "#fff"}}]}}});
        let added = added_ids(Some(&screen), Some("off"));
        assert_eq!(
            added.into_iter().collect::<Vec<_>>(),
            ["deep", "new", "other"]
        );
        assert!(added_ids(Some(&screen), None).is_empty());
    }

    #[test]
    fn only_the_outermost_layer_says_it_is_scrolled_out() {
        let mut shown = layout();
        shown.children[0].offscreen = true;
        shown.children[0].children[0].offscreen = true;
        let rows = visible_rows(&shown, None, &BTreeSet::new(), &BTreeSet::new());
        let away: Vec<_> = rows.iter().filter(|row| row.offscreen).collect();
        assert_eq!(away.len(), 1);
        assert_eq!(away[0].id, "box");
    }

    #[test]
    fn hidden_layers_stay_listed_in_order() {
        let rows = rows(&["card"]);
        let ids: Vec<_> = rows.iter().map(|row| row.id.as_str()).collect();
        assert_eq!(ids, ["root", "a", "box", "in", "card"]);
        assert!(rows[1].hidden && !rows[2].hidden);
        assert_eq!(rows[2].name.as_deref(), Some("Box"));
    }

    #[test]
    fn arrows_walk_and_fold_the_tree() {
        let open = rows(&[]);
        assert_eq!(
            navigate(&open, Some("in"), Arrow::Left),
            Nav::Select("box".into())
        );
        assert_eq!(
            navigate(&open, Some("box"), Arrow::Left),
            Nav::Collapse("box".into())
        );
        assert_eq!(
            navigate(&rows(&["box"]), Some("box"), Arrow::Right),
            Nav::Expand("box".into())
        );
        assert_eq!(
            navigate(&open, None, Arrow::Down),
            Nav::Select("root".into())
        );
    }

    #[test]
    fn a_row_drops_beside_or_into_another() {
        let raw = raw();
        assert_eq!(
            drop_for_row(&raw, "a", "box", Zone::After),
            Ok(Some(("root".into(), DropAnchor::Before("card".into()))))
        );
        assert_eq!(
            drop_for_row(&raw, "a", "box", Zone::Into),
            Ok(Some(("box".into(), DropAnchor::End)))
        );
        assert_eq!(drop_for_row(&raw, "a", "a", Zone::Into), Ok(None));
        assert!(drop_for_row(&raw, "a", "card", Zone::Into).is_err());
        assert!(drop_for_row(&raw, "box", "in", Zone::Before).is_err());
        assert!(drop_for_row(&raw, "a", "card.title", Zone::Before).is_err());
    }
}
