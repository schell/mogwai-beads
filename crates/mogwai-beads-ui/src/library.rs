//! Component storybook for mogwai-beads-ui.
//!
//! Mirrors iti's library pattern: a left nav [`List`] of sandboxes and a right
//! [`RestartPanes`] that freshly recreates the selected sandbox so its state is
//! clean on every visit. Each sandbox drives the real [`App`] (or an
//! [`IssueRow`]) against a [`FakeBackend`] so the UI can be developed in the
//! browser without a running server.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use futures_lite::FutureExt;
use mogwai::future::MogwaiFutureExt;
use mogwai::prelude::*;
use mogwai_beads_wire::{IssueDto, MessageFromBackend, MessageToBackend};

use iti::components::list::{List, ListEvent};
use iti::components::pane::RestartPanes;
use iti::id::Id;
use wasm_bindgen::UnwrapThrowExt;

use crate::app::App;
use crate::backend::Backend;
use crate::issue_row::IssueRow;

/// In-memory [`Backend`] that synthesizes [`MessageFromBackend`] responses
/// from canned [`IssueDto`]s, so the gallery runs without a server.
///
/// `send` matches on the [`MessageToBackend`] and pushes the matching
/// synthetic [`MessageFromBackend`] onto an internal channel; `recv` pulls the
/// next one. The channel is unbounded so a `List` request immediately followed
/// by `recv` always resolves. Use [`inject`](Self::inject) to push an
/// arbitrary frame (e.g. a synthetic `Error`) out-of-band.
pub struct FakeBackend {
    canned: Vec<IssueDto>,
    tx: async_channel::Sender<MessageFromBackend>,
    rx: async_channel::Receiver<MessageFromBackend>,
    next_id: Arc<AtomicUsize>,
}

impl FakeBackend {
    /// Build a fake backend seeded with `canned` issues.
    pub fn new(canned: Vec<IssueDto>) -> Self {
        let (tx, rx) = async_channel::unbounded();
        Self {
            canned,
            tx,
            rx,
            next_id: Arc::new(AtomicUsize::new(0)),
        }
    }

    fn fresh_id(&self) -> String {
        let n = self.next_id.fetch_add(1, Ordering::Relaxed);
        format!("mb-fake-{n}")
    }

    /// Push an arbitrary [`MessageFromBackend`] onto the channel so the next
    /// `recv` returns it. Used by sandboxes to inject synthetic events (e.g.
    /// an `Error`) without sending a request first.
    pub fn inject(&self, msg: MessageFromBackend) {
        let _ = self.tx.try_send(msg);
    }
}

impl Backend for FakeBackend {
    async fn send(&self, msg: MessageToBackend) {
        let resp = match msg {
            MessageToBackend::List { .. } => MessageFromBackend::Issues {
                issues: self.canned.clone(),
            },
            MessageToBackend::Show { .. } => self
                .canned
                .first()
                .map(|i| MessageFromBackend::Issue { issue: i.clone() })
                .unwrap_or_else(|| MessageFromBackend::Error {
                    message: "no canned issues".to_string(),
                }),
            MessageToBackend::Create { .. } => MessageFromBackend::Created {
                id: self.fresh_id(),
            },
            MessageToBackend::Close { .. } => MessageFromBackend::Closed,
            MessageToBackend::Update { .. } => MessageFromBackend::Updated,
            MessageToBackend::Where => MessageFromBackend::Where {
                path: "/fake/.beads".to_string(),
            },
            MessageToBackend::SetDb { .. } => MessageFromBackend::Issues {
                issues: self.canned.clone(),
            },
        };
        let _ = self.tx.send(resp).await;
    }

    async fn recv(&self) -> MessageFromBackend {
        self.rx.recv().await.expect_throw("closed")
    }
}

/// Left-nav item: a clickable label.
#[derive(ViewChild)]
pub struct LibraryListItem<V: View> {
    #[child]
    label: V::Element,
}

impl<V: View> LibraryListItem<V> {
    pub fn new(title: impl AsRef<str>) -> Self {
        let text = V::Text::new(title);
        rsx! {
            let label = label(
                class = "stretched-link",
                style:cursor = "pointer"
            ) {
                {text}
            }
        }
        Self { label }
    }
}

/// The right-hand sandbox panes.
pub enum LibraryListPane<V: View> {
    Default(V::Element),
    App(AppSandbox<V>),
    IssueRow(IssueRowSandbox<V>),
    EmptyState(EmptyStateSandbox<V>),
}

impl<V: View> Default for LibraryListPane<V> {
    fn default() -> Self {
        rsx! {
            let html = p() { "Select a sandbox on the left" }
        }
        LibraryListPane::Default(html)
    }
}

