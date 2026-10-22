use super::*;
use crate::domain::session::subagents::{SubagentEvent, SubagentSnapshot};
use minipi_api::{BackendError, CommandResult};

fn seed(h: &mut Harness, key: &minipi_api::SessionKey) {
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let prompt = h.issued("prompt");
    h.reply(key, lease.generation, &prompt, true, None);
    let snapshot: SubagentSnapshot = serde_json::from_value(serde_json::json!({
        "kind":"pi-subagents.async-status-snapshot","version":1,"generatedAt":1,
        "caps":{"maxRuns":20,"maxChildrenPerNode":8,"maxDepth":3,"maxStringLength":160,"maxSerializedBytes":32768},
        "omitted":{"runs":0,"children":0,"byteLimitExceeded":false},
        "runs":[{"id":"run","kind":"workflow","label":"build","state":"running","children":[
            {"id":"step:0","kind":"step","label":"build","state":"running"}
        ]}]
    })).unwrap();
    h.worker
        .state
        .sessions
        .get_mut(&key.session)
        .unwrap()
        .conversation_mut()
        .apply(crate::pi::protocol::PiEvent::Subagents(
            SubagentEvent::Snapshot(Some(Box::new(snapshot))),
        ));
}

#[test]
fn typed_inspection_retains_discovery_and_dispatches_exact_request_once() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "typed-inspection");
    seed(&mut h, &key);
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let request = crate::pi::protocol::subagents::new_inspection_request(
        "run".into(),
        Some("step:0".into()),
        100,
    )
    .unwrap();
    let before = h.command_count("prompt");
    let handle = h
        .backend
        .command(Command::InspectSubagent {
            lease: lease.clone(),
            request: request.clone(),
        })
        .unwrap();
    h.worker.run_once();
    assert!(matches!(handle.try_poll().unwrap(), RequestPoll::Pending));
    assert_eq!(h.command_count("prompt"), before);
    let receipt = h.issued("get_commands");
    let duplicate = h
        .backend
        .command(Command::InspectSubagent {
            lease: lease.clone(),
            request: request.clone(),
        })
        .unwrap();
    h.worker.run_once();
    assert!(matches!(
        duplicate.try_poll().unwrap(),
        RequestPoll::Ready(Err(BackendError {
            code: ErrorCode::Busy,
            ..
        }))
    ));
    let raw = serde_json::json!({"type":"response","id":receipt,"command":"get_commands","success":true,"data":{"commands":[{"name":"subagents-inspect-rpc","source":"extension"}]}});
    h.trace.lock().unwrap().events.push(RuntimeEvent {
        session_id: key.session.clone(),
        generation: lease.generation,
        kind: crate::pi::runtime::RuntimeEventKind::Record(crate::pi::protocol::decode_record(raw)),
    });
    h.drain_runtime();
    match handle.try_poll().unwrap() {
        RequestPoll::Ready(Ok(CommandResult::InspectionDispatched {
            lease: actual,
            request: original,
        })) => {
            assert_eq!(actual, lease);
            assert_eq!(original, request);
        }
        other => panic!("unexpected inspection completion: {other:?}"),
    }
    assert_eq!(h.command_count("prompt"), before + 1);
    assert_eq!(
        h.trace.lock().unwrap().commands.last().unwrap().2["message"],
        format!(
            "/subagents-inspect-rpc {} run step:0 --lines 100",
            request.request_id
        )
    );
    h.drain_runtime();
    assert_eq!(h.command_count("prompt"), before + 1);
}

