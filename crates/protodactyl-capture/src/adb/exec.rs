use std::collections::BTreeMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use protodactyl_model::{ErrorCode, ProtodactylError, Result};
use serde::Deserialize;

use super::AdbExec;
use crate::devserver::path_value;

const NOT_FOUND_HINT: &str = "install Android platform-tools or set PROTODACTYL_ADB";

fn failed(message: impl Into<String>) -> ProtodactylError {
    ProtodactylError::new(ErrorCode::CaptureFailed, message)
}

fn adb_file_name() -> &'static str {
    if cfg!(windows) { "adb.exe" } else { "adb" }
}

fn env_value<'a>(env: &'a BTreeMap<String, String>, name: &str) -> Option<&'a str> {
    env.get(name)
        .or_else(|| {
            env.iter()
                .find(|(key, _)| key.eq_ignore_ascii_case(name))
                .map(|(_, value)| value)
        })
        .map(String::as_str)
        .filter(|value| !value.is_empty())
}

#[derive(Debug, Clone)]
pub struct SystemAdb {
    path: PathBuf,
}

impl SystemAdb {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn find(env: &BTreeMap<String, String>) -> Result<SystemAdb> {
        if let Some(explicit) = env_value(env, "PROTODACTYL_ADB") {
            let path = PathBuf::from(explicit);
            if path.is_file() {
                return Ok(SystemAdb { path });
            }
            return Err(failed(format!(
                "PROTODACTYL_ADB points at {}, which does not exist",
                path.display()
            ))
            .with_hint("set PROTODACTYL_ADB to the adb executable, or unset it"));
        }
        for var in ["ANDROID_HOME", "ANDROID_SDK_ROOT"] {
            if let Some(base) = env_value(env, var) {
                let path = Path::new(base).join("platform-tools").join(adb_file_name());
                if path.is_file() {
                    return Ok(SystemAdb { path });
                }
            }
        }
        if let Some(path_var) = path_value(env) {
            for dir in std::env::split_paths(path_var) {
                let path = dir.join(adb_file_name());
                if path.is_file() {
                    return Ok(SystemAdb { path });
                }
            }
        }
        Err(failed("adb was not found").with_hint(NOT_FOUND_HINT))
    }
}

fn step(serial: Option<&str>, args: &[&str]) -> String {
    let joined = args.join(" ");
    match serial {
        Some(serial) => format!("adb -s {serial} {joined}"),
        None => format!("adb {joined}"),
    }
}

fn read_back(file: &mut std::fs::File) -> Vec<u8> {
    let mut bytes = Vec::new();
    if file.seek(SeekFrom::Start(0)).is_ok() {
        let _ = file.read_to_end(&mut bytes);
    }
    bytes
}

impl AdbExec for SystemAdb {
    fn run(&self, serial: Option<&str>, args: &[&str], timeout: Duration) -> Result<Vec<u8>> {
        let label = step(serial, args);
        let mut stdout = tempfile::tempfile()
            .map_err(|error| failed(format!("{label}: cannot create a temp file: {error}")))?;
        let mut stderr = tempfile::tempfile()
            .map_err(|error| failed(format!("{label}: cannot create a temp file: {error}")))?;
        let mut command = Command::new(&self.path);
        if let Some(serial) = serial {
            command.arg("-s").arg(serial);
        }
        command
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::from(stdout.try_clone().map_err(|error| {
                failed(format!("{label}: cannot share a temp file: {error}"))
            })?))
            .stderr(Stdio::from(stderr.try_clone().map_err(|error| {
                failed(format!("{label}: cannot share a temp file: {error}"))
            })?));
        let mut child = command.spawn().map_err(|error| {
            failed(format!("cannot start {}: {error}", self.path.display()))
                .with_hint(NOT_FOUND_HINT)
        })?;
        let deadline = Instant::now() + timeout;
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {}
                Err(error) => {
                    let _ = child.kill();
                    return Err(failed(format!("{label}: cannot wait for adb: {error}")));
                }
            }
            if Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                return Err(failed(format!(
                    "{label} timed out after {} ms",
                    timeout.as_millis()
                ))
                .with_hint("check that the device is awake and responding, then try again"));
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        if !status.success() {
            let text = String::from_utf8_lossy(&read_back(&mut stderr))
                .trim()
                .to_string();
            let out = String::from_utf8_lossy(&read_back(&mut stdout))
                .trim()
                .to_string();
            let detail = if text.is_empty() { out } else { text };
            return Err(failed(format!("{label} failed: {detail}")));
        }
        Ok(read_back(&mut stdout))
    }
}

#[derive(Debug, Deserialize)]
struct CallEntry {
    args: Vec<String>,
    #[serde(default)]
    out: Option<String>,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    fail: Option<String>,
    #[serde(default)]
    times: Option<usize>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum CallsFile {
    List(Vec<CallEntry>),
    Object { calls: Vec<CallEntry> },
}

struct FakeState {
    used: Vec<usize>,
    calls: Vec<Vec<String>>,
}

pub struct FakeAdb {
    dir: PathBuf,
    entries: Vec<CallEntry>,
    state: Mutex<FakeState>,
}

impl FakeAdb {
    pub fn new(dir: &Path) -> Result<FakeAdb> {
        let file = dir.join("calls.json");
        let bytes = std::fs::read(&file)
            .map_err(|error| failed(format!("cannot read {}: {error}", file.display())))?;
        let parsed: CallsFile = serde_json::from_slice(&bytes)
            .map_err(|error| failed(format!("invalid {}: {error}", file.display())))?;
        let entries = match parsed {
            CallsFile::List(entries) | CallsFile::Object { calls: entries } => entries,
        };
        Ok(FakeAdb::build(dir.to_path_buf(), entries))
    }

    pub fn empty() -> FakeAdb {
        FakeAdb::build(PathBuf::new(), Vec::new())
    }

    fn build(dir: PathBuf, entries: Vec<CallEntry>) -> FakeAdb {
        let used = vec![0; entries.len()];
        FakeAdb {
            dir,
            entries,
            state: Mutex::new(FakeState {
                used,
                calls: Vec::new(),
            }),
        }
    }

    pub fn calls(&self) -> Vec<Vec<String>> {
        self.state.lock().unwrap().calls.clone()
    }
}

impl AdbExec for FakeAdb {
    fn run(&self, _serial: Option<&str>, args: &[&str], _timeout: Duration) -> Result<Vec<u8>> {
        let mut state = self.state.lock().unwrap();
        state
            .calls
            .push(args.iter().map(|arg| arg.to_string()).collect());
        let found = self.entries.iter().enumerate().find(|(index, entry)| {
            entry
                .args
                .iter()
                .map(String::as_str)
                .eq(args.iter().copied())
                && entry.times.is_none_or(|times| state.used[*index] < times)
        });
        let Some((index, entry)) = found else {
            return Err(failed(format!(
                "no recorded answer for adb {}",
                args.join(" ")
            )));
        };
        state.used[index] += 1;
        if let Some(stderr) = &entry.fail {
            return Err(failed(format!("adb {} failed: {stderr}", args.join(" "))));
        }
        if let Some(name) = &entry.out {
            let path = self.dir.join(name);
            return std::fs::read(&path)
                .map_err(|error| failed(format!("cannot read {}: {error}", path.display())));
        }
        Ok(entry.text.clone().unwrap_or_default().into_bytes())
    }
}
