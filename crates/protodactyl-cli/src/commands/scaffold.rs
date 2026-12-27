use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use protodactyl_context::{ExportTarget, build_context};
use protodactyl_model::{
    DiskAssets, ErrorCode, Platform, Project, ProtodactylError, Result, ScreenRef,
};
use protodactyl_ops::Op;
use serde_json::{Value, json};

use crate::cli::{CompareArgs, CompareFormat, DeviceFlags, ScaffoldCommand};
use crate::commands::common::{Reply, finish, load, submit, usage};

pub fn run(json: bool, project: Option<PathBuf>, command: ScaffoldCommand) -> i32 {
    finish(json, execute(project, command))
}

fn execute(project: Option<PathBuf>, command: ScaffoldCommand) -> Result<Reply> {
    match command {
        ScaffoldCommand::Web { screen, url, write } => {
            let (_, loaded) = load(project.clone())?;
            let sref = ScreenRef::parse(&screen)?;
            let assets = DiskAssets::new(loaded.design_dir());
            let bundle = build_context(&loaded, &sref, ExportTarget::Web, None, &assets)?;
            let key = format!("capture.web.{screen}");
            let set = BTreeMap::from([(key, Value::String(url))]);
            let mut reply = submit(project, vec![Op::ManifestSet { set }], &write, None)?;
            let written = reply.data.take();
            let text = format!(
                "{}\ntag each element with {}",
                reply.text, bundle.tagging.pattern
            );
            reply.data = json!({
                "tagging": bundle.tagging.pattern,
                "nodes": bundle.tagging.nodes,
                "write": written,
            });
            reply.text = text;
            Ok(reply)
        }
        ScaffoldCommand::Html {
            out,
            stylesheet,
            one_stylesheet,
            force,
            check,
        } => {
            let (root, loaded) = load(project.clone())?;
            let written = crate::commands::html::scaffold(
                &root,
                project.clone(),
                &loaded,
                out,
                &stylesheet,
                one_stylesheet,
                force,
            )?;
            if check {
                checked(project, written)
            } else {
                Ok(written)
            }
        }
        ScaffoldCommand::Rn {
            screen,
            component,
            force,
        } => {
            let (root, loaded) = load(project)?;
            scaffold_rn(&root, &loaded, &screen, component.as_deref(), force)
        }
        ScaffoldCommand::Flutter {
            screen,
            adapter_path,
            force,
        } => {
            let (root, loaded) = load(project)?;
            scaffold_flutter(&root, &loaded, &screen, adapter_path.as_deref(), force)
        }
        ScaffoldCommand::Compose {
            screen,
            module,
            package,
            force,
            wire,
            adapter_path,
            maven_local,
        } => {
            let (root, loaded) = load(project)?;
            crate::commands::compose::scaffold(
                &root,
                &loaded,
                crate::commands::compose::ScaffoldArgs {
                    screen: &screen,
                    module: module.as_deref(),
                    package: package.as_deref(),
                    force,
                    wire,
                    adapter_path: adapter_path.as_deref(),
                    maven_local,
                },
            )
        }
    }
}

const SCREEN_TEMPLATE: &str = include_str!("../../templates/rn/screen.tsx.tmpl");
const ROUTE_TEMPLATE: &str = include_str!("../../templates/rn/route.tsx.tmpl");
const STRUCTURAL_TEMPLATE: &str = include_str!("../../templates/rn/structural.test.tsx.tmpl");

fn checked(project: Option<PathBuf>, written: Reply) -> Result<Reply> {
    let args = CompareArgs {
        screen: None,
        all: true,
        target: Some("web".to_string()),
        capture: None,
        format: CompareFormat::Md,
        strict: false,
        mode: None,
        url: None,
        route: None,
        harness: false,
        structural: false,
        module: None,
        device: DeviceFlags {
            source: None,
            serial: None,
            as_is: false,
            adb_fixture: None,
            device: None,
        },
    };
    let compared = crate::commands::compare::execute(project, args, false)?;
    let summary = &compared.data["summary"];
    let quiet = summary["pass"] == true && summary["warnings"] == 0;
    let result = if quiet {
        format!("checked: all {} pages match the mockup", summary["screens"])
    } else {
        compared.text.trim_end().to_string()
    };
    let head = written
        .text
        .split(" Check the pages with:")
        .next()
        .unwrap_or_default();
    let mut reply = Reply::new(
        json!({"files": written.data["files"], "compare": compared.data}),
        format!("{head}\n{result}"),
    )
    .with_exit(compared.exit);
    reply.warnings = compared.warnings;
    Ok(reply)
}

