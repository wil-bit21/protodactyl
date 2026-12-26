use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;

use crate::canonical::{from_json_bytes, to_canonical_bytes};
use crate::component::Component;
use crate::error::{ErrorCode, ProtodactylError, Result};
use crate::flows::Flows;
use crate::manifest::Manifest;
use crate::screen::Screen;
use crate::tokens::Tokens;

#[derive(Debug, Clone)]
pub struct Project {
    pub root: PathBuf,
    pub manifest: Manifest,
    pub tokens: Tokens,
    pub screens: BTreeMap<String, Screen>,
    pub components: BTreeMap<String, Component>,
    pub flows: Flows,
    pub original: BTreeMap<String, Vec<u8>>,
    pub pending_assets: BTreeSet<String>,
}

fn io_error(path: &Path, err: std::io::Error) -> ProtodactylError {
    ProtodactylError::new(
        ErrorCode::Io,
        format!("cannot read {}: {err}", path.display()),
    )
}

fn read_optional(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(io_error(path, err)),
    }
}

fn read_collection<T: DeserializeOwned>(
    design: &Path,
    folder: &str,
    original: &mut BTreeMap<String, Vec<u8>>,
) -> Result<BTreeMap<String, T>> {
    let dir = design.join(folder);
    let mut items = BTreeMap::new();
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(items),
        Err(err) => return Err(io_error(&dir, err)),
    };
    for entry in entries {
        let path = entry.map_err(|err| io_error(&dir, err))?.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") || !path.is_file() {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let relative = format!("{folder}/{stem}.json");
        let bytes = fs::read(&path).map_err(|err| io_error(&path, err))?;
        let item = from_json_bytes::<T>(&bytes, &relative)?;
        original.insert(relative, bytes);
        items.insert(stem.to_string(), item);
    }
    Ok(items)
}

fn parse_collection<T: DeserializeOwned>(
    files: &BTreeMap<String, Vec<u8>>,
    folder: &str,
    original: &mut BTreeMap<String, Vec<u8>>,
) -> Result<BTreeMap<String, T>> {
    let mut items = BTreeMap::new();
    let prefix = format!("{folder}/");
    for (key, bytes) in files {
        let Some(name) = key.strip_prefix(&prefix) else {
            continue;
        };
        let Some(stem) = name.strip_suffix(".json") else {
            continue;
        };
        if stem.is_empty() || stem.contains('/') {
            continue;
        }
        let item = from_json_bytes::<T>(bytes, key)?;
        original.insert(key.clone(), bytes.clone());
        items.insert(stem.to_string(), item);
    }
    Ok(items)
}

fn not_found<T>(
    code: ErrorCode,
    kind: &str,
    id: &str,
    items: &BTreeMap<String, T>,
) -> ProtodactylError {
    let hint = if items.is_empty() {
        format!("no {kind}s yet")
    } else {
        let ids: Vec<&str> = items.keys().map(String::as_str).collect();
        format!("existing {kind}s: {}", ids.join(", "))
    };
    ProtodactylError::new(code, format!("{kind} {id:?} not found")).with_hint(hint)
}

impl Project {
    pub fn discover(start: &Path) -> Result<PathBuf> {
        let start = std::path::absolute(start).map_err(|err| {
            ProtodactylError::new(
                ErrorCode::Io,
                format!("cannot resolve {}: {err}", start.display()),
            )
        })?;
        let mut current = Some(start.as_path());
        while let Some(dir) = current {
            if dir.join("design").join("protodactyl.json").is_file() {
                return Ok(dir.to_path_buf());
            }
            current = dir.parent();
        }
        Err(ProtodactylError::new(
            ErrorCode::NoProject,
            format!("no protodactyl project found from {}", start.display()),
        )
        .with_hint("run \"protodactyl init\" in your app's root folder"))
    }

