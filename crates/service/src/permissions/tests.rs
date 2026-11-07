//! Original completion, lifecycle and no-replay tests over the real Backend.
use octarium_agent_protocol::{
    AgentEnvelope, AgentEvent, AgentObservation, AgentProfile, AgentResponse, ResponsePayload,
    SessionOperation,
};
use octarium_api::{CommandResult, identity::RuntimeLease};
use octarium_domain::session::permission::{PermissionDecision, PermissionRequest};

use super::*;

struct PermissionsProfile;
impl AgentProfile for PermissionsProfile {
    fn identity(&self) -> octarium_agent_protocol::AgentIdentity {
        octarium_pi::test_support::FixtureProfile.identity()
    }
    fn capabilities(&self) -> octarium_agent_protocol::AgentCapabilities {
        octarium_pi::test_support::FixtureProfile
            .capabilities()
            .with(octarium_agent_protocol::Capability::Approvals)
    }
}
fn emit(h: &mut Harness, lease: &RuntimeLease, kind: AgentEvent) {
    h.trace.lock().unwrap().neutral_events.push(AgentEnvelope {
        session_id: lease.session.session.clone(),
        generation: lease.generation,
        observation: AgentObservation::synthetic(),
        kind,
    });
    h.drain_runtime();
}
fn ready() -> (Harness, RuntimeLease) {
    let mut h = harness_with_agent_policy(None, None, None, None, Arc::new(PermissionsProfile));
    let key = open_and_attach(&mut h, "permission-owner");
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    emit(
        &mut h,
        &lease,
        AgentEvent::PermissionRequested(PermissionRequest::new(
            "p".into(),
            "tool".into(),
            "Confirm tool".into(),
            vec![],
        )),
    );
    (h, lease)
}
fn pending() -> (
    Harness,
    RuntimeLease,
    octarium_api::RequestHandle<CommandResult>,
    String,
) {
    let (mut h, lease) = ready();
    let handle = h
        .backend
        .command(Command::DecidePermission {
            lease: lease.clone(),
            request: "p".into(),
            decision: PermissionDecision::Cancel,
        })
        .unwrap();
    h.worker.run_once();
    assert!(matches!(handle.try_poll().unwrap(), RequestPoll::Pending));
    let receipt = h.issued("decide_permission");
    (h, lease, handle, receipt)
}
fn ack(h: &mut Harness, lease: &RuntimeLease, receipt: &str, operation: SessionOperation) {
    emit(
        h,
        lease,
        AgentEvent::Response(Box::new(AgentResponse {
            id: Some(receipt.into()),
            command: Some(operation),
            success: true,
            error: None,
            payload: ResponsePayload::Ack,
            selection_metadata: None,
            output: None,
        })),
    );
}
#[test]
fn permission_wrong_verb_never_consumes_the_original_receipt() {
    let (mut h, lease, handle, receipt) = pending();
    ack(&mut h, &lease, &receipt, SessionOperation::Prompt);
    assert!(matches!(handle.try_poll().unwrap(), RequestPoll::Pending));
    assert_eq!(h.worker.state.permission_decisions.len(), 1);
    ack(&mut h, &lease, &receipt, SessionOperation::DecidePermission);
    assert!(matches!(
        handle.try_poll().unwrap(),
        RequestPoll::Ready(Ok(CommandResult::Applied { .. }))
    ));
    assert_eq!(h.worker.state.permission_decisions.len(), 1);
    let replay = h
        .backend
        .command(Command::DecidePermission {
            lease: lease.clone(),
            request: "p".into(),
            decision: PermissionDecision::Cancel,
        })
        .unwrap();
    h.worker.run_once();
    assert!(
        matches!(replay.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::UnknownOutcome)
    );
    assert_eq!(h.command_count("decide_permission"), 1);
    emit(
        &mut h,
        &lease,
        AgentEvent::PermissionSettled {
            request: "p".into(),
            timed_out: false,
        },
    );
    assert!(h.worker.state.permission_decisions.is_empty());
    assert!(
        h.worker.state.sessions[&lease.session.session]
            .settings
            .failure
            .is_none()
    );
}
#[test]
fn permission_deadline_retains_no_replay_custody_until_authoritative_settlement() {
    let (mut h, lease, handle, receipt) = pending();
    h.worker
        .expire_permission_decisions_at(std::time::Instant::now() + Duration::from_secs(31));
    assert!(
        matches!(handle.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::UnknownOutcome)
    );
    assert_eq!(h.worker.state.permission_decisions.len(), 1);
    ack(&mut h, &lease, &receipt, SessionOperation::DecidePermission);
    assert!(
        matches!(handle.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::UnknownOutcome)
    );
    let replay = h
        .backend
        .command(Command::DecidePermission {
            lease: lease.clone(),
            request: "p".into(),
            decision: PermissionDecision::Cancel,
        })
        .unwrap();
    h.worker.run_once();
    assert!(
        matches!(replay.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::UnknownOutcome)
    );
    assert_eq!(h.command_count("decide_permission"), 1);
    emit(
        &mut h,
        &lease,
        AgentEvent::PermissionSettled {
            request: "p".into(),
            timed_out: true,
        },
    );
    assert!(h.worker.state.permission_decisions.is_empty());
    assert_eq!(
        h.worker.state.sessions[&lease.session.session].permission_timeout(),
        Some(&(lease.generation, "p".into()))
    );
}
#[test]
fn permission_mutex_contention_retains_original_completion_and_dispatches_once() {
    let (mut h, lease) = ready();
    let runtime = h.worker.state.runtime.test_runtime();
    let held = runtime.lock().unwrap();
    let handle = h
        .backend
        .command(Command::DecidePermission {
            lease: lease.clone(),
            request: "p".into(),
            decision: PermissionDecision::Cancel,
        })
        .unwrap();
    h.worker.run_once();
    assert!(matches!(handle.try_poll().unwrap(), RequestPoll::Pending));
    let query = h
        .backend
        .query(Query::RequestOutcome {
            request: handle.id().clone(),
        })
        .unwrap();
    h.worker.run_once();
    assert!(matches!(
        query.try_poll().unwrap(),
        RequestPoll::Ready(Ok(QueryResult::RequestOutcome(
            octarium_api::requests::RetainedOutcome::Pending(
                octarium_api::requests::RequestPhase::Executing
            )
        )))
    ));
    let duplicate = h
        .backend
        .command(Command::DecidePermission {
            lease: lease.clone(),
            request: "p".into(),
            decision: PermissionDecision::Cancel,
        })
        .unwrap();
    h.worker.run_once();
    assert!(
        matches!(duplicate.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Busy)
    );
    for _ in 0..3 {
        h.worker.expire_permission_decisions();
    }
    assert_eq!(h.command_count("decide_permission"), 0);
    drop(held);
    h.worker.expire_permission_decisions();
    h.worker.expire_permission_decisions();
    assert_eq!(h.command_count("decide_permission"), 1);
    assert!(matches!(
        h.worker.pending_permission_outcome(handle.id()),
        Some(octarium_api::requests::RetainedOutcome::Pending(
            octarium_api::requests::RequestPhase::DownstreamAccepted
        ))
    ));
    let receipt = h.issued("decide_permission");
    ack(&mut h, &lease, &receipt, SessionOperation::Prompt);
    assert!(matches!(handle.try_poll().unwrap(), RequestPoll::Pending));
    ack(&mut h, &lease, &receipt, SessionOperation::DecidePermission);
    assert!(matches!(
        handle.try_poll().unwrap(),
        RequestPoll::Ready(Ok(CommandResult::Applied { .. }))
    ));
    assert_eq!(h.command_count("decide_permission"), 1);
    emit(
        &mut h,
        &lease,
        AgentEvent::PermissionSettled {
            request: "p".into(),
            timed_out: false,
        },
    );
    assert!(h.worker.state.permission_decisions.is_empty());
}