fn has_expo_router(root: &Path) -> bool {
    let Ok(bytes) = std::fs::read(root.join("package.json")) else {
        return false;
    };
    let Ok(value) = serde_json::from_slice::<Value>(&bytes) else {
        return false;
    };
    ["dependencies", "devDependencies", "peerDependencies"]
        .iter()
        .any(|section| {
            value
                .get(section)
                .and_then(|s| s.get("expo-router"))
                .is_some()
        })
}

fn state_key(name: &str) -> String {
    let mut chars = name.chars();
    let plain = chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_' || c == '$')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$');
    if plain {
        name.to_string()
    } else {
        serde_json::to_string(name).unwrap_or_else(|_| format!("\"{name}\""))
    }
}

pub(crate) fn fill(template: &str, pairs: &[(&str, &str)]) -> String {
    let mut text = template.to_string();
    for (key, value) in pairs {
        text = text.replace(&format!("{{{{{key}}}}}"), value);
    }
    text
}

fn scaffold_rn(
    root: &Path,
    project: &Project,
    screen: &str,
    component: Option<&str>,
    force: bool,
) -> Result<Reply> {
    let sref = ScreenRef::parse(screen)?;
    if sref.state.is_some() {
        return Err(usage(
            "scaffold rn takes a screen, not a state",
            "pass the screen id; every mockup state gets an entry",
        ));
    }
    let id = sref.screen.as_str();
    let mockup = project.screen(id)?;
    if !root.join("app").is_dir() || !has_expo_router(root) {
        return Err(usage(
            "harness mode needs Expo Router; use route mode with --route",
            "add expo-router and an app/ folder, or capture with protodactyl capture rn <screen> --route <path>",
        ));
    }
    let device_id = mockup
        .device
        .clone()
        .unwrap_or_else(|| project.manifest.default_device.clone());
    let platform = match project.manifest.device(&device_id).map(|d| d.platform) {
        Some(Platform::Android) => {
            "  platform: \"android\",
"
        }
        Some(Platform::Ios) => {
            "  platform: \"ios\",
"
        }
        _ => "",
    };
    let mut names = vec!["default".to_string()];
    names.extend(mockup.states.keys().filter(|k| *k != "default").cloned());
    let states = names
        .iter()
        .map(|name| format!("    {}: {{}},", state_key(name)))
        .collect::<Vec<_>>()
        .join(
            "
",
        );
    let default_component = format!("../app/{id}");
    let component = component.unwrap_or(&default_component);
    let screen_file = format!("protodactyl/{id}.screen.tsx");
    let route_file = format!("app/__protodactyl__/{id}.tsx");
    let test_file = format!("protodactyl/{id}.structural.test.tsx");
    let files = [
        (
            screen_file,
            fill(
                SCREEN_TEMPLATE,
                &[
                    ("component", component),
                    ("states", &states),
                    ("platform", platform),
                ],
            ),
        ),
        (route_file, fill(ROUTE_TEMPLATE, &[("screen", id)])),
        (
            test_file,
            fill(
                STRUCTURAL_TEMPLATE,
                &[("screen", id), ("device", &device_id)],
            ),
        ),
    ];
    if !force {
        let existing: Vec<&str> = files
            .iter()
            .filter(|(name, _)| root.join(name).exists())
            .map(|(name, _)| name.as_str())
            .collect();
        if !existing.is_empty() {
            return Err(usage(
                format!("{} already exists", existing.join(", ")),
                "pass --force to overwrite the scaffolded files",
            ));
        }
    }
    for (name, text) in &files {
        let path = root.join(name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| {
                ProtodactylError::new(ErrorCode::Io, format!("{}: {e}", parent.display()))
            })?;
        }
        std::fs::write(&path, text).map_err(|e| {
            ProtodactylError::new(ErrorCode::Io, format!("{}: {e}", path.display()))
        })?;
    }
    let names: Vec<&str> = files.iter().map(|(name, _)| name.as_str()).collect();
    let text = names
        .iter()
        .map(|name| format!("wrote {name}"))
        .collect::<Vec<_>>()
        .join(
            "
",
        );
    Ok(Reply::new(json!({"files": names}), text))
}

