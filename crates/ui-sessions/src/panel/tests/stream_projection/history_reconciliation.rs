//! History replay, provider errors, and activity-state reconciliation.

use super::*;

#[test]
fn tagged_thinking_survives_real_wire_stream_end_and_saved_history() {
    use crate::{
        domain::{ConversationPhase, HistoryApplyMode},
        pi::{
            history::entry::decode_history_batch,
            protocol::{DecodedRecord, decode_record},
        },
    };
    let mut r = resource(vec![]);
    let mut p = Presentation::default();
    let apply_wire = |r: &mut SessionResource, raw| {
        let DecodedRecord::Event(event) = decode_record(raw) else {
            panic!("expected event")
        };
        apply_pi_event(r, (*event).into());
    };
    apply_wire(
        &mut r,
        json!({"type":"message_start","message":{"role":"assistant","content":[]}}),
    );
    let mut text = String::new();
    let mut thought_key = None;
    for delta in ["<thi", "nking>**plan**\n\t详情", "</thin", "king>answer"] {
        text.push_str(delta);
        apply_wire(
            &mut r,
            json!({"type":"message_update","assistantMessageEvent":{
            "type":"text_delta","contentIndex":0,"delta":delta}}),
        );
        p.update(&r, |_, _| true);
        assert!(!recovered(&p).contains('<'));
        if let Some(row) = p.rows.iter().find(|row| {
            matches!(&row.body, DisplayBody::Information(info)
            if info.kind == projection::InformationKind::Thinking)
        }) {
            assert_eq!(*thought_key.get_or_insert(row.key), row.key);
        }
    }
    let raw =
        json!({"role":"assistant","content":[{"type":"text","text":text}],"stopReason":"stop"});
    apply_wire(&mut r, json!({"type":"message_end","message":raw}));
    apply_wire(&mut r, json!({"type":"agent_settled"}));
    p.update(&r, |_, _| true);
    assert_eq!(r.conversation().phase, ConversationPhase::Settled);
    assert_eq!(
        p.rows
            .iter()
            .filter(|row| matches!(
                &row.body,
                DisplayBody::Prose { .. } | DisplayBody::Information(_)
            ))
            .count(),
        2
    );
    assert_eq!(p.rows[0].key, thought_key.unwrap());
    assert_eq!(recovered(&p), "**plan**\n\t详情\nanswer");
    let keys: Vec<_> = p
        .rows
        .iter()
        .filter(|row| {
            matches!(
                &row.body,
                DisplayBody::Prose { .. } | DisplayBody::Information(_)
            )
        })
        .map(|row| row.key)
        .collect();
    r.conversation_mut().apply_history_batch(
        decode_history_batch(json!({"entries":[{
        "type":"message","id":"tagged","message":raw}],"leafId":"tagged"})),
        HistoryApplyMode::Full,
    );
    p.update(&r, |_, _| true);
    assert_eq!(
        p.rows
            .iter()
            .filter(|row| matches!(
                &row.body,
                DisplayBody::Prose { .. } | DisplayBody::Information(_)
            ))
            .map(|row| row.key)
            .collect::<Vec<_>>(),
        keys
    );
    let mut reopened = Presentation::default();
    reopened.update(&r, |_, _| true);
    assert_eq!(recovered(&reopened), recovered(&p));
    let TimelineItem::HistoryMessage(message) = &r.conversation().timeline[0] else {
        panic!("history")
    };
    assert_eq!(message.raw, raw);
    assert_eq!(message.blocks, vec![ContentBlock::Text(text)]);
}

