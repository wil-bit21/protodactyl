use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Component as PathComponent, Path};

use serde::Serialize;
use serde_json::{Value, json};

use crate::assets::{
    PLACEHOLDER_PREFIX, SrcKind, classify_icon_prop, classify_src, looks_like_icon_name,
};
use crate::color::Color;
use crate::component::{Component, PropDef, PropType};
use crate::devices::builtin_devices;
use crate::error::{ErrorCode, ProtodactylError};
use crate::flows::Transition;
use crate::id::ScreenRef;
use crate::motion::{Easing, MAX_MOTION_MS, Motion};
use crate::node::{
    Effect, EffectEntry, LayoutMode, Node, NodeKind, Padding, Radius, ScrollAxis, TextStyleValue,
};
use crate::path::apply_set;
use crate::photos::{PHOTO_PREFIX, parse_photo_src};
use crate::platform::{self, PlatformForm, Reach};
use crate::project::Project;
use crate::resolve::{
    OverrideReplay, ResolveOptions, ResolvedNode, ResolvedPaint, component_tree, effective_variant,
    matching_rules, resolve_screen_with, ruled_base,
};
use crate::schema::FileKind;
use crate::screen::{Override, OverrideOp, Screen, StatusBarSetting};
use crate::suggest::closest;
use crate::tokens::{TokenType, TokenValue, Tokens, shadow_layers};
use crate::value::{ColorValue, Dim, Paint, SizeValue, TokenRef};

const SCHEMA: &str = "protodactyl/1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DiagCode {
    SchemaVersion,
    ScreenIdMismatch,
    DuplicateId,
    UnknownToken,
    UnknownComponent,
    UnknownVariant,
    UnknownVariantValue,
    UnknownProp,
    UnknownAsset,
    UnknownIcon,
    UnknownDevice,
    UnknownMode,
    UnknownStateTarget,
    UnknownAnnotationTarget,
    InvalidOverride,
    UnknownFlowSource,
    UnknownFlowTarget,
    MissingFlowField,
    MissingModeValue,
    MissingFont,
    FontFallback,
    AnchorOffsetLarge,
    InvalidValue,
    ScrollHug,
    SafeAreaIgnored,
    ContentUnderStatusBar,
    TextCut,
    TextOverlap,
    OffScreen,
    LowContrast,
    FlowStartMissing,
    RawValueHasToken,
    TokenNameCollision,
    ModeValueIgnored,
    ImportedSampled,
    ImportLowConfidence,
    ImportUnmatchedValue,
    ImportPageUrl,
    ImportReportFailed,
    HistoryNotRecorded,
    UnboundTextBinding,
    IconWithoutSource,
    NoSystemUiIgnored,
    TokenTypeInferred,
    DeviceCapture,
    UnknownPhoto,
    VariantsSampled,
    MotionIgnored,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Diagnostic {
    pub severity: Severity,
    pub code: DiagCode,
    pub file: String,
    pub at: Option<String>,
    pub message: String,
    pub hint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<Value>,
}

type Key = (DiagCode, Option<String>, String);

fn key(d: &Diagnostic) -> Key {
    (d.code, d.at.clone(), d.message.clone())
}

fn quoted_list(items: &[String]) -> String {
    let quoted: Vec<String> = items.iter().map(|i| format!("\"{i}\"")).collect();
    match quoted.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} or {last}", rest.join(", ")),
        Some((last, _)) => last.clone(),
        None => String::new(),
    }
}

fn list_hint(kind: &str, items: impl Iterator<Item = String>) -> Option<String> {
    let items: Vec<String> = items.collect();
    if items.is_empty() {
        Some(format!("no {kind} are defined"))
    } else {
        Some(format!("available {kind}: {}", items.join(", ")))
    }
}

struct Refs {
    tokens: Vec<(String, String)>,
    colors: Vec<(String, Color)>,
}

impl Refs {
    fn color(&mut self, field: String, value: &ColorValue) {
        match value {
            ColorValue::Hex(c) => self.colors.push((field, *c)),
            ColorValue::Token(t) => self.tokens.push((field, t.path().to_string())),
        }
    }

    fn token(&mut self, field: String, t: &TokenRef) {
        self.tokens.push((field, t.path().to_string()));
    }

    fn dim(&mut self, field: String, value: &Dim) {
        if let Dim::Token(t) = value {
            self.token(field, t);
        }
    }

    fn collect(node: &Node) -> Refs {
        let mut refs = Refs {
            tokens: Vec::new(),
            colors: Vec::new(),
        };
        match &node.fill {
            Some(Paint::Color(c)) => refs.color("fill".into(), c),
            Some(Paint::Linear { stops, .. }) | Some(Paint::Radial { stops }) => {
                for (i, stop) in stops.iter().enumerate() {
                    refs.color(format!("fill.stops[{i}].color"), &stop.color);
                }
            }
            Some(Paint::Image { .. }) | Some(Paint::Placeholder { .. }) | None => {}
        }
        if let Some(stroke) = &node.stroke {
            refs.color("stroke.color".into(), &stroke.color);
        }
        for (i, entry) in node.effects.iter().enumerate() {
            match entry {
                EffectEntry::Token(reference) => refs.token(format!("effects[{i}]"), reference),
                EffectEntry::Effect(
                    Effect::DropShadow { color, .. } | Effect::InnerShadow { color, .. },
                ) => refs.color(format!("effects[{i}].color"), color),
                EffectEntry::Effect(_) => {}
            }
        }
        match &node.radius {
            Some(Radius::All(d)) => refs.dim("radius".into(), d),
            Some(Radius::Corners(ds)) => {
                for (i, d) in ds.iter().enumerate() {
                    refs.dim(format!("radius[{i}]"), d);
                }
            }
            None => {}
        }
        if let Some(TextStyleValue::Token(t)) = &node.style {
            refs.token("style".into(), t);
        }
        if let Some(layout) = &node.layout {
            if let Some(gap) = &layout.gap {
                refs.dim("layout.gap".into(), gap);
            }
            match &layout.padding {
                Some(Padding::All(d)) => refs.dim("layout.padding".into(), d),
                Some(Padding::Sides(ds)) => {
                    for (i, d) in ds.iter().enumerate() {
                        refs.dim(format!("layout.padding[{i}]"), d);
                    }
                }
                None => {}
            }
        }
        if let Some(size) = &node.size {
            for (name, value) in [("w", &size.w), ("h", &size.h)] {
                if let Some(SizeValue::Token(t)) = value {
                    refs.token(format!("size.{name}"), t);
                }
            }
            for (name, value) in [
                ("minW", &size.min_w),
                ("maxW", &size.max_w),
                ("minH", &size.min_h),
                ("maxH", &size.max_h),
            ] {
                if let Some(d) = value {
                    refs.dim(format!("size.{name}"), d);
                }
            }
        }
        refs
    }
}

pub fn node_token_refs(node: &Node) -> Vec<(String, String)> {
    Refs::collect(node).tokens
}

fn prop_bindings(text: &str) -> Vec<&str> {
    const OPEN: &str = "{props.";
    let mut names = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find(OPEN) {
        let after = &rest[start + OPEN.len()..];
        match after.find('}') {
            Some(end) => {
                names.push(&after[..end]);
                rest = &after[end + 1..];
            }
            None => break,
        }
    }
    names
}

const PHOTO_SITES_HINT: &str = "photos go on image nodes or in image fills";

fn photo_problem(kind: NodeKind, src: &str) -> Option<(DiagCode, String, Option<String>)> {
    match kind {
        NodeKind::Image => parse_photo_src(protodactyl_photos::all(), src)
            .err()
            .map(|error| (error.code, error.message, error.hint)),
        NodeKind::Icon => Some((
            DiagCode::InvalidValue,
            format!("{src:?} is a photo, and an icon cannot use one"),
            Some(PHOTO_SITES_HINT.into()),
        )),
        NodeKind::Frame
        | NodeKind::Rect
        | NodeKind::Ellipse
        | NodeKind::Group
        | NodeKind::Instance => Some((
            DiagCode::InvalidValue,
            format!(
                "{src:?} is a photo, and a {} node cannot use one as its src",
                kind_name(kind)
            ),
            Some(format!(
                "{PHOTO_SITES_HINT}; use \"fill\": {{\"type\": \"image\", \"src\": {src:?}}}"
            )),
        )),
        _ => Some((
            DiagCode::InvalidValue,
            format!(
                "{src:?} is a photo, and a {} node cannot use one as its src",
                kind_name(kind)
            ),
            Some(PHOTO_SITES_HINT.into()),
        )),
    }
}

fn resolved_photo_sites(node: &ResolvedNode) -> Vec<(&'static str, &str)> {
    let mut sites = Vec::new();
    let has_src = node.src.is_some();
    if let Some(src) = node.src.as_deref()
        && src.starts_with(PHOTO_PREFIX)
    {
        sites.push(("src", src));
    }
    if let Some(ResolvedPaint::Image { src, .. }) = &node.fill
        && src.starts_with(PHOTO_PREFIX)
        && !(node.kind == NodeKind::Image && has_src)
    {
        sites.push(("fill.src", src.as_str()));
    }
    sites
}

fn first_binding(text: &str) -> Option<String> {
    prop_bindings(text).first().map(|name| name.to_string())
}

fn template_request(node: &Node, field: &str) -> Option<String> {
    if field == "src" {
        node.src.clone()
    } else {
        match &node.fill {
            Some(Paint::Image { src, .. }) => Some(src.clone()),
            _ => None,
        }
    }
}

fn trace_photo_prop(
    project: &Project,
    component: &Component,
    path: &[&str],
    field: &str,
) -> Option<(Option<String>, Option<String>)> {
    let Some((first, rest)) = path.split_first() else {
        let literal = template_request(&component.base, field);
        let prop = literal.as_deref().and_then(first_binding);
        return Some((literal, prop));
    };
    let template = component.base.find(first)?;
    if rest.is_empty() {
        let literal = template_request(template, field);
        let prop = literal.as_deref().and_then(first_binding);
        return Some((literal, prop));
    }
    let inner = project.components.get(template.component.as_ref()?)?;
    let (literal, inner_prop) = trace_photo_prop(project, inner, rest, field)?;
    let prop = inner_prop.and_then(|name| {
        template
            .props
            .get(&name)
            .and_then(Value::as_str)
            .and_then(first_binding)
    });
    Some((literal, prop))
}

