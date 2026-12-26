use std::path::{Path, PathBuf};

use protodactyl_capture::compose::{
    COMPOSE_TIMEOUT, ComposeRun, class_name, find_test_opt, kotlin_string, module_path,
    module_segments, test_class_name,
};
use protodactyl_capture::count_elements;
use protodactyl_capture::devserver::process_env;
use protodactyl_model::{
    DeviceProfile, ErrorCode, Project, ProtodactylError, Result, ScreenRef, TokenType,
};
use serde_json::{Value, json};

use crate::commands::common::{Reply, usage};
use crate::commands::gradle_wire::{
    DEPENDENCY, GROOVY_DEPENDENCY, GROOVY_MANIFEST, GROOVY_TEST_OPTIONS_LINE, MANIFEST, Repo,
    TEST_OPTIONS_LINE, wire_build, wire_settings,
};
use crate::commands::scaffold::{fill, plain_path, relative_path, write_atomic};
use crate::commands::shared::{relative_label, state_name};

const TEMPLATE: &str = include_str!("../../templates/compose/ScreenProtodactylTest.kt.tmpl");
const DEFAULT_MODULE: &str = "app";
const DEFAULT_PACKAGE: &str = "protodactyl";
const TAGGING: &str = "Modifier.testTag(\"<id>\")";
const PUBLISH_LINE: &str = "run ./gradlew :protodactyl-compose:publishToMavenLocal in the adapters/compose folder of the Protodactyl checkout";

pub(crate) struct ComposeSession {
    root: PathBuf,
    human: bool,
    module: Option<String>,
    fonts: Vec<String>,
}

impl ComposeSession {
    pub(crate) const KIND: &'static str = "compose";

    pub(crate) fn new(
        root: &Path,
        project: &Project,
        human: bool,
        module: Option<&str>,
    ) -> ComposeSession {
        ComposeSession {
            root: root.to_path_buf(),
            human,
            module: module.map(str::to_string),
            fonts: typography_families(project),
        }
    }

    pub(crate) fn without_fonts(mut self) -> ComposeSession {
        self.fonts = Vec::new();
        self
    }

    pub(crate) fn capture(
        &self,
        sref: &ScreenRef,
        device: &DeviceProfile,
        dir: &Path,
    ) -> Result<usize> {
        let screen = sref.screen.as_str();
        let state = state_name(sref);
        let run = ComposeRun {
            app_root: &self.root,
            module: self.module.as_deref(),
            screen,
            state: &state,
            device,
            fonts: &self.fonts,
            out_dir: dir.to_path_buf(),
            timeout: COMPOSE_TIMEOUT,
            progress: self.human,
        };
        let capture = protodactyl_capture::compose::run_compose(&run, &process_env())?;
        Ok(count_elements(&capture.elements))
    }
}

pub(crate) fn has_test(root: &Path, screen: &str, module: Option<&str>) -> Result<bool> {
    let class = test_class_name(screen)?;
    Ok(find_test_opt(root, &class, module)?.is_some())
}

pub(crate) fn typography_families(project: &Project) -> Vec<String> {
    let tokens = &project.tokens;
    let modes: Vec<Option<&str>> = if tokens.modes.is_empty() {
        vec![None]
    } else {
        tokens.modes.iter().map(|m| Some(m.as_str())).collect()
    };
    let mut families: Vec<String> = Vec::new();
    for (path, token) in tokens.entries() {
        if token.kind != TokenType::Typography {
            continue;
        }
        for mode in &modes {
            let Ok(value) = tokens.resolve(path, *mode) else {
                continue;
            };
            let Some(raw) = value.get("fontFamily").and_then(Value::as_str) else {
                continue;
            };
            let raw = match raw.strip_prefix('{').and_then(|r| r.strip_suffix('}')) {
                Some(reference) => match tokens.resolve(reference, *mode) {
                    Ok(Value::String(resolved)) => resolved,
                    _ => continue,
                },
                None => raw.to_string(),
            };
            let family = raw
                .split(',')
                .next()
                .unwrap_or("")
                .trim()
                .trim_matches(|c| c == '"' || c == '\'')
                .trim()
                .to_string();
            if !family.is_empty() && !families.contains(&family) {
                families.push(family);
            }
        }
    }
    families
}

pub(crate) struct ScaffoldArgs<'a> {
    pub screen: &'a str,
    pub module: Option<&'a str>,
    pub package: Option<&'a str>,
    pub force: bool,
    pub wire: bool,
    pub adapter_path: Option<&'a Path>,
    pub maven_local: bool,
}

