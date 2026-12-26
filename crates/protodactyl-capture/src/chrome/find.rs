use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use protodactyl_model::{ErrorCode, ProtodactylError, Result};

const HINT: &str = "install Chrome or Edge, or set PROTODACTYL_BROWSER to its executable";

fn lookup<'a>(env: &'a BTreeMap<String, String>, name: &str) -> Option<&'a str> {
    env.get(name)
        .or_else(|| {
            env.iter()
                .find(|(key, _)| key.eq_ignore_ascii_case(name))
                .map(|(_, value)| value)
        })
        .map(String::as_str)
        .filter(|value| !value.is_empty())
}

fn under(env: &BTreeMap<String, String>, var: &str, tail: &str) -> Option<PathBuf> {
    lookup(env, var).map(|base| Path::new(base).join(tail))
}

fn on_path(env: &BTreeMap<String, String>, names: &[&str]) -> Vec<PathBuf> {
    let Some(path) = lookup(env, "PATH") else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for dir in std::env::split_paths(path) {
        for name in names {
            found.push(dir.join(name));
        }
    }
    found
}

fn candidates(env: &BTreeMap<String, String>) -> Vec<PathBuf> {
    let mut list = Vec::new();
    if cfg!(windows) {
        list.extend(under(
            env,
            "ProgramFiles",
            "Google/Chrome/Application/chrome.exe",
        ));
        list.extend(under(
            env,
            "ProgramFiles(x86)",
            "Google/Chrome/Application/chrome.exe",
        ));
        list.extend(under(
            env,
            "LocalAppData",
            "Google/Chrome/Application/chrome.exe",
        ));
        list.extend(under(
            env,
            "ProgramFiles(x86)",
            "Microsoft/Edge/Application/msedge.exe",
        ));
        list.extend(under(
            env,
            "ProgramFiles",
            "Microsoft/Edge/Application/msedge.exe",
        ));
    } else if cfg!(target_os = "macos") {
        list.push(PathBuf::from(
            "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        ));
        list.push(PathBuf::from(
            "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
        ));
        list.push(PathBuf::from(
            "/Applications/Chromium.app/Contents/MacOS/Chromium",
        ));
    } else {
        list.extend(on_path(
            env,
            &[
                "google-chrome",
                "google-chrome-stable",
                "chromium",
                "chromium-browser",
                "microsoft-edge",
            ],
        ));
    }
    list
}

pub fn find_browser(env: &BTreeMap<String, String>) -> Result<PathBuf> {
    find_browser_with(env, &|path| path.is_file())
}

pub fn find_browser_with(
    env: &BTreeMap<String, String>,
    exists: &dyn Fn(&Path) -> bool,
) -> Result<PathBuf> {
    if let Some(explicit) = lookup(env, "PROTODACTYL_BROWSER") {
        let path = PathBuf::from(explicit);
        if exists(&path) {
            return Ok(path);
        }
        return Err(ProtodactylError::new(
            ErrorCode::CaptureFailed,
            format!(
                "PROTODACTYL_BROWSER points at {}, which does not exist",
                path.display()
            ),
        )
        .with_hint("set PROTODACTYL_BROWSER to a Chrome or Edge executable, or unset it"));
    }
    candidates(env)
        .into_iter()
        .find(|path| exists(path))
        .ok_or_else(|| {
            ProtodactylError::new(
                ErrorCode::CaptureFailed,
                "no Chrome or Edge executable found",
            )
            .with_hint(HINT)
        })
}

pub fn find_browser_from_process() -> Result<PathBuf> {
    let env: BTreeMap<String, String> = std::env::vars().collect();
    find_browser(&env)
}
