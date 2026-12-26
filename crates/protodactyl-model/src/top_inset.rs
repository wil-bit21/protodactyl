use crate::node::{Align, Justify, LayoutMode};
use crate::resolve::{ResolvedLayout, ResolvedNode, SizeSpec};

pub(crate) fn reserve_top_once(root: &mut ResolvedNode, inset: f64) {
    visit(root, false, inset);
}

struct Extent {
    certain_height: f64,
    reserves: bool,
}

fn is_absolute(node: &ResolvedNode) -> bool {
    node.position
        .as_ref()
        .is_some_and(|position| position.absolute)
}

fn starts_at_the_top(layout: &ResolvedLayout) -> bool {
    match layout.mode {
        LayoutMode::Column => layout.justify == Justify::Start,
        LayoutMode::Row | LayoutMode::Wrap | LayoutMode::Grid => {
            matches!(layout.align, Align::Start | Align::Stretch)
        }
        LayoutMode::None => false,
    }
}

fn visit(node: &mut ResolvedNode, covered: bool, inset: f64) -> Extent {
    let mode = node.layout.as_ref().map(|layout| layout.mode);
    let mut applies = false;
    let mut anchored = true;
    let mut gap = 0.0;
    let mut padding = 0.0;
    if let Some(layout) = node.layout.as_mut() {
        if layout.mode == LayoutMode::None {
            layout.safe_area = [false; 4];
        } else {
            if covered {
                layout.safe_area[0] = false;
            }
            applies = layout.safe_area[0];
            anchored = starts_at_the_top(layout);
            gap = layout.gap;
            padding = layout.padding[0] + layout.padding[2];
        }
    }
    let lays_out = mode.is_some_and(|mode| mode != LayoutMode::None);
    let column = mode == Some(LayoutMode::Column) && anchored;
    let mut earlier_is_tall = false;
    let mut reserves = applies;
    let mut tallest_reserving: f64 = 0.0;
    for child in &mut node.children {
        if mode == Some(LayoutMode::None) || is_absolute(child) {
            visit(child, false, inset);
            continue;
        }
        let below = anchored && (covered || applies) || earlier_is_tall;
        let extent = visit(child, below, inset);
        if !child.visible {
            continue;
        }
        reserves |= extent.reserves;
        if extent.reserves {
            tallest_reserving = tallest_reserving.max(extent.certain_height);
        }
        if column {
            earlier_is_tall |= if inset > 0.0 {
                extent.certain_height + gap.min(0.0) >= inset
            } else {
                extent.reserves
            };
        }
    }
    let certain = match node.size.h {
        SizeSpec::Px(height) => height,
        _ if node.scroll.is_some() || !lays_out => 0.0,
        _ if applies => padding + inset,
        _ if matches!(mode, Some(LayoutMode::Column | LayoutMode::Row))
            && gap >= 0.0
            && tallest_reserving > 0.0 =>
        {
            padding + tallest_reserving
        }
        _ => 0.0,
    };
    let certain_height = certain
        .min(node.size.max_h.unwrap_or(f64::INFINITY))
        .max(node.size.min_h.unwrap_or(0.0));
    Extent {
        certain_height,
        reserves,
    }
}
