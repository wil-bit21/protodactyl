use std::collections::HashSet;

use protodactyl_model::validate::node_token_refs;
use protodactyl_model::{
    Action, ColorValue, Dim, Effect, EffectEntry, FlowLink, Node, NodeId, Override, OverrideOp,
    Padding, Paint, Project, Radius, Result, SizeValue, TextStyleValue, TokenRef, TokenValue,
};
use serde_json::Value;

fn targets_screen(reference: &str, screen: &str) -> bool {
    reference.split('@').next() == Some(screen)
}

fn retarget_screen(reference: &str, to: &str) -> String {
    match reference.split_once('@') {
        Some((_, state)) => format!("{to}@{state}"),
        None => to.to_string(),
    }
}

fn dangling_overrides(overrides: &[Override], ids: &HashSet<String>) -> Vec<bool> {
    let mut gone = ids.clone();
    overrides
        .iter()
        .map(|ov| {
            let hit = gone.contains(&ov.target);
            if hit && let Some(node) = &ov.node {
                gone.extend(node.walk().map(|n| n.id.as_str().to_string()));
            }
            hit
        })
        .collect()
}

pub(crate) fn subtree_ids(node: &Node) -> HashSet<String> {
    node.walk().map(|n| n.id.as_str().to_string()).collect()
}

pub(crate) fn node_references(
    project: &Project,
    screen: &str,
    ids: &HashSet<String>,
) -> Vec<String> {
    let mut found = Vec::new();
    for (i, link) in project.flows.links.iter().enumerate() {
        if link.from.screen.as_str() == screen
            && link
                .from
                .path
                .first()
                .is_some_and(|first| ids.contains(first.as_str()))
        {
            found.push(format!("flows.json links[{i}].from"));
        }
    }
    if let Some(scr) = project.screens.get(screen) {
        for (name, state) in &scr.states {
            let dangling = dangling_overrides(&state.overrides, ids);
            for (i, hit) in dangling.into_iter().enumerate() {
                if hit {
                    found.push(format!(
                        "screens/{screen}.json states.{name}.overrides[{i}]"
                    ));
                }
            }
        }
        for (i, annotation) in scr.annotations.iter().enumerate() {
            if ids.contains(&annotation.target) {
                found.push(format!("screens/{screen}.json annotations[{i}]"));
            }
        }
    }
    found
}

pub(crate) fn drop_node_references(project: &mut Project, screen: &str, ids: &HashSet<String>) {
    project.flows.links.retain(|link| {
        !(link.from.screen.as_str() == screen
            && link
                .from
                .path
                .first()
                .is_some_and(|first| ids.contains(first.as_str())))
    });
    if let Some(scr) = project.screens.get_mut(screen) {
        for state in scr.states.values_mut() {
            let dangling = dangling_overrides(&state.overrides, ids);
            let mut flags = dangling.into_iter();
            state.overrides.retain(|_| !flags.next().unwrap_or(false));
        }
        scr.annotations.retain(|a| !ids.contains(&a.target));
    }
}

pub fn references_to_node(project: &Project, screen: &str, id: &str) -> Vec<String> {
    node_references(project, screen, &HashSet::from([id.to_string()]))
}

pub fn references_to_screen(project: &Project, id: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (i, link) in project.flows.links.iter().enumerate() {
        if link.from.screen.as_str() == id {
            found.push(format!("flows.json links[{i}].from"));
        }
        if link.to.as_deref().is_some_and(|to| targets_screen(to, id)) {
            found.push(format!("flows.json links[{i}].to"));
        }
    }
    if project
        .flows
        .start
        .as_deref()
        .is_some_and(|start| targets_screen(start, id))
    {
        found.push("flows.json start".to_string());
    }
    found
}

pub(crate) fn drop_screen_references(project: &mut Project, id: &str) {
    project.flows.links.retain(|link| {
        link.from.screen.as_str() != id
            && !link.to.as_deref().is_some_and(|to| targets_screen(to, id))
    });
    if project
        .flows
        .start
        .as_deref()
        .is_some_and(|start| targets_screen(start, id))
    {
        project.flows.start = None;
    }
}

