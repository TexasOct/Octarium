//! Accepted-publication regressions: never reselect/ensure after publication.
use nsh_core::element::reactive::{Runtime, create_root};

use crate::nsh::{
    ui::dock::{pane::PaneItem, tree::Axis},
    window::session::hosts::{tests::*, *},
};

#[test]
fn same_host_publication_refreshes_exact_close_identity_without_reopening() {
    use crate::nsh::ui::dock::pane::Pane;

    for (generation, revision) in [(Some(1), 11), (Some(2), 12), (None, 13)] {
        reactive(|state| {
            let old = fixture_session(&state, LeafId(0));
            let tree = state.topology.get();
            let selected = state.selected.get();
            let old_resource = state
                .placements
                .with(|p| p.resources.keys().next().unwrap().clone());
            let mut next = state.model.get_untracked();
            next.sessions[0].generation = generation;
            next.sessions[0].revision = revision;
            state.publish_accepted_model(next);
            let mut expected = old_resource.clone();
            if let ResourceIdentity::Session {
                generation: known_generation,
                revision: known_revision,
                ..
            } = &mut expected.identity
            {
                *known_generation = generation;
                *known_revision = revision;
            }
            assert_eq!(
                state
                    .placements
                    .with(|p| p.resources.get(&expected).copied()),
                Some(LeafId(0)),
                "accepted same-host publication must refresh the exact resource identity"
            );
            assert!(
                state
                    .placements
                    .with(|p| !p.resources.contains_key(&old_resource))
            );
            assert_eq!(state.topology.get(), tree);
            assert_eq!(state.selected.get(), selected);
            assert_eq!(state.selected_host().unwrap().id, old.id);
            assert_eq!(
                state.session_hosts().len(),
                1,
                "an observation refresh cannot remount the native host"
            );
            Pane::new(&state).close(&PaneItem::Session(old.id.key));
            let queue = state.closes.get();
            assert_eq!(
                queue.requests.len(),
                1,
                "fresh publication must admit the ordinary close confirmation"
            );
            assert_eq!(
                queue.requests[0].phase,
                crate::nsh::ui::dock::closing::ClosePhase::Confirming
            );
            assert_eq!(queue.requests[0].capture.resources[0].1, expected.identity);
        });
    }
}

#[test]
fn same_host_observation_refresh_preserves_every_original_close_capture() {
    use crate::nsh::ui::dock::{closing::ClosePhase, pane::Pane};

    for phase in [
        ClosePhase::Confirming,
        ClosePhase::Pending,
        ClosePhase::Unknown("original outcome unknown".into()),
        ClosePhase::Failed("original failure".into()),
    ] {
        reactive(|state| {
            let old = fixture_session(&state, LeafId(0));
            Pane::new(&state).close(&PaneItem::Session(old.id.key.clone()));
            state.closes.update(|q| q.requests[0].phase = phase);
            let captured = state.closes.get();
            let placed = state.placements.get();
            let mut next = state.model.get_untracked();
            next.sessions[0].revision = 11;
            state.publish_accepted_model(next);
            assert!(
                state.closes.get() == captured,
                "publication must not rewrite the original close authority"
            );
            assert!(
                state.placements.get() == placed,
                "capture reservations fence observational refresh too"
            );
            let request = captured.requests[0].clone();
            if matches!(request.phase, ClosePhase::Pending | ClosePhase::Unknown(_)) {
                state.closes.update(|q| {
                    assert!(q.fail(
                        request.id,
                        &request.capture,
                        "definitive original failure".into(),
                        false
                    ))
                });
            }
            Pane::new(&state).cancel_close(request.id);
            state.poll_connection();
            Pane::new(&state).close(&PaneItem::Session(old.id.key));
            let next = state.closes.get();
            assert_eq!(
                next.requests.len(),
                1,
                "releasing the old capture permits a freshly observed confirmation"
            );
            assert!(matches!(
                next.requests[0].capture.resources[0].1,
                ResourceIdentity::Session { revision: 11, .. }
            ));
        });
    }
}

