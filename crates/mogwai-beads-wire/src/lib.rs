//! Wire protocol types shared between the `mogwai-beads` server and UI.
//!
//! These types flow over the WebSocket connection in both directions as JSON
//! frames. They are deliberately free of platform-specific dependencies so the
//! crate compiles for both the host (server) and `wasm32-unknown-unknown` (UI).

#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};

/// A message sent from the UI to the backend (server).
///
/// Each variant maps to one `bd` CLI invocation.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MessageToBackend {
    /// `bd list --status open --json`
    List {
        /// Filter by status. Empty/None means all open issues. Passes through
        /// to `bd list --status <value>` when non-empty.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        status: Option<String>,
    },
    /// `bd show <id> --json`
    Show { id: String },
    /// `bd create "<title>" -d "<description>" -t <issue_type> -p <priority>`
    Create {
        title: String,
        description: String,
        issue_type: String,
        priority: u8,
    },
    /// `bd close <id> -r "<reason>"`
    Close { id: String, reason: String },
    /// `bd update <id> --status <status>`
    Update { id: String, status: String },
    /// Switch the database path and re-list.
    SetDb { path: String },
    /// `bd where --json`: query the current database path.
    Where,
}

/// A message sent from the backend (server) to the UI.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MessageFromBackend {
    /// Successful `List`: the current set of issues.
    Issues { issues: Vec<IssueDto> },
    /// Successful `Show`: a single issue.
    Issue { issue: IssueDto },
    /// Successful `Create`: the new issue id.
    Created { id: String },
    /// Successful `Close`.
    Closed,
    /// Successful `Update`.
    Updated,
    /// The backend failed to fulfill the request. `message` is a human-readable
    /// string suitable for display in the UI.
    Error { message: String },
    /// Response to `Where`: the current database path.
    Where { path: String },
}

/// A lightweight view of a beads issue.
///
/// Mirrors a subset of the JSON emitted by `bd list --json` / `bd show <id>
/// --json`. Fields that the UI does not yet need are intentionally omitted;
/// `serde` ignores unknown keys when deserializing, so adding fields on the
/// server side later won't break older UIs.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct IssueDto {
    pub id: String,
    pub title: String,
    pub status: String,
    pub issue_type: String,
    pub priority: u8,
    #[serde(default)]
    pub description: String,
}

impl IssueDto {
    /// Returns `true` when the issue is in a state the UI should render as
    /// "done" (closed). Matches `bd`'s `closed` status.
    pub fn is_closed(&self) -> bool {
        self.status == "closed"
    }
}

/// The default port the `mogwai-beads` bin listens on.
pub const DEFAULT_ADDR: &str = "127.0.0.1:8080";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_round_trips_with_snake_case_tag() {
        let req = MessageToBackend::Show {
            id: "schell-abc".to_string(),
        };
        let json = serde_json::to_string(&req).unwrap();
        assert_eq!(json, r#"{"type":"show","id":"schell-abc"}"#);
        let back: MessageToBackend = serde_json::from_str(&json).unwrap();
        assert_eq!(req, back);
    }

    #[test]
    fn response_error_round_trips() {
        let resp = MessageFromBackend::Error {
            message: "bd not found".to_string(),
        };
        let json = serde_json::to_string(&resp).unwrap();
        assert_eq!(json, r#"{"type":"error","message":"bd not found"}"#);
        let back: MessageFromBackend = serde_json::from_str(&json).unwrap();
        assert_eq!(resp, back);
    }

    #[test]
    fn issue_dto_ignores_unknown_fields() {
        let json = r#"{
            "id": "schell-1",
            "title": "t",
            "status": "open",
            "issue_type": "task",
            "priority": 2,
            "description": "d",
            "owner": "me",
            "created_at": "2026-01-01T00:00:00Z"
        }"#;
        let dto: IssueDto = serde_json::from_str(json).unwrap();
        assert_eq!(dto.id, "schell-1");
        assert!(!dto.is_closed());
    }

    #[test]
    fn set_db_round_trips() {
        let req = MessageToBackend::SetDb {
            path: "/home/user/.beads".to_string(),
        };
        let json = serde_json::to_string(&req).unwrap();
        assert_eq!(
            json,
            r#"{"type":"set_db","path":"/home/user/.beads"}"#
        );
        let back: MessageToBackend = serde_json::from_str(&json).unwrap();
        assert_eq!(req, back);
    }

    #[test]
    fn where_round_trips() {
        let req = MessageToBackend::Where;
        let json = serde_json::to_string(&req).unwrap();
        assert_eq!(json, r#"{"type":"where"}"#);
        let back: MessageToBackend = serde_json::from_str(&json).unwrap();
        assert_eq!(req, back);

        let resp = MessageFromBackend::Where {
            path: "/home/user/.beads".to_string(),
        };
        let json = serde_json::to_string(&resp).unwrap();
        assert_eq!(
            json,
            r#"{"type":"where","path":"/home/user/.beads"}"#
        );
        let back: MessageFromBackend = serde_json::from_str(&json).unwrap();
        assert_eq!(resp, back);
    }

    #[test]
    fn list_request_with_no_status_omits_field() {
        let req = MessageToBackend::List { status: None };
        let json = serde_json::to_string(&req).unwrap();
        assert_eq!(json, r#"{"type":"list"}"#);
    }
}
