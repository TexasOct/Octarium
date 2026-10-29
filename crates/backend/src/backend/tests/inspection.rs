use minipi_api::{BackendError, CommandResult};

use super::*;
use crate::domain::session::subagents::{SubagentEvent, SubagentSnapshot};

#[test]
fn refresh_transfer_preserves_full_history_after_old_cancel_for_both_protocols() {
    use serde_json::json;

    use crate::domain::session::subagents::{
        SubagentInspectionRequest, observation::ObservationInspectRequest,
    };
    for observed in [false, true] {
        for failure in ["missing", "foreign", "partial"] {
            let mut h = harness();
            let key = open_and_attach(&mut h, "refresh-transfer");
            seed(&mut h, &key);
            let target = seed_observation(&mut h, &key, "epoch");
            let lease = h.worker.state.runtime.lease(&key.session).unwrap();
            let path = h._dir.path().join("child.jsonl");
            let mut text = format!(
                "{}\n",
                json!({"type":"session","version":3,"id":"child","cwd":h.project_root})
            );
            for n in 0..300usize {
                text += &format!(
                    "{}\n",
                    json!({"type":"message","id":format!("m{n}"),"parentId":n.checked_sub(1).map(|p|format!("m{p}")),"message":{"role":"user","content":format!("record {n}")}})
                );
            }
            std::fs::write(&path, text).unwrap();
            let mut old_id = String::new();
            for refresh in [false, true] {
                let legacy = crate::pi::protocol::subagents::new_inspection_request(
                    "run".into(),
                    Some("step:0".into()),
                    100,
                )
                .unwrap();
                let request = if observed {
                    SubagentInspectionRequest::Observation(ObservationInspectRequest {
                        request_id: legacy.request_id.clone(),
                        target: target.clone(),
                        limit: 100,
                    })
                } else {
                    SubagentInspectionRequest::Legacy(legacy.clone())
                };
                let command = match &request {
                    SubagentInspectionRequest::Legacy(q) => Command::InspectSubagent {
                        lease: lease.clone(),
                        request: q.clone(),
                    },
                    SubagentInspectionRequest::Observation(q) => {
                        Command::InspectSubagentObservation {
                            lease: lease.clone(),
                            request: q.clone(),
                        }
                    }
                };
                let dispatch = h.backend.command(command).unwrap();
                h.worker.run_once();
                let receipt = h.issued("get_commands");
                let name = if observed {
                    "minipi-subagents-inspect"
                } else {
                    "subagents-inspect-rpc"
                };
                h.trace.lock().unwrap().events.push(RuntimeEvent { observation: minipi_pi::instrumentation::RuntimeObservation::synthetic(),
session_id: key.session.clone(), generation: lease.generation, kind: crate::pi::runtime::RuntimeEventKind::Record(crate::pi::protocol::decode_record(json!({"type":"response","id":receipt,"command":"get_commands","success":true,"data":{"commands":[{"name":name,"source":"extension"}]}}))) });
                h.drain_runtime();
                assert!(matches!(
                    dispatch.try_poll().unwrap(),
                    RequestPoll::Ready(Ok(_))
                ));
                if refresh {
                    let cancel = h
                        .backend
                        .command(Command::CancelSubagentInspection {
                            lease: lease.clone(),
                            request_id: old_id.clone(),
                        })
                        .unwrap();
                    h.worker.run_once();
                    assert!(matches!(
                        cancel.try_poll().unwrap(),
                        RequestPoll::Ready(Ok(_))
                    ));
                    match failure { "missing" => std::fs::remove_file(&path).unwrap(), "foreign" => std::fs::write(&path, "{\"type\":\"session\",\"version\":3,\"id\":\"foreign\",\"cwd\":\"/\"}\n").unwrap(), _ => std::fs::write(&path, format!("{}\n{{\"type\":",json!({"type":"session","version":3,"id":"child","cwd":h.project_root}))).unwrap() }
                }
                let history = json!({"version":1,"sessionId":"child","sessionFile":path,"entries":[],"leafId":null,"truncated":{"earlier":true,"oversizedRecords":0,"malformedRecords":0,"partialRecords":0}});
                let (widget, prefix, reply) = if observed {
                    (
                        "minipi-subagents-inspect",
                        "MINIPI_SUBAGENTS_INSPECT_JSON:",
                        json!({"kind":"minipi.subagents.inspect-reply","version":1,"requestId":request.request_id(),"target":target,"revision":1,"messages":[],"history":history,"fields":{"task":"absent","transcript":"available","output":"absent"},"truncated":{"task":false,"messages":0,"transcript":false,"finalOutput":false}}),
                    )
                } else {
                    (
                        "subagent-inspect",
                        "PI_SUBAGENT_INSPECT_JSON:",
                        json!({"kind":"pi-subagents.inspect-reply","version":1,"requestId":request.request_id(),"asyncId":"run","childId":"step:0","messages":[],"history":history}),
                    )
                };
                h.trace.lock().unwrap().events.push(RuntimeEvent { observation: minipi_pi::instrumentation::RuntimeObservation::synthetic(),
session_id: key.session.clone(), generation: lease.generation, kind: crate::pi::runtime::RuntimeEventKind::Record(crate::pi::protocol::decode_record(json!({"type":"extension_ui_request","method":"setWidget","widgetKey":widget,"widgetLines":[format!("{prefix}{reply}")]}))) });
                h.drain_runtime();
                if refresh {
                    let c = h.worker.state.sessions[&key.session].conversation();
                    let batch = if observed {
                        &c.subagent_observation.inspections.back().unwrap().history
                    } else {
                        &c.subagent_inspections.back().unwrap().history
                    };
                    assert_eq!(
                        batch.as_ref().unwrap().entries.len(),
                        300,
                        "bounded replacement must immediately inherit the disposed reader's full evidence"
                    );
                }
                let jobs: Vec<_> = h.jobs.lock().unwrap().drain(..).collect();
                for job in jobs {
                    job();
                }
                h.drain_runtime();
                let c = h.worker.state.sessions[&key.session].conversation();
                let batch = if observed {
                    &c.subagent_observation.inspections.back().unwrap().history
                } else {
                    &c.subagent_inspections.back().unwrap().history
                };
                assert_eq!(
                    batch.as_ref().unwrap().entries.len(),
                    300,
                    "{observed}/{failure}"
                );
                old_id = request.request_id().to_owned();
            }
        }
    }
}