fn names_state(reference: &str, screen: &str, state: &str) -> bool {
    reference.split_once('@') == Some((screen, state))
}

fn is_state_link(link: &FlowLink, screen: &str, state: &str) -> bool {
    link.action == Action::SetState
        && link.from.screen.as_str() == screen
        && link.state.as_deref() == Some(state)
}

pub fn references_to_state(project: &Project, screen: &str, state: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (i, link) in project.flows.links.iter().enumerate() {
        if link
            .to
            .as_deref()
            .is_some_and(|to| names_state(to, screen, state))
        {
            found.push(format!("flows.json links[{i}].to"));
        }
        if is_state_link(link, screen, state) {
            found.push(format!("flows.json links[{i}].state"));
        }
    }
    if project
        .flows
        .start
        .as_deref()
        .is_some_and(|start| names_state(start, screen, state))
    {
        found.push("flows.json start".to_string());
    }
    found
}

pub(crate) fn drop_state_references(project: &mut Project, screen: &str, state: &str) {
    project.flows.links.retain(|link| {
        !link
            .to
            .as_deref()
            .is_some_and(|to| names_state(to, screen, state))
            && !is_state_link(link, screen, state)
    });
    if project
        .flows
        .start
        .as_deref()
        .is_some_and(|start| names_state(start, screen, state))
    {
        project.flows.start = None;
    }
}

pub fn rename_node(project: &mut Project, screen: &str, from: &str, to: &str) -> Result<()> {
    let to_id = NodeId::new(to)?;
    for link in &mut project.flows.links {
        if link.from.screen.as_str() == screen
            && let Some(first) = link.from.path.first_mut()
            && first.as_str() == from
        {
            *first = to_id.clone();
        }
    }
    if let Some(scr) = project.screens.get_mut(screen) {
        for state in scr.states.values_mut() {
            let mut base_node = true;
            for ov in &mut state.overrides {
                if base_node && ov.target == from {
                    ov.target = to.to_string();
                    if ov.op == OverrideOp::Replace
                        && ov.node.as_ref().is_some_and(|n| n.id.as_str() == from)
                    {
                        base_node = false;
                    }
                }
            }
        }
        for annotation in &mut scr.annotations {
            if annotation.target == from {
                annotation.target = to.to_string();
            }
        }
    }
    Ok(())
}

pub fn rename_screen(project: &mut Project, from: &str, to: &str) -> Result<()> {
    let to_id = NodeId::new(to)?;
    for link in &mut project.flows.links {
        if link.from.screen.as_str() == from {
            link.from.screen = to_id.clone();
        }
        if let Some(target) = &mut link.to
            && targets_screen(target, from)
        {
            *target = retarget_screen(target, to);
        }
    }
    if let Some(start) = &mut project.flows.start
        && targets_screen(start, from)
    {
        *start = retarget_screen(start, to);
    }
    Ok(())
}

fn value_mentions_token(value: &Value, path: &str, skip_props: bool) -> bool {
    match value {
        Value::String(text) => TokenRef::parse(text).is_ok_and(|reference| {
            reference.path() == path && !(skip_props && reference.path().starts_with("props."))
        }),
        Value::Array(items) => items
            .iter()
            .any(|item| value_mentions_token(item, path, skip_props)),
        Value::Object(map) => map
            .values()
            .any(|item| value_mentions_token(item, path, skip_props)),
        _ => false,
    }
}

fn set_mentions_token(
    set: &std::collections::BTreeMap<String, Value>,
    path: &str,
    skip_props: bool,
) -> bool {
    set.values()
        .any(|value| value_mentions_token(value, path, skip_props))
}

fn node_token_locations(
    file: &str,
    root: &Node,
    path: &str,
    skip_props: bool,
    found: &mut Vec<String>,
) {
    if skip_props && path.starts_with("props.") {
        return;
    }
    for node in root.walk() {
        for (field, target) in node_token_refs(node) {
            if target == path {
                found.push(format!("{file} {}.{field}", node.id.as_str()));
            }
        }
    }
}

