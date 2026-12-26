use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use protodactyl_model::{ErrorCode, ProtodactylError, Result};
use protodactyl_server::{ServerConfig, bind};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::cli::ServeArgs;
use crate::commands::common::{internal, load, system_open};
use crate::output::emit_err;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ServeInfo {
    pub pid: u32,
    pub port: u16,
    pub token: String,
}

fn info_path(design_dir: &Path) -> PathBuf {
    design_dir.join(".protodactyl").join("serve.json")
}

fn io_error(path: &Path, error: std::io::Error) -> ProtodactylError {
    ProtodactylError::new(
        ErrorCode::Io,
        format!("cannot write {}: {error}", path.display()),
    )
}

fn write_info(path: &Path, info: &ServeInfo) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| io_error(parent, e))?;
    }
    let text = serde_json::to_string(info).map_err(internal)?;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path).map_err(|e| io_error(path, e))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(std::fs::Permissions::from_mode(0o600))
            .map_err(|e| io_error(path, e))?;
    }
    file.write_all(text.as_bytes())
        .map_err(|e| io_error(path, e))
}

fn remove_info(path: &Path, info: &ServeInfo) {
    if read_info(path).as_ref() == Some(info) {
        let _ = std::fs::remove_file(path);
    }
}

fn read_info(path: &Path) -> Option<ServeInfo> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

fn answers_ping(info: &ServeInfo) -> bool {
    if info.token.is_empty() || !info.token.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return false;
    }
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, info.port));
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(500)) else {
        return false;
    };
    let timeout = Some(Duration::from_secs(2));
    let _ = stream.set_read_timeout(timeout);
    let _ = stream.set_write_timeout(timeout);
    let request = format!(
        "GET /api/ping HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nx-protodactyl-token: {}\r\nConnection: close\r\n\r\n",
        info.port, info.token
    );
    if stream.write_all(request.as_bytes()).is_err() {
        return false;
    }
    let mut head = [0u8; 12];
    stream.read_exact(&mut head).is_ok() && &head == b"HTTP/1.1 200"
}

pub fn running_server(design_dir: &Path) -> Option<ServeInfo> {
    read_info(&info_path(design_dir)).filter(answers_ping)
}

pub fn report_url(info: &ServeInfo, name: &str) -> String {
    format!(
        "http://127.0.0.1:{}/?t={}#/compare/{name}",
        info.port, info.token
    )
}

pub fn run(json: bool, project: Option<PathBuf>, args: ServeArgs) -> i32 {
    match serve(json, project, args) {
        Ok(()) => 0,
        Err(error) => emit_err(json, &error),
    }
}

fn announce(json: bool, name: &str, url: &str, port: u16) {
    let line = if json {
        json!({"ok": true, "data": {"url": url, "port": port}}).to_string()
    } else {
        format!("serving {name} at {url}")
    };
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

fn serve(json: bool, project: Option<PathBuf>, args: ServeArgs) -> Result<()> {
    let (root, loaded) = load(project)?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(internal)?;
    runtime.block_on(async {
        let mut server = bind(ServerConfig {
            root,
            port: args.port,
            token: None,
            commands: crate::commands::commands::command_list(),
        })
        .await?;
        let info = ServeInfo {
            pid: std::process::id(),
            port: server.addr.port(),
            token: server.token.clone(),
        };
        server.watch()?;
        let path = info_path(&loaded.design_dir());
        write_info(&path, &info)?;
        announce(json, &loaded.manifest.name, &server.url, info.port);
        if !args.no_open
            && let Err(error) = system_open(Path::new(&server.url))
        {
            eprintln!("warning: {}", error.message);
        }
        let result = server
            .run(async {
                let _ = tokio::signal::ctrl_c().await;
            })
            .await;
        remove_info(&path, &info);
        result
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(port: u16, token: &str) -> ServeInfo {
        ServeInfo {
            pid: 1,
            port,
            token: token.to_string(),
        }
    }

    #[test]
    fn remove_info_deletes_the_servers_own_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".protodactyl").join("serve.json");
        write_info(&path, &info(4600, "abc")).unwrap();
        remove_info(&path, &info(4600, "abc"));
        assert!(!path.exists());
    }

    #[test]
    fn remove_info_keeps_a_file_naming_another_server() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".protodactyl").join("serve.json");
        write_info(&path, &info(4601, "abc")).unwrap();
        remove_info(&path, &info(4600, "abc"));
        assert!(path.exists());
        remove_info(&path, &info(4601, "other"));
        assert!(path.exists());
    }

    #[cfg(unix)]
    #[test]
    fn write_info_tightens_permissions_to_0600() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("serve.json");
        std::fs::write(&path, "{}").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        write_info(&path, &info(4600, "abc")).unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}
