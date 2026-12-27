use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use protodactyl_model::{
    ErrorCode, Flows, Manifest, ProtodactylError, Result, Target, Token, TokenType, TokenValue,
    Tokens, Tolerances, builtin_devices, to_canonical_bytes,
};
use protodactyl_ops::store::{WritePlan, commit, diff};
use serde_json::{Value, json};

use crate::cli::InitArgs;
use crate::context::init_root;
use crate::output::{emit_err, emit_ok};

const SCHEMA: &str = "protodactyl/1";
const DEFAULT_DEVICE: &str = "pixel-8";
const KEEP_DIRS: [&str; 5] = [
    "screens",
    "components",
    "assets/fonts",
    "assets/icons",
    "assets/images",
];

fn per_mode(light: &str, dark: &str) -> TokenValue {
    TokenValue::PerMode(BTreeMap::from([
        ("light".to_string(), json!(light)),
        ("dark".to_string(), json!(dark)),
    ]))
}

fn single(kind: TokenType, value: Value) -> Token {
    Token {
        kind,
        value: TokenValue::Single(value),
    }
}

fn layer(color: &str, y: i32, blur: u32, spread: i32) -> Value {
    json!({ "color": color, "offsetX": 0, "offsetY": y, "blur": blur, "spread": spread })
}

fn elevation(light: Vec<Value>, dark: Vec<Value>) -> Token {
    Token {
        kind: TokenType::Shadow,
        value: TokenValue::PerMode(BTreeMap::from([
            ("light".to_string(), Value::Array(light)),
            ("dark".to_string(), Value::Array(dark)),
        ])),
    }
}

fn typography(size: u32, weight: u32, line_height: u32) -> Token {
    single(
        TokenType::Typography,
        json!({
            "fontFamily": "Inter",
            "fontSize": size,
            "fontWeight": weight,
            "lineHeight": line_height,
        }),
    )
}

fn starter_tokens() -> Result<Tokens> {
    let mut tokens = Tokens::default();
    tokens.modes = vec!["light".to_string(), "dark".to_string()];
    let colors = [
        ("color.primary", "#2563EB", "#60A5FA"),
        ("color.on-primary", "#FFFFFF", "#0B1220"),
        ("color.surface", "#FFFFFF", "#0B1220"),
        ("color.on-surface", "#0F172A", "#E2E8F0"),
        ("color.on-surface-variant", "#475569", "#94A3B8"),
        ("color.outline-variant", "#CBD5E1", "#334155"),
        ("color.surface-container", "#E9EEF4", "#1A2438"),
    ];
    for (path, light, dark) in colors {
        let token = Token {
            kind: TokenType::Color,
            value: per_mode(light, dark),
        };
        tokens.set(path, token)?;
    }
    let dimensions = [
        ("space.xs", 4),
        ("space.sm", 8),
        ("space.md", 16),
        ("space.lg", 24),
        ("space.xl", 32),
        ("radius.sm", 8),
        ("radius.md", 12),
        ("radius.lg", 16),
        ("radius.full", 999),
    ];
    for (path, value) in dimensions {
        tokens.set(path, single(TokenType::Dimension, json!(value)))?;
    }
    tokens.set(
        "elevation.sm",
        elevation(
            vec![layer("#0000001A", 1, 2, 0)],
            vec![layer("#00000059", 1, 2, 0)],
        ),
    )?;
    tokens.set(
        "elevation.md",
        elevation(
            vec![layer("#0000001F", 2, 8, 0), layer("#0000000F", 1, 2, 0)],
            vec![layer("#00000066", 2, 10, 0)],
        ),
    )?;
    tokens.set(
        "elevation.lg",
        elevation(
            vec![layer("#00000024", 8, 24, -4), layer("#0000000F", 2, 6, 0)],
            vec![layer("#0000008C", 8, 24, -4)],
        ),
    )?;
    tokens.set("type.title", typography(28, 700, 34))?;
    tokens.set("type.headline", typography(24, 700, 32))?;
    tokens.set("type.body", typography(16, 400, 24))?;
    tokens.set("type.label", typography(16, 600, 24))?;
    tokens.set("type.caption", typography(13, 400, 18))?;
    Ok(tokens)
}

