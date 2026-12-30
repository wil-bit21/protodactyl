use std::collections::BTreeMap;

use protodactyl_model::{Edge, LayoutMode, NodeKind, PLACEHOLDER_PREFIX, ScrollAxis};
use serde::Serialize;
use serde_json::Value;

use crate::bundle::{Change, ContextBundle, ContextLayout, ContextNode, ContextToken};
use crate::motion::{motion_words, transition_words};

pub fn to_markdown(bundle: &ContextBundle) -> String {
    let screen = match &bundle.header.state {
        Some(state) => format!("{}@{state}", bundle.header.screen),
        None => bundle.header.screen.clone(),
    };
    let name = bundle
        .header
        .name
        .as_deref()
        .unwrap_or(&bundle.header.screen);
    let mut markdown = format!("# {name} ({screen})\n");

    add_section(&mut markdown, "Header", header_lines(bundle));
    add_section(&mut markdown, "Flows", flow_lines(bundle));
    let motion = motion_section(bundle);
    if !motion.is_empty() {
        add_section(&mut markdown, "Motion", motion);
    }
    add_section(&mut markdown, "Layout", layout_lines(bundle));
    let behaviour = scroll_section(bundle);
    if !behaviour.is_empty() {
        add_section(&mut markdown, "Scroll and safe areas", behaviour);
    }
    let status_bar = status_bar_section(bundle);
    if !status_bar.is_empty() {
        add_section(&mut markdown, "Status bar", status_bar);
    }
    let icons = icon_section(bundle);
    if !icons.is_empty() {
        add_section(&mut markdown, "Icons", icons);
    }
    let images = image_section(bundle);
    if !images.is_empty() {
        add_section(&mut markdown, "Images", images);
    }
    let shadows = shadow_section(bundle);
    if !shadows.is_empty() {
        add_section(&mut markdown, "Shadows", shadows);
    }
    add_section(&mut markdown, "Components", component_lines(bundle));
    add_section(&mut markdown, "Tokens", token_lines(bundle));
    add_section(&mut markdown, "Annotations", annotation_lines(bundle));
    add_section(&mut markdown, "Tagging", tagging_lines(bundle));
    add_section(&mut markdown, "States", state_lines(bundle));

    markdown
}

fn add_section(markdown: &mut String, heading: &str, body: String) {
    markdown.push_str("\n## ");
    markdown.push_str(heading);
    markdown.push_str("\n\n");
    if body.is_empty() {
        markdown.push_str("none");
    } else {
        markdown.push_str(&body);
    }
    markdown.push('\n');
}

