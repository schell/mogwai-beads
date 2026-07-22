//! A single beads issue rendered as a list row.

use mogwai::prelude::*;
use mogwai_beads_wire::IssueDto;

/// A single row in the issue list. Implements [`ViewChild`] so it can be pushed
/// into an [`iti::components::list::List`].
#[derive(ViewChild)]
pub struct IssueRow<V: View> {
    #[child]
    li: V::Element,
    id: V::Text,
    title: V::Text,
    priority: V::Text,
}

impl<V: View> IssueRow<V> {
    pub fn new(issue: &IssueDto) -> Self {
        let id_text = V::Text::new(format!("[{}] ", issue.id));
        let title_text = V::Text::new(&issue.title);
        let priority_text = V::Text::new(format!(" (P{})", issue.priority));

        rsx! {
            let li = div(class = "issue-row") {
                strong() { {&id_text} }
                span() { {&title_text} }
                span(class = "issue-priority") { {&priority_text} }
            }
        }

        Self {
            li,
            id: id_text,
            title: title_text,
            priority: priority_text,
        }
    }

    /// Replace the row's contents with an updated issue.
    pub fn update(&mut self, issue: &IssueDto) {
        self.id.set_text(format!("[{}] ", issue.id));
        self.title.set_text(&issue.title);
        self.priority.set_text(format!(" (P{})", issue.priority));
    }
}