#[test]
fn typed_inspection_refuses_target_and_generation_and_expires_original_without_dispatch() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "typed-inspection-errors");
    seed(&mut h, &key);
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let request = crate::pi::protocol::subagents::new_inspection_request(
        "run".into(),
        Some("step:0".into()),
        100,
    )
    .unwrap();
    for stale in [true, false] {
        let mut captured = lease.clone();
        let mut target = request.clone();
        if stale {
            captured.generation += 1;
        } else {
            target.child_id = Some("missing".into());
        }
        let handle = h
            .backend
            .command(Command::InspectSubagent {
                lease: captured,
                request: target,
            })
            .unwrap();
        h.worker.run_once();
        assert!(matches!(
            handle.try_poll().unwrap(),
            RequestPoll::Ready(Err(_))
        ));
    }
    assert_eq!(h.command_count("get_commands"), 0);
    let handle = h
        .backend
        .command(Command::InspectSubagent { lease, request })
        .unwrap();
    h.worker.run_once();
    assert!(matches!(handle.try_poll().unwrap(), RequestPoll::Pending));
    let receipt = h.issued("get_commands");
    let generation = h
        .worker
        .state
        .runtime
        .lease(&key.session)
        .unwrap()
        .generation;
    let before = h.command_count("prompt");
    h.worker
        .expire_inspections(std::time::Instant::now() + Duration::from_secs(11));
    assert!(matches!(
        handle.try_poll().unwrap(),
        RequestPoll::Ready(Err(BackendError {
            code: ErrorCode::DeadlineExceeded,
            ..
        }))
    ));
    assert_eq!(h.command_count("prompt"), before);
    assert!(h.worker.state.inspections.is_empty());
    // Hold a real positive transport reply across the original deadline. It
    // cannot resurrect the original RequestId or manufacture a prompt.
    let raw = serde_json::json!({"type":"response","id":receipt,"command":"get_commands","success":true,"data":{"commands":[{"name":"subagents-inspect-rpc","source":"extension"}]}});
    h.trace.lock().unwrap().events.push(RuntimeEvent {
        session_id: key.session.clone(),
        generation,
        kind: crate::pi::runtime::RuntimeEventKind::Record(crate::pi::protocol::decode_record(raw)),
    });
    h.drain_runtime();
    assert_eq!(h.command_count("prompt"), before);
    assert!(h.worker.state.inspections.is_empty());
}

#[test]
fn typed_inspection_cancellation_and_stale_target_preserve_original_completion() {
    for cancel in [true, false] {
        let mut h = harness();
        let key = open_and_attach(&mut h, "inspection-withdrawal");
        seed(&mut h, &key);
        let lease = h.worker.state.runtime.lease(&key.session).unwrap();
        let request = crate::pi::protocol::subagents::new_inspection_request(
            "run".into(),
            Some("step:0".into()),
            100,
        )
        .unwrap();
        let handle = h
            .backend
            .command(Command::InspectSubagent {
                lease: lease.clone(),
                request: request.clone(),
            })
            .unwrap();
        h.worker.run_once();
        let receipt = h.issued("get_commands");
        let before = h.command_count("prompt");
        if cancel {
            let wrong = h
                .backend
                .command(Command::CancelSubagentInspection {
                    lease: lease.clone(),
                    request_id: "another-request".into(),
                })
                .unwrap();
            h.worker.run_once();
            assert!(matches!(
                wrong.try_poll().unwrap(),
                RequestPoll::Ready(Err(BackendError {
                    code: ErrorCode::StaleRevision,
                    ..
                }))
            ));
            assert!(matches!(handle.try_poll().unwrap(), RequestPoll::Pending));
            let withdrawal = h
                .backend
                .command(Command::CancelSubagentInspection {
                    lease: lease.clone(),
                    request_id: request.request_id,
                })
                .unwrap();
            h.worker.run_once();
            assert!(matches!(
                withdrawal.try_poll().unwrap(),
                RequestPoll::Ready(Ok(CommandResult::Applied { .. }))
            ));
        } else {
            h.worker
                .state
                .sessions
                .get_mut(&key.session)
                .unwrap()
                .conversation_mut()
                .subagents = None;
        }
        let raw = serde_json::json!({"type":"response","id":receipt,"command":"get_commands","success":true,"data":{"commands":[{"name":"subagents-inspect-rpc","source":"extension"}]}});
        h.trace.lock().unwrap().events.push(RuntimeEvent {
            session_id: key.session.clone(),
            generation: lease.generation,
            kind: crate::pi::runtime::RuntimeEventKind::Record(crate::pi::protocol::decode_record(
                raw,
            )),
        });
        h.drain_runtime();
        let RequestPoll::Ready(Err(error)) = handle.try_poll().unwrap() else {
            panic!("original inspection must fail");
        };
        assert_eq!(
            error.code,
            if cancel {
                ErrorCode::Cancelled
            } else {
                ErrorCode::InvalidInput
            }
        );
        assert_eq!(h.command_count("prompt"), before);
        assert!(h.worker.state.inspections.is_empty());
    }
}

