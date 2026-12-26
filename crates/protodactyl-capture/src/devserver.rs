use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use protodactyl_model::{ErrorCode, ProtodactylError, Result};

pub const DEFAULT_PORT: u16 = 8081;
pub const SERVER_TIMEOUT: Duration = Duration::from_secs(120);
pub const START_HINT: &str = "start the dev server yourself and pass --url";

const LOG_LINES: usize = 20;
const LOG_WINDOW: u64 = 64 * 1024;
const HEAD_TAIL_WINDOW: u64 = 256 * 1024;

pub fn npx_program() -> &'static str {
    if cfg!(windows) { "npx.cmd" } else { "npx" }
}

pub fn process_env() -> BTreeMap<String, String> {
    std::env::vars_os()
        .map(|(key, value)| {
            (
                key.to_string_lossy().into_owned(),
                value.to_string_lossy().into_owned(),
            )
        })
        .collect()
}

fn failed(message: impl Into<String>) -> ProtodactylError {
    ProtodactylError::new(ErrorCode::CaptureFailed, message)
}

pub(crate) fn path_value(env: &BTreeMap<String, String>) -> Option<&str> {
    env.iter()
        .find(|(key, _)| {
            if cfg!(windows) {
                key.eq_ignore_ascii_case("PATH")
            } else {
                key.as_str() == "PATH"
            }
        })
        .map(|(_, value)| value.as_str())
}

pub fn resolve_npx(env: &BTreeMap<String, String>) -> Result<PathBuf> {
    let program = npx_program();
    if let Some(path) = path_value(env) {
        for dir in std::env::split_paths(path) {
            let candidate = dir.join(program);
            if candidate.is_file() {
                return Ok(candidate);
            }
        }
    }
    Err(
        failed(format!("{program} was not found on PATH")).with_hint(
            "install Node.js so that npx is available, or pass --url to reuse a running dev server",
        ),
    )
}

#[cfg(unix)]
fn configure_group(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    command.process_group(0);
}

#[cfg(not(unix))]
fn configure_group(_command: &mut Command) {}