#[test]
fn accepted_publication_capacity_waits_without_eviction_and_existing_host_wins() {
    use octarium_i18n::message::MessageId;
    reactive(|mut state| {
        state.port = Some(Rc::new(Mailbox::default()));
        let old = fixture_session(&state, LeafId(0));
        let mut spare = None;
        for index in 1..HOST_LIMIT {
            let mut key = old.id.key.clone();
            key.session = octarium_domain::SessionId::new(format!("capacity-{index}"));
            state
                .model
                .update(|model| model.sessions.push(row(key.clone(), 1)));
            assert!(state.ensure_session_host(&key));
            spare = Some(key);
        }
        let before = state.placements.get();
        let mut next = state.model.get_untracked();
        next.sessions[0] = row(old.id.key.clone(), 8);
        state.publish_accepted_model(next);
        assert_eq!(
            state.session_transition(),
            Some(MessageId::SessionPreparingCapacity)
        );
        assert!(state.selected_host().is_none());
        assert!(state.placements.get() == before);
        assert_eq!(state.session_hosts().len(), HOST_LIMIT);
        assert!(old.live());
        assert!(state.host_leaf(&old.id).is_none());
        let spare = spare.unwrap();
        let settled = state
            .session_hosts()
            .into_iter()
            .find(|h| h.id.key == spare)
            .unwrap();
        adopt(&settled);
        state.close_session_host(&spare, Some(1));
        let mut next = state.model.get_untracked();
        next.sessions.retain(|row| row.key != spare);
        state.publish_accepted_model(next);
        adopt(&settled); // release only through the exact native revocation protocol
        assert!(settled.model.with(|m| m.sessions.is_empty()));
        assert!(!settled.composer.editor_request().editable);
        assert!(
            !settled.composer.retention_pending(),
            "settled spare: {:?}, failure {:?}",
            settled.composer.editor_proposal(),
            settled.composer.editor_failure()
        );
        state.poll_connection(); // settled teardown can free the slot this frame
        state.poll_connection(); // the next normal frame admits the replacement
        let replacement = state
            .selected_host()
            .expect("settled capacity release retries automatically");
        assert_eq!(replacement.id.incarnation, Some(8));
        assert!(state.session_hosts().len() <= HOST_LIMIT);

        // A parked existing exact host is admissible even at the hard bound.
        state.placements.set(before);
        let key = old.id.key.clone();
        while state.session_hosts().len() < HOST_LIMIT {
            let mut added = key.clone();
            added.session =
                octarium_domain::SessionId::new(format!("refill-{}", state.session_hosts().len()));
            state
                .model
                .update(|model| model.sessions.push(row(added.clone(), 1)));
            assert!(state.ensure_session_host(&added));
        }
        state.poll_connection();
        assert_eq!(state.selected_host().unwrap().id, replacement.id);
        assert_eq!(state.session_hosts().len(), HOST_LIMIT);
    });
}

fn reactive(test: impl FnOnce(ViewState)) {
    let runtime = Runtime::default();
    let _entered = runtime.enter();
    let (owner, state) = create_root(ViewState::fixture_unavailable);
    // Accepted publications run after construction, not inside create_root's
    // initial batch. The real poll is independently batched by its caller.
    test(state);
    owner.dispose();
}

#[test]
fn accepted_publication_replaces_selected_incarnation_without_reopening() {
    reactive(|state| {
        let initial = fixture_session(&state, LeafId(0));
        state.topology.update(|tree| {
            tree.split(LeafId(0), Axis::Horizontal);
        });
        state.append_leaf(LeafId(1));
        let key = initial.id.key.clone();
        // Establish a normally admitted cold row, then use ONLY production publication.
        state
            .model
            .update(|model| model.sessions[0].incarnation = None);
        let old_placement = state
            .placements
            .with(|p| p.resources.keys().next().unwrap().clone());
        state
            .placements
            .update(|p| p.place_resource(old_placement, LeafId(1)));
        let owner = state.for_leaf(1);
        owner.select_session(key.clone());
        let cold = owner.selected_host().unwrap();
        assert_eq!(cold.id.incarnation, None);
        let active = state.topology.with(|tree| tree.active);
        let revision = owner.selection_revision.get();
        let tabs = state.placements.with(|p| p.destinations.clone());
        for incarnation in [7, 8] {
            let mut next = state.model.get_untracked();
            next.sessions[0] = row(key.clone(), incarnation);
            batch(|| state.publish_accepted_model(next));
            let host = owner
                .selected_host()
                .expect("accepted publication must admit current host");
            assert_eq!(host.id.incarnation, Some(incarnation));
            assert_eq!(state.host_leaf(&host.id), Some(LeafId(1)));
            assert!(
                state.selected_host().is_none(),
                "the non-owner cannot render the new host"
            );
            let exact = ResourcePlacementId {
                workspace: key.workspace.clone(),
                identity: ResourceIdentity::Session {
                    key: key.clone(),
                    authority_request: state.model.with(|model| model.request),
                    service: state.model.with(|model| model.service.clone()),
                    incarnation: Some(incarnation),
                    generation: Some(1),
                    revision: 1,
                },
            };
            assert_eq!(
                state.placements.with(|p| p.resources.get(&exact).copied()),
                Some(LeafId(1))
            );
            assert_eq!(state.placements.with(|p| p.resources.iter().filter(|(r, _)| matches!(&r.identity, ResourceIdentity::Session { key: k, .. } if k == &key)).count()), 1);
            assert_eq!(state.topology.with(|tree| tree.active), active);
            assert_eq!(owner.selection_revision.get(), revision);
            assert!(state.placements.with(|p| p.destinations == tabs));
            assert!(state.placements.with(|p| {
                p.destinations[&(key.workspace.clone(), LeafId(1))]
                    .items
                    .contains(&PaneItem::Session(key.clone()))
            }));
        }
    });
}