#[test]
fn unsent_permission_deadline_or_retirement_never_dispatches_after_contention() {
    for retire in [false, true] {
        let (mut h, lease) = ready();
        let runtime = h.worker.state.runtime.test_runtime();
        let held = runtime.lock().unwrap();
        let handle = h
            .backend
            .command(Command::DecidePermission {
                lease,
                request: "p".into(),
                decision: PermissionDecision::Cancel,
            })
            .unwrap();
        h.worker.run_once();
        assert!(matches!(handle.try_poll().unwrap(), RequestPoll::Pending));
        if retire {
            h.worker.begin_retirement();
        } else {
            h.worker.expire_permission_decisions_at(
                std::time::Instant::now() + Duration::from_secs(31),
            );
        }
        let expected = if retire {
            ErrorCode::Closed
        } else {
            ErrorCode::DeadlineExceeded
        };
        assert!(
            matches!(handle.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == expected)
        );
        assert!(h.worker.state.permission_decisions.is_empty());
        drop(held);
        h.worker.expire_permission_decisions();
        assert_eq!(h.command_count("decide_permission"), 0);
    }
}

#[test]
fn unsent_permission_revalidates_owner_generation_and_request_before_dispatch() {
    for ending in ["close", "generation", "settled"] {
        let (mut h, lease) = ready();
        let runtime = h.worker.state.runtime.test_runtime();
        let mut held = runtime.lock().unwrap();
        let handle = h
            .backend
            .command(Command::DecidePermission {
                lease: lease.clone(),
                request: "p".into(),
                decision: PermissionDecision::Cancel,
            })
            .unwrap();
        h.worker.run_once();
        match ending {
            "close" => {
                let resource = h
                    .worker
                    .state
                    .sessions
                    .get_mut(&lease.session.session)
                    .unwrap();
                resource.set_runtime_state(crate::domain::RuntimeState::Running);
                resource.prepare_workspace_switch(73).unwrap();
            }
            "generation" => {
                *held.running.get_mut(&lease.session.session).unwrap() += 1;
            }
            "settled" => {
                h.worker
                    .state
                    .sessions
                    .get_mut(&lease.session.session)
                    .unwrap()
                    .route_runtime_event(AgentEnvelope {
                        session_id: lease.session.session.clone(),
                        generation: lease.generation,
                        observation: AgentObservation::synthetic(),
                        kind: AgentEvent::PermissionSettled {
                            request: "p".into(),
                            timed_out: true,
                        },
                    });
            }
            _ => unreachable!(),
        }
        drop(held);
        h.worker.expire_permission_decisions();
        let expected = match ending {
            "close" => ErrorCode::Stopping,
            "generation" => ErrorCode::StaleGeneration,
            "settled" => ErrorCode::Rejected,
            _ => unreachable!(),
        };
        assert!(
            matches!(handle.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == expected),
            "{ending}"
        );
        assert!(h.worker.state.permission_decisions.is_empty());
        assert_eq!(h.command_count("decide_permission"), 0);
    }
}

