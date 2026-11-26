#![cfg(unix)]
//! Read-only discovery and history over a real native transcript shape.
#[path = "support/fixture.rs"]
mod fixture;

use std::time::Duration;

use fixture::{Fixture, SESSION};
use octarium_agent_protocol::{
    AgentCatalog, AgentLaunchRequest, AgentRuntimeHost, HistoryAnchor, HistoryOpenLimits,
    HistoryPageLimits, NativeSessionRef, SessionIntent,
};
use octarium_claude::ClaudeCatalog;
use octarium_domain::SessionId;

#[test]
fn saved_sessions_are_scoped_to_the_recorded_workspace() {
    let fixture = Fixture::transcript("rich", "hello there");
    let catalog = ClaudeCatalog::new(fixture.config.clone());
    assert_eq!(
        catalog.storage_root(&fixture.workspace).expect("root"),
        fixture.workspace
    );
    let saved = catalog
        .saved_sessions(&fixture.workspace, &fixture.workspace)
        .expect("saved sessions");
    assert_eq!(saved.len(), 1);
    let session = &saved[0];
    assert_ne!(session.summary.id.0, SESSION);
    assert!(session.summary.id.0.len() >= 36);
    assert_eq!(
        session.summary.first_message.as_deref(),
        Some("hello there")
    );
    assert_eq!(
        session.summary.runtime_state,
        octarium_domain::RuntimeState::Dormant
    );
    assert!(session.summary.session_file.is_some());
    assert!(session.summary.last_activity > 0);
    assert!(session.binding.is_some());
    assert_eq!(
        catalog
            .saved_identity(session)
            .expect("identity")
            .session_id
            .0,
        session.summary.id.0
    );
}

#[test]
fn opening_a_saved_session_hydrates_the_native_transcript() {
    let fixture = Fixture::transcript("rich", "use a tool");
    let catalog = ClaudeCatalog::new(fixture.config.clone());
    let saved = catalog
        .saved_sessions(&fixture.workspace, &fixture.workspace)
        .expect("saved sessions")
        .remove(0);
    let opening = catalog
        .open_saved(&fixture.workspace, &saved.summary.id, &saved.native)
        .expect("opening");
    assert!(opening.history.batch.entries.len() >= 3);
    assert!(opening.history.batch.leaf_id.is_some());
    assert_eq!(
        opening.history.selection.model.map(|model| model.id),
        Some("claude-sonnet-4-5".to_owned())
    );
    assert!(!catalog.requires_runtime_history(&saved.summary.id));
    assert!(!catalog.supports_history_index());

    // A different local identity may not borrow this transcript.
    assert!(
        catalog
            .open_saved(
                &fixture.workspace,
                &SessionId::new("another-session"),
                &saved.native
            )
            .is_err()
    );
    assert!(
        catalog
            .open_saved(
                &fixture.workspace,
                &saved.summary.id,
                &NativeSessionRef::opaque("codex-app-server", "[]")
            )
            .is_err()
    );
}

#[test]
fn history_pages_walk_backwards_with_stable_continuations() {
    let fixture = Fixture::transcript("rich", "use a tool");
    let catalog = ClaudeCatalog::new(fixture.config.clone());
    let saved = catalog
        .saved_sessions(&fixture.workspace, &fixture.workspace)
        .expect("saved sessions")
        .remove(0);
    let identity = catalog.saved_identity(&saved).expect("identity");
    let mut pages = catalog
        .open_history_pages(
            &fixture.workspace,
            &identity,
            HistoryOpenLimits::new(64 * 1024).expect("open limits"),
        )
        .expect("page source");
    let limits = HistoryPageLimits::new(2)
        .expect("limits")
        .with_byte_budget(256 * 1024, 512 * 1024)
        .expect("budget");
    let first = pages.read(None, limits).expect("first page");
    assert_eq!(first.entries.len(), 2);
    assert!(first.source_bytes > 0);
    assert!(first.scanned_bytes > 0);
    let cursor = first.next_older.expect("older page");
    let second = pages.read(Some(&cursor), limits).expect("second page");
    assert!(!second.entries.is_empty());
    // Continuations belong to this opened view only.
    let other = catalog
        .open_history_pages(
            &fixture.workspace,
            &identity,
            HistoryOpenLimits::new(64 * 1024).expect("open limits"),
        )
        .expect("other source");
    assert!(
        catalog
            .open_history_pages(
                &fixture.workspace,
                &identity,
                HistoryOpenLimits::new(64 * 1024).expect("open limits")
            )
            .expect("third source")
            .read(Some(&cursor), limits)
            .is_err()
    );
    drop(other);
    let exact = pages.read_exact_history(None).expect("exact history");
    assert!(exact.entries.len() >= 3);
}