#[test]
fn explicit_observation_refresh_rediscovers_without_snapshot_or_ready_on_running_lease() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "observation-recovery");
    seed(&mut h, &key);
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let handle = h
        .backend
        .command(Command::RefreshSubagentObservation {
            lease: lease.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let receipt = h.issued("get_commands");
    h.trace.lock().unwrap().events.push(RuntimeEvent { observation: minipi_pi::instrumentation::RuntimeObservation::synthetic(),
session_id:key.session.clone(),generation:lease.generation,kind:crate::pi::runtime::RuntimeEventKind::Record(crate::pi::protocol::decode_record(serde_json::json!({"type":"response","id":receipt,"command":"get_commands","success":true,"data":{"commands":[{"name":"minipi-subagents-observe","source":"extension"}]}}))) });
    h.drain_runtime();
    assert!(matches!(
        handle.try_poll().unwrap(),
        RequestPoll::Ready(Ok(CommandResult::Applied { .. }))
    ));
    assert_eq!(
        h.trace.lock().unwrap().commands.last().unwrap().2["message"],
        "/minipi-subagents-observe"
    );
    let before = h.command_count("prompt");
    h.drain_runtime();
    assert_eq!(h.command_count("prompt"), before);
}

// Existing full-file fixtures seed replies directly; give each its explicit
// presentation reader rather than granting every cached reply a native watch.
fn register_seeded_readers(h: &mut Harness, key: &minipi_api::SessionKey) {
    use crate::domain::session::subagents::{
        SubagentInspectRequest, SubagentInspectionRequest, observation::ObservationInspectRequest,
    };
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    // Fixtures cross the same Pi boundary as production before registration.
    let c = h
        .worker
        .state
        .sessions
        .get_mut(&key.session)
        .unwrap()
        .conversation_mut();
    for inspection in &mut c.subagent_inspections {
        let event = crate::pi::protocol::decode_record(
            serde_json::json!({"type":"extension_ui_request", "method":"setWidget", "widgetKey":"subagent-inspect", "widgetLines":[format!("PI_SUBAGENT_INSPECT_JSON:{}", inspection.source)]}),
        );
        let crate::pi::protocol::DecodedRecord::Event(event) = event else {
            panic!("inspection fixture");
        };
        let crate::pi::protocol::PiEvent::Subagents(SubagentEvent::Inspection(Some(decoded))) =
            *event
        else {
            panic!("validated inspection fixture");
        };
        inspection.reply = decoded.reply;
    }
    for inspection in &mut c.subagent_observation.inspections {
        let event = crate::pi::protocol::decode_record(
            serde_json::json!({"type":"extension_ui_request", "method":"setWidget", "widgetKey":"minipi-subagents-inspect", "widgetLines":[format!("MINIPI_SUBAGENTS_INSPECT_JSON:{}", inspection.source)]}),
        );
        let crate::pi::protocol::DecodedRecord::Event(event) = event else {
            panic!("inspection fixture");
        };
        let crate::pi::protocol::PiEvent::Subagents(SubagentEvent::Observation(
            minipi_domain::session::subagents::observation::ObservationEvent::Inspection(Some(
                decoded,
            )),
        )) = *event
        else {
            panic!("validated inspection fixture");
        };
        inspection.reply = decoded.reply;
    }
    let c = h.worker.state.sessions[&key.session].conversation();
    let requests: Vec<_> = c
        .subagent_inspections
        .iter()
        .map(|i| {
            SubagentInspectionRequest::Legacy(SubagentInspectRequest {
                request_id: i.reply.request_id.clone(),
                async_id: i.reply.async_id.clone().unwrap(),
                child_id: i.reply.child_id.clone(),
                lines: 100,
            })
        })
        .chain(c.subagent_observation.inspections.iter().map(|i| {
            SubagentInspectionRequest::Observation(ObservationInspectRequest {
                request_id: i.reply.request_id.clone(),
                target: i.reply.target.clone(),
                limit: 100,
            })
        }))
        .collect();
    for request in requests {
        h.worker.register_child_reader(&lease, &request).unwrap();
    }
}

#[test]
fn reader_withdrawal_keeps_cached_history_rejects_late_and_preserves_second_reader() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "reader-withdrawal");
    seed(&mut h, &key);
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let mut requests = Vec::new();
    for _ in 0..2 {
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
        h.trace.lock().unwrap().events.push(RuntimeEvent { observation: minipi_pi::instrumentation::RuntimeObservation::synthetic(),
session_id: key.session.clone(), generation: lease.generation,
            kind: crate::pi::runtime::RuntimeEventKind::Record(crate::pi::protocol::decode_record(serde_json::json!({"type":"response","id":receipt,"command":"get_commands","success":true,"data":{"commands":[{"name":"subagents-inspect-rpc","source":"extension"}]}}))) });
        h.drain_runtime();
        assert!(matches!(
            handle.try_poll().unwrap(),
            RequestPoll::Ready(Ok(CommandResult::InspectionDispatched { .. }))
        ));
        requests.push(request);
    }
    let send = |h: &mut Harness, index: usize, text: &str| {
        let raw = serde_json::json!({"type":"extension_ui_request","method":"setWidget","widgetKey":"subagent-inspect","widgetLines":[format!("PI_SUBAGENT_INSPECT_JSON:{}",serde_json::json!({"kind":"pi-subagents.inspect-reply","version":1,"requestId":requests[index].request_id,"asyncId":"run","childId":"step:0","messages":[{"role":"assistant","kind":"text","text":text}]}))]});
        h.trace.lock().unwrap().events.push(RuntimeEvent {
            observation: minipi_pi::instrumentation::RuntimeObservation::synthetic(),
            session_id: key.session.clone(),
            generation: lease.generation,
            kind: crate::pi::runtime::RuntimeEventKind::Record(crate::pi::protocol::decode_record(
                raw,
            )),
        });
        h.drain_runtime();
    };
    send(&mut h, 0, "good cached");
    let cancel = h
        .backend
        .command(Command::CancelSubagentInspection {
            lease: lease.clone(),
            request_id: requests[0].request_id.clone(),
        })
        .unwrap();
    h.worker.run_once();
    assert!(matches!(
        cancel.try_poll().unwrap(),
        RequestPoll::Ready(Ok(_))
    ));
    send(&mut h, 0, "late overwrite");
    send(&mut h, 1, "second reader");
    let c = h.worker.state.sessions[&key.session].conversation();
    assert_eq!(c.subagent_inspections.len(), 2);
    assert_eq!(
        c.subagent_inspections[0].reply.messages[0].text,
        "good cached"
    );
    assert_eq!(
        c.subagent_inspections[1].reply.messages[0].text,
        "second reader"
    );
}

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
        observation: minipi_pi::instrumentation::RuntimeObservation::synthetic(),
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
    assert!(
        h.backend.inner.command_started.lock().unwrap().is_empty(),
        "inspection terminal custody released"
    );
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
        observation: minipi_pi::instrumentation::RuntimeObservation::synthetic(),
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
            observation: minipi_pi::instrumentation::RuntimeObservation::synthetic(),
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
        observation: minipi_pi::instrumentation::RuntimeObservation::synthetic(),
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

