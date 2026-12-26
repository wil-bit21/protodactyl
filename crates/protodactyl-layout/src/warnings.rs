use protodactyl_model::{HConstraint, LayoutMode, ResolvedNode, ResolvedScreen, VConstraint};

use crate::{LayoutBox, LayoutTree, json_number};

pub fn layout_warnings(screen: &ResolvedScreen, tree: &LayoutTree) -> Vec<String> {
    let mut warnings = Vec::new();
    collect(&screen.root, &tree.root, &mut warnings);
    warnings
}

fn collect(node: &ResolvedNode, layout: &LayoutBox, warnings: &mut Vec<String>) {
    let parent_is_none = node
        .layout
        .as_ref()
        .is_some_and(|value| value.mode == LayoutMode::None);
    for child in node.children.iter().filter(|child| child.visible) {
        let Some(child_layout) = layout.children.iter().find(|item| item.id == child.id) else {
            continue;
        };
        let absolute = parent_is_none
            || child
                .position
                .as_ref()
                .is_some_and(|position| position.absolute);
        if absolute {
            check(child, child_layout, layout, warnings);
        }
        collect(child, child_layout, warnings);
    }
}

fn check(node: &ResolvedNode, layout: &LayoutBox, parent: &LayoutBox, warnings: &mut Vec<String>) {
    let (Some(position), Some(constraints)) = (node.position.as_ref(), node.constraints.as_ref())
    else {
        return;
    };
    if constraints.v == VConstraint::Bottom && position.y > parent.h / 2.0 {
        warnings.push(message(
            &node.id,
            "v",
            "y",
            position.y,
            "bottom",
            parent.h - position.y - layout.h,
        ));
    }
    if constraints.h == HConstraint::Right && position.x > parent.w / 2.0 {
        warnings.push(message(
            &node.id,
            "h",
            "x",
            position.x,
            "right",
            parent.w - position.x - layout.w,
        ));
    }
}

fn message(
    id: &str,
    axis: &str,
    coordinate: &str,
    value: f64,
    edge: &str,
    suggested: f64,
) -> String {
    format!(
        "{id}: constraints.{axis} is {edge}, so position.{coordinate} ({}) is the distance from the parent's {edge} edge; did you mean {coordinate}={}?",
        json_number(value),
        json_number(suggested)
    )
}

pub fn is_anchor_offset_warning(message: &str) -> bool {
    message.contains("is the distance from the parent's") && message.contains("did you mean")
}
