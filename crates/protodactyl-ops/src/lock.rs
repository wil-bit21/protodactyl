use std::path::{Path, PathBuf};
use std::time::Duration;

use protodactyl_model::Result;
#[cfg(not(target_arch = "wasm32"))]
use protodactyl_model::{ErrorCode, ProtodactylError};

pub const LOCK_FILE: &str = ".protodactyl/write.lock";
pub const DEFAULT_WAIT: Duration = Duration::from_secs(5);
pub const WAIT_ENV: &str = "PROTODACTYL_WRITE_LOCK_WAIT_MS";
#[cfg(not(target_arch = "wasm32"))]
const POLL: Duration = Duration::from_millis(10);

pub struct WriteLock {
    _file: Option<std::fs::File>,
}

pub fn lock_path(design: &Path) -> PathBuf {
    LOCK_FILE
        .split('/')
        .fold(design.to_path_buf(), |path, part| path.join(part))
}

pub const MAX_WAIT: Duration = Duration::from_secs(60);

thread_local! {
    static WAIT_OVERRIDE: std::cell::Cell<Option<Duration>> = const { std::cell::Cell::new(None) };
}

pub fn parse_wait(raw: Option<&str>) -> Duration {
    match raw.and_then(|text| text.trim().parse::<u64>().ok()) {
        Some(0) | None => DEFAULT_WAIT,
        Some(millis) => Duration::from_millis(millis).min(MAX_WAIT),
    }
}

pub fn wait_from_env() -> Duration {
    parse_wait(std::env::var(WAIT_ENV).ok().as_deref())
}

pub fn with_wait<T>(wait: Option<Duration>, run: impl FnOnce() -> T) -> T {
    let previous = WAIT_OVERRIDE.with(|cell| cell.replace(wait));
    let result = run();
    WAIT_OVERRIDE.with(|cell| cell.set(previous));
    result
}

pub fn acquire(design: &Path) -> Result<WriteLock> {
    let wait = WAIT_OVERRIDE
        .with(std::cell::Cell::get)
        .unwrap_or_else(wait_from_env);
    acquire_within(design, wait)
}

#[cfg(target_arch = "wasm32")]
pub fn acquire_within(_design: &Path, _wait: Duration) -> Result<WriteLock> {
    Ok(WriteLock { _file: None })
}

#[cfg(not(target_arch = "wasm32"))]
pub fn acquire_within(design: &Path, wait: Duration) -> Result<WriteLock> {
    use std::fs::{OpenOptions, TryLockError};
    use std::time::Instant;

    let path = lock_path(design);
    let io = |action: &str, error: std::io::Error| {
        ProtodactylError::new(
            ErrorCode::Io,
            format!("cannot {action} {}: {error}", path.display()),
        )
    };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| io("create folder", error))?;
    }
    let file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(&path)
        .map_err(|error| io("open", error))?;
    let started = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(WriteLock { _file: Some(file) }),
            Err(TryLockError::WouldBlock) => {
                if started.elapsed() >= wait {
                    return Err(busy(&path, wait));
                }
                std::thread::sleep(POLL);
            }
            Err(TryLockError::Error(error)) => return Err(io("lock", error)),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn busy(path: &Path, wait: Duration) -> ProtodactylError {
    ProtodactylError::new(
        ErrorCode::Io,
        format!(
            "another process is writing to this project (waited {} ms)",
            wait.as_millis()
        ),
    )
    .with_details(serde_json::json!({
        "reason": "write_locked",
        "waitedMs": wait.as_millis() as u64,
    }))
    .with_hint(format!(
        "nothing was written; run the command again in a moment ({} is only held while a write runs, a leftover file does not block)",
        path.display()
    ))
}