#[test]
fn composer_command_discovery_is_a_real_generation_bound_read() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "composer-commands");
    seed(&mut h, &key);
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let before = h.command_count("prompt");
    let handle = h
        .backend
        .query(Query::SessionCommands {
            session: key.clone(),
        })
        .unwrap();
    h.worker.run_once();
    assert!(matches!(handle.try_poll().unwrap(), RequestPoll::Pending));
    let receipt = h.issued("get_commands");
    let raw = serde_json::json!({"type":"response","id":receipt,"command":"get_commands","success":true,"data":{"commands":[{"name":"help","source":"prompt"},{"name":"agent","source":"extension"},{"name":"help","source":"prompt"}]}});
    h.trace.lock().unwrap().events.push(RuntimeEvent {
        observation: minipi_pi::instrumentation::RuntimeObservation::synthetic(),
        session_id: key.session.clone(),
        generation: lease.generation,
        kind: crate::pi::runtime::RuntimeEventKind::Record(crate::pi::protocol::decode_record(raw)),
    });
    h.drain_runtime();
    assert!(
        matches!(handle.try_poll().unwrap(), RequestPoll::Ready(Ok(QueryResult::SessionCommands(names))) if names == vec!["agent", "help"])
    );
    assert_eq!(h.command_count("prompt"), before);
    let failure = h
        .backend
        .query(Query::SessionCommands {
            session: key.clone(),
        })
        .unwrap();
    h.worker.run_once();
    h.worker.expire_command_discoveries();
    h.worker.begin_retirement();
    assert!(matches!(
        failure.try_poll().unwrap(),
        RequestPoll::Ready(Err(BackendError {
            code: ErrorCode::Closed,
            ..
        }))
    ));
}

#[test]
fn composer_command_discovery_retries_runtime_contention_without_duplicate_dispatch() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "composer-contention");
    seed(&mut h, &key);
    let runtime = h.worker.state.runtime.test_runtime();
    let held = runtime.lock().unwrap();
    let handle = h
        .backend
        .query(Query::SessionCommands {
            session: key.clone(),
        })
        .unwrap();
    h.worker.run_once();
    assert!(matches!(handle.try_poll().unwrap(), RequestPoll::Pending));
    assert_eq!(h.command_count("get_commands"), 0);
    drop(held);
    h.worker.expire_command_discoveries();
    assert_eq!(h.command_count("get_commands"), 1);
    h.worker.expire_command_discoveries();
    assert_eq!(h.command_count("get_commands"), 1);
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let receipt = h.issued("get_commands");
    let response = crate::pi::protocol::decode_record(
        serde_json::json!({"type":"response", "id":receipt, "command":"get_commands", "success":true, "data":{"commands":[{"name":"skill:actual"}]}}),
    );
    h.trace.lock().unwrap().events.push(RuntimeEvent {
        observation: minipi_pi::instrumentation::RuntimeObservation::synthetic(),
        session_id: key.session.clone(),
        generation: lease.generation,
        kind: crate::pi::runtime::RuntimeEventKind::Record(response),
    });
    h.drain_runtime();
    assert!(
        matches!(handle.try_poll().unwrap(), RequestPoll::Ready(Ok(QueryResult::SessionCommands(names))) if names == vec!["skill:actual"])
    );
    assert_eq!(h.command_count("get_commands"), 1);
}

#[test]
fn composer_command_discovery_contention_deadline_and_retirement_never_send_late() {
    for retire in [false, true] {
        let mut h = harness();
        let key = open_and_attach(&mut h, "composer-expiry");
        seed(&mut h, &key);
        let runtime = h.worker.state.runtime.test_runtime();
        let held = runtime.lock().unwrap();
        let handle = h
            .backend
            .query(Query::SessionCommands { session: key })
            .unwrap();
        h.worker.run_once();
        assert!(matches!(handle.try_poll().unwrap(), RequestPoll::Pending));
        if retire {
            h.worker.begin_retirement();
        } else {
            h.worker
                .advance_command_discoveries(std::time::Instant::now() + Duration::from_secs(11));
        }
        let expected = if retire {
            ErrorCode::Closed
        } else {
            ErrorCode::DeadlineExceeded
        };
        assert!(
            matches!(handle.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == expected)
        );
        drop(held);
        h.worker.expire_command_discoveries();
        assert_eq!(h.command_count("get_commands"), 0);
    }
}

#[test]
fn composer_command_discovery_rechecks_actual_generation_before_retry() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "composer-generation");
    seed(&mut h, &key);
    let runtime = h.worker.state.runtime.test_runtime();
    let mut held = runtime.lock().unwrap();
    let handle = h
        .backend
        .query(Query::SessionCommands {
            session: key.clone(),
        })
        .unwrap();
    h.worker.run_once();
    assert!(matches!(handle.try_poll().unwrap(), RequestPoll::Pending));
    *held.running.get_mut(&key.session).unwrap() += 1;
    drop(held);
    h.worker.expire_command_discoveries();
    assert!(
        matches!(handle.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::StaleGeneration)
    );
    assert_eq!(h.command_count("get_commands"), 0);
}

#[test]
fn composer_command_discovery_ignores_foreign_generation_receipt_and_command() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "composer-correlation");
    seed(&mut h, &key);
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let handle = h
        .backend
        .query(Query::SessionCommands {
            session: key.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let receipt = h.issued("get_commands");
    let response = |command| {
        let crate::pi::protocol::DecodedRecord::Response(response) =
            crate::pi::protocol::decode_record(
                serde_json::json!({"type":"response", "id":receipt, "command":command, "success":true, "data":{"commands":[{"name":"actual"}]}}),
            )
        else {
            panic!("response")
        };
        minipi_agent::AgentResponse::from(response)
    };
    let actual = response("get_commands");
    h.worker
        .complete_command_discovery(&key.session, lease.generation + 1, &receipt, &actual);
    h.worker.complete_command_discovery(
        &SessionId("foreign".into()),
        lease.generation,
        &receipt,
        &actual,
    );
    h.worker
        .complete_command_discovery(&key.session, lease.generation, "foreign-receipt", &actual);
    h.worker.complete_command_discovery(
        &key.session,
        lease.generation,
        &receipt,
        &response("get_state"),
    );
    assert!(matches!(handle.try_poll().unwrap(), RequestPoll::Pending));
    h.worker
        .complete_command_discovery(&key.session, lease.generation, &receipt, &actual);
    assert!(
        matches!(handle.try_poll().unwrap(), RequestPoll::Ready(Ok(QueryResult::SessionCommands(names))) if names == vec!["actual"])
    );
    h.worker
        .complete_command_discovery(&key.session, lease.generation, &receipt, &actual);
    assert_eq!(h.command_count("get_commands"), 1);
}

#[test]
fn composer_command_discovery_mutation_busy_and_poison_are_terminal() {
    for poison in [false, true] {
        let mut h = harness();
        let key = open_and_attach(&mut h, "composer-terminal");
        if poison {
            seed(&mut h, &key);
            let runtime = h.worker.state.runtime.test_runtime();
            let _ = std::thread::spawn(move || {
                let _held = runtime.lock().unwrap();
                panic!("poison fixture");
            })
            .join();
        } // Without seed the initial prompt still owns the session.
        let handle = h
            .backend
            .query(Query::SessionCommands { session: key })
            .unwrap();
        h.worker.run_once();
        let expected = if poison {
            ErrorCode::WorkerFailed
        } else {
            ErrorCode::Busy
        };
        assert!(
            matches!(handle.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == expected)
        );
        h.worker.expire_command_discoveries();
        assert_eq!(h.command_count("get_commands"), 0);
    }
}

#[test]
fn composer_command_discovery_contention_has_bounded_capacity() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "composer-capacity");
    seed(&mut h, &key);
    let runtime = h.worker.state.runtime.test_runtime();
    let held = runtime.lock().unwrap();
    let mut handles = Vec::new();
    for _ in 0..64 {
        let handle = h
            .backend
            .query(Query::SessionCommands {
                session: key.clone(),
            })
            .unwrap();
        h.worker.run_once();
        assert!(matches!(handle.try_poll().unwrap(), RequestPoll::Pending));
        handles.push(handle);
    }
    let overflow = h
        .backend
        .query(Query::SessionCommands { session: key })
        .unwrap();
    h.worker.run_once();
    assert!(
        matches!(overflow.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Backpressure)
    );
    h.worker.begin_retirement();
    drop(held);
    h.worker.expire_command_discoveries();
    assert_eq!(h.command_count("get_commands"), 0);
}

