//! Thin WebSocket client wrapping [`web_sys::WebSocket`] that (de)serializes
//! [`mogwai_beads_wire`] frames.
//!
//! Inbound messages are pushed into an [`async_channel::Receiver`] from a
//! pair of `wasm_bindgen` closures; [`WsClient::step`] pulls the next
//! [`MessageFromBackend`] off the queue. Outbound [`MessageToBackend`]s are
//! sent immediately via [`send`][Self::send].

use futures_lite::FutureExt;
use mogwai::web::event::Listener;
use wasm_bindgen::prelude::*;
use wasm_bindgen::throw_str;
use wasm_bindgen::JsCast;
use web_sys::{MessageEvent, WebSocket};

use mogwai_beads_wire::{MessageFromBackend, MessageToBackend};

use crate::Backend;

/// A pull-based WebSocket client for the mogwai-beads wire protocol.
pub struct WsClient {
    socket: WebSocket,
    on_message_listener: Listener<(JsValue,), MessageFromBackend>,
    on_error_listener: Listener<(JsValue,), MessageFromBackend>,
}

impl WsClient {
    pub fn new(url: &str) -> Self {
        let socket = WebSocket::new(url).expect_throw("invalid ws url");

        let (on_message_callback, on_message_listener) =
            Listener::new(|(ev,): (JsValue,)| -> MessageFromBackend {
                let ev = ev.dyn_into::<MessageEvent>().ok();
                let Some(ev) = ev else {
                    throw_str("unexpected empty message from server")
                };
                let txt = ev.data().as_string();
                let Some(txt) = txt else {
                    throw_str("message from server was not a string")
                };
                serde_json::from_str::<MessageFromBackend>(&txt).unwrap_or_else(|e| {
                    throw_str(&format!("ws: could not parse response frame: {e}"));
                })
            });

        socket.set_onmessage(Some(on_message_callback.function()));

        let (on_error_callback, on_error_listener) =
            Listener::new(|(ev,): (JsValue,)| -> MessageFromBackend {
                let message = format!("ws error: {:?}", ev);
                MessageFromBackend::Error { message }
            });
        socket.set_onerror(Some(on_error_callback.function()));

        Self {
            socket,
            on_message_listener,
            on_error_listener,
        }
    }

    fn send_inner(&self, req: &MessageToBackend) {
        let json = serde_json::to_string(req).expect_throw("request serialization");
        self.socket
            .send_with_str(&json)
            .expect_throw("websocket send");
    }

    async fn next(&self) -> MessageFromBackend {
        let on_message = self.on_message_listener.next();
        let on_error = self.on_error_listener.next();
        on_message.or(on_error).await
    }
}

impl Drop for WsClient {
    fn drop(&mut self) {
        self.socket.set_onmessage(None);
        self.socket.set_onerror(None);
        let _ = self.socket.close();
    }
}

impl Backend for WsClient {
    async fn send(&self, msg: MessageToBackend) {
        self.send_inner(&msg)
    }

    async fn recv(&self) -> MessageFromBackend {
        self.next().await
    }
}