fn screen_has_instance(screen: &Screen) -> bool {
    let is_instance = |node: &Node| node.walk().any(|n| n.r#type == NodeKind::Instance);
    is_instance(&screen.root)
        || screen
            .states
            .values()
            .flat_map(|state| state.overrides.iter())
            .filter_map(|ov| ov.node.as_ref())
            .any(is_instance)
}

fn kind_name(kind: NodeKind) -> String {
    serde_json::to_value(kind)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

fn asset_exists(project: &Project, src: &str) -> bool {
    let path = Path::new(src);
    path.components()
        .all(|c| matches!(c, PathComponent::Normal(_)))
        && (project.pending_assets.contains(src)
            || project.design_dir().join("assets").join(path).is_file())
}

const COLOR_TYPES: [TokenType; 1] = [TokenType::Color];
const SHADOW_TYPES: [TokenType; 1] = [TokenType::Shadow];
const TYPOGRAPHY_TYPES: [TokenType; 1] = [TokenType::Typography];
const NUMERIC_TYPES: [TokenType; 4] = [
    TokenType::Dimension,
    TokenType::Number,
    TokenType::FontWeight,
    TokenType::Duration,
];

fn expected_token_types(field: &str) -> &'static [TokenType] {
    if field.starts_with("effects[") && !field.ends_with(".color") {
        &SHADOW_TYPES
    } else if field == "style" {
        &TYPOGRAPHY_TYPES
    } else if field.starts_with("fill") || field.starts_with("stroke") || field.ends_with(".color")
    {
        &COLOR_TYPES
    } else {
        &NUMERIC_TYPES
    }
}

fn types_phrase(expected: &[TokenType]) -> String {
    let names: Vec<&str> = expected.iter().map(|t| t.as_str()).collect();
    match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} or {last}", rest.join(", ")),
        Some((last, _)) => (*last).to_string(),
        None => String::new(),
    }
}

fn mismatch_details(
    node: &str,
    field: &str,
    token: &str,
    kind: TokenType,
    expected: &[TokenType],
    mode: Option<&str>,
    via: &[String],
) -> Value {
    let mut details = json!({
        "node": node,
        "field": field,
        "token": token,
        "tokenType": kind.as_str(),
        "expected": expected.iter().map(|t| t.as_str()).collect::<Vec<_>>(),
    });
    if let Some(mode) = mode {
        details["mode"] = json!(mode);
    }
    if !via.is_empty() {
        details["via"] = json!(via);
    }
    details
}

struct Effective {
    mode: Option<String>,
    kind: TokenType,
    via: Vec<String>,
}

fn terminal_type(tokens: &Tokens, start: &str, mode: Option<&str>) -> Option<Effective> {
    let mut current = start.to_string();
    let mut via: Vec<String> = Vec::new();
    loop {
        let token = tokens.get(&current)?;
        let value = match &token.value {
            TokenValue::Single(v) => v,
            TokenValue::PerMode(map) => map.get(mode?)?,
        };
        match value.as_str().and_then(|text| TokenRef::parse(text).ok()) {
            Some(next) => {
                let next = next.path().to_string();
                if next == start || via.contains(&next) {
                    return None;
                }
                tokens.get(&next)?;
                via.push(next.clone());
                current = next;
            }
            None => {
                return Some(Effective {
                    mode: mode.map(str::to_string),
                    kind: token.kind,
                    via,
                });
            }
        }
    }
}

fn effective_types(tokens: &Tokens, path: &str) -> Vec<Effective> {
    let modes: Vec<Option<&str>> = if tokens.modes.is_empty() {
        vec![None]
    } else {
        tokens.modes.iter().map(|m| Some(m.as_str())).collect()
    };
    modes
        .into_iter()
        .filter_map(|mode| terminal_type(tokens, path, mode))
        .collect()
}

struct Checker<'a> {
    project: &'a Project,
    colors: &'a [(String, Color)],
    file: String,
    props: Option<&'a BTreeMap<String, PropDef>>,
    out: Vec<Diagnostic>,
}

impl<'a> Checker<'a> {
    fn new(
        project: &'a Project,
        colors: &'a [(String, Color)],
        file: String,
        props: Option<&'a BTreeMap<String, PropDef>>,
    ) -> Self {
        Checker {
            project,
            colors,
            file,
            props,
            out: Vec::new(),
        }
    }