#[test]
fn composer_command_discovery_retry_rechecks_lifecycle_and_transport_refusal() {
    for close in [false, true] {
        let mut h = harness();
        let key = open_and_attach(&mut h, "composer-retry-refusal");
        seed(&mut h, &key);
        let lease = h.worker.state.runtime.lease(&key.session).unwrap();
        let runtime = h.worker.state.runtime.test_runtime();
        let mut held = runtime.lock().unwrap();
        let handle = h
            .backend
            .query(Query::SessionCommands {
                session: key.clone(),
            })
            .unwrap();
        h.worker.run_once();
        assert!(matches!(handle.try_poll().unwrap(), RequestPoll::Pending));
        if close {
            h.worker
                .state
                .runtime
                .close_session(&key.session, Some(lease.generation));
        } else {
            held.send_error = Some(RuntimeCommandError::Backpressure {
                session_id: key.session.clone(),
                capacity: 1,
            });
        }
        drop(held);
        h.worker.expire_command_discoveries();
        let expected = if close {
            ErrorCode::Stopping
        } else {
            ErrorCode::Backpressure
        };
        assert!(
            matches!(handle.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == expected)
        );
        runtime.lock().unwrap().send_error = None;
        h.worker.expire_command_discoveries();
        assert_eq!(h.command_count("get_commands"), 0);
    }
}

#[test]
fn composer_command_discovery_preserves_host_receipt_for_wrong_command_runtime_event() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "composer-runtime-correlation");
    seed(&mut h, &key);
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let handle = h
        .backend
        .query(Query::SessionCommands {
            session: key.clone(),
        })
        .unwrap();
    h.worker.run_once();
    let receipt = h.issued("get_commands");
    for command in [Some("get_state"), None] {
        h.trace.lock().unwrap().events.push(RuntimeEvent {
            observation: minipi_pi::instrumentation::RuntimeObservation::synthetic(),
session_id: key.session.clone(),
            generation: lease.generation,
            kind: crate::pi::runtime::RuntimeEventKind::Record(crate::pi::protocol::decode_record(
                serde_json::json!({"type":"response", "id":receipt, "command":command, "success":true, "data":{"commands":[{"name":"wrong"}]}}),
            )),
        });
        h.drain_runtime();
        assert!(matches!(handle.try_poll().unwrap(), RequestPoll::Pending));
        assert!(
            h.worker
                .state
                .runtime
                .test_pending_command(&key.session, &receipt)
                .is_some(),
            "wrong command consumed discovery host receipt"
        );
        assert_eq!(h.command_count("get_commands"), 1);
    }
    let response = crate::pi::protocol::decode_record(
        serde_json::json!({"type":"response", "id":receipt, "command":"get_commands", "success":true, "data":{"commands":[{"name":"skill:actual"}]}}),
    );
    for _ in 0..2 {
        h.trace.lock().unwrap().events.push(RuntimeEvent {
            observation: minipi_pi::instrumentation::RuntimeObservation::synthetic(),
            session_id: key.session.clone(),
            generation: lease.generation,
            kind: crate::pi::runtime::RuntimeEventKind::Record(response.clone()),
        });
        h.drain_runtime();
        assert!(
            matches!(handle.try_poll().unwrap(), RequestPoll::Ready(Ok(QueryResult::SessionCommands(names))) if names == vec!["skill:actual"])
        );
        assert!(
            h.worker
                .state
                .runtime
                .test_pending_command(&key.session, &receipt)
                .is_none()
        );
        assert_eq!(h.command_count("get_commands"), 1);
    }
}

#[test]
fn legacy_inspection_wrong_command_runtime_event_retains_terminal_policy() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "legacy-runtime-correlation");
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
            request,
        })
        .unwrap();
    h.worker.run_once();
    let receipt = h.issued("get_commands");
    let before = h.command_count("prompt");
    h.trace.lock().unwrap().events.push(RuntimeEvent {
        observation: minipi_pi::instrumentation::RuntimeObservation::synthetic(),
session_id: key.session.clone(),
        generation: lease.generation,
        kind: crate::pi::runtime::RuntimeEventKind::Record(crate::pi::protocol::decode_record(
            serde_json::json!({"type":"response", "id":receipt, "command":"get_state", "success":true, "data":{"commands":[{"name":"subagents-inspect-rpc"}]}}),
        )),
    });
    h.drain_runtime();
    assert!(
        matches!(handle.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Unsupported)
    );
    assert!(
        h.worker
            .state
            .runtime
            .test_pending_command(&key.session, &receipt)
            .is_none()
    );
    assert_eq!(h.command_count("prompt"), before);
}

