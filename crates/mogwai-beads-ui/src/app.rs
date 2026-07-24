//! The root app widget: a title bar, a two-column layout with the issue list
//! on the left and a detail view on the right, plus db path display and a
//! text input + button to switch databases.
//!
//! The event loop races inbound backend messages against the refresh button,
//! the change-db button, the title-bar close button, and list-row clicks via
//! [`FutureExt::or`]. A [`Backend`](crate::backend::Backend) is injected into
//! [`App::step`] each tick so the UI is decoupled from the transport.

use std::future::Future;

use futures_lite::FutureExt;
use iti::components::button::PrimaryButton;
use iti::components::list::{List, ListEvent};
use iti::components::title_bar::{TitleBar, TitleBarEvent};
use mogwai::future::MogwaiFutureExt;
use mogwai::prelude::*;
use mogwai::web::WebElement;
use mogwai_beads_wire::{IssueDto, MessageFromBackend, MessageToBackend};

use crate::backend::Backend;
use crate::issue_detail::IssueDetail;
use crate::issue_row::IssueRow;

/// Event surfaced by [`App::step`].
pub enum AppEvent<V: View> {
    /// A wire message arrived from the backend.
    Message(MessageFromBackend),
    /// The Refresh button was clicked.
    Refresh,
    /// The Change DB button was clicked.
    ChangeDb,
    /// The Close button on the title bar was clicked.
    Close,
    /// A list row was clicked.
    ListClicked(ListEvent<V>),
}

impl<V: View> std::fmt::Debug for AppEvent<V> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Message(arg0) => f.debug_tuple("Message").field(arg0).finish(),
            Self::Refresh => write!(f, "Refresh"),
            Self::ChangeDb => write!(f, "ChangeDb"),
            Self::Close => write!(f, "Close"),
            Self::ListClicked(_arg0) => f.debug_tuple("ListClicked").field(&"...").finish(),
        }
    }
}

/// Root application widget.
#[derive(ViewChild)]
pub struct App<V: View> {
    #[child]
    wrapper: V::Element,
    title_bar: TitleBar<V>,
    db_path_display: V::Text,
    dir_input: V::Element,
    change_btn: PrimaryButton<V>,
    refresh: PrimaryButton<V>,
    status: V::Text,
    list: List<V, IssueRow<V>>,
    detail: IssueDetail<V>,
    issues: Vec<IssueDto>,
    selected_index: Option<usize>,
}

impl<V: View> Default for App<V> {
    fn default() -> Self {
        let title_bar = TitleBar::new("mogwai-beads");
        let db_path_display = V::Text::new("…");
        let change_btn = PrimaryButton::new("change", None);
        let refresh = PrimaryButton::new("Refresh", None);
        let status = V::Text::new("connecting…");
        let list: List<V, IssueRow<V>> = List::default();
        let detail = IssueDetail::default();

        rsx! {
            let wrapper = div(class = "mogwai-beads-app") {
                {&title_bar}
                div(class = "mogwai-beads-columns") {
                    div(class = "mogwai-beads-left-col") {
                        div(class = "mogwai-beads-db-info") {
                            span { "db: " }
                            span { {&db_path_display} }
                        }
                        div(class = "mogwai-beads-db-change") {
                            label { "dir" }
                            let dir_input = input(
                                type = "text",
                                class = "form-control",
                                placeholder = "/path/to/.beads",
                            ) {}
                            {&change_btn}
                        }
                        div(class = "mogwai-beads-toolbar") {
                            {&refresh}
                            span(class = "mogwai-beads-status") { {&status} }
                        }
                        div(class = "mogwai-beads-list") {
                            {&list}
                        }
                    }
                    div(class = "mogwai-beads-right-col") {
                        {&detail}
                    }
                }
            }
        }

        Self {
            wrapper,
            title_bar,
            db_path_display,
            dir_input,
            change_btn,
            refresh,
            status,
            list,
            detail,
            issues: vec![],
            selected_index: None,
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
        self.issues = issues.to_vec();
        self.selected_index = None;
        self.detail.clear();
        self.set_status(&format!("{} issues", issues.len()));
    }

    async fn next_event(&self, backend: &impl Backend) -> AppEvent<V> {
        let recv_fut: std::pin::Pin<Box<dyn Future<Output = AppEvent<V>>>> =
            Box::pin(backend.recv().map(AppEvent::Message));
        let refresh_fut = self.refresh.step().map(|_| AppEvent::Refresh);
        let change_fut = self.change_btn.step().map(|_| AppEvent::ChangeDb);
        let close_fut = self.title_bar.step().map(|ev| match ev {
            TitleBarEvent::CloseClicked => AppEvent::Close,
        });
        let list_fut = self.list.step().map(AppEvent::ListClicked);

        recv_fut
            .or(refresh_fut)
            .or(change_fut)
            .or(close_fut)
            .or(list_fut)
            .await
    }

    /// The pull-based event loop. Await the next event from any source.
    pub async fn step(&mut self, backend: &impl Backend) {
        log::info!("First step through App");
        backend.send(MessageToBackend::Where).await;
        backend.send(MessageToBackend::List { status: None }).await;
        loop {
            let event = self.next_event(backend).await;
            log::trace!("event: {event:#?}");
            match event {
                AppEvent::Refresh => {
                    backend.send(MessageToBackend::List { status: None }).await;
                }
                AppEvent::ChangeDb => {
                    let path = self
                        .dir_input
                        .dyn_el(|el: &web_sys::HtmlInputElement| el.value())
                        .unwrap_or_default();
                    if !path.is_empty() {
                        backend.send(MessageToBackend::SetDb { path }).await;
                    }
                }
                AppEvent::Message(msg) => match msg {
                    MessageFromBackend::Where { path } => {
                        self.db_path_display.set_text(&path);
                    }
                    MessageFromBackend::Issues { issues } => self.replace_issues(&issues),
                    MessageFromBackend::Issue { issue } => {
                        self.detail.set_issue(&issue);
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
                },
                AppEvent::Close => todo!(),
                AppEvent::ListClicked(list_event) => {
                    if let Some(issue) = self.issues.get(list_event.index) {
                        if let Some(prev) = self.selected_index {
                            if let Some(item) = self.list.get_mut(prev) {
                                item.set_is_active(false);
                            }
                        }
                        if let Some(item) = self.list.get_mut(list_event.index) {
                            item.set_is_active(true);
                        }
                        self.selected_index = Some(list_event.index);
                        backend
                            .send(MessageToBackend::Show {
                                id: issue.id.clone(),
                            })
                            .await;
                    }
                }
            }
        }
    }
}