    fn sibling(&self) -> Checker<'a> {
        Checker::new(self.project, self.colors, self.file.clone(), self.props)
    }

    fn push(
        &mut self,
        severity: Severity,
        code: DiagCode,
        at: Option<String>,
        message: String,
        hint: Option<String>,
    ) {
        self.out.push(Diagnostic {
            severity,
            code,
            file: self.file.clone(),
            at,
            message,
            hint,
            details: None,
        });
    }

    fn error(&mut self, code: DiagCode, at: Option<String>, message: String, hint: Option<String>) {
        self.push(Severity::Error, code, at, message, hint);
    }

    fn check_schema(&mut self, schema: &str) {
        if schema != SCHEMA {
            self.error(
                DiagCode::SchemaVersion,
                Some("schema".into()),
                format!("unsupported schema {schema:?}"),
                Some(format!("this version of protodactyl reads \"{SCHEMA}\"")),
            );
        }
    }

    fn check_id(&mut self, id: &str, stem: &str) {
        if id != stem {
            self.error(
                DiagCode::ScreenIdMismatch,
                Some("id".into()),
                format!("id {id:?} does not match the file name {stem:?}"),
                Some(format!("set \"id\" to \"{stem}\" or rename the file")),
            );
        }
    }

    fn check_tree(&mut self, root: &Node) {
        let mut seen = HashSet::new();
        for (index, node) in root.walk().enumerate() {
            if !seen.insert(node.id.as_str()) {
                self.error(
                    DiagCode::DuplicateId,
                    Some(node.id.to_string()),
                    format!("node id {:?} is used more than once", node.id.as_str()),
                    Some("node ids must be unique within a file".into()),
                );
            }
            self.check_node(node);
            self.check_scroll(node, index == 0);
            self.check_platform(node, index == 0);
        }
    }

    fn check_scroll(&mut self, node: &Node, is_root: bool) {
        let id = node.id.as_str();
        if node.r#type != NodeKind::Frame {
            let kind = serde_json::to_value(node.r#type)
                .ok()
                .and_then(|v| v.as_str().map(str::to_string))
                .unwrap_or_default();
            if node.scroll.is_some() {
                self.error(
                    DiagCode::InvalidValue,
                    Some(format!("{id}.scroll")),
                    format!("node {id:?} is a {kind}, and only a frame can have \"scroll\""),
                    Some(format!(
                        "remove \"scroll\" from {id:?}, or wrap it in a frame and put \"scroll\" on the frame"
                    )),
                );
            }
            if !node.safe_area.is_empty() {
                self.error(
                    DiagCode::InvalidValue,
                    Some(format!("{id}.safeArea")),
                    format!("node {id:?} is a {kind}, and only a frame can have \"safeArea\""),
                    Some(format!(
                        "remove \"safeArea\" from {id:?}, or wrap it in a frame and put \"safeArea\" on the frame"
                    )),
                );
            }
            return;
        }
        if let Some(scroll) = &node.scroll {
            for (field, value) in [("x", scroll.x), ("y", scroll.y)] {
                if value < 0.0 {
                    self.error(
                        DiagCode::InvalidValue,
                        Some(format!("{id}.scroll.{field}")),
                        format!("scroll.{field} of {id:?} is {value}; offsets must be 0 or more"),
                        Some(format!(
                            "set scroll.{field} on {id:?} to 0 or a positive number"
                        )),
                    );
                }
            }
            let size = node.size.as_ref();
            let hugs = |value: Option<&SizeValue>| match value {
                Some(value) => matches!(value, SizeValue::Hug),
                None => !is_root,
            };
            let mut axes = Vec::new();
            if matches!(scroll.axis, ScrollAxis::X | ScrollAxis::Both)
                && hugs(size.and_then(|s| s.w.as_ref()))
            {
                axes.push("w");
            }
            if matches!(scroll.axis, ScrollAxis::Y | ScrollAxis::Both)
                && hugs(size.and_then(|s| s.h.as_ref()))
            {
                axes.push("h");
            }
            if !axes.is_empty() {
                let list = axes.join(" and ");
                self.push(
                    Severity::Warning,
                    DiagCode::ScrollHug,
                    Some(id.to_string()),
                    format!(
                        "frame {id:?} scrolls along its {list} but that size is hug, so it grows to fit its content and never scrolls"
                    ),
                    Some(format!(
                        "set size.{} on {id:?} to \"fill\" or a fixed number of pixels",
                        axes[0]
                    )),
                );
            }
        }
        for (index, edge) in node.safe_area.iter().enumerate() {
            if node.safe_area[..index].contains(edge) {
                let name = serde_json::to_value(edge)
                    .ok()
                    .and_then(|v| v.as_str().map(str::to_string))
                    .unwrap_or_default();
                self.error(
                    DiagCode::InvalidValue,
                    Some(format!("{id}.safeArea")),
                    format!("safeArea on {id:?} lists {name:?} more than once"),
                    Some("list each edge once, for example [\"top\", \"bottom\"]".into()),
                );
            }
        }
        if !node.safe_area.is_empty() {
            let reason = match &node.layout {
                None => Some("it has no layout"),
                Some(layout) if layout.mode == LayoutMode::None => {
                    Some("its layout mode is \"none\"")
                }
                Some(_) => None,
            };
            if let Some(reason) = reason {
                self.push(
                    Severity::Warning,
                    DiagCode::SafeAreaIgnored,
                    Some(id.to_string()),
                    format!("safeArea on frame {id:?} is ignored because {reason}"),
                    Some(format!(
                        "set layout.mode on {id:?} to \"column\" or \"row\" so the inset is added to its padding"
                    )),
                );
            }
        }
    }

    fn check_node(&mut self, node: &Node) {
        let id = node.id.as_str();
        if node.imported.is_some() {
            self.push(
                Severity::Warning,
                DiagCode::ImportedSampled,
                Some(id.to_string()),
                format!("node {id:?} was imported from sampled values"),
                Some("check the node against the running app, then remove \"imported\"".into()),
            );
        }
        if let Some(motion) = &node.motion {
            self.check_motion(node, motion);
        }
        let refs = Refs::collect(node);
        for (field, path) in refs.tokens {
            self.check_reference(&path, format!("{id}.{field}"));
            self.check_token_type(id, &field, &path);
        }
        for (field, color) in refs.colors {
            self.check_raw_color(format!("{id}.{field}"), color);
        }
        if self.props.is_some()
            && let Some(text) = &node.text
        {
            for name in prop_bindings(text) {
                self.check_prop_binding(name, format!("{id}.text"));
            }
            self.check_unbound_text(id, text);
        }
        if node.r#type == NodeKind::Icon && node.src.is_none() {
            self.push(
                Severity::Warning,
                DiagCode::IconWithoutSource,
                Some(format!("{id}.src")),
                format!("icon node {id:?} has no src, so nothing is drawn"),
                Some(
                    "set src to an icon name such as \"search\" (protodactyl icon search <word>) or an asset path"
                        .into(),
                ),
            );
        }
        if node.r#type == NodeKind::Instance {
            self.check_instance(node);
        }
        if let Some(src) = &node.src
            && self.props.is_some()
            && !prop_bindings(src).is_empty()
        {
            for name in prop_bindings(src) {
                self.check_prop_binding(name, format!("{id}.src"));
            }
        } else if let Some(src) = &node.src
            && node.r#type != NodeKind::Vector
        {
            self.check_src(node.r#type, src, format!("{id}.src"));
        }
        if node.r#type == NodeKind::Vector
            && let Some(src) = &node.src
            && prop_bindings(src).is_empty()
        {
            self.check_vector_path(src, node.stroke.is_some(), format!("{id}.src"));
        }
        match &node.fill {
            Some(Paint::Image { src, .. }) if prop_bindings(src).is_empty() => {
                if classify_src(NodeKind::Image, src) == SrcKind::Photo {
                    self.check_photo(NodeKind::Image, id, "fill.src", src);
                } else if classify_src(NodeKind::Image, src) == SrcKind::Placeholder {
                    self.check_seed(
                        id,
                        &src[PLACEHOLDER_PREFIX.len()..],
                        format!("{id}.fill.src"),
                    );
                } else if looks_like_icon_name(src) {
                    self.invalid_image_src(format!("{id}.fill.src"));
                }
            }
            Some(Paint::Placeholder { seed, .. }) if prop_bindings(seed).is_empty() => {
                self.check_seed(id, seed, format!("{id}.fill.seed"));
            }
            _ => {}
        }
        self.check_decoration_and_fit(node);
    }

    fn check_time(&mut self, at: String, value: u32, least: u32) {
        if (least..=MAX_MOTION_MS).contains(&value) {
            return;
        }
        self.error(
            DiagCode::InvalidValue,
            Some(at.clone()),
            format!("{at} is {value} ms; it must be from {least} to {MAX_MOTION_MS} ms"),
            Some("times are milliseconds, for example 300".into()),
        );
    }

    fn check_easing(&mut self, at: String, easing: Option<Easing>) {
        let Some(Easing::Bezier(points)) = easing else {
            return;
        };
        let [x1, _, x2, _] = points;
        let fits = [x1, x2].iter().all(|x| (0.0..=1.0).contains(x));
        if fits && points.iter().all(|point| point.is_finite()) {
            return;
        }
        self.error(
            DiagCode::InvalidValue,
            Some(at),
            format!("easing {points:?} is not a curve: the first and third numbers are times from 0 to 1"),
            Some("write [x1, y1, x2, y2] as in cubic-bezier, for example [0.2, 0, 0, 1], or a name such as \"standard\"".into()),
        );
    }

    fn check_motion(&mut self, node: &Node, motion: &Motion) {
        let id = node.id.as_str();
        if motion.is_empty() {
            self.push(
                Severity::Warning,
                DiagCode::MotionIgnored,
                Some(format!("{id}.motion")),
                format!("motion on {id:?} is empty, so nothing moves"),
                Some("add enter, loop or press, or remove \"motion\"".into()),
            );
        }
        if let Some(enter) = &motion.enter {
            let at = |field: &str| format!("{id}.motion.enter.{field}");
            self.check_time(at("duration"), enter.timing().0, 0);
            self.check_time(at("delay"), enter.delay, 0);
            self.check_time(at("stagger"), enter.stagger, 0);
            self.check_easing(at("easing"), enter.easing);
            let holds = matches!(
                node.r#type,
                NodeKind::Frame | NodeKind::Group | NodeKind::Instance
            );
            if enter.stagger > 0 && !holds {
                self.push(
                    Severity::Warning,
                    DiagCode::MotionIgnored,
                    Some(at("stagger")),
                    format!("stagger on {id:?} does nothing, because a {} has no children to start in turn", kind_name(node.r#type)),
                    Some("put the enter motion with its stagger on the container of the list".into()),
                );
            }
        }
        if let Some(repeat) = &motion.repeat {
            self.check_time(format!("{id}.motion.loop.duration"), repeat.period(), 1);
            self.check_time(format!("{id}.motion.loop.delay"), repeat.delay, 0);
        }
    }

    fn check_transition(&mut self, link: usize, transition: &Transition) {
        let at = |field: &str| format!("links[{link}].transition.{field}");
        self.check_time(at("duration"), transition.duration, 0);
        self.check_easing(at("easing"), transition.easing);
        if transition.direction.is_some() && !transition.r#type.takes_direction() {
            let name = json!(transition.r#type);
            self.push(
                Severity::Warning,
                DiagCode::MotionIgnored,
                Some(at("direction")),
                format!(
                    "a {} transition ignores its direction",
                    name.as_str().unwrap_or_default()
                ),
                Some("remove the direction, or use push, slide or shared-axis".into()),
            );
        }
    }

    fn check_unbound_text(&mut self, id: &str, text: &str) {
        let Some(props) = self.props else { return };
        let mut rest = text;
        while let Some(start) = rest.find('{') {
            let after = &rest[start + 1..];
            let Some(end) = after.find('}') else { break };
            let name = &after[..end];
            if props.contains_key(name) {
                self.push(
                    Severity::Warning,
                    DiagCode::UnboundTextBinding,
                    Some(format!("{id}.text")),
                    format!(
                        "text of {id:?} contains \"{{{name}}}\", which is printed as it is because it is not a binding"
                    ),
                    Some(format!("did you mean \"{{props.{name}}}\"?")),
                );
            }
            rest = &after[end + 1..];
        }
    }

    fn check_seed(&mut self, id: &str, seed: &str, at: String) {
        let length = seed.chars().count();
        if length == 0 {
            self.error(
                DiagCode::InvalidValue,
                Some(at),
                format!("the placeholder seed on {id:?} is empty"),
                Some(
                    "give it a short seed such as \"smash-burger\" (1 to 64 characters); the same seed always draws the same picture"
                        .into(),
                ),
            );
        } else if length > 64 {
            self.error(
                DiagCode::InvalidValue,
                Some(at),
                format!(
                    "the placeholder seed on {id:?} is {length} characters long; the limit is 64"
                ),
                Some(
                    "shorten the seed to 64 characters or fewer, for example \"smash-burger\""
                        .into(),
                ),
            );
        }
    }

    fn check_decoration_and_fit(&mut self, node: &Node) {
        let id = node.id.as_str();
        let kind = kind_name(node.r#type);
        if node.fit.is_some() && node.r#type != NodeKind::Image {
            self.error(
                DiagCode::InvalidValue,
                Some(format!("{id}.fit")),
                format!("node {id:?} is a {kind}, and only an image can have \"fit\""),
                Some(format!(
                    "remove \"fit\" from {id:?}, or make it an image node; a frame fill takes {{\"type\": \"image\", \"src\": \"...\", \"fit\": \"cover\"}}"
                )),
            );
        }
        if node.text_decoration.is_some() && node.r#type != NodeKind::Text {
            self.error(
                DiagCode::InvalidValue,
                Some(format!("{id}.textDecoration")),
                format!("node {id:?} is a {kind}, and only a text can have \"textDecoration\""),
                Some(format!(
                    "remove \"textDecoration\" from {id:?}, or set it on a text node inside it"
                )),
            );
        }
    }

    fn invalid_image_src(&mut self, at: String) {
        self.error(
            DiagCode::InvalidValue,
            Some(at),
            "an icon name cannot be used as an image source".into(),
            Some("image src is an asset path or placeholder:<seed>".into()),
        );
    }

    fn icon_placeholder(&mut self, src: &str, at: String) {
        self.error(
            DiagCode::InvalidValue,
            Some(at),
            format!("{src:?} is a placeholder image, and an icon cannot use one"),
            Some(
                "an icon src is a bundled icon name such as \"search\" or an asset path such as \"icons/bag.svg\"; use an image node for placeholder:<seed>"
                    .into(),
            ),
        );
    }

    fn check_src(&mut self, kind: NodeKind, src: &str, at: String) {
        if kind == NodeKind::Icon && src.starts_with(PLACEHOLDER_PREFIX) {
            self.icon_placeholder(src, at);
            return;
        }
        match classify_src(kind, src) {
            SrcKind::Photo => {
                let id = at.strip_suffix(".src").unwrap_or(&at).to_string();
                self.check_photo(kind, &id, "src", src);
            }
            SrcKind::Placeholder => {
                let id = at.strip_suffix(".src").unwrap_or(&at).to_string();
                self.check_seed(&id, &src[PLACEHOLDER_PREFIX.len()..], at);
            }
            SrcKind::Icon => self.check_icon_name(src, at),
            SrcKind::Asset if kind == NodeKind::Image && looks_like_icon_name(src) => {
                self.invalid_image_src(at);
            }
            SrcKind::Asset => self.check_asset(src, at),
        }
    }

    fn check_vector_path(&mut self, src: &str, has_stroke: bool, at: String) {
        if crate::vector::vector_geometry(src, has_stroke).is_ok() {
            return;
        }
        let shown: String = src.chars().take(60).collect();
        self.error(
            DiagCode::InvalidValue,
            Some(at),
            format!("vector path data {shown:?} cannot be drawn: it does not parse, has no segments, or has no area"),
            Some(
                "src is SVG path data such as \"M 0 0 L 10 0 L 5 8 Z\"; a straight line needs a stroke on the node"
                    .into(),
            ),
        );
    }

    fn photo_on_icon(&mut self, src: &str, at: String, details: Option<Value>) {
        self.out.push(Diagnostic {
            severity: Severity::Error,
            code: DiagCode::InvalidValue,
            file: self.file.clone(),
            at: Some(at),
            message: format!("{src:?} is a photo, and an icon cannot use one"),
            hint: Some(PHOTO_SITES_HINT.into()),
            details,
        });
    }

    fn check_photo(&mut self, kind: NodeKind, id: &str, field: &str, src: &str) {
        let at = format!("{id}.{field}");
        let details = json!({
            "node": self.node_address(id),
            "field": field,
            "request": src,
        });
        if let Some((code, message, hint)) = photo_problem(kind, src) {
            self.out.push(Diagnostic {
                severity: Severity::Error,
                code,
                file: self.file.clone(),
                at: Some(at),
                message,
                hint,
                details: Some(details),
            });
        }
    }

    fn check_resolved_photos(&mut self, root: &ResolvedNode) {
        let mut chain = Vec::new();
        self.walk_resolved_photos(root, &mut chain);
    }

    fn walk_resolved_photos<'r>(
        &mut self,
        node: &'r ResolvedNode,
        chain: &mut Vec<&'r ResolvedNode>,
    ) {
        let instance = node.component.is_some();
        if instance {
            chain.push(node);
        }
        if !chain.is_empty() {
            for (field, request) in resolved_photo_sites(node) {
                let kind = if field == "src" {
                    node.kind
                } else {
                    NodeKind::Image
                };
                if let Some((code, message, hint)) = photo_problem(kind, request) {
                    self.report_resolved_photo(node, chain, field, request, (code, message, hint));
                }
            }
        }
        for child in &node.children {
            self.walk_resolved_photos(child, chain);
        }
        if instance {
            chain.pop();
        }
    }

    fn report_resolved_photo(
        &mut self,
        node: &ResolvedNode,
        chain: &[&ResolvedNode],
        field: &str,
        request: &str,
        problem: (DiagCode, String, Option<String>),
    ) {
        let (code, message, hint) = problem;
        for owner in chain {
            let rest = if node.id == owner.id {
                Some("")
            } else {
                node.id
                    .strip_prefix(owner.id.as_str())
                    .and_then(|rest| rest.strip_prefix('.'))
            };
            let Some(rest) = rest else { continue };
            let Some(component) = owner
                .component
                .as_ref()
                .and_then(|name| self.project.components.get(name))
            else {
                continue;
            };
            let path: Vec<&str> = rest.split('.').filter(|part| !part.is_empty()).collect();
            let Some((literal, prop)) = trace_photo_prop(self.project, component, &path, field)
            else {
                continue;
            };
            if prop.is_none() && literal.as_deref() == Some(request) {
                return;
            }
            let at = match &prop {
                Some(prop) => format!("{}.props.{prop}", owner.id),
                None => owner.id.clone(),
            };
            let mut details = json!({
                "node": self.node_address(&node.id),
                "field": field,
                "request": request,
            });
            if let Some(prop) = prop {
                details["prop"] = json!(prop);
            }
            self.out.push(Diagnostic {
                severity: Severity::Error,
                code,
                file: self.file.clone(),
                at: Some(at),
                message,
                hint,
                details: Some(details),
            });
            return;
        }
    }

    fn check_asset(&mut self, src: &str, at: String) {
        if asset_exists(self.project, src) {
            return;
        }
        self.error(
            DiagCode::UnknownAsset,
            Some(at),
            format!("asset {src:?} does not exist"),
            Some(match src.strip_prefix("assets/") {
                Some(rest) => format!(
                    "asset paths are relative to design/assets/; drop the leading \"assets/\", for example \"{rest}\""
                ),
                None => "asset paths are relative to design/assets/, e.g. \"icons/check.svg\"".into(),
            }),
        );
    }

    fn check_icon_name(&mut self, src: &str, at: String) {
        if protodactyl_icons::resolve(src).is_some() {
            return;
        }
        let (prefix, name) = match src.split_once(':') {
            Some((prefix, name)) => (Some(prefix), name),
            None => (None, src),
        };
        if name.is_empty() {
            self.error(
                DiagCode::UnknownIcon,
                Some(at),
                format!("icon {src:?} has no name after the prefix"),
                Some(
                    "write the icon name after the colon, or run protodactyl icon search <word>"
                        .into(),
                ),
            );
            return;
        }
        let word = name.to_lowercase();
        let closest_hint = |word: &str| match protodactyl_icons::closest(word) {
            Some(found) => format!("did you mean \"{found}\"? run protodactyl icon search {word}"),
            None => format!("run protodactyl icon search {word}"),
        };
        let (message, hint) = match prefix {
            Some(prefix) if prefix != protodactyl_icons::SET => (
                format!(
                    "icon set {prefix:?} is not bundled; only {} icons are available",
                    protodactyl_icons::SET
                ),
                closest_hint(&word),
            ),
            _ if name != word => (
                format!("icon {src:?} does not exist; icon names are lowercase"),
                closest_hint(&word),
            ),
            _ => (format!("icon {src:?} does not exist"), closest_hint(&word)),
        };
        self.error(DiagCode::UnknownIcon, Some(at), message, Some(hint));
    }

    fn check_icon_prop_value(&mut self, value: &Value, at: String) {
        let Some(src) = value.as_str() else { return };
        if src.contains('{') {
            return;
        }
        if src.starts_with(PLACEHOLDER_PREFIX) {
            self.icon_placeholder(src, at);
            return;
        }
        match classify_icon_prop(src) {
            SrcKind::Photo => self.photo_on_icon(src, at, None),
            SrcKind::Placeholder => {}
            SrcKind::Icon => self.check_icon_name(src, at),
            SrcKind::Asset => self.check_asset(src, at),
        }
    }

    fn check_color_prop_value(&mut self, value: &Value, at: String) {
        let parsed = value
            .as_str()
            .and_then(|text| ColorValue::try_from(text.to_string()).ok());
        match parsed {
            Some(ColorValue::Token(token)) => self.check_reference(token.path(), at),
            Some(ColorValue::Hex(_)) => {}
            None => self.error(
                DiagCode::InvalidValue,
                Some(at),
                format!("{value} is not a color"),
                Some("use #RRGGBB or a color token such as {color.primary}".into()),
            ),
        }
    }

    fn check_reference(&mut self, path: &str, at: String) {
        if self.props.is_some()
            && let Some(name) = path.strip_prefix("props.")
        {
            self.check_prop_binding(name, at);
            return;
        }
        if self.project.tokens.get(path).is_some() {
            return;
        }
        let hint = closest(
            path,
            self.project.tokens.entries().keys().map(String::as_str),
        )
        .map(|c| format!("did you mean \"{{{c}}}\"?"));
        self.error(
            DiagCode::UnknownToken,
            Some(at),
            format!("token \"{{{path}}}\" does not exist"),
            hint,
        );
    }

    fn node_address(&self, id: &str) -> String {
        let stem = self
            .file
            .rsplit('/')
            .next()
            .unwrap_or(&self.file)
            .trim_end_matches(".json");
        format!("{stem}/{id}")
    }

    fn check_token_type(&mut self, id: &str, field: &str, path: &str) {
        let Some(token) = self.project.tokens.get(path) else {
            return;
        };
        let expected = expected_token_types(field);
        let address = self.node_address(id);
        if expected == [TokenType::Shadow] {
            if token.kind != TokenType::Shadow {
                self.push_mismatch(
                    id,
                    field,
                    format!(
                        "node {id:?}: {field} refers to \"{{{path}}}\", which is a {} token, not a shadow",
                        token.kind.as_str()
                    ),
                    "effects take shadow tokens such as \"{elevation.md}\"; a color token belongs in a fill, a stroke or the color of a shadow effect"
                        .into(),
                    mismatch_details(&address, field, path, token.kind, expected, None, &[]),
                );
            }
            return;
        }
        let found = effective_types(&self.project.tokens, path);
        let bad: Vec<&Effective> = found
            .iter()
            .filter(|e| !expected.contains(&e.kind))
            .collect();
        let Some(first) = bad.first() else { return };
        let uniform = bad.len() == found.len() && bad.iter().all(|e| e.kind == first.kind);
        let mode = match (&first.mode, uniform) {
            (Some(mode), false) => Some(mode.as_str()),
            _ => None,
        };
        let mut message = format!(
            "{field} of {address} is bound to {{{path}}}, a {} token",
            first.kind.as_str()
        );
        if !first.via.is_empty() {
            let chain: Vec<String> = first.via.iter().map(|p| format!("{{{p}}}")).collect();
            message.push_str(&format!(" (through {})", chain.join(" -> ")));
        }
        if let Some(mode) = mode {
            message.push_str(&format!(" in mode {mode:?}"));
        }
        message.push_str(&format!(
            "; {field} takes a {} token",
            types_phrase(expected)
        ));
        let mut hint = self.mismatch_hint(path, expected);
        if first.kind == TokenType::Shadow {
            hint = format!(
                "a shadow token goes in the effects list, for example \"effects\": [\"{{{path}}}\"]; {hint}"
            );
        }
        let details = mismatch_details(
            &address, field, path, first.kind, expected, mode, &first.via,
        );
        self.push_mismatch(id, field, message, hint, details);
    }

    fn push_mismatch(
        &mut self,
        id: &str,
        field: &str,
        message: String,
        hint: String,
        details: Value,
    ) {
        self.out.push(Diagnostic {
            severity: Severity::Error,
            code: DiagCode::InvalidValue,
            file: self.file.clone(),
            at: Some(format!("{id}.{field}")),
            message,
            hint: Some(hint),
            details: Some(details),
        });
    }

    fn mismatch_hint(&self, path: &str, expected: &[TokenType]) -> String {
        let candidates: Vec<&str> = self
            .project
            .tokens
            .entries()
            .iter()
            .filter(|(candidate, token)| {
                let found = effective_types(&self.project.tokens, candidate);
                expected.contains(&token.kind)
                    && !found.is_empty()
                    && found.iter().all(|e| expected.contains(&e.kind))
            })
            .map(|(candidate, _)| candidate.as_str())
            .collect();
        let primary: Vec<&str> = candidates
            .iter()
            .copied()
            .filter(|c| {
                self.project
                    .tokens
                    .get(c)
                    .is_some_and(|t| t.kind == expected[0])
            })
            .collect();
        let candidates = if primary.is_empty() {
            candidates
        } else {
            primary
        };
        let phrase = types_phrase(expected);
        let Some(example) =
            closest(path, candidates.iter().copied()).or(candidates.first().copied())
        else {
            return format!(
                "this project has no {phrase} token; create one with: protodactyl token set <path> <value> --type {}",
                expected[0].as_str()
            );
        };
        format!(
            "use a {phrase} token such as {{{example}}}; list the project's tokens with: protodactyl token list (the TYPE column is the type)"
        )
    }

    fn check_prop_binding(&mut self, name: &str, at: String) {
        let Some(props) = self.props else { return };
        if props.contains_key(name) {
            return;
        }
        self.error(
            DiagCode::UnknownProp,
            Some(at),
            format!("\"{{props.{name}}}\" refers to a prop this component does not declare"),
            list_hint("props", props.keys().cloned()),
        );
    }

    fn check_raw_color(&mut self, at: String, color: Color) {
        let matches: Vec<String> = self
            .colors
            .iter()
            .filter(|(_, c)| *c == color)
            .map(|(path, _)| format!("{{{path}}}"))
            .collect();
        if matches.is_empty() {
            return;
        }
        self.push(
            Severity::Warning,
            DiagCode::RawValueHasToken,
            Some(at),
            format!("raw color {color} equals a color token"),
            Some(format!("use {}", quoted_list(&matches))),
        );
    }

    fn check_instance(&mut self, node: &Node) {
        let id = node.id.as_str();
        let Some(name) = &node.component else { return };
        let Some(component) = self.project.components.get(name) else {
            let hint = closest(name, self.project.components.keys().map(String::as_str))
                .map(|c| format!("did you mean \"{c}\"?"))
                .or_else(|| list_hint("components", self.project.components.keys().cloned()));
            self.error(
                DiagCode::UnknownComponent,
                Some(format!("{id}.component")),
                format!("component {name:?} does not exist"),
                hint,
            );
            return;
        };
        for (axis, value) in &node.variant {
            let at = Some(format!("{id}.variant.{axis}"));
            match component.variants.get(axis) {
                None => self.error(
                    DiagCode::UnknownVariant,
                    at,
                    format!("component {name:?} has no variant {axis:?}"),
                    list_hint("variants", component.variants.keys().cloned()),
                ),
                Some(allowed) if !allowed.contains(value) => self.error(
                    DiagCode::UnknownVariantValue,
                    at,
                    format!("variant {axis:?} of {name:?} has no value {value}"),
                    list_hint("values", allowed.iter().map(Value::to_string)),
                ),
                Some(_) => {}
            }
        }
        for (key, value) in &node.props {
            match component.props.get(key) {
                None => self.error(
                    DiagCode::UnknownProp,
                    Some(format!("{id}.props.{key}")),
                    format!("component {name:?} has no prop {key:?}"),
                    list_hint("props", component.props.keys().cloned()),
                ),
                Some(def) if def.r#type == PropType::Icon => {
                    self.check_icon_prop_value(value, format!("{id}.props.{key}"));
                }
                Some(def) if def.r#type == PropType::Color => {
                    self.check_color_prop_value(value, format!("{id}.props.{key}"));
                }
                Some(_) => {}
            }
        }
    }

    fn check_platform(&mut self, node: &Node, is_root: bool) {
        if node.platform.is_none() && node.platform_set.is_empty() {
            return;
        }
        let id = node.id.as_str();
        let in_component = self.file.starts_with("components/");
        for problem in platform::platform_problems(node, is_root, in_component) {
            self.out.push(Diagnostic {
                severity: Severity::Error,
                code: DiagCode::InvalidValue,
                file: self.file.clone(),
                at: Some(problem.at),
                message: problem.message,
                hint: Some(problem.hint),
                details: Some(json!({ "node": self.node_address(id) })),
            });
        }
        let mut own = self.sibling();
        own.check_node(node);
        let own: HashSet<Key> = own.out.iter().map(key).collect();
        for form in [PlatformForm::Ios, PlatformForm::Android] {
            let Some(set) = node.platform_set_for(form) else {
                continue;
            };
            let mut seen = own.clone();
            for (path, value) in set {
                let Some(updated) = platform::form_path_node(node, path, value) else {
                    continue;
                };
                let mut sub = self.sibling();
                sub.check_node(&updated);
                let at = format!("{id}.platformSet.{}.{path}", form.key());
                merge_new(&mut seen, sub.out, &at, &mut self.out);
            }
            let Some(updated) = platform::form_node(node, form) else {
                continue;
            };
            let mut sub = self.sibling();
            sub.check_node(&updated);
            let at = format!("{id}.platformSet.{}", form.key());
            merge_new(&mut seen, sub.out, &at, &mut self.out);
        }
    }
}

