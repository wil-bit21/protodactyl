use std::collections::{BTreeMap, HashSet};

use protodactyl_model::path::{apply_set, unset_path};
use protodactyl_model::schema::{FileKind, field_names_at};
use protodactyl_model::suggest::closest;
use protodactyl_model::{
    Annotation, ErrorCode, FlowLink, Layout, LayoutMode, Node, NodeId, NodeKind, Override,
    OverrideOp, OverrideReplay, Project, ProtodactylError, Result, Screen, Size, SizeValue, State,
};
use serde_json::{Value, json};

use crate::apply_project;
use crate::op::Op;
use crate::refs;
use crate::snippets;

pub fn apply_ops(project: &mut Project, ops: &[Op]) -> Result<()> {
    for (index, op) in ops.iter().enumerate() {
        apply_op(project, op)
            .map_err(|error| with_op_index(with_node_hint(project, error), index))?;
    }
    Ok(())
}

fn with_op_index(mut error: ProtodactylError, index: usize) -> ProtodactylError {
    error.details = Some(match error.details.take() {
        Some(Value::Object(mut map)) => {
            map.insert("opIndex".into(), json!(index));
            Value::Object(map)
        }
        Some(other) => json!({"opIndex": index, "details": other}),
        None => json!({"opIndex": index}),
    });
    error
}

fn apply_op(project: &mut Project, op: &Op) -> Result<()> {
    match op {
        Op::ScreenAdd {
            id,
            device,
            name,
            from,
            root,
        } => screen_add(project, id, device, name, from, root),
        Op::ScreenRm { id, cascade } => screen_rm(project, id, *cascade),
        Op::ScreenRename { id, to } => screen_rename(project, id, to),
        Op::ScreenSet { screen, set } => screen_set(project, screen, set),
        Op::StateAdd {
            screen,
            state,
            overrides,
        } => state_add(
            project,
            screen,
            state,
            overrides.clone().unwrap_or_default(),
        ),
        Op::StateSet {
            screen,
            state,
            overrides,
        } => state_set(project, screen, state, overrides.clone()),
        Op::StateRm {
            screen,
            state,
            cascade,
        } => state_rm(project, screen, state, *cascade),
        Op::StateOverride { screen, state, ov } => state_override(project, screen, state, ov),
        Op::NodeAdd {
            screen,
            parent,
            node,
            index,
        } => node_add(project, screen, parent, node, *index),
        Op::SnippetInsert {
            screen,
            parent,
            snippet,
            id,
            index,
            params,
        } => snippet_insert(
            project,
            screen,
            parent,
            snippet,
            id.as_deref(),
            *index,
            params,
        ),
        Op::NodeSet { screen, id, set } => node_set(project, screen, id, set),
        Op::NodeUnset { screen, id, keys } => node_unset(project, screen, id, keys),
        Op::NodeMv {
            screen,
            id,
            parent,
            index,
        } => node_mv(project, screen, id, parent, *index),
        Op::NodeRm {
            screen,
            id,
            cascade,
        } => node_rm(project, screen, id, *cascade),
        Op::NodeDup { screen, id, new_id } => node_dup(project, screen, id, new_id),
        Op::AnnotationAdd {
            screen,
            target,
            text,
        } => annotation_add(project, screen, target, text),
        Op::AnnotationRm { screen, target } => annotation_rm(project, screen, target),
        Op::TokenSet {
            path,
            value,
            mode,
            kind,
        } => apply_project::token_set(project, path, value, mode.as_deref(), *kind),
        Op::TokenRm { path } => apply_project::token_rm(project, path),
        Op::TokenRename { from, to } => apply_project::token_rename(project, from, to),
        Op::ComponentAdd { component } => apply_project::component_add(project, component),
        Op::ComponentSet { id, set } => apply_project::component_set(project, id, set),
        Op::ComponentRm { id } => apply_project::component_rm(project, id),
        Op::FlowLink {
            from,
            on,
            action,
            to,
            transition,
            position,
            url,
            state,
            delay,
        } => apply_project::flow_link(
            project,
            FlowLink {
                from: from.clone(),
                on: *on,
                action: *action,
                to: to.clone(),
                transition: transition.clone(),
                position: *position,
                url: url.clone(),
                state: state.clone(),
                delay: *delay,
            },
        ),
        Op::FlowUnlink { from, on } => apply_project::flow_unlink(project, from, *on),
        Op::FlowStart { screen } => apply_project::flow_start(project, screen),
        Op::ManifestSet { set } => apply_project::manifest_set(project, set),
        Op::DeviceAdd { device } => apply_project::device_add(project, device),
        Op::ScreenPut { screen } => apply_project::screen_put(project, screen),
        Op::ComponentPut { component } => apply_project::component_put(project, component),
        Op::TokensPut { tokens } => apply_project::tokens_put(project, tokens),
        Op::FlowsPut { flows } => apply_project::flows_put(project, flows),
        Op::ManifestPut { manifest } => apply_project::manifest_put(project, manifest),
    }
}

