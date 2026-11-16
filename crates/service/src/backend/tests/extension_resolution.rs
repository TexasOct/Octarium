//! Native dialog resolution retires the published reply owner without settling the turn.
use super::*;

#[test]
fn producer_resolution_retires_only_matching_current_extension_version() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "resolved");
    let lease = h.worker.state.services.runtime.lease(&key.session).unwrap();
    let version = routed_extension(&mut h, &key, "dialog", "confirm", Some(60_000));
    for (generation, id, cleared) in [
        (lease.generation + 1, "dialog", false),
        (lease.generation, "old", false),
        (lease.generation, "dialog", true),
        (lease.generation, "dialog", true),
    ] {
        h.trace
            .lock()
            .unwrap()
            .neutral_events
            .push(octarium_agent_protocol::AgentEnvelope {
                session_id: key.session.clone(),
                generation,
                observation: octarium_agent_protocol::AgentObservation::synthetic(),
                kind: octarium_agent_protocol::AgentEvent::Session(
                    octarium_domain::session::event::SessionEvent::ExtensionRequestResolved {
                        id: id.into(),
                    },
                ),
            });
        h.drain_runtime();
        let snapshot = public_snapshot(&mut h, &key);
        if cleared {
            assert_eq!(snapshot.runtime, crate::domain::RuntimeState::Running);
            assert!(snapshot.conversation.pending_extension_request.is_none());
            assert!(snapshot.conversation.pending_extension_deadline.is_none());
            assert!(snapshot.extension_request_version.is_none());
            assert!(
                !h.worker
                    .state
                    .interaction
                    .extensions
                    .pending
                    .contains_key(&key.session)
            );
        } else {
            assert_eq!(
                snapshot.runtime,
                crate::domain::RuntimeState::WaitingForInput
            );
            assert_eq!(
                snapshot
                    .conversation
                    .pending_extension_request
                    .as_ref()
                    .unwrap()
                    .id,
                "dialog"
            );
            assert_eq!(snapshot.extension_request_version, Some(version));
        }
    }
    let late = extension_submit(
        &h,
        &lease,
        version,
        "dialog",
        octarium_api::commands::ExtensionAnswer::Confirm(true),
    );
    h.worker.inner.run_once();
    assert_eq!(extension_error(&late), ErrorCode::Rejected);
    assert!(h.trace.lock().unwrap().extension_responses.is_empty());
}
