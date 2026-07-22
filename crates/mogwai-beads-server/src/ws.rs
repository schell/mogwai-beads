//! WebSocket handler: deserialize [`MessageToBackend`] frames, dispatch to
//! [`super::bd`], serialize [`MessageFromBackend`] frames back.

use std::path::PathBuf;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::State;
use axum::response::IntoResponse;
use mogwai_beads_wire::{MessageFromBackend, MessageToBackend};
use tracing::{debug, error, info, warn};

/// Shared state for the WS handler. Carries the resolved `--db` path so the
/// subprocess resolves the user's database regardless of the server's CWD.
#[derive(Clone, Default)]
pub struct WsState {
    pub db: Option<PathBuf>,
}

pub async fn ws_handler(ws: WebSocketUpgrade, State(state): State<WsState>) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_socket(socket, state))
}

async fn handle_socket(mut socket: WebSocket, state: WsState) {
    info!("ws client connected");
    while let Some(msg) = socket.recv().await {
        let text = match msg {
            Ok(Message::Text(t)) => t.to_string(),
            Ok(Message::Binary(b)) => String::from_utf8_lossy(&b).into_owned(),
            Ok(Message::Ping(p)) => {
                let _ = socket.send(Message::Pong(p)).await;
                continue;
            }
            Ok(Message::Pong(_)) | Ok(Message::Close(_)) => break,
            Err(e) => {
                warn!(error = %e, "ws receive error");
                break;
            }
        };

        let response = match serde_json::from_str::<MessageToBackend>(&text) {
            Ok(req) => {
                debug!(?req, "ws request");
                dispatch(req, state.db.as_deref()).await
            }
            Err(e) => MessageFromBackend::Error {
                message: format!("invalid request frame: {e}"),
            },
        };

        let payload = match serde_json::to_string(&response) {
            Ok(p) => p,
            Err(e) => {
                error!(error = %e, "failed to serialize response");
                continue;
            }
        };
        if socket.send(Message::Text(payload.into())).await.is_err() {
            break;
        }
    }
    info!("ws client disconnected");
}

async fn dispatch(req: MessageToBackend, db: Option<&std::path::Path>) -> MessageFromBackend {
    match req {
        MessageToBackend::List { status } => match super::bd::list(status.as_deref(), db).await {
            Ok(issues) => MessageFromBackend::Issues { issues },
            Err(e) => MessageFromBackend::Error { message: e.to_string() },
        },
        MessageToBackend::Show { id } => match super::bd::show(&id, db).await {
            Ok(issue) => MessageFromBackend::Issue { issue },
            Err(e) => MessageFromBackend::Error { message: e.to_string() },
        },
        MessageToBackend::Create {
            title,
            description,
            issue_type,
            priority,
        } => match super::bd::create(&title, &description, &issue_type, priority, db).await {
            Ok(id) => MessageFromBackend::Created { id },
            Err(e) => MessageFromBackend::Error { message: e.to_string() },
        },
        MessageToBackend::Close { id, reason } => match super::bd::close(&id, &reason, db).await {
            Ok(()) => MessageFromBackend::Closed,
            Err(e) => MessageFromBackend::Error { message: e.to_string() },
        },
        MessageToBackend::Update { id, status } => {
            match super::bd::update_status(&id, &status, db).await {
                Ok(()) => MessageFromBackend::Updated,
                Err(e) => MessageFromBackend::Error { message: e.to_string() },
            }
        }
    }
}