pub(crate) fn case_clash<'a>(
    keys: impl Iterator<Item = &'a String>,
    id: &str,
    except: Option<&str>,
) -> Option<&'a str> {
    keys.map(String::as_str)
        .find(|key| Some(*key) != except && key.eq_ignore_ascii_case(id))
}

fn node_not_found(screen: &str, id: &str) -> ProtodactylError {
    ProtodactylError::new(
        ErrorCode::NodeNotFound,
        format!("node {id:?} not found in screen {screen:?}"),
    )
    .with_details(json!({"screen": screen, "node": id}))
}

fn with_node_hint(project: &Project, mut error: ProtodactylError) -> ProtodactylError {
    if error.code != ErrorCode::NodeNotFound || error.hint.is_some() {
        return error;
    }
    let details = error.details.as_ref();
    let screen = details.and_then(|d| d["screen"].as_str());
    let node = details.and_then(|d| d["node"].as_str());
    let (Some(screen), Some(node)) = (screen, node) else {
        return error;
    };
    let Ok(found) = project.screen(screen) else {
        return error;
    };
    if let Some((state, _)) = found
        .state_added_nodes()
        .find(|(_, added)| added.id.as_str() == node)
    {
        error.hint = Some(format!(
            "{node:?} is added by state {state:?}, not by the screen; change it with `protodactyl state replace-node {screen} {state} {node} <NODE_JSON>` or `protodactyl state remove-node {screen} {state} {node}`"
        ));
        return error;
    }
    let hint = match closest(node, found.root.walk().map(|n| n.id.as_str())) {
        Some(id) => format!("did you mean {id:?}?"),
        None => format!("run \"protodactyl screen show {screen}\" to list its node ids"),
    };
    error.hint = Some(hint);
    error
}

fn referenced(kind: &str, id: &str, references: Vec<String>) -> ProtodactylError {
    ProtodactylError::new(
        ErrorCode::Referenced,
        format!("{kind} {id:?} is still referenced"),
    )
    .with_hint("re-run with --cascade (or set \"cascade\": true in apply)")
    .with_details(json!({ "references": references }))
}

fn root_node() -> Node {
    Node {
        id: NodeId::new("root").expect("valid id"),
        r#type: NodeKind::Frame,
        name: None,
        role: None,
        slot: None,
        visible: None,
        opacity: None,
        component: None,
        variant: BTreeMap::new(),
        props: BTreeMap::new(),
        src: None,
        text: None,
        style: None,
        text_align: None,
        max_lines: None,
        overflow: None,
        text_decoration: None,
        fit: None,
        layout: Some(Layout {
            mode: LayoutMode::Column,
            gap: None,
            padding: None,
            align: None,
            justify: None,
            columns: None,
            rows: None,
        }),
        size: Some(Size {
            w: Some(SizeValue::Fill),
            h: Some(SizeValue::Fill),
            ..Size::default()
        }),
        position: None,
        constraints: None,
        fill: None,
        stroke: None,
        radius: None,
        effects: Vec::new(),
        clip: None,
        scroll: None,
        safe_area: Vec::new(),
        motion: None,
        compare: None,
        notes: None,
        imported: None,
        id_source: None,
        platform: None,
        platform_set: BTreeMap::new(),
        children: Vec::new(),
    }
}

