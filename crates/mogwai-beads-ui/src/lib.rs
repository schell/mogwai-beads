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
pub mod issue_detail;
pub mod issue_row;
pub mod ws;

#[cfg(feature = "library")]
pub mod library;

#[cfg(not(feature = "library"))]
use log::Level;
use mogwai::web::prelude::*;
use wasm_bindgen::prelude::*;

pub use app::{App, AppEvent};
pub use backend::Backend;

#[cfg(not(feature = "library"))]
use crate::ws::WsClient;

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
    let mut app = App::<Web>::default();
    mogwai::web::body().append_child(&app);

    wasm_bindgen_futures::spawn_local(async move {
        let ws = WsClient::new(&url).await;
        loop {
            app.step(&ws).await;
        }
    });
}

/// Gallery entry point: launch the component storybook.
#[cfg(feature = "library")]
#[wasm_bindgen(start)]
pub async fn main() {
    library::main().await;
}