pub(crate) const KITS: [(&str, &str); 2] = [
    (
        "ios",
        "iOS look: button, nav-bar, tab-bar, list-cell, text-field, switch, segmented and sheet, iOS system colours with dark mode, Inter type scale, icons by name; pick it for iPhone mockups",
    ),
    (
        "material3",
        "Material 3 look: button, text-field, app-bar, list-item, card, nav-bar, switch and checkbox, Material 3 colours with dark mode, bundled SVG icons; pick it for Android mockups",
    ),
];

struct Kit {
    tokens: &'static str,
    components: &'static [(&'static str, &'static str)],
    icons: &'static [(&'static str, &'static str)],
}

macro_rules! kit_component {
    ($name:literal) => {
        (
            $name,
            include_str!(concat!("../../kits/material3/components/", $name, ".json")),
        )
    };
}

macro_rules! kit_icon {
    ($name:literal) => {
        (
            $name,
            include_str!(concat!("../../kits/material3/icons/", $name, ".svg")),
        )
    };
}

macro_rules! ios_component {
    ($name:literal) => {
        (
            $name,
            include_str!(concat!("../../kits/ios/components/", $name, ".json")),
        )
    };
}

const IOS: Kit = Kit {
    tokens: include_str!("../../kits/ios/tokens.json"),
    components: &[
        ios_component!("button"),
        ios_component!("list-cell"),
        ios_component!("nav-bar"),
        ios_component!("segmented"),
        ios_component!("sheet"),
        ios_component!("switch"),
        ios_component!("tab-bar"),
        ios_component!("text-field"),
    ],
    icons: &[],
};

const MATERIAL3: Kit = Kit {
    tokens: include_str!("../../kits/material3/tokens.json"),
    components: &[
        kit_component!("app-bar"),
        kit_component!("button"),
        kit_component!("card"),
        kit_component!("checkbox"),
        kit_component!("list-item"),
        kit_component!("nav-bar"),
        kit_component!("switch"),
        kit_component!("text-field"),
    ],
    icons: &[
        kit_icon!("add"),
        kit_icon!("arrow-back"),
        kit_icon!("check"),
        kit_icon!("close"),
        kit_icon!("favorite"),
        kit_icon!("home"),
        kit_icon!("more-vert"),
        kit_icon!("person"),
        kit_icon!("search"),
        kit_icon!("settings"),
        kit_icon!("star"),
    ],
};

pub(crate) fn kit_components() -> Vec<&'static str> {
    [&IOS, &MATERIAL3]
        .into_iter()
        .flat_map(|kit| kit.components.iter().map(|(name, _)| *name))
        .collect()
}

fn find_kit(name: &str) -> Result<&'static Kit> {
    match name {
        "material3" => Ok(&MATERIAL3),
        "ios" => Ok(&IOS),
        other => Err(
            ProtodactylError::new(ErrorCode::Usage, format!("unknown kit {other:?}"))
                .with_hint("available kits: ios, material3; run protodactyl kit list"),
        ),
    }
}

fn kit_tokens(kit: &Kit) -> Result<Tokens> {
    let json: Value = serde_json::from_str(kit.tokens)
        .map_err(|e| ProtodactylError::new(ErrorCode::Internal, format!("kit tokens: {e}")))?;
    let overlay = Tokens::from_json(&json)?;
    let mut tokens = starter_tokens()?;
    for (path, token) in overlay.entries() {
        tokens.set(path, token.clone())?;
    }
    Ok(tokens)
}

fn folder_name(root: &Path) -> String {
    root.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "project".to_string())
}

fn dedupe(targets: &[Target]) -> Vec<Target> {
    let mut unique = Vec::new();
    for target in targets {
        if !unique.contains(target) {
            unique.push(*target);
        }
    }
    unique
}