fn screen_add(
    project: &mut Project,
    id: &str,
    device: &Option<String>,
    name: &Option<String>,
    from: &Option<String>,
    root: &Option<Node>,
) -> Result<()> {
    let new_id = NodeId::new(id)?;
    if from.is_some() && root.is_some() {
        return Err(ProtodactylError::new(
            ErrorCode::InvalidValue,
            "screen.add takes either \"from\" or \"root\", not both",
        )
        .with_hint("drop \"from\" to build the screen from \"root\""));
    }
    if let Some(root) = root {
        let mut seen = HashSet::new();
        if let Some(node) = root.walk().find(|n| !seen.insert(n.id.as_str())) {
            return Err(ProtodactylError::new(
                ErrorCode::DuplicateId,
                format!(
                    "node id {:?} is used more than once in root",
                    node.id.as_str()
                ),
            ));
        }
    }
    if let Some(existing) = case_clash(project.screens.keys(), id, None) {
        return Err(ProtodactylError::new(
            ErrorCode::DuplicateId,
            format!("screen {id:?} already exists as {existing:?}"),
        )
        .with_hint(
            "use {\"op\":\"screen.put\",\"screen\":{...}} or protodactyl screen put <file> to replace it",
        ));
    }
    if let Some(device) = device
        && project.manifest.device(device).is_none()
    {
        return Err(ProtodactylError::new(
            ErrorCode::DeviceNotFound,
            format!("device {device:?} is not defined"),
        ));
    }
    let screen = match from {
        Some(source) => {
            let mut copy = project.screen(source)?.clone();
            copy.id = new_id;
            copy.states.clear();
            copy.annotations.clear();
            if name.is_some() {
                copy.name = name.clone();
            }
            if device.is_some() {
                copy.device = device.clone();
            }
            copy
        }
        None => Screen {
            schema: "protodactyl/1".to_string(),
            id: new_id,
            name: name.clone(),
            device: device
                .clone()
                .or_else(|| Some(project.manifest.default_device.clone())),
            mode: None,
            notes: None,
            status_bar: None,
            root: root.clone().unwrap_or_else(root_node),
            states: BTreeMap::new(),
            annotations: Vec::new(),
        },
    };
    project.screens.insert(id.to_string(), screen);
    Ok(())
}

fn screen_rm(project: &mut Project, id: &str, cascade: bool) -> Result<()> {
    project.screen(id)?;
    let references = refs::references_to_screen(project, id);
    if !references.is_empty() && !cascade {
        return Err(referenced("screen", id, references));
    }
    refs::drop_screen_references(project, id);
    project.screens.remove(id);
    Ok(())
}

fn screen_set(project: &mut Project, screen: &str, set: &BTreeMap<String, Value>) -> Result<()> {
    for key in set.keys() {
        let first = key.split('.').next().unwrap_or_default();
        let dedicated = match first {
            "id" | "schema" | "$schema" => Some("screen rename"),
            "root" => Some("node set"),
            "states" => Some("state ..."),
            "annotations" => Some("annotation ..."),
            _ => None,
        };
        if let Some(command) = dedicated {
            return Err(ProtodactylError::new(
                ErrorCode::InvalidValue,
                format!("screen.set cannot change {first:?}"),
            )
            .with_hint(format!("use the dedicated command: {command}")));
        }
    }
    let updated = apply_set(project.screen(screen)?, FileKind::Screen, &[], set)?;
    *project.screen_mut(screen)? = updated;
    Ok(())
}

fn screen_rename(project: &mut Project, id: &str, to: &str) -> Result<()> {
    project.screen(id)?;
    let to_id = NodeId::new(to)?;
    if id == to || case_clash(project.screens.keys(), to, Some(id)).is_some() {
        return Err(ProtodactylError::new(
            ErrorCode::DuplicateId,
            format!("screen {to:?} already exists"),
        ));
    }
    refs::rename_screen(project, id, to)?;
    let mut screen = project
        .screens
        .remove(id)
        .ok_or_else(|| ProtodactylError::new(ErrorCode::Internal, "screen vanished"))?;
    screen.id = to_id;
    project.screens.insert(to.to_string(), screen);
    Ok(())
}

