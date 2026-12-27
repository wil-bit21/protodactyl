use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use protodactyl_model::suggest::closest;
use protodactyl_model::{
    Component, ErrorCode, Node, Project, ProtodactylError, Result, from_json_bytes, rev,
};
use protodactyl_ops::Op;
use protodactyl_ops::store::project_rev_on_disk;
use serde_json::{Value, json};

use crate::cli::{ComponentCommand, WriteFlags};
use crate::commands::common::{
    Reply, finish, internal, load, parse_pairs, read_input, submit, submit_with_files,
};
use crate::output::table;

fn list(project: Option<PathBuf>) -> Result<Reply> {
    let (_, loaded) = load(project)?;
    let mut data = Vec::new();
    let mut rows = vec![vec!["ID".to_string(), "PROPS".into(), "VARIANTS".into()]];
    for (id, component) in &loaded.components {
        let props: Vec<&String> = component.props.keys().collect();
        let variants: Vec<&String> = component.variants.keys().collect();
        rows.push(vec![
            id.clone(),
            props
                .iter()
                .map(|p| p.as_str())
                .collect::<Vec<_>>()
                .join(","),
            variants
                .iter()
                .map(|v| v.as_str())
                .collect::<Vec<_>>()
                .join(","),
        ]);
        data.push(json!({"id": id, "props": props, "variants": variants}));
    }
    Ok(Reply::new(Value::Array(data), table(&rows)))
}

fn show(project: Option<PathBuf>, id: &str) -> Result<Reply> {
    let (_, loaded) = load(project)?;
    loaded.component(id)?;
    let key = format!("components/{id}.json");
    let bytes = loaded.original.get(&key).ok_or_else(|| {
        ProtodactylError::new(
            ErrorCode::ComponentNotFound,
            format!("component {id:?} not found"),
        )
    })?;
    let component: Value = from_json_bytes(bytes, &key)?;
    let text = serde_json::to_string_pretty(&component).map_err(internal)?;
    let project_rev = project_rev_on_disk(&loaded.design_dir())?;
    Ok(Reply::new(
        json!({"component": component, "rev": rev(bytes), "projectRev": project_rev}),
        text,
    ))
}

fn node_path(node: &Node, id: &str, trail: &mut Vec<String>) -> bool {
    if node.id.as_str() == id {
        return true;
    }
    for (index, child) in node.children.iter().enumerate() {
        trail.push(format!("children.{index}"));
        if node_path(child, id, trail) {
            return true;
        }
        trail.pop();
    }
    false
}

fn scoped_to_node(
    project: Option<PathBuf>,
    component: &str,
    node: &str,
    set: BTreeMap<String, Value>,
) -> Result<BTreeMap<String, Value>> {
    let (_, loaded) = load(project)?;
    let found = loaded.component(component)?;
    let mut trail = vec!["base".to_string()];
    if !node_path(&found.base, node, &mut trail) {
        let ids: Vec<&str> = found.base.walk().map(|n| n.id.as_str()).collect();
        let mut error = ProtodactylError::new(
            ErrorCode::NodeNotFound,
            format!("component {component:?} has no node {node:?}"),
        )
        .with_hint(format!("the nodes in {component} are: {}", ids.join(", ")));
        if let Some(near) = closest(node, ids.iter().copied()) {
            error.hint = error
                .hint
                .map(|hint| format!("did you mean {near:?}? {hint}"));
        }
        return Err(error);
    }
    let prefix = trail.join(".");
    Ok(set
        .into_iter()
        .map(|(key, value)| (format!("{prefix}.{key}"), value))
        .collect())
}

fn strings<'a>(value: &'a Value, found: &mut Vec<&'a str>) {
    match value {
        Value::String(text) => found.push(text),
        Value::Array(items) => items.iter().for_each(|item| strings(item, found)),
        Value::Object(fields) => fields.values().for_each(|item| strings(item, found)),
        _ => {}
    }
}

fn token_paths(value: &Value) -> Vec<String> {
    let mut texts = Vec::new();
    strings(value, &mut texts);
    texts
        .iter()
        .filter_map(|text| text.strip_prefix('{')?.strip_suffix('}'))
        .map(str::to_string)
        .collect()
}

fn needed_components(library: &Project, ids: Vec<String>) -> Result<BTreeSet<String>> {
    let mut wanted = match ids.is_empty() {
        true => library.components.keys().cloned().collect(),
        false => ids,
    };
    let mut needed = BTreeSet::new();
    while let Some(id) = wanted.pop() {
        let component = library.component(&id)?;
        if !needed.insert(id) {
            continue;
        }
        wanted.extend(
            component
                .base
                .walk()
                .filter_map(|node| node.component.clone()),
        );
        wanted.extend(component.variant_rules.iter().filter_map(|rule| {
            let swapped = rule.set.get("component")?.as_str()?;
            Some(swapped.to_string())
        }));
    }
    Ok(needed)
}

