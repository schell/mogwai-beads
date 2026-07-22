//! End-to-end test: boot the axum router on an ephemeral port, open a real
//! WebSocket, send a `List` request, and assert the server shells out to `bd`
//! and returns a populated `MessageFromBackend::Issues` frame.

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use mogwai_beads_server::{bd, ServeOptions};
use mogwai_beads_wire::{MessageFromBackend, MessageToBackend};
use tokio_tungstenite::tungstenite::Message;

fn init_tracing() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .try_init();
}

#[tokio::test]
#[ignore = "requires bd on PATH; run with --ignored ws_e2e"]
async fn ws_list_roundtrip() {
    init_tracing();
    let db = bd::where_db().await.unwrap();

    let opts = ServeOptions {
        addr: "127.0.0.1:0".parse().unwrap(),
        ui_dist: std::path::PathBuf::from("./dist"),
        beads_dir: Some(db),
    };
    let app = mogwai_beads_server::router(opts.ui_dist.clone(), opts.beads_dir.clone());

    let listener = tokio::net::TcpListener::bind(opts.addr).await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    let url = format!("ws://{addr}/ws");
    let (mut ws, _resp) = tokio_tungstenite::connect_async(&url)
        .await
        .expect("ws connect");

    let req = serde_json::to_string(&MessageToBackend::List { status: None }).unwrap();
    ws.send(Message::Text(req.into())).await.unwrap();

    let frame = tokio::time::timeout(Duration::from_secs(30), ws.next())
        .await
        .expect("timed out waiting for response")
        .expect("stream closed")
        .expect("ws error");

    let text = match frame {
        Message::Text(t) => t.to_string(),
        Message::Binary(b) => String::from_utf8_lossy(&b).into_owned(),
        _ => panic!("unexpected frame: {frame:?}"),
    };
    let resp: MessageFromBackend = serde_json::from_str(&text).unwrap();
    match resp {
        MessageFromBackend::Issues { issues } => {
            for i in &issues {
                assert!(!i.id.is_empty());
            }
        }
        other => panic!("expected Issues, got {other:?}"),
    }
}