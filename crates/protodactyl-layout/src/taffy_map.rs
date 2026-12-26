use protodactyl_model::{
    Align, ErrorCode, Justify, LayoutMode, ProtodactylError, ResolvedLayout, ResolvedNode,
    ResolvedScreen, Result, ScrollAxis, SizeSpec,
};
use taffy::prelude::{
    AlignItems, AlignSelf, Dimension, Display, FlexDirection, FlexWrap, GridTemplateComponent,
    JustifyContent, Position, Rect, Size, Style, TaffyAuto, TaffyTree, TrackSizingFunction, auto,
    fr, length,
};
use taffy::style::Overflow;
use taffy::tree::NodeId;

use crate::absolute;

pub(crate) struct TaffyEntry<'a> {
    pub(crate) node: &'a ResolvedNode,
    pub(crate) taffy_id: NodeId,
    pub(crate) children: Vec<usize>,
}

pub(crate) struct TaffyMap<'a> {
    pub(crate) tree: TaffyTree<usize>,
    pub(crate) entries: Vec<TaffyEntry<'a>>,
    pub(crate) root: usize,
    pub(crate) root_taffy_id: NodeId,
}

pub(crate) fn build_taffy_map(screen: &ResolvedScreen, legacy: bool) -> Result<TaffyMap<'_>> {
    if !screen.root.visible {
        return Err(ProtodactylError::new(
            ErrorCode::InvalidValue,
            "screen root cannot be hidden",
        ));
    }
    let mut tree = TaffyTree::<usize>::new();
    tree.disable_rounding();
    let mut entries = Vec::new();
    let (root_taffy_id, root) = build_node(
        &screen.root,
        Placement {
            parent_direction: None,
            is_root: true,
            force_absolute: false,
            parent_scrolls: false,
        },
        Screen {
            viewport: (screen.device.width, screen.device.height),
            insets: screen.insets,
            legacy,
        },
        &mut tree,
        &mut entries,
    )?;
    Ok(TaffyMap {
        tree,
        entries,
        root,
        root_taffy_id,
    })
}

#[derive(Clone, Copy)]
struct Placement {
    parent_direction: Option<FlexDirection>,
    is_root: bool,
    force_absolute: bool,
    parent_scrolls: bool,
}

#[derive(Clone, Copy)]
struct Screen {
    viewport: (f64, f64),
    insets: [f64; 4],
    legacy: bool,
}

fn build_node<'a>(
    node: &'a ResolvedNode,
    placement: Placement,
    screen: Screen,
    tree: &mut TaffyTree<usize>,
    entries: &mut Vec<TaffyEntry<'a>>,
) -> Result<(NodeId, usize)> {
    let direction = layout_direction(node.layout.as_ref())?;
    let parent_is_none = node
        .layout
        .as_ref()
        .is_some_and(|layout| layout.mode == LayoutMode::None);
    let scrolls = node.scroll.is_some();
    let mut child_ids = Vec::new();
    let mut child_indices = Vec::new();
    for child in node.children.iter().filter(|child| child.visible) {
        let (child_id, child_index) = build_node(
            child,
            Placement {
                parent_direction: Some(direction),
                is_root: false,
                force_absolute: parent_is_none
                    || child
                        .position
                        .as_ref()
                        .is_some_and(|position| position.absolute),
                parent_scrolls: scrolls,
            },
            screen,
            tree,
            entries,
        )?;
        child_ids.push(child_id);
        child_indices.push(child_index);
    }
    let style = node_style(node, placement, screen)?;
    let taffy_id = if child_ids.is_empty() {
        tree.new_leaf(style)
    } else {
        tree.new_with_children(style, &child_ids)
    }
    .map_err(taffy_error)?;
    let index = entries.len();
    tree.set_node_context(taffy_id, Some(index))
        .map_err(taffy_error)?;
    entries.push(TaffyEntry {
        node,
        taffy_id,
        children: child_indices,
    });
    Ok((taffy_id, index))
}