fn merge_new(seen: &mut HashSet<Key>, sub: Vec<Diagnostic>, at: &str, out: &mut Vec<Diagnostic>) {
    for mut d in sub {
        if seen.insert(key(&d)) {
            let original = d.at.take().unwrap_or_default();
            d.message = format!("{} (at {original})", d.message);
            d.at = Some(at.to_string());
            out.push(d);
        }
    }
}

fn check_screen(
    project: &Project,
    colors: &[(String, Color)],
    stem: &str,
    screen: &Screen,
    photo_text: bool,
) -> Vec<Diagnostic> {
    let mut checker = Checker::new(project, colors, format!("screens/{stem}.json"), None);
    checker.check_schema(&screen.schema);
    checker.check_id(screen.id.as_str(), stem);
    if let Some(device) = &screen.device
        && project.manifest.device(device).is_none()
    {
        let hint = device_hint(project);
        checker.error(
            DiagCode::UnknownDevice,
            Some("device".into()),
            format!("device {device:?} is not defined"),
            hint,
        );
    }
    if let Some(mode) = &screen.mode
        && !project.tokens.modes.contains(mode)
    {
        checker.error(
            DiagCode::UnknownMode,
            Some("mode".into()),
            format!("mode {mode:?} is not declared in tokens.json"),
            list_hint("modes", project.tokens.modes.iter().cloned()),
        );
    }
    if let Some(setting) = &screen.status_bar {
        check_status_bar(&mut checker, project, setting, "statusBar");
    }
    for (name, state) in &screen.states {
        if let Some(setting) = &state.status_bar {
            check_status_bar(
                &mut checker,
                project,
                setting,
                &format!("states.{name}.statusBar"),
            );
        }
    }
    checker.check_tree(&screen.root);
    for (i, annotation) in screen.annotations.iter().enumerate() {
        if screen.root.find(&annotation.target).is_none() {
            checker.error(
                DiagCode::UnknownAnnotationTarget,
                Some(format!("annotations[{i}]")),
                format!(
                    "annotation target {:?} is not a node in this screen",
                    annotation.target
                ),
                None,
            );
        }
    }

    let base_keys: HashSet<Key> = checker.out.iter().map(key).collect();
    for (name, state) in &screen.states {
        let mut working = screen.root.clone();
        let mut seen = base_keys.clone();
        let mut replay = OverrideReplay::new(Some(project), screen.id.as_str(), name);
        for (i, ov) in state.overrides.iter().enumerate() {
            let at = format!("states.{name}.overrides[{i}]");
            if let Some((key, hint)) = platform::state_platform_key(ov) {
                checker.error(
                    DiagCode::InvalidValue,
                    Some(at),
                    format!("a state cannot change {key:?} per platform"),
                    Some(hint.to_string()),
                );
                continue;
            }
            if let Some(id) = renamed_in_state(ov) {
                checker.error(
                    DiagCode::InvalidOverride,
                    Some(at),
                    format!("a state cannot change the id of {id:?}"),
                    Some(
                        "an id is the same in every state; change it on the base screen, or change \"name\" in the state"
                            .to_string(),
                    ),
                );
                continue;
            }
            if let Err(mut e) = replay.apply(&mut working, ov) {
                if let Some(path) = clashing_path(&working, ov) {
                    let hint = e.hint.take().unwrap_or_default();
                    e.hint = Some(format!(
                        "{hint}; a state is checked against the node as written, without its {path}"
                    ));
                }
                if e.code == ErrorCode::NodeNotFound {
                    checker.error(
                        DiagCode::UnknownStateTarget,
                        Some(at),
                        format!(
                            "override target {:?} is not a node in this screen",
                            ov.target
                        ),
                        e.hint,
                    );
                } else {
                    checker.error(DiagCode::InvalidOverride, Some(at), e.message, e.hint);
                }
                continue;
            }
            let mut sub = checker.sibling();
            sub.check_tree(&working);
            merge_new(&mut seen, sub.out, &at, &mut checker.out);
        }
    }
    if photo_text {
        check_resolved_screen(project, stem, screen, &mut checker);
        check_other_form(project, stem, screen, &mut checker);
    }
    checker.out
}

