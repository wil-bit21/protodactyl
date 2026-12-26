use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use protodactyl_model::{Capture, DeviceProfile, ErrorCode, ProtodactylError, Result};
use serde_json::{Value, json};

use crate::devserver::{kill_tree, log_head_tail, path_value, spawn_logged};
use crate::flutter::{clear_outputs, error_file, failed, plain, with_launcher};

pub const COMPOSE_TIMEOUT: Duration = Duration::from_secs(20 * 60);
pub const DEFINES_FILE: &str = "defines.json";
pub const ADAPTER_VERSION: &str = "0.1.0";
pub const LOG_HEAD: usize = 30;
pub const LOG_TAIL: usize = 30;
pub const STOP_TIMEOUT: Duration = Duration::from_secs(30);
pub const MIN_JDK: u32 = 17;
pub const WRAPPER_HINT: &str = "run gradle wrapper in the app folder, or copy gradlew, gradlew.bat and gradle/wrapper from another Gradle project";
pub const JDK_HINT: &str = "set JAVA_HOME to a JDK 17";
pub const SDK_HINT: &str = "set ANDROID_HOME or sdk.dir in local.properties";
pub const PROGRESS_LINE: &str =
    "running gradle (first run downloads dependencies and can take several minutes)";

const LOG_SCAN_LIMIT: u64 = 8 * 1024 * 1024;
const SEARCH_DEPTH: usize = 8;
const SKIPPED_DIRS: [&str; 3] = ["build", "node_modules", "Pods"];

pub struct ComposeRun<'a> {
    pub app_root: &'a Path,
    pub module: Option<&'a str>,
    pub screen: &'a str,
    pub state: &'a str,
    pub device: &'a DeviceProfile,
    pub fonts: &'a [String],
    pub out_dir: PathBuf,
    pub timeout: Duration,
    pub progress: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestFile {
    pub module: String,
    pub file: PathBuf,
    pub fqn: String,
}

fn usage(message: impl Into<String>, hint: impl Into<String>) -> ProtodactylError {
    ProtodactylError::new(ErrorCode::Usage, message).with_hint(hint)
}

pub fn class_name(id: &str) -> Result<String> {
    let mut out = String::new();
    for part in id.split(['-', '_', '.']) {
        let mut chars = part.chars().filter(char::is_ascii_alphanumeric);
        if let Some(first) = chars.next() {
            out.push(first.to_ascii_uppercase());
            out.extend(chars);
        }
    }
    if out.is_empty() {
        return Err(usage(
            format!("screen id {id:?} gives no Kotlin class name"),
            "use letters and digits in the screen id",
        ));
    }
    if out.starts_with(|c: char| c.is_ascii_digit()) {
        out.insert_str(0, "Screen");
    }
    Ok(out)
}

pub fn test_class_name(id: &str) -> Result<String> {
    class_name(id).map(|name| format!("{name}ProtodactylTest"))
}

pub fn kotlin_string(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '$' => out.push_str("\\$"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out
}

pub fn module_segments(module: &str) -> Vec<String> {
    module
        .split([':', '/', '\\'])
        .filter(|s| !s.is_empty() && *s != ".")
        .map(str::to_string)
        .collect()
}

pub fn module_path(module: &str) -> String {
    module_segments(module)
        .iter()
        .map(|s| format!(":{s}"))
        .collect()
}

pub fn gradlew_path(app_root: &Path) -> PathBuf {
    app_root.join(if cfg!(windows) {
        "gradlew.bat"
    } else {
        "gradlew"
    })
}

fn is_module(dir: &Path) -> bool {
    dir.join("build.gradle.kts").is_file() || dir.join("build.gradle").is_file()
}

fn find_in(dir: &Path, name: &str, depth: usize, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            if depth < SEARCH_DEPTH {
                find_in(&path, name, depth + 1, out);
            }
        } else if entry.file_name().to_string_lossy() == name {
            out.push(path);
        }
    }
}

