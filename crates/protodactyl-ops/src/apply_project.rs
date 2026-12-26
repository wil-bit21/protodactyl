use std::collections::BTreeMap;

use protodactyl_model::path::apply_set;
use protodactyl_model::schema::FileKind;
use protodactyl_model::{
    Color, Component, DeviceProfile, ErrorCode, FlowLink, NodeAddress, Project, ProtodactylError,
    Result, ScreenRef, Token, TokenRef, TokenType, TokenValue, Trigger,
};
use serde_json::{Value, json};

use crate::refs;

fn invalid(message: impl Into<String>) -> ProtodactylError {
    ProtodactylError::new(ErrorCode::InvalidValue, message)
}

fn still_referenced(kind: &str, id: &str, references: Vec<String>) -> ProtodactylError {
    ProtodactylError::new(
        ErrorCode::Referenced,
        format!("{kind} {id:?} is still referenced"),
    )
    .with_hint("change or remove the references first")
    .with_details(json!({ "references": references }))
}

fn infer_kind(project: &Project, value: &Value) -> Result<TokenType> {
    match value {
        Value::String(text) if Color::parse_hex(text).is_ok() => Ok(TokenType::Color),
        Value::String(text) if TokenRef::parse(text).is_ok() => {
            let target = TokenRef::parse(text)?;
            project
                .tokens
                .get(target.path())
                .map(|token| token.kind)
                .ok_or_else(|| {
                    ProtodactylError::new(
                        ErrorCode::TokenNotFound,
                        format!("token {:?} not found", target.path()),
                    )
                })
        }
        Value::Number(_) => Ok(TokenType::Dimension),
        Value::Object(map) if map.contains_key("fontSize") => Ok(TokenType::Typography),
        Value::Object(map) if map.contains_key("offsetX") || map.contains_key("offsetY") => {
            Ok(TokenType::Shadow)
        }
        Value::Array(items)
            if items.first().is_some_and(|item| {
                item.get("offsetX").is_some() || item.get("offsetY").is_some()
            }) =>
        {
            Ok(TokenType::Shadow)
        }
        _ => Err(invalid("cannot infer the token type from this value")
            .with_hint("pass type: color, dimension, number, typography, fontFamily, fontWeight, duration or shadow")),
    }
}

fn fits(kind: TokenType, value: &Value) -> bool {
    if value.as_str().is_some_and(|s| TokenRef::parse(s).is_ok()) {
        return true;
    }
    match kind {
        TokenType::Color => value.as_str().is_some_and(|s| Color::parse_hex(s).is_ok()),
        TokenType::Dimension | TokenType::Number | TokenType::Duration => value.is_number(),
        TokenType::Typography => value.is_object(),
        TokenType::FontFamily => value.is_string(),
        TokenType::FontWeight => value.is_number() || value.is_string(),
        TokenType::Shadow => value.is_object() || value.is_array(),
    }
}

pub(crate) fn token_set(
    project: &mut Project,
    path: &str,
    value: &Value,
    mode: Option<&str>,
    kind: Option<TokenType>,
) -> Result<()> {
    let existing = project.tokens.get(path).map(|t| t.kind);
    let kind = match (kind, existing) {
        (Some(explicit), Some(current)) if mode.is_some() && explicit != current => {
            return Err(invalid(format!(
                "token {path:?} is a {} token, not {}",
                current.as_str(),
                explicit.as_str()
            )));
        }
        (Some(explicit), _) => explicit,
        (None, Some(current)) => current,
        (None, None) => infer_kind(project, value)?,
    };
    if kind == TokenType::Shadow && !value.as_str().is_some_and(|s| TokenRef::parse(s).is_ok()) {
        protodactyl_model::shadow_layers(value)?;
    }
    if !fits(kind, value) {
        return Err(invalid(format!(
            "value {value} does not fit token type {}",
            kind.as_str()
        )));
    }
    match (mode, existing) {
        (Some(mode), Some(_)) => project.tokens.set_mode_value(path, mode, value.clone()),
        (Some(mode), None) => {
            let stored = if project.tokens.modes.is_empty() {
                TokenValue::Single(value.clone())
            } else {
                TokenValue::PerMode(BTreeMap::from([(mode.to_string(), value.clone())]))
            };
            project.tokens.set(
                path,
                Token {
                    kind,
                    value: stored,
                },
            )
        }
        (None, _) => project.tokens.set(
            path,
            Token {
                kind,
                value: TokenValue::Single(value.clone()),
            },
        ),
    }
}