const FLUTTER_TEMPLATE: &str =
    include_str!("../../templates/flutter/screen_protodactyl_test.dart.tmpl");

pub(crate) fn dart_string(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\'' => out.push_str("\\'"),
            '$' => out.push_str("\\$"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out
}

pub(crate) fn plain_path(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    match text.strip_prefix("//?/") {
        Some(rest) if !rest.starts_with("UNC/") => rest.to_string(),
        _ => text,
    }
}

pub(crate) fn relative_path(from: &Path, to: &Path) -> String {
    let from_parts: Vec<_> = from.components().collect();
    let to_parts: Vec<_> = to.components().collect();
    let common = from_parts
        .iter()
        .zip(&to_parts)
        .take_while(|(a, b)| a == b)
        .count();
    if common == 0 {
        return plain_path(to);
    }
    let mut parts: Vec<String> = vec!["..".to_string(); from_parts.len() - common];
    parts.extend(
        to_parts[common..]
            .iter()
            .map(|c| c.as_os_str().to_string_lossy().into_owned()),
    );
    if parts.is_empty() {
        ".".to_string()
    } else {
        parts.join("/")
    }
}

fn has_protodactyl_dependency(pubspec: &str) -> bool {
    pubspec
        .lines()
        .any(|line| line.trim_start().starts_with("protodactyl_flutter:") && line.starts_with(' '))
}

fn leading_spaces(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}

fn add_dev_dependency(pubspec: &str, path: &str) -> Option<String> {
    let eol = if pubspec.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let quoted = serde_json::to_string(path).unwrap_or_else(|_| format!("\"{path}\""));
    let key_line = |line: &str| {
        line.strip_prefix("dev_dependencies:").is_some_and(|rest| {
            let rest = rest.trim();
            rest.is_empty() || rest.starts_with('#')
        })
    };
    let lines: Vec<&str> = pubspec.split_inclusive('\n').collect();
    let bare = |line: &str| line.trim_end_matches(['\r', '\n']).to_string();
    let keys: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.starts_with("dev_dependencies:"))
        .map(|(i, _)| i)
        .collect();
    if keys.is_empty() {
        let mut out = pubspec.to_string();
        if !out.is_empty() && !out.ends_with('\n') {
            out.push_str(eol);
        }
        out.push_str(&format!(
            "{eol}dev_dependencies:{eol}  protodactyl_flutter:{eol}    path: {quoted}{eol}"
        ));
        return Some(out);
    }
    if keys.len() != 1 || !key_line(&bare(lines[keys[0]])) {
        return None;
    }
    let key = keys[0];
    let mut indent = None;
    for line in &lines[key + 1..] {
        let text = bare(line);
        let trimmed = text.trim_start();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if text.starts_with('\t') || trimmed.starts_with("- ") || trimmed == "-" {
            return None;
        }
        let spaces = leading_spaces(&text);
        if spaces == 0 {
            break;
        }
        indent = Some(indent.map_or(spaces, |current: usize| current.min(spaces)));
    }
    let step = indent.unwrap_or(2);
    let pad = " ".repeat(step);
    let deeper = " ".repeat(step * 2);
    let entry = format!("{pad}protodactyl_flutter:{eol}{deeper}path: {quoted}{eol}");
    let mut out = String::new();
    for (i, line) in lines.iter().enumerate() {
        out.push_str(line);
        if i == key {
            if !line.ends_with('\n') {
                out.push_str(eol);
            }
            out.push_str(&entry);
        }
    }
    Some(out)
}

pub(crate) fn write_atomic(path: &Path, text: &str) -> Result<()> {
    let mut name = path.as_os_str().to_os_string();
    name.push(".protodactyl.tmp");
    let temp = PathBuf::from(name);
    let io = |e: std::io::Error| {
        ProtodactylError::new(ErrorCode::Io, format!("{}: {e}", path.display()))
    };
    std::fs::write(&temp, text).map_err(io)?;
    std::fs::rename(&temp, path).map_err(|e| {
        let _ = std::fs::remove_file(&temp);
        io(e)
    })
}