fn test_files_in(module_dir: &Path, class: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for root in ["kotlin", "java"] {
        find_in(
            &module_dir.join("src").join("test").join(root),
            &format!("{class}.kt"),
            0,
            &mut found,
        );
    }
    found
}

fn visit(dir: &Path, class: &str, depth: usize, out: &mut Vec<(PathBuf, PathBuf)>) {
    if is_module(dir) {
        for file in test_files_in(dir, class) {
            out.push((dir.to_path_buf(), file));
        }
    }
    if depth >= SEARCH_DEPTH {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .filter(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            !name.starts_with('.') && !SKIPPED_DIRS.contains(&name.as_str())
        })
        .map(|e| e.path())
        .collect();
    dirs.sort();
    for sub in dirs {
        visit(&sub, class, depth + 1, out);
    }
}

fn module_of(root: &Path, dir: &Path) -> String {
    let relative = dir.strip_prefix(root).unwrap_or(dir);
    relative
        .components()
        .map(|c| format!(":{}", c.as_os_str().to_string_lossy()))
        .collect()
}

fn package_of(file: &Path) -> Option<String> {
    let text = std::fs::read_to_string(file).ok()?;
    for line in text.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix("package") else {
            continue;
        };
        if !rest.starts_with(char::is_whitespace) {
            continue;
        }
        let token: String = rest
            .trim_start()
            .chars()
            .take_while(|c| !c.is_whitespace() && *c != ';')
            .filter(|c| *c != '`')
            .collect();
        let name = token.split("//").next().unwrap_or("");
        let name = name.split("/*").next().unwrap_or("").to_string();
        return (!name.is_empty()).then_some(name);
    }
    None
}

pub fn find_test_opt(
    app_root: &Path,
    class: &str,
    module: Option<&str>,
) -> Result<Option<TestFile>> {
    let mut matches: Vec<(PathBuf, PathBuf)> = Vec::new();
    match module {
        Some(module) => {
            let mut dir = app_root.to_path_buf();
            for segment in module_segments(module) {
                dir.push(segment);
            }
            for file in test_files_in(&dir, class) {
                matches.push((dir.clone(), file));
            }
        }
        None => visit(app_root, class, 0, &mut matches),
    }
    matches.sort();
    let mut modules: Vec<String> = matches
        .iter()
        .map(|(dir, _)| module_of(app_root, dir))
        .collect();
    modules.dedup();
    if modules.len() == 1 && matches.len() > 1 {
        return Err(usage(
            format!(
                "{class}.kt exists twice in module {}: {} and {}",
                modules[0],
                matches[0].1.display(),
                matches[1].1.display()
            ),
            "delete or rename one of the files",
        ));
    }
    if modules.len() > 1 {
        return Err(usage(
            format!(
                "{class}.kt exists in several modules: {}",
                modules.join(", ")
            ),
            "pass --module with the module that should run it",
        ));
    }
    let Some((dir, file)) = matches.into_iter().next() else {
        return Ok(None);
    };
    let fqn = match package_of(&file) {
        Some(package) => format!("{package}.{class}"),
        None => class.to_string(),
    };
    Ok(Some(TestFile {
        module: module_of(app_root, &dir),
        file,
        fqn,
    }))
}

pub fn find_test(app_root: &Path, class: &str, module: Option<&str>) -> Result<TestFile> {
    find_test_opt(app_root, class, module)?.ok_or_else(|| {
        usage(
            format!("{class}.kt was not found in any Gradle module"),
            "run protodactyl scaffold compose <screen> first, or pass --module",
        )
    })
}