fn project_mentions_photo(project: &Project) -> bool {
    let mentions =
        |value: serde_json::Result<String>| value.is_ok_and(|text| text.contains(PHOTO_PREFIX));
    project
        .screens
        .values()
        .any(|screen| mentions(serde_json::to_string(screen)))
        || project
            .components
            .values()
            .any(|component| mentions(serde_json::to_string(component)))
}

fn check_resolved_screen(project: &Project, stem: &str, screen: &Screen, checker: &mut Checker) {
    if !screen_has_instance(screen) {
        return;
    }
    let resolve = |address: String| {
        let sref = ScreenRef::parse(&address).ok()?;
        resolve_screen_with(project, &sref, None, None, &ResolveOptions::default()).ok()
    };
    #[cfg(test)]
    RESOLVED_PASSES.with(|passes| passes.set(passes.get() + 1));
    let Some(base) = resolve(stem.to_string()) else {
        return;
    };
    let mut sub = checker.sibling();
    sub.check_resolved_photos(&base.root);
    let base_keys: HashSet<Key> = sub.out.iter().map(key).collect();
    checker.out.append(&mut sub.out);
    for name in screen.states.keys() {
        let Some(resolved) = resolve(format!("{stem}@{name}")) else {
            continue;
        };
        let mut sub = checker.sibling();
        sub.check_resolved_photos(&resolved.root);
        for mut d in sub.out {
            if base_keys.contains(&key(&d)) {
                continue;
            }
            d.at = d.at.map(|at| format!("states.{name}.{at}"));
            if let Some(details) = d.details.as_mut() {
                details["state"] = json!(name);
            }
            checker.out.push(d);
        }
    }
}

fn check_status_bar(
    checker: &mut Checker,
    project: &Project,
    setting: &StatusBarSetting,
    at: &str,
) {
    let StatusBarSetting::PerMode(map) = setting else {
        return;
    };
    for mode in map.keys() {
        if !project.tokens.modes.contains(mode) {
            checker.error(
                DiagCode::UnknownMode,
                Some(format!("{at}.{mode}")),
                format!("statusBar key {mode:?} is not a mode declared in tokens.json"),
                list_hint("modes", project.tokens.modes.iter().cloned()),
            );
        }
    }
}

fn device_hint(project: &Project) -> Option<String> {
    let mut ids: Vec<String> = project
        .manifest
        .devices
        .iter()
        .map(|d| d.id.clone())
        .collect();
    ids.extend(builtin_devices().into_iter().map(|d| d.id));
    list_hint("devices", ids.into_iter())
}

