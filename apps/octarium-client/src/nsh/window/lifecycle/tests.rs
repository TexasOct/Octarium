use nsh_core::element::reactive::Runtime;
use octarium_api::{BackendId, WorkspaceKey};
use octarium_domain::{SessionId, workspace::WorkspaceId};
use octarium_ui_sessions::row::{RowRecord, SessionRow};

use super::*;

#[test]
fn accepted_publication_preserves_equality_and_settles_leaf_waits() {
    let runtime = Runtime::default();
    let _entered = runtime.enter();
    let (owner, state) = create_root(ViewState::fixture_unavailable);
    let leaf = state.for_leaf(0);
    let workspace = WorkspaceKey {
        backend: BackendId::parse("publication-test").unwrap(),
        workspace: WorkspaceId::parse("workspace").unwrap(),
    };
    let key = SessionKey {
        workspace: workspace.clone(),
        session: SessionId::new("session"),
    };
    let publications = Rc::new(Cell::new(0));
    let observed = publications.clone();
    let model = state.model;
    let (observer, ()) = create_root(move || {
        effect(move || {
            model.with(|_| ());
            observed.set(observed.get() + 1);
        });
    });
    let mut next = Model::connecting(1);
    next.selected = Some(workspace);
    next.sessions.push(SessionRow::from_record(RowRecord {
        reading_namespace: 0,
        key: key.clone(),
        title: "session".into(),
        state: octarium_domain::RuntimeState::Dormant,
        revision: 1,
        generation: None,
        incarnation: None,
        transcript: Default::default(),
        composer: Default::default(),
        completion: Default::default(),
        agent: Default::default(),
        session_settings: Default::default(),
        subagents: Default::default(),
        stop: Default::default(),
        queue: Default::default(),
        recovery_status: String::new(),
        permissions: vec![],
        permission_timeout: None,
        history_error: None,
    }));
    next.watermarks.agent = 5;
    next.creation_settled = 6;
    leaf.agent_awaiting.set(Some(5));
    leaf.session_awaiting.set(Some(6));
    batch(|| state.publish_accepted_model(next.clone()));
    assert_eq!(leaf.agent_awaiting.get(), None);
    assert_eq!(leaf.session_awaiting.get(), None);
    assert_eq!(publications.get(), 2);
    // Equal accepted frames still settle local waits but must not notify Model readers.
    leaf.agent_awaiting.set(Some(5));
    leaf.session_awaiting.set(Some(6));
    batch(|| state.publish_accepted_model(next.clone()));
    assert_eq!(leaf.agent_awaiting.get(), None);
    assert_eq!(leaf.session_awaiting.get(), None);
    assert_eq!(publications.get(), 2);
    // Creation follow-up must read the newly published row, not the previous model.
    next.created = Some((7, key.clone()));
    next.creation_settled = 7;
    leaf.session_awaiting.set(Some(7));
    batch(|| state.publish_accepted_model(next.clone()));
    assert_eq!(leaf.selected.get(), Some(key));
    assert_eq!(leaf.session_awaiting.get(), None);
    // Marked text defers selection reconciliation until composition releases it.
    next.sessions.clear();
    state.file_composing.set(true);
    batch(|| state.publish_accepted_model(next.clone()));
    assert!(leaf.selected.get().is_some());
    state.file_composing.set(false);
    batch(|| state.publish_accepted_model(next));
    assert_eq!(leaf.selected.get(), None);
    observer.dispose();
    owner.dispose();
}
