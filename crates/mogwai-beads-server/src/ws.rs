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

async fn handle_socket(mut socket: WebSocket, mut state: WsState) {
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

        let req = match serde_json::from_str::<MessageToBackend>(&text) {
            Ok(req) => req,
            Err(e) => {
                let response = MessageFromBackend::Error {
                    message: format!("invalid request frame: {e}"),
                };
                let payload = serde_json::to_string(&response).unwrap_or_default();
                let _ = socket.send(Message::Text(payload.into())).await;
                continue;
            }
        };

        debug!(?req, "ws request");

        let responses: Vec<MessageFromBackend> = match req {
            MessageToBackend::SetDb { path } => {
                state.db = Some(PathBuf::from(&path));
                let where_resp = MessageFromBackend::Where { path };
                let list_resp =
                    match super::bd::list(None, state.db.as_deref()).await {
                        Ok(issues) => MessageFromBackend::Issues { issues },
                        Err(e) => MessageFromBackend::Error { message: e.to_string() },
                    };
                vec![where_resp, list_resp]
            }
            MessageToBackend::Where => match &state.db {
                Some(db) => {
                    vec![MessageFromBackend::Where {
                        path: db.to_string_lossy().into_owned(),
                    }]
                }
                None => match super::bd::where_db().await {
                    Ok(p) => vec![MessageFromBackend::Where {
                        path: p.display().to_string(),
                    }],
                    Err(e) => vec![MessageFromBackend::Error {
                        message: e.to_string(),
                    }],
                },
            },
            MessageToBackend::List { status } => {
                vec![match super::bd::list(status.as_deref(), state.db.as_deref()).await {
                    Ok(issues) => MessageFromBackend::Issues { issues },
                    Err(e) => MessageFromBackend::Error { message: e.to_string() },
                }]
            }
            MessageToBackend::Show { id } => {
                vec![match super::bd::show(&id, state.db.as_deref()).await {
                    Ok(issue) => MessageFromBackend::Issue { issue },
                    Err(e) => MessageFromBackend::Error { message: e.to_string() },
                }]
            }
            MessageToBackend::Create {
                title,
                description,
                issue_type,
                priority,
            } => {
                vec![match super::bd::create(
                    &title,
                    &description,
                    &issue_type,
                    priority,
                    state.db.as_deref(),
                )
                .await
                {
                    Ok(id) => MessageFromBackend::Created { id },
                    Err(e) => MessageFromBackend::Error { message: e.to_string() },
                }]
            }
            MessageToBackend::Close { id, reason } => {
                vec![match super::bd::close(&id, &reason, state.db.as_deref()).await {
                    Ok(()) => MessageFromBackend::Closed,
                    Err(e) => MessageFromBackend::Error { message: e.to_string() },
                }]
            }
            MessageToBackend::Update { id, status } => {
                vec![match super::bd::update_status(&id, &status, state.db.as_deref()).await {
                    Ok(()) => MessageFromBackend::Updated,
                    Err(e) => MessageFromBackend::Error { message: e.to_string() },
                }]
            }
        };

        for response in &responses {
            let payload = match serde_json::to_string(response) {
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
    }
    info!("ws client disconnected");
}