fn scaffold_flutter(
    root: &Path,
    project: &Project,
    screen: &str,
    adapter_path: Option<&Path>,
    force: bool,
) -> Result<Reply> {
    let sref = ScreenRef::parse(screen)?;
    if sref.state.is_some() {
        return Err(usage(
            "scaffold flutter takes a screen, not a state",
            "pass the screen id; every mockup state gets an entry",
        ));
    }
    let id = sref.screen.as_str();
    let pubspec_path = root.join("pubspec.yaml");
    let pubspec = std::fs::read_to_string(&pubspec_path).map_err(|_| {
        usage(
            "no pubspec.yaml next to design/",
            "run protodactyl from the Flutter app folder that holds pubspec.yaml and design/",
        )
    })?;
    let dependency = match adapter_path {
        Some(dir) => {
            let absolute = dir.canonicalize().map_err(|e| {
                usage(
                    format!("{}: {e}", dir.display()),
                    "pass the adapters/flutter folder of the Protodactyl checkout",
                )
            })?;
            if !absolute.join("pubspec.yaml").is_file() {
                return Err(usage(
                    format!("{} has no pubspec.yaml", absolute.display()),
                    "pass the adapters/flutter folder of the Protodactyl checkout",
                ));
            }
            let base = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
            Some(relative_path(&base, &absolute))
        }
        None => None,
    };
    let known = project.screen(id).ok();
    let mut names = vec!["default".to_string()];
    let mut notes: Vec<String> = Vec::new();
    match known {
        Some(mockup) => names.extend(mockup.states.keys().filter(|k| *k != "default").cloned()),
        None => notes.push(format!(
            "screen {id} is not in design/: scaffolded the default state only"
        )),
    }
    let states = names
        .iter()
        .map(|name| {
            format!(
                "        '{}': () => const Placeholder(),",
                dart_string(name)
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let imports = [
        "import 'package:flutter/widgets.dart';",
        "import 'package:protodactyl_flutter/protodactyl_flutter.dart';",
    ];
    let edited = match &dependency {
        Some(path) if !has_protodactyl_dependency(&pubspec) => {
            Some(add_dev_dependency(&pubspec, path).ok_or_else(|| {
                usage(
                    "pubspec.yaml has a dev_dependencies section that protodactyl cannot edit safely",
                    &format!("run flutter pub add --dev protodactyl_flutter --path {path}"),
                )
            })?)
        }
        _ => None,
    };
    let text = fill(
        FLUTTER_TEMPLATE,
        &[
            ("imports", &imports.join("\n")),
            ("screen", &dart_string(id)),
            ("states", &states),
        ],
    );
    let test_file = crate::commands::flutter::test_file(id);
    let target = root.join(&test_file);
    if !force && target.exists() {
        return Err(usage(
            format!("{test_file} already exists"),
            "pass --force to overwrite the scaffolded file",
        ));
    }
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            ProtodactylError::new(ErrorCode::Io, format!("{}: {e}", parent.display()))
        })?;
    }
    std::fs::write(&target, text)
        .map_err(|e| ProtodactylError::new(ErrorCode::Io, format!("{}: {e}", target.display())))?;
    let mut files = vec![test_file];
    let mut next = Vec::new();
    match &dependency {
        Some(_) => {
            if let Some(text) = &edited {
                write_atomic(&pubspec_path, text)?;
                files.push("pubspec.yaml".to_string());
            }
            next.push("flutter pub get".to_string());
        }
        None => {
            next.push(
                "flutter pub add --dev protodactyl_flutter --path <path to adapters/flutter>"
                    .to_string(),
            );
            next.push(
                "flutter pub add --dev protodactyl_flutter --git-url <repository url> --git-path adapters/flutter"
                    .to_string(),
            );
        }
    }
    next.push(format!("protodactyl capture flutter {id}"));
    let tagging = "key: const ValueKey('<id>')";
    for note in &notes {
        eprintln!("{note}");
    }
    let mut text = files
        .iter()
        .map(|name| format!("wrote {name}"))
        .collect::<Vec<_>>()
        .join("\n");
    text.push_str(&format!(
        "\nreplace each Placeholder with the app widget for that state, and tag each element with {tagging}"
    ));
    for command in &next {
        text.push_str(&format!("\nnext: {command}"));
    }
    let mut data = json!({"files": files, "next": next, "tagging": tagging});
    if !notes.is_empty() {
        data["notes"] = json!(notes);
    }
    Ok(Reply::new(data, text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dart_strings_escape_quote_backslash_and_dollar() {
        assert_eq!(dart_string("plain"), "plain");
        assert_eq!(dart_string("it's"), "it\\'s");
        assert_eq!(dart_string("a\\b"), "a\\\\b");
        assert_eq!(dart_string("$x ${y}"), "\\$x \\${y}");
        assert_eq!(dart_string("a\nb"), "a\\nb");
        assert_eq!(dart_string("'$\\"), "\\'\\$\\\\");
    }

    #[test]
    fn dev_dependency_keeps_line_endings() {
        let text = "name: a\r\ndev_dependencies:\r\n  x: 1\r\n";
        let out = add_dev_dependency(text, "../adapter").unwrap();
        assert_eq!(
            out,
            "name: a\r\ndev_dependencies:\r\n  protodactyl_flutter:\r\n    path: \"../adapter\"\r\n  x: 1\r\n"
        );
    }

    #[test]
    fn dev_dependency_after_a_commented_key_line() {
        let text = "name: a\ndev_dependencies:   # test only\n  x: 1\n";
        assert_eq!(
            add_dev_dependency(text, "p").as_deref(),
            Some(
                "name: a\ndev_dependencies:   # test only\n  protodactyl_flutter:\n    path: \"p\"\n  x: 1\n"
            )
        );
    }

    #[test]
    fn dev_dependency_follows_four_space_indentation() {
        let text = "name: a\ndev_dependencies:\n    x: 1\n    y:\n        sdk: flutter\nflutter:\n  uses-material-design: true\n";
        assert_eq!(
            add_dev_dependency(text, "p").as_deref(),
            Some(
                "name: a\ndev_dependencies:\n    protodactyl_flutter:\n        path: \"p\"\n    x: 1\n    y:\n        sdk: flutter\nflutter:\n  uses-material-design: true\n"
            )
        );
    }

    #[test]
    fn dev_dependency_flow_style_is_refused() {
        assert_eq!(
            add_dev_dependency("name: a\ndev_dependencies: {}\n", "p"),
            None
        );
        assert_eq!(
            add_dev_dependency("name: a\ndev_dependencies: {x: 1}\n", "p"),
            None
        );
    }

    #[test]
    fn dev_dependency_unusual_layouts_are_refused() {
        assert_eq!(add_dev_dependency("dev_dependencies:\n\tx: 1\n", "p"), None);
        assert_eq!(
            add_dev_dependency(
                "dev_dependencies:\n  x: 1\ndev_dependencies:\n  y: 2\n",
                "p"
            ),
            None
        );
        assert_eq!(add_dev_dependency("dev_dependencies:\n- x\n", "p"), None);
    }

    #[test]
    fn dev_dependency_empty_section_uses_two_spaces() {
        assert_eq!(
            add_dev_dependency("name: a\ndev_dependencies:\nflutter:\n  x: 1\n", "p").as_deref(),
            Some(
                "name: a\ndev_dependencies:\n  protodactyl_flutter:\n    path: \"p\"\nflutter:\n  x: 1\n"
            )
        );
    }

    #[test]
    fn dev_dependency_section_is_created_at_the_end() {
        let out = add_dev_dependency("name: a", "p").unwrap();
        assert_eq!(
            out,
            "name: a\n\ndev_dependencies:\n  protodactyl_flutter:\n    path: \"p\"\n"
        );
    }

    #[test]
    fn existing_dependency_is_detected() {
        assert!(has_protodactyl_dependency(
            "dev_dependencies:\n  protodactyl_flutter:\n    path: x\n"
        ));
        assert!(!has_protodactyl_dependency("name: protodactyl_flutter\n"));
    }

    #[test]
    fn relative_paths_climb_out_of_the_app() {
        let from = Path::new("/work/app");
        assert_eq!(
            relative_path(from, Path::new("/work/protodactyl/adapters/flutter")),
            "../protodactyl/adapters/flutter"
        );
        assert_eq!(
            relative_path(from, Path::new("/work/app/vendor/m")),
            "vendor/m"
        );
        assert_eq!(relative_path(from, from), ".");
    }
}
