//! mogwai-beads server: an axum WebSocket server that fulfills
//! [`mogwai-beads-wire`] requests by shelling out to the `bd` CLI, and serves
//! the built UI static assets from a directory on disk.
//!
//! The server is a single async entry point ([`run`]) suitable for embedding in
//! the `mogwai-beads` binary.

#![forbid(unsafe_code)]

use std::net::SocketAddr;
use std::path::PathBuf;

use axum::{routing::get, Router};
use snafu::{ResultExt, Whatever};
use tower_http::services::ServeDir;
use tracing::info;

#[doc(hidden)]
pub mod bd;
mod ws;

/// Options for the server. Built by the `mogwai-beads` bin from CLI flags.
#[derive(Clone, Debug)]
pub struct ServeOptions {
    /// Address to bind, e.g. `127.0.0.1:8080`.
    pub addr: SocketAddr,
    /// Filesystem directory containing the built UI (`index.html`, `*.js`,
    /// `*.wasm`, ...). Served at `/`. If it does not exist the server still
    /// starts so the WS endpoint is usable without the frontend.
    pub ui_dist: PathBuf,
    /// Directory passed to `bd` as `--db` so the subprocess resolves the
    /// user's database regardless of the server's working directory. When
    /// `None`, the server resolves the database at startup via `bd where`.
    pub beads_dir: Option<PathBuf>,
}

impl Default for ServeOptions {
    fn default() -> Self {
        Self {
            addr: mogwai_beads_wire::DEFAULT_ADDR
                .parse()
                .expect("DEFAULT_ADDR is a valid SocketAddr"),
            ui_dist: PathBuf::from("./dist"),
            beads_dir: None,
        }
    }
}

/// Build and run the server until cancelled.
///
/// # Errors
/// Returns a [`Whatever`] error if binding the listener fails.
pub async fn run(opts: ServeOptions) -> Result<(), Whatever> {
    let db = match &opts.beads_dir {
        Some(p) => Some(p.clone()),
        None => bd::where_db().await.ok(),
    };
    let app = router(opts.ui_dist.clone(), db);
    let listener = tokio::net::TcpListener::bind(opts.addr)
        .await
        .whatever_context("failed to bind listener")?;
    info!(addr = %opts.addr, "mogwai-beads server listening");
    axum::serve(listener, app)
        .await
        .whatever_context("server error")?;
    Ok(())
}

/// Construct the axum router. Exposed for testing.
pub fn router(ui_dist: PathBuf, db: Option<PathBuf>) -> Router {
    Router::new()
        .route("/ws", get(ws::ws_handler))
        .fallback_service(ServeDir::new(ui_dist))
        .with_state(ws::WsState { db })
}