#[test]
fn observed_failed_attempt_does_not_follow_resumed_session_and_final_leaf_can_arrive_late() {
    use std::io::Write;

    use minipi_domain::session::subagents::observation::{ObservationEvent, ObservationInspection};
    let mut h = harness();
    let key = open_and_attach(&mut h, "attempt-history");
    let target = seed_observation(&mut h, &key, "epoch");
    let mut resumed_target = target.clone();
    resumed_target.identity.run_id = "resumed exact run".into();
    {
        let snapshot = h
            .worker
            .state
            .sessions
            .get_mut(&key.session)
            .unwrap()
            .conversation_mut()
            .subagent_observation
            .snapshot
            .as_mut()
            .unwrap();
        let mut resumed = snapshot.roots[0].clone();
        resumed.identity = resumed_target.identity.clone();
        snapshot.roots.push(resumed);
    }
    let path = h._dir.path().join("shared-attempts.jsonl");
    let mut file = std::fs::File::create(&path).unwrap();
    writeln!(
        file,
        "{}",
        serde_json::json!({"type":"session","version":3,"id":"child","cwd":h.project_root})
    )
    .unwrap();
    let record = |id: &str, parent: Option<&str>| serde_json::json!({"type":"message","id":id,"parentId":parent,"message":{"role":"assistant","content":id}});
    writeln!(file, "{}", record("start-A", None)).unwrap();
    let raw = serde_json::json!({"kind":"minipi.subagents.inspect-reply","version":1,"requestId":"original","target":target,"revision":1,
        "status":"failed","executionError":"Subagent timed out after 1800000ms.",
        "fields":{"task":"absent","transcript":"available","output":"absent"},
        "truncated":{"task":false,"messages":0,"transcript":false,"finalOutput":false},
        "history":{"version":1,"sessionId":"child","sessionFile":path,"entries":[],"leafId":null,"executionLeafId":"final-A",
            "truncated":{"earlier":true,"oversizedRecords":0,"malformedRecords":0,"partialRecords":0}}});
    let inspection = ObservationInspection {
        history: None,
        source: raw.to_string(),
        reply: serde_json::from_value(raw).unwrap(),
    };
    h.worker
        .state
        .sessions
        .get_mut(&key.session)
        .unwrap()
        .conversation_mut()
        .apply(crate::pi::protocol::PiEvent::Subagents(
            SubagentEvent::Observation(ObservationEvent::Inspection(Some(Box::new(inspection)))),
        ));
    register_seeded_readers(&mut h, &key);
    let refresh = |h: &mut Harness| {
        let lease = h.worker.state.runtime.lease(&key.session).unwrap();
        let request_id = h.worker.state.sessions[&key.session]
            .conversation()
            .subagent_observation
            .inspections
            .back()
            .unwrap()
            .reply
            .request_id
            .clone();
        h.worker.withdraw_child_reader(&lease, &request_id);
        let inspection = h
            .worker
            .state
            .sessions
            .get_mut(&key.session)
            .unwrap()
            .conversation_mut()
            .subagent_observation
            .inspections
            .back_mut()
            .unwrap();
        inspection.reply.request_id.push_str("_refresh");
        let mut source: serde_json::Value = serde_json::from_str(&inspection.source).unwrap();
        source["requestId"] = serde_json::json!(inspection.reply.request_id);
        inspection.source = source.to_string();
        let request = crate::domain::session::subagents::SubagentInspectionRequest::Observation(
            minipi_domain::session::subagents::observation::ObservationInspectRequest {
                request_id: inspection.reply.request_id.clone(),
                target: target.clone(),
                limit: 100,
            },
        );
        h.worker.register_child_reader(&lease, &request).unwrap();
    };
    let reconcile = |h: &mut Harness| {
        let mut changed = Vec::new();
        h.worker.tick_child_history(&mut changed);
        loop {
            let job = h.jobs.lock().unwrap().pop_front();
            if let Some(job) = job {
                job();
            } else {
                break;
            }
        }
        h.worker.tick_child_history(&mut changed);
    };
    reconcile(&mut h);
    assert!(
        h.worker.state.sessions[&key.session]
            .conversation()
            .subagent_observation
            .inspections
            .back()
            .unwrap()
            .history
            .is_none(),
        "missing final leaf is not a partial success"
    );
    writeln!(file, "{}", record("final-A", Some("start-A"))).unwrap();
    // A fresh correlated reader retries immediately; the native watcher remains
    // independently covered by append/watch tests.
    refresh(&mut h);
    reconcile(&mut h);
    let good = h.worker.state.sessions[&key.session]
        .conversation()
        .subagent_observation
        .inspections
        .back()
        .unwrap()
        .history
        .clone()
        .unwrap();
    assert_eq!(good.leaf_id.as_deref(), Some("final-A"));
    writeln!(file, "{}", record("resume-B", Some("final-A"))).unwrap();
    refresh(&mut h);
    reconcile(&mut h);
    let original = h.worker.state.sessions[&key.session]
        .conversation()
        .subagent_observation
        .inspections
        .back()
        .unwrap();
    assert_eq!(original.history.as_ref(), Some(&good));
    assert_eq!(
        original.reply.status,
        Some(minipi_domain::session::subagents::SubagentState::Failed)
    );
    assert!(
        original
            .reply
            .execution_error
            .as_ref()
            .unwrap()
            .contains("1800000ms")
    );
    // Both exact targets can observe the same physical file concurrently.
    // Equal labels and a shared session do not join their attempt boundaries.
    let mut resumed_raw: serde_json::Value = serde_json::from_str(&original.source).unwrap();
    resumed_raw["requestId"] = serde_json::json!("resumed");
    resumed_raw["target"] = serde_json::json!(resumed_target);
    resumed_raw["status"] =
        serde_json::json!(minipi_domain::session::subagents::SubagentState::Complete);
    resumed_raw["executionError"] = serde_json::Value::Null;
    resumed_raw["history"]["executionLeafId"] = serde_json::json!("resume-B");
    h.worker
        .state
        .sessions
        .get_mut(&key.session)
        .unwrap()
        .conversation_mut()
        .subagent_observation
        .inspections
        .push_front(ObservationInspection {
            history: None,
            source: resumed_raw.to_string(),
            reply: serde_json::from_value(resumed_raw).unwrap(),
        });
    register_seeded_readers(&mut h, &key);
    reconcile(&mut h);
    let inspections = &h.worker.state.sessions[&key.session]
        .conversation()
        .subagent_observation
        .inspections;
    let resumed = inspections.front().unwrap();
    assert_eq!(resumed.reply.target, resumed_target);
    assert_eq!(
        resumed.history.as_ref().unwrap().leaf_id.as_deref(),
        Some("resume-B")
    );
    assert_eq!(resumed.history.as_ref().unwrap().entries.len(), 3);
    assert_eq!(inspections.back().unwrap().history.as_ref(), Some(&good));
    // Withdraw/replacement may reuse last-good only for the exact boundary.
    // A replacement requesting the later attempt must not inherit A while its
    // own declared final commit is still missing.
    {
        let inspection = h
            .worker
            .state
            .sessions
            .get_mut(&key.session)
            .unwrap()
            .conversation_mut()
            .subagent_observation
            .inspections
            .back_mut()
            .unwrap();
        inspection.history = None;
        inspection.reply.history.as_mut().unwrap().execution_leaf_id = Some("final-B".into());
        let mut raw: serde_json::Value = serde_json::from_str(&inspection.source).unwrap();
        raw["history"]["executionLeafId"] = serde_json::json!("final-B");
        inspection.source = raw.to_string();
    }
    refresh(&mut h);
    reconcile(&mut h);
    let waiting = h.worker.state.sessions[&key.session]
        .conversation()
        .subagent_observation
        .inspections
        .back()
        .unwrap();
    assert!(
        waiting.history.is_none(),
        "different boundary cannot inherit A's retained batch"
    );
    assert!(
        waiting
            .reply
            .history
            .as_ref()
            .unwrap()
            .error
            .as_ref()
            .unwrap()
            .contains("Missing Pi session ancestor")
    );
    writeln!(file, "{}", record("final-B", Some("resume-B"))).unwrap();
    refresh(&mut h);
    reconcile(&mut h);
    let resumed = h.worker.state.sessions[&key.session]
        .conversation()
        .subagent_observation
        .inspections
        .back()
        .unwrap()
        .history
        .as_ref()
        .unwrap();
    assert_eq!(resumed.leaf_id.as_deref(), Some("final-B"));
    assert_eq!(resumed.entries.len(), 4);
    assert_eq!(good.entries.len(), 2, "A's frozen capture remains isolated");
}

