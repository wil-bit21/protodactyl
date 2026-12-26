pub mod api;
pub mod assets;
pub mod files;
pub mod photos;
pub mod security;
pub mod state;
pub mod watch;
pub mod ws;

use std::future::Future;
use std::net::{Ipv4Addr, SocketAddr};

use axum::Router;
use axum::http::{HeaderMap, Uri};
use axum::middleware::from_fn_with_state;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use protodactyl_model::error::{ErrorCode, ProtodactylError, Result};
use serde_json::json;
use tokio::net::TcpListener;

pub use assets::AssetLookup;
pub use state::AppState;

pub const PORT_RANGE: std::ops::RangeInclusive<u16> = 4600..=4699;

#[derive(Debug, Clone)]
pub struct ServerConfig {
    pub root: std::path::PathBuf,
    pub port: Option<u16>,
    pub token: Option<String>,
    pub commands: serde_json::Value,
}

pub struct Server {
    pub addr: SocketAddr,
    pub token: String,
    pub url: String,
    listener: TcpListener,
    state: AppState,
    guard: Option<watch::WatchGuard>,
}

pub fn is_busy(error: &std::io::Error) -> bool {
    matches!(
        error.kind(),
        std::io::ErrorKind::AddrInUse | std::io::ErrorKind::PermissionDenied
    )
}

async fn listen(port: u16) -> std::io::Result<TcpListener> {
    TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await
}

async fn open_listener(port: Option<u16>) -> Result<TcpListener> {
    let io_error = |error: std::io::Error| {
        ProtodactylError::new(
            ErrorCode::Io,
            format!("cannot listen on 127.0.0.1: {error}"),
        )
    };
    match port {
        Some(0) => listen(0).await.map_err(io_error),
        Some(port) => listen(port).await.map_err(|error| {
            if is_busy(&error) {
                ProtodactylError::new(ErrorCode::Usage, format!("port {port} is in use"))
                    .with_hint("pass a free --port or omit it")
            } else {
                io_error(error)
            }
        }),
        None => {
            for port in PORT_RANGE {
                match listen(port).await {
                    Ok(listener) => return Ok(listener),
                    Err(error) if is_busy(&error) => continue,
                    Err(error) => return Err(io_error(error)),
                }
            }
            Err(
                ProtodactylError::new(ErrorCode::Usage, "ports 4600-4699 are all in use")
                    .with_hint("pass a free --port"),
            )
        }
    }
}

pub async fn bind(cfg: ServerConfig) -> Result<Server> {
    let base = std::env::current_dir().unwrap_or_default();
    bind_in(&base, cfg).await
}

pub async fn bind_in(base: &std::path::Path, cfg: ServerConfig) -> Result<Server> {
    let token = match cfg.token {
        Some(token) => token,
        None => security::generate_token().map_err(|error| {
            ProtodactylError::new(ErrorCode::Internal, format!("cannot create token: {error}"))
        })?,
    };
    let listener = open_listener(cfg.port).await?;
    let addr = listener.local_addr().map_err(|error| {
        ProtodactylError::new(
            ErrorCode::Io,
            format!("cannot read listen address: {error}"),
        )
    })?;
    let url = format!("http://127.0.0.1:{}/?t={token}", addr.port());
    let state =
        AppState::new_in(base, cfg.root, token.as_str(), addr.port()).with_commands(cfg.commands);
    Ok(Server {
        addr,
        token,
        url,
        listener,
        state,
        guard: None,
    })
}

impl Server {
    pub fn state(&self) -> &AppState {
        &self.state
    }

    pub fn watch(&mut self) -> Result<()> {
        if self.guard.is_none() {
            self.guard = Some(watch::spawn(self.state.clone())?);
        }
        Ok(())
    }

    pub async fn run(mut self, shutdown: impl Future<Output = ()> + Send + 'static) -> Result<()> {
        self.watch()?;
        let guard = self.guard.take();
        let state = self.state.clone();
        let result = axum::serve(self.listener, router(self.state))
            .with_graceful_shutdown(async move {
                shutdown.await;
                state.signal_shutdown();
            })
            .await
            .map_err(|error| {
                ProtodactylError::new(ErrorCode::Io, format!("server stopped: {error}"))
            });
        drop(guard);
        result
    }
}

pub fn router(state: AppState) -> Router {
    router_with(state, assets::embedded)
}

pub fn router_with(state: AppState, lookup: AssetLookup) -> Router {
    Router::new()
        .route("/api/ping", get(ping))
        .route("/api/project", get(api::project))
        .route("/api/context/{screen}", get(api::context))
        .route("/api/ops", post(api::ops))
        .route("/api/undo", post(api::undo))
        .route("/api/redo", post(api::redo))
        .route("/api/icons", get(api::icons))
        .route("/api/photos", get(photos::list))
        .route("/api/snippets", get(api::snippets))
        .route("/api/devices", get(api::devices))
        .route("/api/validate", get(api::validate))
        .route("/api/history", get(api::history))
        .route("/api/commands", get(api::commands))
        .route("/ws", get(ws::upgrade))
        .route("/api/files/{*path}", get(files::serve_file))
        .fallback(move |uri: Uri, headers: HeaderMap| async move {
            assets::serve(lookup, &uri, &headers)
        })
        .layer(from_fn_with_state(state.clone(), security::guard))
        .with_state(state)
}

async fn ping() -> Response {
    axum::Json(json!({"ok": true})).into_response()
}

#[cfg(test)]
mod tests {
    use super::is_busy;
    use std::io::{Error, ErrorKind};

    #[test]
    fn busy_covers_in_use_and_permission_denied() {
        assert!(is_busy(&Error::from(ErrorKind::AddrInUse)));
        assert!(is_busy(&Error::from(ErrorKind::PermissionDenied)));
        assert!(!is_busy(&Error::from(ErrorKind::NotFound)));
    }
}
