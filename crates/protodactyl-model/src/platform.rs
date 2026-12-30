use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::component::Component;
use crate::devices::{DeviceProfile, Platform, builtin_devices};
use crate::error::{ErrorCode, ProtodactylError, Result};
use crate::id::ScreenRef;
use crate::node::{Node, NodeKind};
use crate::path::apply_set;
use crate::project::Project;
use crate::resolve::{
    OverrideReplay, ResolveOptions, ResolvedNode, ResolvedScreen, effective_variant,
    matching_rules, resolve_unallocated, ruled_base,
};
use crate::schema::FileKind;
use crate::screen::{Override, OverrideOp, Screen};

pub const REFUSED_PATHS: [&str; 7] = [
    "id",
    "type",
    "children",
    "component",
    "slot",
    "platform",
    "platformSet",
];

pub const ROOT_HINT: &str = "the screen root exists on every platform; put platform on a child";

pub const COMPONENT_ROOT_HINT: &str = "a component's root exists wherever its instance does; put platform on the instance or on a child";

const INSTANCE_EFFECTIVE: [&str; 11] = [
    "name",
    "size",
    "position",
    "constraints",
    "visible",
    "opacity",
    "motion",
    "role",
    "notes",
    "props",
    "variant",
];

pub const KEYS_HINT: &str = "platformSet keys are ios and android";

pub const STATE_PLATFORM_HINT: &str = "override the field itself in the state: it then applies on both platforms; a per-platform value inside a state is not supported";

pub(crate) const RUN_VALIDATE_HINT: &str =
    "run protodactyl validate: it lists the node and the path in the set";

pub(crate) const CHANGED_BEFORE_HINT: &str = "the set fits the node as written, so a variant rule of its component changed the node first; change that rule or the set";

pub const STATE_CHILDREN_HINT: &str = "a child that differs per platform enters a state with \"op\": \"add\" or \"op\": \"replace\", and that node may carry platform and platformSet";

enum Written<'a> {
    Platform,
    Component(&'a str),
    Children(Vec<Node>),
    Other,
}

fn written<'a>(path: &str, value: &'a Value) -> Written<'a> {
    let (first, rest) = match path.split_once('.') {
        Some((first, rest)) => (first, Some(rest)),
        None => (path, None),
    };
    match (first, rest) {
        ("platform" | "platformSet", _) => Written::Platform,
        ("component", None) => value.as_str().map_or(Written::Other, Written::Component),
        ("children", None) => {
            Written::Children(serde_json::from_value(value.clone()).unwrap_or_default())
        }
        ("children", Some(rest)) => match rest.split_once('.') {
            Some((_, inner)) => written(inner, value),
            None => Written::Children(serde_json::from_value(value.clone()).into_iter().collect()),
        },
        _ => Written::Other,
    }
}

pub(crate) fn writes_platform(path: &str, value: &Value) -> bool {
    match written(path, value) {
        Written::Platform => true,
        Written::Children(nodes) => nodes.iter().flat_map(Node::walk).any(node_uses_platform),
        Written::Component(_) | Written::Other => false,
    }
}

pub fn state_platform_key(ov: &Override) -> Option<(&str, &'static str)> {
    if ov.op != OverrideOp::Set {
        return None;
    }
    let (key, value) = ov
        .set
        .iter()
        .find(|(key, value)| writes_platform(key, value))?;
    let hint = match written(key, value) {
        Written::Children(_) => STATE_CHILDREN_HINT,
        _ => STATE_PLATFORM_HINT,
    };
    Some((key.as_str(), hint))
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum PlatformForm {
    Ios,
    Android,
}

impl PlatformForm {
    pub fn of(device: Platform) -> PlatformForm {
        match device {
            Platform::Android => PlatformForm::Android,
            Platform::Ios | Platform::Web => PlatformForm::Ios,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            PlatformForm::Ios => "ios",
            PlatformForm::Android => "android",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            PlatformForm::Ios => "iOS",
            PlatformForm::Android => "Android",
        }
    }

    pub fn other(self) -> PlatformForm {
        match self {
            PlatformForm::Ios => PlatformForm::Android,
            PlatformForm::Android => PlatformForm::Ios,
        }
    }

    pub fn parse(key: &str) -> Option<PlatformForm> {
        match key {
            "ios" => Some(PlatformForm::Ios),
            "android" => Some(PlatformForm::Android),
            _ => None,
        }
    }
}

fn node_uses_platform(node: &Node) -> bool {
    node.platform.is_some() || !node.platform_set.is_empty()
}

pub(crate) struct Reach<'a> {
    project: &'a Project,
    pub(crate) components: BTreeSet<String>,
    pub(crate) platform: bool,
}

