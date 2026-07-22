//! Thin WebSocket client wrapping [`web_sys::WebSocket`] that (de)serializes
//! [`mogwai_beads_wire`] frames.
//!
//! Inbound messages are pushed into an [`async_channel::Receiver`] from a
//! pair of `wasm_bindgen` closures; [`WsClient::step`] pulls the next
//! [`MessageFromBackend`] off the queue. Outbound [`MessageToBackend`]s are
//! sent immediately via [`send`][Self::send].

use async_channel::{Receiver, Sender};
use mogwai_beads_wire::{MessageFromBackend, MessageToBackend};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{MessageEvent, WebSocket};

/// A pull-based WebSocket client for the mogwai-beads wire protocol.
pub struct WsClient {
    socket: WebSocket,
    rx: Receiver<MessageFromBackend>,
    _on_message: Closure<dyn FnMut(JsValue)>,
    _on_error: Closure<dyn FnMut(JsValue)>,
}

impl WsClient {
    pub fn new(url: &str) -> Self {
        let socket = WebSocket::new(url).expect_throw("invalid ws url");

        let (tx, rx): (Sender<MessageFromBackend>, Receiver<MessageFromBackend>) =
            async_channel::bounded(64);

        let on_message = {
            let tx = tx.clone();
            Closure::new(move |ev: JsValue| {
                let ev = ev.dyn_into::<MessageEvent>().ok();
                let Some(ev) = ev else { return };
                let txt = ev.data().as_string();
                let Some(txt) = txt else { return };
                match serde_json::from_str::<MessageFromBackend>(&txt) {
                    Ok(resp) => {
                        let _ = tx.try_send(resp);
                    }
                    Err(e) => {
                        log::warn!("ws: could not parse response frame: {e}");
                    }
                }
            })
        };

        let on_error = Closure::new(move |ev: JsValue| {
            log::error!("ws error: {:?}", ev);
            let _ = tx.try_send(MessageFromBackend::Error {
                message: "websocket error".to_string(),
            });
        });

        socket.set_onmessage(Some(on_message.as_ref().unchecked_ref()));
        socket.set_onerror(Some(on_error.as_ref().unchecked_ref()));

        Self {
            socket,
            rx,
            _on_message: on_message,
            _on_error: on_error,
        }
    }

    pub fn send(&self, req: &MessageToBackend) {
        let json = serde_json::to_string(req).expect_throw("request serialization");
        self.socket
            .send_with_str(&json)
            .expect_throw("websocket send");
    }

    pub async fn step(&self) -> Option<MessageFromBackend> {
        self.rx.recv().await.ok()
    }
}

impl Drop for WsClient {
    fn drop(&mut self) {
        self.socket.set_onmessage(None);
        self.socket.set_onerror(None);
        let _ = self.socket.close();
    }
}