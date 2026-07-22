//! Subprocess bridge to the `bd` CLI.
//!
//! Every [`mogwai_beads_wire::MessageToBackend`] maps to one `bd` invocation. The CLI
//! writes JSON to stdout and a `warning: beads.role not configured` line to
//! stderr (plus other logs), so we parse stdout only and capture stderr to
//! keep logs tidy. One process per command keeps the model stateless and
//! matches the single-operator usage of mogwai-beads.

use std::process::Stdio;

use mogwai_beads_wire::IssueDto;
use serde_json::Value;
use snafu::{whatever, OptionExt, ResultExt, Whatever};
use tokio::process::Command;
use tracing::debug;

/// Runs `bd <args>` and returns the parsed stdout JSON.
///
/// `bd` is resolved from `PATH`. On any non-zero exit or parse failure a
/// [`Whatever`] error is returned carrying the trimmed stderr tail so the UI
/// gets an actionable message.
///
/// When `db` is `Some`, `--db <path>` is prepended to the args so the
/// subprocess resolves the user's database regardless of the server's working
/// directory. When `db` is `None` the inherited environment is used unchanged.
pub async fn bd_json(args: &[&str], db: Option<&std::path::Path>) -> Result<Value, Whatever> {
    let mut cmd = Command::new("bd");
    if let Some(db) = db {
        cmd.args(["--db", db.to_str().unwrap_or_default()]);
    }
    cmd.args(args);
    let output = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .await
        .whatever_context("failed to spawn `bd` (is it on PATH?)")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        whatever!(
            "bd exited with {}: {}",
            output.status,
            stderr.trim_end(),
        );
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    debug!(stdout = %stdout.trim_end(), "bd stdout");
    serde_json::from_str(stdout.as_ref()).whatever_context("bd stdout was not valid JSON")
}

/// `bd list --json`. Returns a vector; an empty `bd` response yields `[]`.
pub async fn list(
    status: Option<&str>,
    db: Option<&std::path::Path>,
) -> Result<Vec<IssueDto>, Whatever> {
    let mut args = vec!["list", "--json"];
    let status_val;
    if let Some(s) = status.filter(|s| !s.is_empty()) {
        status_val = format!("--status={s}");
        args.push(&status_val);
    }
    let value = bd_json(&args, db).await?;
    let issues: Vec<IssueDto> =
        serde_json::from_value(value).whatever_context("bd list payload did not match IssueDto")?;
    Ok(issues)
}

/// `bd show <id> --json`. The CLI returns an array (like `list`) containing a
/// single issue; we extract that element.
pub async fn show(id: &str, db: Option<&std::path::Path>) -> Result<IssueDto, Whatever> {
    let value = bd_json(&["show", id, "--json"], db).await?;
    let mut issues: Vec<IssueDto> =
        serde_json::from_value(value).whatever_context("bd show payload did not match IssueDto")?;
    issues
        .pop()
        .whatever_context("bd show returned an empty array")
}

/// `bd create "<title>" -d "<description>" -t <type> -p <priority> --json`.
/// Returns the new issue id.
pub async fn create(
    title: &str,
    description: &str,
    issue_type: &str,
    priority: u8,
    db: Option<&std::path::Path>,
) -> Result<String, Whatever> {
    let priority_str = priority.to_string();
    let args = &[
        "create",
        title,
        "-d",
        description,
        "-t",
        issue_type,
        "-p",
        priority_str.as_str(),
        "--json",
    ];
    let value = bd_json(args, db).await?;
    let id = value
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    if id.is_empty() {
        whatever!("bd create returned an empty id");
    }
    Ok(id)
}

/// `bd close <id> -r "<reason>" --json`.
pub async fn close(id: &str, reason: &str, db: Option<&std::path::Path>) -> Result<(), Whatever> {
    bd_json(&["close", id, "-r", reason, "--json"], db).await?;
    Ok(())
}

/// `bd update <id> --status <status> --json`.
pub async fn update_status(
    id: &str,
    status: &str,
    db: Option<&std::path::Path>,
) -> Result<(), Whatever> {
    let status_arg = format!("--status={status}");
    bd_json(&["update", id, status_arg.as_str(), "--json"], db).await?;
    Ok(())
}

/// `bd where --json`: resolve the database path the `bd` CLI would use.
pub async fn where_db() -> Result<std::path::PathBuf, Whatever> {
    let value = bd_json(&["where", "--json"], None).await?;
    let path = value
        .get("database_path")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    if path.is_empty() {
        whatever!("bd where returned empty database_path");
    }
    Ok(std::path::PathBuf::from(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Skip these in CI without `bd` available; the integration test
    /// (`tests/integration.rs`) covers the live path.
    #[tokio::test]
    #[ignore = "requires bd on PATH; run with --ignored"]
    async fn live_list_returns_issues() {
        let db = where_db().await.ok();
        let issues = list(None, db.as_deref()).await.unwrap();
        for i in &issues {
            assert!(!i.id.is_empty());
            assert!(!i.title.is_empty());
        }
    }
}