fn seed_observation(
    h: &mut Harness,
    key: &minipi_api::SessionKey,
    epoch: &str,
) -> minipi_domain::session::subagents::observation::ObservationTarget {
    use minipi_domain::session::subagents::observation::{
        ObservationEvent, ObservationSnapshot, ObservationTarget,
    };
    let target: ObservationTarget = serde_json::from_value(serde_json::json!({
        "ownerSessionUuid": key.session.0, "providerId":"pi-subagents",
        "runId":"opaque run / 空格", "nodeId":"child:0", "epoch":epoch,
    }))
    .unwrap();
    let snapshot: ObservationSnapshot = serde_json::from_value(serde_json::json!({
        "kind":"minipi.subagents.snapshot", "version":1, "ownerSessionUuid":key.session.0,
        "epoch":epoch, "revision":1, "coverage":{"complete":false,"modes":[],"limitations":[]},
        "roots":[{"identity":target.identity,"kind":"agent","label":"worker","state":"running","children":[]}],
        "activeExecutions":1,"omitted":{"roots":0,"nodes":0,"history":0},
    })).unwrap();
    h.worker
        .state
        .sessions
        .get_mut(&key.session)
        .unwrap()
        .conversation_mut()
        .apply(crate::pi::protocol::PiEvent::Subagents(
            SubagentEvent::Observation(ObservationEvent::Snapshot(Some(Box::new(snapshot)))),
        ));
    target
}

fn reply_observation_discovery(
    h: &mut Harness,
    key: &minipi_api::SessionKey,
    generation: u64,
    receipt: &str,
    command: &str,
) {
    let raw = serde_json::json!({"type":"response","id":receipt,"command":"get_commands","success":true,"data":{"commands":[{"name":command,"source":"extension"}]}});
    h.trace.lock().unwrap().events.push(RuntimeEvent {
        session_id: key.session.clone(),
        generation,
        kind: crate::pi::runtime::RuntimeEventKind::Record(crate::pi::protocol::decode_record(raw)),
    });
    h.drain_runtime();
}

#[test]
fn typed_observation_inspection_dispatches_exact_opaque_target_through_existing_owner() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "typed-observation");
    seed(&mut h, &key);
    let target = seed_observation(&mut h, &key, "epoch-a");
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let request =
        crate::pi::protocol::subagents::observation::new_inspection_request(target, 100).unwrap();
    let before = h.command_count("prompt");
    let handle = h
        .backend
        .command(Command::InspectSubagentObservation {
            lease: lease.clone(),
            request: request.clone(),
        })
        .unwrap();
    h.worker.run_once();
    assert!(matches!(handle.try_poll().unwrap(), RequestPoll::Pending));
    assert_eq!(h.command_count("prompt"), before);
    let receipt = h.issued("get_commands");
    reply_observation_discovery(
        &mut h,
        &key,
        lease.generation,
        &receipt,
        "minipi-subagents-inspect",
    );
    let RequestPoll::Ready(Ok(CommandResult::ObservationInspectionDispatched {
        lease: actual,
        request: original,
    })) = handle.try_poll().unwrap()
    else {
        panic!("original inspection completion must settle");
    };
    assert_eq!(actual, lease);
    assert_eq!(original, request);
    assert_eq!(h.command_count("prompt"), before + 1);
    assert_eq!(
        h.trace.lock().unwrap().commands.last().unwrap().2,
        crate::pi::protocol::subagents::observation::inspection_command(&request).unwrap()
    );
    h.drain_runtime();
    assert_eq!(h.command_count("prompt"), before + 1);
}

#[test]
fn typed_observation_inspection_rejects_foreign_epoch_node_and_generation_before_discovery() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "observation-admission");
    seed(&mut h, &key);
    let target = seed_observation(&mut h, &key, "epoch-a");
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    for variant in 0..4 {
        let mut captured = lease.clone();
        let mut target = target.clone();
        match variant {
            0 => target.identity.owner_session_uuid = "foreign".into(),
            1 => target.epoch = "stale".into(),
            2 => target.identity.node_id = "missing".into(),
            _ => captured.generation += 1,
        }
        let request =
            crate::pi::protocol::subagents::observation::new_inspection_request(target, 100)
                .unwrap();
        let handle = h
            .backend
            .command(Command::InspectSubagentObservation {
                lease: captured,
                request,
            })
            .unwrap();
        h.worker.run_once();
        assert!(matches!(
            handle.try_poll().unwrap(),
            RequestPoll::Ready(Err(_))
        ));
    }
    assert_eq!(h.command_count("get_commands"), 0);
}

