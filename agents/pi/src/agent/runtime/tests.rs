use octarium_agent_protocol::{AgentLaunchRequest, ThinkingLevel};
use serde_json::json;

use super::*;
use crate::protocol::{RpcResponse, decode_record};

fn response(raw: serde_json::Value) -> RpcResponse {
    match decode_record(raw) {
        DecodedRecord::Response(response) => response,
        _ => panic!("response fixture"),
    }
}
fn event(kind: RuntimeEventKind) -> RuntimeEvent {
    RuntimeEvent {
        session_id: SessionId::new("owner"),
        generation: 9,
        observation: octarium_agent_protocol::AgentObservation::synthetic(),
        kind,
    }
}

#[test]
fn accepted_operation_decodes_commandless_and_mislabelled_answers_without_losing_claims() {
    for claimed in [None, Some("get_entries")] {
        let mut raw = json!({"type":"response","id":"original","success":true,"data":{"sessionId":"owner","model":{"provider":"p","id":"m","name":"M","reasoning":false},"thinkingLevel":"future"}});
        if let Some(claimed) = claimed {
            raw["command"] = claimed.into();
        }
        let result = normalize_response(response(raw), Some("get_state"));
        assert_eq!(result.id.as_deref(), Some("original"));
        assert_eq!(result.command.as_deref(), claimed);
        let ResponsePayload::Selection(Ok(selection)) = result.payload else {
            panic!("accepted verb must own decoding")
        };
        assert_eq!(
            selection.thinking_level,
            Some(ThinkingLevel::Unknown("future".into()))
        );
        assert_eq!(
            (selection.is_streaming, selection.is_compacting),
            (None, None)
        );
        assert!(
            result.output.is_none(),
            "wire selection is not a second projection route"
        );
    }
    let malformed = normalize_response(
        response(
            json!({"type":"response","success":true,"data":{"sessionId":"foreign","model":42}}),
        ),
        Some("get_state"),
    );
    assert!(matches!(
        malformed.payload,
        ResponsePayload::Selection(Err(_))
    ));
    assert_eq!(
        malformed.selection_metadata.unwrap().session_id.as_deref(),
        Some("foreign")
    );
}

#[test]
fn foreign_liveness_is_rejected_before_identity_erasing_domain_conversion() {
    let incoming = event(RuntimeEventKind::Record(decode_record(
        json!({"type":"extension_ui_request","method":"setStatus","statusKey":"octarium-session-liveness","statusText":json!({"kind":"octarium.session-liveness","version":1,"sessionId":"foreign","active":false,"subagentsRegistered":true}).to_string()}),
    )));
    assert!(
        matches!(&incoming.kind, RuntimeEventKind::Record(DecodedRecord::Event(pi)) if matches!(pi.as_ref(), PiEvent::SessionLiveness { .. }))
    );
    let observation = incoming.observation.clone();
    let normalized = AgentEnvelope::from(incoming);
    assert_eq!(normalized.kind, AgentEvent::ForeignSession);
    assert_eq!(normalized.observation, observation);
    assert_eq!(normalized.generation, 9);
}

#[test]
fn malformed_and_future_records_keep_their_diagnostics_and_generation() {
    let raw = json!({"type":"future_agent_event","details":[1,2]});
    let future = AgentEnvelope::from(event(RuntimeEventKind::Record(decode_record(raw.clone()))));
    assert_eq!(
        future.kind,
        AgentEvent::Session(crate::protocol::unknown_session_event(raw))
    );
    let malformed = AgentEnvelope::from(event(RuntimeEventKind::MalformedRecord {
        line: "broken source".into(),
        error: "invalid JSON".into(),
    }));
    assert!(
        matches!(malformed.kind, AgentEvent::MalformedRecord { line, error } if line == "broken source" && error == "invalid JSON")
    );
    assert_eq!(malformed.generation, 9);
}

