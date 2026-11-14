//! Admission/ACK cases independent of layout; mounted lifetimes live in tests.rs.
use nsh_core::element::reactive::{Runtime, create_root};

use crate::nsh::window::session::hosts::{tests::*, *};

fn reactive(test: impl FnOnce()) {
    let runtime = Runtime::default();
    let _entered = runtime.enter();
    let (owner, ()) = create_root(test);
    owner.dispose();
}

#[test]
fn admission_is_bounded_without_evicting_unknown_or_pending_hosts() {
    reactive(|| {
        let state = ViewState::fixture_unavailable();
        let first = fixture_session(&state, LeafId(0));
        let mut last = first.id.key.clone();
        for index in 1..HOST_LIMIT {
            last.session = octarium_domain::SessionId::new(format!("retained-{index}"));
            state
                .model
                .update(|model| model.sessions.push(row(last.clone(), 1)));
            assert!(state.ensure_session_host(&last));
        }
        assert_eq!(state.session_hosts().len(), HOST_LIMIT);
        last.session = octarium_domain::SessionId::new("over-limit");
        state
            .model
            .update(|model| model.sessions.push(row(last.clone(), 1)));
        assert!(!state.ensure_session_host(&last));
        assert!(first.live());
        state.model.update(|model| {
            model.connected = false;
            model.sessions.clear();
        });
        state.collect_session_hosts();
        assert_eq!(
            state.session_hosts().len(),
            HOST_LIMIT,
            "absence is not authoritative closure"
        );
        assert!(first.live());
    });
}

#[test]
fn optional_incarnation_and_receipt_revision_are_not_conflated() {
    reactive(|| {
        let state = ViewState::fixture_unavailable();
        let known = fixture_session(&state, LeafId(0));
        state.model.update(|model| {
            let row = &mut model.sessions[0];
            row.revision += 1;
            row.generation = Some(8);
        });
        assert!(state.ensure_session_host(&known.id.key));
        assert_eq!(state.session_hosts().len(), 1);
        assert_eq!(state.selected_host().unwrap().id, known.id);
        let mut unknown = row(known.id.key.clone(), 1);
        unknown.key.session = octarium_domain::SessionId::new("unknown-incarnation");
        unknown.incarnation = None;
        state
            .model
            .update(|model| model.sessions.push(unknown.clone()));
        assert!(state.ensure_session_host(&unknown.key));
        let old = state
            .session_hosts()
            .into_iter()
            .find(|host| host.id.key == unknown.key)
            .unwrap();
        assert_eq!(old.id.incarnation, None);
        state.model.update(|model| {
            model
                .sessions
                .iter_mut()
                .find(|row| row.key == unknown.key)
                .unwrap()
                .incarnation = Some(7)
        });
        assert!(state.ensure_session_host(&unknown.key));
        assert!(old.retired.get());
        assert!(
            state
                .session_hosts()
                .iter()
                .any(|host| host.id.key == unknown.key && host.id.incarnation == Some(7))
        );
    });
}