fn check_overrides(
    project: &Project,
    screen: &Screen,
    state: &str,
    overrides: &[Override],
) -> Result<Node> {
    let mut working = screen.root.clone();
    let mut replay = OverrideReplay::new(Some(project), screen.id.as_str(), state);
    for ov in overrides {
        replay.apply(&mut working, ov).map_err(|error| {
            if error.code != ErrorCode::NodeNotFound {
                return error;
            }
            let mut found = node_not_found(screen.id.as_str(), &ov.target);
            if ov.op != OverrideOp::Set {
                found.code = ErrorCode::InvalidOverride;
            }
            match error.hint {
                Some(hint) => found.with_hint(hint),
                None => found,
            }
        })?;
    }
    Ok(working)
}

fn merged_into_last(current: &[Override], ov: &Override) -> Option<Vec<Override>> {
    if ov.op != OverrideOp::Set {
        return None;
    }
    let at = current
        .iter()
        .rposition(|entry| entry.op != OverrideOp::Set || entry.target == ov.target)?;
    if current[at].op != OverrideOp::Set {
        return None;
    }
    let mut merged = current.to_vec();
    let set = &mut merged[at].set;
    for (key, value) in &ov.set {
        let below = format!("{key}.");
        set.retain(|existing, _| !existing.starts_with(&below));
        set.insert(key.clone(), value.clone());
    }
    Some(merged)
}

fn state_override(project: &mut Project, screen: &str, state: &str, ov: &Override) -> Result<()> {
    let current = project.screen(screen)?;
    let existing = current.states.get(state);
    if existing.is_none() {
        NodeId::new(state)?;
    }
    let mut overrides = existing.map(|s| s.overrides.clone()).unwrap_or_default();
    let merged = merged_into_last(&overrides, ov);
    overrides.push(ov.clone());
    let shown = check_overrides(project, current, state, &overrides)?;
    if let Some(merged) = merged
        && check_overrides(project, current, state, &merged).is_ok_and(|same| same == shown)
    {
        overrides = merged;
    }
    let status_bar = existing.and_then(|s| s.status_bar.clone());
    project.screen_mut(screen)?.states.insert(
        state.to_string(),
        State {
            status_bar,
            overrides,
        },
    );
    Ok(())
}

fn state_not_found(screen: &str, state: &str) -> ProtodactylError {
    ProtodactylError::new(
        ErrorCode::StateNotFound,
        format!("state {state:?} not found in screen {screen:?}"),
    )
}

fn state_add(
    project: &mut Project,
    screen: &str,
    state: &str,
    overrides: Vec<Override>,
) -> Result<()> {
    NodeId::new(state)?;
    let current = project.screen(screen)?;
    if current.states.contains_key(state) {
        return Err(ProtodactylError::new(
            ErrorCode::DuplicateId,
            format!("state {state:?} already exists in screen {screen:?}"),
        ));
    }
    check_overrides(project, current, state, &overrides)?;
    project.screen_mut(screen)?.states.insert(
        state.to_string(),
        State {
            status_bar: None,
            overrides,
        },
    );
    Ok(())
}

fn state_set(
    project: &mut Project,
    screen: &str,
    state: &str,
    overrides: Vec<Override>,
) -> Result<()> {
    let current = project.screen(screen)?;
    if !current.states.contains_key(state) {
        return Err(state_not_found(screen, state));
    }
    check_overrides(project, current, state, &overrides)?;
    let status_bar = current.states[state].status_bar.clone();
    project.screen_mut(screen)?.states.insert(
        state.to_string(),
        State {
            status_bar,
            overrides,
        },
    );
    Ok(())
}