#[test]
fn provider_error_is_visible_after_empty_thinking_and_history_reconciliation() {
    use crate::{
        domain::{ConversationPhase, HistoryApplyMode},
        pi::history::entry::decode_history_batch,
    };
    let raw = json!({"role":"assistant","content":[{"type":"thinking","thinking":""}],
        "stopReason":"error","errorMessage":"\tUpstream HTTP/2 stream failed\n"});
    let mut r = resource(vec![]);
    apply_pi_event(
        &mut r,
        (PiEvent::MessageEnd {
            message: crate::pi::protocol::normalize_message(raw.clone()),
        })
        .into(),
    );
    apply_pi_event(&mut r, (PiEvent::AgentSettled).into());
    let mut p = Presentation::default();
    assert!(p.update(&r, |_, _| true));
    assert_eq!(
        p.rows.len(),
        1,
        "blank failed generation needs a visible error row"
    );
    assert_eq!(recovered(&p), "\tUpstream HTTP/2 stream failed\n");
    assert_eq!(r.conversation().phase, ConversationPhase::Failed);
    let key = p.rows[0].key;
    assert!(!p.update(&r, |_, _| true));

    r.conversation_mut().apply_history_batch(
        decode_history_batch(
            json!({"entries":[{"type":"message","id":"failure","message":raw}],"leafId":"failure"}),
        ),
        HistoryApplyMode::Full,
    );
    p.update(&r, |_, _| true);
    assert_eq!(
        p.rows.len(),
        1,
        "persisted/live replacement must not duplicate the error"
    );
    assert_eq!(p.rows[0].key, key);
    assert_eq!(recovered(&p), "\tUpstream HTTP/2 stream failed\n");
}

#[test]
fn provider_error_retains_partial_output_and_never_pairs_an_unexecuted_tool() {
    use projection::InformationKind;
    let raw = json!({"role":"assistant","stopReason":"error","errorMessage":"stream failed",
        "content":[{"type":"text","text":"partial answer"},
            {"type":"toolCall","id":"unfinished","name":"apply_patch","arguments":{"input":"*** Begin Patch"}}]});
    let r = resource(vec![TimelineItem::HistoryMessage(
        crate::pi::protocol::normalize_message(raw.clone()),
    )]);
    let mut p = Presentation::default();
    p.update(&r, |_, _| true);
    assert_eq!(p.rows.len(), 3);
    assert!(matches!(&p.rows[0].body, DisplayBody::Prose { .. }));
    assert!(matches!(&p.rows[1].body, DisplayBody::Information(info)
        if info.kind == InformationKind::Tool && info.state.is_none()));
    assert!(matches!(&p.rows[2].body, DisplayBody::Information(info)
        if info.kind == InformationKind::MessageError && !info.expandable));
    assert_eq!(pairs(&p), 0);
    assert!(recovered(&p).starts_with("partial answer\n"));
    assert!(recovered(&p).ends_with("stream failed"));
    let TimelineItem::HistoryMessage(message) = &r.conversation().timeline[0] else {
        unreachable!()
    };
    assert_eq!(message.raw, raw);
}

#[test]
fn provider_error_without_reason_stays_visible_and_abort_remains_separate() {
    use projection::InformationKind;
    for error in [json!(null), json!(""), json!(" \n\t")] {
        let r = resource(vec![TimelineItem::Message(
            crate::pi::protocol::normalize_message(
                json!({"role":"assistant","content":[],"stopReason":"error","errorMessage":error}),
            ),
        )]);
        let mut p = Presentation::default();
        p.update(&r, |_, _| true);
        assert_eq!(p.rows.len(), 1);
        assert!(matches!(&p.rows[0].body, DisplayBody::Information(info)
            if info.kind == InformationKind::MessageError && !info.expandable));
    }
    let r = resource(vec![TimelineItem::Message(
        crate::pi::protocol::normalize_message(
            json!({"role":"assistant","content":[],"stopReason":"aborted","errorMessage":"cancelled"}),
        ),
    )]);
    let mut p = Presentation::default();
    p.update(&r, |_, _| true);
    assert!(p.rows.is_empty());
}

#[test]
fn empty_tool_result_displays_its_error_message_and_failed_state() {
    let r = resource(vec![
        call("failed"),
        TimelineItem::HistoryMessage(crate::pi::protocol::normalize_message(
            json!({"role":"toolResult","toolCallId":"failed","toolName":"read","content":[],
            "errorMessage":"\tfile unavailable\n"}),
        )),
    ]);
    let mut p = Presentation::default();
    p.update(&r, |_, _| true);
    assert_eq!(pairs(&p), 1);
    assert!(matches!(&p.rows[0].body, DisplayBody::Information(info)
        if info.sections.iter().filter(|section| section.kind == SectionKind::Output)
            .flat_map(|section| &section.contents).any(|content| content.text.as_ref() == "\tfile unavailable\n")));
    // Source inspection may follow Output; it must not become the error body.
    assert!(matches!(&p.rows[0].body, DisplayBody::Information(info)
        if info.state == Some(crate::domain::ActivityState::Failed)));
}