pub fn java_version(text: &str) -> Option<String> {
    let start = text.find("version \"")? + "version \"".len();
    let rest = &text[start..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

pub fn java_major(text: &str) -> Option<u32> {
    let version = java_version(text)?;
    let mut numbers = version
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .map(|s| s.parse::<u32>().ok());
    let first = numbers.next()??;
    if first == 1 {
        numbers.next()?
    } else {
        Some(first)
    }
}

fn java_candidates(env: &BTreeMap<String, String>) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let home = env
        .iter()
        .find(|(key, _)| key.as_str() == "JAVA_HOME")
        .map(|(_, value)| value.as_str())
        .filter(|value| !value.trim().is_empty());
    let pick = |dir: &Path| -> Option<PathBuf> {
        let base = dir.join("java");
        if let Some(launcher) = with_launcher(&base, env) {
            return Some(launcher);
        }
        let plain = if cfg!(windows) {
            dir.join("java.exe")
        } else {
            base
        };
        plain.is_file().then_some(plain)
    };
    if let Some(home) = home
        && let Some(path) = pick(&PathBuf::from(home).join("bin"))
    {
        found.push(path);
    }
    if let Some(path) = path_value(env) {
        for dir in std::env::split_paths(path) {
            if let Some(java) = pick(&dir) {
                found.push(java);
                break;
            }
        }
    }
    found
}

pub fn check_jdk(env: &BTreeMap<String, String>) -> Result<u32> {
    let Some(java) = java_candidates(env).into_iter().next() else {
        return Err(failed("java was not found on JAVA_HOME or PATH").with_hint(JDK_HINT));
    };
    let output = std::process::Command::new(&java)
        .arg("-version")
        .envs(env)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| failed(format!("cannot run {}: {e}", java.display())).with_hint(JDK_HINT))?;
    let mut text = String::from_utf8_lossy(&output.stderr).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stdout));
    let (Some(version), Some(major)) = (java_version(&text), java_major(&text)) else {
        return Err(failed(format!(
            "cannot read the Java version from {} -version",
            java.display()
        ))
        .with_hint(JDK_HINT));
    };
    if major < MIN_JDK {
        return Err(failed(format!(
            "JDK {MIN_JDK} or newer is required (found {version})"
        ))
        .with_hint(JDK_HINT));
    }
    Ok(major)
}

fn log_text(log: &mut File) -> String {
    if log.seek(SeekFrom::Start(0)).is_err() {
        return String::new();
    }
    let mut bytes = Vec::new();
    let _ = log.take(LOG_SCAN_LIMIT).read_to_end(&mut bytes);
    String::from_utf8_lossy(&bytes).into_owned()
}

fn missing_platform_hint(log: &str) -> Option<String> {
    let missing = log.contains("Failed to find target with hash string")
        || log.contains("failed to find Platform SDK")
        || log.contains("Failed to find Platform SDK")
        || log.contains("licenses have not been accepted");
    if !missing {
        return None;
    }
    let level = log
        .split("hash string 'android-")
        .nth(1)
        .or_else(|| log.split("platforms;android-").nth(1))
        .map(|rest| {
            rest.chars()
                .take_while(|c| c.is_ascii_digit())
                .collect::<String>()
        })
        .filter(|digits| !digits.is_empty());
    Some(match level {
        Some(level) => format!(
            "install the compile SDK platform with sdkmanager \"platforms;android-{level}\" and accept the licences with sdkmanager --licenses"
        ),
        None => "install the compile SDK platform with sdkmanager \"platforms;android-<n>\" (n is the compileSdk of the app module) and accept the licences with sdkmanager --licenses".to_string(),
    })
}

