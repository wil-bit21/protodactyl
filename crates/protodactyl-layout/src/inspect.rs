use std::collections::BTreeMap;

use protodactyl_model::photos::index as photo_index;
use protodactyl_model::{
    Align, ErrorCode, Justify, LayoutMode, NodeKind, ProtodactylError, ResolvedNode, ResolvedPaint,
    ResolvedScreen, ResolvedSize, Result, ScrollAxis, SizeSpec, StatusBarStyle,
};
use serde::Serialize;
use serde_json::{Map, Number, Value, json};

use crate::{LayoutBox, LayoutTree};

fn internal(message: impl std::fmt::Display) -> ProtodactylError {
    ProtodactylError::new(ErrorCode::Internal, message.to_string())
}

pub fn json_number(value: f64) -> Value {
    if value.fract() == 0.0 && value >= i64::MIN as f64 && value < i64::MAX as f64 {
        Value::from(value as i64)
    } else {
        Number::from_f64(value)
            .map(Value::Number)
            .unwrap_or(Value::Null)
    }
}

pub fn normalize_json_numbers(value: Value) -> Value {
    match value {
        Value::Number(number) if number.is_f64() => match number.as_f64() {
            Some(float)
                if float.fract() == 0.0 && float >= i64::MIN as f64 && float < i64::MAX as f64 =>
            {
                Value::from(float as i64)
            }
            _ => Value::Number(number),
        },
        Value::Array(items) => {
            Value::Array(items.into_iter().map(normalize_json_numbers).collect())
        }
        Value::Object(items) => Value::Object(
            items
                .into_iter()
                .map(|(key, value)| (key, normalize_json_numbers(value)))
                .collect(),
        ),
        other => other,
    }
}

fn serialized<T: Serialize>(value: &T) -> Result<Value> {
    serde_json::to_value(value).map_err(internal)
}

fn numeric_array(values: &[f64]) -> Value {
    Value::Array(values.iter().copied().map(json_number).collect())
}

fn size_value(value: &SizeSpec) -> Value {
    match value {
        SizeSpec::Px(value) => json_number(*value),
        SizeSpec::Hug => Value::String("hug".to_string()),
        SizeSpec::Fill => Value::String("fill".to_string()),
    }
}

fn size_data(size: &ResolvedSize) -> Value {
    json!({"w": size_value(&size.w), "h": size_value(&size.h)})
}

fn resolved_data(node: &ResolvedNode) -> Result<Value> {
    let mut data = Map::new();
    if !node.visible {
        data.insert("visible".to_string(), Value::Bool(false));
    }
    if node.opacity != 1.0 {
        data.insert("opacity".to_string(), json_number(node.opacity));
    }
    if let Some(fill) = &node.fill {
        data.insert("fill".to_string(), serialized(fill)?);
    }
    if let Some(stroke) = &node.stroke {
        data.insert("stroke".to_string(), serialized(stroke)?);
    }
    if node.radius.iter().any(|value| *value != 0.0) {
        data.insert("radius".to_string(), numeric_array(&node.radius));
    }
    if !node.effects.is_empty() {
        data.insert("effects".to_string(), serialized(&node.effects)?);
    }
    if node.clip {
        data.insert("clip".to_string(), Value::Bool(true));
    }
    if let Some(layout) = &node.layout {
        let mut layout_data = Map::new();
        if layout.mode != LayoutMode::None {
            layout_data.insert("mode".to_string(), serialized(&layout.mode)?);
        }
        if layout.gap != 0.0 {
            layout_data.insert("gap".to_string(), json_number(layout.gap));
        }
        if layout.padding.iter().any(|value| *value != 0.0) {
            layout_data.insert("padding".to_string(), numeric_array(&layout.padding));
        }
        if layout.align != Align::Start {
            layout_data.insert("align".to_string(), serialized(&layout.align)?);
        }
        if layout.justify != Justify::Start {
            layout_data.insert("justify".to_string(), serialized(&layout.justify)?);
        }
        if let Some(columns) = layout.columns {
            layout_data.insert("columns".to_string(), Value::from(columns));
        }
        if let Some(rows) = layout.rows {
            layout_data.insert("rows".to_string(), Value::from(rows));
        }
        if !layout_data.is_empty() {
            data.insert("layout".to_string(), Value::Object(layout_data));
        }
    }
    if let Some(typography) = &node.text_style {
        let mut style = Map::new();
        if typography.font_family != "Inter" {
            style.insert(
                "fontFamily".to_string(),
                Value::String(typography.font_family.clone()),
            );
        }
        if typography.font_size != 16.0 {
            style.insert("fontSize".to_string(), json_number(typography.font_size));
        }
        if typography.font_weight != 400 {
            style.insert(
                "fontWeight".to_string(),
                Value::from(typography.font_weight),
            );
        }
        if typography.line_height != 19.2 {
            style.insert(
                "lineHeight".to_string(),
                json_number(typography.line_height),
            );
        }
        if typography.letter_spacing != 0.0 {
            style.insert(
                "letterSpacing".to_string(),
                json_number(typography.letter_spacing),
            );
        }
        if !style.is_empty() {
            data.insert("textStyle".to_string(), Value::Object(style));
        }
    }
    Ok(Value::Object(data))
}