fn state_rm(project: &mut Project, screen: &str, state: &str, cascade: bool) -> Result<()> {
    if !project.screen(screen)?.states.contains_key(state) {
        return Err(state_not_found(screen, state));
    }
    let references = refs::references_to_state(project, screen, state);
    if !references.is_empty() && !cascade {
        return Err(referenced("state", state, references));
    }
    refs::drop_state_references(project, screen, state);
    project.screen_mut(screen)?.states.remove(state);
    if cascade {
        let left = project.screen(screen)?;
        let mut alive = refs::subtree_ids(&left.root);
        alive.extend(left.state_added_nodes().map(|(_, n)| n.id.to_string()));
        project.flows.links.retain(|link| {
            link.from.screen.as_str() != screen
                || link
                    .from
                    .path
                    .first()
                    .is_none_or(|id| alive.contains(id.as_str()))
        });
    }
    Ok(())
}

fn ids_outside(node: &Node, skip: &str, into: &mut HashSet<String>) {
    if node.id.as_str() == skip {
        return;
    }
    into.insert(node.id.as_str().to_string());
    for child in &node.children {
        ids_outside(child, skip, into);
    }
}

fn check_subtree_ids(screen: &Screen, replacing: Option<&str>, subtree: &Node) -> Result<()> {
    let mut taken = HashSet::new();
    match replacing {
        Some(skip) => ids_outside(&screen.root, skip, &mut taken),
        None => taken = refs::subtree_ids(&screen.root),
    }
    for node in subtree.walk() {
        if !taken.insert(node.id.as_str().to_string()) {
            return Err(ProtodactylError::new(
                ErrorCode::DuplicateId,
                format!(
                    "node id {:?} is already used in screen {:?}",
                    node.id.as_str(),
                    screen.id.as_str()
                ),
            ));
        }
    }
    Ok(())
}

fn refuse_instance_parent(node: &Node, parent: &str) -> Result<()> {
    if node.r#type == NodeKind::Instance {
        return Err(ProtodactylError::new(
            ErrorCode::InvalidValue,
            format!("node {parent:?} is an instance and cannot hold children"),
        )
        .with_hint("edit the component, or detach the instance"));
    }
    Ok(())
}

fn node_add(
    project: &mut Project,
    screen: &str,
    parent: &str,
    node: &Node,
    index: Option<usize>,
) -> Result<()> {
    let current = project.screen(screen)?;
    let holder = current
        .root
        .find(parent)
        .ok_or_else(|| node_not_found(screen, parent))?;
    refuse_instance_parent(holder, parent)?;
    check_subtree_ids(current, None, node)?;
    let target = project
        .screen_mut(screen)?
        .root
        .find_mut(parent)
        .ok_or_else(|| node_not_found(screen, parent))?;
    let at = index
        .unwrap_or(target.children.len())
        .min(target.children.len());
    target.children.insert(at, node.clone());
    Ok(())
}