#[test]
fn captured_bytes_are_validated_by_their_own_identity() {
    let fixture = Fixture::transcript("rich", "hello");
    let catalog = ClaudeCatalog::new(fixture.config.clone());
    let saved = catalog
        .saved_sessions(&fixture.workspace, &fixture.workspace)
        .expect("saved sessions")
        .remove(0);
    let path = saved.summary.session_file.clone().expect("session file");
    let bytes = std::fs::read(&path).expect("transcript");
    let source = catalog.source_identity(&bytes).expect("source identity");
    assert_eq!(source.session.0, saved.summary.id.0);
    assert_eq!(source.format_version, Some(1));
    let captured = catalog
        .read_captured(&fixture.workspace, &saved.summary.id, &saved.native, &bytes)
        .expect("captured history");
    assert_eq!(captured.format_version, 1);
    assert!(captured.history.batch.entries.len() >= 2);
    assert!(
        captured
            .recorded_workspace
            .ends_with(fixture.workspace.file_name().expect("workspace name"))
    );
    assert!(
        catalog
            .native_ref(&fixture.workspace, &path)
            .is_some_and(|native| native == saved.native)
    );
}

#[test]
fn resume_locators_are_interpreted_without_launching() {
    let fixture = Fixture::new("rich");
    let catalog = ClaudeCatalog::new(fixture.config.clone());
    let locator = NativeSessionRef::opaque(
        "claude-code",
        serde_json::to_string(&(fixture.home.path().to_path_buf(), SESSION.to_owned()))
            .expect("locator"),
    );
    let request =
        AgentLaunchRequest::new(SessionId::new(SESSION), &fixture.workspace).resuming(locator);
    let source = catalog
        .execution_source(&request)
        .expect("execution source")
        .expect("resume source");
    assert!(matches!(
        source,
        octarium_agent_protocol::catalog::ExecutionSource::Opaque { ref namespace, .. }
            if namespace == "claude-code"
    ));
    let mismatch = AgentLaunchRequest::new(SessionId::new("other"), &fixture.workspace).resuming(
        NativeSessionRef::opaque(
            "claude-code",
            serde_json::to_string(&(fixture.home.path().to_path_buf(), SESSION.to_owned()))
                .expect("locator"),
        ),
    );
    assert!(catalog.execution_source(&mismatch).is_err());
    assert!(
        catalog
            .execution_source(&AgentLaunchRequest::new(
                SessionId::new(SESSION),
                &fixture.workspace
            ))
            .expect("fresh")
            .is_none()
    );
}

#[test]
fn the_offline_model_catalog_comes_from_one_bounded_handshake() {
    let fixture = Fixture::new("rich");
    let catalog = ClaudeCatalog::new(fixture.config.clone());
    let models = catalog
        .model_catalog(&fixture.workspace)
        .expect("model catalog");
    assert_eq!(models.models.len(), 2);
    assert_eq!(
        models.default.model.map(|model| model.id),
        Some("default".to_owned())
    );
    assert!(
        models
            .models
            .iter()
            .any(|model| model.id == "sonnet" && model.name == "Sonnet")
    );
}

#[test]
fn read_history_intent_is_available_through_the_live_host() {
    let fixture = Fixture::transcript("rich", "hello");
    let mut host = octarium_claude::ClaudeHost::new(fixture.config.clone());
    host.start(fixture.request()).expect("started");
    let receipt = host
        .send(
            &SessionId::new(SESSION),
            SessionIntent::ReadHistory {
                anchor: HistoryAnchor::After("missing".into()),
            },
        )
        .expect("history intent accepted");
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    let mut failed = false;
    while std::time::Instant::now() < deadline {
        for envelope in host.poll() {
            if let octarium_agent_protocol::AgentEvent::Response(response) = envelope.kind
                && response.id.as_deref() == Some(receipt.as_str())
            {
                failed = !response.success;
            }
        }
        if failed {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(
        failed,
        "an absent anchor must not be reported as empty history"
    );
}
