use nsh_core::element::reactive::{Runtime, create_root};
use octarium_api::{BackendId, SessionKey, WorkspaceKey};
use octarium_domain::{SessionId, workspace::WorkspaceId};

use super::*;
use crate::nsh::window::{
    ViewState,
    session::hosts::tests::{fixture_session, row},
};

fn key(name: &str) -> SessionKey {
    SessionKey {
        workspace: WorkspaceKey {
            backend: BackendId::parse("host-model").unwrap(),
            workspace: WorkspaceId::parse("workspace").unwrap(),
        },
        session: SessionId::new(name),
    }
}

#[test]
fn projection_keeps_only_exact_host_and_composer_authority() {
    let key = key("kept");
    let id = HostId {
        key: key.clone(),
        incarnation: Some(1),
    };
    let mut published = Model::connecting(41);
    published.connected = true;
    published.selected = Some(key.workspace.clone());
    published.service = Some(ServiceId {
        backend: key.workspace.backend.clone(),
        epoch: 7,
    });
    published.watermarks.permission = 29;
    published.error = Some("published refusal".into());
    published.sessions.push(row(key.clone(), 1));
    published.sessions[0].composer.text = "kept draft".into();
    published.sessions.push(row(key.clone(), 2));
    for index in 0..64 {
        let mut unrelated = key.clone();
        unrelated.session = SessionId::new(format!("other-{index}"));
        published.sessions.push(row(unrelated, 1));
    }
    let projected = HostModel::project(&published, &id, false);
    assert_eq!(projected.sessions.len(), 1);
    assert_eq!(projected.sessions[0].key, key);
    assert_eq!(projected.sessions[0].incarnation, Some(1));
    assert_eq!(projected.sessions[0].composer.text, "kept draft");
    assert_eq!(projected.request(), published.request);
    assert_eq!(projected.connected(), published.connected);
    assert_eq!(projected.workspace(), published.selected.as_ref());
    assert_eq!(projected.service(), published.service.as_ref());
    assert_eq!(projected.permission_submission(), 29);
    assert_eq!(projected.error(), Some("published refusal"));

    // The retained value owns its row, but no unrelated model payload.
    published.sessions[0].composer.text = "later draft".into();
    assert_eq!(projected.sessions[0].composer.text, "kept draft");
    assert!(
        HostModel::project(&published, &id, true)
            .sessions
            .is_empty()
    );
    published.selected = None;
    assert!(
        HostModel::project(&published, &id, false)
            .sessions
            .is_empty()
    );
    published.selected = Some(key.workspace.clone());
    published.sessions[0].incarnation = Some(3);
    assert!(
        HostModel::project(&published, &id, false)
            .sessions
            .is_empty()
    );
}

#[test]
fn retained_projection_tracks_publication_retirement_and_error_bridge() {
    let runtime = Runtime::default();
    let _entered = runtime.enter();
    let (owner, state) = create_root(ViewState::fixture_unavailable);
    let host = fixture_session(&state, super::super::LeafId(0));
    state.model.update(|model| {
        model.request = 53;
        model.watermarks.permission = 31;
        model.service.as_mut().unwrap().epoch = 9;
        model.sessions[0].revision = 12;
        model.sessions[0].composer.text = "new draft".into();
    });
    host.model.with(|model| {
        assert_eq!(model.request(), 53);
        assert_eq!(model.permission_submission(), 31);
        assert_eq!(model.service().unwrap().epoch, 9);
        assert_eq!(model.sessions.len(), 1);
        assert_eq!(model.sessions[0].revision, 12);
        assert_eq!(model.sessions[0].composer.text, "new draft");
    });
    host.model
        .update(|model| model.set_error("local refusal".into()));
    assert_eq!(
        state.model.with(|model| model.error.clone()).as_deref(),
        Some("local refusal")
    );

    // Empty publications must not unsubscribe the retirement dependency.
    let saved = state.model.with(|model| model.sessions[0].clone());
    state.model.update(|model| model.sessions.clear());
    assert!(host.model.with(|model| model.sessions.is_empty()));
    host.retired.set(true);
    state.model.update(|model| model.sessions.push(saved));
    assert!(host.model.with(|model| model.sessions.is_empty()));
    assert!(host.composer.current().get().is_none());
    // Native revocation still requires its original binding/readback protocol;
    // projecting an empty row is not proof that the editor adopted it.
    owner.dispose();
}