#[test]
fn settled_permission_tombstone_does_not_lose_the_final_idle_origin() {
    let (mut h, lease, handle, receipt) = pending();
    // Attachment admits the startup prompt but the fake transport does not
    // acknowledge it automatically. Settle that separate command first.
    let startup = h.issued("prompt");
    ack(&mut h, &lease, &startup, SessionOperation::Prompt);
    let base = std::time::Instant::now();
    h.worker.inner.settled_clock = Some(base);
    // One captured runtime batch: receipt completion is not permission
    // settlement, but the following authoritative settlement retires its work.
    h.trace.lock().unwrap().neutral_events.extend(
        [
            AgentEvent::Response(Box::new(AgentResponse {
                id: Some(receipt),
                command: Some(SessionOperation::DecidePermission),
                success: true,
                error: None,
                payload: ResponsePayload::Ack,
                selection_metadata: None,
                output: None,
            })),
            AgentEvent::PermissionSettled {
                request: "p".into(),
                timed_out: false,
            },
            AgentEvent::Session(octarium_domain::session::event::SessionEvent::AgentSettled),
        ]
        .map(|kind| AgentEnvelope {
            session_id: lease.session.session.clone(),
            generation: lease.generation,
            observation: AgentObservation::synthetic(),
            kind,
        }),
    );
    h.drain_runtime();
    assert!(matches!(
        handle.try_poll().unwrap(),
        RequestPoll::Ready(Ok(CommandResult::Applied { .. }))
    ));
    let resource = &h.worker.state.sessions[&lease.session.session];
    assert!(resource.permissions().is_empty());
    assert!(resource.has_observed_parent_settlement());
    assert!(!resource.has_retained_work());
    assert!(!h.worker.permission_decision_work(&lease.session.session));
    let runtime = h.worker.state.runtime.test_runtime();
    assert!(runtime.lock().unwrap().stop_calls.is_empty());
    h.worker.inner.settled_clock = Some(base + Duration::from_secs(6));
    h.drain_runtime();
    h.drain_runtime();
    let runtime = runtime.lock().unwrap();
    assert_eq!(
        runtime.stop_calls,
        vec![(lease.session.session.clone(), lease.generation)],
        "no extra runtime event should be needed to arm idle release"
    );
    assert!(!runtime.running.contains_key(&lease.session.session));
}

#[test]
fn permission_ack_cannot_win_after_the_owner_prepares_to_close() {
    let (mut h, lease, handle, receipt) = pending();
    let resource = h
        .worker
        .state
        .sessions
        .get_mut(&lease.session.session)
        .unwrap();
    resource.set_runtime_state(crate::domain::RuntimeState::Running);
    resource.prepare_workspace_switch(73).unwrap();
    ack(&mut h, &lease, &receipt, SessionOperation::DecidePermission);
    assert!(
        matches!(handle.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::UnknownOutcome)
    );
    assert_eq!(h.command_count("decide_permission"), 1);
}