#[cfg(windows)]
mod job {
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    };

    pub(crate) struct Job(HANDLE);

    unsafe impl Send for Job {}

    impl Job {
        pub(crate) fn adopt(child: &Child) -> Option<Job> {
            unsafe {
                let handle = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if handle.is_null() {
                    return None;
                }
                let job = Job(handle);
                let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let size = std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32;
                let configured = SetInformationJobObject(
                    handle,
                    JobObjectExtendedLimitInformation,
                    std::ptr::addr_of!(info).cast(),
                    size,
                );
                if configured == 0 {
                    return None;
                }
                if AssignProcessToJobObject(handle, child.as_raw_handle() as HANDLE) == 0 {
                    return None;
                }
                Some(job)
            }
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

#[cfg(windows)]
pub(crate) use job::Job;

#[cfg(not(windows))]
pub(crate) struct Job;

#[cfg(not(windows))]
impl Job {
    fn adopt(_child: &Child) -> Option<Job> {
        None
    }
}

pub(crate) struct Logged {
    pub child: Child,
    pub log: File,
    pub job: Option<Job>,
}

pub(crate) fn spawn_logged(
    program: &Path,
    args: &[&str],
    cwd: &Path,
    env: &BTreeMap<String, String>,
    extra: &[(&str, String)],
) -> Result<Logged> {
    let log = tempfile::tempfile().map_err(|e| failed(format!("cannot create a log file: {e}")))?;
    let out = log
        .try_clone()
        .map_err(|e| failed(format!("cannot share the log file: {e}")))?;
    let err = log
        .try_clone()
        .map_err(|e| failed(format!("cannot share the log file: {e}")))?;
    let mut command = Command::new(program);
    command
        .args(args)
        .current_dir(cwd)
        .envs(env)
        .stdin(Stdio::null())
        .stdout(Stdio::from(out))
        .stderr(Stdio::from(err));
    for (key, value) in extra {
        command.env(key, value);
    }
    configure_group(&mut command);
    let mut attempts = 0;
    let child = loop {
        match command.spawn() {
            Ok(child) => break child,
            Err(e) if e.raw_os_error() == Some(26) && attempts < 5 => {
                attempts += 1;
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => {
                return Err(failed(format!("cannot start {}: {e}", program.display())));
            }
        }
    };
    let job = Job::adopt(&child);
    Ok(Logged { child, log, job })
}

pub(crate) fn kill_tree(child: &mut Child) {
    let pid = child.id();
    #[cfg(windows)]
    {
        let _ = Command::new("taskkill")
            .args(["/T", "/F", "/PID", &pid.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(unix)]
    {
        if pid > 1 {
            let group = format!("-{pid}");
            let _ = Command::new("kill")
                .args(["-KILL", "--", &group])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

pub(crate) fn log_tail(log: &mut File) -> String {
    let length = log.metadata().map(|m| m.len()).unwrap_or(0);
    let start = length.saturating_sub(LOG_WINDOW);
    if log.seek(SeekFrom::Start(start)).is_err() {
        return String::new();
    }
    let mut bytes = Vec::new();
    let _ = log.read_to_end(&mut bytes);
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<&str> = text.lines().collect();
    let skip = lines.len().saturating_sub(LOG_LINES);
    lines[skip..].join("\n")
}

pub(crate) fn log_head_tail(log: &mut File, head: usize, tail: usize) -> String {
    let length = log.metadata().map(|m| m.len()).unwrap_or(0);
    let read_range = |log: &mut File, start: u64, size: u64| -> String {
        if log.seek(SeekFrom::Start(start)).is_err() {
            return String::new();
        }
        let mut bytes = Vec::new();
        let _ = log.take(size).read_to_end(&mut bytes);
        String::from_utf8_lossy(&bytes).into_owned()
    };
    if length <= HEAD_TAIL_WINDOW * 2 {
        let text = read_range(log, 0, length);
        let lines: Vec<&str> = text.lines().collect();
        return join_head_tail(&lines, head, tail);
    }
    let first = read_range(log, 0, HEAD_TAIL_WINDOW);
    let last = read_range(log, length - HEAD_TAIL_WINDOW, HEAD_TAIL_WINDOW);
    let mut first_lines: Vec<&str> = first.lines().collect();
    first_lines.pop();
    let mut last_lines: Vec<&str> = last.lines().collect();
    if !last_lines.is_empty() {
        last_lines.remove(0);
    }
    let mut out: Vec<&str> = first_lines.iter().take(head).copied().collect();
    out.push("...");
    let skip = last_lines.len().saturating_sub(tail);
    out.extend(&last_lines[skip..]);
    out.join("\n")
}

fn join_head_tail(lines: &[&str], head: usize, tail: usize) -> String {
    if lines.len() <= head + tail {
        return lines.join("\n");
    }
    let mut out: Vec<&str> = lines[..head].to_vec();
    out.push("...");
    out.extend(&lines[lines.len() - tail..]);
    out.join("\n")
}

fn http_get(
    host: &str,
    port: u16,
    path: &str,
    timeout: Duration,
    want_body: bool,
) -> std::io::Result<(u16, Vec<u8>)> {
    let address = (host, port)
        .to_socket_addrs()?
        .next()
        .ok_or_else(|| std::io::Error::other("no address"))?;
    let mut stream = TcpStream::connect_timeout(&address, timeout.min(Duration::from_secs(2)))?;
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))?;
    write!(
        stream,
        "GET {path} HTTP/1.0\r\nHost: {host}:{port}\r\nAccept: */*\r\nConnection: close\r\n\r\n"
    )?;
    let mut reader = BufReader::new(stream);
    let mut status_line = String::new();
    reader.read_line(&mut status_line)?;
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or_else(|| std::io::Error::other("malformed HTTP status line"))?;
    if !want_body {
        return Ok((status, Vec::new()));
    }
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 || line.trim().is_empty() {
            break;
        }
    }
    let mut body = Vec::new();
    reader.read_to_end(&mut body)?;
    Ok((status, body))
}

fn split_http_url(url: &str) -> Option<(String, u16, String)> {
    let rest = url.strip_prefix("http://")?;
    let (authority, path) = match rest.find(['/', '?', '#']) {
        Some(index) if rest.as_bytes()[index] == b'/' => {
            (&rest[..index], rest[index..].to_string())
        }
        Some(index) => (&rest[..index], format!("/{}", &rest[index..])),
        None => (rest, "/".to_string()),
    };
    let path = path.split('#').next().unwrap_or("/").to_string();
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) => (host, port.parse().ok()?),
        None => (authority, 80),
    };
    Some((host.to_string(), port, path))
}

fn script_sources(html: &str) -> Vec<String> {
    let mut sources = Vec::new();
    let mut rest = html;
    while let Some(index) = rest.find("<script") {
        rest = &rest[index + 7..];
        let end = rest.find('>').unwrap_or(rest.len());
        let tag = &rest[..end];
        if let Some(at) = tag.find("src=") {
            let value = &tag[at + 4..];
            if let Some(quote) = value.chars().next().filter(|c| matches!(c, '"' | '\''))
                && let Some(close) = value[1..].find(quote)
            {
                sources.push(value[1..1 + close].to_string());
            }
        }
        rest = &rest[end..];
    }
    sources
}

pub fn warm_up(url: &str, timeout: Duration) -> bool {
    let Some((host, port, path)) = split_http_url(url) else {
        return false;
    };
    let deadline = Instant::now() + timeout;
    let left = || deadline.saturating_duration_since(Instant::now());
    let Ok((status, body)) = http_get(&host, port, &path, left(), true) else {
        return false;
    };
    if status >= 400 {
        return false;
    }
    let html = String::from_utf8_lossy(&body).into_owned();
    for source in script_sources(&html).into_iter().take(8) {
        let target = if let Some((h, p, path)) = split_http_url(&source) {
            (h, p, path)
        } else if source.starts_with('/') {
            (host.clone(), port, source)
        } else {
            continue;
        };
        if left().is_zero() {
            return false;
        }
        let _ = http_get(&target.0, target.1, &target.2, left(), true);
    }
    true
}

pub struct DevServer {
    child: Child,
    log: File,
    port: u16,
    #[allow(dead_code)]
    job: Option<Job>,
}

impl std::fmt::Debug for DevServer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DevServer")
            .field("pid", &self.child.id())
            .field("port", &self.port)
            .finish()
    }
}

impl DevServer {
    pub fn start(app_root: &Path, port: u16, timeout: Duration) -> Result<DevServer> {
        DevServer::start_with(app_root, port, timeout, &process_env())
    }

    pub fn start_with(
        app_root: &Path,
        port: u16,
        timeout: Duration,
        env: &BTreeMap<String, String>,
    ) -> Result<DevServer> {
        let npx = resolve_npx(env)?;
        let port_text = port.to_string();
        let extra = [
            ("CI", "1".to_string()),
            ("BROWSER", "none".to_string()),
            ("EXPO_NO_TELEMETRY", "1".to_string()),
            ("EXPO_OFFLINE", "1".to_string()),
        ];
        let logged = spawn_logged(
            &npx,
            &["expo", "start", "--web", "--port", &port_text],
            app_root,
            env,
            &extra,
        )?;
        let mut server = DevServer {
            child: logged.child,
            log: logged.log,
            port,
            job: logged.job,
        };
        let deadline = Instant::now() + timeout;
        loop {
            if let Ok(Some(status)) = server.child.try_wait() {
                return Err(server.failure(format!("the dev server exited early ({status})")));
            }
            if matches!(
                http_get("127.0.0.1", port, "/", Duration::from_secs(2), false),
                Ok((200, _))
            ) {
                return Ok(server);
            }
            if Instant::now() >= deadline {
                return Err(server.failure(format!(
                    "the dev server did not answer on port {port} within {} s",
                    timeout.as_secs_f64()
                )));
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    fn failure(&mut self, message: String) -> ProtodactylError {
        let pid = self.child.id();
        kill_tree(&mut self.child);
        self.job = None;
        let log = log_tail(&mut self.log);
        failed(message)
            .with_hint(START_HINT)
            .with_details(serde_json::json!({"log": log, "pid": pid}))
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn base_url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }
}

impl Drop for DevServer {
    fn drop(&mut self) {
        kill_tree(&mut self.child);
        self.job = None;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn head_and_tail_keep_both_ends_of_a_long_log() {
        use std::io::Write as _;
        let mut file = tempfile::tempfile().unwrap();
        for i in 1..=100 {
            writeln!(file, "line {i}").unwrap();
        }
        let text = log_head_tail(&mut file, 30, 30);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 61);
        assert_eq!(lines[0], "line 1");
        assert_eq!(lines[29], "line 30");
        assert_eq!(lines[30], "...");
        assert_eq!(lines[31], "line 71");
        assert_eq!(lines[60], "line 100");
    }

    #[test]
    fn head_and_tail_of_a_huge_log_read_only_the_windows() {
        use std::io::Write as _;
        let mut file = tempfile::tempfile().unwrap();
        for i in 1..=60_000 {
            writeln!(file, "line {i}").unwrap();
        }
        let text = log_head_tail(&mut file, 30, 30);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 61);
        assert_eq!(lines[0], "line 1");
        assert_eq!(lines[30], "...");
        assert_eq!(lines[60], "line 60000");
    }

    #[test]
    fn short_logs_are_returned_whole() {
        use std::io::Write as _;
        let mut file = tempfile::tempfile().unwrap();
        write!(file, "a\nb\nc").unwrap();
        assert_eq!(log_head_tail(&mut file, 30, 30), "a\nb\nc");
    }

    use super::*;

    #[test]
    fn npx_program_is_per_os() {
        #[cfg(windows)]
        assert_eq!(npx_program(), "npx.cmd");
        #[cfg(not(windows))]
        assert_eq!(npx_program(), "npx");
    }

    #[test]
    fn npx_is_resolved_through_the_env_map_path() {
        let dir = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let mut env = BTreeMap::new();
        env.insert(
            "PATH".to_string(),
            std::env::join_paths([other.path(), dir.path()])
                .unwrap()
                .to_string_lossy()
                .into_owned(),
        );
        assert_eq!(
            resolve_npx(&env).unwrap_err().code,
            ErrorCode::CaptureFailed
        );
        std::fs::write(dir.path().join(npx_program()), "x").unwrap();
        assert_eq!(resolve_npx(&env).unwrap(), dir.path().join(npx_program()));
        std::fs::write(
            other
                .path()
                .join(if cfg!(windows) { "npx" } else { "npx.cmd" }),
            "x",
        )
        .unwrap();
        assert_eq!(resolve_npx(&env).unwrap(), dir.path().join(npx_program()));
    }

    #[test]
    fn url_split_handles_paths_queries_and_default_port() {
        assert_eq!(
            split_http_url("http://localhost:8081/login?protodactyl-state=a#x"),
            Some((
                "localhost".to_string(),
                8081,
                "/login?protodactyl-state=a".to_string()
            ))
        );
        assert_eq!(
            split_http_url("http://h"),
            Some(("h".to_string(), 80, "/".to_string()))
        );
        assert_eq!(
            split_http_url("http://h?x=1"),
            Some(("h".to_string(), 80, "/?x=1".to_string()))
        );
        assert_eq!(split_http_url("https://h/"), None);
    }

    #[test]
    fn script_sources_are_found_in_html() {
        let html = r#"<html><script src="/a.bundle?x=1" defer></script><script>1</script><script src='b.js'></script>"#;
        assert_eq!(script_sources(html), vec!["/a.bundle?x=1", "b.js"]);
    }

    #[test]
    fn log_tail_keeps_the_last_twenty_lines() {
        let mut file = tempfile::tempfile().unwrap();
        for n in 0..50 {
            writeln!(file, "line {n}").unwrap();
        }
        let tail = log_tail(&mut file);
        let lines: Vec<&str> = tail.lines().collect();
        assert_eq!(lines.len(), 20);
        assert_eq!(lines[0], "line 30");
        assert_eq!(lines[19], "line 49");
    }
}