impl<'a> Reach<'a> {
    fn new(project: &'a Project) -> Self {
        Reach {
            project,
            components: BTreeSet::new(),
            platform: false,
        }
    }

    pub(crate) fn of_screen(project: &'a Project, screen: &Screen) -> Self {
        let mut reach = Reach::new(project);
        reach.tree(&screen.root);
        for ov in screen.states.values().flat_map(|s| s.overrides.iter()) {
            if let Some(node) = &ov.node {
                reach.tree(node);
            }
            reach.set(&ov.set);
        }
        reach
    }

    pub(crate) fn of_component(project: &'a Project, name: &str) -> Self {
        let mut reach = Reach::new(project);
        reach.component(name);
        reach
    }

    fn component(&mut self, name: &str) {
        if !self.components.insert(name.to_string()) {
            return;
        }
        let project = self.project;
        let Some(component) = project.components.get(name) else {
            return;
        };
        self.tree(&component.base);
        for rule in &component.variant_rules {
            self.set(&rule.set);
        }
    }

    fn tree(&mut self, root: &Node) {
        for node in root.walk() {
            self.platform |= node_uses_platform(node);
            if let Some(name) = &node.component {
                self.component(name);
            }
        }
    }

    fn set(&mut self, set: &BTreeMap<String, Value>) {
        for (path, value) in set {
            match written(path, value) {
                Written::Platform => self.platform = true,
                Written::Component(name) => self.component(name),
                Written::Children(nodes) => nodes.iter().for_each(|node| self.tree(node)),
                Written::Other => {}
            }
        }
    }
}

pub fn uses_platform_fields(project: &Project, screen: &Screen) -> bool {
    Reach::of_screen(project, screen).platform
}

fn has_effect(node: &Node, path: &str) -> bool {
    let first = path.split('.').next().unwrap_or("");
    !REFUSED_PATHS.contains(&first)
        && (node.r#type != NodeKind::Instance || INSTANCE_EFFECTIVE.contains(&first))
}

fn really_differs(node: &Node) -> bool {
    if node.platform.is_some() {
        return true;
    }
    let effective = |form: PlatformForm| -> BTreeMap<String, Value> {
        node.platform_set_for(form)
            .into_iter()
            .flatten()
            .filter(|(path, _)| has_effect(node, path))
            .map(|(path, value)| (path.clone(), value.clone()))
            .collect()
    };
    let [ios, android] = [PlatformForm::Ios, PlatformForm::Android].map(effective);
    if ios == android {
        return false;
    }
    let shown = |set: &BTreeMap<String, Value>| {
        apply_set(&probe_node(node), FileKind::Screen, &["root"], set).ok()
    };
    shown(&ios) != shown(&android)
}

struct Differing<'a> {
    project: &'a Project,
    visited: BTreeSet<(String, Vec<usize>)>,
    nodes: BTreeSet<(String, String)>,
}

impl<'a> Differing<'a> {
    fn new(project: &'a Project) -> Self {
        Differing {
            project,
            visited: BTreeSet::new(),
            nodes: BTreeSet::new(),
        }
    }

