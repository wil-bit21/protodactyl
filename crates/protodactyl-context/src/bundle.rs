use std::collections::{BTreeMap, BTreeSet, HashMap};

use protodactyl_layout::{LayoutBox, LayoutTree, layout_screen};
use protodactyl_model::photos::index as photo_index;
use protodactyl_model::{
    Action, Align, Assets, Color, Component, DeviceProfile, Edge, ErrorCode, ImageFit, Justify,
    LayoutMode, Motion, NodeAddress, NodeKind, OverlayPosition, OverrideOp, Platform, Presence,
    Project, ProtodactylError, ResolveOptions, ResolvedEffect, ResolvedNode, ResolvedPaint,
    ResolvedScreen, Role, ScreenRef, Scroll, SizeSpec, SrcKind, State, StatusBarStyle, TextAlign,
    Transition, Trigger, classify_src, resolve_component, resolve_screen, resolve_screen_with,
    ser_num, ser_num_vec,
};
use protodactyl_text::FontSet;
use serde::Serialize;
use serde_json::{Value, json};

use crate::Result;
use crate::motion::{MotionBrief, brief, played, settled};
use crate::naming::{ExportTarget, export_name_with_modes, target_label};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextBundle {
    pub access: String,
    pub header: Header,
    pub flows: FlowsSection,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub motion: Option<MotionBrief>,
    pub tree: ContextNode,
    pub components: Vec<ComponentEntry>,
    pub tokens: Vec<ContextToken>,
    pub annotations: Vec<ContextAnnotation>,
    pub tagging: Tagging,
    pub states: Vec<StateEntry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status_bar: Option<StatusBarContext>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offscreen_at_zero_insets: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusBarContext {
    pub styles: Vec<StatusBarModeStyle>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusBarModeStyle {
    pub mode: Option<String>,
    pub style: StatusBarStyle,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Header {
    pub screen: String,
    pub name: Option<String>,
    pub state: Option<String>,
    pub mode: Option<String>,
    pub modes: Vec<String>,
    pub device: ContextDevice,
    pub states: Vec<String>,
    pub notes: Option<String>,
    pub render: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub platform_note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextDevice {
    pub id: String,
    #[serde(serialize_with = "ser_num")]
    pub width: f64,
    #[serde(serialize_with = "ser_num")]
    pub height: f64,
    #[serde(serialize_with = "ser_num")]
    pub density: f64,
    pub platform: Platform,
}

#[derive(Debug, Clone, PartialEq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct FlowsSection {
    pub incoming: Vec<IncomingFlow>,
    pub outgoing: Vec<OutgoingFlow>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IncomingFlow {
    pub from: String,
    pub on: Trigger,
    pub action: Action,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transition: Option<Transition>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OutgoingFlow {
    pub node: String,
    pub on: Trigger,
    pub action: Action,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<OverlayPosition>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transition: Option<Transition>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SizeDim {
    pub spec: String,
    #[serde(serialize_with = "ser_num")]
    pub px: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextSize {
    pub w: SizeDim,
    pub h: SizeDim,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextLayout {
    pub mode: LayoutMode,
    #[serde(serialize_with = "ser_num")]
    pub gap: f64,
    #[serde(serialize_with = "ser_num_vec")]
    pub padding: [f64; 4],
    pub align: Align,
    pub justify: Justify,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub columns: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rows: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gap_token: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub padding_tokens: Option<[Option<String>; 4]>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StyleEntry {
    pub value: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextNode {
    pub id: String,
    #[serde(rename = "type")]
    pub r#type: NodeKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<Role>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(rename = "box", serialize_with = "ser_num_vec")]
    pub bounds: [f64; 4],
    pub size: ContextSize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layout: Option<ContextLayout>,
    pub style: BTreeMap<String, StyleEntry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub src: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_note: Option<String>,
    #[serde(skip_serializing_if = "is_false")]
    pub clip: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scroll: Option<Scroll>,
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "ser_opt_pair"
    )]
    pub scroll_content: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "is_false")]
    pub offscreen: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub safe_area: Vec<Edge>,
    #[serde(skip_serializing_if = "is_zero_box", serialize_with = "ser_num_vec")]
    pub insets: [f64; 4],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub component: Option<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub variant: BTreeMap<String, Value>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub props: BTreeMap<String, Value>,
    #[serde(skip)]
    pub default_props: BTreeMap<String, Value>,
    pub tag: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub hidden: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub motion: Option<Motion>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub platform: Option<String>,
    pub children: Vec<ContextNode>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentVariant {
    pub variant: BTreeMap<String, Value>,
    pub props: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentEntry {
    pub id: String,
    pub nodes: Vec<String>,
    pub variants: Vec<ComponentVariant>,
    pub context_command: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextToken {
    pub path: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub values: BTreeMap<String, Value>,
    pub export: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextAnnotation {
    pub target: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tagging {
    pub target: String,
    pub pattern: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alternative: Option<String>,
    pub nodes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub node: String,
    pub field: String,
    pub from: Value,
    pub to: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub index: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<ContextNode>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StateEntry {
    pub name: String,
    pub changes: Vec<Change>,
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn tagging_patterns(target: ExportTarget, prefix: &str) -> (String, Option<String>) {
    match target {
        ExportTarget::Flutter => (
            format!("key: const ValueKey('{prefix}<id>')"),
            Some(format!("Semantics(identifier: '{prefix}<id>')")),
        ),
        ExportTarget::Compose => (format!("Modifier.testTag(\"{prefix}<id>\")"), None),
        ExportTarget::Rn => (format!("testID=\"{prefix}<id>\""), None),
        ExportTarget::Web => (format!("data-mock-id=\"{prefix}<id>\""), None),
    }
}

fn access_note(target: ExportTarget, modes: &[String]) -> String {
    match target {
        ExportTarget::Flutter => "Colors are fields of a ThemeExtension, not static: `final colors = Theme.of(context).extension<AppColors>()!;` then `colors.primary`. Spacing, radius, dimens and typography are static: `AppSpacing.md`, `AppTypography.body`.".to_string(),
        ExportTarget::Compose => "Colors are extension properties on `AppColors` that read `LocalAppColors.current`: write `AppColors.primary` inside a @Composable and import the property (`import protodactyl.tokens.primary`). Switch scheme with `CompositionLocalProvider(LocalAppColors provides AppColors.<mode>)`. Spacing, radius, dimens and typography are plain objects: `AppSpacing.md`, `AppTypography.body`.".to_string(),
        ExportTarget::Rn => {
            let call = if modes.len() > 1 && !is_light_dark(modes) {
                "const colors = useColors(mode);"
            } else {
                "const colors = useColors();"
            };
            format!("Colors come from a hook: `{call}` then `colors.primary`. Spacing, radius, dimens and typography are plain imports: `spacing.md`, `typography.body`.")
        }
        ExportTarget::Web => {
            let theme = if modes.len() > 1 {
                " Other modes apply through `[data-theme=\"<mode>\"]` on a parent element."
            } else {
                ""
            };
            format!("Every token is a CSS variable: `var(--color-primary)`, `var(--space-md)`. Apply typography with its class: `.type-body`.{theme}")
        }
    }
}

pub(crate) fn flutter_shadow_expression(modes: &[String], member: &str) -> String {
    match modes {
        [] => format!("AppShadows.values.{member}"),
        [only] if only == "light" => format!("AppShadows.light.{member}"),
        [_] => format!("AppShadows.values.{member}"),
        _ if is_light_dark(modes) => format!(
            "Theme.of(context).brightness == Brightness.dark ? AppShadows.dark.{member} : AppShadows.light.{member}"
        ),
        _ => format!(
            "AppShadows.<mode>.{member} (with <mode> one of {})",
            modes
                .iter()
                .map(|mode| crate::naming::identifier(mode))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

fn shadow_access_note(target: ExportTarget, modes: &[String], example: &str) -> String {
    let member = example.rsplit('.').next().unwrap_or(example);
    match target {
        ExportTarget::Flutter => format!(
            "Shadows are `List<BoxShadow>` fields of `AppShadows`, one instance per mode: `{}`, used as `BoxDecoration(boxShadow: ...)`.",
            flutter_shadow_expression(modes, member)
        ),
        ExportTarget::Compose => format!(
            "Shadows are `List<ProtodactylShadow>` extension properties on `AppShadows` that read `LocalAppShadows.current`: write `AppShadows.{member}` inside a @Composable and import the property (`import protodactyl.tokens.{member}`). Switch mode with `CompositionLocalProvider(LocalAppShadows provides AppShadows.<mode>)`."
        ),
        ExportTarget::Rn => {
            let call = if modes.len() > 1 && !is_light_dark(modes) {
                "const shadows = useShadows(mode);"
            } else {
                "const shadows = useShadows();"
            };
            format!(
                "Shadows come from a hook: `{call}` then `style={{shadows.{member}}}` (each entry is `{{ boxShadow: \"...\" }}`)."
            )
        }
        ExportTarget::Web => format!(
            "Shadows are CSS variables holding a `box-shadow` list: `box-shadow: {example};`. They change with the mode like the colors do."
        ),
    }
}

fn is_light_dark(modes: &[String]) -> bool {
    modes.len() == 2
        && modes.iter().any(|mode| mode == "light")
        && modes.iter().any(|mode| mode == "dark")
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

fn num(value: f64) -> Value {
    if value.is_finite() && value.fract() == 0.0 && value.abs() < 9_007_199_254_740_992.0 {
        Value::from(value as i64)
    } else {
        Value::from(value)
    }
}

fn normalize(value: Value) -> Value {
    match value {
        Value::Number(n) => match n.as_f64() {
            Some(f) if n.is_f64() => num(f),
            _ => Value::Number(n),
        },
        Value::Array(items) => Value::Array(items.into_iter().map(normalize).collect()),
        Value::Object(map) => {
            Value::Object(map.into_iter().map(|(k, v)| (k, normalize(v))).collect())
        }
        other => other,
    }
}

fn normalize_map(map: &BTreeMap<String, Value>) -> BTreeMap<String, Value> {
    map.iter()
        .map(|(k, v)| (k.clone(), normalize(v.clone())))
        .collect()
}

fn hex(color: &Color) -> Value {
    Value::String(color.to_hex())
}

fn stops_json(stops: &[(f64, Color)]) -> Value {
    Value::Array(
        stops
            .iter()
            .map(|(at, color)| json!({"at": num(*at), "color": hex(color)}))
            .collect(),
    )
}

fn enum_json<T: Serialize>(value: &T) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}

fn paint_json(paint: &ResolvedPaint) -> Value {
    match paint {
        ResolvedPaint::Color(color) => hex(color),
        ResolvedPaint::Linear { angle, stops } => {
            json!({"kind": "linear", "angle": num(*angle), "stops": stops_json(stops)})
        }
        ResolvedPaint::Radial { stops } => {
            json!({"kind": "radial", "stops": stops_json(stops)})
        }
        ResolvedPaint::Image { src, fit } => {
            json!({"kind": "image", "src": src, "fit": enum_json(fit)})
        }
        ResolvedPaint::Placeholder { seed, label, style } => {
            json!({"kind": "placeholder", "seed": seed, "label": label, "style": enum_json(style)})
        }
        ResolvedPaint::Photo { id, request, fit } => {
            let entry = photo_index::get(id);
            json!({
                "kind": "photo",
                "id": id,
                "request": request,
                "category": entry.map(|entry| entry.category),
                "title": entry.map(|entry| entry.title),
                "fit": enum_json(fit),
            })
        }
    }
}

fn effect_json(effect: &ResolvedEffect) -> Value {
    match effect {
        ResolvedEffect::DropShadow {
            x,
            y,
            blur,
            spread,
            color,
        } => json!({
            "kind": "dropShadow",
            "x": num(*x),
            "y": num(*y),
            "blur": num(*blur),
            "spread": num(*spread),
            "color": hex(color),
        }),
        ResolvedEffect::InnerShadow {
            x,
            y,
            blur,
            spread,
            color,
        } => json!({
            "kind": "innerShadow",
            "x": num(*x),
            "y": num(*y),
            "blur": num(*blur),
            "spread": num(*spread),
            "color": hex(color),
        }),
        ResolvedEffect::LayerBlur { radius } => {
            json!({"kind": "layerBlur", "radius": num(*radius)})
        }
        ResolvedEffect::BackgroundBlur { radius } => {
            json!({"kind": "backgroundBlur", "radius": num(*radius)})
        }
    }
}

fn style_entries(node: &ResolvedNode) -> BTreeMap<String, StyleEntry> {
    let mut style = BTreeMap::new();
    let token = |key: &str| node.tokens.get(key).cloned();
    if let Some(fill) = &node.fill {
        style.insert(
            "fill".to_string(),
            StyleEntry {
                value: paint_json(fill),
                token: token("fill"),
            },
        );
    }
    if let Some(stroke) = &node.stroke {
        style.insert(
            "stroke".to_string(),
            StyleEntry {
                value: json!({
                    "color": hex(&stroke.color),
                    "width": num(stroke.width),
                    "align": enum_json(&stroke.align),
                    "dash": stroke.dash.iter().map(|d| num(*d)).collect::<Vec<_>>(),
                }),
                token: token("stroke.color"),
            },
        );
    }
    if node.radius.iter().any(|r| *r != 0.0) {
        let uniform = node.radius.iter().all(|r| *r == node.radius[0]);
        let value = if uniform {
            num(node.radius[0])
        } else {
            Value::Array(node.radius.iter().map(|r| num(*r)).collect())
        };
        style.insert(
            "radius".to_string(),
            StyleEntry {
                value,
                token: if uniform { token("radius") } else { None },
            },
        );
    }
    if node.opacity != 1.0 {
        style.insert(
            "opacity".to_string(),
            StyleEntry {
                value: num(node.opacity),
                token: None,
            },
        );
    }
    if !node.effects.is_empty() {
        style.insert(
            "effects".to_string(),
            StyleEntry {
                value: Value::Array(
                    node.effects
                        .iter()
                        .enumerate()
                        .map(|(index, effect)| {
                            let mut json = effect_json(effect);
                            if let (Some(path), Value::Object(map)) =
                                (node.tokens.get(&format!("effects[{index}]")), &mut json)
                            {
                                map.insert("token".to_string(), Value::from(path.clone()));
                            }
                            json
                        })
                        .collect(),
                ),
                token: None,
            },
        );
    }
    if let Some(text_style) = &node.text_style {
        style.insert(
            "textStyle".to_string(),
            StyleEntry {
                value: json!({
                    "fontFamily": text_style.font_family,
                    "fontSize": num(text_style.font_size),
                    "fontWeight": text_style.font_weight,
                    "lineHeight": num(text_style.line_height),
                    "letterSpacing": num(text_style.letter_spacing),
                }),
                token: token("textStyle"),
            },
        );
    }
    if let Some(decoration) = &node.text_decoration {
        style.insert(
            "textDecoration".to_string(),
            StyleEntry {
                value: enum_json(decoration),
                token: None,
            },
        );
    }
    let placeholder_fill = matches!(
        node.fill,
        Some(ResolvedPaint::Placeholder { .. } | ResolvedPaint::Photo { .. })
    );
    if node.kind == NodeKind::Image
        && (node.fit.is_some_and(|fit| fit != ImageFit::Cover) || placeholder_fill)
    {
        style.insert(
            "fit".to_string(),
            StyleEntry {
                value: enum_json(&node.fit.unwrap_or_default()),
                token: None,
            },
        );
    }
    if node.kind == NodeKind::Text && node.text_align != TextAlign::Left {
        style.insert(
            "textAlign".to_string(),
            StyleEntry {
                value: enum_json(&node.text_align),
                token: None,
            },
        );
    }
    style
}

fn spec_name(spec: &SizeSpec) -> &'static str {
    match spec {
        SizeSpec::Px(_) => "fixed",
        SizeSpec::Hug => "hug",
        SizeSpec::Fill => "fill",
    }
}

fn size_dim(spec: &SizeSpec, measured: f64) -> SizeDim {
    SizeDim {
        spec: spec_name(spec).to_string(),
        px: round2(measured),
    }
}

fn context_layout(node: &ResolvedNode) -> Option<ContextLayout> {
    node.layout.as_ref().map(|layout| ContextLayout {
        mode: layout.mode,
        gap: layout.gap,
        padding: layout.padding,
        align: layout.align,
        justify: layout.justify,
        columns: layout.columns,
        rows: layout.rows,
        gap_token: node.tokens.get("layout.gap").cloned(),
        padding_tokens: padding_tokens(node),
    })
}

fn padding_tokens(node: &ResolvedNode) -> Option<[Option<String>; 4]> {
    let all = node.tokens.get("layout.padding");
    let sides: [Option<String>; 4] = std::array::from_fn(|i| {
        all.or_else(|| node.tokens.get(&format!("layout.padding[{i}]")))
            .cloned()
    });
    sides.iter().any(Option::is_some).then_some(sides)
}

fn is_interactive(role: Option<Role>) -> bool {
    matches!(
        role,
        Some(
            Role::Button
                | Role::Textfield
                | Role::Switch
                | Role::Checkbox
                | Role::Tab
                | Role::Link
                | Role::Listitem
        )
    )
}

fn should_tag(node: &ResolvedNode, is_root: bool, inside_instance: bool) -> bool {
    if is_root || node.component.is_some() {
        return true;
    }
    let text_or_interactive = node.kind == NodeKind::Text || is_interactive(node.role);
    if inside_instance {
        return text_or_interactive;
    }
    text_or_interactive || (node.kind == NodeKind::Frame && node.name.is_some())
}

fn default_props(project: &Project, node: &ResolvedNode) -> BTreeMap<String, Value> {
    node.component
        .as_deref()
        .and_then(|id| project.component(id).ok())
        .map(|component| {
            component
                .props
                .iter()
                .map(|(key, def)| (key.clone(), normalize(def.default.clone())))
                .collect()
        })
        .unwrap_or_default()
}

fn build_node(
    project: &Project,
    node: &ResolvedNode,
    boxes: &HashMap<&str, &LayoutBox>,
    is_root: bool,
    inside_instance: bool,
    parent_hidden: bool,
    insets: [f64; 4],
) -> ContextNode {
    let layout_box = boxes.get(node.id.as_str());
    let (x, y, w, h) = layout_box.map_or((0.0, 0.0, 0.0, 0.0), |b| (b.x, b.y, b.w, b.h));
    let child_inside = inside_instance || node.component.is_some();
    let is_instance = node.component.is_some();
    let hidden = parent_hidden || !node.visible;
    let safe_area: Vec<Edge> = node
        .layout
        .as_ref()
        .map(|layout| {
            [Edge::Top, Edge::Right, Edge::Bottom, Edge::Left]
                .into_iter()
                .zip(layout.safe_area)
                .filter_map(|(edge, on)| on.then_some(edge))
                .collect()
        })
        .unwrap_or_default();
    let bundled = bundled_icon(node);
    let extent = layout_box.and_then(|b| b.scroll.as_ref());
    let scroll = node.scroll.as_ref().map(|requested| Scroll {
        axis: requested.axis,
        x: extent.map_or(requested.x, |e| round2(e.x)),
        y: extent.map_or(requested.y, |e| round2(e.y)),
    });
    ContextNode {
        id: node.id.clone(),
        r#type: node.kind,
        role: node.role.filter(|role| *role != Role::None),
        name: node.name.clone(),
        bounds: [round2(x), round2(y), round2(w), round2(h)],
        size: ContextSize {
            w: size_dim(&node.size.w, w),
            h: size_dim(&node.size.h, h),
        },
        layout: context_layout(node),
        style: style_entries(node),
        text: node.text.clone(),
        src: node.src.clone(),
        icon: bundled.map(|entry| format!("lucide:{}", entry.name)),
        icon_note: bundled.map(|entry| {
            format!(
                "export with protodactyl icon show {} --out <path>",
                entry.name
            )
        }),
        clip: node.clip,
        offscreen: layout_box.is_some_and(|b| b.offscreen),
        scroll,
        scroll_content: extent.map(|e| [round2(e.content_w), round2(e.content_h)]),
        insets: if safe_area.is_empty() {
            [0.0; 4]
        } else {
            insets
        },
        safe_area,
        component: node.component.clone(),
        variant: if is_instance {
            normalize_map(&node.variant)
        } else {
            BTreeMap::new()
        },
        props: if is_instance {
            normalize_map(&node.props)
        } else {
            BTreeMap::new()
        },
        default_props: if is_instance {
            default_props(project, node)
        } else {
            BTreeMap::new()
        },
        tag: should_tag(node, is_root, inside_instance),
        hidden,
        motion: node.motion.map(settled),
        notes: node.notes.clone(),
        platform: node.platform.map(|form| form.key().to_string()),
        children: node
            .children
            .iter()
            .map(|child| build_node(project, child, boxes, false, child_inside, hidden, insets))
            .collect(),
    }
}

fn bundled_icon(node: &ResolvedNode) -> Option<&'static protodactyl_icons::IconEntry> {
    let src = node.src.as_deref()?;
    if classify_src(node.kind, src) != SrcKind::Icon {
        return None;
    }
    protodactyl_icons::resolve(src)
}

fn collect_tags(node: &ContextNode, into: &mut Vec<String>) {
    if node.tag {
        into.push(node.id.clone());
    }
    for child in &node.children {
        collect_tags(child, into);
    }
}

fn flatten<'a>(node: &'a ResolvedNode, into: &mut Vec<&'a ResolvedNode>) {
    into.push(node);
    for child in &node.children {
        flatten(child, into);
    }
}

fn flatten_context<'a>(node: &'a ContextNode, into: &mut Vec<&'a ContextNode>) {
    into.push(node);
    for child in &node.children {
        flatten_context(child, into);
    }
}

fn opt_string(value: &Option<String>) -> Value {
    value.clone().map_or(Value::Null, Value::String)
}

fn context_fields(node: &ContextNode) -> BTreeMap<String, Value> {
    let mut fields = BTreeMap::new();
    fields.insert("type".to_string(), enum_json(&node.r#type));
    fields.insert(
        "role".to_string(),
        node.role.map_or(Value::Null, |role| enum_json(&role)),
    );
    fields.insert("name".to_string(), opt_string(&node.name));
    fields.insert(
        "box".to_string(),
        Value::Array(node.bounds.iter().map(|v| num(*v)).collect()),
    );
    fields.insert("size.w".to_string(), enum_json(&node.size.w));
    fields.insert("size.h".to_string(), enum_json(&node.size.h));
    fields.insert(
        "layout".to_string(),
        node.layout.as_ref().map_or(Value::Null, enum_json),
    );
    for (key, entry) in &node.style {
        fields.insert(key.clone(), entry.value.clone());
        if let Some(token) = &entry.token {
            fields.insert(format!("{key}.token"), Value::String(token.clone()));
        }
    }
    fields.entry("opacity".to_string()).or_insert(num(1.0));
    fields.entry("radius".to_string()).or_insert(num(0.0));
    fields.insert("text".to_string(), opt_string(&node.text));
    fields.insert("src".to_string(), opt_string(&node.src));
    if let Some(icon) = &node.icon {
        fields.insert("icon".to_string(), Value::String(icon.clone()));
    }
    fields.insert("clip".to_string(), Value::Bool(node.clip));
    if let Some(scroll) = &node.scroll {
        fields.insert("scroll.axis".to_string(), enum_json(&scroll.axis));
        fields.insert("scroll.x".to_string(), num(scroll.x));
        fields.insert("scroll.y".to_string(), num(scroll.y));
    }
    if !node.safe_area.is_empty() {
        fields.insert("safeArea".to_string(), enum_json(&node.safe_area));
    }
    fields.insert("component".to_string(), opt_string(&node.component));
    for (key, value) in &node.variant {
        fields.insert(format!("variant.{key}"), value.clone());
    }
    for (key, value) in &node.props {
        fields.insert(format!("props.{key}"), value.clone());
    }
    fields.insert("tag".to_string(), Value::Bool(node.tag));
    fields.insert("hidden".to_string(), Value::Bool(node.hidden));
    if let Some(motion) = &node.motion {
        fields.insert("motion".to_string(), enum_json(motion));
    }
    fields.insert("notes".to_string(), opt_string(&node.notes));
    fields
}

fn locate<'a>(node: &'a ContextNode, id: &str) -> Option<(&'a ContextNode, usize)> {
    for (index, child) in node.children.iter().enumerate() {
        if child.id == id {
            return Some((node, index));
        }
        if let Some(found) = locate(child, id) {
            return Some(found);
        }
    }
    None
}

fn replacements_of(state: &State) -> Vec<(String, String)> {
    state
        .overrides
        .iter()
        .filter(|ov| ov.op == OverrideOp::Replace)
        .filter_map(|ov| {
            ov.node
                .as_ref()
                .map(|node| (ov.target.clone(), node.id.as_str().to_string()))
        })
        .collect()
}

fn diff(base: &ContextNode, other: &ContextNode, replacements: &[(String, String)]) -> Vec<Change> {
    let mut base_nodes = Vec::new();
    flatten_context(base, &mut base_nodes);
    let mut other_nodes = Vec::new();
    flatten_context(other, &mut other_nodes);
    let other_by_id: HashMap<&str, &ContextNode> =
        other_nodes.iter().map(|n| (n.id.as_str(), *n)).collect();
    let base_ids: BTreeSet<&str> = base_nodes.iter().map(|n| n.id.as_str()).collect();
    let replaced_with: HashMap<&str, &str> = replacements
        .iter()
        .filter(|(old, new)| {
            base_ids.contains(old.as_str()) && other_by_id.contains_key(new.as_str())
        })
        .map(|(old, new)| (old.as_str(), new.as_str()))
        .collect();
    let renamed_to: BTreeSet<&str> = replaced_with
        .iter()
        .filter(|(old, new)| old != new)
        .map(|(_, new)| *new)
        .collect();
    let placed = |id: &str| {
        let (parent, index) = locate(other, id)?;
        Some((parent.id.clone(), index))
    };
    let mut changes = Vec::new();
    for node in &base_nodes {
        let replacement = replaced_with.get(node.id.as_str()).copied();
        let Some(counterpart) = other_by_id.get(node.id.as_str()) else {
            if let Some(new_id) = replacement
                && let Some(new_node) = other_by_id.get(new_id)
            {
                let place = placed(new_id);
                changes.push(Change {
                    node: node.id.clone(),
                    field: "replaced".to_string(),
                    from: Value::String(node.id.clone()),
                    to: Value::String(new_id.to_string()),
                    parent: place.as_ref().map(|(parent, _)| parent.clone()),
                    index: place.map(|(_, index)| index),
                    detail: Some((*new_node).clone()),
                });
                continue;
            }
            changes.push(Change {
                node: node.id.clone(),
                field: "removed".to_string(),
                from: Value::Bool(true),
                to: Value::Null,
                parent: None,
                index: None,
                detail: None,
            });
            continue;
        };
        if replacement == Some(node.id.as_str()) {
            let place = placed(&node.id);
            changes.push(Change {
                node: node.id.clone(),
                field: "replaced".to_string(),
                from: Value::String(node.id.clone()),
                to: Value::String(node.id.clone()),
                parent: place.as_ref().map(|(parent, _)| parent.clone()),
                index: place.map(|(_, index)| index),
                detail: Some((*counterpart).clone()),
            });
        }
        let before = context_fields(node);
        let after = context_fields(counterpart);
        let keys: BTreeSet<&String> = before.keys().chain(after.keys()).collect();
        for key in keys {
            let from = before.get(key).cloned().unwrap_or(Value::Null);
            let to = after.get(key).cloned().unwrap_or(Value::Null);
            if from != to {
                changes.push(Change {
                    node: node.id.clone(),
                    field: key.clone(),
                    from,
                    to,
                    parent: None,
                    index: None,
                    detail: None,
                });
            }
        }
    }
    for node in &other_nodes {
        if base_ids.contains(node.id.as_str()) || renamed_to.contains(node.id.as_str()) {
            continue;
        }
        let place = placed(&node.id);
        let top = place
            .as_ref()
            .is_some_and(|(parent, _)| base_ids.contains(parent.as_str()));
        changes.push(Change {
            node: node.id.clone(),
            field: "added".to_string(),
            from: Value::Null,
            to: Value::Bool(true),
            parent: place.as_ref().map(|(parent, _)| parent.clone()),
            index: place.map(|(_, index)| index),
            detail: top.then(|| (*node).clone()),
        });
    }
    changes
}

fn context_device(device: &DeviceProfile) -> ContextDevice {
    ContextDevice {
        id: device.id.clone(),
        width: device.width,
        height: device.height,
        density: device.density,
        platform: device.platform,
    }
}

fn collect_token_paths(node: &ResolvedNode, into: &mut BTreeSet<String>) {
    into.extend(node.tokens.values().cloned());
    for child in &node.children {
        collect_token_paths(child, into);
    }
}

fn build_tokens(
    project: &Project,
    target: ExportTarget,
    screens: &[&ResolvedScreen],
) -> Result<Vec<ContextToken>> {
    let mut paths = BTreeSet::new();
    for screen in screens {
        collect_token_paths(&screen.root, &mut paths);
    }
    let mut tokens = Vec::new();
    for path in paths {
        let Some(token) = project.tokens.get(&path) else {
            continue;
        };
        let mut values = BTreeMap::new();
        if project.tokens.modes.is_empty() {
            values.insert(
                "default".to_string(),
                normalize(project.tokens.resolve(&path, None)?),
            );
        } else {
            for mode in &project.tokens.modes {
                values.insert(
                    mode.clone(),
                    normalize(project.tokens.resolve(&path, Some(mode))?),
                );
            }
        }
        tokens.push(ContextToken {
            export: export_name_with_modes(target, &path, token.kind, &project.tokens.modes),
            kind: token.kind.as_str().to_string(),
            path,
            values,
        });
    }
    Ok(tokens)
}

type Usage = BTreeMap<String, (Vec<String>, Vec<ComponentVariant>)>;

fn usage_of(node: &ResolvedNode, into: &mut Usage) {
    if let Some(component) = &node.component {
        let entry = into.entry(component.clone()).or_default();
        entry.0.push(node.id.clone());
        let usage = ComponentVariant {
            variant: normalize_map(&node.variant),
            props: normalize_map(&node.props),
        };
        if !entry.1.contains(&usage) {
            entry.1.push(usage);
        }
    }
    for child in &node.children {
        usage_of(child, into);
    }
}

fn context_command(id: &str, target: ExportTarget) -> String {
    format!(
        "protodactyl context --component {id} --target {}",
        target_label(target)
    )
}

fn component_entries(root: &ResolvedNode, target: ExportTarget) -> Vec<ComponentEntry> {
    let mut usage = Usage::new();
    usage_of(root, &mut usage);
    usage
        .into_iter()
        .map(|(id, (nodes, variants))| ComponentEntry {
            context_command: context_command(&id, target),
            id,
            nodes,
            variants,
        })
        .collect()
}

struct Assembly {
    header: Header,
    flows: FlowsSection,
    annotations: Vec<ContextAnnotation>,
    states: Vec<StateEntry>,
    components: Option<Vec<ComponentEntry>>,
}

fn build_tree(
    project: &Project,
    screen: &ResolvedScreen,
    fonts: &mut FontSet,
) -> Result<ContextNode> {
    let layout: LayoutTree = layout_screen(screen, fonts)?;
    let boxes: HashMap<&str, &LayoutBox> = layout
        .walk()
        .map(|layout_box| (layout_box.id.as_str(), layout_box))
        .collect();
    Ok(build_node(
        project,
        &screen.root,
        &boxes,
        true,
        false,
        false,
        screen.insets,
    ))
}

fn finish(
    project: &Project,
    target: ExportTarget,
    primary: &ResolvedScreen,
    tree: ContextNode,
    screens: &[&ResolvedScreen],
    assembly: Assembly,
) -> Result<ContextBundle> {
    let mut tagged = Vec::new();
    collect_tags(&tree, &mut tagged);
    let (pattern, alternative) = tagging_patterns(target, &project.manifest.id_tag_prefix);
    let tokens = build_tokens(project, target, screens)?;
    let mut access = access_note(target, &project.tokens.modes);
    if let Some(shadow) = tokens.iter().find(|token| token.kind == "shadow") {
        access.push(' ');
        access.push_str(&shadow_access_note(
            target,
            &project.tokens.modes,
            &shadow.export,
        ));
    }
    let motion = brief(target, &tree, &assembly.states, &assembly.flows);
    Ok(ContextBundle {
        access,
        motion,
        header: assembly.header,
        flows: assembly.flows,
        tree,
        components: assembly
            .components
            .unwrap_or_else(|| component_entries(&primary.root, target)),
        tokens,
        annotations: assembly.annotations,
        tagging: Tagging {
            target: target_label(target).to_string(),
            pattern,
            alternative,
            nodes: tagged,
        },
        states: assembly.states,
        status_bar: status_bar_context(project, primary),
        offscreen_at_zero_insets: None,
    })
}

fn status_bar_context(project: &Project, primary: &ResolvedScreen) -> Option<StatusBarContext> {
    let screen = project.screen(&primary.screen).ok()?;
    let state_set = primary
        .state
        .as_ref()
        .and_then(|state| screen.states.get(state))
        .is_some_and(|state| state.status_bar.is_some());
    if screen.status_bar.is_none() && !state_set {
        return None;
    }
    let reference = match &primary.state {
        Some(state) => format!("{}@{state}", primary.screen),
        None => primary.screen.clone(),
    };
    let reference = ScreenRef::parse(&reference).ok()?;
    let modes: Vec<Option<String>> = if project.tokens.modes.is_empty() {
        vec![None]
    } else {
        project.tokens.modes.iter().cloned().map(Some).collect()
    };
    let mut styles = Vec::new();
    for mode in modes {
        let resolved = resolve_screen(project, &reference, mode.as_deref(), None).ok()?;
        styles.push(StatusBarModeStyle {
            mode,
            style: resolved.status_bar,
        });
    }
    Some(StatusBarContext { styles })
}

fn flows_for(
    project: &Project,
    screen: &str,
    device: &DeviceProfile,
    presence: &Presence,
) -> FlowsSection {
    let mut section = FlowsSection::default();
    let mut others: BTreeMap<&str, Presence> = BTreeMap::new();
    let mut hidden = |from: &NodeAddress| {
        let path: Vec<&str> = from.path.iter().map(|part| part.as_str()).collect();
        if from.screen.as_str() == screen {
            return presence.hides(&path);
        }
        project
            .screens
            .get_key_value(from.screen.as_str())
            .is_some_and(|(name, source)| {
                others
                    .entry(name)
                    .or_insert_with(|| Presence::of(project, source, device))
                    .hides(&path)
            })
    };
    for link in &project.flows.links {
        let targets_screen = link
            .to
            .as_deref()
            .is_some_and(|to| to.split('@').next() == Some(screen));
        let leaves_screen = link.from.screen.as_str() == screen;
        if (!targets_screen && !leaves_screen) || hidden(&link.from) {
            continue;
        }
        if leaves_screen {
            section.outgoing.push(OutgoingFlow {
                node: link
                    .from
                    .path
                    .iter()
                    .map(|part| part.as_str())
                    .collect::<Vec<_>>()
                    .join("."),
                on: link.on,
                action: link.action,
                to: link.to.clone(),
                url: link.url.clone(),
                state: link.state.clone(),
                position: link.position,
                transition: played(link),
            });
        }
        if targets_screen {
            section.incoming.push(IncomingFlow {
                from: link.from.to_string(),
                on: link.on,
                action: link.action,
                transition: played(link),
            });
        }
    }
    section
}

pub fn build_context(
    project: &Project,
    sref: &ScreenRef,
    target: ExportTarget,
    mode: Option<&str>,
    assets: &dyn Assets,
) -> Result<ContextBundle> {
    let screen = project.screen(sref.screen.as_str())?;
    let resolved = resolve_screen(project, sref, mode, None)?;
    let effective_mode = resolved.mode.clone();
    let device_id = resolved.device.id.clone();
    let mut fonts = FontSet::from_project(&project.manifest, assets)?;
    let tree = build_tree(project, &resolved, &mut fonts)?;
    let mut screens = vec![&resolved];
    let stateless;
    let stateless_tree;
    let base_tree = if sref.state.is_some() {
        let base_ref = ScreenRef {
            screen: sref.screen.clone(),
            state: None,
        };
        stateless = resolve_screen(
            project,
            &base_ref,
            effective_mode.as_deref(),
            Some(&device_id),
        )?;
        stateless_tree = build_tree(project, &stateless, &mut fonts)?;
        screens.push(&stateless);
        &stateless_tree
    } else {
        &tree
    };
    let mut state_screens = Vec::new();
    let mut states = Vec::new();
    for (name, state) in &screen.states {
        let state_ref = ScreenRef::parse(&format!("{}@{name}", sref.screen.as_str()))?;
        let state_screen = resolve_screen(
            project,
            &state_ref,
            effective_mode.as_deref(),
            Some(&device_id),
        )?;
        let state_tree = build_tree(project, &state_screen, &mut fonts)?;
        states.push(StateEntry {
            name: name.clone(),
            changes: diff(base_tree, &state_tree, &replacements_of(state)),
        });
        state_screens.push(state_screen);
    }
    screens.extend(state_screens.iter());
    let presence = Presence::of(project, screen, &resolved.device);
    let assembly = Assembly {
        header: Header {
            screen: resolved.screen.clone(),
            name: screen.name.clone(),
            state: resolved.state.clone(),
            mode: effective_mode,
            modes: project.tokens.modes.clone(),
            device: context_device(&resolved.device),
            states: screen.states.keys().cloned().collect(),
            notes: screen.notes.clone(),
            render: None,
            platform_note: protodactyl_model::context_note(
                project,
                screen,
                &resolved.device,
                resolved.state.as_deref(),
            ),
        },
        flows: flows_for(project, sref.screen.as_str(), &resolved.device, &presence),
        annotations: screen
            .annotations
            .iter()
            .filter(|a| !presence.hides(&[a.target.as_str()]))
            .map(|a| ContextAnnotation {
                target: a.target.clone(),
                text: a.text.clone(),
            })
            .collect(),
        states,
        components: None,
    };
    let zero = zero_inset_offscreen(project, sref, mode, &resolved, &tree, &mut fonts)?;
    let mut bundle = finish(project, target, &resolved, tree, &screens, assembly)?;
    bundle.offscreen_at_zero_insets = zero;
    Ok(bundle)
}

fn uses_safe_area(node: &ContextNode) -> bool {
    !node.safe_area.is_empty() || node.children.iter().any(uses_safe_area)
}

fn top_offscreen(node: &ContextNode, parent_offscreen: bool, into: &mut Vec<String>) {
    if node.offscreen && !parent_offscreen {
        into.push(node.id.clone());
    }
    for child in &node.children {
        top_offscreen(child, node.offscreen, into);
    }
}

fn zero_inset_offscreen(
    project: &Project,
    sref: &ScreenRef,
    mode: Option<&str>,
    resolved: &ResolvedScreen,
    tree: &ContextNode,
    fonts: &mut FontSet,
) -> Result<Option<Vec<String>>> {
    if resolved.insets.iter().all(|v| *v == 0.0) || !uses_safe_area(tree) {
        return Ok(None);
    }
    let zero = resolve_screen_with(
        project,
        sref,
        mode,
        Some(&resolved.device.id),
        &ResolveOptions {
            insets: Some([0.0; 4]),
        },
    )?;
    let zero_tree = build_tree(project, &zero, fonts)?;
    let mut device_ids = Vec::new();
    top_offscreen(tree, false, &mut device_ids);
    let mut zero_ids = Vec::new();
    top_offscreen(&zero_tree, false, &mut zero_ids);
    Ok((device_ids != zero_ids).then_some(zero_ids))
}

fn variant_label(variant: &BTreeMap<String, Value>) -> String {
    variant
        .iter()
        .map(|(key, value)| match value {
            Value::String(s) => format!("{key}={s}"),
            other => format!("{key}={other}"),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn instance_usage(screen: &ResolvedScreen, id: &str) -> Result<ComponentVariant> {
    let mut nodes = Vec::new();
    flatten(&screen.root, &mut nodes);
    let node = nodes.into_iter().find(|n| n.id == id).ok_or_else(|| {
        ProtodactylError::new(
            ErrorCode::Internal,
            format!("component {id:?} did not resolve"),
        )
    })?;
    Ok(ComponentVariant {
        variant: normalize_map(&node.variant),
        props: normalize_map(&node.props),
    })
}

fn matching_combinations(component: &Component) -> Vec<BTreeMap<String, Value>> {
    let defaults: BTreeMap<String, Value> = component
        .variants
        .iter()
        .filter_map(|(key, values)| values.first().map(|v| (key.clone(), v.clone())))
        .collect();
    let mut combos: Vec<BTreeMap<String, Value>> = Vec::new();
    for rule in &component.variant_rules {
        let mut partial: Vec<BTreeMap<String, Value>> = vec![BTreeMap::new()];
        for (key, values) in &component.variants {
            let choices: Vec<Value> = match rule.when.get(key) {
                Some(value) => vec![value.clone()],
                None => values.clone(),
            };
            partial = partial
                .into_iter()
                .flat_map(|prefix| {
                    choices.iter().map(move |choice| {
                        let mut next = prefix.clone();
                        next.insert(key.clone(), choice.clone());
                        next
                    })
                })
                .collect();
        }
        for mut combo in partial {
            for (key, value) in &rule.when {
                combo.entry(key.clone()).or_insert_with(|| value.clone());
            }
            if combo != defaults && !combos.contains(&combo) {
                combos.push(combo);
            }
        }
    }
    combos
}

pub fn build_component_context(
    project: &Project,
    id: &str,
    target: ExportTarget,
    mode: Option<&str>,
    assets: &dyn Assets,
) -> Result<ContextBundle> {
    let component = project.component(id)?;
    let empty = BTreeMap::new();
    let base = resolve_component(project, id, &empty, &empty, mode)?;
    let mut fonts = FontSet::from_project(&project.manifest, assets)?;
    let tree = build_tree(project, &base, &mut fonts)?;
    let mut states = Vec::new();
    let mut variant_screens = Vec::new();
    let mut variants = vec![instance_usage(&base, id)?];
    for combo in matching_combinations(component) {
        let resolved = resolve_component(project, id, &combo, &empty, mode)?;
        let usage = instance_usage(&resolved, id)?;
        let resolved_tree = build_tree(project, &resolved, &mut fonts)?;
        if !variants.contains(&usage) {
            variants.push(usage);
        }
        states.push(StateEntry {
            name: variant_label(&combo),
            changes: diff(&tree, &resolved_tree, &[]),
        });
        variant_screens.push(resolved);
    }
    let assembly = Assembly {
        header: Header {
            screen: id.to_string(),
            name: None,
            state: None,
            mode: base.mode.clone(),
            modes: project.tokens.modes.clone(),
            device: context_device(&base.device),
            states: states.iter().map(|s| s.name.clone()).collect(),
            notes: None,
            render: None,
            platform_note: protodactyl_model::component_note(project, id, &base.device),
        },
        flows: FlowsSection::default(),
        annotations: Vec::new(),
        states,
        components: Some(vec![ComponentEntry {
            id: id.to_string(),
            nodes: vec![id.to_string()],
            variants,
            context_command: context_command(id, target),
        }]),
    };
    let mut screens = vec![&base];
    screens.extend(variant_screens.iter());
    finish(project, target, &base, tree, &screens, assembly)
}

fn is_zero_box(value: &[f64; 4]) -> bool {
    value.iter().all(|v| *v == 0.0)
}

fn ser_opt_pair<S: serde::Serializer>(
    value: &Option<[f64; 2]>,
    s: S,
) -> std::result::Result<S::Ok, S::Error> {
    match value {
        Some(items) => ser_num_vec(items, s),
        None => s.serialize_none(),
    }
}