#[test]
fn typed_snapshot_keeps_interleaved_native_previews_and_tool_in_receive_order() {
    use minipi_api::{BackendId, ServiceId, SessionKey, WorkspaceKey};
    use minipi_domain::{session::event::SessionEvent, workspace::WorkspaceId};

    use crate::transcript_input::TranscriptRead;

    let backend = BackendId::parse("chronology").unwrap();
    let key = SessionKey {
        workspace: WorkspaceKey {
            backend: backend.clone(),
            workspace: WorkspaceId::parse("chronology").unwrap(),
        },
        session: SessionId::new("projection"),
    };
    let service = ServiceId { backend, epoch: 1 };
    let snapshot = |resource: &SessionResource| {
        minipi_backend::backend::session_snapshot(resource, &key, &service, None, None, None, false)
    };
    let identified = |id: &str, block| {
        let mut message = NormalizedMessage::new(MessageRole::Assistant, vec![block], json!({}));
        message.producer_message_id = Some(id.into());
        message
    };
    let mut r = resource(vec![]);
    let mut p = Presentation::default();
    r.apply_session_event(SessionEvent::MessageStart {
        message: identified("thinking", ContentBlock::Thinking("first".into())),
    });
    let first = snapshot(&r);
    p.update_read(TranscriptRead::from_snapshot(&first), |_, _| true);
    let thinking_key = p.rows[0].key;
    r.apply_session_event(SessionEvent::ToolStart {
        tool_call_id: "middle".into(),
        tool_name: "read".into(),
        args: json!({"path":"file"}),
    });
    r.apply_session_event(SessionEvent::MessageStart {
        message: identified("commentary", ContentBlock::Text("after tool".into())),
    });
    let interleaved = snapshot(&r);
    assert_eq!(interleaved.conversation.suspended_streams.len(), 1);
    p.update_read(TranscriptRead::from_snapshot(&interleaved), |_, _| true);
    let content_keys = |presentation: &Presentation| {
        presentation
            .rows
            .iter()
            .filter(|row| !matches!(row.body, DisplayBody::LiveWorkTimer))
            .map(|row| row.key)
            .collect::<Vec<_>>()
    };
    assert!(
        p.rows
            .iter()
            .any(|row| matches!(row.body, DisplayBody::LiveWorkTimer))
    );
    assert_eq!(content_keys(&p).len(), 3);
    assert_eq!(p.rows[0].key, thinking_key);
    assert!(
        matches!(&p.rows[1].body, DisplayBody::Information(info) if info.kind.is_tool()),
        "actual tool stays between thinking and commentary"
    );
    let keys = content_keys(&p);
    r.apply_session_event(SessionEvent::MessageEnd {
        message: identified("commentary", ContentBlock::Text("final commentary".into())),
    });
    r.apply_session_event(SessionEvent::MessageEnd {
        message: identified("thinking", ContentBlock::Thinking("final thinking".into())),
    });
    let completed = snapshot(&r);
    p.update_read(TranscriptRead::from_snapshot(&completed), |_, _| true);
    assert_eq!(content_keys(&p), keys);
    assert!(matches!(&p.rows[1].body, DisplayBody::Information(info) if info.kind.is_tool()));
    assert!(
        matches!(&completed.conversation.timeline[0], TimelineItem::Message(message) if message.producer_message_id.as_deref() == Some("commentary")),
        "presentation must not reorder stored completion receipts"
    );
}

