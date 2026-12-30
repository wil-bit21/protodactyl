use super::geometry::{Box4, LayoutNode, Line, Pt, centre, contains, pt};
use super::value::{children, find, id_of, text_at, type_of};
use serde_json::Value;

pub const EDIT_THE_COMPONENT: &str = "edit the component, or detach the instance";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DropAnchor {
    Before(String),
    End,
}

#[derive(Debug, Clone, PartialEq)]
pub enum DropResult {
    Reorder {
        parent: String,
        anchor: DropAnchor,
        line: Option<Line>,
        container: Box4,
    },
    Free {
        parent: String,
        at: Pt,
        container: Box4,
    },
    Refused {
        reason: String,
        node: Option<String>,
    },
}

pub struct DropInput<'a> {
    pub raw: &'a Value,
    pub layout: &'a LayoutNode,
    pub dragged: &'a str,
    pub point: Pt,
    pub grab: Pt,
    pub free: bool,
}

pub fn instance_refusal(id: &str) -> String {
    format!("Cannot drop into the instance \"{id}\": {EDIT_THE_COMPONENT}")
}

pub fn mode_of(node: &Value) -> &str {
    text_at(node, "layout.mode").unwrap_or("row")
}

pub fn is_container(node: &Value) -> bool {
    matches!(type_of(node), "frame" | "group")
}

fn owner_part(id: &str) -> &str {
    id.split('.').next().unwrap_or(id)
}

pub fn refuse_target(root: &Value, dragged: &str, parent: &str) -> Option<String> {
    if id_of(root) == dragged {
        return Some("the root node cannot be moved".into());
    }
    let Some(holder) = find(root, parent) else {
        return parent
            .contains('.')
            .then(|| instance_refusal(owner_part(parent)));
    };
    if type_of(holder) == "instance" {
        return Some(instance_refusal(parent));
    }
    find(root, dragged)
        .and_then(|moving| find(moving, parent))
        .map(|_| format!("cannot move \"{dragged}\" into itself or one of its descendants"))
}

fn chain_at<'a>(layout: &'a LayoutNode, point: Pt, skip: &str, raw: &Value) -> Vec<&'a LayoutNode> {
    if layout.id == skip || !contains(&layout.rect, point) {
        return Vec::new();
    }
    let mut chain = vec![layout];
    let mut node = layout;
    while find(raw, &node.id).is_some_and(|own| type_of(own) != "instance") {
        let next = node
            .children
            .iter()
            .rev()
            .find(|child| child.id != skip && contains(&child.rect, point));
        let Some(next) = next else { break };
        chain.push(next);
        node = next;
    }
    chain
}

type Entry<'a> = (&'a str, Box4);

fn edge(mode: &str, container: &Box4, rect: &Box4, after: bool) -> Line {
    let x = rect[0] + if after { rect[2] } else { 0.0 };
    let y = rect[1] + if after { rect[3] } else { 0.0 };
    match mode {
        "column" => Line {
            from: pt(container[0], y),
            to: pt(container[0] + container[2], y),
        },
        "row" => Line {
            from: pt(x, container[1]),
            to: pt(x, container[1] + container[3]),
        },
        _ => Line {
            from: pt(x, rect[1]),
            to: pt(x, rect[1] + rect[3]),
        },
    }
}

fn kids<'a>(holder: &'a Value, dragged: &str) -> Vec<&'a str> {
    children(holder)
        .iter()
        .map(id_of)
        .filter(|id| *id != dragged)
        .collect()
}

fn following(kids: &[&str], id: &str) -> DropAnchor {
    let at = kids.iter().position(|kid| *kid == id);
    at.and_then(|at| kids.get(at + 1))
        .map_or(DropAnchor::End, |next| {
            DropAnchor::Before((*next).to_owned())
        })
}

fn reorder_in(
    container: &LayoutNode,
    holder: &Value,
    dragged: &str,
    point: Pt,
    forced: Option<DropAnchor>,
) -> DropResult {
    let mode = mode_of(holder);
    let kids = kids(holder, dragged);
    let entries: Vec<Entry> = kids
        .iter()
        .filter_map(|id| {
            let child = container.children.iter().find(|child| child.id == *id)?;
            Some((*id, child.rect))
        })
        .collect();
    let line = |entry: Option<&Entry>, after| {
        entry.map(|(_, rect)| edge(mode, &container.rect, rect, after))
    };
    let (anchor, line) = if let Some(forced) = forced {
        let shown = match &forced {
            DropAnchor::Before(id) => line(entries.iter().find(|entry| entry.0 == id), false),
            DropAnchor::End => line(entries.last(), true),
        };
        (forced, shown)
    } else if mode == "column" || mode == "row" {
        let before = entries.iter().find(|(_, rect)| {
            let middle = centre(rect);
            if mode == "column" {
                middle.y > point.y
            } else {
                middle.x > point.x
            }
        });
        match before {
            Some(entry) => (
                DropAnchor::Before(entry.0.to_owned()),
                line(Some(entry), false),
            ),
            None => (DropAnchor::End, line(entries.last(), true)),
        }
    } else {
        let hit = entries
            .iter()
            .find(|(_, rect)| contains(rect, point))
            .or_else(|| {
                entries.iter().min_by(|a, b| {
                    let gap = |entry: &Entry| centre(&entry.1).distance(point);
                    gap(a).total_cmp(&gap(b))
                })
            });
        match hit {
            Some(entry) if point.x < centre(&entry.1).x => (
                DropAnchor::Before(entry.0.to_owned()),
                line(Some(entry), false),
            ),
            Some(entry) => (following(&kids, entry.0), line(Some(entry), true)),
            None => (DropAnchor::End, None),
        }
    };
    DropResult::Reorder {
        parent: id_of(holder).to_owned(),
        anchor,
        line,
        container: container.rect,
    }
}