#[test]
fn typed_observation_inspection_rechecks_epoch_capability_and_cancellation_on_original_completion()
{
    for variant in 0..3 {
        let mut h = harness();
        let key = open_and_attach(&mut h, "observation-discovery");
        seed(&mut h, &key);
        let target = seed_observation(&mut h, &key, "epoch-a");
        let lease = h.worker.state.runtime.lease(&key.session).unwrap();
        let request =
            crate::pi::protocol::subagents::observation::new_inspection_request(target, 100)
                .unwrap();
        let handle = h
            .backend
            .command(Command::InspectSubagentObservation {
                lease: lease.clone(),
                request: request.clone(),
            })
            .unwrap();
        h.worker.run_once();
        let receipt = h.issued("get_commands");
        let before = h.command_count("prompt");
        if variant == 0 {
            seed_observation(&mut h, &key, "epoch-b");
        }
        if variant == 2 {
            let cancel = h
                .backend
                .command(Command::CancelSubagentInspection {
                    lease: lease.clone(),
                    request_id: request.request_id.clone(),
                })
                .unwrap();
            h.worker.run_once();
            assert!(matches!(
                cancel.try_poll().unwrap(),
                RequestPoll::Ready(Ok(CommandResult::Applied { .. }))
            ));
        }
        reply_observation_discovery(
            &mut h,
            &key,
            lease.generation,
            &receipt,
            if variant == 1 {
                "subagents-inspect-rpc"
            } else {
                "minipi-subagents-inspect"
            },
        );
        let RequestPoll::Ready(Err(error)) = handle.try_poll().unwrap() else {
            panic!("stale/foreign command discovery must not dispatch");
        };
        assert_eq!(
            error.code,
            match variant {
                0 => ErrorCode::InvalidInput,
                1 => ErrorCode::Unsupported,
                _ => ErrorCode::Cancelled,
            }
        );
        assert_eq!(h.command_count("prompt"), before);
        assert!(h.worker.state.inspections.is_empty());
    }
}

fn seed_control(
    h: &mut Harness,
    key: &minipi_api::SessionKey,
) -> minipi_domain::session::subagents::observation::ObservationTarget {
    let target = seed_observation(h, key, "control-epoch");
    let node = &mut h
        .worker
        .state
        .sessions
        .get_mut(&key.session)
        .unwrap()
        .conversation_mut()
        .subagent_observation
        .snapshot
        .as_mut()
        .unwrap()
        .roots[0];
    node.freshness =
        Some(minipi_domain::session::subagents::observation::ObservationFreshness::Live);
    node.controls =
        Some(minipi_domain::session::subagents::observation::ObservationControls { steer: true });
    target
}