impl<V: View> ViewChild<V> for LibraryListPane<V> {
    fn as_append_arg(
        &self,
    ) -> AppendArg<V, impl Iterator<Item = std::borrow::Cow<'_, <V as View>::Node>>> {
        match self {
            LibraryListPane::Default(el) => el.as_boxed_append_arg(),
            LibraryListPane::App(item) => item.as_boxed_append_arg(),
            LibraryListPane::IssueRow(item) => item.as_boxed_append_arg(),
            LibraryListPane::EmptyState(item) => item.as_boxed_append_arg(),
        }
    }
}

impl<V: View> StepMut for LibraryListPane<V> {
    type Output = ();
    async fn step_mut(&mut self) {
        match self {
            LibraryListPane::App(item) => item.step_mut().await,
            LibraryListPane::IssueRow(item) => item.step_mut().await,
            LibraryListPane::EmptyState(item) => item.step_mut().await,
            LibraryListPane::Default(_) => std::future::pending::<()>().await,
        }
    }
}

/// Sandbox running the full [`App`] against a [`FakeBackend`] seeded with ~5
/// canned issues.
#[derive(ViewChild)]
pub struct AppSandbox<V: View> {
    #[child]
    wrapper: V::Element,
    app: App<V>,
    fake: FakeBackend,
}

impl<V: View> Default for AppSandbox<V> {
    fn default() -> Self {
        let fake = FakeBackend::new(canned_issues());
        let app = App::default();
        rsx! {
            let wrapper = div(class = "mogwai-beads-sandbox") {
                {&app}
            }
        }
        Self { wrapper, app, fake }
    }
}

impl<V: View> StepMut for AppSandbox<V> {
    type Output = ();
    async fn step_mut(&mut self) {
        let _ = self
            .fake
            .send(MessageToBackend::List { status: None })
            .await;
        loop {
            self.app.step(&self.fake).await;
        }
    }
}

/// Sandbox exercising a single [`IssueRow`] in isolation with buttons to swap
/// the underlying [`IssueDto`] (change priority/status).
#[derive(ViewChild)]
pub struct IssueRowSandbox<V: View> {
    #[child]
    wrapper: V::Element,
    row: IssueRow<V>,
    swap_click: V::EventListener,
    close_click: V::EventListener,
    count: usize,
}

impl<V: View> Default for IssueRowSandbox<V> {
    fn default() -> Self {
        let row = IssueRow::new(&canned_issues()[0]);
        rsx! {
            let wrapper = fieldset() {
                legend() { "IssueRow (isolated)" }
                div(class = "mb-2") { {&row} }
                div(class = "btn-group") {
                    button(
                        type = "button",
                        class = "btn btn-sm btn-outline-primary",
                        on:click = swap_click,
                    ) { "Swap priority" }
                    button(
                        type = "button",
                        class = "btn btn-sm btn-outline-danger",
                        on:click = close_click,
                    ) { "Toggle closed" }
                }
            }
        }
        Self {
            wrapper,
            row,
            swap_click,
            close_click,
            count: 0,
        }
    }
}

impl<V: View> StepMut for IssueRowSandbox<V> {
    type Output = ();
    async fn step_mut(&mut self) {
        enum Act {
            Swap,
            Close,
        }
        let act = self
            .swap_click
            .next()
            .map(|_| Act::Swap)
            .or(self.close_click.next().map(|_| Act::Close))
            .await;
        let mut issue = canned_issues()[self.count % canned_issues().len()].clone();
        match act {
            Act::Swap => {
                self.count += 1;
                let next = canned_issues()[self.count % canned_issues().len()].clone();
                issue = next;
                self.row.update(&issue);
            }
            Act::Close => {
                issue.status = if issue.is_closed() {
                    "open".to_string()
                } else {
                    "closed".to_string()
                };
                self.row.update(&issue);
            }
        }
    }
}

/// Sandbox running [`App`] against a [`FakeBackend`] seeded with an empty list;
/// a button injects a [`MessageFromBackend::Error`] to exercise the error
/// status line.
#[derive(ViewChild)]
pub struct EmptyStateSandbox<V: View> {
    #[child]
    wrapper: V::Element,
    app: App<V>,
    fake: FakeBackend,
    inject_click: V::EventListener,
}

impl<V: View> Default for EmptyStateSandbox<V> {
    fn default() -> Self {
        let fake = FakeBackend::new(vec![]);
        let app = App::default();
        rsx! {
            let wrapper = div(class = "mogwai-beads-sandbox") {
                {&app}
                div(class = "mt-2") {
                    button(
                        type = "button",
                        class = "btn btn-sm btn-outline-warning",
                        on:click = inject_click,
                    ) { "Inject error" }
                }
            }
        }
        Self {
            wrapper,
            app,
            fake,
            inject_click,
        }
    }
}

