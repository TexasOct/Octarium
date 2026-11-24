use std::sync::Arc;

use octarium_api::{BackendId, SessionKey, WorkspaceKey};
use octarium_domain::{SessionId, workspace::WorkspaceId};

use super::SessionDirectory;

fn key(name: &str) -> SessionKey {
    SessionKey {
        workspace: WorkspaceKey {
            backend: BackendId::parse("backend").unwrap(),
            workspace: WorkspaceId::parse("workspace").unwrap(),
        },
        session: SessionId::new(name),
    }
}

#[test]
fn lane_identity_is_per_exact_session() {
    let directory = SessionDirectory::default();
    let a = directory.lane(key("a"));
    let again = directory.lane(key("a"));
    let b = directory.lane(key("b"));
    assert!(Arc::ptr_eq(&a, &again));
    assert!(!Arc::ptr_eq(&a, &b));
    assert!(directory.get(&key("a")).is_some());
    assert!(directory.get(&key("missing")).is_none());
}

#[test]
fn eviction_refuses_while_a_handle_is_alive() {
    let directory = SessionDirectory::default();
    let held = directory.lane(key("a"));
    assert!(!directory.evict_idle(&key("a")));
    // Refusal keeps the same allocation: a concurrent holder is not orphaned.
    assert!(Arc::ptr_eq(&held, &directory.lane(key("a"))));
    drop(held);
    assert!(directory.evict_idle(&key("a")));
    assert!(directory.get(&key("a")).is_none());
}

#[test]
fn eviction_of_an_absent_lane_reports_no_change() {
    let directory = SessionDirectory::default();
    assert!(!directory.evict_idle(&key("never-allocated")));
}