    fn tree(&mut self, file: &str, node: &Node, inside_only: bool) {
        if inside_only || really_differs(node) {
            self.nodes
                .insert((file.to_string(), node.id.as_str().to_string()));
        }
        let project = self.project;
        if let Some(name) = node.component.as_deref()
            && let Some(component) = project.components.get(name)
        {
            let variant = effective_variant(component, &node.variant);
            self.component(name, component, matching_rules(component, &variant));
        }
        let inside = inside_only || node.platform.is_some();
        for child in &node.children {
            self.tree(file, child, inside);
        }
    }

    fn component(&mut self, name: &str, component: &Component, rules: Vec<usize>) {
        if !self.visited.insert((name.to_string(), rules.clone())) {
            return;
        }
        if let Ok(base) = ruled_base(component, &rules) {
            self.tree(name, &base, false);
        }
    }
}

fn screen_tree(project: &Project, screen: &Screen, state: Option<&str>) -> Node {
    let mut root = screen.root.clone();
    let Some((name, state)) = state.and_then(|name| screen.states.get_key_value(name)) else {
        return root;
    };
    let mut replay = OverrideReplay::new(Some(project), screen.id.as_str(), name);
    for ov in &state.overrides {
        if replay.apply(&mut root, ov).is_err() {
            break;
        }
        for form in [PlatformForm::Ios, PlatformForm::Android] {
            forget_overridden(&mut root, ov, Some(form));
        }
    }
    root
}

pub fn differing_nodes(project: &Project, screen: &Screen, state: Option<&str>) -> usize {
    let mut differing = Differing::new(project);
    differing.tree("", &screen_tree(project, screen, state), false);
    differing.nodes.len()
}

fn component_differing_nodes(project: &Project, name: &str, component: &Component) -> usize {
    let mut differing = Differing::new(project);
    differing.component(name, component, Vec::new());
    for rule in 0..component.variant_rules.len() {
        differing.component(name, component, vec![rule]);
    }
    differing.nodes.len()
}

fn wrap(node: &Node, form: PlatformForm, error: ProtodactylError) -> ProtodactylError {
    let message = format!(
        "node {:?}: platformSet.{}: {}",
        node.id.as_str(),
        form.key(),
        error.message
    );
    let wrapped = ProtodactylError::new(ErrorCode::InvalidValue, message);
    wrapped.with_hint(error.hint.unwrap_or_else(|| RUN_VALIDATE_HINT.to_string()))
}

fn apply_tree(node: &mut Node, form: PlatformForm, kind: FileKind, is_root: bool) -> Result<()> {
    if !is_root && node.platform.is_some_and(|only| only != form) {
        return Ok(());
    }
    if let Some(set) = node.platform_set_for(form).filter(|set| !set.is_empty()) {
        let set = set.clone();
        let children = std::mem::take(&mut node.children);
        let base: &[&str] = match kind {
            FileKind::Component => &["base"],
            _ => &["root"],
        };
        let outcome = match set
            .keys()
            .find(|key| REFUSED_PATHS.contains(&key.split('.').next().unwrap_or("")))
        {
            Some(key) => Err(ProtodactylError::new(
                ErrorCode::InvalidValue,
                format!("{key:?} cannot be changed for one platform"),
            )),
            None => apply_set(&*node, kind, base, &set),
        };
        match outcome {
            Ok(applied) => *node = applied,
            Err(error) => return Err(wrap(node, form, error)),
        }
        node.children = children;
    }
    for child in &mut node.children {
        apply_tree(child, form, kind, false)?;
    }
    Ok(())
}

pub(crate) fn apply_form(
    root: &mut Node,
    form: Option<PlatformForm>,
    kind: FileKind,
) -> Result<()> {
    match form {
        Some(form) => apply_tree(root, form, kind, true),
        None => Ok(()),
    }
}

fn filter_children(node: &mut Node, form: PlatformForm) {
    node.children
        .retain(|child| child.platform.is_none_or(|only| only == form));
    for child in &mut node.children {
        filter_children(child, form);
    }
}

pub(crate) fn filter_form(root: &mut Node, form: Option<PlatformForm>) {
    if let Some(form) = form {
        filter_children(root, form);
    }
}