#[test]
fn tool_activity_updates_headers_without_reformatting_history() {
    use crate::domain::ActivityState;
    let mut r = resource(vec![call("live")]);
    let mut p = Presentation::default();
    p.update(&r, |_, _| true);
    let key = p.rows[0].key;
    let formatted = p.formatted_atoms();
    let matched = p.matched_atoms();
    let state = |p: &Presentation| match &p.rows[0].body {
        DisplayBody::Information(info) => info.state,
        _ => panic!("expected a tool row"),
    };
    assert_eq!(state(&p), None);
    apply_pi_event(
        &mut r,
        (PiEvent::ToolStart {
            tool_call_id: "live".into(),
            tool_name: "read".into(),
            args: json!({"path":"/repo/live.rs"}),
        })
        .into(),
    );
    assert!(p.update(&r, |_, _| true));
    assert_eq!(state(&p), Some(ActivityState::Running));
    assert_eq!(p.rows[0].key, key);
    assert_eq!(
        (p.formatted_atoms(), p.matched_atoms()),
        (formatted, matched)
    );
    apply_pi_event(
        &mut r,
        (PiEvent::ToolEnd {
            tool_call_id: "live".into(),
            tool_name: "read".into(),
            result: json!({"content":[{"type":"text","text":"missing file"}]}),
            is_error: true,
            execution_duration: None,
        })
        .into(),
    );
    assert!(p.update(&r, |_, _| true));
    assert_eq!(state(&p), Some(ActivityState::Failed));
    assert_eq!(p.rows[0].key, key);
    assert_eq!(
        (p.formatted_atoms(), p.matched_atoms()),
        (formatted, matched)
    );
    assert!(!p.update(&r, |_, _| true));
}

#[test]
fn restored_tool_results_supply_success_failure_and_terminal_input() {
    use crate::domain::ActivityState;
    let TimelineItem::Message(mut failed) = result("failed") else {
        unreachable!()
    };
    failed.is_error = true;
    let bash = TimelineItem::Message(NormalizedMessage::new(
        MessageRole::BashExecution,
        vec![ContentBlock::Text("  result\n\toutput\n".into())],
        json!({"role":"bashExecution","command":"printf 'result'"}),
    ));
    let r = resource(vec![
        call("ok"),
        result("ok"),
        call("failed"),
        TimelineItem::Message(failed),
        bash,
    ]);
    let mut p = Presentation::default();
    p.update(&r, |_, _| true);
    let states: Vec<_> = p
        .rows
        .iter()
        .map(|row| match &row.body {
            DisplayBody::Information(info) => info.state,
            _ => None,
        })
        .collect();
    assert_eq!(
        states,
        vec![
            Some(ActivityState::Succeeded),
            Some(ActivityState::Failed),
            Some(ActivityState::Succeeded)
        ]
    );
    let DisplayBody::Information(bash) = &p.rows[2].body else {
        unreachable!()
    };
    assert_eq!(bash.label.as_deref(), Some("bash"));
    assert_eq!(bash.sections[0].kind, SectionKind::Input);
    assert_eq!(
        bash.sections[0].contents[0].text.as_ref(),
        "printf 'result'"
    );
    assert_eq!(bash.sections[1].kind, SectionKind::Output);
    assert_eq!(
        bash.sections[1].contents[0].text.as_ref(),
        "  result\n\toutput\n"
    );
}

#[test]
fn standalone_terminal_status_uses_exit_code_and_cancellation_without_changing_source() {
    use crate::domain::ActivityState;
    for (raw, details, aborted, expected) in [
        (json!({"exitCode":0}), None, false, ActivityState::Succeeded),
        (json!({"exitCode":1}), None, false, ActivityState::Failed),
        (
            json!({}),
            Some(json!({"exitCode":2})),
            false,
            ActivityState::Failed,
        ),
        (
            json!({}),
            Some(json!({"exitCode":3})),
            false,
            ActivityState::Failed,
        ),
        (
            json!({"cancelled":true}),
            None,
            false,
            ActivityState::Cancelled,
        ),
        (json!({}), None, true, ActivityState::Cancelled),
    ] {
        let mut message = NormalizedMessage::new(
            MessageRole::BashExecution,
            vec![ContentBlock::Text("\tcomplete original output\n".into())],
            raw.clone(),
        );
        message.details = details;
        if aborted {
            message.stop_reason = Some("aborted".into());
        }
        minipi_pi::tools::annotate(&mut message);
        let r = resource(vec![TimelineItem::HistoryMessage(message.clone())]);
        let mut p = Presentation::default();
        p.update(&r, |_, _| true);
        let DisplayBody::Information(info) = &p.rows[0].body else {
            unreachable!()
        };
        assert_eq!(info.state, Some(expected));
        assert_eq!(info.error, expected == ActivityState::Failed);
        assert_eq!(
            info.sections[0].contents[0].text.as_ref(),
            "\tcomplete original output\n"
        );
        assert_eq!(
            r.conversation().timeline[0],
            TimelineItem::HistoryMessage(message)
        );
    }
}