fn token_ops(library: &Project, here: &Project, all: bool, mut paths: Vec<String>) -> Vec<Op> {
    let doc = library.tokens.to_json();
    let mut seen = BTreeSet::new();
    let mut ops = Vec::new();
    while let Some(path) = paths.pop() {
        let Some(token) = library.tokens.get(&path) else {
            continue;
        };
        if !seen.insert(path.clone()) {
            continue;
        }
        let stored = path
            .split('.')
            .try_fold(&doc, |node, part| node.get(part))
            .and_then(|leaf| leaf.get("$value"))
            .cloned()
            .unwrap_or(Value::Null);
        paths.extend(token_paths(&stored));
        if !all && here.tokens.get(&path).is_some() {
            continue;
        }
        let modes = &library.tokens.modes;
        let by_mode = stored
            .as_object()
            .filter(|map| !map.is_empty() && map.keys().all(|key| modes.contains(key)));
        let set = |value: Value, mode: Option<String>| Op::TokenSet {
            path: path.clone(),
            value,
            mode,
            kind: Some(token.kind),
        };
        match by_mode {
            Some(map) => ops.extend(
                map.iter()
                    .filter(|(mode, _)| here.tokens.modes.contains(mode))
                    .map(|(mode, value)| set(value.clone(), Some(mode.clone()))),
            ),
            None => ops.push(set(stored, None)),
        }
    }
    ops
}

fn pull(
    project: Option<PathBuf>,
    from: PathBuf,
    ids: Vec<String>,
    tokens: bool,
    write: &WriteFlags,
) -> Result<Reply> {
    let (_, here) = load(project.clone())?;
    let (library_root, library) = load(Some(from))?;
    let needed = needed_components(&library, ids)?;
    let mut paths = Vec::new();
    let mut files = BTreeMap::new();
    let mut puts = Vec::new();
    for id in &needed {
        let component = library.component(id)?;
        let value = serde_json::to_value(component).map_err(internal)?;
        paths.extend(token_paths(&value));
        let mut texts = Vec::new();
        strings(&value, &mut texts);
        for name in texts.iter().filter(|text| is_file_name(text)) {
            let path = library_root.join("design/assets").join(name);
            if let Ok(bytes) = std::fs::read(path) {
                files.insert(format!("assets/{name}"), bytes);
            }
        }
        puts.push(Op::ComponentPut {
            component: component.clone(),
        });
    }
    let mut ops = token_ops(&library, &here, tokens, paths);
    ops.append(&mut puts);
    submit_with_files(project, ops, write, &files)
}

fn is_file_name(text: &str) -> bool {
    let safe =
        |part: &str| !part.is_empty() && !part.starts_with('.') && !part.contains([':', '\\']);
    text.contains('.') && !text.contains(char::is_whitespace) && text.split('/').all(safe)
}

pub fn run(json: bool, project: Option<PathBuf>, command: ComponentCommand) -> i32 {
    finish(json, execute(project, command))
}

fn execute(project: Option<PathBuf>, command: ComponentCommand) -> Result<Reply> {
    match command {
        ComponentCommand::List => list(project),
        ComponentCommand::Show { id } => show(project, &id),
        ComponentCommand::Add { source, write } => {
            let (bytes, name) = read_input(&source)?;
            let component: Component = from_json_bytes(&bytes, &name)?;
            submit(project, vec![Op::ComponentAdd { component }], &write, None)
        }
        ComponentCommand::Put { source, write } => {
            let (bytes, name) = read_input(&source)?;
            let component: Component = from_json_bytes(&bytes, &name).map_err(|e| {
                e.with_hint(
                    "run `protodactyl schema component` for the component shape and `protodactyl schema node` for node fields",
                )
            })?;
            submit(project, vec![Op::ComponentPut { component }], &write, None)
        }
        ComponentCommand::Set {
            id,
            node,
            pairs,
            write,
        } => {
            let mut set = parse_pairs(&pairs)?;
            crate::commands::node::edge_list_as_array(&mut set);
            if let Some(node) = node {
                set = scoped_to_node(project.clone(), &id, &node, set)?;
            }
            submit(project, vec![Op::ComponentSet { id, set }], &write, None)
        }
        ComponentCommand::Pull {
            from,
            ids,
            tokens,
            write,
        } => pull(project, from, ids, tokens, &write),
        ComponentCommand::Rm { id, write } => {
            submit(project, vec![Op::ComponentRm { id }], &write, None)
        }
    }
}