pub(crate) fn prepare_override<'a>(
    ov: &'a Override,
    form: Option<PlatformForm>,
) -> Result<Cow<'a, Override>> {
    let Some(form) = form else {
        return Ok(Cow::Borrowed(ov));
    };
    let carries = matches!(ov.op, OverrideOp::Add | OverrideOp::Replace)
        && ov
            .node
            .as_ref()
            .is_some_and(|node| node.walk().any(|n| !n.platform_set.is_empty()));
    if !carries {
        return Ok(Cow::Borrowed(ov));
    }
    let mut prepared = ov.clone();
    if let Some(node) = prepared.node.as_mut() {
        apply_tree(node, form, FileKind::Screen, false)?;
    }
    Ok(Cow::Owned(prepared))
}

fn instance_overrides(instance: &Value, path: &str) -> bool {
    let mut segments = path.split('.');
    let first = segments.next().unwrap_or("");
    if !INSTANCE_EFFECTIVE.contains(&first) || matches!(first, "props" | "variant") {
        return false;
    }
    let Some(field) = instance.get(first) else {
        return false;
    };
    let parts: &[&str] = match first {
        "size" => &["w", "h"],
        "motion" => &["enter", "loop", "press"],
        _ => return true,
    };
    match segments.next() {
        Some(part) => field.get(part).is_some(),
        None => parts.iter().all(|part| field.get(part).is_some()),
    }
}

pub(crate) fn prepare_base(
    base: &mut Node,
    instance: &Node,
    form: Option<PlatformForm>,
) -> Result<()> {
    let Some(form) = form else {
        return Ok(());
    };
    apply_tree(base, form, FileKind::Component, true)?;
    filter_children(base, form);
    base.platform = instance.platform;
    let mut applied: BTreeMap<String, Value> =
        base.platform_set_for(form).cloned().unwrap_or_default();
    if !applied.is_empty() {
        let written = serde_json::to_value(instance).unwrap_or_default();
        applied.retain(|path, _| !instance_overrides(&written, path));
    }
    if let Some(set) = instance.platform_set_for(form) {
        applied.extend(
            set.iter()
                .filter(|(path, _)| has_effect(instance, path))
                .map(|(path, value)| (path.clone(), value.clone())),
        );
    }
    base.platform_set.clear();
    if !applied.is_empty() {
        base.platform_set.insert(form.key().to_string(), applied);
    }
    Ok(())
}

pub(crate) fn forget_overridden(root: &mut Node, ov: &Override, form: Option<PlatformForm>) {
    let Some(form) = form else {
        return;
    };
    if ov.op != OverrideOp::Set {
        return;
    }
    let Some(node) = root.find_mut(&ov.target) else {
        return;
    };
    let Some(set) = node.platform_set_for_mut(form) else {
        return;
    };
    set.retain(|path, _| {
        !ov.set.keys().any(|over| {
            path == over
                || path
                    .strip_prefix(over.as_str())
                    .is_some_and(|rest| rest.starts_with('.'))
        })
    });
}

pub(crate) fn applied_paths(node: &Node, form: Option<PlatformForm>) -> Vec<String> {
    form.and_then(|form| node.platform_set_for(form))
        .map(|set| set.keys().cloned().collect())
        .unwrap_or_default()
}