#[test]
fn legacy_full_history_refresh_retains_success_and_rejects_foreign_identity() {
    use std::io::Write;

    use crate::domain::session::subagents::SubagentInspection;
    let mut h = harness();
    let key = open_and_attach(&mut h, "full-child-history");
    seed(&mut h, &key);
    let path = h._dir.path().join("exact-child.jsonl");
    let mut file = std::fs::File::create(&path).unwrap();
    writeln!(
        file,
        "{}",
        serde_json::json!({"type":"session","version":3,"id":"exact-child","cwd":h.project_root})
    )
    .unwrap();
    for n in 0..300usize {
        writeln!(file,"{}",serde_json::json!({"type":"message","id":format!("m{n}"),"parentId":n.checked_sub(1).map(|p|format!("m{p}")),"message":{"role":"user","content":"x".repeat(2048)}})).unwrap();
    }
    let source = serde_json::json!({"kind":"pi-subagents.inspect-reply","version":1,"requestId":"original","asyncId":"run","childId":"step:0","messages":[],"history":{"version":1,"sessionId":"exact-child","sessionFile":path,"entries":[],"leafId":null,"truncated":{"earlier":true,"oversizedRecords":0,"malformedRecords":0,"partialRecords":0}}});
    let inspection = SubagentInspection {
        reply: serde_json::from_value(source.clone()).unwrap(),
        source: source.to_string(),
        history: None,
    };
    h.worker
        .state
        .sessions
        .get_mut(&key.session)
        .unwrap()
        .conversation_mut()
        .subagent_inspections
        .push_back(inspection);
    register_seeded_readers(&mut h, &key);
    let mut changed = Vec::new();
    h.worker.tick_child_history(&mut changed);
    loop {
        let job = h.jobs.lock().unwrap().pop_front();
        match job {
            Some(job) => job(),
            None => break,
        }
    }
    h.worker.tick_child_history(&mut changed);
    let current = &h.worker.state.sessions[&key.session]
        .conversation()
        .subagent_inspections
        .back()
        .unwrap()
        .history;
    assert_eq!(current.as_ref().unwrap().entries.len(), 300);
    let good = current.clone();
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let request = crate::pi::protocol::subagents::new_inspection_request(
        "run".into(),
        Some("step:0".into()),
        100,
    )
    .unwrap();
    let request = crate::domain::session::subagents::SubagentInspectionRequest::Legacy(request);
    let mut foreign = lease.clone();
    foreign.generation += 1;
    assert!(
        h.worker
            .validate_child_inspection(&foreign, &request)
            .is_err()
    );
    let foreign_request = crate::pi::protocol::subagents::new_inspection_request(
        "foreign-run".into(),
        Some("step:0".into()),
        100,
    )
    .unwrap();
    assert!(
        h.worker
            .validate_child_inspection(
                &lease,
                &crate::domain::session::subagents::SubagentInspectionRequest::Legacy(
                    foreign_request
                )
            )
            .is_err()
    );
    // A new producer refresh must display the old full content while loading.
    let resource = h.worker.state.sessions.get_mut(&key.session).unwrap();
    let mut refresh = resource
        .conversation()
        .subagent_inspections
        .back()
        .unwrap()
        .clone();
    refresh.reply.request_id = "refresh".into();
    refresh.source = refresh.source.replace("original", "refresh");
    refresh.history = None;
    resource
        .conversation_mut()
        .subagent_inspections
        .push_back(refresh);
    register_seeded_readers(&mut h, &key);
    // Corrupt the header identity; failed read cannot replace successful evidence.
    std::fs::write(
        &path,
        "{\"type\":\"session\",\"version\":3,\"id\":\"foreign\",\"cwd\":\"/\"}\n",
    )
    .unwrap();
    h.worker.tick_child_history(&mut changed);
    assert_eq!(
        h.worker.state.sessions[&key.session]
            .conversation()
            .subagent_inspections
            .back()
            .unwrap()
            .history,
        good
    );
    loop {
        let job = h.jobs.lock().unwrap().pop_front();
        match job {
            Some(job) => job(),
            None => break,
        }
    }
    h.worker.tick_child_history(&mut changed);
    assert_eq!(
        h.worker.state.sessions[&key.session]
            .conversation()
            .subagent_inspections
            .back()
            .unwrap()
            .history,
        good
    );
}