/// The deepest frame or group under the point.
pub fn container_at<'a>(raw: &Value, layout: &'a LayoutNode, point: Pt) -> Option<&'a LayoutNode> {
    chain_at(layout, point, "", raw)
        .into_iter()
        .rev()
        .find(|node| find(raw, &node.id).is_some_and(is_container))
}

pub fn drop_target(input: &DropInput) -> DropResult {
    let chain = chain_at(input.layout, input.point, input.dragged, input.raw);
    let refused = |id: &str| DropResult::Refused {
        reason: instance_refusal(id),
        node: Some(id.to_owned()),
    };
    let Some(last) = chain.last().copied() else {
        return DropResult::Refused {
            reason: "Drop inside the screen".into(),
            node: None,
        };
    };
    let Some(own) = find(input.raw, &last.id) else {
        return refused(owner_part(&last.id));
    };
    let (mut container, mut holder) = (last, own);
    if !is_container(own) {
        let up = chain
            .len()
            .checked_sub(2)
            .and_then(|at| Some((chain[at], find(input.raw, &chain[at].id)?)));
        let Some((above, above_raw)) = up else {
            return refused(id_of(own));
        };
        (container, holder) = (above, above_raw);
        if type_of(own) == "instance" && !input.free && mode_of(holder) != "none" {
            let axis = usize::from(mode_of(holder) != "row");
            let span = if last.rect[axis + 2] == 0.0 {
                1.0
            } else {
                last.rect[axis + 2]
            };
            let along = [input.point.x, input.point.y][axis];
            let t = (along - last.rect[axis]) / span;
            let forced = if t < 0.25 {
                DropAnchor::Before(id_of(own).to_owned())
            } else if t > 0.75 {
                following(&kids(holder, input.dragged), id_of(own))
            } else {
                return refused(id_of(own));
            };
            return reorder_in(container, holder, input.dragged, input.point, Some(forced));
        }
    }
    if input.free || mode_of(holder) == "none" {
        let at = container.relative([
            input.point.x - input.grab.x,
            input.point.y - input.grab.y,
            0.0,
            0.0,
        ]);
        return DropResult::Free {
            parent: id_of(holder).to_owned(),
            at: pt(at[0], at[1]),
            container: container.rect,
        };
    }
    reorder_in(container, holder, input.dragged, input.point, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn node(id: &str, rect: Box4, children: Vec<LayoutNode>) -> LayoutNode {
        LayoutNode {
            id: id.into(),
            rect,
            children,
            ..LayoutNode::default()
        }
    }

    fn column() -> (Value, LayoutNode) {
        let raw = json!({"id": "root", "type": "frame", "layout": {"mode": "column"}, "children": [
            {"id": "a", "type": "rect"},
            {"id": "b", "type": "instance", "component": "card"},
            {"id": "c", "type": "frame", "layout": {"mode": "none"}, "children": []}
        ]});
        let layout = node(
            "root",
            [0.0, 0.0, 100.0, 300.0],
            vec![
                node("a", [0.0, 0.0, 100.0, 40.0], vec![]),
                node(
                    "b",
                    [0.0, 40.0, 100.0, 40.0],
                    vec![node("b.label", [0.0, 50.0, 50.0, 10.0], vec![])],
                ),
                node("c", [0.0, 80.0, 100.0, 100.0], vec![]),
            ],
        );
        (raw, layout)
    }

    fn drop_at(dragged: &str, point: Pt, free: bool) -> DropResult {
        let (raw, layout) = column();
        drop_target(&DropInput {
            raw: &raw,
            layout: &layout,
            dragged,
            point,
            grab: pt(5.0, 5.0),
            free,
        })
    }

    #[test]
    fn a_column_takes_the_layer_before_the_next_centre() {
        let DropResult::Reorder { anchor, .. } = drop_at("c", pt(50.0, 10.0), false) else {
            panic!("expected a reorder");
        };
        assert_eq!(anchor, DropAnchor::Before("a".into()));
        let DropResult::Reorder { anchor, .. } = drop_at("a", pt(50.0, 250.0), false) else {
            panic!("expected a reorder");
        };
        assert_eq!(anchor, DropAnchor::End);
    }

    #[test]
    fn an_instance_takes_drops_at_its_edges_only() {
        assert!(matches!(
            drop_at("a", pt(50.0, 60.0), false),
            DropResult::Refused { .. }
        ));
        let DropResult::Reorder { anchor, .. } = drop_at("a", pt(80.0, 78.0), false) else {
            panic!("expected a reorder");
        };
        assert_eq!(anchor, DropAnchor::Before("c".into()));
    }

    #[test]
    fn a_free_frame_takes_the_layer_where_it_is_dropped() {
        assert_eq!(
            drop_at("a", pt(30.0, 100.0), false),
            DropResult::Free {
                parent: "c".into(),
                at: pt(25.0, 15.0),
                container: [0.0, 80.0, 100.0, 100.0]
            }
        );
    }

    #[test]
    fn a_layer_cannot_move_into_itself() {
        let (raw, _) = column();
        assert!(refuse_target(&raw, "c", "c").is_some());
        assert!(refuse_target(&raw, "root", "c").is_some());
        assert!(refuse_target(&raw, "a", "b").is_some());
        assert!(refuse_target(&raw, "a", "c").is_none());
    }
}