pub fn resolve_neutral(
    project: &Project,
    sref: &ScreenRef,
    mode: Option<&str>,
    device: Option<&str>,
    opts: &ResolveOptions,
) -> Result<ResolvedScreen> {
    resolve_unallocated(project, sref, mode, device, opts, true)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatformProblem {
    pub at: String,
    pub message: String,
    pub hint: String,
}

fn refused_hint(first: &str, form: PlatformForm) -> String {
    match first {
        "platformSet" => format!(
            "platformSet cannot contain platformSet; write the paths directly under platformSet.{}",
            form.key()
        ),
        "platform" => format!(
            "platform is a field of the node itself; write \"platform\": \"{}\" on the node, outside platformSet",
            form.key()
        ),
        "children" => format!(
            "platformSet changes properties of this node; to differ per platform, put platform on the child nodes (\"platform\": \"{}\")",
            form.key()
        ),
        _ => format!(
            "platformSet changes properties; to keep a node on one platform only, use \"platform\": \"{}\"",
            form.key()
        ),
    }
}

fn probe_node(node: &Node) -> Node {
    let mut probe = node.clone();
    probe.children.clear();
    probe.platform_set.clear();
    probe
}

pub fn platform_problems(node: &Node, is_root: bool, in_component: bool) -> Vec<PlatformProblem> {
    let id = node.id.as_str();
    let mut found = Vec::new();
    if is_root && node.platform.is_some() {
        let (message, hint) = if in_component {
            (
                format!("component root {id:?} cannot have \"platform\""),
                COMPONENT_ROOT_HINT,
            )
        } else {
            (
                format!("the screen root {id:?} cannot have \"platform\""),
                ROOT_HINT,
            )
        };
        found.push(PlatformProblem {
            at: format!("{id}.platform"),
            message,
            hint: hint.to_string(),
        });
    }
    for (key, set) in &node.platform_set {
        let Some(form) = PlatformForm::parse(key) else {
            found.push(PlatformProblem {
                at: format!("{id}.platformSet.{key}"),
                message: format!("platformSet on node {id:?} has an unknown key {key:?}"),
                hint: KEYS_HINT.to_string(),
            });
            continue;
        };
        for path in set.keys() {
            let first = path.split('.').next().unwrap_or("");
            if REFUSED_PATHS.contains(&first) {
                found.push(PlatformProblem {
                    at: format!("{id}.platformSet.{key}.{path}"),
                    message: format!(
                        "platformSet.{key}: {path:?} cannot be changed for one platform"
                    ),
                    hint: refused_hint(first, form),
                });
            }
        }
        let allowed = allowed_paths(set);
        let Err(together) = apply_set(&probe_node(node), FileKind::Screen, &["root"], &allowed)
        else {
            continue;
        };
        let before = found.len();
        for (path, value) in &allowed {
            let at = format!("{id}.platformSet.{key}.{path}");
            let one = BTreeMap::from([(path.clone(), value.clone())]);
            if let Err(error) = apply_set(&probe_node(node), FileKind::Screen, &["root"], &one) {
                found.push(PlatformProblem {
                    at,
                    message: format!("platformSet.{key}: {}", error.message),
                    hint: error.hint.unwrap_or_else(|| {
                        format!("see protodactyl schema node for the type of \"{path}\"")
                    }),
                });
            }
        }
        if found.len() == before {
            let paths: Vec<&str> = allowed.keys().map(String::as_str).collect();
            found.push(PlatformProblem {
                at: format!("{id}.platformSet.{key}"),
                message: format!("platformSet.{key}: {}", together.message),
                hint: format!(
                    "each path is valid alone, but {} do not fit together; they are applied in this order: change or remove one of them",
                    paths.join(", ")
                ),
            });
        }
    }
    found
}

fn allowed_paths(set: &BTreeMap<String, Value>) -> BTreeMap<String, Value> {
    set.iter()
        .filter(|(path, _)| !REFUSED_PATHS.contains(&path.split('.').next().unwrap_or("")))
        .map(|(path, value)| (path.clone(), value.clone()))
        .collect()
}

pub fn form_path_node(node: &Node, path: &str, value: &Value) -> Option<Node> {
    let one = allowed_paths(&BTreeMap::from([(path.to_string(), value.clone())]));
    if one.is_empty() {
        return None;
    }
    apply_set(&probe_node(node), FileKind::Screen, &["root"], &one).ok()
}

pub fn form_node(node: &Node, form: PlatformForm) -> Option<Node> {
    let set = allowed_paths(node.platform_set_for(form)?);
    apply_set(&probe_node(node), FileKind::Screen, &["root"], &set).ok()
}

fn first_device_of(project: &Project, form: PlatformForm) -> Option<String> {
    project
        .manifest
        .devices
        .iter()
        .find(|device| PlatformForm::of(device.platform) == form)
        .map(|device| device.id.clone())
}

fn first_builtin_of(form: PlatformForm) -> String {
    builtin_devices()
        .into_iter()
        .find(|device| PlatformForm::of(device.platform) == form)
        .map(|device| device.id)
        .unwrap_or_default()
}

pub fn other_form_builtin(project: &Project, screen: &Screen) -> Option<String> {
    let id = screen
        .device
        .clone()
        .unwrap_or_else(|| project.manifest.default_device.clone());
    let device = project.manifest.device(&id)?;
    Some(first_builtin_of(PlatformForm::of(device.platform).other()))
}

pub fn device_of_form(project: &Project, form: PlatformForm) -> String {
    first_device_of(project, form).unwrap_or_else(|| first_builtin_of(form))
}

pub fn context_note(
    project: &Project,
    screen: &Screen,
    device: &DeviceProfile,
    state: Option<&str>,
) -> Option<String> {
    let count = differing_nodes(project, screen, state);
    if count == 0 {
        return None;
    }
    let form = PlatformForm::of(device.platform);
    let other = form.other();
    let (noun, verb) = if count == 1 {
        ("node", "differs")
    } else {
        ("nodes", "differ")
    };
    Some(format!(
        "this screen is described for {} ({}); {count} {noun} {verb} on {}: author the screen on an {} device, or render with --device {}",
        form.label(),
        device.id,
        other.label(),
        other.label(),
        first_builtin_of(other)
    ))
}

pub fn component_note(project: &Project, name: &str, device: &DeviceProfile) -> Option<String> {
    let component = project.components.get(name)?;
    let count = component_differing_nodes(project, name, component);
    if count == 0 {
        return None;
    }
    let form = PlatformForm::of(device.platform);
    let other = form.other();
    let (noun, verb) = if count == 1 {
        ("node", "differs")
    } else {
        ("nodes", "differ")
    };
    Some(format!(
        "this component is shown in its {} form ({}, the project's default device); {count} {noun} {verb} on {}: set defaultDevice in protodactyl.json to {} to see that form",
        form.label(),
        device.id,
        other.label(),
        first_builtin_of(other)
    ))
}

pub fn compare_note(
    project: &Project,
    screen: &str,
    device: &DeviceProfile,
    capture_device: Option<&str>,
) -> Option<String> {
    if PlatformForm::of(device.platform) != PlatformForm::Ios {
        return None;
    }
    let screen = project.screens.get(screen)?;
    if !uses_platform_fields(project, screen) {
        return None;
    }
    let from_capture = capture_device
        .and_then(|id| project.manifest.device(id))
        .filter(|found| PlatformForm::of(found.platform) == PlatformForm::Android)
        .map(|found| found.id);
    let android = from_capture.unwrap_or_else(|| device_of_form(project, PlatformForm::Android));
    Some(format!(
        "the mockup is compared in its iOS form; pass --device {android}"
    ))
}

fn overlaps(left: &str, right: &str) -> bool {
    left == right
        || left
            .strip_prefix(right)
            .is_some_and(|rest| rest.starts_with('.'))
        || right
            .strip_prefix(left)
            .is_some_and(|rest| rest.starts_with('.'))
}

pub fn set_overlap_notes(node: &Node, paths: &[String], dry_run: bool) -> Vec<String> {
    let mut notes = Vec::new();
    for form in [PlatformForm::Ios, PlatformForm::Android] {
        let Some(set) = node.platform_set_for(form) else {
            continue;
        };
        for path in paths {
            if path.starts_with("platformSet") {
                continue;
            }
            for named in set.keys().filter(|named| overlaps(named, path)) {
                let key = form.key();
                let verb = if dry_run {
                    "would still be set"
                } else {
                    "is also set"
                };
                notes.push(format!(
                    "\"{path}\" {verb} for {key} in platformSet; set platformSet.{key}.{named} too, or unset it"
                ));
            }
        }
    }
    notes
}

pub fn hidden_text_note(node: &Node, set: &BTreeMap<String, Value>) -> Option<String> {
    if set.get("text")?.as_str().is_none_or(str::is_empty) {
        return None;
    }
    let base = match set.get("visible") {
        Some(value) => value.as_bool(),
        None => node.visible,
    };
    let forms: Vec<PlatformForm> = [PlatformForm::Ios, PlatformForm::Android]
        .into_iter()
        .filter(|form| node.platform.is_none_or(|only| only == *form))
        .collect();
    let path = |form: PlatformForm| format!("platformSet.{}.visible", form.key());
    let own = |form: PlatformForm| {
        set.get(&path(form))
            .or_else(|| node.platform_set_for(form)?.get("visible"))
            .map(Value::as_bool)
    };
    let hidden: Vec<PlatformForm> = forms
        .iter()
        .copied()
        .filter(|form| own(*form).unwrap_or(base) == Some(false))
        .collect();
    let id = node.id.as_str();
    if hidden.is_empty() {
        return None;
    }
    if hidden.len() < forms.len() {
        let form = hidden[0];
        return Some(format!(
            "\"{id}\" is hidden on {}, so its text does not show there; set {}=true too",
            form.key(),
            path(form)
        ));
    }
    let mut fixes = Vec::new();
    if base == Some(false) {
        fixes.push("visible=true".to_string());
    }
    let named = hidden.into_iter().filter(|form| own(*form).is_some());
    fixes.extend(named.map(|form| format!("{}=true", path(form))));
    Some(format!(
        "\"{id}\" is hidden, so its text does not show; set {} too",
        fixes.join(" ")
    ))
}

fn restriction_of(
    node: &Node,
    id: &str,
    inherited: Option<PlatformForm>,
) -> Option<Option<PlatformForm>> {
    let own = node.platform.or(inherited);
    if node.id.as_str() == id {
        return Some(own);
    }
    node.children
        .iter()
        .find_map(|child| restriction_of(child, id, own))
}

fn restriction_in(screen: &Screen, id: &str) -> Option<Option<PlatformForm>> {
    restriction_of(&screen.root, id, None).or_else(|| {
        screen
            .states
            .values()
            .flat_map(|state| state.overrides.iter())
            .filter_map(|ov| ov.node.as_ref())
            .find_map(|node| restriction_of(node, id, None))
    })
}

pub(crate) fn restriction_at(root: &Node, id: &str) -> Option<PlatformForm> {
    restriction_of(root, id, None).flatten()
}

fn resolved_ids(node: &ResolvedNode, out: &mut BTreeSet<String>) {
    out.insert(node.id.clone());
    for child in &node.children {
        resolved_ids(child, out);
    }
}

fn full_ids(node: &Node, prefix: &str, out: &mut BTreeMap<String, String>) {
    let id = node.id.as_str();
    let full = if prefix.is_empty() {
        id.to_string()
    } else {
        format!("{prefix}.{id}")
    };
    let inner = if node.r#type == NodeKind::Instance {
        full.clone()
    } else {
        prefix.to_string()
    };
    out.insert(id.to_string(), full);
    for child in &node.children {
        full_ids(child, &inner, out);
    }
}