    pub fn load(root: &Path) -> Result<Project> {
        let design = root.join("design");
        let mut original = BTreeMap::new();

        let manifest_path = design.join("protodactyl.json");
        let manifest_bytes = read_optional(&manifest_path)?.ok_or_else(|| {
            ProtodactylError::new(
                ErrorCode::NoProject,
                format!("{} does not exist", manifest_path.display()),
            )
            .with_hint("run \"protodactyl init\" in your app's root folder")
        })?;
        let manifest = from_json_bytes::<Manifest>(&manifest_bytes, "protodactyl.json")?;
        original.insert("protodactyl.json".to_string(), manifest_bytes);

        let tokens = match read_optional(&design.join("tokens.json"))? {
            Some(bytes) => {
                let value = from_json_bytes::<serde_json::Value>(&bytes, "tokens.json")?;
                let tokens = Tokens::from_json(&value).map_err(|mut error| {
                    error.message = format!("tokens.json: {}", error.message);
                    error
                })?;
                original.insert("tokens.json".to_string(), bytes);
                tokens
            }
            None => Tokens::default(),
        };

        let flows = match read_optional(&design.join("flows.json"))? {
            Some(bytes) => {
                let flows = from_json_bytes::<Flows>(&bytes, "flows.json")?;
                original.insert("flows.json".to_string(), bytes);
                flows
            }
            None => Flows {
                schema: "protodactyl/1".to_string(),
                start: None,
                links: Vec::new(),
            },
        };

        let screens = read_collection::<Screen>(&design, "screens", &mut original)?;
        let components = read_collection::<Component>(&design, "components", &mut original)?;

        Ok(Project {
            root: root.to_path_buf(),
            manifest,
            tokens,
            screens,
            components,
            flows,
            original,
            pending_assets: BTreeSet::new(),
        })
    }

    pub fn from_files(files: BTreeMap<String, Vec<u8>>, root: PathBuf) -> Result<Project> {
        let mut original = BTreeMap::new();

        let manifest_bytes = files.get("protodactyl.json").ok_or_else(|| {
            ProtodactylError::new(ErrorCode::NoProject, "protodactyl.json is missing")
                .with_hint("run \"protodactyl init\" in your app's root folder")
        })?;
        let manifest = from_json_bytes::<Manifest>(manifest_bytes, "protodactyl.json")?;
        original.insert("protodactyl.json".to_string(), manifest_bytes.clone());

        let tokens = match files.get("tokens.json") {
            Some(bytes) => {
                let value = from_json_bytes::<serde_json::Value>(bytes, "tokens.json")?;
                let tokens = Tokens::from_json(&value).map_err(|mut error| {
                    error.message = format!("tokens.json: {}", error.message);
                    error
                })?;
                original.insert("tokens.json".to_string(), bytes.clone());
                tokens
            }
            None => Tokens::default(),
        };

        let flows = match files.get("flows.json") {
            Some(bytes) => {
                let flows = from_json_bytes::<Flows>(bytes, "flows.json")?;
                original.insert("flows.json".to_string(), bytes.clone());
                flows
            }
            None => Flows {
                schema: "protodactyl/1".to_string(),
                start: None,
                links: Vec::new(),
            },
        };

        let screens = parse_collection::<Screen>(&files, "screens", &mut original)?;
        let components = parse_collection::<Component>(&files, "components", &mut original)?;

        Ok(Project {
            root,
            manifest,
            tokens,
            screens,
            components,
            flows,
            original,
            pending_assets: BTreeSet::new(),
        })
    }

    pub fn design_dir(&self) -> PathBuf {
        self.root.join("design")
    }

    pub fn files(&self) -> BTreeMap<String, Vec<u8>> {
        let mut files = BTreeMap::new();
        files.insert(
            "protodactyl.json".to_string(),
            to_canonical_bytes(&self.manifest),
        );
        files.insert(
            "tokens.json".to_string(),
            to_canonical_bytes(&self.tokens.to_json()),
        );
        files.insert("flows.json".to_string(), to_canonical_bytes(&self.flows));
        for (id, screen) in &self.screens {
            files.insert(format!("screens/{id}.json"), to_canonical_bytes(screen));
        }
        for (id, component) in &self.components {
            files.insert(
                format!("components/{id}.json"),
                to_canonical_bytes(component),
            );
        }
        files
    }

    pub fn screen(&self, id: &str) -> Result<&Screen> {
        self.screens
            .get(id)
            .ok_or_else(|| not_found(ErrorCode::ScreenNotFound, "screen", id, &self.screens))
    }

    pub fn screen_mut(&mut self, id: &str) -> Result<&mut Screen> {
        if !self.screens.contains_key(id) {
            return Err(not_found(
                ErrorCode::ScreenNotFound,
                "screen",
                id,
                &self.screens,
            ));
        }
        Ok(self.screens.get_mut(id).expect("checked above"))
    }

    pub fn component(&self, id: &str) -> Result<&Component> {
        self.components.get(id).ok_or_else(|| {
            not_found(
                ErrorCode::ComponentNotFound,
                "component",
                id,
                &self.components,
            )
        })
    }

    pub fn component_mut(&mut self, id: &str) -> Result<&mut Component> {
        if !self.components.contains_key(id) {
            return Err(not_found(
                ErrorCode::ComponentNotFound,
                "component",
                id,
                &self.components,
            ));
        }
        Ok(self.components.get_mut(id).expect("checked above"))
    }
}