#[test]
fn child_steering_dispatches_exact_target_without_parent_draft_or_conversation_changes() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "steering-owner");
    seed(&mut h, &key);
    let target = seed_control(&mut h, &key);
    h.worker
        .state
        .sessions
        .get_mut(&key.session)
        .unwrap()
        .drafts_mut()
        .prompt = "parent draft".into();
    let before_drafts = h.worker.state.sessions[&key.session].drafts().clone();
    let before_phase = h.worker.state.sessions[&key.session]
        .conversation()
        .phase
        .clone();
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let request = crate::pi::protocol::subagents::observation::new_steer_request(
        target,
        " exact child 😀\n".into(),
    )
    .unwrap();
    let handle = h
        .backend
        .command(Command::SteerSubagentObservation {
            lease: lease.clone(),
            request: request.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let discovery = h.issued("get_commands");
    reply_observation_discovery(
        &mut h,
        &key,
        lease.generation,
        &discovery,
        "minipi-subagents-steer",
    );
    let RequestPoll::Ready(Ok(CommandResult::ChildSteeringDispatched {
        lease: returned,
        request: original,
    })) = handle.try_poll().unwrap()
    else {
        panic!("exact dispatch completion");
    };
    assert_eq!(returned, lease);
    assert_eq!(original, request);
    assert_eq!(
        h.trace.lock().unwrap().commands.last().unwrap().2,
        crate::pi::protocol::subagents::observation::steer_command(&request).unwrap()
    );
    assert_eq!(
        h.worker.state.sessions[&key.session].drafts(),
        &before_drafts
    );
    assert_eq!(
        h.worker.state.sessions[&key.session].conversation().phase,
        before_phase
    );
}

#[test]
fn child_steering_rejects_foreign_terminal_unsupported_and_stale_targets_before_any_discovery() {
    for variant in 0..7 {
        let mut h = harness();
        let key = open_and_attach(&mut h, "steering-refusal");
        seed(&mut h, &key);
        let mut target = seed_control(&mut h, &key);
        let mut lease = h.worker.state.runtime.lease(&key.session).unwrap();
        match variant {
            0 => target.identity.owner_session_uuid = "foreign".into(),
            1 => target.identity.node_id = "missing".into(),
            2 => target.epoch = "old".into(),
            3 => lease.generation += 1,
            4 => {
                h.worker
                    .state
                    .sessions
                    .get_mut(&key.session)
                    .unwrap()
                    .conversation_mut()
                    .subagent_observation
                    .snapshot
                    .as_mut()
                    .unwrap()
                    .roots[0]
                    .controls = None
            }
            5 => {
                h.worker
                    .state
                    .sessions
                    .get_mut(&key.session)
                    .unwrap()
                    .conversation_mut()
                    .subagent_observation
                    .snapshot
                    .as_mut()
                    .unwrap()
                    .roots[0]
                    .state = minipi_domain::session::subagents::SubagentState::Complete
            }
            _ => h
                .worker
                .state
                .sessions
                .get_mut(&key.session)
                .unwrap()
                .conversation_mut()
                .subagent_observation
                .disconnect(),
        }
        let request =
            crate::pi::protocol::subagents::observation::new_steer_request(target, "text".into())
                .unwrap();
        let before = h.command_count("prompt");
        let handle = h
            .backend
            .command(Command::SteerSubagentObservation { lease, request })
            .unwrap();
        h.worker.run_once();
        assert!(
            matches!(handle.try_poll().unwrap(), RequestPoll::Ready(Err(_))),
            "variant {variant}"
        );
        assert_eq!(h.command_count("get_commands"), 0);
        assert_eq!(h.command_count("prompt"), before);
    }
}

#[test]
fn independent_inspections_and_steering_share_owner_without_cross_cancellation_or_starvation() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "multiple-agent-views");
    seed(&mut h, &key);
    let target = seed_control(&mut h, &key);
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let inspection =
        crate::pi::protocol::subagents::observation::new_inspection_request(target.clone(), 100)
            .unwrap();
    let read = h
        .backend
        .command(Command::InspectSubagentObservation {
            lease: lease.clone(),
            request: inspection.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let read_discovery = h.issued("get_commands");
    let request =
        crate::pi::protocol::subagents::observation::new_steer_request(target, "one child".into())
            .unwrap();
    let control = h
        .backend
        .command(Command::SteerSubagentObservation {
            lease: lease.clone(),
            request: request.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let control_discovery = h.issued("get_commands");
    assert_ne!(read_discovery, control_discovery);
    let withdraw = h
        .backend
        .command(Command::CancelSubagentInspection {
            lease: lease.clone(),
            request_id: request.request_id.clone(),
        })
        .unwrap();
    h.worker.run_once();
    assert!(matches!(
        withdraw.try_poll().unwrap(),
        RequestPoll::Ready(Err(_))
    ));
    reply_observation_discovery(
        &mut h,
        &key,
        lease.generation,
        &read_discovery,
        "minipi-subagents-inspect",
    );
    reply_observation_discovery(
        &mut h,
        &key,
        lease.generation,
        &control_discovery,
        "minipi-subagents-steer",
    );
    assert!(matches!(
        read.try_poll().unwrap(),
        RequestPoll::Ready(Ok(CommandResult::ObservationInspectionDispatched { .. }))
    ));
    assert!(
        matches!(control.try_poll().unwrap(), RequestPoll::Ready(Ok(CommandResult::ChildSteeringDispatched { request: returned, .. })) if returned == request)
    );
    assert!(h.worker.state.inspections.is_empty());
}

#[test]
fn control_rechecks_epoch_before_dispatch_and_receipt_query_can_read_a_removed_node() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "control-recheck");
    seed(&mut h, &key);
    let target = seed_control(&mut h, &key);
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let mut request =
        crate::pi::protocol::subagents::observation::new_steer_request(target, "kept draft".into())
            .unwrap();
    let handle = h
        .backend
        .command(Command::SteerSubagentObservation {
            lease: lease.clone(),
            request: request.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let discovery = h.issued("get_commands");
    let before = h.command_count("prompt");
    seed_observation(&mut h, &key, "replacement");
    reply_observation_discovery(
        &mut h,
        &key,
        lease.generation,
        &discovery,
        "minipi-subagents-steer",
    );
    assert!(matches!(
        handle.try_poll().unwrap(),
        RequestPoll::Ready(Err(_))
    ));
    assert_eq!(h.command_count("prompt"), before);
    request.target.epoch = "replacement".into();
    request.receipt_only = true;
    h.worker
        .state
        .sessions
        .get_mut(&key.session)
        .unwrap()
        .conversation_mut()
        .subagent_observation
        .snapshot
        .as_mut()
        .unwrap()
        .roots
        .clear();
    let handle = h
        .backend
        .command(Command::SteerSubagentObservation {
            lease: lease.clone(),
            request: request.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let discovery = h.issued("get_commands");
    reply_observation_discovery(
        &mut h,
        &key,
        lease.generation,
        &discovery,
        "minipi-subagents-steer",
    );
    assert!(
        matches!(handle.try_poll().unwrap(), RequestPoll::Ready(Ok(CommandResult::ChildSteeringDispatched { request: returned, .. })) if returned == request)
    );
}