pub fn references_to_token(project: &Project, path: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (token_path, token) in project.tokens.entries() {
        let mentions = match &token.value {
            TokenValue::Single(value) => value_mentions_token(value, path, false),
            TokenValue::PerMode(map) => map
                .values()
                .any(|value| value_mentions_token(value, path, false)),
        };
        if mentions {
            found.push(format!("tokens.json {token_path}"));
        }
    }
    for (id, screen) in &project.screens {
        let file = format!("screens/{id}.json");
        node_token_locations(&file, &screen.root, path, false, &mut found);
        for (name, state) in &screen.states {
            for (i, ov) in state.overrides.iter().enumerate() {
                if set_mentions_token(&ov.set, path, false) {
                    found.push(format!("{file} states.{name}.overrides[{i}]"));
                }
                if let Some(node) = &ov.node {
                    let at = format!("{file} states.{name}.overrides[{i}]");
                    node_token_locations(&at, node, path, false, &mut found);
                }
            }
        }
    }
    for (id, component) in &project.components {
        let file = format!("components/{id}.json");
        node_token_locations(&file, &component.base, path, true, &mut found);
        for (i, rule) in component.variant_rules.iter().enumerate() {
            if set_mentions_token(&rule.set, path, true) {
                found.push(format!("{file} variantRules[{i}]"));
            }
        }
    }
    found
}

pub fn references_to_component(project: &Project, id: &str) -> Vec<String> {
    let mut found = Vec::new();
    let uses = |node: &Node| node.component.as_deref() == Some(id);
    for (screen_id, screen) in &project.screens {
        for node in screen.root.walk().filter(|n| uses(n)) {
            found.push(format!(
                "screens/{screen_id}.json {}.component",
                node.id.as_str()
            ));
        }
        for (name, state) in &screen.states {
            for (i, ov) in state.overrides.iter().enumerate() {
                let Some(added) = &ov.node else { continue };
                for node in added.walk().filter(|n| uses(n)) {
                    found.push(format!(
                        "screens/{screen_id}.json states.{name}.overrides[{i}] {}.component",
                        node.id.as_str()
                    ));
                }
            }
        }
    }
    for (component_id, component) in &project.components {
        for node in component.base.walk().filter(|n| uses(n)) {
            found.push(format!(
                "components/{component_id}.json {}.component",
                node.id.as_str()
            ));
        }
    }
    found
}

fn retarget(slot: &mut TokenRef, from: &str, to: &TokenRef) -> usize {
    if slot.path() == from {
        *slot = to.clone();
        1
    } else {
        0
    }
}

fn retarget_color(slot: &mut ColorValue, from: &str, to: &TokenRef) -> usize {
    match slot {
        ColorValue::Token(reference) => retarget(reference, from, to),
        ColorValue::Hex(_) => 0,
    }
}

fn retarget_dim(slot: &mut Dim, from: &str, to: &TokenRef) -> usize {
    match slot {
        Dim::Token(reference) => retarget(reference, from, to),
        Dim::Px(_) => 0,
    }
}

fn retarget_opt_dim(slot: &mut Option<Dim>, from: &str, to: &TokenRef) -> usize {
    slot.as_mut().map_or(0, |dim| retarget_dim(dim, from, to))
}

fn retarget_dims(slots: &mut [Dim], from: &str, to: &TokenRef) -> usize {
    slots
        .iter_mut()
        .map(|dim| retarget_dim(dim, from, to))
        .sum()
}