#[cfg(unix)]
#[test]
fn neutral_host_correlates_commandless_process_responses_and_wakes_after_enqueue() {
    use std::{
        os::unix::fs::PermissionsExt,
        sync::{Arc, mpsc},
        time::Instant,
    };
    let directory = tempfile::tempdir().unwrap();
    let script = directory.path().join("runtime");
    std::fs::write(&script, format!("#!/usr/bin/env python3\nimport sys,json\nfor line in sys.stdin:\n command=json.loads(line)\n print(json.dumps({{'type':'response','id':command['id'],'success':True,'data':{{'sessionId':'native-owner','sessionFile':{},'model':{{'provider':'p','id':'m','name':'M','reasoning':False}},'thinkingLevel':'off','isStreaming':False}}}}),flush=True)\n", json!(directory.path().join("native.jsonl").to_str().unwrap()))).unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut host = RuntimeSupervisor::new(script);
    let (wake, ready) = mpsc::channel();
    AgentRuntimeHost::set_event_ready_wake(
        &mut host,
        Some(Arc::new(move || {
            let _ = wake.send(());
        })),
    );
    let mut launch = AgentLaunchRequest::new(SessionId::new("owner"), directory.path());
    launch.storage_root = Some(directory.path().join("sessions"));
    let generation = AgentRuntimeHost::start(&mut host, launch).unwrap();
    assert_eq!(generation.native.session_id.0, "native-owner");
    let receipt = AgentRuntimeHost::send(
        &mut host,
        &SessionId::new("owner"),
        SessionIntent::ReadSelection,
    )
    .unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    let result = loop {
        ready
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .unwrap();
        let batch = AgentRuntimeHost::poll(&mut host);
        if let Some(result) = batch.into_iter().find_map(|e| match e.kind {
            AgentEvent::Response(result) => Some((e.generation, result)),
            _ => None,
        }) {
            break result;
        }
    };
    assert_eq!(result.0, generation.generation);
    assert_eq!(result.1.id.as_deref(), Some(receipt.as_str()));
    assert!(result.1.command.is_none());
    assert!(
        matches!(result.1.payload, ResponsePayload::Selection(Ok(selection)) if selection.is_streaming == Some(false) && selection.is_compacting.is_none())
    );
    let outcome = AgentRuntimeHost::stop(
        &mut host,
        &SessionId::new("owner"),
        Duration::from_millis(50),
    );
    assert!(outcome.is_terminal());
    let _ = AgentRuntimeHost::poll(&mut host);
    assert!(host.agent_pending.is_empty());
}