fn valid_package(package: &str) -> bool {
    !package.is_empty()
        && package.split('.').all(|segment| {
            let mut chars = segment.chars();
            chars
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
}

fn refusal(
    screen: &str,
    file: &str,
    groovy: bool,
    repo: Option<&Repo>,
    reason: &str,
) -> ProtodactylError {
    let (dependency, manifest, options) = if groovy {
        (GROOVY_DEPENDENCY, GROOVY_MANIFEST, GROOVY_TEST_OPTIONS_LINE)
    } else {
        (DEPENDENCY, MANIFEST, TEST_OPTIONS_LINE)
    };
    let mut hint =
        format!("add these lines by hand to {file}:\n{dependency}\n{manifest}\n{options}");
    if let Some(repo) = repo {
        hint.push_str(&format!(
            "\nand this to the Gradle settings file:\n{}",
            repo.line()
        ));
    }
    hint.push_str(&format!(
        "\nnothing was written, including the test file; after adding them, run protodactyl scaffold compose {screen} without --wire to write the test file"
    ));
    usage(reason, &hint)
}

fn read_text(path: &Path) -> Result<String> {
    std::fs::read_to_string(path)
        .map_err(|e| ProtodactylError::new(ErrorCode::Io, format!("{}: {e}", path.display())))
}

fn adapter_repo(root: &Path, dir: &Path) -> Result<Repo> {
    let absolute = dir.canonicalize().map_err(|e| {
        usage(
            format!("{}: {e}", dir.display()),
            "pass the adapters/compose folder of the Protodactyl checkout",
        )
    })?;
    if !absolute.join("protodactyl-compose").is_dir() {
        return Err(usage(
            format!("{} has no protodactyl-compose module", absolute.display()),
            "pass the adapters/compose folder of the Protodactyl checkout",
        ));
    }
    let base = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let relative = relative_path(&base, &absolute);
    let path = if relative.is_empty() {
        plain_path(&absolute)
    } else {
        relative
    };
    Ok(Repo::IncludeBuild(path))
}

pub(crate) fn scaffold(root: &Path, project: &Project, args: ScaffoldArgs) -> Result<Reply> {
    let sref = ScreenRef::parse(args.screen)?;
    if sref.state.is_some() {
        return Err(usage(
            "scaffold compose takes a screen, not a state",
            "pass the screen id; every mockup state gets an entry",
        ));
    }
    let id = sref.screen.as_str();
    let class = test_class_name(id)?;
    let base = class_name(id)?;
    for other in project.screens.keys() {
        if other != id && class_name(other).is_ok_and(|n| n == base) {
            return Err(usage(
                format!("screen ids {id} and {other} both give the Kotlin class {class}"),
                "rename one of the screens so their ids differ after removing - _ and .",
            ));
        }
    }
    if (args.adapter_path.is_some() || args.maven_local) && !args.wire {
        return Err(usage(
            "--adapter-path and --maven-local edit the Gradle files, which needs --wire",
            "add --wire, or add the settings lines by hand",
        ));
    }
    let module_arg = args.module.unwrap_or(DEFAULT_MODULE);
    let segments = module_segments(module_arg);
    let mut module_dir = root.to_path_buf();
    for segment in &segments {
        module_dir.push(segment);
    }
    let kts = module_dir.join("build.gradle.kts");
    let groovy = module_dir.join("build.gradle");
    if !kts.is_file() && !groovy.is_file() {
        return Err(usage(
            format!(
                "no build.gradle.kts or build.gradle in {}",
                relative_label(root, &module_dir)
            ),
            "run protodactyl from the Android project root and pass --module with the Gradle module that holds the app (for example --module app)",
        ));
    }
    let package = args.package.unwrap_or(DEFAULT_PACKAGE);
    if !valid_package(package) {
        return Err(usage(
            format!("{package:?} is not a Kotlin package name"),
            "use dot separated names of letters, digits and underscores, like com.acme.shots",
        ));
    }
    let mut names = vec!["default".to_string()];
    let mut notes: Vec<String> = Vec::new();
    match project.screen(id).ok() {
        Some(mockup) => names.extend(mockup.states.keys().filter(|k| *k != "default").cloned()),
        None => notes.push(format!(
            "screen {id} is not in design/: scaffolded the default state only"
        )),
    }
    let states = names
        .iter()
        .map(|name| format!("                \"{}\" to {{ }},", kotlin_string(name)))
        .collect::<Vec<_>>()
        .join("\n");
    let fonts = typography_families(project);
    let rule = if fonts.is_empty() {
        "ProtodactylCaptureRule()".to_string()
    } else {
        let list = fonts
            .iter()
            .map(|f| format!("\"{}\"", kotlin_string(f)))
            .collect::<Vec<_>>()
            .join(", ");
        format!("ProtodactylCaptureRule(fonts = listOf({list}))")
    };
    let text = fill(
        TEMPLATE,
        &[
            ("package", package),
            ("class", &class),
            ("rule", &rule),
            ("states", &states),
        ],
    );
    let mut target = module_dir.join("src").join("test").join("kotlin");
    for segment in package.split('.') {
        target.push(segment);
    }
    target.push(format!("{class}.kt"));

    let repo = if let Some(dir) = args.adapter_path {
        Some(adapter_repo(root, dir)?)
    } else if args.maven_local {
        Some(Repo::MavenLocal)
    } else {
        None
    };
    let mut build_edit: Option<(PathBuf, String)> = None;
    let mut settings_edit: Option<(PathBuf, String)> = None;
    if args.wire {
        let build_label = relative_label(root, &kts);
        if !kts.is_file() {
            return Err(refusal(
                id,
                &relative_label(root, &groovy),
                true,
                repo.as_ref(),
                &format!(
                    "{} is a Groovy build file and protodactyl edits Kotlin DSL only",
                    relative_label(root, &groovy)
                ),
            ));
        }
        let build_text = read_text(&kts)?;
        match wire_build(&build_text) {
            Ok(Some(edited)) => build_edit = Some((kts.clone(), edited)),
            Ok(None) => {}
            Err(()) => {
                return Err(refusal(
                    id,
                    &build_label,
                    false,
                    repo.as_ref(),
                    &format!("{build_label} has a layout protodactyl cannot edit safely"),
                ));
            }
        }
        if let Some(repo) = &repo {
            let settings = root.join("settings.gradle.kts");
            if !settings.is_file() {
                return Err(refusal(
                    id,
                    "settings.gradle.kts",
                    false,
                    Some(repo),
                    "there is no settings.gradle.kts next to design/ to edit",
                ));
            }
            match wire_settings(&read_text(&settings)?, repo) {
                Ok(Some(edited)) => settings_edit = Some((settings, edited)),
                Ok(None) => {}
                Err(()) => {
                    return Err(refusal(
                        id,
                        "settings.gradle.kts",
                        false,
                        Some(repo),
                        "settings.gradle.kts has a layout protodactyl cannot edit safely",
                    ));
                }
            }
        }
    }
    if !args.force && target.exists() {
        return Err(usage(
            format!("{} already exists", relative_label(root, &target)),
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
    let mut files = vec![relative_label(root, &target)];
    if let Some((path, edited)) = &build_edit {
        write_atomic(path, edited)?;
        files.push(relative_label(root, path));
    }
    if let Some((path, edited)) = &settings_edit {
        write_atomic(path, edited)?;
        files.push(relative_label(root, path));
    }

    let mut next: Vec<String> = Vec::new();
    if !args.wire {
        next.push(DEPENDENCY.to_string());
        next.push(MANIFEST.to_string());
        next.push(TEST_OPTIONS_LINE.to_string());
    }
    match &repo {
        Some(Repo::MavenLocal) => next.push(PUBLISH_LINE.to_string()),
        Some(Repo::IncludeBuild(_)) => {}
        None => {
            next.push(
                "includeBuild(\"<path to adapters/compose>\") in settings.gradle.kts".to_string(),
            );
            next.push(
                "or mavenLocal() in dependencyResolutionManagement.repositories, after running ./gradlew :protodactyl-compose:publishToMavenLocal in adapters/compose"
                    .to_string(),
            );
        }
    }
    let module_flag = if module_arg == DEFAULT_MODULE {
        String::new()
    } else {
        format!(" --module {}", module_path(module_arg))
    };
    next.push(format!("protodactyl capture compose {id}{module_flag}"));
    for note in &notes {
        eprintln!("{note}");
    }
    let mut message = files
        .iter()
        .map(|name| format!("wrote {name}"))
        .collect::<Vec<_>>()
        .join("\n");
    message.push_str(&format!(
        "\nreplace each empty state lambda with the app composable for that state, and tag each element with {TAGGING}"
    ));
    if !args.wire {
        message.push_str(
            "\nthe test class does not compile until protodactyl-compose is on the test classpath: add the lines below",
        );
    }
    for command in &next {
        message.push_str(&format!("\nnext: {command}"));
    }
    let mut data = json!({
        "files": files,
        "next": next,
        "tagging": TAGGING,
        "wired": args.wire,
    });
    if !notes.is_empty() {
        data["notes"] = json!(notes);
    }
    Ok(Reply::new(data, message))
}