#[test]
fn retained_child_histories_refresh_fairly_and_observed_epoch_rejects_late_reads() {
    use std::io::Write;

    use serde_json::json;

    use crate::domain::session::subagents::{
        SubagentInspection, observation::ObservationInspection,
    };
    let mut h = harness();
    let key = open_and_attach(&mut h, "interleaved-child-history");
    seed(&mut h, &key);
    let target = seed_observation(&mut h, &key, "epoch-a");
    let mut files = Vec::new();
    for index in 0..3 {
        let path = h._dir.path().join(format!("child-{index}.jsonl"));
        let mut file = std::fs::File::create(&path).unwrap();
        writeln!(
            file,
            "{}",
            json!({"type":"session","version":3,"id":format!("child-{index}"),"cwd":h.project_root})
        )
        .unwrap();
        writeln!(file, "{}", json!({"type":"message","id":"m0","parentId":null,"message":{"role":"user","content":format!("child {index}")}})).unwrap();
        for n in 1..300usize {
            writeln!(
                file,
                "{}",
                json!({"type":"message","id":format!("m{n}"),"parentId":format!("m{}",n-1),
                "message":{"role":"user","content":"x".repeat(2048)}})
            )
            .unwrap();
        }
        assert!(file.metadata().unwrap().len() > 256 * 1024);
        let history = json!({"version":1,"sessionId":format!("child-{index}"),"session_file":path,"entries":[],"leafId":null,
            "truncated":{"earlier":true,"oversizedRecords":0,"malformedRecords":0,"partialRecords":0}});
        let conversation = h
            .worker
            .state
            .sessions
            .get_mut(&key.session)
            .unwrap()
            .conversation_mut();
        if index < 2 {
            let source = json!({"kind":"pi-subagents.inspect-reply","version":1,"requestId":format!("request-{index}"),
                "asyncId":"run","childId":if index == 0 { None } else { Some("step:0") },"messages":[],"history":history});
            conversation
                .subagent_inspections
                .push_back(SubagentInspection {
                    reply: serde_json::from_value(source.clone()).unwrap(),
                    source: source.to_string(),
                    history: None,
                });
        } else {
            let source = json!({"kind":"minipi.subagents.inspect-reply","version":1,"requestId":"observed-request",
                "target":target,"revision":1,"messages":[],"history":history,
                "fields":{"task":"absent","transcript":"available","output":"absent"},
                "truncated":{"task":false,"messages":0,"transcript":true,"finalOutput":false}});
            conversation
                .subagent_observation
                .inspections
                .push_back(ObservationInspection {
                    reply: serde_json::from_value(source.clone()).unwrap(),
                    source: source.to_string(),
                    history: None,
                });
        }
        files.push(path);
    }
    register_seeded_readers(&mut h, &key);
    let mut changed = Vec::new();
    for revision in 0..3 {
        if revision > 0 {
            for (index, path) in files.iter().enumerate() {
                let mut file = std::fs::OpenOptions::new().append(true).open(path).unwrap();
                writeln!(file, "{}", json!({"type":"message","id":format!("m{}",299+revision),"parentId":format!("m{}",298+revision),
                    "message":{"role":"user","content":format!("child {index} revision {revision}")}})).unwrap();
            }
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            h.worker.tick_child_history(&mut changed);
            if h.jobs.lock().unwrap().len() == 3 {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "native history notifications timed out"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        // Finish the last child first, then interleave intake with the other workers.
        let mut jobs: Vec<_> = h.jobs.lock().unwrap().drain(..).collect();
        assert_eq!(jobs.len(), 3);
        while let Some(job) = jobs.pop() {
            job();
            h.worker.tick_child_history(&mut changed);
        }
        let conversation = h.worker.state.sessions[&key.session].conversation();
        let batches: Vec<_> = conversation
            .subagent_inspections
            .iter()
            .map(|i| i.history.as_ref().unwrap())
            .chain(
                conversation
                    .subagent_observation
                    .inspections
                    .iter()
                    .map(|i| i.history.as_ref().unwrap()),
            )
            .collect();
        assert_eq!(batches.len(), 3);
        for (index, batch) in batches.iter().enumerate() {
            assert_eq!(batch.entries.len(), revision + 300);
            assert_eq!(
                batch.entries[0].meta.raw["message"]["content"],
                format!("child {index}")
            );
        }
    }
    let mut final_file = std::fs::OpenOptions::new()
        .append(true)
        .open(&files[2])
        .unwrap();
    writeln!(
        final_file,
        "{}",
        json!({"type":"message","id":"m302","parentId":"m301",
        "message":{"role":"user","content":"must not enter replacement epoch"}})
    )
    .unwrap();
    drop(final_file);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        h.worker.tick_child_history(&mut changed);
        if !h.jobs.lock().unwrap().is_empty() {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "final native history notification timed out"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let jobs: Vec<_> = h.jobs.lock().unwrap().drain(..).collect();
    // Only the changed child needs a read; platforms may also emit an ambiguous
    // parent-directory event and reconcile its other explicitly registered paths.
    assert!((1..=3).contains(&jobs.len()));
    let stale = h.worker.state.sessions[&key.session]
        .conversation()
        .subagent_observation
        .inspections[0]
        .clone();
    seed_observation(&mut h, &key, "epoch-b");
    // Even a retained old inspection cannot admit a result in a replacement epoch.
    h.worker
        .state
        .sessions
        .get_mut(&key.session)
        .unwrap()
        .conversation_mut()
        .subagent_observation
        .inspections
        .push_back(stale.clone());
    for job in jobs {
        job();
    }
    h.worker.tick_child_history(&mut changed);
    assert_eq!(
        h.worker.state.sessions[&key.session]
            .conversation()
            .subagent_observation
            .inspections[0],
        stale
    );
}

#[test]
fn logged_deferred_inspection_error_and_expiry_preserve_original_terminal_metadata() {
    for expire in [false, true] {
        let mut h = harness();
        let key = open_and_attach(&mut h, "PRIVATE_INSPECTION");
        seed(&mut h, &key);
        let lease = h.worker.state.runtime.lease(&key.session).unwrap();
        let inspection = crate::pi::protocol::subagents::new_inspection_request(
            "run".into(),
            Some("step:0".into()),
            100,
        )
        .unwrap();
        let logs = tempdir().unwrap();
        let guard = minipi_logging::start(
            minipi_logging::LoggingOptions::new()
                .with_directory(logs.path())
                .unwrap()
                .with_filter("minipi=debug")
                .unwrap()
                .with_stderr(false),
        )
        .unwrap();
        let logger = guard.logger();
        let directory = logger.directory().unwrap().to_path_buf();
        h.worker.state.runtime.set_test_logger(logger.clone());
        let request = h
            .backend
            .command(Command::InspectSubagent {
                lease: lease.clone(),
                request: inspection,
            })
            .unwrap();
        h.worker.run_once();
        assert!(matches!(request.try_poll().unwrap(), RequestPoll::Pending));
        std::thread::sleep(Duration::from_millis(12));
        if expire {
            h.worker
                .expire_inspections(std::time::Instant::now() + Duration::from_secs(11));
        } else {
            let receipt = h.issued("get_commands");
            h.reply(&key, lease.generation, &receipt, false, None);
        }
        assert!(matches!(
            request.try_poll().unwrap(),
            RequestPoll::Ready(Err(_))
        ));
        for _ in 0..3 {
            h.worker
                .expire_inspections(std::time::Instant::now() + Duration::from_secs(11));
            let _ = request.try_poll().unwrap();
        }
        assert!(h.backend.inner.command_started.lock().unwrap().is_empty());
        assert!(guard.shutdown(Duration::from_millis(500)).is_completed());
        let context = serde_json::to_value(crate::instrumentation::request_context(
            &logger,
            request.id(),
        ))
        .unwrap();
        let mut records = Vec::new();
        for entry in fs::read_dir(directory).unwrap().flatten() {
            if entry.path().extension().is_some_and(|e| e == "jsonl") {
                let text = fs::read_to_string(entry.path()).unwrap();
                assert!(!text.contains("PRIVATE"));
                records.extend(
                    text.lines()
                        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()),
                );
            }
        }
        let own: Vec<_> = records
            .iter()
            .filter(|r| r["context"]["request_ref"] == context["request_ref"])
            .collect();
        assert_eq!(own.len(), 1);
        assert_eq!(own[0]["event"], "runtime.operation.failed");
        assert_eq!(own[0]["fields"]["operation"], "inspect");
        assert_eq!(own[0]["fields"]["result"], "failed");
        assert_eq!(own[0]["fields"]["effect"], "uncertain");
        assert!(own[0]["fields"]["duration_ms"].as_u64().unwrap() >= 12);
    }
}

#[test]
fn legacy_exact_reference_hydrates_child_metadata_and_original_tool_messages() {
    use std::io::Write;

    use crate::domain::session::subagents::SubagentInspection;
    let mut h = harness();
    let key = open_and_attach(&mut h, "original-child-schema");
    seed(&mut h, &key);
    let path = h._dir.path().join("original-child.jsonl");
    let mut file = std::fs::File::create(&path).unwrap();
    let records = serde_json::json!([
        {"type":"session","version":3,"id":"real-child","cwd":h.project_root},
        {"type":"model_change","id":"model","parentId":null,"provider":"child-provider","modelId":"child-model"},
        {"type":"thinking_level_change","id":"thinking","parentId":"model","thinkingLevel":"xhigh"},
        {"type":"message","id":"task","parentId":"thinking","message":{"role":"user","content":"delegated task"}},
        {"type":"message","id":"call","parentId":"task","message":{"role":"assistant","provider":"child-provider","model":"child-model","content":[{"type":"toolCall","id":"actual-call","name":"read","arguments":{"path":"src/file.rs"}}],"usage":{"input":1200,"cacheRead":300,"cacheWrite":100,"output":20}}},
        {"type":"message","id":"result","parentId":"call","message":{"role":"toolResult","toolCallId":"actual-call","toolName":"read","content":[{"type":"text","text":"first block"},{"type":"text","text":"second block"}],"isError":false,"durationMs":1240,"details":{"original":true}}}
    ]);
    for record in records.as_array().unwrap() {
        writeln!(file, "{record}").unwrap();
    }
    drop(file);
    let source = serde_json::json!({"kind":"pi-subagents.inspect-reply","version":1,"requestId":"original-schema","asyncId":"run","childId":"step:0","messages":[],"history":{"version":1,"sessionId":"real-child","sessionFile":path,"taskEntryId":"task","entries":[],"truncated":{"earlier":true,"oversizedRecords":0,"malformedRecords":0,"partialRecords":0}}});
    h.worker
        .state
        .sessions
        .get_mut(&key.session)
        .unwrap()
        .conversation_mut()
        .subagent_inspections
        .push_back(SubagentInspection {
            reply: serde_json::from_value(source.clone()).unwrap(),
            source: source.to_string(),
            history: None,
        });
    register_seeded_readers(&mut h, &key);
    let mut changed = Vec::new();
    h.worker.tick_child_history(&mut changed);
    while let Some(job) = h.jobs.lock().unwrap().pop_front() {
        job();
    }
    h.worker.tick_child_history(&mut changed);
    let inspection = h.worker.state.sessions[&key.session]
        .conversation()
        .subagent_inspections
        .back()
        .unwrap();
    let batch = inspection
        .history
        .clone()
        .expect("native child history must be hydrated, not text-only fallback");
    assert_eq!(
        inspection
            .reply
            .history
            .as_ref()
            .unwrap()
            .task_entry_id
            .as_deref(),
        Some("task")
    );
    let mut conversation = crate::domain::ConversationState::default();
    let _ = conversation.apply_history_batch(batch, crate::domain::HistoryApplyMode::Full);
    assert_eq!(
        conversation.current_provider.as_deref(),
        Some("child-provider")
    );
    assert_eq!(conversation.current_model.as_deref(), Some("child-model"));
    assert_eq!(
        conversation.current_thinking_level.as_deref(),
        Some("xhigh")
    );
    assert_eq!(conversation.context_tokens, Some(1600));
    let result = conversation
        .timeline
        .iter()
        .find_map(|item| match item {
            crate::domain::TimelineItem::HistoryMessage(message)
                if message.tool_call_id.as_deref() == Some("actual-call") =>
            {
                Some(message)
            }
            _ => None,
        })
        .unwrap();
    assert_eq!(
        result.blocks.len(),
        2,
        "one multi-block tool result, not two textual result rows"
    );
    assert_eq!(result.raw["details"]["original"], true);
    assert_eq!(result.raw["durationMs"], 1240);
}

#[test]
fn missing_active_port_refuses_without_discovery_and_keeps_passive_facts() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "passive-only");
    seed(&mut h, &key);
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    h.worker
        .state
        .runtime
        .test_runtime()
        .lock()
        .unwrap()
        .subagents_unavailable = true;
    let before = h.trace.lock().unwrap().commands.len();
    let request = minipi_domain::session::subagents::SubagentInspectRequest {
        request_id: "exact-request".into(),
        async_id: "run".into(),
        child_id: Some("step:0".into()),
        lines: 100,
    };
    let handle = h
        .backend
        .command(Command::InspectSubagent { lease, request })
        .unwrap();
    h.worker.run_once();
    assert!(matches!(
        handle.try_poll().unwrap(),
        RequestPoll::Ready(Err(BackendError {
            code: ErrorCode::Unsupported,
            ..
        }))
    ));
    assert_eq!(h.trace.lock().unwrap().commands.len(), before);
    assert!(
        h.worker.state.sessions[&key.session]
            .conversation()
            .subagents
            .is_some()
    );
}

