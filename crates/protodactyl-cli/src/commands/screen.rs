use std::path::PathBuf;

use protodactyl_model::{ErrorCode, ProtodactylError, Result, Screen, from_json_bytes, rev};
use protodactyl_ops::Op;
use protodactyl_ops::store::project_rev_on_disk;
use serde_json::{Value, json};

use crate::cli::ScreenCommand;
use crate::commands::common::{
    Reply, finish, internal, load, parse_pairs, read_input, submit, submit_on_screen,
};
use crate::output::table;

fn list(project: Option<PathBuf>) -> Result<Reply> {
    let (_, loaded) = load(project)?;
    let mut data = Vec::new();
    let mut rows = vec![vec![
        "ID".to_string(),
        "NAME".into(),
        "DEVICE".into(),
        "STATES".into(),
    ]];
    for (id, screen) in &loaded.screens {
        let device = screen
            .device
            .clone()
            .unwrap_or_else(|| loaded.manifest.default_device.clone());
        let states: Vec<&String> = screen.states.keys().collect();
        rows.push(vec![
            id.clone(),
            screen.name.clone().unwrap_or_default(),
            device.clone(),
            states
                .iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(","),
        ]);
        data.push(json!({"id": id, "name": screen.name, "device": device, "states": states}));
    }
    Ok(Reply::new(Value::Array(data), table(&rows)))
}

fn show(project: Option<PathBuf>, id: &str) -> Result<Reply> {
    let (_, loaded) = load(project)?;
    loaded.screen(id)?;
    let key = format!("screens/{id}.json");
    let bytes = loaded.original.get(&key).ok_or_else(|| {
        ProtodactylError::new(
            ErrorCode::ScreenNotFound,
            format!("screen {id:?} not found"),
        )
    })?;
    let screen: Value = from_json_bytes(bytes, &key)?;
    let text = serde_json::to_string_pretty(&screen).map_err(internal)?;
    let project_rev = project_rev_on_disk(&loaded.design_dir())?;
    Ok(Reply::new(
        json!({"screen": screen, "rev": rev(bytes), "projectRev": project_rev}),
        text,
    ))
}

pub fn run(json: bool, project: Option<PathBuf>, command: ScreenCommand) -> i32 {
    finish(json, execute(project, command))
}

fn execute(project: Option<PathBuf>, command: ScreenCommand) -> Result<Reply> {
    match command {
        ScreenCommand::List => list(project),
        ScreenCommand::Show { screen } => show(project, &screen),
        ScreenCommand::Add {
            id,
            device,
            name,
            from,
            write,
        } => submit(
            project,
            vec![Op::ScreenAdd {
                id,
                device,
                name,
                from,
                root: None,
            }],
            &write,
            None,
        ),
        ScreenCommand::Rm { id, cascade, write } => {
            let op = Op::ScreenRm {
                id: id.clone(),
                cascade,
            };
            submit_on_screen(project, &id, vec![op], &write)
        }
        ScreenCommand::Rename { id, to, write } => {
            let op = Op::ScreenRename { id: id.clone(), to };
            submit_on_screen(project, &id, vec![op], &write)
        }
        ScreenCommand::Put { source, write } => {
            let (bytes, name) = read_input(&source)?;
            let screen: Screen = from_json_bytes(&bytes, &name).map_err(|e| {
                e.with_hint(
                    "run `protodactyl schema screen` for the screen shape and `protodactyl schema node` for node fields",
                )
            })?;
            let id = screen.id.as_str().to_string();
            submit_on_screen(project, &id, vec![Op::ScreenPut { screen }], &write)
        }
        ScreenCommand::Set { id, pairs, write } => {
            let op = Op::ScreenSet {
                screen: id.clone(),
                set: parse_pairs(&pairs)?,
            };
            submit_on_screen(project, &id, vec![op], &write)
        }
    }
}