fn failure_hint(log: &str, screen: &str, default: String) -> String {
    if log.contains("SDK location not found") {
        return SDK_HINT.to_string();
    }
    if log.contains("Unsupported class file major version")
        || log.contains("requires Java 17")
        || log.contains("requires Java 21")
    {
        return JDK_HINT.to_string();
    }
    if let Some(hint) = missing_platform_hint(log) {
        return hint;
    }
    if log
        .replace('\'', "")
        .contains("No parameter with name fonts found")
        || log.contains("NAMED_PARAMETER_NOT_FOUND")
        || log.contains("None of the following candidates")
            && log.contains("ProtodactylCaptureRule")
    {
        return format!(
            "the published protodactyl-compose is older than this protodactyl: republish it (./gradlew :protodactyl-compose:publishToMavenLocal in adapters/compose) or wire with protodactyl scaffold compose {screen} --wire --adapter-path <path to adapters/compose>"
        );
    }
    let unresolved_adapter = log.lines().any(|line| {
        line.split_once("Unresolved reference")
            .is_some_and(|(_, rest)| rest.to_lowercase().contains("protodactyl"))
    });
    if unresolved_adapter {
        return format!(
            "the test class cannot see protodactyl-compose: run protodactyl scaffold compose {screen} --wire --adapter-path <path to adapters/compose> (or --maven-local after publishToMavenLocal)"
        );
    }
    if log.contains("dev.protodactyl:protodactyl-compose")
        && (log.contains("Could not resolve") || log.contains("Could not find"))
    {
        return format!(
            "run protodactyl scaffold compose {screen} --wire --adapter-path <path to adapters/compose> (or --maven-local after publishToMavenLocal) to wire the adapter"
        );
    }
    default
}

fn device_json(device: &DeviceProfile) -> Value {
    let value = serde_json::to_value(device).unwrap_or(Value::Null);
    json!({
        "id": value["id"],
        "width": value["width"],
        "height": value["height"],
        "density": value["density"],
        "platform": value["platform"],
    })
}