pub(crate) fn token_rm(project: &mut Project, path: &str) -> Result<()> {
    if project.tokens.get(path).is_none() {
        return Err(ProtodactylError::new(
            ErrorCode::TokenNotFound,
            format!("token {path:?} not found"),
        ));
    }
    let references = refs::references_to_token(project, path);
    if !references.is_empty() {
        return Err(still_referenced("token", path, references));
    }
    project.tokens.remove(path);
    Ok(())
}

pub(crate) fn token_rename(project: &mut Project, from: &str, to: &str) -> Result<()> {
    if project.tokens.get(from).is_none() {
        let group_prefix = format!("{from}.");
        let hint = if project
            .tokens
            .entries()
            .keys()
            .any(|path| path.starts_with(&group_prefix))
        {
            format!("{from} is a group; rename its tokens one by one")
        } else {
            "run `protodactyl token list` to see existing tokens".to_string()
        };
        return Err(ProtodactylError::new(
            ErrorCode::TokenNotFound,
            format!("token {from:?} not found"),
        )
        .with_hint(hint));
    }
    if project.tokens.get(to).is_some() {
        return Err(ProtodactylError::new(
            ErrorCode::DuplicateId,
            format!("token {to:?} already exists"),
        ));
    }
    project.tokens.rename(from, to)?;
    refs::rewrite_token(project, from, to)?;
    Ok(())
}

pub(crate) fn component_add(project: &mut Project, component: &Component) -> Result<()> {
    let id = component.id.as_str();
    if crate::apply::case_clash(project.components.keys(), id, None).is_some() {
        return Err(ProtodactylError::new(
            ErrorCode::DuplicateId,
            format!("component {id:?} already exists"),
        )
        .with_hint(
            "use {\"op\":\"component.put\",\"component\":{...}} or protodactyl component put <file> to replace it",
        ));
    }
    project.components.insert(id.to_string(), component.clone());
    Ok(())
}

pub(crate) fn component_set(
    project: &mut Project,
    id: &str,
    set: &BTreeMap<String, Value>,
) -> Result<()> {
    let current = project.component(id)?;
    if set.contains_key("id") {
        return Err(invalid("components cannot be renamed with component.set")
            .with_hint("rename components by remove and add"));
    }
    let updated = apply_set(current, FileKind::Component, &[], set)?;
    *project.component_mut(id)? = updated;
    Ok(())
}

pub(crate) fn component_rm(project: &mut Project, id: &str) -> Result<()> {
    project.component(id)?;
    let references = refs::references_to_component(project, id);
    if !references.is_empty() {
        return Err(still_referenced("component", id, references).with_hint(
            "use component.put to change it in place; instances keep working when their variants and props still exist",
        ));
    }
    project.components.remove(id);
    Ok(())
}

pub(crate) fn flow_link(project: &mut Project, link: FlowLink) -> Result<()> {
    let existing = project
        .flows
        .links
        .iter_mut()
        .find(|l| l.from == link.from && l.on == link.on);
    match existing {
        Some(slot) => *slot = link,
        None => project.flows.links.push(link),
    }
    Ok(())
}

