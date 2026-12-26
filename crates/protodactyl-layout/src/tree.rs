use protodactyl_model::{
    ErrorCode, NodeKind, ProtodactylError, ResolvedScreen, Result, ScrollAxis,
};
use protodactyl_text::{FontSet, ShapedText};
use taffy::prelude::{AvailableSpace, Size};

use crate::absolute;
use crate::taffy_map::{TaffyMap, build_taffy_map};

struct MeasuredText {
    width: Option<f32>,
    shaped: ShapedText,
}

impl MeasuredText {
    fn matches(&self, layout_width: f32) -> bool {
        self.width
            .map_or(self.shaped.width as f32 == layout_width, |width| {
                width == layout_width
            })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LayoutTree {
    pub width: f64,
    pub height: f64,
    pub root: LayoutBox,
}

impl LayoutTree {
    pub fn find(&self, id: &str) -> Option<&LayoutBox> {
        self.walk().find(|layout_box| layout_box.id == id)
    }

    pub fn walk(&self) -> impl Iterator<Item = &LayoutBox> {
        let mut stack = vec![&self.root];
        std::iter::from_fn(move || {
            let layout_box = stack.pop()?;
            stack.extend(layout_box.children.iter().rev());
            Some(layout_box)
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollExtent {
    pub content_w: f64,
    pub content_h: f64,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LayoutBox {
    pub id: String,
    pub kind: NodeKind,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub text: Option<ShapedText>,
    pub offscreen: bool,
    pub scroll: Option<ScrollExtent>,
    pub children: Vec<LayoutBox>,
}

pub fn layout_screen(screen: &ResolvedScreen, fonts: &mut FontSet) -> Result<LayoutTree> {
    layout_with_rules(screen, fonts, false)
}

pub fn layout_screen_legacy(screen: &ResolvedScreen, fonts: &mut FontSet) -> Result<LayoutTree> {
    layout_with_rules(screen, fonts, true)
}

fn layout_with_rules(
    screen: &ResolvedScreen,
    fonts: &mut FontSet,
    legacy: bool,
) -> Result<LayoutTree> {
    let mut mapped = build_taffy_map(screen, legacy)?;
    let available = Size {
        width: AvailableSpace::Definite(screen.device.width as f32),
        height: AvailableSpace::Definite(screen.device.height as f32),
    };
    let entries = &mapped.entries;
    let fonts = &mut *fonts;
    let mut measured_text = (0..entries.len()).map(|_| None).collect::<Vec<_>>();
    mapped
        .tree
        .compute_layout_with_measure(
            mapped.root_taffy_id,
            available,
            |inputs, _, context, style| {
                taffy::compute_leaf_layout(
                    inputs,
                    style,
                    |_, _| 0.0,
                    |known, available| {
                        let Some(index) = context.as_deref() else {
                            return Size {
                                width: 0.0,
                                height: 0.0,
                            };
                        };
                        let node = entries[*index].node;
                        if node.kind != NodeKind::Text {
                            return Size {
                                width: 0.0,
                                height: 0.0,
                            };
                        }
                        let (Some(text), Some(text_style)) =
                            (node.text.as_deref(), node.text_style.as_ref())
                        else {
                            return Size {
                                width: 0.0,
                                height: 0.0,
                            };
                        };
                        if !legacy
                            && known.width.is_none()
                            && available.width == AvailableSpace::MinContent
                        {
                            let width = fonts.min_content_width(text, text_style);
                            let shaped = fonts.shape(
                                text,
                                text_style,
                                Some(width),
                                node.max_lines,
                                node.overflow,
                                node.text_align,
                            );
                            let size = Size {
                                width: width as f32,
                                height: known.height.unwrap_or(shaped.height as f32),
                            };
                            measured_text[*index] = Some(MeasuredText {
                                width: Some(width as f32),
                                shaped,
                            });
                            return size;
                        }
                        let max_width =
                            known
                                .width
                                .map(f64::from)
                                .or_else(|| match available.width {
                                    AvailableSpace::Definite(width) => Some(f64::from(width)),
                                    AvailableSpace::MinContent => Some(0.0),
                                    AvailableSpace::MaxContent => None,
                                });
                        let shaped = fonts.shape(
                            text,
                            text_style,
                            max_width,
                            node.max_lines,
                            node.overflow,
                            node.text_align,
                        );
                        let size = Size {
                            width: known.width.unwrap_or(shaped.width as f32),
                            height: known.height.unwrap_or(shaped.height as f32),
                        };
                        measured_text[*index] = Some(MeasuredText {
                            width: max_width.map(|width| width as f32),
                            shaped,
                        });
                        size
                    },
                )
            },
        )
        .map_err(|error| ProtodactylError::new(ErrorCode::Internal, error.to_string()))?;
    let root = layout_box(
        &mapped,
        mapped.root,
        None,
        screen.insets,
        fonts,
        &mut measured_text,
    );
    Ok(LayoutTree {
        width: root.w,
        height: root.h,
        root,
    })
}

fn layout_box(
    mapped: &TaffyMap<'_>,
    entry_index: usize,
    parent: Option<ParentLayout>,
    insets: [f64; 4],
    fonts: &mut FontSet,
    measured_text: &mut [Option<MeasuredText>],
) -> LayoutBox {
    let entry = &mapped.entries[entry_index];
    let layout = mapped.tree.unrounded_layout(entry.taffy_id);
    let unrounded_width = f64::from(layout.size.width);
    let unrounded_height = f64::from(layout.size.height);
    let mut local_x = f64::from(layout.location.x);
    let mut local_y = f64::from(layout.location.y);
    if let Some(parent) = parent.filter(|parent| {
        parent.none_layout
            || entry
                .node
                .position
                .as_ref()
                .is_some_and(|position| position.absolute)
    }) {
        let (center_x, center_y) = absolute::centered_location(
            entry.node,
            parent.width,
            parent.height,
            unrounded_width,
            unrounded_height,
        );
        if let Some(x) = center_x {
            local_x = x;
        }
        if let Some(y) = center_y {
            local_y = y;
        }
    }
    let absolute_x = parent.map_or(local_x, |parent| parent.x + local_x);
    let absolute_y = parent.map_or(local_y, |parent| parent.y + local_y);
    let x = round_64(absolute_x);
    let y = round_64(absolute_y);
    let w = round_64(unrounded_width);
    let h = round_64(unrounded_height);
    let text = if entry.node.kind == NodeKind::Text {
        match (entry.node.text.as_deref(), entry.node.text_style.as_ref()) {
            (Some(text), Some(style)) => Some(match measured_text[entry_index].take() {
                Some(measured) if measured.matches(unrounded_width as f32) => measured.shaped,
                _ => fonts.shape(
                    text,
                    style,
                    Some(unrounded_width),
                    entry.node.max_lines,
                    entry.node.overflow,
                    entry.node.text_align,
                ),
            }),
            _ => None,
        }
    } else {
        None
    };
    let child_parent = ParentLayout {
        x: absolute_x,
        y: absolute_y,
        width: unrounded_width,
        height: unrounded_height,
        none_layout: entry
            .node
            .layout
            .as_ref()
            .is_some_and(|layout| protodactyl_model::LayoutMode::None == layout.mode),
    };
    let mut children: Vec<LayoutBox> = entry
        .children
        .iter()
        .map(|child| {
            layout_box(
                mapped,
                *child,
                Some(child_parent),
                insets,
                fonts,
                measured_text,
            )
        })
        .collect();
    let scroll = entry
        .node
        .scroll
        .as_ref()
        .map(|scroll| apply_scroll(entry.node, scroll, (x, y, w, h), insets, &mut children));
    LayoutBox {
        id: entry.node.id.clone(),
        kind: entry.node.kind,
        x,
        y,
        w,
        h,
        text,
        offscreen: false,
        scroll,
        children,
    }
}

fn apply_scroll(
    node: &protodactyl_model::ResolvedNode,
    scroll: &protodactyl_model::Scroll,
    frame: (f64, f64, f64, f64),
    insets: [f64; 4],
    children: &mut [LayoutBox],
) -> ScrollExtent {
    let (x, y, w, h) = frame;
    let padding = node.layout.as_ref().map_or([0.0; 4], |layout| {
        std::array::from_fn(|side| {
            layout.padding[side]
                + if layout.safe_area[side] {
                    insets[side]
                } else {
                    0.0
                }
        })
    });
    let content_w = children
        .iter()
        .map(|child| child.x + child.w - x + padding[1])
        .fold(w, f64::max);
    let content_h = children
        .iter()
        .map(|child| child.y + child.h - y + padding[2])
        .fold(h, f64::max);
    let offset_x = if matches!(scroll.axis, ScrollAxis::X | ScrollAxis::Both) {
        round_64(scroll.x.clamp(0.0, content_w - w))
    } else {
        0.0
    };
    let offset_y = if matches!(scroll.axis, ScrollAxis::Y | ScrollAxis::Both) {
        round_64(scroll.y.clamp(0.0, content_h - h))
    } else {
        0.0
    };
    if offset_x != 0.0 || offset_y != 0.0 {
        for child in children.iter_mut() {
            shift(child, -offset_x, -offset_y);
        }
    }
    for child in children.iter_mut() {
        mark_offscreen(child, frame, false);
    }
    ScrollExtent {
        content_w,
        content_h,
        x: offset_x,
        y: offset_y,
    }
}

fn shift(layout_box: &mut LayoutBox, dx: f64, dy: f64) {
    layout_box.x = round_64(layout_box.x + dx);
    layout_box.y = round_64(layout_box.y + dy);
    for child in &mut layout_box.children {
        shift(child, dx, dy);
    }
}

fn overlaps(start: f64, size: f64, frame_start: f64, frame_size: f64) -> bool {
    if size == 0.0 {
        start >= frame_start && start <= frame_start + frame_size
    } else {
        start < frame_start + frame_size && start + size > frame_start
    }
}

fn intersects(layout_box: &LayoutBox, frame: (f64, f64, f64, f64)) -> bool {
    overlaps(layout_box.x, layout_box.w, frame.0, frame.2)
        && overlaps(layout_box.y, layout_box.h, frame.1, frame.3)
}

fn mark_all_offscreen(layout_box: &mut LayoutBox) {
    layout_box.offscreen = true;
    for child in &mut layout_box.children {
        mark_all_offscreen(child);
    }
}

fn mark_offscreen(layout_box: &mut LayoutBox, frame: (f64, f64, f64, f64), hidden: bool) {
    let off = hidden || !intersects(layout_box, frame);
    if off {
        mark_all_offscreen(layout_box);
        return;
    }
    if layout_box.scroll.is_some() {
        return;
    }
    for child in &mut layout_box.children {
        mark_offscreen(child, frame, false);
    }
}

#[derive(Clone, Copy)]
struct ParentLayout {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    none_layout: bool,
}

fn round_64(value: f64) -> f64 {
    (value * 64.0).round() / 64.0
}