struct Shown {
    names: BTreeMap<String, String>,
    here: BTreeSet<String>,
    there: BTreeSet<String>,
}

pub struct Presence {
    addresses: Vec<Shown>,
}

impl Presence {
    pub fn of(project: &Project, screen: &Screen, device: &DeviceProfile) -> Presence {
        let mut addresses = Vec::new();
        if uses_platform_fields(project, screen) {
            let other = first_builtin_of(PlatformForm::of(device.platform).other());
            let states = screen.states.keys().map(|name| Some(name.as_str()));
            for state in std::iter::once(None).chain(states) {
                let address = match state {
                    Some(state) => format!("{}@{state}", screen.id.as_str()),
                    None => screen.id.as_str().to_string(),
                };
                let ids = |device: &str| -> Option<BTreeSet<String>> {
                    let sref = ScreenRef::parse(&address).ok()?;
                    let options = ResolveOptions::default();
                    let resolved =
                        resolve_unallocated(project, &sref, None, Some(device), &options, false)
                            .ok()?;
                    let mut ids = BTreeSet::new();
                    resolved_ids(&resolved.root, &mut ids);
                    Some(ids)
                };
                let (Some(here), Some(there)) = (ids(&device.id), ids(&other)) else {
                    continue;
                };
                let mut names = BTreeMap::new();
                full_ids(&screen_tree(project, screen, state), "", &mut names);
                addresses.push(Shown { names, here, there });
            }
        }
        Presence { addresses }
    }