fn stop_daemon(program: &Path, launcher: &[&str], root: &Path, env: &BTreeMap<String, String>) {
    let Ok(mut child) = std::process::Command::new(program)
        .args(launcher)
        .arg("--stop")
        .current_dir(root)
        .envs(env)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
    else {
        return;
    };
    let deadline = Instant::now() + STOP_TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(_)) | Err(_) => return,
            Ok(None) => {}
        }
        if Instant::now() >= deadline {
            kill_tree(&mut child);
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

pub fn run_compose(run: &ComposeRun, env: &BTreeMap<String, String>) -> Result<Capture> {
    let root = std::path::absolute(run.app_root).unwrap_or_else(|_| run.app_root.to_path_buf());
    let gradlew = gradlew_path(&root);
    if !gradlew.is_file() {
        return Err(failed(format!("no gradlew in {}", root.display())).with_hint(WRAPPER_HINT));
    }
    check_jdk(env)?;
    let class = test_class_name(run.screen)?;
    let test = find_test(&root, &class, run.module).map_err(|e| {
        if e.code == ErrorCode::Usage && e.message.contains("was not found") {
            usage(
                format!("{class}.kt was not found"),
                format!("run protodactyl scaffold compose {}", run.screen),
            )
        } else {
            e
        }
    })?;
    let out_dir = std::path::absolute(&run.out_dir).unwrap_or_else(|_| run.out_dir.clone());
    clear_outputs(&out_dir)?;
    let defines_path = out_dir.join(DEFINES_FILE);
    let defines = json!({
        "screen": run.screen,
        "state": run.state,
        "device": device_json(run.device),
        "out": plain(&out_dir),
        "fonts": run.fonts,
    });
    std::fs::write(&defines_path, defines.to_string()).map_err(|e| {
        failed(format!(
            "{}: cannot write the defines file: {e}",
            defines_path.display()
        ))
    })?;
    let task = format!("{}:testDebugUnitTest", test.module);
    let wrapper = plain(&gradlew);
    #[allow(unused_mut)]
    let mut launcher: Vec<&str> = Vec::new();
    #[allow(unused_mut)]
    let mut program = gradlew.clone();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let executable = std::fs::metadata(&gradlew)
            .map(|m| m.permissions().mode() & 0o111 != 0)
            .unwrap_or(false);
        if !executable {
            program = PathBuf::from("sh");
            launcher.push(wrapper.as_str());
        }
    }
    let mut args = launcher.clone();
    args.extend([
        task.as_str(),
        "--tests",
        test.fqn.as_str(),
        "--rerun",
        "--console=plain",
        "--no-configuration-cache",
    ]);
    let extra = [("PROTODACTYL_DEFINES", plain(&defines_path))];
    if run.progress {
        eprintln!("{PROGRESS_LINE}");
    }
    let mut logged = spawn_logged(&program, &args, &root, env, &extra)?;
    let default_hint = format!(
        "run {wrapper} {task} --tests {} --rerun in the app folder with PROTODACTYL_DEFINES={} to see the failure",
        test.fqn,
        plain(&defines_path)
    );
    let deadline = Instant::now() + run.timeout;
    let status = loop {
        match logged.child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(e) => {
                kill_tree(&mut logged.child);
                return Err(failed(format!("cannot wait for gradle: {e}")));
            }
        }
        if Instant::now() >= deadline {
            kill_tree(&mut logged.child);
            stop_daemon(&program, &launcher, &root, env);
            let log = log_head_tail(&mut logged.log, LOG_HEAD, LOG_TAIL);
            return Err(failed(format!(
                "gradle did not finish within {} s",
                run.timeout.as_secs_f64()
            ))
            .with_hint(default_hint.clone())
            .with_details(json!({"log": log})));
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    if !status.success() {
        if let Some(error) = error_file(&out_dir, &default_hint) {
            return Err(error);
        }
        let hint = failure_hint(&log_text(&mut logged.log), run.screen, default_hint);
        let log = log_head_tail(&mut logged.log, LOG_HEAD, LOG_TAIL);
        return Err(
            failed(format!("gradle test failed for {} ({status})", test.fqn))
                .with_hint(hint)
                .with_details(json!({"log": log})),
        );
    }
    let capture_path = out_dir.join("capture.json");
    if !capture_path.is_file() {
        let log = log_head_tail(&mut logged.log, LOG_HEAD, LOG_TAIL);
        return Err(failed(format!(
            "gradle test passed but wrote no capture to {}",
            capture_path.display()
        ))
        .with_hint(
            "check that the test calls protodactyl.capture with a state for this screen and that the test class runs under Robolectric",
        )
        .with_details(json!({"log": log})));
    }
    let capture = Capture::load(&capture_path)?;
    if let Some(image) = &capture.image
        && !out_dir.join(image).is_file()
    {
        return Err(failed(format!(
            "gradle test wrote no image {image} to {}",
            out_dir.display()
        ))
        .with_hint(default_hint));
    }
    let _ = std::fs::remove_file(&defines_path);
    Ok(capture)
}

#[cfg(test)]
mod tests {
    use super::failure_hint;

    fn hint(log: &str) -> String {
        failure_hint(log, "login", "default".to_string())
    }

    #[test]
    fn a_missing_platform_names_sdkmanager_and_the_level() {
        let text =
            hint("> Failed to find target with hash string 'android-37' in: C:\\Android\\Sdk");
        assert!(
            text.contains("sdkmanager \"platforms;android-37\""),
            "{text}"
        );
    }

    #[test]
    fn a_missing_platform_without_a_level_still_names_sdkmanager() {
        let text = hint("Failed to find Platform SDK with path: platform;android-35");
        assert!(text.contains("sdkmanager"), "{text}");
        assert!(text.contains("platforms;android-"), "{text}");
        let text = hint(
            "Failed to install the following Android SDK packages as some licences have not been accepted.\nYour licenses have not been accepted",
        );
        assert!(text.contains("sdkmanager"), "{text}");
    }

    #[test]
    fn a_licence_prompt_names_sdkmanager() {
        let text = hint(
            "You have not accepted the license agreements of the following SDK components: [Android SDK Platform 36]. licenses have not been accepted",
        );
        assert!(text.contains("sdkmanager"), "{text}");
    }

    #[test]
    fn the_stale_adapter_hint_needs_the_kotlin_message() {
        let stale = hint("e: Test.kt:5:9 No parameter with name 'fonts' found.");
        assert!(stale.contains("older than this protodactyl"), "{stale}");
        let other = hint("the fonts folder is missing");
        assert_eq!(other, "default");
    }
}