#[cfg(unix)]
#[test]
fn late_history_receipt_crosses_another_pi_process_stdout_lane() {
    use std::{
        os::unix::fs::PermissionsExt,
        sync::{Arc, mpsc},
        time::Instant,
    };

    use octarium_agent_protocol::{HistoryAnchor, SessionOperation};

    let directory = tempfile::tempdir().unwrap();
    let script = directory.path().join("runtime");
    std::fs::write(&script, r#"#!/usr/bin/env python3
import json, os, sys
for line in sys.stdin:
    command = json.loads(line)
    if command['type'] == 'get_state':
        data = {'sessionId': str(os.getpid()), 'sessionFile': '/tmp/fixture-' + str(os.getpid()) + '.jsonl', 'isStreaming': False}
    elif command['type'] == 'get_entries':
        data = {'entries': []}
    else:
        continue
    print(json.dumps({'type':'response','id':command['id'],'success':True,'data':data}), flush=True)
"#).unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut host = RuntimeSupervisor::new(script);
    let (wake, ready) = mpsc::channel();
    AgentRuntimeHost::set_event_ready_wake(
        &mut host,
        Some(Arc::new(move || {
            let _ = wake.send(());
        })),
    );
    let a = SessionId::new("a");
    let b = SessionId::new("b");
    let mut start = |session: &SessionId| {
        let mut launch = AgentLaunchRequest::new(session.clone(), directory.path());
        launch.storage_root = Some(directory.path().join("sessions"));
        AgentRuntimeHost::start(&mut host, launch)
            .unwrap()
            .generation
    };
    let a_generation = start(&a);
    let b_generation = start(&b);
    AgentRuntimeHost::poll(&mut host);
    while ready.try_recv().is_ok() {}
    let read = SessionIntent::ReadHistory {
        anchor: HistoryAnchor::Head,
    };
    let a_receipt = AgentRuntimeHost::send(&mut host, &a, read.clone()).unwrap();
    ready.recv_timeout(Duration::from_secs(3)).unwrap();
    let b_receipt = AgentRuntimeHost::send(&mut host, &b, read).unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    let b_reply = loop {
        if let Some(reply) = host.take_history_response(&b, b_generation, b_receipt.as_str()) {
            break reply;
        }
        assert!(
            Instant::now() < deadline,
            "targeted receive did not deliver B's receipt"
        );
        let _ = ready.recv_timeout(Duration::from_millis(5));
    };
    assert!(b_reply.is_history_response(&b, b_generation, b_receipt.as_str()));
    assert!(matches!(b_reply.kind, AgentEvent::Response(reply)
        if reply.command == Some(SessionOperation::ReadHistory)
            && matches!(&reply.payload, ResponsePayload::History(Some(batch)) if batch.entries.is_empty())));
    assert!(
        host.take_history_response(&b, b_generation, b_receipt.as_str())
            .is_none()
    );
    let remaining = AgentRuntimeHost::poll(&mut host);
    assert!(remaining.iter().any(|event| event.session_id == a && event.generation == a_generation
        && matches!(&event.kind, AgentEvent::Response(reply) if reply.id.as_deref() == Some(a_receipt.as_str()))));
    for session in [&a, &b] {
        assert!(
            AgentRuntimeHost::stop(&mut host, session, Duration::from_millis(50)).is_terminal()
        );
    }
}

#[cfg(unix)]
#[test]
fn neutral_host_preserves_stdout_observations_across_native_start_confirmation() {
    use std::{
        os::unix::fs::PermissionsExt,
        sync::{Arc, mpsc},
        time::Instant,
    };

    use octarium_domain::session::{event::SessionEvent, message::ContentBlock};

    let directory = tempfile::tempdir().unwrap();
    let session_file = directory.path().join("native.jsonl");
    let script = directory.path().join("runtime");
    // One response payload serves both receipts; only the id differs per command.
    let source = r#"#!/usr/bin/env python3
import json, sys
response = {
    "type": "response",
    "success": True,
    "data": {
        "sessionId": "fixture-native",
        "sessionFile": %SESSION_FILE%,
        "model": {"provider": "p", "id": "m", "name": "M", "reasoning": False},
        "thinkingLevel": "off",
        "isStreaming": False,
    },
}
seen = 0
for line in sys.stdin:
    command = json.loads(line)
    if command.get("type") != "get_state":
        continue
    seen += 1
    text = "fixture-pre-confirmation" if seen == 1 else "fixture-post-confirmation"
    print(json.dumps({"type": "message_start", "message": {
        "role": "user",
        "content": [{"type": "text", "text": text}],
        "timestamp": 1,
    }}), flush=True)
    response["id"] = command["id"]
    print(json.dumps(response), flush=True)
"#;
    std::fs::write(
        &script,
        source.replace(
            "%SESSION_FILE%",
            &json!(session_file.to_str().unwrap()).to_string(),
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut host = RuntimeSupervisor::new(script);
    let (wake, ready) = mpsc::channel();
    AgentRuntimeHost::set_event_ready_wake(
        &mut host,
        Some(Arc::new(move || {
            let _ = wake.send(());
        })),
    );
    let owner = SessionId::new("owner");
    let mut launch = AgentLaunchRequest::new(owner.clone(), directory.path());
    launch.storage_root = Some(directory.path().join("sessions"));
    let started = AgentRuntimeHost::start(&mut host, launch).unwrap();
    assert_eq!(started.native.session_id.0, "fixture-native");
    assert_eq!(
        started.native.locator.as_file(),
        Some(session_file.as_path())
    );
    // Sent only after startup consumed its own get_state reply from the same pipe.
    let receipt = AgentRuntimeHost::send(&mut host, &owner, SessionIntent::ReadSelection).unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut envelopes = Vec::new();
    loop {
        ready
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .unwrap();
        let mut batch = AgentRuntimeHost::poll(&mut host);
        let received = batch.iter().any(|envelope| {
            matches!(&envelope.kind,
                AgentEvent::Response(response)
                    if response.id.as_deref() == Some(receipt.as_str()))
        });
        envelopes.append(&mut batch);
        if received {
            break;
        }
    }
    let mut starts = Vec::new();
    let mut responses = Vec::new();
    for envelope in envelopes {
        match envelope.kind {
            AgentEvent::Session(SessionEvent::MessageStart { message }) => starts.push((
                envelope.session_id,
                envelope.generation,
                envelope.observation,
                message,
            )),
            AgentEvent::Response(response) => {
                responses.push((envelope.session_id, envelope.generation, response))
            }
            _ => {}
        }
    }
    assert_eq!(
        responses.len(),
        1,
        "the startup handshake reply must not reach the neutral stream"
    );
    let (response_session, response_generation, response) = &responses[0];
    assert_eq!(response_session, &owner);
    assert_eq!(*response_generation, started.generation);
    assert_eq!(response.id.as_deref(), Some(receipt.as_str()));
    assert!(response.command.is_none());
    assert!(matches!(
        &response.payload,
        ResponsePayload::Selection(Ok(_))
    ));
    assert_eq!(
        starts.len(),
        2,
        "each stdout message_start must be delivered exactly once"
    );
    let texts: Vec<_> = starts
        .iter()
        .map(|(_, _, _, message)| match message.content_blocks() {
            [ContentBlock::Text(text)] => text.clone(),
            blocks => panic!("fixture text observation became {blocks:?}"),
        })
        .collect();
    assert_eq!(
        texts,
        ["fixture-pre-confirmation", "fixture-post-confirmation"]
    );
    for (session, generation, observation, message) in &starts {
        assert_eq!(session, &owner);
        assert_eq!(*generation, started.generation);
        assert!(observation.is_stdout());
        assert!(message.producer_message_id.is_none());
    }
    assert_ne!(
        starts[0].2, starts[1].2,
        "the two stdout records must keep distinct observations"
    );
    assert!(
        AgentRuntimeHost::poll(&mut host).is_empty(),
        "polling after the receipt must not duplicate stdout observations"
    );
    let outcome = AgentRuntimeHost::stop(&mut host, &owner, Duration::from_millis(50));
    assert!(outcome.is_terminal());
    let _ = AgentRuntimeHost::poll(&mut host);
    assert!(host.agent_pending.is_empty());
}

#[test]
fn canonical_pi_start_refuses_foreign_native_reference_before_process_start() {
    let directory = tempfile::tempdir().unwrap();
    let mut host = RuntimeSupervisor::new(directory.path().join("must-not-spawn"));
    let id = SessionId::new("opaque-owner");
    let request = AgentLaunchRequest::new(id.clone(), directory.path()).resuming(
        octarium_agent_protocol::NativeSessionRef::opaque("memory", "thread:雪"),
    );
    let error = AgentRuntimeHost::start(&mut host, request).unwrap_err();
    assert!(
        matches!(error, AgentStartError::InvalidResume { detail } if detail == "Pi requires a file-backed resume reference")
    );
    assert_eq!(
        AgentRuntimeHost::status(&host, &id),
        AgentStatus::NotRunning
    );
    assert!(AgentRuntimeHost::poll(&mut host).is_empty());
}

#[test]
fn command_inventory_is_typed_and_observation_preserves_native_owner_for_routing() {
    let result = normalize_response(
        response(
            json!({"type":"response","command":"get_commands","success":true,"data":{"commands":[{"name":"octarium-subagents-inspect","source":"extension"}]}}),
        ),
        Some("get_commands"),
    );
    assert!(
        result.output.is_none(),
        "raw inventory is not a second authority route"
    );
    assert!(
        matches!(result.payload, ResponsePayload::Commands(Ok(inventory)) if inventory.subagents.inspect && !inventory.subagents.steer)
    );
    let incoming = event(RuntimeEventKind::Record(decode_record(
        json!({"type":"extension_ui_request","method":"setWidget","widgetKey":"octarium-subagents-control","widgetLines":[format!("OCTARIUM_SUBAGENTS_CONTROL_JSON:{}", json!({"kind":"octarium.subagents.control-reply","version":1,"requestId":"original","target":{"ownerSessionUuid":"foreign","providerId":"pi-subagents","runId":"r","nodeId":"n","epoch":"e"},"state":"unknown"}))]}),
    )));
    assert!(matches!(
        incoming.kind,
        RuntimeEventKind::Record(DecodedRecord::Event(_))
    ));
    assert!(matches!(AgentEnvelope::from(incoming).kind,
        AgentEvent::Session(octarium_domain::session::event::SessionEvent::Subagents(
            octarium_domain::session::subagents::SubagentEvent::Observation(
                octarium_domain::session::subagents::observation::ObservationEvent::Control(Some(receipt))
            )
        )) if receipt.target.identity.owner_session_uuid == "foreign"
    ));
}
