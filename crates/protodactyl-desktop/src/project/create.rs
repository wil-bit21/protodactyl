use protodactyl_model::{
    ErrorCode, Flows, Manifest, ProtodactylError, Result, Tokens, Tolerances, to_canonical_bytes,
};
use protodactyl_ops::store::{WritePlan, commit};
use serde_json::Value;
use std::path::Path;

const SCHEMA: &str = "protodactyl/1";
const STARTER_TOKENS: &str = include_str!("../../starter/tokens.json");
const KEEP: [&str; 5] = [
    "screens",
    "components",
    "assets/fonts",
    "assets/icons",
    "assets/images",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kit {
    Blank,
    Ios,
    Material,
}

pub const KITS: [(Kit, &str, &str); 3] = [
    (Kit::Blank, "Blank", "Starter tokens only"),
    (Kit::Ios, "iOS kit", "Native-looking iPhone components"),
    (
        Kit::Material,
        "Material 3 kit",
        "Android components and icons",
    ),
];

macro_rules! kit_files {
    ($kit:literal, $folder:literal, $extension:literal, [$($name:literal),*]) => {
        &[$((
            concat!($folder, "/", $name, $extension),
            include_str!(concat!("../../../protodactyl-cli/kits/", $kit, "/", $name, $extension)),
        )),*]
    };
}

type Files = &'static [(&'static str, &'static str)];

const IOS: Files = kit_files!(
    "ios",
    "",
    ".json",
    [
        "components/button",
        "components/list-cell",
        "components/nav-bar",
        "components/segmented",
        "components/sheet",
        "components/switch",
        "components/tab-bar",
        "components/text-field"
    ]
);
const MATERIAL: Files = kit_files!(
    "material3",
    "",
    ".json",
    [
        "components/app-bar",
        "components/button",
        "components/card",
        "components/checkbox",
        "components/list-item",
        "components/nav-bar",
        "components/switch",
        "components/text-field"
    ]
);
const MATERIAL_ICONS: Files = kit_files!(
    "material3",
    "assets",
    ".svg",
    [
        "icons/add",
        "icons/arrow-back",
        "icons/check",
        "icons/close",
        "icons/favorite",
        "icons/home",
        "icons/more-vert",
        "icons/person",
        "icons/search",
        "icons/settings",
        "icons/star"
    ]
);

impl Kit {
    fn device(self) -> &'static str {
        match self {
            Kit::Ios => "iphone-15",
            _ => "pixel-8",
        }
    }

    fn files(self) -> Vec<(&'static str, &'static str)> {
        match self {
            Kit::Blank => Vec::new(),
            Kit::Ios => IOS.to_vec(),
            Kit::Material => [MATERIAL, MATERIAL_ICONS].concat(),
        }
    }

    fn tokens(self) -> Option<&'static str> {
        match self {
            Kit::Blank => None,
            Kit::Ios => Some(include_str!(
                "../../../protodactyl-cli/kits/ios/tokens.json"
            )),
            Kit::Material => Some(include_str!(
                "../../../protodactyl-cli/kits/material3/tokens.json"
            )),
        }
    }
}

fn read_tokens(text: &str) -> Result<Tokens> {
    let json: Value = serde_json::from_str(text)
        .map_err(|error| ProtodactylError::new(ErrorCode::Internal, error.to_string()))?;
    Tokens::from_json(&json)
}

fn plan(root: &Path, kit: Kit) -> Result<WritePlan> {
    let manifest = Manifest {
        schema: SCHEMA.into(),
        name: root
            .file_name()
            .map_or("project".into(), |name| name.to_string_lossy().into_owned()),
        default_device: kit.device().into(),
        targets: Vec::new(),
        fonts: Vec::new(),
        id_tag_prefix: String::new(),
        tolerances: Tolerances::default(),
        devices: Vec::new(),
        capture: Default::default(),
    };
    let flows = Flows {
        schema: SCHEMA.into(),
        start: None,
        links: Vec::new(),
    };
    let mut tokens = read_tokens(STARTER_TOKENS)?;
    if let Some(text) = kit.tokens() {
        for (path, token) in read_tokens(text)?.entries() {
            tokens.set(path, token.clone())?;
        }
    }
    let mut plan = WritePlan::default();
    let writes = &mut plan.writes;
    writes.insert("protodactyl.json".into(), to_canonical_bytes(&manifest));
    writes.insert("tokens.json".into(), to_canonical_bytes(&tokens.to_json()));
    writes.insert("flows.json".into(), to_canonical_bytes(&flows));
    writes.insert(".gitignore".into(), b".protodactyl/\n".to_vec());
    for (path, text) in kit.files() {
        writes.insert(path.trim_start_matches('/').into(), text.as_bytes().into());
    }
    for folder in KEEP {
        writes.insert(format!("{folder}/.gitkeep"), Vec::new());
    }
    Ok(plan)
}

/// Starts a project in `root`, the way `protodactyl init` does.
pub fn create(root: &Path, kit: Kit) -> Result<()> {
    let design = root.join("design");
    if design.join("protodactyl.json").exists() {
        return Err(ProtodactylError::new(
            ErrorCode::ProjectExists,
            "This folder already has a project. Open it instead.",
        ));
    }
    let plan = plan(root, kit)?;
    std::fs::create_dir_all(&design).map_err(|error| {
        ProtodactylError::new(
            ErrorCode::Io,
            format!("cannot create {}: {error}", design.display()),
        )
    })?;
    commit(&design, &plan, None).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use protodactyl_model::Project;
    use protodactyl_model::validate::{Severity, validate};

    #[test]
    fn every_kit_starts_a_valid_project() {
        for (kit, name, _) in KITS {
            let folder = tempfile::tempdir().unwrap();
            create(folder.path(), kit).unwrap();
            let project = Project::load(folder.path()).unwrap();
            let errors: Vec<_> = validate(&project)
                .into_iter()
                .filter(|found| found.severity == Severity::Error)
                .collect();
            assert!(errors.is_empty(), "{name}: {errors:?}");
            assert_eq!(project.components.is_empty(), kit == Kit::Blank);
            assert!(create(folder.path(), kit).is_err());
        }
    }
}