fn rewrite_node_fields(node: &mut Node, from: &str, to: &TokenRef) -> usize {
    let mut count = 0;
    match &mut node.fill {
        Some(Paint::Color(color)) => count += retarget_color(color, from, to),
        Some(Paint::Linear { stops, .. }) | Some(Paint::Radial { stops }) => {
            for stop in stops {
                count += retarget_color(&mut stop.color, from, to);
            }
        }
        Some(Paint::Image { .. }) | Some(Paint::Placeholder { .. }) | None => {}
    }
    if let Some(stroke) = &mut node.stroke {
        count += retarget_color(&mut stroke.color, from, to);
    }
    for entry in &mut node.effects {
        match entry {
            EffectEntry::Token(reference) => count += retarget(reference, from, to),
            EffectEntry::Effect(
                Effect::DropShadow { color, .. } | Effect::InnerShadow { color, .. },
            ) => count += retarget_color(color, from, to),
            EffectEntry::Effect(_) => {}
        }
    }
    match &mut node.radius {
        Some(Radius::All(dim)) => count += retarget_dim(dim, from, to),
        Some(Radius::Corners(dims)) => count += retarget_dims(dims, from, to),
        None => {}
    }
    if let Some(TextStyleValue::Token(reference)) = &mut node.style {
        count += retarget(reference, from, to);
    }
    if let Some(layout) = &mut node.layout {
        count += retarget_opt_dim(&mut layout.gap, from, to);
        match &mut layout.padding {
            Some(Padding::All(dim)) => count += retarget_dim(dim, from, to),
            Some(Padding::Sides(dims)) => count += retarget_dims(dims, from, to),
            None => {}
        }
    }
    if let Some(size) = &mut node.size {
        for slot in [&mut size.w, &mut size.h] {
            if let Some(SizeValue::Token(reference)) = slot {
                count += retarget(reference, from, to);
            }
        }
        for slot in [
            &mut size.min_w,
            &mut size.max_w,
            &mut size.min_h,
            &mut size.max_h,
        ] {
            count += retarget_opt_dim(slot, from, to);
        }
    }
    count
}

fn rewrite_tree(node: &mut Node, from: &str, to: &TokenRef) -> usize {
    rewrite_node_fields(node, from, to)
        + node
            .children
            .iter_mut()
            .map(|child| rewrite_tree(child, from, to))
            .sum::<usize>()
}

fn rewrite_value(value: &mut Value, from: &str, to: &TokenRef, skip_props: bool) -> bool {
    match value {
        Value::String(text) => {
            let hit = TokenRef::parse(text).is_ok_and(|reference| {
                reference.path() == from && !(skip_props && reference.path().starts_with("props."))
            });
            if hit {
                *text = to.to_string();
            }
            hit
        }
        Value::Array(items) => items.iter_mut().fold(false, |changed, item| {
            rewrite_value(item, from, to, skip_props) | changed
        }),
        Value::Object(map) => map.values_mut().fold(false, |changed, item| {
            rewrite_value(item, from, to, skip_props) | changed
        }),
        _ => false,
    }
}

fn rewrite_set(
    set: &mut std::collections::BTreeMap<String, Value>,
    from: &str,
    to: &TokenRef,
    skip_props: bool,
) -> usize {
    usize::from(set.values_mut().fold(false, |changed, value| {
        rewrite_value(value, from, to, skip_props) | changed
    }))
}

pub fn rewrite_token(project: &mut Project, from: &str, to: &str) -> Result<usize> {
    let target = TokenRef::parse(&format!("{{{to}}}"))?;
    let mut count = 0;
    for (_, token) in project.tokens.tokens_mut() {
        let changed = match &mut token.value {
            TokenValue::Single(value) => rewrite_value(value, from, &target, false),
            TokenValue::PerMode(map) => map.values_mut().fold(false, |changed, value| {
                rewrite_value(value, from, &target, false) | changed
            }),
        };
        count += usize::from(changed);
    }
    for screen in project.screens.values_mut() {
        count += rewrite_tree(&mut screen.root, from, &target);
        for state in screen.states.values_mut() {
            for ov in &mut state.overrides {
                count += rewrite_set(&mut ov.set, from, &target, false);
                if let Some(node) = &mut ov.node {
                    count += rewrite_tree(node, from, &target);
                }
            }
        }
    }
    let skip_props = from.starts_with("props.");
    for component in project.components.values_mut() {
        if !skip_props {
            count += rewrite_tree(&mut component.base, from, &target);
        }
        for rule in &mut component.variant_rules {
            count += rewrite_set(&mut rule.set, from, &target, true);
        }
    }
    Ok(count)
}
