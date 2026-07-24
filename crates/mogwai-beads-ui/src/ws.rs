//! Thin WebSocket client wrapping [`web_sys::WebSocket`] that (de)serializes
//! [`mogwai_beads_wire`] frames.
//!
//! Inbound messages are pushed into an [`async_channel::Receiver`] from a
//! pair of `wasm_bindgen` closures; [`WsClient::step`] pulls the next
//! [`MessageFromBackend`] off the queue. Outbound [`MessageToBackend`]s are
//! sent immediately via [`send`][Self::send].

use futures_lite::FutureExt;
use mogwai::future::MogwaiFutureExt;
use mogwai::view::ViewEventTarget;
use mogwai::web::event::EventListener;
use mogwai::web::WebEvent;
use wasm_bindgen::prelude::*;
use wasm_bindgen::throw_str;
use web_sys::WebSocket;

use mogwai_beads_wire::{MessageFromBackend, MessageToBackend};

use crate::Backend;

async fn recv_ws_message<T: serde::de::DeserializeOwned>(on_message: &EventListener) -> T {
    let ev = on_message.next().await;
    // UNWRAP: safe because we know the type of messages
    let ev = ev
        .dyn_ev(|message_ev: &web_sys::MessageEvent| message_ev.clone())
        .expect_throw("not a MessageEvent");
    let data = ev.data();
    let string = data.as_string().expect_throw("not a string");
    serde_json::from_str(&string).expect_throw("could not deserialize")
}

/// A pull-based WebSocket client for the mogwai-beads wire protocol.
pub struct WsClient {
    socket: WebSocket,
    on_message: EventListener,
}

impl WsClient {
    pub async fn new(url: &str) -> Self {
        let socket = WebSocket::new(url).expect_throw("invalid ws url");
        let on_open = socket.listen("open");
        let on_error = socket.listen("error");
        let on_message = socket.listen("message");
        let opened = on_open.next().map(Ok);
        let erred = on_error.next().map(Err);
        match opened.or(erred).await {
            Ok(_) => {
                log::info!("ws opened to {url}");
                Self { socket, on_message }
            }
            Err(e) => throw_str(&format!("ws connection error: {e:#?}")),
        }
    }

    fn send_inner(&self, req: &MessageToBackend) {
        log::trace!("sending {req:?}");
        let json = serde_json::to_string(req).expect_throw("request serialization");
        self.socket
            .send_with_str(&json)
            .expect_throw("websocket send");
    }

    async fn next(&self) -> MessageFromBackend {
        recv_ws_message(&self.on_message).await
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