type NodeIndex<'a> = BTreeMap<&'a str, &'a ResolvedNode>;

fn index_nodes<'a>(node: &'a ResolvedNode, into: &mut NodeIndex<'a>) {
    into.insert(node.id.as_str(), node);
    for child in &node.children {
        index_nodes(child, into);
    }
}

fn node_for<'a>(nodes: &NodeIndex<'a>, layout: &LayoutBox) -> Result<&'a ResolvedNode> {
    nodes.get(layout.id.as_str()).copied().ok_or_else(|| {
        ProtodactylError::new(
            ErrorCode::Internal,
            format!("no resolved node for layout box {}", layout.id),
        )
    })
}

const EDGE_NAMES: [&str; 4] = ["top", "right", "bottom", "left"];

fn safe_edges(node: &ResolvedNode) -> Vec<usize> {
    node.layout.as_ref().map_or_else(Vec::new, |layout| {
        (0..4).filter(|side| layout.safe_area[*side]).collect()
    })
}

fn requested_offsets(
    scroll: &protodactyl_model::Scroll,
    extent: &crate::ScrollExtent,
) -> (Option<f64>, Option<f64>) {
    let on_x = matches!(scroll.axis, ScrollAxis::X | ScrollAxis::Both);
    let on_y = matches!(scroll.axis, ScrollAxis::Y | ScrollAxis::Both);
    (
        (on_x && scroll.x != extent.x).then_some(scroll.x),
        (on_y && scroll.y != extent.y).then_some(scroll.y),
    )
}

fn scroll_data(node: &ResolvedNode, layout: &LayoutBox) -> Result<Option<Value>> {
    let (Some(scroll), Some(extent)) = (node.scroll.as_ref(), layout.scroll.as_ref()) else {
        return Ok(None);
    };
    let mut data = Map::new();
    data.insert("axis".to_string(), serialized(&scroll.axis)?);
    data.insert("x".to_string(), json_number(extent.x));
    data.insert("y".to_string(), json_number(extent.y));
    data.insert("contentW".to_string(), json_number(extent.content_w));
    data.insert("contentH".to_string(), json_number(extent.content_h));
    let (requested_x, requested_y) = requested_offsets(scroll, extent);
    if let Some(value) = requested_x {
        data.insert("requestedX".to_string(), json_number(value));
    }
    if let Some(value) = requested_y {
        data.insert("requestedY".to_string(), json_number(value));
    }
    Ok(Some(Value::Object(data)))
}

