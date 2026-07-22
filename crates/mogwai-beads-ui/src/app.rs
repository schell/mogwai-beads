//! The root app widget: a title bar, a refresh button, and the issue list.
//!
//! The event loop races inbound backend messages against the refresh button,
//! the title-bar close button, and list-row clicks via [`FutureExt::or`].
//! A [`Backend`](crate::backend::Backend) is injected into [`App::step`] each
//! tick so the UI is decoupled from the transport and can be driven by either
//! a live WebSocket ([`WsBackend`](crate::backend::WsBackend)) or a fake
//! in-memory backend in the component gallery.
//!
//! This matches the iti `step()` convention — pull-based, one event at a time.

use std::future::Future;

use futures_lite::FutureExt;
use iti::components::button::PrimaryButton;
use iti::components::list::{List, ListEvent};
use iti::components::title_bar::{TitleBar, TitleBarEvent};
use mogwai::future::MogwaiFutureExt;
use mogwai::prelude::*;
use mogwai_beads_wire::{BackendError, IssueDto, MessageFromBackend, MessageToBackend};

use crate::backend::Backend;
use crate::issue_row::IssueRow;

/// Event surfaced by [`App::step`].
pub enum AppEvent<V: View> {
    /// A wire message arrived from the backend.
    Message(Result<MessageFromBackend, BackendError>),
    /// The Refresh button was clicked.
    Refresh,
    /// The Close button on the title bar was clicked.
    Close,
    /// A list row was clicked.
    ListClicked(ListEvent<V>),
}

/// Root application widget.
#[derive(ViewChild)]
pub struct App<V: View> {
    #[child]
    wrapper: V::Element,
    title_bar: TitleBar<V>,
    refresh: PrimaryButton<V>,
    status: V::Text,
    list: List<V, IssueRow<V>>,
}

impl<V: View> Default for App<V> {
    fn default() -> Self {
        let title_bar = TitleBar::new("mogwai-beads");
        let refresh = PrimaryButton::new("Refresh", None);
        let status = V::Text::new("connecting…");

        let list: List<V, IssueRow<V>> = List::default();

        rsx! {
            let wrapper = div(class = "mogwai-beads-app") {
                {&title_bar}
                div(class = "mogwai-beads-toolbar") {
                    {&refresh}
                    span(class = "mogwai-beads-status") { {&status} }
                }
                div(class = "mogwai-beads-list") {
                    {&list}
                }
            }
        }

        Self {
            wrapper,
            title_bar,
            refresh,
            status,
            list,
        }
    }
}

impl<V: View> App<V> {
    pub fn set_status(&mut self, msg: &str) {
        self.status.set_text(msg);
    }

    /// Replace the entire issue list with `issues`.
    fn replace_issues(&mut self, issues: &[IssueDto]) {
        while !self.list.is_empty() {
            self.list.remove(0);
        }
        for issue in issues {
            self.list.push(IssueRow::new(issue));
        }
        self.set_status(&format!("{} issues", issues.len()));
    }

    /// The pull-based event loop. Await the next event from any source.
    ///
    /// The backend is borrowed for the duration of this tick: inbound frames
    /// are awaited via [`Backend::recv`] and, where the event warrants it
    /// (e.g. `Refresh`), an outbound [`MessageToBackend::List`] is sent before
    /// returning. The caller owns the backend and passes a reference each step.
    pub async fn step<B: Backend>(&mut self, backend: &B) -> AppEvent<V> {
        let recv_fut: std::pin::Pin<Box<dyn Future<Output = AppEvent<V>>>> =
            Box::pin(backend.recv().map(AppEvent::Message));
        let refresh_fut = self.refresh.step().map(|_| AppEvent::Refresh);
        let close_fut = self.title_bar.step().map(|ev| match ev {
            TitleBarEvent::CloseClicked => AppEvent::Close,
        });
        let list_fut = self.list.step().map(AppEvent::ListClicked);

        let event = recv_fut.or(refresh_fut).or(close_fut).or(list_fut).await;

        match &event {
            AppEvent::Refresh => {
                let _ = backend.send(MessageToBackend::List { status: None }).await;
            }
            AppEvent::Message(Ok(msg)) => {
                self.handle_response(msg.clone(), backend).await;
            }
            AppEvent::Message(Err(_)) => {
                self.set_status("disconnected");
            }
            _ => {}
        }

        event
    }

    /// Apply a [`MessageFromBackend`] to the widget's state. When the message
    /// implies the list has changed (Create/Close/Update) a fresh `List` is
    /// requested through `backend.send` so the new state is reflected.
    async fn handle_response<B: Backend>(
        &mut self,
        msg: MessageFromBackend,
        backend: &B,
    ) {
        match msg {
            MessageFromBackend::Issues { issues } => self.replace_issues(&issues),
            MessageFromBackend::Issue { issue } => {
                self.set_status(&format!("{}: {}", issue.id, issue.title));
            }
            MessageFromBackend::Created { id } => {
                self.set_status(&format!("created {id}"));
                let _ = backend.send(MessageToBackend::List { status: None }).await;
            }
            MessageFromBackend::Closed => {
                self.set_status("closed");
                let _ = backend.send(MessageToBackend::List { status: None }).await;
            }
            MessageFromBackend::Updated => {
                self.set_status("updated");
                let _ = backend.send(MessageToBackend::List { status: None }).await;
            }
            MessageFromBackend::Error { message } => {
                self.set_status(&format!("error: {message}"));
            }
        }
    }
}