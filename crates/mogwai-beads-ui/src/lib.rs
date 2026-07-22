//! # mogwai-beads UI
//!
//! A `mogwai` + `iti` WASM frontend that talks to the `mogwai-beads` server
//! over WebSocket to view and edit beads.
//!
//! ## Entry points
//!
//! With the default feature set the crate builds the **app** entry point: it
//! opens a [`WsBackend`] to the serving origin's `/ws` endpoint and drives the
//! pull-based [`App::step`] loop.
//!
//! With the `library` feature it builds the **gallery** entry point
//! ([`library::main`]): a sandboxed component storybook backed by a
//! [`FakeBackend`](crate::backend) so the UI can be developed in the browser
//! without a running server.

#![forbid(unsafe_code)]

pub mod app;
pub mod backend;
pub mod issue_row;
pub mod ws;

#[cfg(feature = "library")]
pub mod library;

#[cfg(not(feature = "library"))]
use log::Level;
use mogwai::web::prelude::*;
use wasm_bindgen::prelude::*;

pub use app::{App, AppEvent};
pub use backend::{Backend, WsBackend};

/// Resolve the WebSocket URL for this page's origin, defaulting to
/// `ws://127.0.0.1:8080/ws` when the origin is opaque (file://) or unavailable.
#[cfg(not(feature = "library"))]
fn ws_url() -> String {
    if let Some(window) = web_sys::window() {
        if let Ok(location) = window.location().origin() {
            if !location.is_empty() && location != "null" {
                return format!("{}/ws", location.replacen("http", "ws", 1));
            }
        }
    }
    "ws://127.0.0.1:8080/ws".to_string()
}

/// App entry point: connect a live [`WsBackend`] and drive the app loop.
#[cfg(not(feature = "library"))]
#[wasm_bindgen(start)]
pub async fn main() {
    std::panic::set_hook(Box::new(console_error_panic_hook::hook));
    console_log::init_with_level(Level::Trace).ok();

    iti::assets::embedded::inject_styles();

    let url = ws_url();
    log::info!("connecting to {url}");
    let backend = WsBackend::new(&url);
    let _ = backend
        .send(mogwai_beads_wire::MessageToBackend::List { status: None })
        .await;

    let mut app = App::<Web>::default();
    mogwai::web::body().append_child(&app);

    loop {
        match app.step(&backend).await {
            AppEvent::Message(Ok(_)) => {}
            AppEvent::Message(Err(e)) => {
                log::warn!("backend error: {e}");
                app.set_status(&format!("disconnected: {e}"));
            }
            AppEvent::Refresh => {
                log::debug!("refresh requested");
            }
            AppEvent::Close => {
                log::info!("close clicked");
            }
            AppEvent::ListClicked(ev) => {
                log::debug!("list clicked at index {}", ev.index);
            }
        }
    }
}

/// Gallery entry point: launch the component storybook.
#[cfg(feature = "library")]
#[wasm_bindgen(start)]
pub async fn main() {
    library::main().await;
}