fn box_data(
    layout: &LayoutBox,
    nodes: &NodeIndex<'_>,
    insets: [f64; 4],
    is_root: bool,
) -> Result<Value> {
    let node = node_for(nodes, layout)?;
    let mut data = Map::new();
    data.insert("id".to_string(), Value::String(layout.id.clone()));
    data.insert("type".to_string(), serialized(&layout.kind)?);
    if let Some(role) = node.role {
        data.insert("role".to_string(), serialized(&role)?);
    }
    data.insert(
        "box".to_string(),
        numeric_array(&[layout.x, layout.y, layout.w, layout.h]),
    );
    data.insert("size".to_string(), size_data(&node.size));
    data.insert("resolved".to_string(), resolved_data(node)?);
    if let Some(scroll) = scroll_data(node, layout)? {
        data.insert("scroll".to_string(), scroll);
    }
    let edges = safe_edges(node);
    if !edges.is_empty() {
        data.insert(
            "safeArea".to_string(),
            Value::Array(
                edges
                    .iter()
                    .map(|side| Value::String(EDGE_NAMES[*side].to_string()))
                    .collect(),
            ),
        );
    }
    if is_root {
        data.insert("insets".to_string(), numeric_array(&insets));
    }
    if layout.offscreen {
        data.insert("offscreen".to_string(), Value::Bool(true));
    }
    if let Some(form) = node.platform {
        data.insert("platform".to_string(), serialized(&form)?);
    }
    if !node.platform_set.is_empty() {
        data.insert("platformSet".to_string(), serialized(&node.platform_set)?);
    }
    data.insert(
        "tokens".to_string(),
        serialized(&node.tokens).map(normalize_json_numbers)?,
    );
    if let Some(text) = &node.text {
        data.insert("text".to_string(), Value::String(text.clone()));
    }
    if let Some(src) = &node.src {
        data.insert("src".to_string(), Value::String(src.clone()));
    }
    if let Some(fit) = &node.fit {
        data.insert("fit".to_string(), serialized(fit)?);
    }
    if let Some(decoration) = &node.text_decoration {
        data.insert("textDecoration".to_string(), serialized(decoration)?);
    }
    if let Some(ResolvedPaint::Placeholder { seed, label, style }) = &node.fill {
        let mut placeholder = Map::new();
        placeholder.insert("seed".to_string(), Value::String(seed.clone()));
        if let Some(label) = label {
            placeholder.insert("label".to_string(), Value::String(label.clone()));
        }
        placeholder.insert("style".to_string(), serialized(style)?);
        data.insert("placeholder".to_string(), Value::Object(placeholder));
    }
    if let Some(ResolvedPaint::Photo { id, request, .. }) = &node.fill {
        let entry = photo_index::get(id);
        let mut photo = Map::new();
        photo.insert("id".to_string(), Value::String(id.clone()));
        photo.insert("request".to_string(), Value::String(request.clone()));
        photo.insert(
            "category".to_string(),
            entry.map_or(Value::Null, |entry| {
                Value::String(entry.category.to_string())
            }),
        );
        photo.insert(
            "title".to_string(),
            entry.map_or(Value::Null, |entry| Value::String(entry.title.to_string())),
        );
        data.insert("photo".to_string(), Value::Object(photo));
    }
    let children = layout
        .children
        .iter()
        .map(|child| box_data(child, nodes, insets, false))
        .collect::<Result<Vec<_>>>()?;
    data.insert("children".to_string(), Value::Array(children));
    Ok(Value::Object(data))
}

fn find_box<'a>(layout: &'a LayoutBox, id: &str) -> Option<&'a LayoutBox> {
    if layout.id == id {
        return Some(layout);
    }
    layout.children.iter().find_map(|child| find_box(child, id))
}

fn number_text(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{}", value as i64)
    } else {
        value.to_string()
    }
}

fn type_text(node: &ResolvedNode) -> Result<String> {
    serialized(&node.kind)?
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| ProtodactylError::new(ErrorCode::Internal, "node type is not a string"))
}

fn annotations(node: &ResolvedNode, layout: &LayoutBox, insets: [f64; 4]) -> String {
    let mut parts = Vec::new();
    if let (Some(scroll), Some(extent)) = (node.scroll.as_ref(), layout.scroll.as_ref()) {
        let max_x = (extent.content_w - layout.w).max(0.0);
        let max_y = (extent.content_h - layout.h).max(0.0);
        let x = format!("x {}/{}", number_text(extent.x), number_text(max_x));
        let y = format!("y {}/{}", number_text(extent.y), number_text(max_y));
        let mut text = match scroll.axis {
            ScrollAxis::X => format!("scroll {x}"),
            ScrollAxis::Y => format!("scroll {y}"),
            ScrollAxis::Both => format!("scroll {x}, {y}"),
        };
        let (requested_x, requested_y) = requested_offsets(scroll, extent);
        match (scroll.axis, requested_x, requested_y) {
            (ScrollAxis::Both, x, y) if x.is_some() || y.is_some() => {
                let list = [("x", x), ("y", y)]
                    .iter()
                    .filter_map(|(axis, value)| value.map(|v| format!("{axis} {}", number_text(v))))
                    .collect::<Vec<_>>()
                    .join(", ");
                text.push_str(&format!(" (requested {list})"));
            }
            (_, Some(value), _) | (_, _, Some(value)) => {
                text.push_str(&format!(" (requested {})", number_text(value)));
            }
            _ => {}
        }
        parts.push(text);
    }
    let edges = safe_edges(node);
    if !edges.is_empty() {
        let list = edges
            .iter()
            .map(|side| format!("{}+{}", EDGE_NAMES[*side], number_text(insets[*side])))
            .collect::<Vec<_>>()
            .join(" ");
        parts.push(format!("safe {list}"));
    }
    if layout.offscreen {
        parts.push("offscreen".to_string());
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!(" {}", parts.join(" "))
    }
}

