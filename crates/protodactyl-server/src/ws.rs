use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::response::Response;
use serde_json::json;
use tokio::sync::broadcast::error::RecvError;

use crate::api::current;
use crate::state::AppState;

pub async fn upgrade(State(state): State<AppState>, upgrade: WebSocketUpgrade) -> Response {
    upgrade.on_upgrade(move |socket| serve(socket, state))
}

async fn hello(state: &AppState) -> String {
    let worker = state.clone();
    let rev =
        tokio::task::spawn_blocking(move || current(&worker).map(|snapshot| snapshot.rev.clone()))
            .await
            .ok()
            .and_then(Result::ok);
    let invalid: Vec<_> = state
        .invalid_files()
        .into_iter()
        .map(|entry| json!({"file": entry.file, "message": entry.message}))
        .collect();
    json!({"type": "hello", "projectRev": rev, "invalid": invalid}).to_string()
}

async fn serve(mut socket: WebSocket, state: AppState) {
    let mut events = state.events.subscribe();
    let mut down = state.shutdown.subscribe();
    if socket
        .send(Message::Text(hello(&state).await.into()))
        .await
        .is_err()
    {
        return;
    }
    loop {
        if *down.borrow() {
            let _ = socket.send(Message::Close(None)).await;
            return;
        }
        tokio::select! {
            _ = down.changed() => {}
            event = events.recv() => match event {
                Ok(text) => {
                    if socket.send(Message::Text(text.to_string().into())).await.is_err() {
                        return;
                    }
                }
                Err(RecvError::Lagged(_)) => {
                    if socket.send(Message::Text(hello(&state).await.into())).await.is_err() {
                        return;
                    }
                }
                Err(RecvError::Closed) => return,
            },
            incoming = socket.recv() => match incoming {
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => return,
                Some(Ok(_)) => {}
            },
        }
    }
}