fn check_component(
    project: &Project,
    colors: &[(String, Color)],
    stem: &str,
    component: &Component,
) -> Vec<Diagnostic> {
    let mut checker = Checker::new(
        project,
        colors,
        format!("components/{stem}.json"),
        Some(&component.props),
    );
    checker.check_schema(&component.schema);
    checker.check_id(component.id.as_str(), stem);
    for (name, def) in &component.props {
        if def.r#type == PropType::Icon {
            checker.check_icon_prop_value(&def.default, format!("props.{name}.default"));
        }
        if def.r#type == PropType::Color {
            checker.check_color_prop_value(&def.default, format!("props.{name}.default"));
        }
    }
    checker.check_tree(&component.base);

    let base_keys: HashSet<Key> = checker.out.iter().map(key).collect();
    let mut platform_keys = base_keys.clone();
    for (i, rule) in component.variant_rules.iter().enumerate() {
        let at = format!("variantRules[{i}]");
        for (axis, value) in &rule.when {
            match component.variants.get(axis) {
                None => checker.error(
                    DiagCode::UnknownVariant,
                    Some(at.clone()),
                    format!(
                        "rule refers to variant {axis:?}, which this component does not declare"
                    ),
                    list_hint("variants", component.variants.keys().cloned()),
                ),
                Some(allowed) if !allowed.contains(value) => checker.error(
                    DiagCode::UnknownVariantValue,
                    Some(at.clone()),
                    format!(
                        "rule refers to value {value} of variant {axis:?}, which is not listed"
                    ),
                    list_hint("values", allowed.iter().map(Value::to_string)),
                ),
                Some(_) => {}
            }
        }
        let Some(target) = component.base.find(&rule.target) else {
            checker.error(
                DiagCode::UnknownStateTarget,
                Some(at),
                format!(
                    "rule target {:?} is not a node in this component",
                    rule.target
                ),
                None,
            );
            continue;
        };
        match apply_set(target, FileKind::Screen, &["root"], &rule.set) {
            Ok(updated) => {
                let mut sub = checker.sibling();
                sub.check_node(&updated);
                merge_new(&mut base_keys.clone(), sub.out, &at, &mut checker.out);
            }
            Err(e) => {
                checker.error(DiagCode::InvalidOverride, Some(at), e.message, e.hint);
                continue;
            }
        }
        if !rule
            .set
            .iter()
            .any(|(k, v)| platform::writes_platform(k, v))
        {
            continue;
        }
        let together = matching_rules(component, &rule.when);
        let Ok(base) = ruled_base(component, &together) else {
            continue;
        };
        let mut sub = checker.sibling();
        for node in base.find(&rule.target).into_iter().flat_map(Node::walk) {
            sub.check_platform(node, node.id == component.base.id);
        }
        merge_new(&mut platform_keys, sub.out, &at, &mut checker.out);
    }
    checker.out
}

fn variant_groups(component: &Component) -> Vec<Vec<usize>> {
    fn owners(node: &Node, owner: Option<&str>, out: &mut BTreeMap<String, String>) {
        let id = node.id.as_str();
        let own = owner.unwrap_or(id);
        out.insert(id.to_string(), own.to_string());
        let inner = (node.r#type == NodeKind::Instance).then_some(own);
        for child in &node.children {
            owners(child, inner, out);
        }
    }
    let mut owner = BTreeMap::new();
    owners(&component.base, None, &mut owner);
    let rules = &component.variant_rules;
    let moves_children = rules
        .iter()
        .flat_map(|rule| rule.set.keys())
        .any(|path| matches!(path.split('.').next(), Some("children" | "type" | "id")));
    let mut groups: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (index, rule) in rules.iter().enumerate() {
        let group = match owner.get(&rule.target) {
            Some(owner) if !moves_children => owner.as_str(),
            _ => "",
        };
        groups.entry(group).or_default().push(index);
    }
    groups.into_values().collect()
}

const MAX_COMBINATIONS: u64 = 256;

type RuleCase = (Vec<usize>, BTreeMap<String, Value>);

struct RuleCases {
    cases: Vec<RuleCase>,
    sampled_from: Option<u64>,
}

fn group_choices<'a>(
    component: &'a Component,
    group: &[usize],
) -> Vec<(&'a String, Vec<&'a Value>)> {
    let mut axes = Vec::new();
    for (axis, values) in &component.variants {
        let used: Vec<&Value> = group
            .iter()
            .filter_map(|&index| component.variant_rules[index].when.get(axis))
            .collect();
        if used.is_empty() {
            continue;
        }
        let other = values.iter().find(|value| !used.contains(value));
        let choices = values.iter().filter(|value| used.contains(value));
        axes.push((axis, choices.chain(other).collect()));
    }
    axes
}

fn sample_variants(component: &Component) -> impl Iterator<Item = BTreeMap<String, Value>> {
    let each_value = component.variants.iter().flat_map(|(axis, values)| {
        values
            .iter()
            .map(|value| BTreeMap::from([(axis.clone(), value.clone())]))
    });
    let rules = &component.variant_rules;
    let pairs = rules.iter().enumerate().flat_map(move |(index, first)| {
        rules[index + 1..].iter().filter_map(|second| {
            let fits = |(axis, value)| second.when.get(axis).is_none_or(|other| other == value);
            first.when.iter().all(fits).then(|| {
                let mut both = first.when.clone();
                both.extend(second.when.clone());
                both
            })
        })
    });
    let alone = rules.iter().map(|rule| rule.when.clone());
    each_value.chain(alone).chain(pairs)
}

fn rule_combinations(component: &Component) -> RuleCases {
    let groups: Vec<_> = variant_groups(component)
        .iter()
        .map(|group| group_choices(component, group))
        .collect();
    let total = groups.iter().fold(0u64, |sum, axes| {
        sum.saturating_add(axes.iter().fold(1u64, |product, (_, choices)| {
            product.saturating_mul(choices.len() as u64)
        }))
    });
    let mut found: BTreeMap<Vec<usize>, BTreeMap<String, Value>> = BTreeMap::new();
    let mut add = |chosen: BTreeMap<String, Value>| {
        let variant = effective_variant(component, &chosen);
        found
            .entry(matching_rules(component, &variant))
            .or_insert(variant);
        found.len() as u64
    };
    add(BTreeMap::new());
    let sampled = total > MAX_COMBINATIONS;
    if sampled {
        let needed = component.variants.values().map(Vec::len).sum::<usize>()
            + component.variant_rules.len();
        for (index, variant) in sample_variants(component).enumerate() {
            if add(variant) >= MAX_COMBINATIONS && index + 1 >= needed {
                break;
            }
        }
    }
    for axes in groups.iter().filter(|_| !sampled) {
        let mut combos = vec![BTreeMap::new()];
        for (axis, choices) in axes {
            combos = combos
                .iter()
                .flat_map(|combo| {
                    choices.iter().map(move |choice| {
                        let mut next: BTreeMap<String, Value> = combo.clone();
                        next.insert((*axis).clone(), (*choice).clone());
                        next
                    })
                })
                .collect();
        }
        for combo in combos {
            add(combo);
        }
    }
    let mut cases: Vec<RuleCase> = found.into_iter().collect();
    cases.sort_by_key(|(rules, _)| rules.len());
    RuleCases {
        cases,
        sampled_from: sampled.then_some(total),
    }
}

fn sampled_warning(file: &str, name: &str, total: u64, checked: usize) -> Diagnostic {
    Diagnostic {
        severity: Severity::Warning,
        ..form_diagnostic(
            file,
            "variants".to_string(),
            DiagCode::VariantsSampled,
            format!(
                "component {name:?} has {total} variant combinations to check for platform fields; only a sample of {checked} was checked on iOS and Android"
            ),
            Some(
                "every value of every variant was checked, but a failure that needs several variants together can be missed; split the component, or put the rules on separate nodes, to have every combination checked"
                    .to_string(),
            ),
        )
    }
}

fn check_component_forms(project: &Project, name: &str) -> Vec<Diagnostic> {
    let Some(component) = project.components.get(name) else {
        return Vec::new();
    };
    let file = format!("components/{name}.json");
    let mode = project.tokens.modes.first().cloned();
    let mut failed: Vec<(PlatformForm, Vec<usize>)> = Vec::new();
    let mut out = Vec::new();
    let found = rule_combinations(component);
    if let Some(total) = found.sampled_from {
        out.push(sampled_warning(&file, name, total, found.cases.len()));
    }
    for (rules, variant) in found.cases {
        let errors: Vec<(PlatformForm, ProtodactylError)> =
            [PlatformForm::Ios, PlatformForm::Android]
                .into_iter()
                .filter(|form| {
                    !failed.iter().any(|(other, less)| {
                        other == form && less.iter().all(|rule| rules.contains(rule))
                    })
                })
                .filter_map(|form| {
                    component_tree(
                        project,
                        name,
                        &variant,
                        &BTreeMap::new(),
                        mode.clone(),
                        form,
                    )
                    .err()
                    .map(|error| (form, changed_before(error)))
                })
                .collect();
        let both = errors.len() == 2;
        for (form, error) in errors {
            failed.push((form, rules.clone()));
            let label = if both {
                String::new()
            } else {
                format!(" on {}", form.label())
            };
            let axes: Vec<String> = component
                .variants
                .keys()
                .filter(|axis| {
                    rules
                        .iter()
                        .any(|&index| component.variant_rules[index].when.contains_key(*axis))
                })
                .filter_map(|axis| Some(format!("{axis} {}", variant.get(axis)?)))
                .collect();
            let with = if axes.is_empty() {
                String::new()
            } else {
                format!(" with {}", axes.join(", "))
            };
            out.push(form_diagnostic(
                &file,
                rules
                    .last()
                    .map_or("base".to_string(), |last| format!("variantRules[{last}]")),
                DiagCode::InvalidValue,
                format!(
                    "component {name:?}{with} cannot be resolved{label}: {}",
                    error.message
                ),
                error.hint,
            ));
        }
    }
    out
}

fn nested_refs(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::String(s) => {
            if let Ok(t) = TokenRef::parse(s) {
                out.push(t.path().to_string());
            }
        }
        Value::Array(items) => items.iter().for_each(|v| nested_refs(v, out)),
        Value::Object(map) => map.values().for_each(|v| nested_refs(v, out)),
        _ => {}
    }
}

fn check_shadow_value(tokens: &Tokens, path: &str, value: &Value, checker: &mut Checker) {
    if value
        .as_str()
        .is_some_and(|text| TokenRef::parse(text).is_ok())
    {
        return;
    }
    match shadow_layers(value) {
        Err(error) => checker.error(
            DiagCode::InvalidValue,
            Some(path.to_string()),
            format!("shadow token {path:?}: {}", error.message),
            error.hint,
        ),
        Ok(layers) => {
            for layer in layers {
                if let ColorValue::Token(reference) = &layer.color
                    && let Some(target) = tokens.get(reference.path())
                    && target.kind != TokenType::Color
                {
                    checker.error(
                        DiagCode::InvalidValue,
                        Some(path.to_string()),
                        format!(
                            "the color of shadow token {path:?} refers to \"{{{}}}\", which is a {} token, not a color",
                            reference.path(),
                            target.kind.as_str()
                        ),
                        Some("a shadow's color is a hex color or a color token".into()),
                    );
                }
            }
        }
    }
}

fn alias_cycle(tokens: &Tokens, start: &str, mode: Option<&str>) -> Option<Vec<String>> {
    let mut chain = vec![start.to_string()];
    let mut current = start.to_string();
    loop {
        let token = tokens.get(&current)?;
        let value = match &token.value {
            TokenValue::Single(v) => v,
            TokenValue::PerMode(map) => map.get(mode?)?,
        };
        let next = TokenRef::parse(value.as_str()?).ok()?.path().to_string();
        tokens.get(&next)?;
        chain.push(next.clone());
        if next == start {
            return Some(chain);
        }
        if chain[..chain.len() - 1].contains(&next) {
            return None;
        }
        current = next;
    }
}