    pub fn hides(&self, path: &[&str]) -> bool {
        (1..=path.len()).any(|length| {
            let found = |pick: fn(&Shown) -> &BTreeSet<String>| {
                self.addresses.iter().any(|shown| {
                    shown.names.get(path[0]).is_some_and(|first| {
                        let mut parts = vec![first.as_str()];
                        parts.extend(&path[1..length]);
                        pick(shown).contains(&parts.join("."))
                    })
                })
            };
            found(|shown| &shown.there) && !found(|shown| &shown.here)
        })
    }
}

fn resolved_has(node: &ResolvedNode, id: &str) -> bool {
    node.id == id || node.children.iter().any(|child| resolved_has(child, id))
}

fn shows(project: &Project, sref: &ScreenRef, device: &str, id: &str) -> Option<bool> {
    let options = ResolveOptions::default();
    let resolved = resolve_unallocated(project, sref, None, Some(device), &options, false).ok()?;
    Some(resolved_has(&resolved.root, id))
}

pub fn explain_absent(
    project: &Project,
    sref: &ScreenRef,
    device: &DeviceProfile,
    id: &str,
) -> Option<ProtodactylError> {
    let form = PlatformForm::of(device.platform);
    let only = form.other();
    if shows(project, sref, &device.id, id)? || !shows(project, sref, &first_builtin_of(only), id)?
    {
        return None;
    }
    Some(
        ProtodactylError::new(
            ErrorCode::NodeNotFound,
            format!(
                "node {id:?} exists only on {}; this screen's device ({}) is {}",
                only.label(),
                device.id,
                form.label()
            ),
        )
        .with_hint(format!(
            "pass --device {} (or any {} device) to work with it",
            first_builtin_of(only),
            only.label()
        )),
    )
}