pub(crate) fn flow_unlink(project: &mut Project, from: &NodeAddress, on: Trigger) -> Result<()> {
    let before = project.flows.links.len();
    project
        .flows
        .links
        .retain(|l| !(l.from == *from && l.on == on));
    if project.flows.links.len() == before {
        return Err(ProtodactylError::new(
            ErrorCode::NodeNotFound,
            format!("no link from {} on {on:?}", String::from(from.clone())),
        ));
    }
    Ok(())
}

pub(crate) fn flow_start(project: &mut Project, screen: &str) -> Result<()> {
    let reference = ScreenRef::parse(screen)?;
    let target = project.screen(reference.screen.as_str())?;
    if let Some(state) = &reference.state
        && !target.states.contains_key(state.as_str())
    {
        return Err(ProtodactylError::new(
            ErrorCode::StateNotFound,
            format!(
                "state {:?} not found in screen {:?}",
                state.as_str(),
                reference.screen.as_str()
            ),
        ));
    }
    project.flows.start = Some(screen.to_string());
    Ok(())
}

pub(crate) fn manifest_set(project: &mut Project, set: &BTreeMap<String, Value>) -> Result<()> {
    if set
        .keys()
        .any(|key| key == "schema" || key.starts_with("schema."))
    {
        return Err(
            invalid("the manifest schema cannot be changed with manifest.set")
                .with_hint("use protodactyl migrate to change schema versions"),
        );
    }
    project.manifest = apply_set(&project.manifest, FileKind::Manifest, &[], set)?;
    Ok(())
}

pub(crate) fn device_add(project: &mut Project, device: &DeviceProfile) -> Result<()> {
    if project.manifest.device(&device.id).is_some() {
        return Err(ProtodactylError::new(
            ErrorCode::DuplicateId,
            format!("device {:?} already exists", device.id),
        ));
    }
    project.manifest.devices.push(device.clone());
    Ok(())
}

fn put_key_clash(kind: &str, keys: impl Iterator<Item = String>, id: &str) -> Result<()> {
    let keys: Vec<String> = keys.collect();
    match crate::apply::case_clash(keys.iter(), id, Some(id)) {
        Some(existing) => Err(ProtodactylError::new(
            ErrorCode::DuplicateId,
            format!(
                "{kind} {id:?} clashes with existing {kind} {existing:?} that differs only in case"
            ),
        )),
        None => Ok(()),
    }
}

fn check_unique_ids(root: &protodactyl_model::Node, what: &str) -> Result<()> {
    let mut seen = std::collections::HashSet::new();
    match root.walk().find(|n| !seen.insert(n.id.as_str())) {
        Some(node) => Err(ProtodactylError::new(
            ErrorCode::DuplicateId,
            format!(
                "node id {:?} is used more than once in {what}",
                node.id.as_str()
            ),
        )),
        None => Ok(()),
    }
}

pub(crate) fn screen_put(project: &mut Project, screen: &protodactyl_model::Screen) -> Result<()> {
    let id = screen.id.as_str();
    put_key_clash("screen", project.screens.keys().cloned(), id)?;
    check_unique_ids(&screen.root, "the screen root")?;
    project.screens.insert(id.to_string(), screen.clone());
    Ok(())
}

pub(crate) fn component_put(project: &mut Project, component: &Component) -> Result<()> {
    let id = component.id.as_str();
    put_key_clash("component", project.components.keys().cloned(), id)?;
    project.components.insert(id.to_string(), component.clone());
    Ok(())
}

pub(crate) fn tokens_put(project: &mut Project, tokens: &Value) -> Result<()> {
    project.tokens = protodactyl_model::Tokens::from_json(tokens)?;
    Ok(())
}

pub(crate) fn flows_put(project: &mut Project, flows: &protodactyl_model::Flows) -> Result<()> {
    project.flows = flows.clone();
    Ok(())
}

pub(crate) fn manifest_put(
    project: &mut Project,
    manifest: &protodactyl_model::Manifest,
) -> Result<()> {
    project.manifest = manifest.clone();
    Ok(())
}