fn header_lines(bundle: &ContextBundle) -> String {
    let device = &bundle.header.device;
    let mut lines = vec![format!(
        "- Device: `{}` ({}×{}, density {}, {})",
        device.id,
        number(device.width),
        number(device.height),
        number(device.density),
        enum_name(&device.platform)
    )];
    if let Some(mode) = &bundle.header.mode {
        lines.push(format!("- Mode: `{mode}`"));
    }
    if !bundle.header.states.is_empty() {
        lines.push(format!(
            "- States: {}",
            bundle
                .header
                .states
                .iter()
                .map(|state| format!("`{}`", code(state)))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    if let Some(notes) = &bundle.header.notes {
        lines.push(format!("- Notes: {}", flat(notes)));
    }
    if let Some(platform) = &bundle.header.platform_note {
        lines.push(format!("- Platform: {platform}"));
    }
    if let Some(render) = &bundle.header.render {
        lines.push(format!("- Render: `{render}`"));
    }
    lines.join("\n")
}

fn flow_lines(bundle: &ContextBundle) -> String {
    let mut lines = Vec::new();
    for flow in &bundle.flows.incoming {
        let mut line = format!(
            "- Incoming: `{}` on `{}` → {}",
            flow.from,
            enum_name(&flow.on),
            enum_name(&flow.action)
        );
        append_transition(&mut line, flow.transition.as_ref());
        lines.push(line);
    }
    for flow in &bundle.flows.outgoing {
        let mut action = enum_name(&flow.action);
        if let Some(to) = &flow.to {
            action.push_str(&format!(" to `{to}`"));
        }
        if let Some(url) = &flow.url {
            action.push_str(&format!(" to {url}"));
        }
        if let Some(state) = &flow.state {
            action.push_str(&format!(" state `{state}`"));
        }
        if let Some(position) = &flow.position {
            action.push_str(&format!(" at {}", enum_name(position)));
        }
        let mut line = format!(
            "- Outgoing: `{}` on `{}` → {action}",
            flow.node,
            enum_name(&flow.on)
        );
        append_transition(&mut line, flow.transition.as_ref());
        lines.push(line);
    }
    lines.join("\n")
}

fn append_transition(line: &mut String, transition: Option<&protodactyl_model::Transition>) {
    if let Some(transition) = transition {
        line.push_str(&format!(" ({})", transition_words(transition)));
    }
}

fn motion_section(bundle: &ContextBundle) -> String {
    let Some(motion) = &bundle.motion else {
        return String::new();
    };
    let mut lines = vec![
        "Move like the mockup does, with these times and curves; stay still when the system asks for reduced motion.\n"
            .to_string(),
    ];
    if !motion.easings.is_empty() {
        let easings: Vec<String> = motion
            .easings
            .iter()
            .map(|(name, native)| format!("`{name}` = `{native}`"))
            .collect();
        lines.push(format!("- Easing: {}", easings.join("; ")));
    }
    lines.extend(motion.how.iter().map(|how| format!("- {how}")));
    lines.join("\n")
}

fn motion_value(value: &Value) -> String {
    serde_json::from_value(value.clone())
        .map_or_else(|_| "none".to_string(), |motion| motion_words(&motion))
}

fn layout_lines(bundle: &ContextBundle) -> String {
    let mut lines = Vec::new();
    append_node_lines(&bundle.tree, bundle, None, 0, &mut lines);
    let body = lines.join("\n");
    let fence = "`".repeat(longest_backtick_run(&body).max(2) + 1);
    format!("{fence}\n{body}\n{fence}")
}

fn longest_backtick_run(text: &str) -> usize {
    let mut longest = 0;
    let mut current = 0;
    for character in text.chars() {
        if character == '`' {
            current += 1;
            longest = longest.max(current);
        } else {
            current = 0;
        }
    }
    longest
}

fn append_node_lines(
    node: &ContextNode,
    bundle: &ContextBundle,
    parent: Option<&ContextNode>,
    depth: usize,
    lines: &mut Vec<String>,
) {
    let role = node
        .role
        .as_ref()
        .map(|role| format!(" role={}", enum_name(role)))
        .unwrap_or_default();
    let size = format!(
        "{}({})×{}({})",
        node.size.w.spec,
        number(node.size.w.px),
        node.size.h.spec,
        number(node.size.h.px)
    );
    let mut parts = vec![format!(
        "`{}`  {}{role}  {size}",
        node.id,
        enum_name(&node.r#type)
    )];
    if let Some(parent) = parent.filter(|parent| is_unlaid(parent)) {
        parts.push(format!(
            "at {},{}",
            number(round2(node.bounds[0] - parent.bounds[0])),
            number(round2(node.bounds[1] - parent.bounds[1]))
        ));
    }
    if let Some(component) = &node.component {
        parts.push(format!("component {component}"));
        if !node.variant.is_empty() {
            parts.push(format!("variant {}", variant_text(&node.variant)));
        }
        let props = non_default_props(node);
        if !props.is_empty() {
            parts.push(format!("props {}", props_text(&props)));
        }
    }
    if let Some(layout) = &node.layout {
        parts.push(layout_text(layout));
    }
    if let Some(fill) = fill_text(node, bundle) {
        parts.push(fill);
    }
    for part in [
        stroke_text(node, bundle),
        radius_text(node, bundle),
        opacity_text(node),
        effects_text(node, bundle),
    ]
    .into_iter()
    .flatten()
    {
        parts.push(part);
    }
    if let (Some(icon), Some(note)) = (&node.icon, &node.icon_note) {
        parts.push(format!("icon {icon}"));
        parts.push(format!("— {note}"));
    } else if let Some(src) = node
        .src
        .as_ref()
        .filter(|src| !src.starts_with(PLACEHOLDER_PREFIX) && !has_photo_fill(node))
    {
        parts.push(format!("src {src}"));
    }
    if let Some(fit) = node.style.get("fit").and_then(|entry| entry.value.as_str()) {
        parts.push(format!("fit {fit}"));
    }
    if node.clip {
        parts.push("clip".to_string());
    }
    if node.scroll.is_some() {
        parts.push(scroll_summary(node));
    }
    if !node.safe_area.is_empty() {
        parts.push(safe_area_summary(node, bundle));
    }
    if let Some(text) = &node.text {
        parts.push(format!(
            "text {}{}",
            json_string(text),
            text_style_text(node, bundle)
        ));
    }
    if node.r#type == NodeKind::Text {
        let align = node
            .style
            .get("textAlign")
            .and_then(|entry| entry.value.as_str())
            .filter(|align| *align != "left");
        if let Some(align) = align {
            parts.push(format!("text-align {align}"));
        }
    }
    if let Some(motion) = &node.motion {
        parts.push(motion_words(motion));
    }
    if node.tag {
        parts.push("[tag]".to_string());
    }
    if node.hidden {
        parts.push("[hidden]".to_string());
    }
    if let Some(notes) = &node.notes {
        parts.push(format!("— note: {}", flat(notes)));
    }
    match node.platform.as_deref() {
        Some("ios") => parts.push("exists only on iOS".to_string()),
        Some("android") => parts.push("exists only on Android".to_string()),
        _ => {}
    }
    lines.push(format!("{}{}", "  ".repeat(depth), parts.join("  ")));
    for child in &node.children {
        append_node_lines(child, bundle, Some(node), depth + 1, lines);
    }
}

fn is_unlaid(node: &ContextNode) -> bool {
    node.layout
        .as_ref()
        .is_some_and(|layout| layout.mode == LayoutMode::None)
}

fn non_default_props(node: &ContextNode) -> BTreeMap<String, Value> {
    node.props
        .iter()
        .filter(|(key, value)| node.default_props.get(*key) != Some(*value))
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect()
}

fn variant_text(map: &BTreeMap<String, Value>) -> String {
    map.iter()
        .map(|(key, value)| match value {
            Value::String(text) if is_variant_word(text) => format!("{key}={text}"),
            other => format!("{key}={other}"),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn props_text(map: &BTreeMap<String, Value>) -> String {
    map.iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn is_variant_word(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_'))
}

fn text_style_text(node: &ContextNode, bundle: &ContextBundle) -> String {
    let Some(style) = node.style.get("textStyle") else {
        return String::new();
    };
    let mut text = match style.token.as_deref() {
        Some(_) => token_suffix(style.token.as_deref(), bundle),
        None => match &style.value {
            Value::Object(map) => format!(" {}", typography_value(map)),
            _ => String::new(),
        },
    };
    if let Some(decoration) = node
        .style
        .get("textDecoration")
        .and_then(|entry| entry.value.as_str())
    {
        text.push(' ');
        text.push_str(decoration);
    }
    text
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

fn layout_text(layout: &ContextLayout) -> String {
    let mut text = format!("layout {}", enum_name(&layout.mode));
    if layout.gap != 0.0 || layout.gap_token.is_some() {
        text.push_str(&format!(" gap {}", number(layout.gap)));
    }
    if let Some(token) = &layout.gap_token {
        text.push_str(&format!(" ({token})"));
    }
    if layout.padding.iter().any(|side| *side != 0.0) || layout.padding_tokens.is_some() {
        text.push_str(&format!(" pad {}", layout.padding.map(number).join(",")));
    }
    if let Some(tokens) = &layout.padding_tokens {
        let values = tokens
            .iter()
            .map(|token| token.as_deref().unwrap_or("-"))
            .collect::<Vec<_>>()
            .join(",");
        text.push_str(&format!(" (pad tokens {values})"));
    }
    let align = enum_name(&layout.align);
    if align != "start" {
        text.push_str(&format!(" align {align}"));
    }
    let justify = enum_name(&layout.justify);
    if justify != "start" {
        text.push_str(&format!(" justify {justify}"));
    }
    if let Some(columns) = layout.columns {
        text.push_str(&format!(" columns {columns}"));
    }
    if let Some(rows) = layout.rows {
        text.push_str(&format!(" rows {rows}"));
    }
    text
}

fn fill_text(node: &ContextNode, bundle: &ContextBundle) -> Option<String> {
    let fill = node.style.get("fill")?;
    if let Some(color) = fill.value.as_str().filter(|value| value.starts_with('#')) {
        return Some(format!(
            "fill {color}{}",
            token_suffix(fill.token.as_deref(), bundle)
        ));
    }
    match fill.value.get("kind").and_then(Value::as_str) {
        Some(kind @ ("linear" | "radial")) => Some(format!("fill {kind}-gradient")),
        Some("image") => Some(format!(
            "fill image {} {}",
            fill.value
                .get("src")
                .and_then(Value::as_str)
                .unwrap_or_default(),
            fill.value
                .get("fit")
                .and_then(Value::as_str)
                .unwrap_or("cover")
        )),
        Some("photo") => {
            let text = |key: &str| {
                fill.value
                    .get(key)
                    .and_then(Value::as_str)
                    .unwrap_or_default()
            };
            Some(format!(
                "image photo {} {} (from {}): use a real image of this subject; size and radius matter; protodactyl photo show {} --out <path> exports it (public domain, see protodactyl photo license)",
                text("id"),
                json_string(text("title")),
                text("request"),
                text("id")
            ))
        }
        Some("placeholder") => Some(format!(
            "image placeholder {} ({}): use a real image of this subject; size and radius matter",
            json_string(&placeholder_subject(&fill.value)),
            fill.value
                .get("style")
                .and_then(Value::as_str)
                .unwrap_or("photo")
        )),
        _ => None,
    }
}

fn has_photo_fill(node: &ContextNode) -> bool {
    node.style
        .get("fill")
        .and_then(|fill| fill.value.get("kind"))
        .and_then(Value::as_str)
        == Some("photo")
}

fn placeholder_subject(value: &Value) -> String {
    let text = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
    };
    text("label")
        .or_else(|| text("seed"))
        .unwrap_or_default()
        .to_string()
}

fn token_suffix(token: Option<&str>, bundle: &ContextBundle) -> String {
    let Some(token) = token else {
        return String::new();
    };
    match bundle.tokens.iter().find(|entry| entry.path == token) {
        Some(entry) => format!(" ({})", entry.export),
        None => format!(" ({token})"),
    }
}

fn stroke_text(node: &ContextNode, bundle: &ContextBundle) -> Option<String> {
    let stroke = node.style.get("stroke")?;
    let width = stroke.value.get("width").map(token_value)?;
    let color = stroke.value.get("color").map(token_value)?;
    let align = stroke
        .value
        .get("align")
        .map(token_value)
        .unwrap_or_else(|| "inside".to_string());
    let mut text = format!("stroke {width} {color} {align}");
    let dash = stroke
        .value
        .get("dash")
        .and_then(Value::as_array)
        .filter(|dash| !dash.is_empty());
    if let Some(dash) = dash {
        text.push_str(&format!(
            " dash {}",
            dash.iter().map(token_value).collect::<Vec<_>>().join(",")
        ));
    }
    text.push_str(&token_suffix(stroke.token.as_deref(), bundle));
    Some(text)
}

fn radius_text(node: &ContextNode, bundle: &ContextBundle) -> Option<String> {
    let radius = node.style.get("radius")?;
    match &radius.value {
        Value::Array(corners) => Some(format!(
            "radius {}",
            corners
                .iter()
                .map(token_value)
                .collect::<Vec<_>>()
                .join(",")
        )),
        value => Some(format!(
            "radius {}{}",
            token_value(value),
            token_suffix(radius.token.as_deref(), bundle)
        )),
    }
}

fn opacity_text(node: &ContextNode) -> Option<String> {
    let opacity = node.style.get("opacity")?;
    Some(format!("opacity {}", token_value(&opacity.value)))
}

fn effects_text(node: &ContextNode, bundle: &ContextBundle) -> Option<String> {
    let effects = node.style.get("effects")?.value.as_array()?;
    if effects.is_empty() {
        return None;
    }
    let kinds = effects
        .iter()
        .map(|effect| {
            effect
                .get("kind")
                .and_then(Value::as_str)
                .map(kebab_case)
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(", ");
    let mut tokens: Vec<&str> = Vec::new();
    for token in effects
        .iter()
        .filter_map(|effect| effect.get("token").and_then(Value::as_str))
    {
        if !tokens.contains(&token) {
            tokens.push(token);
        }
    }
    let from = tokens
        .iter()
        .map(|token| format!(" shadow token{}", token_suffix(Some(token), bundle)))
        .collect::<String>();
    Some(format!("effects {} ({kinds}){from}", effects.len()))
}

fn token_has_inset(token: &ContextToken) -> bool {
    fn inset(value: &Value) -> bool {
        match value {
            Value::Array(items) => items.iter().any(inset),
            Value::Object(map) => map.get("inset").and_then(Value::as_bool) == Some(true),
            _ => false,
        }
    }
    token.values.values().any(inset)
}

fn shadow_section(bundle: &ContextBundle) -> String {
    let target = bundle.tagging.target.as_str();
    let mut nodes = Vec::new();
    collect_nodes(&bundle.tree, &mut nodes);
    let mut used: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for node in nodes {
        let Some(effects) = node.style.get("effects").and_then(|e| e.value.as_array()) else {
            continue;
        };
        for token in effects
            .iter()
            .filter_map(|effect| effect.get("token").and_then(Value::as_str))
        {
            let ids = used.entry(token.to_string()).or_default();
            if !ids.contains(&node.id) {
                ids.push(node.id.clone());
            }
        }
    }
    let mut lines = Vec::new();
    for (path, ids) in used {
        let Some(token) = bundle.tokens.iter().find(|token| token.path == path) else {
            continue;
        };
        let member = token.export.rsplit('.').next().unwrap_or(&token.export);
        let nodes = ids
            .iter()
            .map(|id| format!("`{id}`"))
            .collect::<Vec<_>>()
            .join(", ");
        let inset = token_has_inset(token);
        let how = match target {
            "web" => format!(
                "`box-shadow: {};`; the variable already holds every layer and changes with the mode",
                token.export
            ),
            "flutter" => {
                let instance =
                    crate::bundle::flutter_shadow_expression(&bundle.header.modes, member);
                let inner = if inset {
                    format!(
                        "; Flutter's `BoxShadow` has no inset, so the inner layers are in `{member}Inset`: paint them with an inner-shadow package or a `CustomPainter`"
                    )
                } else {
                    String::new()
                };
                format!(
                    "`BoxDecoration(boxShadow: {instance})` on the node's `DecoratedBox` or `Container`{inner}"
                )
            }
            "compose" => {
                let inner = if inset {
                    " (a layer with `inset = true` is an inner shadow)"
                } else {
                    ""
                };
                format!(
                    "`AppShadows.{member}` is a `List<ProtodactylShadow>`{inner}: draw each layer yourself, for example `Modifier.shadow(elevation = layer.blur, shape = shape, ambientColor = layer.color, spotColor = layer.color)` for an outer layer; Compose has no single modifier that takes the whole list"
                )
            }
            "rn" => {
                let call = if bundle.header.modes.len() > 1
                    && !is_light_dark_modes(&bundle.header.modes)
                {
                    "useShadows(mode)"
                } else {
                    "useShadows()"
                };
                format!(
                    "`const shadows = {call};` then `style={{shadows.{member}}}`; it is a `boxShadow` style, which needs a React Native version that supports the `boxShadow` prop (0.76 or later)"
                )
            }
            _ => String::new(),
        };
        lines.push(format!(
            "- `{path}` (`{}`) on {nodes}: {}: {how}.",
            token.export,
            target_title(target)
        ));
    }
    lines.join("\n")
}

fn is_light_dark_modes(modes: &[String]) -> bool {
    modes.len() == 2
        && modes.iter().any(|mode| mode == "light")
        && modes.iter().any(|mode| mode == "dark")
}

fn kebab_case(value: &str) -> String {
    let mut out = String::new();
    for ch in value.chars() {
        if ch.is_uppercase() {
            out.push('-');
            out.extend(ch.to_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

fn component_lines(bundle: &ContextBundle) -> String {
    bundle
        .components
        .iter()
        .map(|component| {
            let nodes = if component.nodes.is_empty() {
                "none".to_string()
            } else {
                component
                    .nodes
                    .iter()
                    .map(|node| {
                        let detail = find_node(&bundle.tree, node)
                            .map(usage_text)
                            .unwrap_or_default();
                        format!("`{node}`{detail}")
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            format!(
                "- `{}` used by {nodes} — `{}`",
                component.id, component.context_command
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn find_node<'a>(node: &'a ContextNode, id: &str) -> Option<&'a ContextNode> {
    if node.id == id {
        return Some(node);
    }
    node.children.iter().find_map(|child| find_node(child, id))
}

fn usage_text(node: &ContextNode) -> String {
    let mut parts = Vec::new();
    if !node.variant.is_empty() {
        parts.push(format!("variant {}", variant_text(&node.variant)));
    }
    let props = non_default_props(node);
    if !props.is_empty() {
        parts.push(format!("props {}", props_text(&props)));
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!(" ({})", parts.join("; "))
    }
}

fn token_lines(bundle: &ContextBundle) -> String {
    if bundle.tokens.is_empty() {
        return String::new();
    }
    let modes = &bundle.header.modes;
    let mut headers = vec!["Token".to_string()];
    if modes.is_empty() {
        headers.push("Value".to_string());
    } else {
        headers.extend(modes.iter().map(|mode| title_case(mode)));
    }
    headers.push(format!("{} name", target_title(&bundle.tagging.target)));
    let mut lines = vec![table_row(&headers)];
    lines.push(table_row(
        &headers
            .iter()
            .map(|_| "---".to_string())
            .collect::<Vec<_>>(),
    ));
    for token in &bundle.tokens {
        lines.push(token_row(token, modes));
    }
    let mut text = lines.join("\n");
    if !bundle.access.is_empty() {
        text.push_str("\n\nAccess: ");
        text.push_str(&flat(&bundle.access));
    }
    text
}

fn token_row(token: &ContextToken, modes: &[String]) -> String {
    let mut cells = vec![format!("`{}`", token.path)];
    if modes.is_empty() {
        cells.push(
            token
                .values
                .get("default")
                .map(token_value)
                .unwrap_or_else(|| "-".to_string()),
        );
    } else {
        cells.extend(modes.iter().map(|mode| {
            token
                .values
                .get(mode)
                .map(token_value)
                .unwrap_or_else(|| "-".to_string())
        }));
    }
    cells.push(format!("`{}`", token.export));
    table_row(&cells)
}

fn token_value(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => "-".to_string(),
        Value::Object(map) if map.contains_key("fontFamily") => typography_value(map),
        Value::Object(map) if map.contains_key("offsetX") => {
            shadow_value(std::slice::from_ref(value))
        }
        Value::Array(items)
            if items.iter().all(|item| item.get("offsetX").is_some()) && !items.is_empty() =>
        {
            shadow_value(items)
        }
        _ => value.to_string(),
    }
}

fn shadow_value(layers: &[Value]) -> String {
    layers
        .iter()
        .map(|layer| {
            let field = |key: &str| layer.get(key).map(token_value).unwrap_or_default();
            let inset = if layer.get("inset").and_then(Value::as_bool) == Some(true) {
                "inset "
            } else {
                ""
            };
            format!(
                "{inset}{} {} {} {} {}",
                field("offsetX"),
                field("offsetY"),
                field("blur"),
                field("spread"),
                field("color")
            )
        })
        .collect::<Vec<_>>()
        .join("; ")
}

fn typography_value(map: &serde_json::Map<String, Value>) -> String {
    let field = |key: &str| map.get(key).map(token_value).unwrap_or_default();
    format!(
        "{} {}/{}/{}",
        field("fontFamily"),
        field("fontSize"),
        field("fontWeight"),
        field("lineHeight")
    )
}

fn flat(text: &str) -> String {
    text.lines().collect::<Vec<_>>().join(" ")
}

fn code(text: &str) -> String {
    flat(text).replace('`', "'")
}

fn table_row(cells: &[String]) -> String {
    format!(
        "| {} |",
        cells
            .iter()
            .map(|cell| cell.replace('|', "\\|").replace('\n', "<br>"))
            .collect::<Vec<_>>()
            .join(" | ")
    )
}

fn annotation_lines(bundle: &ContextBundle) -> String {
    bundle
        .annotations
        .iter()
        .map(|annotation| {
            format!(
                "- `{}`: {}",
                code(&annotation.target),
                flat(&annotation.text)
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn tagging_lines(bundle: &ContextBundle) -> String {
    let tagging = &bundle.tagging;
    let mut lines = vec![format!("- Target: `{}`", tagging.target)];
    if !tagging.pattern.is_empty() {
        lines.push(format!("- Pattern: `{}`", tagging.pattern));
    }
    if let Some(alternative) = &tagging.alternative {
        lines.push(format!("- Alternative: `{alternative}`"));
    }
    let nodes = if tagging.nodes.is_empty() {
        "none".to_string()
    } else {
        format!(
            "the {} marked `[tag]` in Layout and States",
            tagging.nodes.len()
        )
    };
    lines.push(format!("- Nodes: {nodes}"));
    lines.join("\n")
}

fn state_lines(bundle: &ContextBundle) -> String {
    bundle
        .states
        .iter()
        .map(|state| {
            let mut covered: Vec<&str> = Vec::new();
            let mut changes = Vec::new();
            for change in &state.changes {
                if change.field == "added" && covered.contains(&change.node.as_str()) {
                    continue;
                }
                if let Some(detail) = &change.detail {
                    collect_ids(detail, &mut covered);
                }
                changes.push(change_line(change, bundle));
            }
            format!(
                "### {}\n\n{}",
                flat(&state.name),
                if changes.is_empty() {
                    "none".to_string()
                } else {
                    changes.join("\n")
                }
            )
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn collect_ids<'a>(node: &'a ContextNode, into: &mut Vec<&'a str>) {
    into.push(node.id.as_str());
    for child in &node.children {
        collect_ids(child, into);
    }
}

fn place_text(change: &Change) -> String {
    match (&change.parent, change.index) {
        (Some(parent), Some(index)) => format!("`{parent}` at index {index}"),
        (Some(parent), None) => format!("`{parent}`"),
        _ => String::new(),
    }
}

fn node_block(change: &Change, bundle: &ContextBundle) -> String {
    let Some(detail) = &change.detail else {
        return String::new();
    };
    let mut lines = Vec::new();
    append_node_lines(detail, bundle, None, 0, &mut lines);
    let body = lines.join("\n");
    let fence = "`".repeat(longest_backtick_run(&body).max(2) + 1);
    let indented = format!("{fence}\n{body}\n{fence}")
        .lines()
        .map(|line| format!("  {line}"))
        .collect::<Vec<_>>()
        .join("\n");
    format!("\n{indented}")
}

fn change_line(change: &Change, bundle: &ContextBundle) -> String {
    match change.field.as_str() {
        "added" if change.parent.is_some() => format!(
            "- `{}` added to {}{}",
            change.node,
            place_text(change),
            node_block(change, bundle)
        ),
        "added" => format!("- `{}` added", change.node),
        "removed" => format!("- `{}` removed", change.node),
        "replaced" => {
            let new_id = change.to.as_str().unwrap_or(change.node.as_str());
            let place = match (&change.parent, change.index) {
                (Some(parent), Some(index)) => format!(" at index {index} of `{parent}`"),
                _ => String::new(),
            };
            if new_id == change.node {
                format!(
                    "- `{}` replaced{place}, same id{}",
                    change.node,
                    node_block(change, bundle)
                )
            } else {
                format!(
                    "- `{}` replaced by `{new_id}`{place}{}",
                    change.node,
                    node_block(change, bundle)
                )
            }
        }
        "motion" => format!(
            "- `{}` motion: {} → {}",
            change.node,
            motion_value(&change.from),
            motion_value(&change.to)
        ),
        field => format!(
            "- `{}` {field}: {} → {}",
            change.node, change.from, change.to
        ),
    }
}

fn enum_name<T: Serialize>(value: &T) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|value| value.as_str().map(str::to_string))
        .unwrap_or_default()
}

fn json_string(value: &str) -> String {
    Value::String(value.to_string()).to_string()
}

fn number(value: f64) -> String {
    value.to_string()
}

fn title_case(value: &str) -> String {
    let mut chars = value.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

fn target_title(target: &str) -> String {
    match target {
        "flutter" => "Flutter".to_string(),
        "compose" => "Compose".to_string(),
        "rn" => "RN".to_string(),
        "web" => "Web".to_string(),
        other => title_case(other),
    }
}

fn scroll_max(content: f64, size: f64) -> f64 {
    round2((content - size).max(0.0))
}

fn scroll_detail(node: &ContextNode) -> String {
    let Some(scroll) = &node.scroll else {
        return String::new();
    };
    let [content_w, content_h] = node
        .scroll_content
        .unwrap_or([node.bounds[2], node.bounds[3]]);
    let max_x = scroll_max(content_w, node.bounds[2]);
    let max_y = scroll_max(content_h, node.bounds[3]);
    match scroll.axis {
        ScrollAxis::Y => format!(
            "offset {} of {} (content {})",
            number(scroll.y),
            number(max_y),
            number(content_h)
        ),
        ScrollAxis::X => format!(
            "offset {} of {} (content {})",
            number(scroll.x),
            number(max_x),
            number(content_w)
        ),
        ScrollAxis::Both => format!(
            "offset x {} of {}, y {} of {} (content {}×{})",
            number(scroll.x),
            number(max_x),
            number(scroll.y),
            number(max_y),
            number(content_w),
            number(content_h)
        ),
    }
}

fn scroll_summary(node: &ContextNode) -> String {
    let Some(scroll) = &node.scroll else {
        return String::new();
    };
    format!(
        "scroll {}, {}",
        enum_name(&scroll.axis),
        scroll_detail(node)
    )
}

fn edge_name(edge: Edge) -> &'static str {
    match edge {
        Edge::Top => "top",
        Edge::Right => "right",
        Edge::Bottom => "bottom",
        Edge::Left => "left",
    }
}

fn edge_inset(node: &ContextNode, edge: Edge) -> f64 {
    match edge {
        Edge::Top => node.insets[0],
        Edge::Right => node.insets[1],
        Edge::Bottom => node.insets[2],
        Edge::Left => node.insets[3],
    }
}

fn safe_area_summary(node: &ContextNode, bundle: &ContextBundle) -> String {
    let names: Vec<&str> = node.safe_area.iter().map(|e| edge_name(*e)).collect();
    let values: Vec<String> = node
        .safe_area
        .iter()
        .map(|e| format!("+{}", number(edge_inset(node, *e))))
        .collect();
    format!(
        "safe area {} ({} on {})",
        names.join(", "),
        values.join(", "),
        bundle.header.device.id
    )
}

fn scroll_note(scroll: &protodactyl_model::Scroll, target: &str) -> String {
    let horizontal = scroll.axis == ScrollAxis::X;
    let both = scroll.axis == ScrollAxis::Both;
    let (x, y) = (number(scroll.x), number(scroll.y));
    let at_start = match scroll.axis {
        ScrollAxis::X => scroll.x == 0.0,
        ScrollAxis::Y => scroll.y == 0.0,
        ScrollAxis::Both => scroll.x == 0.0 && scroll.y == 0.0,
    };
    if at_start {
        let start = match scroll.axis {
            ScrollAxis::X => "left",
            ScrollAxis::Y => "top",
            ScrollAxis::Both => "top left",
        };
        return match target {
            "flutter" => format!(
                "it starts at the {start}, so no `initialScrollOffset` is needed; give the list a `ScrollController` only if you want to scroll it in a test"
            ),
            "compose" => format!(
                "it starts at the {start}, so `rememberScrollState()` or `rememberLazyListState()` with their defaults are enough"
            ),
            "rn" => format!("it starts at the {start}, so no `contentOffset` is needed"),
            _ => format!("it starts at the {start}, so `scrollTop` and `scrollLeft` stay 0"),
        };
    }
    match target {
        "flutter" => {
            if both {
                format!(
                    "scroll in two directions with two nested scroll views: the outer vertical one gets `ScrollController(initialScrollOffset: {y})` and the inner `SingleChildScrollView(scrollDirection: Axis.horizontal)` gets `ScrollController(initialScrollOffset: {x})`; in a widget test `jumpTo` on each controller then `await tester.pump()` has the same effect"
                )
            } else {
                let shown = if horizontal { &x } else { &y };
                let direction = if horizontal {
                    " (with `scrollDirection: Axis.horizontal`)"
                } else {
                    ""
                };
                format!(
                    "give its `ListView`, `SingleChildScrollView` or `CustomScrollView`{direction} a `ScrollController(initialScrollOffset: {shown})` as `controller`; in a widget test `controller.jumpTo({shown})` then `await tester.pump()` has the same effect"
                )
            }
        }
        "compose" => {
            let state = |value: &str| {
                format!(
                    "rememberScrollState(initial = with(LocalDensity.current) {{ {value}.dp.roundToPx() }})"
                )
            };
            let columns = if both {
                format!(
                    "for a `Column` use `{}` with `Modifier.verticalScroll(vertical)` and `{}` with `Modifier.horizontalScroll(horizontal)`",
                    state(&y),
                    state(&x)
                )
            } else if horizontal {
                format!(
                    "for a `Row` use `{}` with `Modifier.horizontalScroll(state)`",
                    state(&x)
                )
            } else {
                format!(
                    "for a `Column` use `{}` with `Modifier.verticalScroll(state)`",
                    state(&y)
                )
            };
            format!(
                "{columns}; for a `LazyColumn` or `LazyRow` use `rememberLazyListState(initialFirstVisibleItemIndex = <first visible item>, initialFirstVisibleItemScrollOffset = <px into that item>)`, because the offset is in pixels, not dp, and a lazy list scrolls by items"
            )
        }
        "rn" => format!(
            "pass `contentOffset={{{{ x: {x}, y: {y} }}}}` to the `ScrollView` or `FlatList` (iOS only; for Android and Expo web also call `scrollTo({{ x: {x}, y: {y}, animated: false }})` from a layout effect), and `FlatList` can use `initialScrollIndex` when every row has a known height"
        ),
        _ => {
            let property = match scroll.axis {
                ScrollAxis::X => format!("`el.scrollLeft = {x}`"),
                ScrollAxis::Y => format!("`el.scrollTop = {y}`"),
                ScrollAxis::Both => format!("`el.scrollLeft = {x}` and `el.scrollTop = {y}`"),
            };
            format!(
                "give the element `overflow: auto` and a fixed height, then set {property} in the page after layout (for example in a `useLayoutEffect` or on `load`)"
            )
        }
    }
}

fn safe_area_note(node: &ContextNode, target: &str) -> String {
    let has = |edge: Edge| node.safe_area.contains(&edge);
    match target {
        "flutter" => format!(
            "wrap its content in `SafeArea(top: {}, right: {}, bottom: {}, left: {}, child: ...)` and keep its own padding inside",
            has(Edge::Top),
            has(Edge::Right),
            has(Edge::Bottom),
            has(Edge::Left)
        ),
        "compose" => {
            let sides: Vec<&str> = node
                .safe_area
                .iter()
                .map(|e| match e {
                    Edge::Top => "WindowInsetsSides.Top",
                    Edge::Right => "WindowInsetsSides.Right",
                    Edge::Bottom => "WindowInsetsSides.Bottom",
                    Edge::Left => "WindowInsetsSides.Left",
                })
                .collect();
            format!(
                "add `Modifier.windowInsetsPadding(WindowInsets.safeDrawing.only({}))` before its own padding",
                sides.join(" + ")
            )
        }
        "rn" => {
            let edges: Vec<String> = node
                .safe_area
                .iter()
                .map(|e| format!("'{}'", edge_name(*e)))
                .collect();
            format!(
                "use `<SafeAreaView edges={{[{}]}}>` from `react-native-safe-area-context` (or `useSafeAreaInsets()` and add the inset to the padding), with its own padding inside",
                edges.join(", ")
            )
        }
        _ => {
            let paddings: Vec<String> = node
                .safe_area
                .iter()
                .map(|e| {
                    let name = edge_name(*e);
                    format!(
                        "`padding-{name}: calc(<designed padding> + env(safe-area-inset-{name}))`"
                    )
                })
                .collect();
            format!(
                "add the inset to the padding with {} and set `viewport-fit=cover` in the viewport meta tag",
                paddings.join(", ")
            )
        }
    }
}

fn icon_export_note(target: &str) -> &'static str {
    match target {
        "flutter" => {
            "save the SVG as an asset, declare it under `flutter:` `assets:` in pubspec.yaml, and draw it with your app's SVG support, setting its colour to the icon's fill"
        }
        "compose" => {
            "import the SVG as a vector drawable (Android Studio: New > Vector Asset > Local file) or load it with your app's SVG support, and tint it with the icon's fill"
        }
        "rn" => {
            "save the SVG as a file and render it with your app's SVG support, passing the icon's fill as the stroke colour"
        }
        _ => {
            "save the SVG as a file and use it as an `<img>`, or paste it inline and set its `stroke` to the icon's fill"
        }
    }
}

fn icon_section(bundle: &ContextBundle) -> String {
    let target = bundle.tagging.target.as_str();
    let mut nodes = Vec::new();
    collect_nodes(&bundle.tree, &mut nodes);
    let mut groups: BTreeMap<(&str, &str), Vec<&str>> = BTreeMap::new();
    for node in &nodes {
        if let (Some(icon), Some(note)) = (&node.icon, &node.icon_note) {
            groups
                .entry((icon.as_str(), note.as_str()))
                .or_default()
                .push(node.id.as_str());
        }
    }
    let mut lines: Vec<String> = groups
        .iter()
        .map(|((icon, note), ids)| {
            let ids: Vec<String> = ids.iter().map(|id| format!("`{id}`")).collect();
            format!("- `{icon}` ({}): {note}.", ids.join(", "))
        })
        .collect();
    if lines.is_empty() {
        return String::new();
    }
    lines.push(format!(
        "- {}: {}. The exported SVG is a 24 by 24 outline icon with a 2 unit round stroke, drawn in black until you set the colour.",
        target_title(target),
        icon_export_note(target)
    ));
    lines.join("\n")
}

fn fit_term(target: &str, fit: &str) -> String {
    match (target, fit) {
        ("flutter", "contain") => "`BoxFit.contain`",
        ("flutter", "fill") => "`BoxFit.fill`",
        ("flutter", _) => "`BoxFit.cover`",
        ("compose", "contain") => "`ContentScale.Fit`",
        ("compose", "fill") => "`ContentScale.FillBounds`",
        ("compose", _) => "`ContentScale.Crop`",
        ("rn", "contain") => "`resizeMode=\"contain\"`",
        ("rn", "fill") => "`resizeMode=\"stretch\"`",
        ("rn", _) => "`resizeMode=\"cover\"`",
        (_, "contain") => "`object-fit: contain`",
        (_, "fill") => "`object-fit: fill`",
        _ => "`object-fit: cover`",
    }
    .to_string()
}

fn clip_note(target: &str) -> &'static str {
    match target {
        "flutter" => "clip it with `ClipRRect(borderRadius: ...)` using the node's radius",
        "compose" => {
            "clip it with `Modifier.clip(RoundedCornerShape(...))` using the node's radius"
        }
        "rn" => "give the `Image` the node's size and a `borderRadius` equal to its radius",
        _ => {
            "give the `<img>` the node's size, a `border-radius` equal to its radius and `overflow: hidden` on its wrapper"
        }
    }
}

fn image_section(bundle: &ContextBundle) -> String {
    let target = bundle.tagging.target.as_str();
    let mut nodes = Vec::new();
    collect_nodes(&bundle.tree, &mut nodes);
    let mut lines = Vec::new();
    for node in nodes {
        let Some(fill) = node.style.get("fill") else {
            continue;
        };
        if fill.value.get("kind").and_then(Value::as_str) != Some("placeholder") {
            continue;
        }
        let fit = node
            .style
            .get("fit")
            .and_then(|entry| entry.value.as_str())
            .unwrap_or("cover");
        lines.push(format!(
            "- `{}` ({}): {}.",
            node.id,
            json_string(&placeholder_subject(&fill.value)),
            fit_term(target, fit)
        ));
    }
    if lines.is_empty() {
        return String::new();
    }
    lines.push(format!(
        "- {}: a placeholder stands for a real photo. Load the real image at the node's size with the fit mode listed for it, and {}.",
        target_title(target),
        clip_note(target)
    ));
    lines.join("\n")
}

fn status_bar_section(bundle: &ContextBundle) -> String {
    let Some(status_bar) = &bundle.status_bar else {
        return String::new();
    };
    let target = bundle.tagging.target.as_str();
    let mut lines: Vec<String> = status_bar
        .styles
        .iter()
        .map(|entry| {
            let style = enum_name(&entry.style);
            match &entry.mode {
                Some(mode) => format!("- Mode `{mode}`: `{style}`"),
                None => format!("- `{style}`"),
            }
        })
        .collect();
    let note = match target {
        "flutter" => {
            "`light-content` is `SystemUiOverlayStyle.light` (white glyphs), `dark-content` is `SystemUiOverlayStyle.dark` (black glyphs); `auto` leaves the platform default"
        }
        "compose" => {
            "`light-content` is `enableEdgeToEdge(statusBarStyle = SystemBarStyle.dark(Color.TRANSPARENT))`, `dark-content` is `SystemBarStyle.light(Color.TRANSPARENT, Color.TRANSPARENT)`; `auto` leaves the default"
        }
        "rn" => {
            "`light-content` is `<StatusBar style=\"light\" />`, `dark-content` is `<StatusBar style=\"dark\" />`; `auto` is `<StatusBar style=\"auto\" />`"
        }
        _ => "not applicable on the web: browsers draw their own status bar",
    };
    lines.push(format!("- {}: {note}.", target_title(target)));
    lines.push(
        "- The style only changes `protodactyl render --frame` and the editor's device frame. Set it in the app as above; `protodactyl compare` excludes system UI and does not check it.".to_string(),
    );
    lines.join("\n")
}

fn scroll_section(bundle: &ContextBundle) -> String {
    let target = bundle.tagging.target.as_str();
    let mut lines = Vec::new();
    let mut nodes = Vec::new();
    collect_nodes(&bundle.tree, &mut nodes);
    for node in nodes {
        if let Some(scroll) = &node.scroll {
            lines.push(format!(
                "- `{}` scrolls {}: {}. {}: {}.",
                node.id,
                match scroll.axis {
                    ScrollAxis::Y => "vertically",
                    ScrollAxis::X => "horizontally",
                    ScrollAxis::Both => "in both directions",
                },
                scroll_detail(node),
                target_title(target),
                scroll_note(scroll, target)
            ));
        }
        if !node.safe_area.is_empty() {
            lines.push(format!(
                "- `{}` respects the safe area, {}. {}: {}.",
                node.id,
                safe_area_summary(node, bundle).trim_start_matches("safe area "),
                target_title(target),
                safe_area_note(node, target)
            ));
        }
    }
    if lines.is_empty() {
        return String::new();
    }
    let mut hidden = Vec::new();
    collect_offscreen(&bundle.tree, false, &mut hidden);
    let names = |ids: &[String]| {
        if ids.is_empty() {
            "none".to_string()
        } else {
            ids.iter()
                .map(|id| format!("`{id}`"))
                .collect::<Vec<_>>()
                .join(", ")
        }
    };
    if let Some(zero) = &bundle.offscreen_at_zero_insets {
        let device = &bundle.header.device.id;
        let first = names(&hidden);
        if zero.is_empty() {
            lines.push(format!(
                "- Off-screen at this offset on {device}, the device as designed with its safe-area insets: {first}. In a host capture, which has zero safe-area insets, nothing is off-screen, so `protodactyl compare` expects every node, including those."
            ));
        } else {
            lines.push(format!(
                "- Off-screen at this offset on {device}, the device as designed with its safe-area insets: {first}. In a host capture, which has zero safe-area insets, only these are off-screen: {}; `protodactyl compare` does not expect those and still expects every other node, including any that only the first list names.",
                names(zero)
            ));
        }
    } else if !hidden.is_empty() {
        lines.push(format!(
            "- Off-screen at this offset: {}. A lazy list does not build them, so `protodactyl compare` does not expect them.",
            names(&hidden)
        ));
    }
    lines.push(
        "- The boxes above already include the device insets. Capture runs without system UI, so `protodactyl compare` resolves the mockup with the capture's insets, zero when it has none: these APIs add nothing under host capture and the numbers still line up.".to_string(),
    );
    lines.join("\n")
}

fn collect_nodes<'a>(node: &'a ContextNode, into: &mut Vec<&'a ContextNode>) {
    into.push(node);
    for child in &node.children {
        collect_nodes(child, into);
    }
}

fn collect_offscreen(node: &ContextNode, parent_offscreen: bool, into: &mut Vec<String>) {
    if node.offscreen && !parent_offscreen {
        into.push(node.id.clone());
    }
    for child in &node.children {
        collect_offscreen(child, node.offscreen, into);
    }
}