fn tree_lines(
    layout: &LayoutBox,
    nodes: &NodeIndex<'_>,
    insets: [f64; 4],
    depth: usize,
    lines: &mut Vec<String>,
) -> Result<()> {
    let node = node_for(nodes, layout)?;
    let tokens = node
        .tokens
        .iter()
        .map(|(field, token)| format!("{field}={token}"))
        .collect::<Vec<_>>()
        .join(" ");
    let suffix = if tokens.is_empty() {
        String::new()
    } else {
        format!(" {tokens}")
    };
    let kind = match (&node.kind, &node.src) {
        (NodeKind::Icon, Some(src)) => format!("{} {src}", type_text(node)?),
        _ => type_text(node)?,
    };
    lines.push(format!(
        "{}{} {} [{},{} {}×{}]{}{suffix}",
        "  ".repeat(depth),
        layout.id,
        kind,
        number_text(layout.x),
        number_text(layout.y),
        number_text(layout.w),
        number_text(layout.h),
        annotations(node, layout, insets),
    ));
    for child in &layout.children {
        tree_lines(child, nodes, insets, depth + 1, lines)?;
    }
    Ok(())
}

fn tree_text(layout: &LayoutBox, nodes: &NodeIndex<'_>, insets: [f64; 4]) -> Result<String> {
    let mut lines = Vec::new();
    tree_lines(layout, nodes, insets, 0, &mut lines)?;
    Ok(lines.join("\n"))
}

fn node_not_found(id: &str, screen: &str) -> ProtodactylError {
    ProtodactylError::new(ErrorCode::NodeNotFound, format!("node {id:?} not found"))
        .with_hint(format!("screen {screen:?} has no node with that id"))
}

fn select<'a>(
    resolved: &ResolvedScreen,
    layout: &'a LayoutTree,
    node: Option<&str>,
) -> Result<&'a LayoutBox> {
    match node {
        Some(id) => find_box(&layout.root, id).ok_or_else(|| node_not_found(id, &resolved.screen)),
        None => Ok(&layout.root),
    }
}

pub fn inspect_json(
    resolved: &ResolvedScreen,
    layout: &LayoutTree,
    node: Option<&str>,
) -> Result<Value> {
    let selected = select(resolved, layout, node)?;
    let mut nodes = NodeIndex::new();
    index_nodes(&resolved.root, &mut nodes);
    let root_data = box_data(
        selected,
        &nodes,
        resolved.insets,
        selected.id == layout.root.id,
    )?;
    let data = json!({
        "screen": resolved.screen,
        "state": resolved.state,
        "mode": resolved.mode,
        "device": resolved.device.id,
        "width": json_number(layout.width),
        "height": json_number(layout.height),
        "insets": numeric_array(&resolved.insets),
        "statusBar": resolved.status_bar,
        "root": root_data,
    });
    Ok(normalize_json_numbers(data))
}

pub fn inspect_tree(
    resolved: &ResolvedScreen,
    layout: &LayoutTree,
    node: Option<&str>,
) -> Result<String> {
    let selected = select(resolved, layout, node)?;
    let mut nodes = NodeIndex::new();
    index_nodes(&resolved.root, &mut nodes);
    let mut text = tree_text(selected, &nodes, resolved.insets)?;
    if selected.id == layout.root.id && resolved.status_bar != StatusBarStyle::Auto {
        let style = serde_json::to_value(resolved.status_bar)
            .ok()
            .and_then(|value| value.as_str().map(str::to_string))
            .unwrap_or_default();
        let first_end = text.find('\n').unwrap_or(text.len());
        text.insert_str(first_end, &format!(" statusBar={style}"));
    }
    Ok(text)
}