fn check_tokens(project: &Project) -> Vec<Diagnostic> {
    let tokens = &project.tokens;
    let mut checker = Checker::new(project, &[], "tokens.json".into(), None);
    for (path, token) in tokens.entries() {
        let mut values: Vec<&Value> = Vec::new();
        match &token.value {
            TokenValue::Single(v) => values.push(v),
            TokenValue::PerMode(map) => {
                for mode in &tokens.modes {
                    match map.get(mode) {
                        Some(v) => values.push(v),
                        None => checker.push(
                            Severity::Warning,
                            DiagCode::MissingModeValue,
                            Some(path.clone()),
                            format!("token {path:?} has no value for mode {mode:?}"),
                            Some(format!("add a {mode:?} value or make the value single")),
                        ),
                    }
                }
            }
        }
        if token.kind == TokenType::Shadow {
            for value in &values {
                check_shadow_value(tokens, path, value, &mut checker);
            }
        }
        let mut referenced = Vec::new();
        for value in values {
            nested_refs(value, &mut referenced);
        }
        for target in referenced {
            if tokens.get(&target).is_none() {
                let hint = closest(&target, tokens.entries().keys().map(String::as_str))
                    .map(|c| format!("did you mean \"{{{c}}}\"?"));
                checker.error(
                    DiagCode::UnknownToken,
                    Some(path.clone()),
                    format!("token {path:?} refers to \"{{{target}}}\", which does not exist"),
                    hint,
                );
            }
        }
        let modes: Vec<Option<&str>> = if tokens.modes.is_empty() {
            vec![None]
        } else {
            tokens.modes.iter().map(|m| Some(m.as_str())).collect()
        };
        for mode in modes {
            if let Some(chain) = alias_cycle(tokens, path, mode) {
                checker.error(
                    DiagCode::UnknownToken,
                    Some(path.clone()),
                    format!("token alias cycle: {}", chain.join(" -> ")),
                    None,
                );
            }
        }
    }
    checker.out
}

fn check_manifest(project: &Project) -> Vec<Diagnostic> {
    let manifest = &project.manifest;
    let mut checker = Checker::new(project, &[], "protodactyl.json".into(), None);
    checker.check_schema(&manifest.schema);
    if manifest.device(&manifest.default_device).is_none() {
        let hint = device_hint(project);
        checker.error(
            DiagCode::UnknownDevice,
            Some("defaultDevice".into()),
            format!("device {:?} is not defined", manifest.default_device),
            hint,
        );
    }
    for (i, font) in manifest.fonts.iter().enumerate() {
        for (j, file) in font.files.iter().enumerate() {
            let path = Path::new(file);
            let exists = path
                .components()
                .all(|c| matches!(c, PathComponent::Normal(_)))
                && project.design_dir().join(path).is_file();
            if !exists {
                checker.error(
                    DiagCode::MissingFont,
                    Some(format!("fonts[{i}].files[{j}]")),
                    format!("font file {file:?} for {:?} does not exist", font.family),
                    Some("font files are relative to the design/ folder".into()),
                );
            }
        }
    }
    checker.out
}

fn screen_ref_problem(project: &Project, raw: &str) -> Option<(String, Option<String>)> {
    let parsed = match ScreenRef::parse(raw) {
        Ok(p) => p,
        Err(e) => return Some((e.message, e.hint)),
    };
    let Some(screen) = project.screens.get(parsed.screen.as_str()) else {
        return Some((
            format!("screen {:?} does not exist", parsed.screen.as_str()),
            list_hint("screens", project.screens.keys().cloned()),
        ));
    };
    match &parsed.state {
        Some(state) if !screen.states.contains_key(state.as_str()) => Some((
            format!(
                "screen {:?} has no state {:?}",
                parsed.screen.as_str(),
                state.as_str()
            ),
            list_hint("states", screen.states.keys().cloned()),
        )),
        _ => None,
    }
}

fn flow_source_problem(project: &Project, from: &crate::id::NodeAddress) -> Option<String> {
    let Some(screen) = project.screens.get(from.screen.as_str()) else {
        return Some(format!("screen {:?} does not exist", from.screen.as_str()));
    };
    let mut segments = from.path.iter();
    let first = segments.next()?;
    let Some(mut node) = screen
        .root
        .find(first.as_str())
        .or_else(|| screen.find_state_added(first.as_str()))
    else {
        return Some(format!(
            "node {:?} does not exist in screen {:?}",
            first.as_str(),
            from.screen.as_str()
        ));
    };
    for segment in segments {
        let component = node
            .component
            .as_ref()
            .and_then(|name| project.components.get(name));
        let Some(component) = component else {
            return Some(format!(
                "node {:?} is not an instance of a known component, so it has no child {:?}",
                node.id.as_str(),
                segment.as_str()
            ));
        };
        match component.base.find(segment.as_str()) {
            Some(next) => node = next,
            None => {
                return Some(format!(
                    "component {:?} has no node {:?}",
                    component.id.as_str(),
                    segment.as_str()
                ));
            }
        }
    }
    None
}

fn check_flows(project: &Project) -> Vec<Diagnostic> {
    use crate::flows::Action;
    let flows = &project.flows;
    let mut checker = Checker::new(project, &[], "flows.json".into(), None);
    checker.check_schema(&flows.schema);
    if let Some(start) = &flows.start
        && let Some((message, hint)) = screen_ref_problem(project, start)
    {
        checker.error(
            DiagCode::UnknownFlowTarget,
            Some("start".into()),
            message,
            hint,
        );
    }
    for (i, link) in flows.links.iter().enumerate() {
        if let Some(problem) = flow_source_problem(project, &link.from) {
            checker.error(
                DiagCode::UnknownFlowSource,
                Some(format!("links[{i}].from")),
                format!("{}: {problem}", link.from),
                None,
            );
        }
        let (field, missing) = match link.action {
            Action::Navigate | Action::Overlay => ("to", link.to.is_none()),
            Action::OpenUrl => ("url", link.url.is_none()),
            Action::SetState => ("state", link.state.is_none()),
            Action::Back | Action::CloseOverlay => ("", false),
        };
        if missing {
            checker.error(
                DiagCode::MissingFlowField,
                Some(format!("links[{i}]")),
                format!("link {i} needs a \"{field}\" for this action"),
                None,
            );
        }
        if let Some(transition) = &link.transition {
            checker.check_transition(i, transition);
        }
        if link.action == Action::SetState
            && let Some(state) = &link.state
            && let Some(screen) = project.screens.get(link.from.screen.as_str())
            && !screen.states.contains_key(state)
        {
            checker.error(
                DiagCode::UnknownFlowTarget,
                Some(format!("links[{i}]")),
                format!(
                    "screen {:?} has no state {state:?}",
                    link.from.screen.as_str()
                ),
                list_hint("states", screen.states.keys().cloned()),
            );
        }
        if matches!(link.action, Action::Navigate | Action::Overlay)
            && let Some(to) = &link.to
            && let Some((message, hint)) = screen_ref_problem(project, to)
        {
            checker.error(
                DiagCode::UnknownFlowTarget,
                Some(format!("links[{i}].to")),
                message,
                hint,
            );
        }
    }
    checker.out
}

fn default_mode_colors(tokens: &Tokens) -> Vec<(String, Color)> {
    tokens
        .entries()
        .iter()
        .filter(|(_, t)| t.kind == TokenType::Color)
        .filter_map(|(path, _)| {
            let value = tokens.resolve(path, None).ok()?;
            let color = Color::parse_hex(value.as_str()?).ok()?;
            Some((path.clone(), color))
        })
        .collect()
}

pub fn validate(project: &Project) -> Vec<Diagnostic> {
    let colors = default_mode_colors(&project.tokens);
    let photo_text = project_mentions_photo(project);
    let mut all = check_manifest(project);
    all.extend(check_tokens(project));
    all.extend(check_flows(project));
    all.extend(crate::flow_start::check_flow_start(project));
    for (stem, screen) in &project.screens {
        all.extend(check_screen(project, &colors, stem, screen, photo_text));
    }
    for (stem, component) in &project.components {
        all.extend(check_component(project, &colors, stem, component));
    }
    all.extend(check_hidden_roots(project));
    all.extend(check_forms(project, &all));
    let mut seen = HashSet::new();
    all.retain(|d| seen.insert((d.file.clone(), key(d))));
    all.sort_by(|a, b| (&a.file, &a.at).cmp(&(&b.file, &b.at)));
    all
}

fn renamed_in_state(ov: &Override) -> Option<&str> {
    if ov.op != OverrideOp::Set {
        return None;
    }
    ov.set.iter().find_map(|(key, value)| {
        if key == "id" {
            return (value.as_str() != Some(ov.target.as_str())).then_some(ov.target.as_str());
        }
        (key.starts_with("children.") && key.ends_with(".id")).then_some(key.as_str())
    })
}

fn hiding_override(screen: &Screen, state: &str) -> Option<usize> {
    screen
        .states
        .get(state)?
        .overrides
        .iter()
        .rposition(|ov| ov.target == screen.root.id.as_str() && ov.set.contains_key("visible"))
}

fn hidden_root_place(screen: &Screen, state: Option<&str>, forms: &[PlatformForm]) -> String {
    let id = screen.root.id.as_str();
    if let Some(name) = state {
        return match hiding_override(screen, name) {
            Some(index) => format!("states.{name}.overrides[{index}]"),
            None => format!("states.{name}"),
        };
    }
    let set = forms.iter().find(|form| {
        screen
            .root
            .platform_set_for(**form)
            .is_some_and(|set| set.contains_key("visible"))
    });
    match set {
        Some(form) => format!("{id}.platformSet.{}.visible", form.key()),
        None if screen.root.visible.is_some() => format!("{id}.visible"),
        None => id.to_string(),
    }
}