pub fn move_note(screen: &Screen, id: &str, new_parent: &str) -> Option<String> {
    let before = restriction_in(screen, id)?;
    let own = screen.root.find(id).and_then(|node| node.platform);
    let container = restriction_in(screen, new_parent)?;
    if let (Some(mine), Some(theirs)) = (own, container)
        && mine != theirs
    {
        return Some(format!(
            "{id:?} exists only on {} but {new_parent:?} exists only on {}; after the move it exists on neither platform",
            mine.label(),
            theirs.label()
        ));
    }
    let after = own.or(container);
    if before == after {
        return None;
    }
    Some(match (before, after) {
        (_, Some(only)) => format!(
            "{id:?} now exists only on {} because {new_parent:?} does; it no longer appears on {}",
            only.label(),
            only.other().label()
        ),
        (Some(was), None) => format!(
            "{id:?} was only on {} because of the node it sat in; it now exists on both platforms, so {} shows it too",
            was.label(),
            was.other().label()
        ),
        (None, None) => return None,
    })
}

pub fn remove_note(screen: &Screen, id: &str) -> Option<String> {
    let only = restriction_in(screen, id)??;
    let node = screen.root.find(id)?;
    let below: Vec<&str> = node.walk().skip(1).map(|child| child.id.as_str()).collect();
    let (detail, pronoun) = if below.is_empty() {
        (String::new(), "it")
    } else {
        (format!(" together with {}", below.join(", ")), "they")
    };
    Some(format!(
        "removed {id:?}{detail}; {pronoun} existed only on {}, so {} is unchanged",
        only.label(),
        only.other().label()
    ))
}
