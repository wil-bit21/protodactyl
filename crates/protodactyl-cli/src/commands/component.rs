use std::collections::BTreeMap;
use std::path::PathBuf;

use protodactyl_model::suggest::closest;
use protodactyl_model::{
    Component, ErrorCode, Node, ProtodactylError, Result, from_json_bytes, rev,
};
use protodactyl_ops::Op;
use protodactyl_ops::store::project_rev_on_disk;
use serde_json::{Value, json};

use crate::cli::ComponentCommand;
use crate::commands::common::{Reply, finish, internal, load, parse_pairs, read_input, submit};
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
        ComponentCommand::Rm { id, write } => {
            submit(project, vec![Op::ComponentRm { id }], &write, None)
        }
    }
}