#[test]
fn accepted_publication_defers_every_close_phase_and_recovers_on_poll() {
    use octarium_i18n::message::MessageId;

    use crate::nsh::ui::dock::{closing::ClosePhase, pane::Pane};
    for phase in [
        ClosePhase::Confirming,
        ClosePhase::Pending,
        ClosePhase::Unknown("original outcome unknown".into()),
        ClosePhase::Failed("original failure".into()),
    ] {
        reactive(|state| {
            let old = fixture_session(&state, LeafId(0));
            Pane::new(&state).close(&PaneItem::Session(old.id.key.clone()));
            assert_eq!(state.closes.with(|q| q.requests.len()), 1);
            state.closes.update(|q| q.requests[0].phase = phase);
            let capture = state.closes.get();
            let placement = state.placements.get();
            let mut next = state.model.get_untracked();
            next.sessions[0] = row(old.id.key.clone(), 8);
            state.publish_accepted_model(next);
            assert!(state.selected_host().is_none());
            assert_eq!(
                state.session_transition(),
                Some(MessageId::SessionPreparingClose)
            );
            assert!(state.host_leaf(&old.id).is_none());
            assert!(state.placements.get() == placement);
            assert!(
                state.closes.get() == capture,
                "publication cannot rewrite a capture"
            );
            assert_eq!(state.session_hosts().len(), 1);
            // Unknown/Pending are not cancelled. Simulate their definitive
            // failure receipt, then exercise the real cancel/release boundary.
            let id = state.closes.with(|q| q.requests[0].id);
            if state.closes.with(|q| {
                matches!(
                    q.requests[0].phase,
                    ClosePhase::Pending | ClosePhase::Unknown(_)
                )
            }) {
                let original = state.closes.with(|q| q.requests[0].capture.clone());
                state
                    .closes
                    .update(|q| assert!(q.fail(id, &original, "definitive failure".into(), false)));
            }
            Pane::new(&state).cancel_close(id);
            assert!(state.closes.with(|q| q.requests.is_empty()));
            state.poll_connection(); // no second publication, user click or Open
            assert_eq!(state.selected_host().unwrap().id.incarnation, Some(8));
            assert_eq!(state.session_transition(), None);
            assert_eq!(state.selected.get(), Some(old.id.key));
        });
    }
}

#[test]
fn accepted_publication_respects_duplicate_tab_and_selection_close_reservations() {
    use octarium_i18n::message::MessageId;

    use crate::nsh::ui::dock::{closing::ClosePhase, pane::Pane};
    for selected_reservation in [false, true] {
        for phase in [
            ClosePhase::Confirming,
            ClosePhase::Pending,
            ClosePhase::Unknown("original outcome unknown".into()),
            ClosePhase::Failed("original failure".into()),
        ] {
            reactive(|state| {
                let old = fixture_session(&state, LeafId(0));
                state.topology.update(|tree| {
                    tree.split(LeafId(0), Axis::Horizontal);
                });
                state.append_leaf(LeafId(1));
                let other = state.for_leaf(1);
                let unrelated = fixture_session(&state, LeafId(1));
                Pane::new(&other).close(&PaneItem::Session(unrelated.id.key));
                assert_eq!(state.closes.with(|q| q.requests.len()), 1);
                state.closes.update(|q| q.requests[0].phase = phase);
                // An already retained duplicate reservation must participate in
                // the full preflight even though the capture is for another key.
                if selected_reservation {
                    other.selected.set(Some(old.id.key.clone()));
                } else {
                    state.placements.update(|p| {
                        p.destinations
                            .get_mut(&(old.id.key.workspace.clone(), LeafId(1)))
                            .unwrap()
                            .items
                            .push(PaneItem::Session(old.id.key.clone()))
                    });
                }
                let capture = state.closes.get();
                let placement = state.placements.get();
                let mut next = state.model.get_untracked();
                next.sessions[0] = row(old.id.key.clone(), 8);
                state.publish_accepted_model(next);
                assert!(state.selected_host().is_none());
                assert_eq!(
                    state.session_transition(),
                    Some(MessageId::SessionPreparingClose)
                );
                assert!(state.placements.get() == placement);
                assert!(state.closes.get() == capture);
                assert_eq!(state.session_hosts().len(), 2);
                let request = state.closes.with(|q| q.requests[0].clone());
                if matches!(request.phase, ClosePhase::Pending | ClosePhase::Unknown(_)) {
                    state.closes.update(|q| {
                        assert!(q.fail(
                            request.id,
                            &request.capture,
                            "definitive failure".into(),
                            false
                        ))
                    });
                }
                Pane::new(&other).cancel_close(request.id);
                state.poll_connection();
                assert_eq!(state.selected_host().unwrap().id.incarnation, Some(8));
                assert_eq!(
                    state.host_leaf(&state.selected_host().unwrap().id),
                    Some(LeafId(0))
                );
                assert!(
                    other
                        .selected_host()
                        .is_none_or(|host| host.id.key != old.id.key)
                );
            });
        }
    }
}
