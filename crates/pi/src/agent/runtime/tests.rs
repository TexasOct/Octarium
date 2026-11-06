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
