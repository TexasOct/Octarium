use std::path::PathBuf;

use super::{RuntimeState, SessionCatalog, SessionSummary};
use crate::session::identity::SessionId;

fn summary(id: &str, activity: u64) -> SessionSummary {
    SessionSummary {
        id: SessionId::new(id),
        session_file: None,
        workspace_root: PathBuf::from("/tmp"),
        name: Some(id.into()),
        first_message: None,
        name_display: None,
        last_activity: activity,
        runtime_state: RuntimeState::Dormant,
        unread_activity: false,
    }
}

#[test]
fn first_user_title_uses_normalized_content_and_explicit_fallback_eligibility() {
    use crate::session::message::{ContentBlock, MessageRole, NormalizedMessage};
    let mut message = NormalizedMessage::new(
        MessageRole::User,
        vec![ContentBlock::Text("  neutral title\n".into())],
        serde_json::json!({"speaker":"human","body":"not-a-pi-record"}),
    );
    assert_eq!(
        super::first_user_text(&message).as_deref(),
        Some("  neutral title\n")
    );
    assert_eq!(
        super::first_user_display_title(&message).as_deref(),
        Some("neutral title")
    );
    message.title_eligible = false;
    assert_eq!(
        super::first_user_text(&message),
        None,
        "summary fallback cannot win first-turn identity"
    );
    message.title_eligible = true;
    message.role = MessageRole::Assistant;
    assert_eq!(super::first_user_text(&message), None);
    message.role = MessageRole::User;
    message.blocks = vec![ContentBlock::Text("\t\n".into())];
    assert_eq!(
        super::first_user_display_title(&message).as_deref(),
        Some(""),
        "whitespace-only first turns remain qualifying"
    );
    message.blocks.clear();
    assert_eq!(super::first_user_text(&message), None);
}

#[test]
fn session_catalog_merges_new_sessions_at_top_and_preserves_saved_order() {
    let mut catalog = SessionCatalog::default();
    catalog.merge_discovered([summary("a", 1), summary("b", 2)]);
    assert_eq!(
        catalog.active_order,
        vec![SessionId::new("b"), SessionId::new("a")]
    );
    assert!(catalog.reorder(0, 1));
    catalog.merge_discovered([summary("a", 3), summary("b", 2), summary("c", 4)]);
    assert_eq!(
        catalog.active_order,
        vec![
            SessionId::new("c"),
            SessionId::new("a"),
            SessionId::new("b")
        ]
    );
}

#[test]
fn saved_order_survives_first_discovery_after_startup() {
    let mut catalog = SessionCatalog {
        active_order: vec![SessionId::new("a"), SessionId::new("b")],
        selected: Some(SessionId::new("a")),
        ..Default::default()
    };
    catalog.merge_discovered([summary("a", 1), summary("b", 20), summary("c", 30)]);
    assert_eq!(
        catalog.active_order,
        vec![
            SessionId::new("c"),
            SessionId::new("a"),
            SessionId::new("b")
        ]
    );
}

#[test]
fn archive_guard_and_restore_follow_runtime_state() {
    let mut catalog = SessionCatalog::default();
    let mut active = summary("a", 1);
    active.runtime_state = RuntimeState::Running;
    catalog.insert_new(active);
    assert!(catalog.archive(&SessionId::new("a"), 10).is_err());
    catalog
        .sessions
        .get_mut(&SessionId::new("a"))
        .unwrap()
        .runtime_state = RuntimeState::Idle;
    assert!(catalog.archive(&SessionId::new("a"), 10).is_ok());
    assert!(catalog.restore(&SessionId::new("a")));
    assert_eq!(catalog.active_order.first(), Some(&SessionId::new("a")));
}