fn check_hidden_roots(project: &Project) -> Vec<Diagnostic> {
    let options = ResolveOptions::default();
    let mut out = Vec::new();
    for (stem, screen) in &project.screens {
        let root = &screen.root;
        let may_hide = root.visible == Some(false)
            || root.r#type == NodeKind::Instance
            || root
                .platform_set
                .values()
                .any(|set| set.contains_key("visible"))
            || screen
                .states
                .keys()
                .any(|name| hiding_override(screen, name).is_some());
        if !may_hide {
            continue;
        }
        let mut in_base: Vec<PlatformForm> = Vec::new();
        let states = screen.states.keys().map(|name| Some(name.as_str()));
        for state in std::iter::once(None).chain(states) {
            let address = match state {
                Some(name) => format!("{stem}@{name}"),
                None => stem.clone(),
            };
            let Ok(sref) = ScreenRef::parse(&address) else {
                continue;
            };
            let own = state.is_some_and(|name| hiding_override(screen, name).is_some());
            let hidden: Vec<PlatformForm> = [PlatformForm::Ios, PlatformForm::Android]
                .into_iter()
                .filter(|form| own || !in_base.contains(form))
                .filter(|form| {
                    let device = platform::device_of_form(project, *form);
                    resolve_screen_with(project, &sref, None, Some(&device), &options)
                        .is_ok_and(|resolved| !resolved.root.visible)
                })
                .collect();
            if state.is_none() {
                in_base.clone_from(&hidden);
            }
            if hidden.is_empty() {
                continue;
            }
            let labels: Vec<&str> = hidden.iter().map(|form| form.label()).collect();
            out.push(form_diagnostic(
                &format!("screens/{stem}.json"),
                hidden_root_place(screen, state, &hidden),
                DiagCode::InvalidValue,
                format!(
                    "the root of screen {address:?} is hidden on {}, so the screen cannot be drawn there",
                    labels.join(" and ")
                ),
                Some(
                    "keep the screen root visible and hide its children instead; to show less, put them in one frame and hide that"
                        .to_string(),
                ),
            ));
        }
    }
    out
}

fn form_error(
    project: &Project,
    address: &str,
    device: &str,
    options: &ResolveOptions,
) -> Option<ProtodactylError> {
    let sref = ScreenRef::parse(address).ok()?;
    resolve_screen_with(project, &sref, None, Some(device), options)
        .err()
        .map(changed_before)
}

fn changed_before(mut error: ProtodactylError) -> ProtodactylError {
    if error.hint.as_deref() == Some(platform::RUN_VALIDATE_HINT) {
        error.hint = Some(platform::CHANGED_BEFORE_HINT.to_string());
    }
    error
}

fn culprit_override(
    project: &Project,
    stem: &str,
    state: &str,
    device: &str,
    options: &ResolveOptions,
) -> Option<(usize, ProtodactylError)> {
    let all = &project.screens.get(stem)?.states.get(state)?.overrides;
    let mut copy = project.clone();
    for count in 0..=all.len() {
        copy.screens.get_mut(stem)?.states.get_mut(state)?.overrides = all[..count].to_vec();
        if let Some(error) = form_error(&copy, &format!("{stem}@{state}"), device, options) {
            return Some((count.checked_sub(1)?, error));
        }
    }
    None
}

fn clashing_in<'a>(root: &'a Node, ov: &Override, form: PlatformForm) -> Option<&'a String> {
    let head = |path: &str| path.split('.').next().map(str::to_string);
    let set = root.find(&ov.target)?.platform_set_for(form)?;
    set.keys()
        .find(|path| ov.set.keys().any(|over| head(over) == head(path)))
}

fn clashing_path(root: &Node, ov: &Override) -> Option<String> {
    [PlatformForm::Ios, PlatformForm::Android]
        .into_iter()
        .find_map(|form| {
            clashing_in(root, ov, form).map(|path| format!("platformSet.{}.{path}", form.key()))
        })
}

fn set_clash_hint(
    screen: &Screen,
    ov: &Override,
    form: PlatformForm,
    own: Option<String>,
) -> String {
    let key = form.key();
    let added = || {
        screen
            .state_added_nodes()
            .find_map(|(_, node)| clashing_in(node, ov, form))
    };
    match clashing_in(&screen.root, ov, form).or_else(added) {
        Some(path) => format!(
            "platformSet.{key}.{path} on {:?} changes it on {}, and this override then fails on that form; override a field that exists on both platforms, or change platformSet.{key}.{path}",
            ov.target,
            form.label()
        ),
        None => own.unwrap_or_else(|| {
            format!(
                "the state resolves on {} up to this override; change the override so that it fits both platforms",
                form.other().label()
            )
        }),
    }
}

fn form_diagnostic(
    file: &str,
    at: String,
    code: DiagCode,
    message: String,
    hint: Option<String>,
) -> Diagnostic {
    Diagnostic {
        severity: Severity::Error,
        code,
        file: file.to_string(),
        at: Some(at),
        message,
        hint,
        details: None,
    }
}

fn check_forms(project: &Project, found: &[Diagnostic]) -> Vec<Diagnostic> {
    let broken = |file: &str| {
        found
            .iter()
            .any(|d| d.severity == Severity::Error && d.file == file)
    };
    let mut broken_components: BTreeSet<String> = project
        .components
        .keys()
        .filter(|name| broken(&format!("components/{name}.json")))
        .cloned()
        .collect();
    let mut out = Vec::new();
    let mut components: Vec<(&String, Reach)> = project
        .components
        .keys()
        .map(|name| (name, Reach::of_component(project, name)))
        .filter(|(_, reach)| reach.platform)
        .collect();
    components.sort_by_key(|(_, reach)| reach.components.len());
    for (name, reach) in components {
        if reach.components.is_disjoint(&broken_components) {
            let failures = check_component_forms(project, name);
            if failures.iter().any(|d| d.severity == Severity::Error) {
                broken_components.insert(name.clone());
            }
            out.extend(failures);
        }
    }
    let options = ResolveOptions::default();
    for (stem, screen) in &project.screens {
        let file = format!("screens/{stem}.json");
        let reach = Reach::of_screen(project, screen);
        if broken(&file) || !reach.platform || !reach.components.is_disjoint(&broken_components) {
            continue;
        }
        let mut base_failed: Vec<PlatformForm> = Vec::new();
        let forms = [PlatformForm::Ios, PlatformForm::Android]
            .map(|form| (form, platform::device_of_form(project, form)));
        let mut addresses = vec![stem.clone()];
        addresses.extend(screen.states.keys().map(|name| format!("{stem}@{name}")));
        for address in addresses {
            let state = address.split_once('@').map(|(_, name)| name.to_string());
            let failures: Vec<(PlatformForm, &String, ProtodactylError)> = forms
                .iter()
                .filter_map(|(form, device)| {
                    form_error(project, &address, device, &options).map(|e| (*form, device, e))
                })
                .collect();
            if failures.is_empty() {
                continue;
            }
            let both = failures.len() == forms.len();
            if state.is_none() {
                base_failed.extend(failures.iter().map(|(form, ..)| *form));
            }
            for (form, device, error) in failures {
                if state.is_some() && base_failed.contains(&form) {
                    continue;
                }
                let label = if both {
                    String::new()
                } else {
                    format!(" on {}", form.label())
                };
                let culprit = state.as_deref().filter(|_| !both).and_then(|name| {
                    culprit_override(project, stem, name, device, &options)
                        .map(|(index, e)| (name, index, e))
                });
                out.push(match (culprit, state.as_deref()) {
                    (Some((name, index, e)), _) => {
                        let ov = &screen.states[name].overrides[index];
                        form_diagnostic(
                            &file,
                            format!("states.{name}.overrides[{index}]"),
                            DiagCode::InvalidOverride,
                            format!(
                                "override of {:?} fails on {}: {}",
                                ov.target,
                                form.label(),
                                e.message
                            ),
                            Some(set_clash_hint(screen, ov, form, e.hint)),
                        )
                    }
                    (None, Some(name)) => form_diagnostic(
                        &file,
                        format!("states.{name}"),
                        DiagCode::InvalidOverride,
                        format!(
                            "state {name:?} cannot be resolved{label}: {}",
                            error.message
                        ),
                        error.hint,
                    ),
                    (None, None) => form_diagnostic(
                        &file,
                        "root".to_string(),
                        DiagCode::InvalidValue,
                        format!(
                            "screen {stem:?} cannot be resolved{label}: {}",
                            error.message
                        ),
                        error.hint,
                    ),
                });
            }
        }
    }
    out
}

fn check_other_form(project: &Project, stem: &str, screen: &Screen, checker: &mut Checker) {
    if !screen_has_instance(screen) || !platform::uses_platform_fields(project, screen) {
        return;
    }
    let Some(device) = platform::other_form_builtin(project, screen) else {
        return;
    };
    let resolve = |address: String| {
        let sref = ScreenRef::parse(&address).ok()?;
        resolve_screen_with(
            project,
            &sref,
            None,
            Some(&device),
            &ResolveOptions::default(),
        )
        .ok()
    };
    #[cfg(test)]
    RESOLVED_PASSES.with(|passes| passes.set(passes.get() + 1));
    let Some(base) = resolve(stem.to_string()) else {
        return;
    };
    let existing: HashSet<Key> = checker.out.iter().map(key).collect();
    let mut found = Vec::new();
    let mut sub = checker.sibling();
    sub.check_resolved_photos(&base.root);
    let base_keys: HashSet<Key> = sub.out.iter().map(key).collect();
    found.append(&mut sub.out);
    for name in screen.states.keys() {
        let Some(resolved) = resolve(format!("{stem}@{name}")) else {
            continue;
        };
        let mut sub = checker.sibling();
        sub.check_resolved_photos(&resolved.root);
        for mut d in sub.out {
            if base_keys.contains(&key(&d)) {
                continue;
            }
            d.at = d.at.map(|at| format!("states.{name}.{at}"));
            if let Some(details) = d.details.as_mut() {
                details["state"] = json!(name);
            }
            found.push(d);
        }
    }
    checker
        .out
        .extend(found.into_iter().filter(|d| !existing.contains(&key(d))));
}

#[cfg(test)]
thread_local! {
    static RESOLVED_PASSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flows_demo() -> Project {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/flows-demo");
        Project::load(&dir).unwrap()
    }

    fn passes() -> usize {
        RESOLVED_PASSES.with(std::cell::Cell::get)
    }

    #[test]
    fn a_project_without_photo_text_never_runs_the_resolved_pass() {
        let project = flows_demo();
        assert!(project.screens.values().any(screen_has_instance));
        let before = passes();
        validate(&project);
        assert_eq!(passes(), before);
    }

    #[test]
    fn platform_fields_without_photo_text_do_not_start_a_resolved_photo_pass() {
        let mut project = flows_demo();
        let screen = project
            .screens
            .values_mut()
            .find(|screen| screen_has_instance(screen))
            .unwrap();
        screen.root.children[0].platform = Some(PlatformForm::Android);
        let before = passes();
        validate(&project);
        assert_eq!(passes(), before);
    }

    #[test]
    fn photo_text_in_a_component_default_turns_the_resolved_pass_on() {
        let mut project = flows_demo();
        let component: Component = serde_json::from_value(serde_json::json!({
            "schema": "protodactyl/1",
            "id": "dish",
            "props": { "pic": { "type": "text", "default": "photo:food" } },
            "base": { "id": "dish", "type": "frame" }
        }))
        .unwrap();
        project.components.insert("dish".to_string(), component);
        let before = passes();
        validate(&project);
        assert!(passes() > before);
    }
}