fn snippet_insert(
    project: &mut Project,
    screen: &str,
    parent: &str,
    name: &str,
    id: Option<&str>,
    index: Option<usize>,
    params: &BTreeMap<String, Value>,
) -> Result<()> {
    let current = project.screen(screen)?;
    let Some(holder) = current.root.find(parent) else {
        return Err(node_not_found(screen, parent));
    };
    if !matches!(holder.r#type, NodeKind::Frame | NodeKind::Group) {
        return Err(ProtodactylError::new(
            ErrorCode::InvalidValue,
            format!(
                "node {parent:?} is a {} and cannot hold a snippet",
                serde_json::to_value(holder.r#type)
                    .ok()
                    .and_then(|v| v.as_str().map(str::to_string))
                    .unwrap_or_default()
            ),
        )
        .with_hint("pass --parent a frame or group id, for example root"));
    }
    let snippet = snippets::get(name)?;
    let id = id.unwrap_or(snippet.name);
    let node = snippets::expand(&snippet, id, params)?;
    if let Some(clash) = node
        .walk()
        .find(|n| current.root.find(n.id.as_str()).is_some())
    {
        return Err(ProtodactylError::new(
            ErrorCode::DuplicateId,
            format!(
                "snippet {name:?} would add the id {:?}, which already exists on screen {screen:?}",
                clash.id.as_str()
            ),
        )
        .with_hint(format!(
            "insert it under another id with --id, for example --id {id}-2"
        )));
    }
    for (path, token) in snippets::missing_tokens(&project.tokens, &snippet) {
        project.tokens.set(&path, token)?;
    }
    node_add(project, screen, parent, &node, index)
}

fn node_set(
    project: &mut Project,
    screen: &str,
    id: &str,
    set: &BTreeMap<String, Value>,
) -> Result<()> {
    let current = project.screen(screen)?;
    let node = current
        .root
        .find(id)
        .ok_or_else(|| node_not_found(screen, id))?;
    let mut rest = set.clone();
    let new_id = match rest.remove("id") {
        Some(value) => {
            let text = value.as_str().ok_or_else(|| {
                ProtodactylError::new(
                    ErrorCode::InvalidValue,
                    "invalid value for \"id\": expected a string",
                )
            })?;
            Some(NodeId::new(text)?)
        }
        None => None,
    };
    let mut updated = apply_set(node, FileKind::Screen, &["root"], &rest)?;
    updated.motion = updated.motion.filter(|motion| !motion.is_empty());
    if let Some(new_id) = &new_id {
        updated.id = new_id.clone();
    }
    check_subtree_ids(current, Some(id), &updated)?;
    let slot = project
        .screen_mut(screen)?
        .root
        .find_mut(id)
        .ok_or_else(|| node_not_found(screen, id))?;
    *slot = updated;
    if let Some(new_id) = new_id
        && new_id.as_str() != id
    {
        refs::rename_node(project, screen, id, new_id.as_str())?;
    }
    Ok(())
}

fn node_unset(project: &mut Project, screen: &str, id: &str, keys: &[String]) -> Result<()> {
    let node = project
        .screen(screen)?
        .root
        .find(id)
        .ok_or_else(|| node_not_found(screen, id))?;
    let fields = field_names_at(FileKind::Screen, &["root"]);
    for key in keys {
        let first = key.split('.').next().unwrap_or_default();
        if !fields.iter().any(|field| field == first) {
            let hint = match closest(first, fields.iter().map(String::as_str)) {
                Some(field) => format!("did you mean \"{field}\"?"),
                None => format!("valid properties: {}", fields.join(", ")),
            };
            return Err(ProtodactylError::new(
                ErrorCode::InvalidProperty,
                format!("unknown property \"{first}\" in \"{key}\""),
            )
            .with_hint(hint));
        }
    }
    let mut doc = serde_json::to_value(node)
        .map_err(|e| ProtodactylError::new(ErrorCode::Internal, e.to_string()))?;
    for key in keys {
        unset_path(&mut doc, key)?;
    }
    let mut updated: Node = serde_json::from_value(doc).map_err(|e| {
        ProtodactylError::new(
            ErrorCode::InvalidValue,
            format!("cannot unset {}: {e}", keys.join(", ")),
        )
    })?;
    updated.motion = updated.motion.filter(|motion| !motion.is_empty());
    let slot = project
        .screen_mut(screen)?
        .root
        .find_mut(id)
        .ok_or_else(|| node_not_found(screen, id))?;
    *slot = updated;
    Ok(())
}

fn node_mv(
    project: &mut Project,
    screen: &str,
    id: &str,
    parent: &str,
    index: Option<usize>,
) -> Result<()> {
    let current = project.screen(screen)?;
    let node = current
        .root
        .find(id)
        .ok_or_else(|| node_not_found(screen, id))?;
    if current.root.id.as_str() == id {
        return Err(ProtodactylError::new(
            ErrorCode::InvalidValue,
            "the root node cannot be moved",
        ));
    }
    let holder = current
        .root
        .find(parent)
        .ok_or_else(|| node_not_found(screen, parent))?;
    refuse_instance_parent(holder, parent)?;
    if node.find(parent).is_some() {
        return Err(ProtodactylError::new(
            ErrorCode::InvalidValue,
            format!("cannot move {id:?} into itself or one of its descendants"),
        ));
    }
    let root = &mut project.screen_mut(screen)?.root;
    let old_parent = root
        .find_parent_mut(id)
        .ok_or_else(|| node_not_found(screen, id))?;
    let position = old_parent
        .children
        .iter()
        .position(|c| c.id.as_str() == id)
        .ok_or_else(|| node_not_found(screen, id))?;
    let moved = old_parent.children.remove(position);
    let target = root
        .find_mut(parent)
        .ok_or_else(|| node_not_found(screen, parent))?;
    let at = index
        .unwrap_or(target.children.len())
        .min(target.children.len());
    target.children.insert(at, moved);
    Ok(())
}

fn node_rm(project: &mut Project, screen: &str, id: &str, cascade: bool) -> Result<()> {
    let current = project.screen(screen)?;
    let node = current
        .root
        .find(id)
        .ok_or_else(|| node_not_found(screen, id))?;
    if current.root.id.as_str() == id {
        return Err(ProtodactylError::new(
            ErrorCode::InvalidValue,
            "the root node cannot be removed",
        ));
    }
    let ids = refs::subtree_ids(node);
    let references = refs::node_references(project, screen, &ids);
    if !references.is_empty() && !cascade {
        return Err(referenced("node", id, references));
    }
    refs::drop_node_references(project, screen, &ids);
    let parent = project
        .screen_mut(screen)?
        .root
        .find_parent_mut(id)
        .ok_or_else(|| node_not_found(screen, id))?;
    parent.children.retain(|c| c.id.as_str() != id);
    Ok(())
}

fn fresh_ids(node: &mut Node, used: &mut HashSet<String>) {
    for child in &mut node.children {
        let old = child.id.as_str().to_string();
        let mut n = 2;
        let fresh = loop {
            let candidate = format!("{old}-{n}");
            if !used.contains(&candidate) {
                break candidate;
            }
            n += 1;
        };
        used.insert(fresh.clone());
        child.id = NodeId::new(&fresh).expect("kebab id with numeric suffix");
        fresh_ids(child, used);
    }
}

fn node_dup(project: &mut Project, screen: &str, id: &str, new_id: &str) -> Result<()> {
    let current = project.screen(screen)?;
    let original = current
        .root
        .find(id)
        .ok_or_else(|| node_not_found(screen, id))?;
    if current.root.id.as_str() == id {
        return Err(ProtodactylError::new(
            ErrorCode::InvalidValue,
            "the root node has no parent to duplicate into",
        ));
    }
    let new_node_id = NodeId::new(new_id)?;
    let mut used = refs::subtree_ids(&current.root);
    if !used.insert(new_id.to_string()) {
        return Err(ProtodactylError::new(
            ErrorCode::DuplicateId,
            format!("node id {new_id:?} is already used in screen {screen:?}"),
        ));
    }
    let mut copy = original.clone();
    copy.id = new_node_id;
    fresh_ids(&mut copy, &mut used);
    let parent = project
        .screen_mut(screen)?
        .root
        .find_parent_mut(id)
        .ok_or_else(|| node_not_found(screen, id))?;
    let position = parent
        .children
        .iter()
        .position(|c| c.id.as_str() == id)
        .ok_or_else(|| node_not_found(screen, id))?;
    parent.children.insert(position + 1, copy);
    Ok(())
}

fn annotation_add(project: &mut Project, screen: &str, target: &str, text: &str) -> Result<()> {
    if project.screen(screen)?.root.find(target).is_none() {
        return Err(node_not_found(screen, target));
    }
    project.screen_mut(screen)?.annotations.push(Annotation {
        target: target.to_string(),
        text: text.to_string(),
    });
    Ok(())
}

fn annotation_rm(project: &mut Project, screen: &str, target: &str) -> Result<()> {
    if !project
        .screen(screen)?
        .annotations
        .iter()
        .any(|a| a.target == target)
    {
        return Err(ProtodactylError::new(
            ErrorCode::NodeNotFound,
            format!("no annotations target {target:?} in screen {screen:?}"),
        ));
    }
    project
        .screen_mut(screen)?
        .annotations
        .retain(|a| a.target != target);
    Ok(())
}