fn build_plan(root: &Path, args: &InitArgs) -> Result<WritePlan> {
    let kit_device = match args.kit.as_deref() {
        Some("ios") => "iphone-15",
        _ => DEFAULT_DEVICE,
    };
    let device = args.device.as_deref().unwrap_or(kit_device);
    let known = builtin_devices();
    if !known.iter().any(|d| d.id == device) {
        let ids: Vec<&str> = known.iter().map(|d| d.id.as_str()).collect();
        return Err(ProtodactylError::new(
            ErrorCode::DeviceNotFound,
            format!("unknown device {device:?}"),
        )
        .with_hint(format!("built-in devices: {}", ids.join(", "))));
    }
    let manifest = Manifest {
        schema: SCHEMA.to_string(),
        name: args.name.clone().unwrap_or_else(|| folder_name(root)),
        default_device: device.to_string(),
        targets: dedupe(&args.target),
        fonts: Vec::new(),
        id_tag_prefix: String::new(),
        tolerances: Tolerances::default(),
        devices: Vec::new(),
        capture: Default::default(),
    };
    let kit = args.kit.as_deref().map(find_kit).transpose()?;
    let tokens = match kit {
        Some(kit) => kit_tokens(kit)?,
        None => starter_tokens()?,
    };
    let flows = Flows {
        schema: SCHEMA.to_string(),
        start: None,
        links: Vec::new(),
    };
    let mut plan = WritePlan::default();
    plan.writes.insert(
        "protodactyl.json".to_string(),
        to_canonical_bytes(&manifest),
    );
    plan.writes.insert(
        "tokens.json".to_string(),
        to_canonical_bytes(&tokens.to_json()),
    );
    if let Some(kit) = kit {
        for (name, text) in kit.components {
            plan.writes
                .insert(format!("components/{name}.json"), text.as_bytes().to_vec());
        }
        for (name, text) in kit.icons {
            plan.writes
                .insert(format!("assets/icons/{name}.svg"), text.as_bytes().to_vec());
        }
    }
    plan.writes
        .insert("flows.json".to_string(), to_canonical_bytes(&flows));
    plan.writes
        .insert(".gitignore".to_string(), b".protodactyl/\n".to_vec());
    for dir in KEEP_DIRS {
        plan.writes.insert(format!("{dir}/.gitkeep"), Vec::new());
    }
    Ok(plan)
}

fn io_error(path: &Path, error: std::io::Error) -> ProtodactylError {
    ProtodactylError::new(
        ErrorCode::Io,
        format!("cannot create {}: {error}", path.display()),
    )
}

pub(crate) fn create(project: Option<PathBuf>, args: &InitArgs) -> Result<(Value, String)> {
    if let Some(name) = args.kit.as_deref() {
        find_kit(name)?;
    }
    let root = init_root(project)?;
    let design = root.join("design");
    if design.join("protodactyl.json").exists() {
        let hint = match args.kit.as_deref() {
            Some(name) => format!(
                "a kit is applied only when a project is created; to use the {name} kit, run protodactyl init --kit {name} in another folder, then bring its design/components/*.json over with protodactyl component put <file> and its tokens with protodactyl token set"
            ),
            None => "edit the existing project, or run \"protodactyl init\" in another folder"
                .to_string(),
        };
        return Err(ProtodactylError::new(
            ErrorCode::ProjectExists,
            format!(
                "{} already exists",
                design.join("protodactyl.json").display()
            ),
        )
        .with_hint(hint));
    }
    let plan = build_plan(&root, args)?;
    if args.write.dry_run {
        let data = json!({"diff": diff(&design, &plan)});
        return Ok((
            data,
            format!("dry run: would create {} files", plan.writes.len()),
        ));
    }
    let created_design = !design.exists();
    std::fs::create_dir_all(&design).map_err(|e| io_error(&design, e))?;
    let result = match commit(&design, &plan, args.write.expectation().as_ref()) {
        Ok(result) => result,
        Err(error) => {
            if created_design {
                let _ = std::fs::remove_dir(&design);
            }
            return Err(error);
        }
    };
    let text = format!(
        "initialized protodactyl project in {} ({} files)",
        design.display(),
        result.created.len()
    );
    let data = serde_json::to_value(&result)
        .map_err(|e| ProtodactylError::new(ErrorCode::Internal, e.to_string()))?;
    Ok((data, text))
}

pub fn run(json: bool, project: Option<PathBuf>, args: InitArgs) -> i32 {
    match create(project, &args) {
        Ok((data, text)) => emit_ok(json, data, Vec::new(), || text),
        Err(error) => emit_err(json, &error),
    }
}
