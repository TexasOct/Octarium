use super::catalog::{RuntimeState, SessionCatalog, SessionSummary};
use super::identity::SessionId;
use std::path::PathBuf;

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

#[test]
fn provisional_session_ids_do_not_collide_during_rapid_creation() {
    let mut ids = std::collections::HashSet::new();
    for _ in 0..10_000 {
        assert!(ids.insert(SessionId::new_provisional()));
    }
}
