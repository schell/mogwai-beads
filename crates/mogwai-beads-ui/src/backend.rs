//! Backend capability: an injectable transport for [`MessageToBackend`]/
//! [`MessageFromBackend`] frames.
//!
//! The [`Backend`] trait abstracts the server-side connection so the UI's
//! [`App`](crate::app::App) can be driven by a real WebSocket (`WsBackend`) in
//! production or a synthetic in-memory backend (`FakeBackend`) in the
//! component gallery.
//!
//! The trait uses native `async fn in trait` (stable since Rust 1.75) — no
//! `async-trait` crate — and is used as a generic parameter `B: Backend`
//! rather than `Box<dyn Backend>` so the wasm devirtualization stays cheap.

use mogwai_beads_wire::{BackendError, MessageFromBackend, MessageToBackend};

use crate::ws::WsClient;

/// Injected transport for wire frames.
///
/// `send` enqueues an outbound message; `recv` awaits the next inbound one.
/// Both are async so callers can race them against other futures in a
/// pull-based `step` loop.
///
/// Uses native `async fn in trait` (stable since Rust 1.75) with no `Send`
/// bound: the wasm target is single-threaded so `Send` is not meaningful here.
/// The lint is silenced deliberately.
#[allow(async_fn_in_trait)]
pub trait Backend {
    /// Enqueue a message to the backend. Errors indicate a transport failure
    /// (e.g. the socket is closed).
    async fn send(&self, msg: MessageToBackend) -> Result<(), BackendError>;
    /// Await the next message from the backend.
    async fn recv(&self) -> Result<MessageFromBackend, BackendError>;
}

/// A [`Backend`] backed by a live [`WsClient`].
pub struct WsBackend {
    client: WsClient,
}

impl WsBackend {
    /// Open a WebSocket to `url`. The first inbound frame is awaited via
    /// [`Backend::recv`].
    pub fn new(url: &str) -> Self {
        Self {
            client: WsClient::new(url),
        }
    }
}

impl Backend for WsBackend {
    async fn send(&self, msg: MessageToBackend) -> Result<(), BackendError> {
        self.client.send(&msg);
        Ok(())
    }

    async fn recv(&self) -> Result<MessageFromBackend, BackendError> {
        self.client
            .step()
            .await
            .ok_or_else(|| "disconnected".to_string())
    }
}