fn node_style(node: &ResolvedNode, placement: Placement, screen: Screen) -> Result<Style> {
    let Placement {
        parent_direction,
        is_root,
        force_absolute,
        parent_scrolls,
    } = placement;
    let (viewport_width, viewport_height) = screen.viewport;
    let insets = screen.insets;
    let direction = layout_direction(node.layout.as_ref())?;
    let is_grid = node
        .layout
        .as_ref()
        .is_some_and(|layout| layout.mode == LayoutMode::Grid);
    let mut style = Style {
        display: if is_grid {
            Display::Grid
        } else {
            Display::Flex
        },
        position: if force_absolute {
            Position::Absolute
        } else {
            Position::Relative
        },
        flex_direction: direction,
        ..Style::default()
    };
    if let Some(layout) = node.layout.as_ref() {
        style.gap = Size {
            width: length(layout.gap as f32),
            height: length(layout.gap as f32),
        };
        let padding = std::array::from_fn::<f64, 4, _>(|side| {
            layout.padding[side]
                + if layout.safe_area[side] {
                    insets[side]
                } else {
                    0.0
                }
        });
        style.padding = Rect {
            top: length(padding[0] as f32),
            right: length(padding[1] as f32),
            bottom: length(padding[2] as f32),
            left: length(padding[3] as f32),
        };
        style.align_items = align_items(layout.align);
        style.justify_content = justify_content(layout.justify);
        style.flex_wrap = if layout.mode == LayoutMode::Wrap {
            FlexWrap::Wrap
        } else {
            FlexWrap::NoWrap
        };
        if layout.mode == LayoutMode::Grid {
            style.grid_template_columns = layout
                .columns
                .map(|count| vec![GridTemplateComponent::Single(fr(1.0)); count as usize])
                .unwrap_or_default();
            style.grid_template_rows = layout
                .rows
                .map(|count| {
                    vec![GridTemplateComponent::Single(TrackSizingFunction::AUTO); count as usize]
                })
                .unwrap_or_default();
        }
    }
    if let Some(scroll) = node.scroll.as_ref() {
        let scrolled = |on: bool| {
            if on {
                Overflow::Scroll
            } else {
                Overflow::Visible
            }
        };
        style.overflow = taffy::Point {
            x: scrolled(matches!(scroll.axis, ScrollAxis::X | ScrollAxis::Both)),
            y: scrolled(matches!(scroll.axis, ScrollAxis::Y | ScrollAxis::Both)),
        };
        style.scrollbar_width = 0.0;
    }
    let parent_direction = parent_direction.unwrap_or(FlexDirection::Row);
    let (width, width_fill_main, width_fill_cross) = dimension(
        &node.size.w,
        true,
        is_root,
        parent_direction,
        viewport_width,
    );
    let (height, height_fill_main, height_fill_cross) = dimension(
        &node.size.h,
        false,
        is_root,
        parent_direction,
        viewport_height,
    );
    let absolute_style = force_absolute.then(|| absolute::style(node));
    let width = absolute_style
        .as_ref()
        .and_then(|value| value.width)
        .unwrap_or(width);
    let height = absolute_style
        .as_ref()
        .and_then(|value| value.height)
        .unwrap_or(height);
    if let Some(value) = absolute_style {
        style.inset = value.inset;
    }
    style.size = Size { width, height };
    let main_is_fixed = match parent_direction {
        FlexDirection::Column | FlexDirection::ColumnReverse => {
            matches!(node.size.h, SizeSpec::Px(_))
        }
        FlexDirection::Row | FlexDirection::RowReverse => matches!(node.size.w, SizeSpec::Px(_)),
    };
    if (main_is_fixed && !screen.legacy) || parent_scrolls {
        style.flex_shrink = 0.0;
    }
    if width_fill_main || height_fill_main {
        style.flex_grow = 1.0;
        style.flex_basis = length(0.0);
    }
    if width_fill_cross || height_fill_cross {
        style.align_self = Some(AlignSelf::STRETCH);
    }
    style.min_size = Size {
        width: node
            .size
            .min_w
            .map_or_else(auto, |value| length(value as f32)),
        height: node
            .size
            .min_h
            .map_or_else(auto, |value| length(value as f32)),
    };
    style.max_size = Size {
        width: node
            .size
            .max_w
            .map_or_else(auto, |value| length(value as f32)),
        height: node
            .size
            .max_h
            .map_or_else(auto, |value| length(value as f32)),
    };
    Ok(style)
}

fn dimension(
    spec: &SizeSpec,
    is_width: bool,
    is_root: bool,
    parent_direction: FlexDirection,
    viewport_size: f64,
) -> (Dimension, bool, bool) {
    match spec {
        SizeSpec::Px(value) => (length(*value as f32), false, false),
        SizeSpec::Hug => (auto(), false, false),
        SizeSpec::Fill if is_root => (length(viewport_size as f32), false, false),
        SizeSpec::Fill => {
            let is_main = matches!(
                (parent_direction, is_width),
                (FlexDirection::Row, true) | (FlexDirection::Column, false)
            );
            (auto(), is_main, !is_main)
        }
    }
}

fn layout_direction(layout: Option<&ResolvedLayout>) -> Result<FlexDirection> {
    match layout.map(|layout| layout.mode) {
        Some(LayoutMode::Column) => Ok(FlexDirection::Column),
        Some(LayoutMode::Grid | LayoutMode::None | LayoutMode::Row | LayoutMode::Wrap) | None => {
            Ok(FlexDirection::Row)
        }
    }
}

fn align_items(align: Align) -> AlignItems {
    match align {
        Align::Start => AlignItems::FLEX_START,
        Align::Center => AlignItems::CENTER,
        Align::End => AlignItems::FLEX_END,
        Align::Stretch => AlignItems::STRETCH,
    }
}

fn justify_content(justify: Justify) -> JustifyContent {
    match justify {
        Justify::Start => JustifyContent::FLEX_START,
        Justify::Center => JustifyContent::CENTER,
        Justify::End => JustifyContent::FLEX_END,
        Justify::SpaceBetween => JustifyContent::SPACE_BETWEEN,
        Justify::SpaceAround => JustifyContent::SPACE_AROUND,
    }
}

fn taffy_error(error: taffy::TaffyError) -> ProtodactylError {
    ProtodactylError::new(ErrorCode::Internal, error.to_string())
}