#[test]
fn inspection_discovery_uses_typed_capability_and_ignores_opaque_inventory() {
    use minipi_agent::{
        AgentEnvelope, AgentEvent, AgentResponse, ResponsePayload,
        response::{CommandInventory, SessionOperation},
    };
    for supported in [false, true] {
        let mut h = harness();
        let key = open_and_attach(&mut h, "typed-capability");
        seed(&mut h, &key);
        let lease = h.worker.state.runtime.lease(&key.session).unwrap();
        let request = minipi_domain::session::subagents::SubagentInspectRequest {
            request_id: "preserved-request".into(),
            async_id: "run".into(),
            child_id: Some("step:0".into()),
            lines: 100,
        };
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
        h.trace.lock().unwrap().neutral_events.push(AgentEnvelope {
            session_id: key.session.clone(), generation: lease.generation, observation: minipi_agent::AgentObservation::synthetic(),
            kind: AgentEvent::Response(Box::new(AgentResponse {
                id: Some(receipt), command: Some(SessionOperation::DiscoverCommands), success: true, error: None, selection_metadata: None,
                payload: ResponsePayload::Commands(Ok(CommandInventory { subagents: minipi_agent::SubagentCapabilities { legacy_inspect: supported, ..Default::default() }, ..Default::default() })),
                output: Some(serde_json::json!({"commands":[{"name": if supported { "foreign" } else { "subagents-inspect-rpc" }, "source":"extension"}]})),
            })),
        });
        h.drain_runtime();
        if supported {
            assert!(
                matches!(handle.try_poll().unwrap(), RequestPoll::Ready(Ok(CommandResult::InspectionDispatched { request: returned, .. })) if returned == request)
            );
            assert_eq!(h.command_count("prompt"), before + 1);
        } else {
            assert!(matches!(
                handle.try_poll().unwrap(),
                RequestPoll::Ready(Err(BackendError {
                    code: ErrorCode::Unsupported,
                    ..
                }))
            ));
            assert_eq!(h.command_count("prompt"), before);
        }
    }
}

#[test]
fn raw_child_locator_alone_never_creates_a_capture_or_watch() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "raw-locator");
    seed(&mut h, &key);
    let lease = h.worker.state.runtime.lease(&key.session).unwrap();
    let path = h._dir.path().join("raw-child.jsonl");
    std::fs::write(
        &path,
        format!(
            "{}\n",
            serde_json::json!({"type":"session","version":3,"id":"child","cwd":h.project_root})
        ),
    )
    .unwrap();
    let raw = serde_json::json!({"kind":"pi-subagents.inspect-reply","version":1,"requestId":"raw-only","asyncId":"run","childId":"step:0","messages":[],"history":{"version":1,"sessionId":"child","sessionFile":path,"entries":[],"truncated":{"earlier":false,"oversizedRecords":0,"malformedRecords":0,"partialRecords":0}}});
    let reply = serde_json::from_value(raw.clone()).unwrap();
    h.worker
        .state
        .sessions
        .get_mut(&key.session)
        .unwrap()
        .conversation_mut()
        .subagent_inspections
        .push_back(minipi_domain::session::subagents::SubagentInspection {
            history: None,
            reply,
            source: raw.to_string(),
        });
    let request = minipi_domain::session::subagents::SubagentInspectionRequest::Legacy(
        minipi_domain::session::subagents::SubagentInspectRequest {
            request_id: "raw-only".into(),
            async_id: "run".into(),
            child_id: Some("step:0".into()),
            lines: 100,
        },
    );
    h.worker.register_child_reader(&lease, &request).unwrap();
    h.worker.tick_child_history(&mut Vec::new());
    assert!(h.jobs.lock().unwrap().is_empty());
    assert!(
        h.worker.state.sessions[&key.session]
            .conversation()
            .subagent_inspections
            .back()
            .unwrap()
            .history
            .is_none()
    );
}
