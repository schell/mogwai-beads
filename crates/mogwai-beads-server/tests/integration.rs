//! Integration tests that exercise the live `bd` CLI through the server's
//! `bd` module. These are ignored by default because they require `bd` on
//! PATH and mutate the user's beads database; run with `cargo test -- --ignored`.

use mogwai_beads_server::bd;
use mogwai_beads_wire::IssueDto;

fn init_tracing() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .try_init();
}

async fn db() -> std::path::PathBuf {
    bd::where_db().await.unwrap()
}

#[tokio::test]
#[ignore = "requires bd on PATH; mutates project DB"]
async fn list_returns_issues() {
    init_tracing();
    let db = db().await;
    let issues = bd::list(None, Some(&db)).await.unwrap();
    for i in &issues {
        assert!(!i.id.is_empty());
        assert!(!i.title.is_empty());
    }
}

#[tokio::test]
#[ignore = "requires bd on PATH; mutates project DB"]
async fn create_show_close_roundtrip() {
    init_tracing();
    let db = db().await;
    let id = bd::create(
        "mb-inttest",
        "integration test issue; will be closed",
        "task",
        3,
        Some(&db),
    )
    .await
    .unwrap();
    assert!(id.starts_with("schell-") || id.starts_with("mb-"));

    let issue: IssueDto = bd::show(&id, Some(&db)).await.unwrap();
    assert_eq!(issue.id, id);
    assert_eq!(issue.title, "mb-inttest");

    bd::close(&id, "integration test cleanup", Some(&db))
        .await
        .unwrap();
}