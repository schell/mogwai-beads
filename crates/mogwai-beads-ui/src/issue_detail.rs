use mogwai::prelude::*;
use mogwai_beads_wire::IssueDto;

#[derive(ViewChild)]
pub struct IssueDetail<V: View> {
    #[child]
    wrapper: V::Element,
    id: V::Text,
    title: V::Text,
    status: V::Text,
    issue_type: V::Text,
    priority: V::Text,
    description: V::Text,
    has_issue: Proxy<bool>,
}

impl<V: View> Default for IssueDetail<V> {
    fn default() -> Self {
        let id = V::Text::new("");
        let title = V::Text::new("");
        let status = V::Text::new("");
        let issue_type = V::Text::new("");
        let priority = V::Text::new("");
        let description = V::Text::new("");
        let mut has_issue = Proxy::new(false);

        rsx! {
            let wrapper = div(class = "issue-detail") {
                p(
                    class = "issue-detail-placeholder",
                    style:display = has_issue(v => if *v { "none" } else { "block" }),
                ) {
                    "Select an issue to view details"
                }
                div(
                    class = "issue-detail-fields",
                    style:display = has_issue(v => if *v { "block" } else { "none" }),
                ) {
                    div(class = "issue-detail-field") {
                        strong { "ID: " }
                        span { {&id} }
                    }
                    div(class = "issue-detail-field") {
                        strong { "Title: " }
                        span { {&title} }
                    }
                    div(class = "issue-detail-field") {
                        strong { "Status: " }
                        span { {&status} }
                    }
                    div(class = "issue-detail-field") {
                        strong { "Type: " }
                        span { {&issue_type} }
                    }
                    div(class = "issue-detail-field") {
                        strong { "Priority: " }
                        span { {&priority} }
                    }
                    div(class = "issue-detail-field") {
                        strong { "Description: " }
                        p { {&description} }
                    }
                }
            }
        }

        Self {
            wrapper,
            id,
            title,
            status,
            issue_type,
            priority,
            description,
            has_issue,
        }
    }
}

impl<V: View> IssueDetail<V> {
    pub fn set_issue(&mut self, issue: &IssueDto) {
        self.has_issue.set(true);
        self.id.set_text(&issue.id);
        self.title.set_text(&issue.title);
        self.status.set_text(&issue.status);
        self.issue_type.set_text(&issue.issue_type);
        self.priority.set_text(&format!("P{}", issue.priority));
        self.description.set_text(&issue.description);
    }

    pub fn clear(&mut self) {
        self.has_issue.set(false);
    }
}
