use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use serde_json::Value;

use crate::assets::{PLACEHOLDER_PREFIX, SrcKind, classify_src};
use crate::color::Color;
use crate::component::Component;
use crate::devices::DeviceProfile;
use crate::error::{ErrorCode, ProtodactylError, Result};
use crate::id::ScreenRef;
use crate::motion::Motion;
use crate::node::{
    Align, CompareOpts, Constraints, Edge, Effect, EffectEntry, Justify, LayoutMode, Node,
    NodeKind, Padding, Position, Radius, Role, Scroll, Stroke, StrokeAlign, TextAlign,
    TextDecoration, TextOverflow, TextStyleValue, Typography,
};
use crate::path::apply_set;
use crate::photos::{PHOTO_PREFIX, allocate, parse_photo_src};
use crate::platform::{self, PlatformForm};
use crate::project::Project;
use crate::schema::FileKind;
use crate::screen::{Override, OverrideOp, StatusBarStyle};
use crate::suggest::closest;
use crate::tokens::{TokenType, shadow_layers};
use crate::value::{ColorValue, Dim, ImageFit, Paint, PlaceholderStyle, SizeValue, TokenRef};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedScreen {
    pub screen: String,
    pub state: Option<String>,
    pub mode: Option<String>,
    pub device: DeviceProfile,
    pub insets: [f64; 4],
    pub status_bar: StatusBarStyle,
    pub root: ResolvedNode,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ResolveOptions {
    pub insets: Option<[f64; 4]>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedNode {
    pub id: String,
    pub kind: NodeKind,
    pub name: Option<String>,
    pub role: Option<Role>,
    pub visible: bool,
    pub opacity: f64,
    pub text: Option<String>,
    pub text_style: Option<ResolvedTypography>,
    pub text_align: TextAlign,
    pub max_lines: Option<u32>,
    pub overflow: TextOverflow,
    pub text_decoration: Option<TextDecoration>,
    pub fit: Option<ImageFit>,
    pub layout: Option<ResolvedLayout>,
    pub size: ResolvedSize,
    pub position: Option<Position>,
    pub constraints: Option<Constraints>,
    pub fill: Option<ResolvedPaint>,
    pub stroke: Option<ResolvedStroke>,
    pub radius: [f64; 4],
    pub effects: Vec<ResolvedEffect>,
    pub clip: bool,
    pub scroll: Option<Scroll>,
    pub src: Option<String>,
    pub component: Option<String>,
    pub variant: BTreeMap<String, serde_json::Value>,
    pub compare: Option<CompareOpts>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub motion: Option<Motion>,
    pub tokens: BTreeMap<String, String>,
    #[serde(skip)]
    pub props: BTreeMap<String, Value>,
    #[serde(skip)]
    pub notes: Option<String>,
    #[serde(skip)]
    pub platform: Option<PlatformForm>,
    #[serde(skip)]
    pub platform_set: Vec<String>,
    pub children: Vec<ResolvedNode>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedTypography {
    pub font_family: String,
    pub font_size: f64,
    pub font_weight: u16,
    pub line_height: f64,
    pub letter_spacing: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedLayout {
    pub mode: LayoutMode,
    pub gap: f64,
    pub padding: [f64; 4],
    pub safe_area: [bool; 4],
    pub align: Align,
    pub justify: Justify,
    pub columns: Option<u16>,
    pub rows: Option<u16>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedSize {
    pub w: SizeSpec,
    pub h: SizeSpec,
    pub min_w: Option<f64>,
    pub max_w: Option<f64>,
    pub min_h: Option<f64>,
    pub max_h: Option<f64>,
}

fn merge_size(base: Option<&crate::node::Size>, over: &crate::node::Size) -> crate::node::Size {
    let mut merged = base.cloned().unwrap_or_default();
    if over.w.is_some() {
        merged.w = over.w.clone();
    }
    if over.h.is_some() {
        merged.h = over.h.clone();
    }
    if over.min_w.is_some() {
        merged.min_w = over.min_w.clone();
    }
    if over.max_w.is_some() {
        merged.max_w = over.max_w.clone();
    }
    if over.min_h.is_some() {
        merged.min_h = over.min_h.clone();
    }
    if over.max_h.is_some() {
        merged.max_h = over.max_h.clone();
    }
    merged
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SizeSpec {
    Px(f64),
    Hug,
    Fill,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ResolvedPaint {
    Color(Color),
    Linear {
        angle: f64,
        stops: Vec<(f64, Color)>,
    },
    Radial {
        stops: Vec<(f64, Color)>,
    },
    Image {
        src: String,
        fit: ImageFit,
    },
    Placeholder {
        seed: String,
        label: Option<String>,
        style: PlaceholderStyle,
    },
    Photo {
        id: String,
        request: String,
        fit: ImageFit,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedStroke {
    pub color: Color,
    pub width: f64,
    pub align: StrokeAlign,
    pub dash: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ResolvedEffect {
    DropShadow {
        x: f64,
        y: f64,
        blur: f64,
        spread: f64,
        color: Color,
    },
    InnerShadow {
        x: f64,
        y: f64,
        blur: f64,
        spread: f64,
        color: Color,
    },
    LayerBlur {
        radius: f64,
    },
    BackgroundBlur {
        radius: f64,
    },
}

type TokenMap = BTreeMap<String, String>;

struct Resolver<'a> {
    project: &'a Project,
    mode: Option<String>,
    form: Option<PlatformForm>,
}

fn invalid(message: impl Into<String>) -> ProtodactylError {
    ProtodactylError::new(ErrorCode::InvalidValue, message)
}

fn collect_ids(node: &ResolvedNode, into: &mut BTreeSet<String>) -> Option<String> {
    if !into.insert(node.id.clone()) {
        return Some(node.id.clone());
    }
    node.children
        .iter()
        .find_map(|child| collect_ids(child, into))
}

fn ensure_unique_ids(root: &ResolvedNode) -> Result<()> {
    match collect_ids(root, &mut BTreeSet::new()) {
        Some(id) => Err(invalid(format!("duplicate node id {id:?}"))),
        None => Ok(()),
    }
}

fn join_id(prefix: &str, id: &str) -> String {
    if prefix.is_empty() {
        id.to_string()
    } else {
        format!("{prefix}.{id}")
    }
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

fn value_text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn substitute(text: &str, props: &BTreeMap<String, Value>) -> (String, bool) {
    if let Some(Value::Null) = props
        .iter()
        .find(|(name, _)| text == format!("{{props.{name}}}"))
        .map(|(_, value)| value)
    {
        return (String::new(), true);
    }
    let mut out = text.to_string();
    for (name, value) in props {
        out = out.replace(&format!("{{props.{name}}}"), &value_text(value));
    }
    (out, false)
}

fn forward_value(value: &Value, props: &BTreeMap<String, Value>) -> Value {
    match value {
        Value::String(text) => {
            if let Some((_, outer)) = props
                .iter()
                .find(|(name, _)| text == &format!("{{props.{name}}}"))
            {
                return outer.clone();
            }
            Value::String(substitute(text, props).0)
        }
        Value::Array(items) => {
            Value::Array(items.iter().map(|v| forward_value(v, props)).collect())
        }
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(k, v)| (k.clone(), forward_value(v, props)))
                .collect(),
        ),
        other => other.clone(),
    }
}

fn bind_color(color: &mut ColorValue, props: &BTreeMap<String, Value>) {
    let ColorValue::Token(token) = color else {
        return;
    };
    let bound = token
        .path()
        .strip_prefix("props.")
        .and_then(|name| props.get(name))
        .and_then(Value::as_str)
        .and_then(|text| ColorValue::try_from(text.to_string()).ok());
    if let Some(bound) = bound {
        *color = bound;
    }
}

fn substitute_props(node: &mut Node, props: &BTreeMap<String, Value>) {
    if node.r#type == NodeKind::Instance {
        for value in node.props.values_mut().chain(node.variant.values_mut()) {
            *value = forward_value(value, props);
        }
    }
    let mut hide = false;
    if let Some(text) = &node.text {
        let (out, null) = substitute(text, props);
        node.text = if null { None } else { Some(out) };
        hide |= null;
    }
    if let Some(src) = &node.src {
        let (out, null) = substitute(src, props);
        node.src = if null { None } else { Some(out) };
        hide |= null;
    }
    if let Some(stroke) = &mut node.stroke {
        bind_color(&mut stroke.color, props);
    }
    match &mut node.fill {
        Some(Paint::Color(color)) => bind_color(color, props),
        Some(Paint::Placeholder { seed, label, .. }) => {
            *seed = substitute(seed, props).0;
            if let Some(text) = label {
                *text = substitute(text, props).0;
            }
        }
        Some(Paint::Image { src, .. }) => {
            *src = substitute(src, props).0;
        }
        _ => {}
    }
    if hide {
        node.visible = Some(false);
    }
    for child in &mut node.children {
        substitute_props(child, props);
    }
}

fn find_resolved_mut<'a>(node: &'a mut ResolvedNode, id: &str) -> Option<&'a mut ResolvedNode> {
    if node.id == id {
        return Some(node);
    }
    node.children
        .iter_mut()
        .find_map(|child| find_resolved_mut(child, id))
}

fn apply_to_node(
    root: &mut Node,
    target: &str,
    set: &BTreeMap<String, Value>,
    kind: FileKind,
) -> Result<()> {
    let base: &[&str] = match kind {
        FileKind::Component => &["base"],
        _ => &["root"],
    };
    let node = root.find_mut(target).ok_or_else(|| {
        ProtodactylError::new(
            ErrorCode::NodeNotFound,
            format!("target {target:?} is not a node here"),
        )
    })?;
    *node = apply_set(&*node, kind, base, set)?;
    Ok(())
}

pub(crate) fn effective_variant(
    component: &Component,
    chosen: &BTreeMap<String, Value>,
) -> BTreeMap<String, Value> {
    let mut variant: BTreeMap<String, Value> = component
        .variants
        .iter()
        .filter_map(|(key, values)| Some((key.clone(), values.first()?.clone())))
        .collect();
    variant.extend(chosen.iter().map(|(k, v)| (k.clone(), v.clone())));
    variant
}

pub(crate) fn matching_rules(
    component: &Component,
    variant: &BTreeMap<String, Value>,
) -> Vec<usize> {
    let rules = component.variant_rules.iter().enumerate();
    rules
        .filter(|(_, rule)| rule.when.iter().all(|(k, v)| variant.get(k) == Some(v)))
        .map(|(index, _)| index)
        .collect()
}

pub(crate) fn ruled_base(component: &Component, rules: &[usize]) -> Result<Node> {
    let mut base = component.base.clone();
    for rule in rules.iter().map(|&index| &component.variant_rules[index]) {
        apply_to_node(&mut base, &rule.target, &rule.set, FileKind::Component)?;
    }
    Ok(base)
}

pub struct OverrideReplay<'a> {
    project: Option<&'a Project>,
    screen: String,
    state: String,
    removed: BTreeSet<String>,
    replaced: BTreeMap<String, String>,
}

fn invalid_override(message: String, hint: Option<String>) -> ProtodactylError {
    let error = ProtodactylError::new(ErrorCode::InvalidOverride, message);
    match hint {
        Some(hint) => error.with_hint(hint),
        None => error,
    }
}

fn kind_name(kind: NodeKind) -> String {
    serde_json::to_value(kind)
        .ok()
        .and_then(|value| value.as_str().map(str::to_string))
        .unwrap_or_default()
}

fn article(kind: NodeKind) -> &'static str {
    if matches!(kind, NodeKind::Icon | NodeKind::Image | NodeKind::Instance) {
        "an"
    } else {
        "a"
    }
}

fn fresh_id(taken: &BTreeSet<String>, id: &str) -> String {
    (2..)
        .map(|n| format!("{id}-{n}"))
        .find(|candidate| !taken.contains(candidate))
        .unwrap_or_else(|| format!("{id}-2"))
}

impl<'a> OverrideReplay<'a> {
    pub fn new(project: Option<&'a Project>, screen: &str, state: &str) -> Self {
        Self {
            project,
            screen: screen.to_string(),
            state: state.to_string(),
            removed: BTreeSet::new(),
            replaced: BTreeMap::new(),
        }
    }

    fn place(&self) -> String {
        format!("(screen {:?}, state {:?}", self.screen, self.state)
    }

    fn fail(&self, ov: &Override, message: String, hint: Option<String>) -> ProtodactylError {
        invalid_override(
            format!("{message} {}, target {:?})", self.place(), ov.target),
            hint,
        )
    }

    fn missing_target(&self, root: &Node, target: &str) -> ProtodactylError {
        if self.removed.contains(target) {
            return invalid_override(
                format!(
                    "target {target:?} was removed by an earlier override {})",
                    self.place()
                ),
                Some(format!(
                    "move this override before the one that removes {target:?}, or drop it"
                )),
            );
        }
        if let Some(new_id) = self.replaced.get(target) {
            return invalid_override(
                format!(
                    "target {target:?} was replaced by {new_id:?} in an earlier override {})",
                    self.place()
                ),
                Some(format!("target {new_id:?} instead")),
            );
        }
        if let Some(project) = self.project {
            for node in root.walk() {
                let Some(name) = node.component.as_deref() else {
                    continue;
                };
                let Some(component) = project.components.get(name) else {
                    continue;
                };
                if component.base.find(target).is_some() {
                    return invalid_override(
                        format!(
                            "target {target:?} is inside component {name:?}, used by instance {:?}; instance children are changed through props and variants, not overrides {})",
                            node.id.as_str(),
                            self.place()
                        ),
                        Some(format!(
                            "target the instance instead, for example {{\"target\": {:?}, \"set\": {{\"props.label\": \"...\"}}}}",
                            node.id.as_str()
                        )),
                    );
                }
            }
        }
        let hint = match closest(target, root.walk().map(|n| n.id.as_str())) {
            Some(id) => format!("did you mean {id:?}?"),
            None => "run `protodactyl screen show <screen>` to list the node ids".to_string(),
        };
        ProtodactylError::new(
            ErrorCode::NodeNotFound,
            format!("target {target:?} is not a node here"),
        )
        .with_hint(hint)
    }

    fn check_new_ids(
        &self,
        ov: &Override,
        taken: &mut BTreeSet<String>,
        node: &Node,
    ) -> Result<()> {
        let mut own = BTreeSet::new();
        for added in node.walk() {
            let id = added.id.as_str();
            if !own.insert(id.to_string()) {
                return Err(self.fail(
                    ov,
                    format!("{id:?} is used twice inside the node of this override"),
                    Some("give every node in the subtree its own id".to_string()),
                ));
            }
            if !taken.insert(id.to_string()) {
                let suggestion = fresh_id(taken, id);
                return Err(self.fail(
                    ov,
                    format!("{id:?} already exists in state {}", self.state),
                    Some(format!(
                        "ids are unique per screen: pick another id such as {suggestion:?}; if this came from node add, rename the node you are adding, because state {} already adds {id:?}",
                        self.state
                    )),
                ));
            }
        }
        Ok(())
    }

    pub fn apply(&mut self, root: &mut Node, ov: &Override) -> Result<()> {
        match ov.op {
            OverrideOp::Set => self.apply_set(root, ov),
            OverrideOp::Add => self.apply_add(root, ov),
            OverrideOp::Remove => self.apply_remove(root, ov),
            OverrideOp::Replace => self.apply_replace(root, ov),
        }
    }

    fn reject_extras(&self, ov: &Override, allow_set: bool, allow_node: bool) -> Result<()> {
        let op = ov.op.as_str();
        if !allow_set && !ov.set.is_empty() {
            return Err(self.fail(
                ov,
                format!("{op} cannot carry \"set\""),
                Some(
                    "\"set\" changes properties: put it in a separate override with no \"op\""
                        .to_string(),
                ),
            ));
        }
        if !allow_node && ov.node.is_some() {
            return Err(self.fail(
                ov,
                format!("{op} cannot carry \"node\""),
                Some("\"node\" is only for add and replace".to_string()),
            ));
        }
        if ov.op != OverrideOp::Add && ov.index.is_some() {
            return Err(self.fail(
                ov,
                "\"index\" is only for add".to_string(),
                Some(
                    "remove \"index\", or use \"op\": \"add\" to insert at a position".to_string(),
                ),
            ));
        }
        Ok(())
    }

    fn apply_set(&mut self, root: &mut Node, ov: &Override) -> Result<()> {
        self.reject_extras(ov, true, false)?;
        if root.find(&ov.target).is_none() {
            return Err(self.missing_target(root, &ov.target));
        }
        if ov.set.is_empty() {
            return Err(self.fail(
                ov,
                "set needs at least one property".to_string(),
                Some(
                    "for example \"set\": {\"visible\": false}; to add, remove or replace a node give \"op\": \"add\", \"remove\" or \"replace\""
                        .to_string(),
                ),
            ));
        }
        apply_to_node(root, &ov.target, &ov.set, FileKind::Screen).map_err(|e| {
            crate::path::explain_scroll_override(e, &self.screen, &self.state, &ov.target, &ov.set)
        })
    }

    fn apply_add(&mut self, root: &mut Node, ov: &Override) -> Result<()> {
        self.reject_extras(ov, false, true)?;
        let Some(node) = &ov.node else {
            return Err(self.fail(
                ov,
                "add needs \"node\"".to_string(),
                Some(
                    "give the node to add, for example \"node\": {\"id\": \"banner\", \"type\": \"rect\"}"
                        .to_string(),
                ),
            ));
        };
        let Some(parent) = root.find(&ov.target) else {
            return Err(self.missing_target(root, &ov.target));
        };
        if matches!(
            parent.r#type,
            NodeKind::Text
                | NodeKind::Icon
                | NodeKind::Image
                | NodeKind::Vector
                | NodeKind::Instance
        ) {
            return Err(self.fail(
                ov,
                format!(
                    "{:?} is {} {} and cannot have children",
                    ov.target,
                    article(parent.r#type),
                    kind_name(parent.r#type)
                ),
                Some("use a frame or group as the \"target\" of an add".to_string()),
            ));
        }
        let count = parent.children.len();
        if let Some(index) = ov.index
            && index > count
        {
            return Err(self.fail(
                ov,
                format!(
                    "index {index} is past the end of {:?}, which has {count} children at this point",
                    ov.target
                ),
                Some(format!(
                    "use an index from 0 to {count}, or leave \"index\" out to append"
                )),
            ));
        }
        let mut taken: BTreeSet<String> = root.walk().map(|n| n.id.as_str().to_string()).collect();
        self.check_new_ids(ov, &mut taken, node)?;
        let parent = root.find_mut(&ov.target).ok_or_else(|| {
            ProtodactylError::new(ErrorCode::Internal, "override parent vanished")
        })?;
        parent
            .children
            .insert(ov.index.unwrap_or(count), node.clone());
        for added in node.walk() {
            self.removed.remove(added.id.as_str());
            self.replaced.remove(added.id.as_str());
        }
        Ok(())
    }

    fn apply_remove(&mut self, root: &mut Node, ov: &Override) -> Result<()> {
        self.reject_extras(ov, false, false)?;
        let Some(found) = root.find(&ov.target) else {
            return Err(self.missing_target(root, &ov.target));
        };
        if root.id.as_str() == ov.target {
            return Err(self.fail(
                ov,
                "the root node cannot be removed".to_string(),
                Some(
                    "remove the root's children one by one, or use \"set\" to hide or restyle the root"
                        .to_string(),
                ),
            ));
        }
        let gone: Vec<String> = found.walk().map(|n| n.id.as_str().to_string()).collect();
        let parent = root.find_parent_mut(&ov.target).ok_or_else(|| {
            ProtodactylError::new(ErrorCode::Internal, "override parent vanished")
        })?;
        parent.children.retain(|c| c.id.as_str() != ov.target);
        self.removed.extend(gone);
        Ok(())
    }

    fn apply_replace(&mut self, root: &mut Node, ov: &Override) -> Result<()> {
        self.reject_extras(ov, false, true)?;
        let Some(node) = &ov.node else {
            return Err(self.fail(
                ov,
                "replace needs \"node\"".to_string(),
                Some(
                    "give the node that takes its place, for example \"node\": {\"id\": \"hero\", \"type\": \"image\"}"
                        .to_string(),
                ),
            ));
        };
        let Some(old) = root.find(&ov.target) else {
            return Err(self.missing_target(root, &ov.target));
        };
        if root.id.as_str() == ov.target {
            return Err(self.fail(
                ov,
                "the root node cannot be replaced".to_string(),
                Some(
                    "replace or remove the root's children, or use \"set\" to restyle the root"
                        .to_string(),
                ),
            ));
        }
        let old_ids: Vec<String> = old.walk().map(|n| n.id.as_str().to_string()).collect();
        let mut taken: BTreeSet<String> = root.walk().map(|n| n.id.as_str().to_string()).collect();
        for id in &old_ids {
            taken.remove(id);
        }
        self.check_new_ids(ov, &mut taken, node)?;
        let parent = root.find_parent_mut(&ov.target).ok_or_else(|| {
            ProtodactylError::new(ErrorCode::Internal, "override parent vanished")
        })?;
        let position = parent
            .children
            .iter()
            .position(|c| c.id.as_str() == ov.target)
            .ok_or_else(|| {
                ProtodactylError::new(ErrorCode::Internal, "override target vanished")
            })?;
        parent.children[position] = node.clone();
        let new_ids: BTreeSet<&str> = node.walk().map(|n| n.id.as_str()).collect();
        for id in &old_ids {
            if new_ids.contains(id.as_str()) {
                continue;
            }
            if *id == ov.target {
                self.replaced
                    .insert(id.clone(), node.id.as_str().to_string());
            } else {
                self.removed.insert(id.clone());
            }
        }
        for added in node.walk() {
            self.removed.remove(added.id.as_str());
            self.replaced.remove(added.id.as_str());
        }
        Ok(())
    }
}

pub fn apply_override(root: &mut Node, ov: &Override) -> Result<()> {
    OverrideReplay::new(None, "", "").apply(root, ov)
}

pub fn resolve_screen(
    project: &Project,
    sref: &ScreenRef,
    mode: Option<&str>,
    device: Option<&str>,
) -> Result<ResolvedScreen> {
    resolve_screen_with(project, sref, mode, device, &ResolveOptions::default())
}

fn photo_request(src: &str) -> bool {
    src.starts_with(PHOTO_PREFIX)
}

fn photo_src(node: &ResolvedNode) -> Option<&str> {
    node.src
        .as_deref()
        .filter(|src| node.kind == NodeKind::Image && photo_request(src))
}

fn photo_fill_src(node: &ResolvedNode) -> Option<&str> {
    if node.kind == NodeKind::Image && node.src.is_some() {
        return None;
    }
    match &node.fill {
        Some(ResolvedPaint::Image { src, .. }) if photo_request(src) => Some(src),
        _ => None,
    }
}

fn fill_key(node: &ResolvedNode) -> String {
    format!("{}#fill", node.id)
}

fn has_photo_request(node: &ResolvedNode) -> bool {
    photo_src(node).is_some()
        || photo_fill_src(node).is_some()
        || node.children.iter().any(has_photo_request)
}

fn photo_requests(node: &ResolvedNode, out: &mut BTreeMap<String, String>) {
    if let Some(src) = photo_src(node) {
        out.insert(node.id.clone(), src.to_string());
    }
    if let Some(src) = photo_fill_src(node) {
        out.insert(fill_key(node), src.to_string());
    }
    for child in &node.children {
        photo_requests(child, out);
    }
}

fn override_rank(overrides: &[Override], id: &str) -> usize {
    let within =
        |root: &str| id == root || id.strip_prefix(root).is_some_and(|r| r.starts_with('.'));
    overrides
        .iter()
        .position(|ov| match (&ov.op, &ov.node) {
            (OverrideOp::Add | OverrideOp::Replace, Some(node)) => {
                node.walk().any(|n| within(n.id.as_str()))
            }
            _ => within(&ov.target),
        })
        .unwrap_or(usize::MAX)
}

fn collect_changed(
    node: &mut ResolvedNode,
    base: &BTreeMap<String, String>,
    out: &mut Vec<ResolvedNode>,
) {
    let differs = |key: &str, src: &str| base.get(key).map(String::as_str) != Some(src);
    let src_changed = photo_src(node).is_some_and(|src| differs(&node.id, src));
    let fill_changed = photo_fill_src(node).is_some_and(|src| differs(&fill_key(node), src));
    if src_changed || fill_changed {
        let children = std::mem::take(&mut node.children);
        let mut copy = node.clone();
        node.children = children;
        if !src_changed {
            copy.src = None;
        }
        if !fill_changed {
            copy.fill = None;
        }
        out.push(copy);
    }
    for child in &mut node.children {
        collect_changed(child, base, out);
    }
}

fn apply_photos(node: &mut ResolvedNode, map: &BTreeMap<String, String>) {
    if let Some(src) = photo_src(node)
        && let Some(id) = map.get(&node.id)
    {
        node.fill = Some(ResolvedPaint::Photo {
            id: id.clone(),
            request: src.to_string(),
            fit: node.fit.unwrap_or_default(),
        });
    } else if let Some(src) = photo_fill_src(node)
        && let Some(id) = map.get(&fill_key(node))
        && let Some(ResolvedPaint::Image { fit, .. }) = &node.fill
    {
        node.fill = Some(ResolvedPaint::Photo {
            id: id.clone(),
            request: src.to_string(),
            fit: *fit,
        });
    }
    for child in &mut node.children {
        apply_photos(child, map);
    }
}

fn assign_photos(root: &mut ResolvedNode, base: Option<(&ResolvedNode, &[Override])>) {
    if !has_photo_request(root) {
        return;
    }
    let index = protodactyl_photos::all();
    let map = match base {
        None => allocate(index, root, &[]),
        Some((base, overrides)) => {
            let mut before = BTreeMap::new();
            photo_requests(base, &mut before);
            let mut changed = Vec::new();
            collect_changed(root, &before, &mut changed);
            let mut order: Vec<usize> = (0..changed.len()).collect();
            order.sort_by_key(|&at| (override_rank(overrides, &changed[at].id), at));
            let added: Vec<&ResolvedNode> = order.iter().map(|&at| &changed[at]).collect();
            let mut map = allocate(index, base, &added);
            for node in &changed {
                if photo_src(node).is_some_and(|src| parse_photo_src(index, src).is_err()) {
                    map.remove(&node.id);
                }
                if photo_fill_src(node).is_some_and(|src| parse_photo_src(index, src).is_err()) {
                    map.remove(&fill_key(node));
                }
            }
            map
        }
    };
    apply_photos(root, &map);
}

pub fn resolve_screen_with(
    project: &Project,
    sref: &ScreenRef,
    mode: Option<&str>,
    device: Option<&str>,
    opts: &ResolveOptions,
) -> Result<ResolvedScreen> {
    let mut resolved = resolve_unallocated(project, sref, mode, device, opts, false)?;
    if !has_photo_request(&resolved.root) {
        return Ok(resolved);
    }
    let overrides = sref
        .state
        .as_ref()
        .and_then(|state| {
            project
                .screen(sref.screen.as_str())
                .ok()?
                .states
                .get(state.as_str())
        })
        .map(|state| state.overrides.as_slice());
    let neutral = project
        .screen(sref.screen.as_str())
        .is_ok_and(|screen| platform::uses_platform_fields(project, screen));
    match overrides {
        Some(overrides) => {
            let base_ref = ScreenRef {
                screen: sref.screen.clone(),
                state: None,
            };
            let base = resolve_unallocated(project, &base_ref, mode, device, opts, neutral)?;
            assign_photos(&mut resolved.root, Some((&base.root, overrides)));
        }
        None if neutral => {
            let base_ref = ScreenRef {
                screen: sref.screen.clone(),
                state: None,
            };
            let base = resolve_unallocated(project, &base_ref, mode, device, opts, true)?;
            assign_photos(&mut resolved.root, Some((&base.root, &[])));
        }
        None => assign_photos(&mut resolved.root, None),
    }
    Ok(resolved)
}

pub(crate) fn resolve_unallocated(
    project: &Project,
    sref: &ScreenRef,
    mode: Option<&str>,
    device: Option<&str>,
    opts: &ResolveOptions,
    neutral: bool,
) -> Result<ResolvedScreen> {
    let screen = project.screen(sref.screen.as_str())?;
    let mode = mode
        .map(str::to_string)
        .or_else(|| screen.mode.clone())
        .or_else(|| project.tokens.modes.first().cloned());
    let device_id = device
        .map(str::to_string)
        .or_else(|| screen.device.clone())
        .unwrap_or_else(|| project.manifest.default_device.clone());
    let device = project.manifest.device(&device_id).ok_or_else(|| {
        ProtodactylError::new(
            ErrorCode::DeviceNotFound,
            format!("device {device_id:?} not found"),
        )
    })?;
    let form = (!neutral).then(|| PlatformForm::of(device.platform));
    let mut root = screen.root.clone();
    platform::apply_form(&mut root, form, FileKind::Screen)?;
    let mut status_bar = screen.status_bar.clone();
    if let Some(state_id) = &sref.state {
        let state = screen.states.get(state_id.as_str()).ok_or_else(|| {
            let names: Vec<&str> = screen.states.keys().map(String::as_str).collect();
            ProtodactylError::new(
                ErrorCode::StateNotFound,
                format!(
                    "state {:?} not found on screen {:?}",
                    state_id.as_str(),
                    screen.id.as_str()
                ),
            )
            .with_hint(if names.is_empty() {
                "this screen has no states".to_string()
            } else {
                format!("existing states: {}", names.join(", "))
            })
        })?;
        if state.status_bar.is_some() {
            status_bar = state.status_bar.clone();
        }
        let mut replay = OverrideReplay::new(Some(project), screen.id.as_str(), state_id.as_str());
        for ov in &state.overrides {
            replay.apply(&mut root, &*platform::prepare_override(ov, form)?)?;
            platform::forget_overridden(&mut root, ov, form);
        }
    }
    platform::filter_form(&mut root, form);
    let resolver = Resolver {
        project,
        mode: mode.clone(),
        form,
    };
    let mut root = resolver.node(
        &root,
        root.id.as_str().to_string(),
        "",
        &mut Vec::new(),
        true,
    )?;
    let insets = opts.insets.unwrap_or(device.safe_area);
    crate::top_inset::reserve_top_once(&mut root, insets[0]);
    ensure_unique_ids(&root)?;
    let status_bar = status_bar
        .map(|setting| setting.style_for(mode.as_deref()))
        .unwrap_or_default();
    Ok(ResolvedScreen {
        screen: screen.id.as_str().to_string(),
        state: sref.state.as_ref().map(|s| s.as_str().to_string()),
        mode,
        device,
        insets,
        status_bar,
        root,
    })
}

pub(crate) fn component_tree(
    project: &Project,
    id: &str,
    variant: &BTreeMap<String, Value>,
    props: &BTreeMap<String, Value>,
    mode: Option<String>,
    form: PlatformForm,
) -> Result<ResolvedNode> {
    let component = project.component(id)?;
    let wrapper: Node = serde_json::from_value(serde_json::json!({
        "id": "root",
        "type": "frame",
        "size": { "w": "hug", "h": "hug" },
        "children": [{
            "id": component.id.as_str(),
            "type": "instance",
            "component": component.id.as_str(),
            "variant": variant,
            "props": props,
        }],
    }))
    .map_err(|e| invalid(e.to_string()))?;
    let resolver = Resolver {
        project,
        mode,
        form: Some(form),
    };
    let root = resolver.node(&wrapper, "root".to_string(), "", &mut Vec::new(), false)?;
    ensure_unique_ids(&root)?;
    Ok(root)
}

pub fn resolve_component(
    project: &Project,
    id: &str,
    variant: &BTreeMap<String, Value>,
    props: &BTreeMap<String, Value>,
    mode: Option<&str>,
) -> Result<ResolvedScreen> {
    let component = project.component(id)?;
    let mode = mode
        .map(str::to_string)
        .or_else(|| project.tokens.modes.first().cloned());
    let device_id = project.manifest.default_device.clone();
    let device = project.manifest.device(&device_id).ok_or_else(|| {
        ProtodactylError::new(
            ErrorCode::DeviceNotFound,
            format!("device {device_id:?} not found"),
        )
    })?;
    let form = PlatformForm::of(device.platform);
    let mut root = component_tree(project, id, variant, props, mode.clone(), form)?;
    crate::top_inset::reserve_top_once(&mut root, device.safe_area[0]);
    assign_photos(&mut root, None);
    let insets = device.safe_area;
    Ok(ResolvedScreen {
        screen: component.id.as_str().to_string(),
        state: None,
        mode,
        device,
        insets,
        status_bar: StatusBarStyle::Auto,
        root,
    })
}

impl Resolver<'_> {
    fn node(
        &self,
        node: &Node,
        full_id: String,
        prefix: &str,
        stack: &mut Vec<String>,
        screen_root: bool,
    ) -> Result<ResolvedNode> {
        if node.r#type == NodeKind::Instance {
            return self.instance(node, full_id, stack, screen_root);
        }
        let mut resolved = self.plain(node, full_id, screen_root)?;
        for child in &node.children {
            let child_id = join_id(prefix, child.id.as_str());
            resolved
                .children
                .push(self.node(child, child_id, prefix, stack, false)?);
        }
        Ok(resolved)
    }

    fn instance(
        &self,
        node: &Node,
        full_id: String,
        stack: &mut Vec<String>,
        screen_root: bool,
    ) -> Result<ResolvedNode> {
        let component_id = node
            .component
            .as_deref()
            .ok_or_else(|| invalid(format!("instance {:?} has no component", node.id.as_str())))?;
        let component = self.project.component(component_id)?;
        if stack.iter().any(|c| c == component_id) {
            let chain: Vec<&str> = stack
                .iter()
                .map(String::as_str)
                .chain([component_id])
                .collect();
            return Err(invalid(format!("component cycle: {}", chain.join(" -> "))));
        }
        stack.push(component_id.to_string());
        let result = self.expand(node, component, full_id, stack, screen_root);
        stack.pop();
        result
    }

    fn expand(
        &self,
        node: &Node,
        component: &Component,
        full_id: String,
        stack: &mut Vec<String>,
        screen_root: bool,
    ) -> Result<ResolvedNode> {
        let variant = effective_variant(component, &node.variant);
        let rules = matching_rules(component, &variant);
        let mut base = ruled_base(component, &rules)?;
        let mut props: BTreeMap<String, Value> = component
            .props
            .iter()
            .map(|(name, def)| (name.clone(), def.default.clone()))
            .collect();
        for (name, value) in &node.props {
            props.insert(name.clone(), value.clone());
        }
        platform::prepare_base(&mut base, node, self.form)?;
        substitute_props(&mut base, &props);
        if node.name.is_some() {
            base.name = node.name.clone();
        }
        if let Some(over) = node.size.as_ref() {
            base.size = Some(merge_size(base.size.as_ref(), over));
        }
        if node.position.is_some() {
            base.position = node.position.clone();
        }
        if node.constraints.is_some() {
            base.constraints = node.constraints.clone();
        }
        if node.visible.is_some() {
            base.visible = node.visible;
        }
        if node.opacity.is_some() {
            base.opacity = node.opacity;
        }
        if let Some(over) = node.motion {
            base.motion = Some(over.over(base.motion.unwrap_or_default()));
        }
        if node.fill.is_some() {
            base.fill = node.fill.clone();
        }
        if node.stroke.is_some() {
            base.stroke = node.stroke.clone();
        }
        if node.radius.is_some() {
            base.radius = node.radius.clone();
        }
        if !node.effects.is_empty() {
            base.effects = node.effects.clone();
        }
        if node.role.is_some() {
            base.role = node.role;
        }
        if node.notes.is_some() {
            base.notes = node.notes.clone();
        }
        let mut resolved = self.node(&base, full_id.clone(), &full_id, stack, screen_root)?;
        resolved.component = Some(component.id.as_str().to_string());
        resolved.variant = variant;
        resolved.props = props;
        for child in &node.children {
            let slot = child
                .slot
                .as_deref()
                .or_else(|| component.slots.first().map(String::as_str))
                .ok_or_else(|| {
                    invalid(format!(
                        "component {:?} has no slot for child {:?}",
                        component.id.as_str(),
                        child.id.as_str()
                    ))
                })?;
            let slot_id = if slot == base.id.as_str() {
                full_id.clone()
            } else {
                join_id(&full_id, slot)
            };
            let child_id = join_id(&full_id, child.id.as_str());
            let child_resolved = self.node(child, child_id, &full_id, stack, false)?;
            let mut existing = BTreeSet::new();
            collect_ids(&resolved, &mut existing);
            if let Some(id) = collect_ids(&child_resolved, &mut existing) {
                return Err(invalid(format!(
                    "duplicate node id {id:?}: slot child {:?} of instance {full_id:?} collides with a node in component {:?}",
                    child.id.as_str(),
                    component.id.as_str()
                )));
            }
            let target = find_resolved_mut(&mut resolved, &slot_id)
                .ok_or_else(|| self.missing_slot(component, &rules, &full_id, slot))?;
            target.children.push(child_resolved);
        }
        Ok(resolved)
    }

    fn missing_slot(
        &self,
        component: &Component,
        rules: &[usize],
        instance: &str,
        slot: &str,
    ) -> ProtodactylError {
        let name = component.id.as_str();
        let only = ruled_base(component, rules)
            .ok()
            .and_then(|base| platform::restriction_at(&base, slot))
            .filter(|only| self.form.is_some_and(|form| form != *only));
        match only {
            Some(only) => invalid(format!(
                "instance {instance:?} fills slot {slot:?} of component {name:?}, which exists only on {}",
                only.label()
            ))
            .with_hint(format!(
                "write \"platform\": \"{}\" on the children in that slot, or give the component a slot node that exists on both platforms",
                only.key()
            )),
            None => invalid(format!("slot {slot:?} is not a node in component {name:?}")),
        }
    }

    fn token_value(&self, token: &TokenRef) -> Result<Value> {
        self.project
            .tokens
            .resolve(token.path(), self.mode.as_deref())
    }

    fn dim(&self, dim: &Dim, key: &str, tokens: &mut TokenMap) -> Result<f64> {
        match dim {
            Dim::Px(v) => Ok(*v),
            Dim::Token(token) => {
                let value = self.token_value(token)?;
                tokens.insert(key.to_string(), token.path().to_string());
                value
                    .as_f64()
                    .ok_or_else(|| invalid(format!("token {:?} is not a number", token.path())))
            }
        }
    }

    fn color(&self, color: &ColorValue, key: &str, tokens: &mut TokenMap) -> Result<Color> {
        match color {
            ColorValue::Hex(c) => Ok(*c),
            ColorValue::Token(token) => {
                let value = self.token_value(token)?;
                tokens.insert(key.to_string(), token.path().to_string());
                if self
                    .project
                    .tokens
                    .get(token.path())
                    .is_some_and(|t| t.kind == TokenType::Shadow)
                {
                    return Err(invalid(format!(
                        "token {:?} is a shadow token, not a color",
                        token.path()
                    ))
                    .with_hint("shadow tokens go in \"effects\", for example \"effects\": [\"{elevation.md}\"]"));
                }
                let hex = value
                    .as_str()
                    .ok_or_else(|| invalid(format!("token {:?} is not a color", token.path())))?;
                Color::parse_hex(hex)
            }
        }
    }

    fn paint(&self, paint: &Paint, tokens: &mut TokenMap) -> Result<ResolvedPaint> {
        Ok(match paint {
            Paint::Color(c) => ResolvedPaint::Color(self.color(c, "fill", tokens)?),
            Paint::Linear { angle, stops } => ResolvedPaint::Linear {
                angle: *angle,
                stops: self.stops(stops, tokens)?,
            },
            Paint::Radial { stops } => ResolvedPaint::Radial {
                stops: self.stops(stops, tokens)?,
            },
            Paint::Image { src, .. }
                if classify_src(NodeKind::Image, src) == SrcKind::Placeholder =>
            {
                ResolvedPaint::Placeholder {
                    seed: src[PLACEHOLDER_PREFIX.len()..].to_string(),
                    label: None,
                    style: PlaceholderStyle::Photo,
                }
            }
            Paint::Image { src, fit } => ResolvedPaint::Image {
                src: src.clone(),
                fit: *fit,
            },
            Paint::Placeholder { seed, label, style } => ResolvedPaint::Placeholder {
                seed: seed.clone(),
                label: label.clone(),
                style: *style,
            },
        })
    }

    fn stops(
        &self,
        stops: &[crate::value::GradientStop],
        tokens: &mut TokenMap,
    ) -> Result<Vec<(f64, Color)>> {
        stops
            .iter()
            .enumerate()
            .map(|(i, stop)| {
                Ok((
                    stop.at,
                    self.color(&stop.color, &format!("fill.stops[{i}]"), tokens)?,
                ))
            })
            .collect()
    }

    fn stroke(&self, stroke: &Stroke, tokens: &mut TokenMap) -> Result<ResolvedStroke> {
        Ok(ResolvedStroke {
            color: self.color(&stroke.color, "stroke.color", tokens)?,
            width: stroke.width,
            align: stroke.align,
            dash: stroke.dash.clone(),
        })
    }

    fn expand_shadow(
        &self,
        node_id: &str,
        entry_index: usize,
        reference: &TokenRef,
        effects: &mut Vec<ResolvedEffect>,
        tokens: &mut TokenMap,
    ) -> Result<()> {
        let path = reference.path();
        let Some(token) = self.project.tokens.get(path) else {
            let mut error = ProtodactylError::new(
                ErrorCode::TokenNotFound,
                format!(
                    "node {node_id:?}: effects[{entry_index}] refers to \"{{{path}}}\", which does not exist"
                ),
            );
            if let Some(near) = closest(
                path,
                self.project
                    .tokens
                    .entries()
                    .iter()
                    .filter(|(_, t)| t.kind == TokenType::Shadow)
                    .map(|(p, _)| p.as_str()),
            ) {
                error = error.with_hint(format!("did you mean \"{{{near}}}\"?"));
            }
            return Err(error);
        };
        if token.kind != TokenType::Shadow {
            return Err(invalid(format!(
                "node {node_id:?}: effects[{entry_index}] refers to \"{{{path}}}\", which is a {} token, not a shadow",
                token.kind.as_str()
            ))
            .with_hint("effects take shadow tokens such as \"{elevation.md}\"; use a color token as the color of a shadow, or in fill and stroke"));
        }
        let value = self.token_value(reference)?;
        let layers = shadow_layers(&value).map_err(|mut error| {
            error.message = format!("token {path:?}: {}", error.message);
            error
        })?;
        for layer in layers {
            let index = effects.len();
            let color = self.color(&layer.color, &format!("effects[{index}].color"), tokens)?;
            let (x, y, blur, spread) = (layer.offset_x, layer.offset_y, layer.blur, layer.spread);
            effects.push(if layer.inset {
                ResolvedEffect::InnerShadow {
                    x,
                    y,
                    blur,
                    spread,
                    color,
                }
            } else {
                ResolvedEffect::DropShadow {
                    x,
                    y,
                    blur,
                    spread,
                    color,
                }
            });
            tokens.insert(format!("effects[{index}]"), path.to_string());
        }
        Ok(())
    }

    fn effect(
        &self,
        index: usize,
        effect: &Effect,
        tokens: &mut TokenMap,
    ) -> Result<ResolvedEffect> {
        let key = format!("effects[{index}].color");
        Ok(match effect {
            Effect::DropShadow {
                x,
                y,
                blur,
                spread,
                color,
            } => ResolvedEffect::DropShadow {
                x: *x,
                y: *y,
                blur: *blur,
                spread: *spread,
                color: self.color(color, &key, tokens)?,
            },
            Effect::InnerShadow {
                x,
                y,
                blur,
                spread,
                color,
            } => ResolvedEffect::InnerShadow {
                x: *x,
                y: *y,
                blur: *blur,
                spread: *spread,
                color: self.color(color, &key, tokens)?,
            },
            Effect::LayerBlur { radius } => ResolvedEffect::LayerBlur { radius: *radius },
            Effect::BackgroundBlur { radius } => ResolvedEffect::BackgroundBlur { radius: *radius },
        })
    }

    fn radius(&self, radius: &Radius, tokens: &mut TokenMap) -> Result<[f64; 4]> {
        match radius {
            Radius::All(d) => Ok([self.dim(d, "radius", tokens)?; 4]),
            Radius::Corners(corners) => {
                let mut out = [0.0; 4];
                for (i, d) in corners.iter().enumerate() {
                    out[i] = self.dim(d, &format!("radius[{i}]"), tokens)?;
                }
                Ok(out)
            }
        }
    }

    fn size_spec(
        &self,
        value: Option<&SizeValue>,
        key: &str,
        fallback: SizeSpec,
        tokens: &mut TokenMap,
    ) -> Result<SizeSpec> {
        Ok(match value {
            None => fallback,
            Some(SizeValue::Px(v)) => SizeSpec::Px(*v),
            Some(SizeValue::Hug) => SizeSpec::Hug,
            Some(SizeValue::Fill) => SizeSpec::Fill,
            Some(SizeValue::Token(t)) => {
                SizeSpec::Px(self.dim(&Dim::Token(t.clone()), key, tokens)?)
            }
        })
    }

    fn size(&self, node: &Node, screen_root: bool, tokens: &mut TokenMap) -> Result<ResolvedSize> {
        let fallback = if screen_root {
            SizeSpec::Fill
        } else {
            SizeSpec::Hug
        };
        let size = node.size.clone().unwrap_or_default();
        let opt = |dim: &Option<Dim>, key: &str, tokens: &mut TokenMap| -> Result<Option<f64>> {
            dim.as_ref().map(|d| self.dim(d, key, tokens)).transpose()
        };
        Ok(ResolvedSize {
            w: self.size_spec(size.w.as_ref(), "size.w", fallback.clone(), tokens)?,
            h: self.size_spec(size.h.as_ref(), "size.h", fallback, tokens)?,
            min_w: opt(&size.min_w, "size.minW", tokens)?,
            max_w: opt(&size.max_w, "size.maxW", tokens)?,
            min_h: opt(&size.min_h, "size.minH", tokens)?,
            max_h: opt(&size.max_h, "size.maxH", tokens)?,
        })
    }

    fn layout(&self, node: &Node, tokens: &mut TokenMap) -> Result<Option<ResolvedLayout>> {
        let Some(layout) = &node.layout else {
            return Ok(None);
        };
        let gap = match &layout.gap {
            Some(d) => self.dim(d, "layout.gap", tokens)?,
            None => 0.0,
        };
        let padding = match &layout.padding {
            None => [0.0; 4],
            Some(Padding::All(d)) => [self.dim(d, "layout.padding", tokens)?; 4],
            Some(Padding::Sides(sides)) => {
                let mut out = [0.0; 4];
                for (i, d) in sides.iter().enumerate() {
                    out[i] = self.dim(d, &format!("layout.padding[{i}]"), tokens)?;
                }
                out
            }
        };
        Ok(Some(ResolvedLayout {
            mode: layout.mode,
            gap,
            padding,
            safe_area: [
                node.safe_area.contains(&Edge::Top),
                node.safe_area.contains(&Edge::Right),
                node.safe_area.contains(&Edge::Bottom),
                node.safe_area.contains(&Edge::Left),
            ],
            align: layout.align.unwrap_or(Align::Start),
            justify: layout.justify.unwrap_or(Justify::Start),
            columns: layout.columns,
            rows: layout.rows,
        }))
    }

    fn typography(&self, node: &Node, tokens: &mut TokenMap) -> Result<Option<ResolvedTypography>> {
        let typography = match &node.style {
            Some(TextStyleValue::Token(token)) => {
                let value = self.token_value(token)?;
                tokens.insert("textStyle".to_string(), token.path().to_string());
                serde_json::from_value::<Typography>(value).map_err(|e| {
                    invalid(format!("token {:?} is not a typography: {e}", token.path()))
                })?
            }
            Some(TextStyleValue::Inline(t)) => t.clone(),
            None if node.r#type == NodeKind::Text => Typography::default(),
            None => return Ok(None),
        };
        let font_size = typography.font_size.unwrap_or(16.0);
        Ok(Some(ResolvedTypography {
            font_family: typography
                .font_family
                .unwrap_or_else(|| "Inter".to_string()),
            font_size,
            font_weight: typography.font_weight.unwrap_or(400),
            line_height: typography
                .line_height
                .unwrap_or_else(|| round2(font_size * 1.2)),
            letter_spacing: typography.letter_spacing.unwrap_or(0.0),
        }))
    }

    fn plain(&self, node: &Node, full_id: String, screen_root: bool) -> Result<ResolvedNode> {
        let mut tokens = TokenMap::new();
        let mut fill = match &node.fill {
            Some(paint) => Some(self.paint(paint, &mut tokens)?),
            None => None,
        };
        if node.r#type == NodeKind::Image
            && let Some(src) = node.src.as_deref()
            && classify_src(NodeKind::Image, src) == SrcKind::Placeholder
        {
            fill = Some(ResolvedPaint::Placeholder {
                seed: src[PLACEHOLDER_PREFIX.len()..].to_string(),
                label: None,
                style: PlaceholderStyle::Photo,
            });
        }
        let stroke = match &node.stroke {
            Some(stroke) => Some(self.stroke(stroke, &mut tokens)?),
            None => None,
        };
        let radius = match &node.radius {
            Some(radius) => self.radius(radius, &mut tokens)?,
            None => [0.0; 4],
        };
        let mut effects = Vec::new();
        for (entry_index, entry) in node.effects.iter().enumerate() {
            match entry {
                EffectEntry::Effect(effect) => {
                    let resolved = self.effect(effects.len(), effect, &mut tokens)?;
                    effects.push(resolved);
                }
                EffectEntry::Token(reference) => {
                    self.expand_shadow(&full_id, entry_index, reference, &mut effects, &mut tokens)?
                }
            }
        }
        let text_style = self.typography(node, &mut tokens)?;
        let layout = self.layout(node, &mut tokens)?;
        let size = self.size(node, screen_root, &mut tokens)?;
        Ok(ResolvedNode {
            id: full_id,
            kind: node.r#type,
            name: node.name.clone(),
            role: node.role,
            visible: node.visible.unwrap_or(true),
            opacity: node.opacity.unwrap_or(1.0),
            text: node.text.clone(),
            text_style,
            text_align: node.text_align.unwrap_or(TextAlign::Left),
            max_lines: node.max_lines,
            overflow: node.overflow.unwrap_or(TextOverflow::Clip),
            text_decoration: node.text_decoration,
            fit: node.fit,
            layout,
            size,
            position: node.position.clone(),
            constraints: node.constraints.clone(),
            fill,
            stroke,
            radius,
            effects,
            clip: node.clip.unwrap_or(false),
            scroll: node.scroll,
            src: node.src.clone(),
            component: node.component.clone(),
            variant: node.variant.clone(),
            compare: node.compare.clone(),
            motion: node.motion.filter(|motion| !motion.is_empty()),
            tokens,
            props: BTreeMap::new(),
            notes: node.notes.clone(),
            platform: node.platform,
            platform_set: platform::applied_paths(node, self.form),
            children: Vec::new(),
        })
    }
}
