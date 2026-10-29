//! Actual Backend admission/projection with no Pi wire record in the event path.
use minipi_agent::{
    AgentEnvelope, AgentEvent, AgentResponse, ResponsePayload, SessionSelection,
    response::SelectionMetadata,
};

use super::*;

fn deliver_neutral(h: &mut Harness, events: Vec<AgentEnvelope>) {
    h.worker.inner.pump();
    h.trace.lock().unwrap().neutral_events.extend(events);
    h.worker.state.runtime.request_poll();
    h.run_jobs();
    h.worker.state.runtime.drain(Duration::from_secs(10));
    h.worker.inner.pump();
}
fn envelope(key: &minipi_api::SessionKey, generation: u64, kind: AgentEvent) -> AgentEnvelope {
    AgentEnvelope {
        session_id: key.session.clone(),
        generation,
        observation: minipi_agent::AgentObservation::synthetic(),
        kind,
    }
}
fn selection(request: String, id: &str) -> AgentResponse {
    AgentResponse {
        id: Some(request),
        command: None,
        success: true,
        error: None,
        payload: ResponsePayload::Selection(Ok(SessionSelection {
            session_id: id.into(),
            model: Some(minipi_agent::AvailableModel {
                provider: "neutral".into(),
                id: "chosen".into(),
                name: "Chosen".into(),
                reasoning: false,
                metadata: Default::default(),
            }),
            thinking_level: Some(minipi_agent::ThinkingLevel::Off),
            is_streaming: Some(false),
            is_compacting: None,
            ..Default::default()
        })),
        selection_metadata: Some(SelectionMetadata {
            session_id: Some(id.into()),
            name: Some(Some("Confirmed neutral title".into())),
            file: None,
        }),
        output: None,
    }
}

#[test]
fn normalized_commandless_selection_adopts_once_and_preserves_missing_activity_flags() {
    let (mut h, key, generation) = started_for_projection();
    h.settle_attached_settings(&key);
    let request = h
        .worker
        .state
        .runtime
        .send_command(&key.session, minipi_agent::SessionIntent::ReadSelection)
        .unwrap();
    h.worker
        .state
        .sessions
        .get_mut(&key.session)
        .unwrap()
        .set_runtime_state(crate::domain::RuntimeState::Starting);
    let response = selection(request.clone(), &key.session.0);
    let before = h.command_count("get_available_thinking_levels");
    deliver_neutral(
        &mut h,
        vec![envelope(
            &key,
            generation,
            AgentEvent::Response(Box::new(response.clone())),
        )],
    );
    let resource = &h.worker.state.sessions[&key.session];
    assert_eq!(
        resource
            .settings
            .confirmed
            .as_ref()
            .unwrap()
            .model
            .as_ref()
            .unwrap()
            .id,
        "chosen"
    );
    assert_eq!(
        resource.settings.confirmed.as_ref().unwrap().is_compacting,
        None
    );
    assert_eq!(
        resource.runtime_state(),
        &crate::domain::RuntimeState::Starting,
        "missing flag cannot prove idleness"
    );
    assert!(
        h.worker
            .state
            .runtime
            .test_pending_command(&key.session, &request)
            .is_none()
    );
    assert_eq!(h.command_count("get_available_thinking_levels"), before + 1);
    deliver_neutral(
        &mut h,
        vec![envelope(
            &key,
            generation,
            AgentEvent::Response(Box::new(response)),
        )],
    );
    assert_eq!(
        h.command_count("get_available_thinking_levels"),
        before + 1,
        "duplicate cannot re-adopt or send another read"
    );
}

#[test]
fn normalized_foreign_identity_quarantines_stale_context_but_stale_generation_cannot_consume_receipt()
 {
    for malformed in [true, false] {
        let (mut h, key, generation) = started_for_projection();
        h.settle_attached_settings(&key);
        let request = h
            .worker
            .state
            .runtime
            .send_command(&key.session, minipi_agent::SessionIntent::ReadSelection)
            .unwrap();
        let settings = &mut h
            .worker
            .state
            .sessions
            .get_mut(&key.session)
            .unwrap()
            .settings;
        settings.context += 1;
        let mut response = selection(request.clone(), "foreign");
        if malformed {
            response.payload = ResponsePayload::Selection(Err("malformed effective model".into()));
        } else {
            // A typed adapter need not provide the supplemental malformed-data metadata.
            response.selection_metadata = None;
        }
        deliver_neutral(
            &mut h,
            vec![envelope(
                &key,
                generation + 1,
                AgentEvent::Response(Box::new(response.clone())),
            )],
        );
        assert!(
            h.worker
                .state
                .runtime
                .test_pending_command(&key.session, &request)
                .is_some()
        );
        assert!(!matches!(
            h.worker.state.sessions[&key.session].runtime_state(),
            crate::domain::RuntimeState::Crashed { .. }
        ));
        deliver_neutral(
            &mut h,
            vec![envelope(
                &key,
                generation,
                AgentEvent::Response(Box::new(response)),
            )],
        );
        assert!(matches!(
            h.worker.state.sessions[&key.session].runtime_state(),
            crate::domain::RuntimeState::Crashed { .. }
        ));
        assert!(
            !h.worker.state.sessions[&key.session]
                .settings
                .runtime_confirmed
        );
        assert!(
            h.worker
                .state
                .runtime
                .test_pending_command(&key.session, &request)
                .is_none()
        );
        assert!(
            h.worker
                .state
                .runtime
                .runtime_intent_guard(&key.session)
                .is_err()
        );
    }
}