impl<V: View> StepMut for EmptyStateSandbox<V> {
    type Output = ();
    async fn step_mut(&mut self) {
        enum Act {
            Tick,
            Inject,
        }
        let fake = &self.fake;
        let app = &mut self.app;
        let tick_fut = async {
            let _ = fake.send(MessageToBackend::List { status: None }).await;
            let _ = app.step(fake).await;
            Act::Tick
        };
        let inject_fut = self.inject_click.next().map(|_| Act::Inject);

        match tick_fut.or(inject_fut).await {
            Act::Inject => {
                self.fake.inject(MessageFromBackend::Error {
                    message: "injected by sandbox".to_string(),
                });
                let _ = self.app.step(&self.fake).await;
            }
            Act::Tick => {}
        }
    }
}

/// The component library gallery.
#[derive(ViewChild)]
pub struct Library<V: View> {
    #[child]
    pub main: V::Element,
    library_list: List<V, LibraryListItem<V>>,
    right_column: RestartPanes<V, LibraryListPane<V>>,
    right_column_pane_ids: Vec<Id<LibraryListPane<V>>>,
}

impl<V: View> Default for Library<V> {
    fn default() -> Self {
        rsx! {
            let right_column_wrapper = div(class = "col") {}
        }

        let right_column = RestartPanes::new(right_column_wrapper, LibraryListPane::default());

        rsx! {
            let main = main(class = "container-fluid mt-3") {
                div(class = "row") {
                    div(class = "col-auto") {
                        let library_list = {List::default()}
                    }
                    {&right_column}
                }
            }
        }

        let mut lib = Self {
            main,
            library_list,
            right_column,
            right_column_pane_ids: vec![],
        };

        lib.add_item("App + FakeBackend", || {
            LibraryListPane::App(Default::default())
        });
        lib.add_item("IssueRow (isolated)", || {
            LibraryListPane::IssueRow(Default::default())
        });
        lib.add_item("Empty state + error", || {
            LibraryListPane::EmptyState(Default::default())
        });

        lib
    }
}

impl<V: View> Library<V> {
    pub fn add_item(&mut self, name: &str, f: impl FnMut() -> LibraryListPane<V> + 'static) {
        let item = LibraryListItem::new(name);
        self.library_list.push(item);
        let id = self.right_column.add_pane(f);
        self.right_column_pane_ids.push(id);
    }

    pub fn deselect_all(&mut self) {
        for item in self.library_list.iter_mut() {
            item.set_is_active(false);
        }
    }

    pub fn select_item(&mut self, index: usize) {
        self.deselect_all();
        if let Some(item) = self.library_list.get_mut(index) {
            item.set_is_active(true);
            if let Some(id) = self.right_column_pane_ids.get(index) {
                let _ = self.right_column.select(id);
            }
        }
    }
}

impl<V: View> StepMut for Library<V> {
    type Output = ();
    async fn step_mut(&mut self) {
        let pane_fut = async {
            self.right_column.current_pane_mut().step_mut().await;
            None
        };
        let list_fut = async {
            let event = self.library_list.step().await;
            Some(event)
        };
        if let Some(ListEvent { index, event: _ }) = pane_fut.or(list_fut).await {
            log::info!("loading sandbox {index}");
            self.select_item(index);
        }
    }
}

fn canned_issues() -> Vec<IssueDto> {
    vec![
        IssueDto {
            id: "mb-1".to_string(),
            title: "Wire rename".to_string(),
            status: "open".to_string(),
            issue_type: "task".to_string(),
            priority: 2,
            description: "Rename Request/Response".to_string(),
        },
        IssueDto {
            id: "mb-2".to_string(),
            title: "Backend trait".to_string(),
            status: "open".to_string(),
            issue_type: "story".to_string(),
            priority: 1,
            description: "Inject Backend into App::step".to_string(),
        },
        IssueDto {
            id: "mb-3".to_string(),
            title: "Component gallery".to_string(),
            status: "in_progress".to_string(),
            issue_type: "story".to_string(),
            priority: 3,
            description: "iti-style library".to_string(),
        },
        IssueDto {
            id: "mb-4".to_string(),
            title: "IssueRow sandbox".to_string(),
            status: "open".to_string(),
            issue_type: "task".to_string(),
            priority: 4,
            description: "Isolated row swap".to_string(),
        },
        IssueDto {
            id: "mb-5".to_string(),
            title: "Empty state".to_string(),
            status: "closed".to_string(),
            issue_type: "task".to_string(),
            priority: 2,
            description: "Exercise error status line".to_string(),
        },
    ]
}

/// Main loop of the component gallery web app.
pub async fn main() {
    use mogwai::web::prelude::*;

    std::panic::set_hook(Box::new(console_error_panic_hook::hook));
    console_log::init_with_level(log::Level::Trace).ok();

    iti::assets::inject_color_tokens();
    iti::assets::embedded::inject_styles();

    log::info!("Starting up the mogwai-beads-ui gallery...");

    let mut lib = Library::<Web>::default();
    mogwai::web::body().append_child(&lib);

    loop {
        lib.step_mut().await;
    }
}