#[test]
fn normalized_malformed_unknown_and_foreign_events_respect_original_generation_and_draft() {
    let (mut h, key, generation) = started_for_projection();
    h.settle_attached_settings(&key);
    h.worker
        .state
        .sessions
        .get_mut(&key.session)
        .unwrap()
        .drafts_mut()
        .prompt = "keep me".into();
    let before = h.worker.state.sessions[&key.session]
        .conversation()
        .timeline
        .len();
    let retained_before = h.worker.state.sessions[&key.session].has_retained_work();
    deliver_neutral(
        &mut h,
        vec![
            envelope(
                &key,
                generation + 1,
                AgentEvent::MalformedRecord {
                    line: "stale line".into(),
                    error: "stale decode".into(),
                },
            ),
            envelope(&key, generation, AgentEvent::ForeignSession),
            envelope(
                &key,
                generation,
                AgentEvent::MalformedRecord {
                    line: "current line".into(),
                    error: "current decode".into(),
                },
            ),
            envelope(
                &key,
                generation,
                AgentEvent::Session(minipi_domain::session::event::SessionEvent::Unknown(
                    json!({"type":"future","payload":"retained"}),
                )),
            ),
        ],
    );
    let resource = &h.worker.state.sessions[&key.session];
    assert_eq!(resource.drafts().prompt, "keep me");
    let added = format!("{:?}", &resource.conversation().timeline[before..]);
    assert!(added.contains("current line") && added.contains("retained"));
    assert!(!added.contains("stale line"));
    assert_eq!(resource.has_retained_work(), retained_before);
}

#[test]
fn typed_selection_without_supplemental_metadata_projects_summary_only_in_current_context() {
    let (mut h, key, generation) = started_for_projection();
    h.settle_attached_settings(&key);
    let original = h.worker.state.sessions[&key.session].summary().clone();
    let request = h
        .worker
        .state
        .runtime
        .send_command(&key.session, minipi_agent::SessionIntent::ReadSelection)
        .unwrap();
    let mut response = selection(request.clone(), &key.session.0);
    response.selection_metadata = None;
    let ResponsePayload::Selection(Ok(snapshot)) = &mut response.payload else {
        unreachable!()
    };
    snapshot.session_name = Some("Typed title".into());
    snapshot.session_file = Some("/memory/typed-history".into());
    deliver_neutral(
        &mut h,
        vec![envelope(
            &key,
            generation + 1,
            AgentEvent::Response(Box::new(response.clone())),
        )],
    );
    assert_eq!(
        h.worker.state.sessions[&key.session].summary().name,
        original.name
    );
    assert_eq!(
        h.worker.state.sessions[&key.session].summary().session_file,
        original.session_file
    );
    assert!(
        h.worker
            .state
            .runtime
            .test_pending_command(&key.session, &request)
            .is_some()
    );
    h.worker
        .state
        .sessions
        .get_mut(&key.session)
        .unwrap()
        .settings
        .context += 1;
    deliver_neutral(
        &mut h,
        vec![envelope(
            &key,
            generation,
            AgentEvent::Response(Box::new(response.clone())),
        )],
    );
    assert_eq!(
        h.worker.state.sessions[&key.session].summary().name,
        original.name
    );
    assert_eq!(
        h.worker.state.sessions[&key.session].summary().session_file,
        original.session_file
    );
    let context = h.worker.state.sessions[&key.session].settings.context;
    h.worker
        .state
        .runtime
        .set_settings_context(&key.session, context);
    let request = h
        .worker
        .state
        .runtime
        .send_command(&key.session, minipi_agent::SessionIntent::ReadSelection)
        .unwrap();
    response.id = Some(request);
    deliver_neutral(
        &mut h,
        vec![envelope(
            &key,
            generation,
            AgentEvent::Response(Box::new(response.clone())),
        )],
    );
    let public = h.backend.snapshot_subscribe(vec![], None).unwrap().snapshot;
    let summary = &public
        .sessions
        .iter()
        .find(|session| session.key == key)
        .unwrap()
        .summary;
    assert_eq!(summary.name.as_deref(), Some("Typed title"));
    assert_eq!(
        summary.session_file.as_deref(),
        Some(std::path::Path::new("/memory/typed-history"))
    );
    // A confirmed unnamed session clears the title; absence of a new file
    // retains the already known file, matching existing get-state semantics.
    let request = h
        .worker
        .state
        .runtime
        .send_command(&key.session, minipi_agent::SessionIntent::ReadSelection)
        .unwrap();
    response.id = Some(request);
    let ResponsePayload::Selection(Ok(snapshot)) = &mut response.payload else {
        unreachable!()
    };
    snapshot.session_name = None;
    snapshot.session_file = None;
    deliver_neutral(
        &mut h,
        vec![envelope(
            &key,
            generation,
            AgentEvent::Response(Box::new(response)),
        )],
    );
    let summary = h.worker.state.sessions[&key.session].summary();
    assert!(summary.name.is_none());
    assert_eq!(
        summary.session_file.as_deref(),
        Some(std::path::Path::new("/memory/typed-history"))
    );
}
