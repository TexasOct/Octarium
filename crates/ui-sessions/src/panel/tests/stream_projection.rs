//! Backend-backed projection scenarios belong to the session integration layer.
use projection::{DisplayBody, Presentation, SectionKind};
use serde_json::json;

use super::stream_adapters::{LegacyPresentation, apply_pi_event, normalize_items};
use crate::{
    domain::{
        DiagnosticOrigin, MarkerKind, RuntimeState, SessionId, SessionSummary, TimelineItem,
        TimelineMarker, TimelineSource, UnknownTimelineItem,
        session::message::{
            ContentBlock, ExtensionNotificationLevel, MessageDelta, MessageRole, MessageVisibility,
            NormalizedMessage, PayloadCoverage,
        },
    },
    panel::stream::presentation as projection,
    pi::protocol::PiEvent,
    sessions::SessionResource,
};

fn resource(items: Vec<TimelineItem>) -> SessionResource {
    let mut resource = SessionResource::new(SessionSummary {
        id: SessionId::new("projection"),
        session_file: None,
        workspace_root: "/workspace".into(),
        name: None,
        first_message: None,
        name_display: None,
        last_activity: 0,
        runtime_state: RuntimeState::Idle,
        unread_activity: false,
    });
    resource.conversation_mut().timeline = normalize_items(items);
    resource
}
fn call(id: &str) -> TimelineItem {
    TimelineItem::Message(NormalizedMessage::new(
        MessageRole::Assistant,
        vec![ContentBlock::ToolCall {
            id: id.into(),
            name: "read".into(),
            arguments: json!({"path":format!("/repo/{id}.rs")}),
            argument_buffer: String::new(),
        }],
        json!({"role":"assistant"}),
    ))
}
fn result(id: &str) -> TimelineItem {
    let mut message = NormalizedMessage::new(
        MessageRole::ToolResult,
        vec![ContentBlock::Text(format!("output {id}"))],
        json!({"role":"toolResult"}),
    );
    message.tool_call_id = Some(id.into());
    message.tool_name = Some("read".into());
    TimelineItem::Message(message)
}
fn pairs(p: &Presentation) -> usize {
    p.rows.iter().filter(|r| matches!(&r.body, DisplayBody::Information(info) if info.sections.iter().any(|s| s.kind == SectionKind::Input) && info.sections.iter().any(|s| s.kind == SectionKind::Output))).count()
}
fn recovered(p: &Presentation) -> String {
    p.rows
        .iter()
        .flat_map(|r| match &r.body {
            DisplayBody::Information(info) => info
                .sections
                .iter()
                .flat_map(|s| s.contents.iter())
                .map(|c| c.text.to_string())
                .collect::<Vec<_>>(),
            DisplayBody::Prose { blocks, .. } => blocks
                .iter()
                .filter_map(|b| b.text.as_ref().map(|t| t.to_string()))
                .collect(),
            _ => vec![],
        })
        .collect::<Vec<_>>()
        .join("\n")
}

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

#[test]
fn exact_id_pairs_recover_full_input_output_and_source_locations() {
    let r = resource(vec![
        call("a"),
        call("b"),
        result("b"),
        result("a"),
        result("absent"),
    ]);
    let mut p = Presentation::default();
    p.update(&r, |_, _| true);
    assert_eq!(p.rows.len(), 3);
    assert_eq!(pairs(&p), 2);
    assert_eq!(p.source_location(0, 0), Some((0, Some(SectionKind::Input))));
    assert_eq!(
        p.source_location(3, 0),
        Some((0, Some(SectionKind::Output)))
    );
    assert_eq!(
        p.source_location(2, 0),
        Some((1, Some(SectionKind::Output)))
    );
    let recovered = recovered(&p);
    for text in ["/repo/a.rs", "/repo/b.rs", "output b", "output absent"] {
        assert_eq!(recovered.matches(text).count(), 1, "{text}");
    }
    assert_eq!(
        recovered.lines().filter(|line| *line == "output a").count(),
        1
    );
    assert_ne!(p.rows[0].key, p.rows[1].key);
}

#[test]
fn missing_empty_whitespace_duplicate_and_preceding_ids_never_associate() {
    for items in [
        vec![call(""), result("")],
        vec![call(" "), result(" ")],
        vec![result("a"), call("a")],
        vec![call("a"), call("a"), result("a")],
        vec![call("a"), result("a"), result("a")],
        vec![call("a"), result("A")],
        vec![call(" a"), result("a")],
    ] {
        let count = items.len();
        let r = resource(items);
        let mut p = Presentation::default();
        p.update(&r, |_, _| true);
        assert_eq!(pairs(&p), 0);
        assert_eq!(p.rows.len(), count);
        for source in 0..count {
            assert!(p.source_location(source, 0).is_some());
        }
    }
    let r = resource(vec![call(" a"), result(" a")]);
    let mut p = Presentation::default();
    p.update(&r, |_, _| true);
    assert_eq!(pairs(&p), 1, "exact original nonempty strings remain valid");
}

#[test]
fn every_nonoperation_kind_is_a_boundary_even_inside_a_message() {
    let blocks = [
        ContentBlock::Text("prose".into()),
        ContentBlock::Thinking("thought".into()),
        ContentBlock::Thinking(String::new()),
        ContentBlock::Thinking(" \n\t".into()),
        ContentBlock::Image {
            mime_type: Some("image/png".into()),
            data: None,
        },
        ContentBlock::Unknown(json!({"x":1})),
    ];
    let mut boundaries: Vec<_> = blocks
        .into_iter()
        .map(|block| {
            TimelineItem::Message(NormalizedMessage::new(
                MessageRole::Assistant,
                vec![block],
                json!({"role":"assistant"}),
            ))
        })
        .collect();
    for role in [
        MessageRole::User,
        MessageRole::System,
        MessageRole::BashExecution,
        MessageRole::Custom("custom".into()),
    ] {
        boundaries.push(TimelineItem::Message(NormalizedMessage::new(
            role,
            vec![ContentBlock::Text("boundary".into())],
            json!({"role":"boundary"}),
        )));
    }
    boundaries.extend([
        TimelineItem::Notification {
            message: "notice".into(),
            level: ExtensionNotificationLevel::Info,
        },
        TimelineItem::Diagnostic {
            message: "error".into(),
            origin: DiagnosticOrigin::Unspecified,
        },
        TimelineItem::Unknown(UnknownTimelineItem {
            source_entry_id: None,
            label: "raw".into(),
            raw: json!({}),
            source: TimelineSource::Live,
        }),
        TimelineItem::Marker(TimelineMarker {
            id: "marker".into(),
            kind: MarkerKind::ModelChange,
            title: "changed".into(),
            detail: None,
            state: None,
            raw: None,
            source: TimelineSource::Live,
        }),
    ]);
    for boundary in boundaries {
        let r = resource(vec![
            call("a"),
            boundary,
            result("a"),
            call("b"),
            result("b"),
        ]);
        let mut p = Presentation::default();
        p.update(&r, |_, _| true);
        assert_eq!(pairs(&p), 1, "unrelated valid b pair stays available");
        assert_ne!(
            p.source_location(0, 0).unwrap().0,
            p.source_location(2, 0).unwrap().0
        );
    }
    let TimelineItem::Message(mut mixed) = call("a") else {
        unreachable!()
    };
    mixed
        .blocks
        .push(ContentBlock::Text("intervening prose".into()));
    mixed.blocks.extend(match call("b") {
        TimelineItem::Message(m) => m.blocks.clone(),
        _ => unreachable!(),
    });
    let r = resource(vec![TimelineItem::Message(mixed), result("a"), result("b")]);
    let mut p = Presentation::default();
    p.update(&r, |_, _| true);
    assert_eq!(pairs(&p), 1);
    assert_eq!(p.source_location(0, 2), Some((2, Some(SectionKind::Input))));
    assert_eq!(
        p.source_location(2, 0),
        Some((2, Some(SectionKind::Output)))
    );
    assert!(recovered(&p).contains("intervening prose"));
}

#[test]
fn duplicates_anywhere_in_visible_projection_invalidate_immediately() {
    let mut r = resource(vec![call("a"), result("a")]);
    let mut p = Presentation::default();
    p.update(&r, |_, _| true);
    let input_key = p.rows[0].key;
    r.conversation_mut().timeline.extend([
        TimelineItem::Diagnostic {
            message: "boundary".into(),
            origin: DiagnosticOrigin::Unspecified,
        },
        call("a"),
    ]);
    p.update(&r, |_, _| false);
    assert_eq!(pairs(&p), 0);
    assert_eq!(p.rows.len(), 4);
    assert_eq!(p.rows[0].key, input_key);
    assert!(recovered(&p).contains("output a"));
    let mut hidden = match call("a") {
        TimelineItem::Message(m) => m,
        _ => unreachable!(),
    };
    hidden.visibility = MessageVisibility::Hidden;
    let r = resource(vec![call("a"), result("a"), TimelineItem::Message(hidden)]);
    let mut p = Presentation::default();
    p.update(&r, |_, _| true);
    assert_eq!(pairs(&p), 1);
}

#[test]
fn boundary_role_duplicate_calls_invalidate_existing_pairs() {
    for role in [
        MessageRole::User,
        MessageRole::System,
        MessageRole::Custom("provider".into()),
        MessageRole::ToolResult,
    ] {
        let mut r = resource(vec![call("a"), result("a")]);
        let mut p = Presentation::default();
        p.update(&r, |_, _| true);
        assert_eq!(pairs(&p), 1);
        let TimelineItem::Message(mut duplicate) = call("a") else {
            unreachable!()
        };
        duplicate.role = role;
        r.conversation_mut()
            .timeline
            .push(TimelineItem::Message(duplicate));
        p.update(&r, |_, _| false);
        assert_eq!(pairs(&p), 0, "duplicate calls count even on boundary roles");
        assert!(p.source_location(1, 0).is_some());
        assert!(p.source_location(2, 0).is_some());
        assert!(recovered(&p).contains("output a"));
    }
}

#[test]
fn streamed_boundary_duplicate_invalidates_pair_on_sparse_content_update() {
    let mut r = resource(vec![call("a")]);
    let mut p = Presentation::default();
    let mut start = NormalizedMessage::new(
        MessageRole::ToolResult,
        vec![ContentBlock::Text("first".into())],
        json!({"role":"toolResult"}),
    );
    start.tool_call_id = Some("a".into());
    start.tool_name = Some("read".into());
    apply_pi_event(&mut r, (PiEvent::MessageStart { message: start }).into());
    p.update(&r, |_, _| true);
    assert_eq!(pairs(&p), 1);
    apply_pi_event(
        &mut r,
        (PiEvent::MessageUpdate {
            delta: MessageDelta::ToolStart {
                index: 7,
                id: "a".into(),
                name: "read".into(),
            },
        })
        .into(),
    );
    p.update(&r, |_, _| false);
    assert_eq!(pairs(&p), 0);
    assert_eq!(p.rows.len(), 2);
    assert!(recovered(&p).contains("first"));
    assert!(p.rows[1].sources.iter().any(|s| s.block_index == 7));
}

#[test]
fn deferred_pairing_keeps_all_content_and_revalidates_at_latest() {
    let r = resource(vec![call("a"), result("a")]);
    let mut p = Presentation::default();
    p.update(&r, |_, _| false);
    assert!(p.pending);
    assert_eq!(p.rows.len(), 2);
    assert!(recovered(&p).contains("output a"));
    p.update(&r, |_, _| true);
    assert!(!p.pending);
    assert_eq!(p.rows.len(), 1);
}

#[test]
fn unique_history_correspondence_survives_insertion_and_live_history_origin() {
    let mut r = resource(vec![call("a"), call("b")]);
    let mut p = Presentation::default();
    p.update(&r, |_, _| true);
    let old: Vec<_> = p.rows.iter().map(|r| r.key).collect();
    r.conversation_mut().timeline = normalize_items(vec![
        TimelineItem::Diagnostic {
            message: "new".into(),
            origin: DiagnosticOrigin::Unspecified,
        },
        match call("b") {
            TimelineItem::Message(m) => TimelineItem::HistoryMessage(m),
            _ => unreachable!(),
        },
        call("a"),
    ]);
    p.update(&r, |_, _| true);
    assert_eq!(p.rows[1].key, old[1]);
    assert_eq!(p.rows[2].key, old[0]);
    let source_keys: std::collections::HashSet<_> = p
        .rows
        .iter()
        .flat_map(|r| r.sources.iter().map(|s| s.key))
        .collect();
    assert_eq!(source_keys.len(), 3);
}

#[test]
fn repeated_replacement_candidates_get_fresh_collapsed_identities() {
    let mut r = resource(vec![call("same"), call("same"), call("unique")]);
    let mut p = Presentation::default();
    p.update(&r, |_, _| true);
    let keys: Vec<_> = p.rows.iter().map(|r| r.key).collect();
    r.conversation_mut().timeline =
        normalize_items(vec![call("unique"), call("same"), call("same")]);
    p.update(&r, |_, _| true);
    assert_eq!(p.rows[0].key, keys[2]);
    assert!(!keys.contains(&p.rows[1].key));
    assert!(!keys.contains(&p.rows[2].key));
}

#[test]
fn sparse_stream_indexes_id_changes_and_batched_settlement_preserve_only_verified_keys() {
    let mut r = resource(vec![]);
    r.attach_runtime(1).unwrap();
    let mut p = Presentation::default();
    apply_pi_event(&mut r, (PiEvent::AgentStart).into());
    apply_pi_event(
        &mut r,
        (PiEvent::MessageUpdate {
            delta: MessageDelta::Thinking {
                index: 3,
                delta: "thought".into(),
            },
        })
        .into(),
    );
    apply_pi_event(
        &mut r,
        (PiEvent::MessageUpdate {
            delta: MessageDelta::ToolStart {
                index: 7,
                id: "a".into(),
                name: "read".into(),
            },
        })
        .into(),
    );
    p.update(&r, |_, _| true);
    assert_eq!(p.rows[0].sources[0].block_index, 3);
    assert_eq!(p.rows[1].sources[0].block_index, 7);
    let thinking = p.rows[0].key;
    let call_a = p.rows[1].key;
    apply_pi_event(
        &mut r,
        (PiEvent::MessageUpdate {
            delta: MessageDelta::ToolStart {
                index: 7,
                id: "b".into(),
                name: "read".into(),
            },
        })
        .into(),
    );
    p.update(&r, |_, _| true);
    assert_eq!(p.rows[0].key, thinking);
    assert_ne!(p.rows[1].key, call_a);
    let before: Vec<_> = p.rows.iter().map(|r| r.key).collect();
    let final_message = NormalizedMessage::new(
        MessageRole::Assistant,
        vec![
            ContentBlock::Thinking("thought".into()),
            ContentBlock::ToolCall {
                id: "b".into(),
                name: "read".into(),
                arguments: json!({}),
                argument_buffer: String::new(),
            },
        ],
        json!({"role":"assistant"}),
    );
    apply_pi_event(
        &mut r,
        (PiEvent::MessageEnd {
            message: final_message,
        })
        .into(),
    );
    apply_pi_event(&mut r, (PiEvent::TurnEnd { raw: json!({}) }).into());
    apply_pi_event(&mut r, (PiEvent::AgentSettled).into());
    p.update(&r, |_, _| true);
    assert!(
        p.rows.iter().all(|r| !before.contains(&r.key)),
        "reindexed final Vec gets fresh identities"
    );
    assert!(matches!(
        p.rows.last().unwrap().body,
        DisplayBody::WorkDuration(_)
    ));
    let preceding_rows = p.rows.clone();
    assert_eq!(preceding_rows.len(), 3);
    let preceding = r.conversation().timeline.clone();
    assert_eq!(preceding.len(), 2);
    let TimelineItem::WorkDuration(first_elapsed) = preceding[1] else {
        unreachable!()
    };
    assert_eq!(
        preceding_rows[2].body,
        DisplayBody::WorkDuration(first_elapsed)
    );
    apply_pi_event(&mut r, (PiEvent::AgentStart).into());
    apply_pi_event(
        &mut r,
        (PiEvent::MessageStart {
            message: NormalizedMessage::new(
                MessageRole::Assistant,
                vec![
                    ContentBlock::Thinking("visible".into()),
                    ContentBlock::Text("text".into()),
                ],
                json!({"role":"assistant"}),
            ),
        })
        .into(),
    );
    p.update(&r, |_, _| true);
    assert_eq!(p.rows.len(), 6);
    assert!(matches!(p.rows[5].body, DisplayBody::LiveWorkTimer));
    let active_prefix = preceding_rows.clone();
    let DisplayBody::Information(tool) = &active_prefix[1].body else {
        unreachable!()
    };
    assert_eq!(tool.state, None);
    assert_eq!(&p.rows[..3], active_prefix.as_slice());
    let completed_thinking = p.rows[3].clone();
    let mut completed_text_sources = p.rows[4].sources.clone();
    let stream_key = p.rows[4].key;
    let mut end = NormalizedMessage::new(
        MessageRole::Assistant,
        vec![
            ContentBlock::Thinking("visible".into()),
            ContentBlock::Text("settled text".into()),
        ],
        json!({"role":"assistant"}),
    );
    minipi_pi::tools::annotate(&mut end);
    let completed_index = r.conversation().timeline.len();
    let expected_end = end.clone();
    apply_pi_event(&mut r, (PiEvent::MessageEnd { message: end }).into());
    apply_pi_event(&mut r, (PiEvent::TurnEnd { raw: json!({}) }).into());
    apply_pi_event(&mut r, (PiEvent::AgentSettled).into());
    apply_pi_event(
        &mut r,
        (PiEvent::ExtensionNotification {
            message: "later".into(),
            level: ExtensionNotificationLevel::Info,
            raw: json!({}),
        })
        .into(),
    );
    p.update(&r, |_, _| true);
    let timeline = &r.conversation().timeline;
    assert_eq!(completed_index, 2);
    assert_eq!(timeline.len(), completed_index + 3);
    assert_eq!(&timeline[..completed_index], preceding.as_slice());
    let TimelineItem::Message(actual_end) = &timeline[completed_index] else {
        panic!("completed message");
    };
    assert!(actual_end.observation_sequence.is_some());
    let mut source_message = actual_end.clone();
    source_message.observation_sequence = None;
    source_message.block_sequences.clear();
    assert_eq!(source_message, expected_end);
    assert_eq!(
        timeline[completed_index + 2],
        TimelineItem::Notification {
            message: "later".into(),
            level: ExtensionNotificationLevel::Info
        }
    );
    assert_eq!(p.rows.len(), 7);
    assert_eq!(&p.rows[..3], preceding_rows.as_slice());
    assert_eq!(p.rows[3].key, completed_thinking.key);
    let mut sources = completed_thinking.sources.clone();
    assert_eq!(sources.len(), 1);
    assert_eq!(sources[0].timeline_index, None);
    assert!(sources[0].epoch.is_some());
    assert_eq!(completed_text_sources.len(), 1);
    assert_eq!(completed_text_sources[0].timeline_index, None);
    assert_eq!(completed_text_sources[0].epoch, sources[0].epoch);
    sources[0].timeline_index = Some(completed_index);
    sources[0].epoch = None;
    completed_text_sources[0].timeline_index = Some(completed_index);
    completed_text_sources[0].epoch = None;
    let mut body = completed_thinking.body.clone();
    let DisplayBody::Information(thinking) = &mut body else {
        unreachable!()
    };
    assert_eq!(thinking.sections.len(), 1);
    assert_eq!(thinking.sections[0].sources, completed_thinking.sources);
    thinking.sections[0].sources = sources.clone();
    assert_eq!(thinking.state, Some(crate::domain::ActivityState::Running));
    thinking.state = Some(crate::domain::ActivityState::Succeeded);
    assert_eq!(p.rows[3].sources, sources);
    assert_eq!(p.rows[3].body, body);
    assert_eq!(p.rows[4].sources, completed_text_sources);
    assert!(
        matches!(&p.rows[4].body, DisplayBody::Prose { role: MessageRole::Assistant, blocks } if blocks.len() == 1 && blocks[0].text.as_deref() == Some("settled text"))
    );
    let layout: Vec<_> = p
        .rows
        .iter()
        .map(|row| {
            assert_eq!(row.sources.len(), 1);
            assert!(row.sources[0].epoch.is_none());
            (row.sources[0].timeline_index, row.sources[0].block_index)
        })
        .collect();
    assert_eq!(
        layout,
        vec![
            (Some(0), 0),
            (Some(0), 1),
            (Some(1), 0),
            (Some(2), 0),
            (Some(2), 1),
            (Some(3), 0),
            (Some(4), 0)
        ]
    );
    let TimelineItem::WorkDuration(elapsed) = timeline[completed_index + 1] else {
        unreachable!()
    };
    assert_eq!(p.rows[5].body, DisplayBody::WorkDuration(elapsed));
    let DisplayBody::Information(note) = &p.rows[6].body else {
        unreachable!()
    };
    assert_eq!(
        note.kind,
        projection::InformationKind::Notice(ExtensionNotificationLevel::Info)
    );
    assert_eq!(note.label, None);
    assert_eq!(note.summary.target, None);
    assert_eq!(note.summary.preview, "later");
    assert_eq!(note.sections.len(), 1);
    assert_eq!(note.sections[0].kind, SectionKind::Detail);
    assert_eq!(note.sections[0].contents.len(), 1);
    assert_eq!(note.sections[0].contents[0].text, "later");
    assert!(!note.expandable);
    assert!(!note.error);
    assert_eq!(note.state, None);
    assert_eq!(
        p.rows
            .iter()
            .map(|row| row.key)
            .collect::<std::collections::HashSet<_>>()
            .len(),
        7
    );
    let settled = p.rows.iter().position(|row| matches!(&row.body, DisplayBody::Prose { blocks, .. }
        if blocks.iter().any(|block| block.text.as_ref().is_some_and(|text| text.as_ref() == "settled text")))).unwrap();
    assert_eq!(p.rows[settled].key, stream_key);
    assert_eq!(p.rows[settled].sources[0].timeline_index, Some(2));
    assert!(matches!(
        p.rows[settled + 1].body,
        DisplayBody::WorkDuration(_)
    ));
    assert!(
        matches!(&p.rows[settled + 2].body, DisplayBody::Information(info) if info.summary.preview == "later")
    );
    assert_eq!(settled + 3, p.rows.len());
}

#[test]
fn streaming_tokens_do_not_visit_or_format_committed_history() {
    let mut r = resource((0..2_000).map(|i| call(&i.to_string())).collect());
    let mut p = Presentation::default();
    apply_pi_event(
        &mut r,
        (PiEvent::MessageUpdate {
            delta: MessageDelta::Text {
                index: 4,
                delta: "text".into(),
            },
        })
        .into(),
    );
    p.update(&r, |_, _| true);
    let visits = p.committed_visits();
    let formatted = p.formatted_atoms();
    for _ in 0..40 {
        apply_pi_event(
            &mut r,
            (PiEvent::MessageUpdate {
                delta: MessageDelta::Text {
                    index: 4,
                    delta: " token".into(),
                },
            })
            .into(),
        );
        p.update(&r, |_, _| true);
    }
    assert_eq!(p.committed_visits(), visits);
    assert_eq!(p.formatted_atoms() - formatted, 40);
    assert!(recovered(&p).ends_with(&" token".repeat(40)));
}

#[test]
fn streamed_result_pairs_with_committed_input_and_hands_off_its_source() {
    let mut r = resource(vec![call("a")]);
    let mut p = Presentation::default();
    let mut start = NormalizedMessage::new(
        MessageRole::ToolResult,
        vec![ContentBlock::Text("first".into())],
        json!({"role":"toolResult"}),
    );
    start.tool_call_id = Some("a".into());
    start.tool_name = Some("read".into());
    apply_pi_event(
        &mut r,
        (PiEvent::MessageStart {
            message: start.clone(),
        })
        .into(),
    );
    p.update(&r, |_, _| true);
    assert_eq!(pairs(&p), 1);
    let row_key = p.rows[0].key;
    let output_source = p.rows[0].sources.last().unwrap().key;
    apply_pi_event(
        &mut r,
        (PiEvent::MessageUpdate {
            delta: MessageDelta::Text {
                index: 0,
                delta: " later".into(),
            },
        })
        .into(),
    );
    p.update(&r, |_, _| true);
    assert_eq!(p.rows[0].key, row_key);
    assert!(recovered(&p).contains("first later"));
    start.blocks = vec![ContentBlock::Text("first later".into())];
    apply_pi_event(&mut r, (PiEvent::MessageEnd { message: start }).into());
    apply_pi_event(&mut r, (PiEvent::AgentSettled).into());
    p.update(&r, |_, _| true);
    assert_eq!(p.rows[0].key, row_key);
    assert_eq!(p.rows[0].sources.last().unwrap().key, output_source);
    assert_eq!(
        p.source_location(1, 0),
        Some((0, Some(SectionKind::Output)))
    );
}

#[test]
fn paired_stream_output_tokens_do_not_rematch_committed_operations() {
    let mut items = (0..2000)
        .map(|i| {
            TimelineItem::Message(NormalizedMessage::new(
                MessageRole::Assistant,
                vec![ContentBlock::Text(format!("prose {i}"))],
                json!({"role":"assistant"}),
            ))
        })
        .collect::<Vec<_>>();
    items.push(call("a"));
    let mut r = resource(items);
    let mut p = Presentation::default();
    let mut start = NormalizedMessage::new(
        MessageRole::ToolResult,
        vec![ContentBlock::Text("start".into())],
        json!({"role":"toolResult"}),
    );
    start.tool_call_id = Some("a".into());
    start.tool_name = Some("read".into());
    apply_pi_event(&mut r, (PiEvent::MessageStart { message: start }).into());
    p.update(&r, |_, _| true);
    let matched = p.matched_atoms();
    let visited = p.committed_visits();
    let key = p.rows.last().unwrap().key;
    for _ in 0..40 {
        apply_pi_event(
            &mut r,
            (PiEvent::MessageUpdate {
                delta: MessageDelta::Text {
                    index: 0,
                    delta: " token".into(),
                },
            })
            .into(),
        );
        assert!(p.update(&r, |_, _| true));
        assert_eq!(p.changed_rows, Some(vec![2000]));
        assert!(p.previous_rows.is_none());
        assert_eq!(p.rows.last().unwrap().key, key);
    }
    assert_eq!(p.matched_atoms(), matched);
    assert_eq!(p.committed_visits(), visited);
    assert_eq!(pairs(&p), 1);
    assert!(recovered(&p).contains(&format!("start{}", " token".repeat(40))));
}

#[test]
fn retained_partial_output_keeps_its_presentation_but_cannot_handoff_after_exit() {
    let mut r = resource(vec![]);
    let mut p = Presentation::default();
    let mut message = NormalizedMessage::new(
        MessageRole::ToolResult,
        vec![ContentBlock::Text("partial output".into())],
        json!({"role":"toolResult"}),
    );
    message.tool_call_id = Some("a".into());
    apply_pi_event(
        &mut r,
        (PiEvent::MessageStart {
            message: message.clone(),
        })
        .into(),
    );
    p.update(&r, |_, _| true);
    let key = p.rows[0].key;
    r.note_exit(Some(1));
    p.update(&r, |_, _| true);
    assert_eq!(p.rows[0].key, key);
    assert!(
        matches!(&p.rows[0].body,DisplayBody::Information(info) if info.sections[0].kind==SectionKind::Output)
    );
    assert!(r.transcript_revision().active.is_none());
    apply_pi_event(&mut r, (PiEvent::MessageEnd { message }).into());
    p.update(&r, |_, _| true);
    assert_ne!(p.rows[0].key, key);
    assert!(r.transcript_revision().completed.is_empty());
}

#[test]
fn mixed_message_metadata_does_not_create_an_operation_boundary_or_hide_prose() {
    let arguments = json!({"path":"/repo/main.rs"});
    let message = NormalizedMessage::new(
        MessageRole::Assistant,
        vec![
            ContentBlock::Text("intro".into()),
            ContentBlock::ToolCall {
                id: "a".into(),
                name: "read".into(),
                arguments: arguments.clone(),
                argument_buffer: String::new(),
            },
        ],
        json!({"role":"assistant","content":[{"type":"text","text":"intro","textSignature":"signature"},{"type":"toolCall","id":"a","name":"read","arguments":arguments}],"timestamp":7}),
    );
    let r = resource(vec![TimelineItem::Message(message), result("a")]);
    let mut p = Presentation::default();
    p.update(&r, |_, _| true);
    assert_eq!(pairs(&p), 1);
    assert_eq!(p.rows.len(), 2);
    assert_eq!(p.source_location(0, 0), Some((0, None)));
    assert_eq!(p.source_location(0, 1), Some((1, Some(SectionKind::Input))));
    assert_eq!(
        p.source_location(1, 0),
        Some((1, Some(SectionKind::Output)))
    );
    assert_eq!(recovered(&p).matches("intro").count(), 1);
    assert!(!recovered(&p).contains("signature"));
}

#[test]
fn ordinary_mixed_messages_hide_envelopes_and_preserve_authored_blocks() {
    for role in [
        MessageRole::User,
        MessageRole::Assistant,
        MessageRole::System,
    ] {
        let blocks = vec![
            ContentBlock::Text("{\"authored\":true}".into()),
            ContentBlock::Thinking("  thought\n\t{\"literal\":true}".into()),
            ContentBlock::ToolCall {
                id: "tool".into(),
                name: "read".into(),
                arguments: json!({"path":"complete.rs"}),
                argument_buffer: String::new(),
            },
        ];
        let raw = json!({"role":"mismatched-envelope","content":{"unproven":true},"protocol-secret":"hidden"});
        let mut message = NormalizedMessage::new(role, blocks.clone(), raw.clone());
        message.details = Some(json!({"protocol-details":"hidden"}));
        let r = resource(vec![TimelineItem::Message(message)]);
        let mut p = Presentation::default();
        p.update(&r, |_, _| true);
        assert_eq!(p.rows.len(), 3);
        let text = recovered(&p);
        assert!(text.contains("{\"authored\":true}"));
        assert!(text.contains("  thought\n\t{\"literal\":true}"));
        assert!(text.contains("complete.rs"));
        assert!(!text.contains("protocol-"));
        let DisplayBody::Information(info) = &p.rows[1].body else {
            panic!("Thinking row")
        };
        assert!(info.expandable);
        assert!(!info.kind.is_tool());
        assert_eq!(info.sections.len(), 1);
        let TimelineItem::Message(source) = &r.conversation().timeline[0] else {
            unreachable!()
        };
        assert_eq!(source.raw, raw);
        assert_eq!(source.blocks, blocks);
    }
}

#[test]
fn empty_committed_thinking_keeps_original_blocks_and_only_visible_source_positions() {
    for history in [false, true] {
        let blocks = vec![
            ContentBlock::Thinking(String::new()),
            ContentBlock::Text("before".into()),
            ContentBlock::Thinking(" \n\t".into()),
            ContentBlock::Thinking("  real\n\tthought".into()),
            ContentBlock::Text("after".into()),
            ContentBlock::Thinking("\u{2003}".into()),
        ];
        let raw = json!({"role":"assistant","content":"unchanged","signature":"retained"});
        let mut message =
            NormalizedMessage::new(MessageRole::Assistant, blocks.clone(), raw.clone());
        minipi_pi::tools::annotate(&mut message);
        let item = if history {
            TimelineItem::HistoryMessage(message)
        } else {
            TimelineItem::Message(message)
        };
        let r = resource(vec![item.clone()]);
        let mut p = Presentation::default();
        assert!(p.update(&r, |_, _| true));
        assert_eq!(p.rows.len(), 3);
        assert_eq!(recovered(&p), "before\n  real\n\tthought\nafter");
        assert_eq!(p.source_location(0, 1), Some((0, None)));
        assert_eq!(
            p.source_location(0, 3),
            Some((1, Some(SectionKind::Detail)))
        );
        assert_eq!(p.source_location(0, 4), Some((2, None)));
        for position in [0, 2, 5] {
            assert_eq!(p.source_location(0, position), None);
            assert!(!p.test_committed_source(0).1[position]);
        }
        assert_eq!(p.test_committed_source(0).1.len(), blocks.len());
        assert_eq!(*p.test_committed_source(0).0, item);
        assert_eq!(r.conversation().timeline, vec![item]);
    }
    let r = resource(vec![TimelineItem::HistoryMessage(NormalizedMessage::new(
        MessageRole::Assistant,
        vec![
            ContentBlock::Thinking(String::new()),
            ContentBlock::Thinking(" \n\t".into()),
        ],
        json!({"original":true}),
    ))]);
    let mut p = Presentation::default();
    p.update(&r, |_, _| true);
    assert!(p.rows.is_empty());
    assert_eq!(p.test_committed_source(0).1.len(), 2);
}

#[test]
fn empty_thinking_inside_a_message_keeps_call_and_result_unpaired() {
    for text in ["", " \n\t"] {
        let TimelineItem::Message(mut mixed) = call("a") else {
            unreachable!()
        };
        mixed.blocks.push(ContentBlock::Thinking(text.into()));
        let r = resource(vec![TimelineItem::Message(mixed), result("a")]);
        let mut p = Presentation::default();
        p.update(&r, |_, _| true);
        assert_eq!(pairs(&p), 0);
        assert_eq!(p.rows.len(), 2);
        assert_eq!(p.source_location(0, 0), Some((0, Some(SectionKind::Input))));
        assert_eq!(p.source_location(0, 1), None);
        assert_eq!(
            p.source_location(1, 0),
            Some((1, Some(SectionKind::Output)))
        );
        assert!(recovered(&p).contains("output a"));
    }
}

#[test]
fn mixed_stream_thinking_visibility_rebuilds_rows_without_placeholder_changes() {
    let mut r = resource(vec![call("committed")]);
    apply_pi_event(
        &mut r,
        (PiEvent::MessageStart {
            message: NormalizedMessage::new(
                MessageRole::Assistant,
                vec![],
                json!({"role":"assistant"}),
            ),
        })
        .into(),
    );
    for delta in [
        MessageDelta::TextEnd {
            index: 2,
            content: "before".into(),
        },
        MessageDelta::ThinkingEnd {
            index: 7,
            content: " \n\t".into(),
        },
        MessageDelta::TextEnd {
            index: 11,
            content: "after".into(),
        },
    ] {
        apply_pi_event(&mut r, (PiEvent::MessageUpdate { delta }).into());
    }
    let mut p = Presentation::default();
    p.update(&r, |_, _| true);
    let prose_keys = [p.rows[1].key, p.rows[2].key];
    let thought_key = p.test_stream_rows()[1].key;
    let visits = p.committed_visits();
    for text in ["  real\n\tthought", "", "thought again", " \n\t"] {
        apply_pi_event(
            &mut r,
            (PiEvent::MessageUpdate {
                delta: MessageDelta::ThinkingEnd {
                    index: 7,
                    content: text.into(),
                },
            })
            .into(),
        );
        assert!(p.update(&r, |_, _| true));
        let visible = !text.trim().is_empty();
        assert_eq!(p.rows.len(), if visible { 5 } else { 4 });
        assert!(matches!(
            p.rows.last().unwrap().body,
            DisplayBody::LiveWorkTimer
        ));
        assert!(!p.test_projected_placeholder());
        assert!(
            p.previous_rows.is_some(),
            "visibility changes require row reconciliation"
        );
        assert_eq!(p.committed_visits(), visits);
        assert_eq!(p.test_stream_rows().len(), 3);
        assert_eq!(p.test_stream_rows()[1].key, thought_key);
        assert_eq!(p.test_stream_rows()[1].sources[0].block_index, 7);
        assert_eq!(p.rows[1].key, prose_keys[0]);
        let last_content = &p.rows[p.rows.len() - 2];
        assert_eq!(last_content.key, prose_keys[1]);
        assert_eq!(p.rows[1].sources[0].block_index, 2);
        assert_eq!(last_content.sources[0].block_index, 11);
        if visible {
            assert_eq!(p.rows[2].key, thought_key);
            assert!(recovered(&p).contains(text));
        }
        assert_eq!(
            r.conversation().streaming.as_ref().unwrap().blocks[&7],
            ContentBlock::Thinking(text.into())
        );
    }
}

#[test]
fn legacy_thinking_placeholder_tracks_visible_content_phase_and_hidden_streams() {
    use crate::domain::ConversationPhase;

    for (blocks, expected) in [
        (vec![], true),
        (vec![ContentBlock::Thinking(String::new())], true),
        (vec![ContentBlock::Thinking(" \n\t".into())], true),
        (vec![ContentBlock::Thinking(" \n\tthought".into())], false),
        (vec![ContentBlock::Text(" \n\t".into())], true),
        (
            vec![
                ContentBlock::Thinking(" \n\t".into()),
                ContentBlock::Text("visible".into()),
            ],
            false,
        ),
        (vec![ContentBlock::Unknown(json!({"raw":true}))], false),
    ] {
        let mut r = resource(vec![]);
        r.conversation_mut().apply(PiEvent::MessageStart {
            message: NormalizedMessage::new(
                MessageRole::Assistant,
                blocks,
                json!({"role":"assistant"}),
            ),
        });
        // Construct legacy input without ever acquiring a real clock owner.
        assert!(r.conversation().work_started_at.is_none());
        let mut p = Presentation::default();
        p.update(&r, |_, _| true);
        assert_eq!(
            p.rows
                .iter()
                .any(|row| matches!(row.body, DisplayBody::Placeholder)),
            expected
        );
        if expected {
            assert_eq!(p.rows.len(), 1, "empty streams expose only the placeholder");
        }
        r.conversation_mut().streaming_hidden = true;
        p.update(&r, |_, _| true);
        assert!(
            p.rows.is_empty(),
            "hidden streams expose no placeholder or body"
        );
        r.conversation_mut().streaming_hidden = false;
        r.conversation_mut().phase = ConversationPhase::Settled;
        p.update(&r, |_, _| true);
        assert!(
            !p.rows
                .iter()
                .any(|row| matches!(row.body, DisplayBody::Placeholder))
        );
    }
}

#[test]
fn running_work_keeps_one_footer_while_content_visibility_changes() {
    for (blocks, empty) in [
        (vec![], true),
        (vec![ContentBlock::Thinking(String::new())], true),
        (vec![ContentBlock::Thinking(" \n\t".into())], true),
        (vec![ContentBlock::Thinking(" \n\tthought".into())], false),
        (vec![ContentBlock::Text(" \n\t".into())], true),
        (
            vec![
                ContentBlock::Thinking(" \n\t".into()),
                ContentBlock::Text("visible".into()),
            ],
            false,
        ),
        (vec![ContentBlock::Unknown(json!({"raw":true}))], false),
    ] {
        let mut r = resource(vec![]);
        apply_pi_event(&mut r, (PiEvent::AgentStart).into());
        apply_pi_event(
            &mut r,
            (PiEvent::MessageStart {
                message: NormalizedMessage::new(
                    MessageRole::Assistant,
                    blocks.clone(),
                    json!({"role":"assistant"}),
                ),
            })
            .into(),
        );
        let started = r.conversation().work_started_at;
        assert!(started.is_some());
        let mut p = Presentation::default();
        p.update(&r, |_, _| true);
        assert!(
            !p.rows
                .iter()
                .any(|row| matches!(row.body, DisplayBody::Placeholder))
        );
        assert_eq!(recovered(&p).trim().is_empty(), empty);
        assert_eq!(
            r.conversation()
                .streaming
                .as_ref()
                .unwrap()
                .blocks
                .values()
                .cloned()
                .collect::<Vec<_>>(),
            blocks
        );
        for block in &blocks {
            match block {
                ContentBlock::Text(text) | ContentBlock::Thinking(text)
                    if !text.trim().is_empty() =>
                {
                    assert!(recovered(&p).contains(text))
                }
                ContentBlock::Unknown(_) => assert!(recovered(&p).contains("raw")),
                _ => {}
            }
        }
        r.conversation_mut().streaming_hidden = true;
        p.update(&r, |_, _| true);
        assert_eq!(p.rows.len(), 1);
        assert!(matches!(p.rows[0].body, DisplayBody::LiveWorkTimer));
        assert_eq!(r.conversation().work_started_at, started);
        apply_pi_event(&mut r, (PiEvent::AgentSettled).into());
        p.update(&r, |_, _| true);
        assert_eq!(r.conversation().work_started_at, None);
        assert_eq!(p.rows.len(), 1);
        assert!(matches!(p.rows[0].body, DisplayBody::WorkDuration(_)));
    }
}

#[test]
fn custom_unknown_and_tool_metadata_stay_primary_only() {
    for role in [
        MessageRole::Custom("custom".into()),
        MessageRole::Unknown("unknown".into()),
        MessageRole::ToolResult,
    ] {
        let raw = json!({"role":role.label(),"content":[{"type":"text","text":"payload"}],"distinct":{"complete":[1,2,3]}});
        let r = resource(vec![TimelineItem::Message(NormalizedMessage::new(
            role,
            vec![ContentBlock::Text("payload".into())],
            raw.clone(),
        ))]);
        let mut p = Presentation::default();
        p.update(&r, |_, _| true);
        let text = recovered(&p);
        assert!(text.contains("payload"), "primary content must remain");
        assert!(
            !text.contains("distinct"),
            "secondary structured metadata must be omitted"
        );
        let TimelineItem::Message(source) = &r.conversation().timeline[0] else {
            unreachable!()
        };
        assert_eq!(source.raw, raw);
    }
}

#[test]
fn unproven_envelope_renders_primary_once_and_suppresses_secondary_details() {
    for role in [
        MessageRole::Custom("custom".into()),
        MessageRole::Unknown("unknown".into()),
    ] {
        // An unfamiliar envelope (no role/type) that still owns a content
        // payload, plus an independent secondary details field.
        let raw = json!({
            "content": [{"type": "text", "text": "payload"}],
            "distinct": {"complete": [1, 2, 3]}
        });
        let mut message = NormalizedMessage::new(
            role,
            vec![ContentBlock::Text("payload".into())],
            raw.clone(),
        );
        message.details = Some(json!({"secondary": "metadata"}));
        // A source adapter supplies this proof; the renderer does not infer it
        // from unfamiliar JSON keys. Pi adapter correspondence has its own tests.
        message.coverage = PayloadCoverage::source_envelope();
        let r = resource(vec![TimelineItem::Message(message)]);
        let mut p = Presentation::default();
        p.update(&r, |_, _| true);
        let text = recovered(&p);
        assert!(
            text.contains("payload"),
            "primary envelope content must remain"
        );
        assert!(
            !text.contains("secondary"),
            "independent secondary metadata must be omitted"
        );
        let contents = p
            .rows
            .iter()
            .flat_map(|row| match &row.body {
                DisplayBody::Information(info) => info
                    .sections
                    .iter()
                    .flat_map(|section| section.contents.iter())
                    .collect::<Vec<_>>(),
                _ => vec![],
            })
            .collect::<Vec<_>>();
        assert_eq!(
            contents.len(),
            1,
            "an unproven envelope renders its primary payload exactly once"
        );
        let TimelineItem::Message(source) = &r.conversation().timeline[0] else {
            unreachable!()
        };
        assert_eq!(source.raw, raw, "raw source must remain byte-identical");
        assert_eq!(
            source.details,
            Some(json!({"secondary": "metadata"})),
            "domain details must remain untouched"
        );
    }
}

#[test]
fn metadata_only_messages_omit_rows_but_keep_pairing_boundaries() {
    for role in [
        MessageRole::Assistant,
        MessageRole::System,
        MessageRole::User,
        MessageRole::Custom("metadata".into()),
        MessageRole::ToolResult,
        MessageRole::BashExecution,
    ] {
        let raw = json!({"role": role.label(), "content": [], "timestamp": 42, "details": {"secondary": true}});
        let mut message = NormalizedMessage::new(role, vec![], raw.clone());
        message.details = Some(json!({"secondary": true}));
        let r = resource(vec![
            call("hidden-boundary"),
            TimelineItem::Message(message),
            result("hidden-boundary"),
        ]);
        let mut p = Presentation::default();
        p.update(&r, |_, _| true);
        assert_eq!(
            p.rows.len(),
            2,
            "metadata-only message must have no visible row or gap"
        );
        assert_eq!(
            pairs(&p),
            0,
            "the omitted source remains a segment boundary"
        );
        assert!(p.source_location(1, 0).is_none());
        assert!(p.source_location(0, 0).is_some());
        assert!(p.source_location(2, 0).is_some());
        let TimelineItem::Message(message) = &r.conversation().timeline[1] else {
            unreachable!()
        };
        assert_eq!(message.raw, raw);
        assert_eq!(message.details, Some(json!({"secondary": true})));
    }
}

#[test]
fn unknown_message_without_typed_blocks_preserves_primary_raw_once() {
    let raw = json!({"futurePayload": {"complete": [1, 2, 3]}});
    let r = resource(vec![TimelineItem::Message(NormalizedMessage::new(
        MessageRole::Unknown("future".into()),
        vec![],
        raw.clone(),
    ))]);
    let mut p = Presentation::default();
    p.update(&r, |_, _| true);
    assert_eq!(p.rows.len(), 1);
    assert_eq!(recovered(&p), serde_json::to_string_pretty(&raw).unwrap());
    assert_eq!(
        p.source_location(0, 0),
        Some((0, Some(SectionKind::Detail)))
    );
}

/// The shape of a session recorded in this workspace: one system message whose
/// payload sits in non-block fields, plus ordinary tool results and replies.
fn large_raw_items() -> Vec<TimelineItem> {
    let tools = (0..47)
        .map(|i| json!({ "name": format!("tool-{i}"), "description": "d".repeat(600) }))
        .collect::<Vec<_>>();
    let mut items = vec![TimelineItem::Message(NormalizedMessage::new(
        MessageRole::System,
        vec![],
        json!({ "sections": "s".repeat(120_000), "toolsAdded": tools }),
    ))];
    for i in 0..27 {
        items.push(TimelineItem::Message(NormalizedMessage::new(
            MessageRole::ToolResult,
            vec![ContentBlock::Text("t".repeat(2_000))],
            json!({ "index": i }),
        )));
    }
    for i in 0..16 {
        items.push(TimelineItem::Message(NormalizedMessage::new(
            MessageRole::Assistant,
            vec![ContentBlock::Text(format!("answer {i}"))],
            json!({ "index": i }),
        )));
    }
    items
}

#[test]
fn projection_cost_tracks_the_session_shape() {
    let items = large_raw_items();
    let mut p = Presentation::default();
    let projected_started = std::time::Instant::now();
    assert!(p.update(&resource(items.clone()), |_, _| true));
    let projected = projected_started.elapsed();

    // The payload-bearing record must not become a row: a metadata-only message
    // is a pairing boundary, not display content.
    assert_eq!(p.rows.len(), 43, "one record contributes no row");

    // Isolate what the huge payload costs the projection: the same shape with a
    // small raw system message.
    let mut small_raw = items.clone();
    if let TimelineItem::Message(message) = &mut small_raw[0] {
        message.raw = json!({ "sections": "s", "toolsAdded": [] });
    }
    let small_started = std::time::Instant::now();
    let mut small_projection = Presentation::default();
    assert!(small_projection.update(&resource(small_raw), |_, _| true));
    let small_projected = small_started.elapsed();
    assert_eq!(small_projection.rows.len(), p.rows.len());

    eprintln!(
        "items={} rows={} projection={projected:?} projection_small_raw={small_projected:?}",
        items.len(),
        p.rows.len(),
    );

    // An unchanged timeline reuses every cached atom.
    let mut again = Presentation::default();
    again.update(&resource(items.clone()), |_, _| true);
    assert!(!again.update(&resource(items), |_, _| true));
}

/// Real 1x1 PNG payloads: the same bytes Pi sends as base64 in the wire `data`
/// field, decoded by the preparation step.
const PNG_1X1_BLACK: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";
const PNG_1X1_RED: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";

fn prepared_image(p: &Presentation) -> std::sync::Arc<gpui_kit::Image> {
    p.rows
        .iter()
        .find_map(|row| match &row.body {
            DisplayBody::Information(info) => info
                .sections
                .iter()
                .flat_map(|section| section.contents.iter())
                .find_map(|content| content.image_payload().cloned()),
            _ => None,
        })
        .expect("a prepared image payload")
}

fn image_message(data: &str) -> TimelineItem {
    TimelineItem::Message(NormalizedMessage::new(
        MessageRole::Assistant,
        vec![ContentBlock::Image {
            mime_type: Some("image/png".into()),
            data: Some(data.into()),
        }],
        json!({"role":"assistant"}),
    ))
}

/// The base64 decode and GPUI payload construction happen while the row is
/// prepared, and the cached projection reuses that result: ordinary wheel
/// redraws re-run `Presentation::update` with an unchanged source revision and
/// must not decode again. A real source change prepares once more.
#[test]
fn image_payload_is_decoded_once_per_source_revision() {
    let before = super::super::content::image_decodes();
    let mut r = resource(vec![image_message(PNG_1X1_BLACK)]);
    let mut p = Presentation::default();
    assert!(p.update(&r, |_, _| true));
    assert_eq!(super::super::content::image_decodes(), before + 1);
    let first = prepared_image(&p);

    for _ in 0..3 {
        assert!(!p.update(&r, |_, _| true));
        assert_eq!(super::super::content::image_decodes(), before + 1);
        assert!(std::sync::Arc::ptr_eq(&first, &prepared_image(&p)));
    }

    // A different source revision (new payload bytes) is prepared once more and
    // yields a distinct prepared image rather than the stale one.
    r.conversation_mut().timeline = vec![image_message(PNG_1X1_RED)];
    assert!(p.update(&r, |_, _| true));
    assert_eq!(super::super::content::image_decodes(), before + 2);
    let second = prepared_image(&p);
    assert!(!std::sync::Arc::ptr_eq(&first, &second));
}

/// A tool result whose content array proves image correspondence keeps the
/// typed image payload; without the correspondence arm the unproven envelope
/// would replace the section with raw JSON.
#[test]
fn tool_result_image_correspondence_keeps_the_typed_payload() {
    let mut message = NormalizedMessage::new(
        MessageRole::ToolResult,
        vec![ContentBlock::Image {
            mime_type: Some("image/png".into()),
            data: Some(PNG_1X1_BLACK.into()),
        }],
        json!({
            "role": "toolResult",
            "toolCallId": "shot",
            "content": [{"type": "image", "mimeType": "image/png", "data": PNG_1X1_BLACK}],
        }),
    );
    message.tool_call_id = Some("shot".into());
    message.tool_name = Some("screenshot".into());
    let r = resource(vec![TimelineItem::Message(message)]);
    let mut p = Presentation::default();
    p.update(&r, |_, _| true);

    let prepared = prepared_image(&p);
    assert_eq!(prepared.format(), gpui_kit::ImageFormat::Png);
    assert_eq!(&prepared.bytes()[..8], b"\x89PNG\r\n\x1a\n");
}

fn execution_call(name: &str, arguments: serde_json::Value) -> TimelineItem {
    TimelineItem::Message(NormalizedMessage::new(
        MessageRole::Assistant,
        vec![ContentBlock::ToolCall {
            id: "execution".into(),
            name: name.into(),
            arguments,
            argument_buffer: String::new(),
        }],
        json!({}),
    ))
}
fn execution_text(text: &str) -> TimelineItem {
    TimelineItem::Message(NormalizedMessage::new(
        MessageRole::Assistant,
        vec![ContentBlock::Text(text.into())],
        json!({}),
    ))
}
fn code_rows(p: &Presentation) -> Vec<&projection::DisplayRow> {
    p.rows.iter().filter(|row| matches!(&row.body, DisplayBody::Information(info) if info.kind == projection::InformationKind::ExecutionCode)).collect()
}

#[test]
fn execution_code_requires_invocation_evidence_and_preserves_mixed_source() {
    let text = "Plan first.\n\n```js\nconst runtime = await runs.run({ task: 'build' });\n```\n\nFinished explanation.";
    for (name, args, expected) in [
        ("subagent", json!({"workflow":true}), 0),
        (
            "subagent",
            json!({"workflow":true,"code":"const runtime = await runs.run({ task: 'build' });"}),
            1,
        ),
        ("subagent", json!({"workflow":false}), 0),
        ("read", json!({"workflow":true}), 0),
        (
            "execute",
            json!({"code":"const runtime = await runs.run({ task: 'build' });"}),
            1,
        ),
        ("execute", json!({"code":"unrelated()"}), 0),
    ] {
        let r = resource(vec![execution_text(text), execution_call(name, args)]);
        let mut p = Presentation::default();
        p.update(&r, |_, _| true);
        assert_eq!(code_rows(&p).len(), expected);
        let original: String = p
            .rows
            .iter()
            .take(if expected == 1 { 3 } else { 1 })
            .flat_map(|row| match &row.body {
                DisplayBody::Prose { blocks, .. } => blocks
                    .iter()
                    .filter_map(|b| b.text.as_ref().map(|s| s.to_string()))
                    .collect::<Vec<_>>(),
                DisplayBody::Information(info) => info
                    .sections
                    .iter()
                    .flat_map(|s| s.contents.iter().map(|c| c.text.to_string()))
                    .collect(),
                _ => vec![],
            })
            .collect();
        assert_eq!(original, text);
        let keys: Vec<_> = p.rows.iter().map(|r| r.key).collect();
        assert!(!p.update(&r, |_, _| true));
        assert_eq!(keys, p.rows.iter().map(|r| r.key).collect::<Vec<_>>());
    }
    for items in [
        vec![execution_text(text)],
        vec![
            execution_call("subagent", json!({"workflow":true})),
            execution_text(text),
        ],
        vec![
            execution_text("```js\nconsole.log('tutorial');\n```"),
            execution_call("subagent", json!({"workflow":true})),
        ],
    ] {
        let mut p = Presentation::default();
        p.update(&resource(items), |_, _| true);
        assert!(
            code_rows(&p).is_empty(),
            "answers/tutorials without execution evidence stay visible"
        );
    }
}

#[test]
fn execution_code_live_payload_arrival_and_history_converge() {
    let text = "```js\nconst runtime = await runs.run({ task: 'build' });\n```\n";
    let mut r = resource(vec![execution_text(text)]);
    let mut p = Presentation::default();
    p.update(&r, |_, _| true);
    assert!(code_rows(&p).is_empty());
    apply_pi_event(
        &mut r,
        (PiEvent::MessageStart {
            message: NormalizedMessage::new(MessageRole::Assistant, vec![], json!({})),
        })
        .into(),
    );
    apply_pi_event(
        &mut r,
        (PiEvent::MessageUpdate {
            delta: MessageDelta::ToolStart {
                index: 0,
                id: "execution".into(),
                name: "subagent".into(),
            },
        })
        .into(),
    );
    apply_pi_event(&mut r, (PiEvent::MessageUpdate {
        delta: MessageDelta::ToolArguments {
            index: 0,
            delta:
                json!({"workflow":true,"code":"const runtime = await runs.run({ task: 'build' });"})
                    .to_string(),
        },
    }).into());
    p.update(&r, |_, _| true);
    assert_eq!(code_rows(&p).len(), 1);
    let key = code_rows(&p)[0].key;
    let TimelineItem::Message(call) = execution_call(
        "subagent",
        json!({"workflow":true,"code":"const runtime = await runs.run({ task: 'build' });"}),
    ) else {
        unreachable!()
    };
    apply_pi_event(&mut r, (PiEvent::MessageEnd { message: call }).into());
    p.update(&r, |_, _| true);
    assert_eq!(code_rows(&p)[0].key, key);
    let mut history = Presentation::default();
    history.update(
        &resource(vec![
            execution_text(text),
            execution_call("subagent", json!({"workflow":true,"code":"const runtime = await runs.run({ task: 'build' });"})),
        ]),
        |_, _| true,
    );
    assert_eq!(recovered(&p), recovered(&history));
}

#[test]
fn execution_code_streaming_text_keeps_disclosure_key_on_completion() {
    let text =
        "Leading prose.\n```js\nconst packaging = await runs.run({ task: 'package' });\n```\n";
    let mut r = resource(vec![]);
    let mut p = Presentation::default();
    apply_pi_event(
        &mut r,
        (PiEvent::MessageStart {
            message: NormalizedMessage::new(MessageRole::Assistant, vec![], json!({})),
        })
        .into(),
    );
    apply_pi_event(
        &mut r,
        (PiEvent::MessageUpdate {
            delta: MessageDelta::Text {
                index: 0,
                delta: text.into(),
            },
        })
        .into(),
    );
    p.update(&r, |_, _| true);
    assert!(code_rows(&p).is_empty());
    apply_pi_event(
        &mut r,
        (PiEvent::MessageUpdate {
            delta: MessageDelta::ToolStart {
                index: 1,
                id: "workflow".into(),
                name: "subagent".into(),
            },
        })
        .into(),
    );
    apply_pi_event(&mut r, (PiEvent::MessageUpdate {
        delta: MessageDelta::ToolArguments {
            index: 1,
            delta:
                "{\"code\":\"const packaging = await runs.run({ task: 'package' });\",\"workflow\":"
                    .into(),
        },
    }).into());
    p.update(&r, |_, _| true);
    assert!(code_rows(&p).is_empty(), "incomplete metadata is not proof");
    apply_pi_event(
        &mut r,
        (PiEvent::MessageUpdate {
            delta: MessageDelta::ToolArguments {
                index: 1,
                delta: "true}".into(),
            },
        })
        .into(),
    );
    p.update(&r, |_, _| true);
    let key = code_rows(&p)[0].key;
    let matched = p.matched_atoms();
    for _ in 0..10 {
        apply_pi_event(
            &mut r,
            (PiEvent::MessageUpdate {
                delta: MessageDelta::ToolArguments {
                    index: 1,
                    delta: " ".into(),
                },
            })
            .into(),
        );
        p.update(&r, |_, _| true);
    }
    assert_eq!(
        p.matched_atoms(),
        matched,
        "valid script evidence does not force rematching on argument deltas"
    );
    apply_pi_event(&mut r, (PiEvent::MessageEnd {
        message: NormalizedMessage::new(
            MessageRole::Assistant,
            vec![
                ContentBlock::Text(text.into()),
                ContentBlock::ToolCall {
                    id: "workflow".into(),
                    name: "subagent".into(),
                    arguments: json!({"workflow":true,"code":"const packaging = await runs.run({ task: 'package' });"}),
                    argument_buffer: String::new(),
                },
            ],
            json!({}),
        ),
    }).into());
    p.update(&r, |_, _| true);
    assert_eq!(code_rows(&p)[0].key, key);
    assert!(
        matches!(&p.rows[0].body, DisplayBody::Prose { blocks, .. } if blocks[0].text.as_deref() == Some("Leading prose.\n"))
    );
}

#[test]
fn historical_execution_code_keeps_unrelated_stream_tokens_cached() {
    let script = "const runtime = await runs.run({ task: 'build' });";
    let items = vec![
        execution_text(&format!("```js\n{script}\n```\n")),
        execution_call("execute", json!({"code":script})),
        execution_text("Unrelated answer"),
        call("a"),
    ];
    for output in [false, true] {
        let mut r = resource(items.clone());
        let mut p = Presentation::default();
        let mut message = NormalizedMessage::new(
            if output {
                MessageRole::ToolResult
            } else {
                MessageRole::Assistant
            },
            vec![ContentBlock::Text("start".into())],
            json!({}),
        );
        if output {
            message.tool_call_id = Some("a".into());
        }
        apply_pi_event(&mut r, (PiEvent::MessageStart { message }).into());
        p.update(&r, |_, _| true);
        assert_eq!(code_rows(&p).len(), 1);
        let matched = p.matched_atoms();
        let visited = p.committed_visits();
        for _ in 0..20 {
            apply_pi_event(
                &mut r,
                (PiEvent::MessageUpdate {
                    delta: MessageDelta::Text {
                        index: 0,
                        delta: " token".into(),
                    },
                })
                .into(),
            );
            p.update(&r, |_, _| true);
        }
        assert_eq!(p.matched_atoms(), matched);
        assert_eq!(p.committed_visits(), visited);
    }
    let mut r = resource(items);
    let mut p = Presentation::default();
    apply_pi_event(
        &mut r,
        (PiEvent::MessageStart {
            message: NormalizedMessage::new(MessageRole::Assistant, vec![], json!({})),
        })
        .into(),
    );
    apply_pi_event(
        &mut r,
        (PiEvent::MessageUpdate {
            delta: MessageDelta::ToolStart {
                index: 0,
                id: "later".into(),
                name: "execute".into(),
            },
        })
        .into(),
    );
    apply_pi_event(
        &mut r,
        (PiEvent::MessageUpdate {
            delta: MessageDelta::ToolArguments {
                index: 0,
                delta: "{\"code\":\"different()\"}".into(),
            },
        })
        .into(),
    );
    p.update(&r, |_, _| true);
    let matched = p.matched_atoms();
    for _ in 0..20 {
        apply_pi_event(
            &mut r,
            (PiEvent::MessageUpdate {
                delta: MessageDelta::ToolArguments {
                    index: 0,
                    delta: " ".into(),
                },
            })
            .into(),
        );
        p.update(&r, |_, _| true);
    }
    assert_eq!(p.matched_atoms(), matched);
}

#[test]
fn workflow_flag_does_not_bind_examples_comments_or_unrelated_tasks() {
    for body in [
        "const example = await runs.run({ task: 'tutorial' });",
        "// await runs.run({ task: 'example' });",
        "const example = 'await runs.run(';",
        "Promise.all([])",
    ] {
        let r = resource(vec![
            execution_text(&format!("Example only\n```js\n{body}\n```")),
            execution_call(
                "subagent",
                json!({"workflow":true,"task":"unrelated deployment"}),
            ),
        ]);
        let mut p = Presentation::default();
        p.update(&r, |_, _| true);
        assert!(code_rows(&p).is_empty());
    }
}

fn reply_workflow(blocks: Vec<ContentBlock>) -> TimelineItem {
    TimelineItem::Message(NormalizedMessage::new(
        MessageRole::Assistant,
        blocks,
        json!({}),
    ))
}
fn reply_workflow_call(id: &str, arguments: serde_json::Value) -> ContentBlock {
    ContentBlock::ToolCall {
        id: id.into(),
        name: "subagent".into(),
        arguments,
        argument_buffer: String::new(),
    }
}
fn projected_workflow(blocks: Vec<ContentBlock>) -> Presentation {
    let mut p = Presentation::default();
    p.update(&resource(vec![reply_workflow(blocks)]), |_, _| true);
    p
}

#[test]
fn completed_reply_designates_plain_boolean_workflow_without_script_arguments() {
    let text = "```js\nconst runtime = await runs.run({ task: 'build' });\n```\n";
    for workflow in [json!(true), json!("true")] {
        for before in [false, true] {
            let mut blocks = vec![ContentBlock::Text(text.into())];
            let call = reply_workflow_call("native", json!({"workflow":workflow,"async":true}));
            if before {
                blocks.insert(0, call);
            } else {
                blocks.push(call);
            }
            let p = projected_workflow(blocks.clone());
            let rows = code_rows(&p);
            let [row] = rows.as_slice() else {
                panic!("one designated source")
            };
            let DisplayBody::Information(info) = &row.body else {
                unreachable!()
            };
            assert_eq!(info.sections[0].contents[0].text.as_ref(), text);
            assert_eq!(
                info.state,
                Some(minipi_domain::ActivityState::Succeeded),
                "designation preserves Pi's completed message state, not a tool execution receipt"
            );
            let r = resource(vec![TimelineItem::HistoryMessage(NormalizedMessage::new(
                MessageRole::Assistant,
                blocks,
                json!({}),
            ))]);
            let mut history = Presentation::default();
            history.update(&r, |_, _| true);
            assert_eq!(recovered(&history), recovered(&p));
        }
    }
}

#[test]
fn reply_workflow_selector_matches_tagged_priority_and_rejections() {
    let call = reply_workflow_call("native", json!({"workflow":true}));
    let selected =
        "```javascript workflow \t\r\nawait runs.run({ task: 'actual' });\r\n```` \t\r\n";
    let p = projected_workflow(vec![
        ContentBlock::Text(format!("```js\nexample();\n```\n{selected}")),
        call.clone(),
    ]);
    assert_eq!(code_rows(&p).len(), 1);
    let DisplayBody::Information(info) = &code_rows(&p)[0].body else {
        unreachable!()
    };
    assert_eq!(info.sections[0].contents[0].text.as_ref(), selected);
    for text in [
        "```js\na();\n```\n```javascript\nb();\n```",
        "```js workflow\na();\n```\n```js workflow\nb();\n```",
        "```js\nnotClosed();",
        "```js workflow\nnotClosed();",
        "```js\n \t\n```",
        "```js workflow\n\u{feff}\n```",
        "~~~text\n```js\nexample();\n```\n~~~",
        "````js\nexample();\n````",
    ] {
        assert!(
            code_rows(&projected_workflow(vec![
                ContentBlock::Text(text.into()),
                call.clone()
            ]))
            .is_empty(),
            "reject {text:?}"
        );
    }
    let p = projected_workflow(vec![
        ContentBlock::Text("```js\nexample();\n```".into()),
        call.clone(),
        ContentBlock::Text("```javascript workflow\nactual();\n```".into()),
    ]);
    assert_eq!(
        code_rows(&p).len(),
        1,
        "tagged priority spans sibling texts without binding adjacent messages"
    );
    let p = projected_workflow(vec![
        ContentBlock::Text("```js\nactual();\n```".into()),
        call.clone(),
        ContentBlock::Text("ordinary explanation".into()),
    ]);
    assert_eq!(
        code_rows(&p).len(),
        1,
        "joined delimiter after a complete fence is not a crossing fence"
    );
    for field in ["task", "agent", "step"] {
        let mut arguments = json!({"workflow":true});
        arguments[field] = json!("unrelated task mode");
        assert!(
            code_rows(&projected_workflow(vec![
                ContentBlock::Text("```js\nexample();\n```".into()),
                reply_workflow_call("native", arguments)
            ]))
            .is_empty()
        );
    }
    let text = ContentBlock::Text("```js\nactual();\n```".into());
    for calls in [
        vec![
            call.clone(),
            reply_workflow_call("other", json!({"workflow":"true"})),
        ],
        vec![reply_workflow_call("", json!({"workflow":true}))],
        vec![reply_workflow_call(
            "native",
            json!({"workflow":true,"action":"validate"}),
        )],
        vec![reply_workflow_call(
            "native",
            json!({"workflow":true,"action":"list"}),
        )],
        vec![
            call.clone(),
            reply_workflow_call("native", json!({"task":"duplicate id"})),
        ],
    ] {
        let mut blocks = vec![text.clone()];
        blocks.extend(calls);
        assert!(code_rows(&projected_workflow(blocks)).is_empty());
    }
    // A later unclosed plain fence is ignored when a tagged script already won.
    let p = projected_workflow(vec![
        ContentBlock::Text("```js workflow\nactual();\n```\n```js\nunclosed example".into()),
        call.clone(),
    ]);
    assert_eq!(code_rows(&p).len(), 1);
    // Joined text participates in selection; a fence spanning sources stays visible.
    assert!(
        code_rows(&projected_workflow(vec![
            ContentBlock::Text("```js\nactual();".into()),
            ContentBlock::Text("```".into()),
            call
        ]))
        .is_empty()
    );
}

#[test]
fn reply_workflow_preview_preserves_key_and_does_not_use_neighbors() {
    let text = "```js\nconst packaging = await runs.run({ task: 'package' });\n```\n";
    let call = reply_workflow_call("native", json!({"workflow":true,"async":true}));
    let mut r = resource(vec![]);
    let mut p = Presentation::default();
    apply_pi_event(
        &mut r,
        (PiEvent::MessageStart {
            message: NormalizedMessage::new(MessageRole::Assistant, vec![], json!({})),
        })
        .into(),
    );
    apply_pi_event(
        &mut r,
        (PiEvent::MessageUpdate {
            delta: MessageDelta::Text {
                index: 0,
                delta: text.into(),
            },
        })
        .into(),
    );
    apply_pi_event(
        &mut r,
        (PiEvent::MessageUpdate {
            delta: MessageDelta::ToolStart {
                index: 1,
                id: "native".into(),
                name: "subagent".into(),
            },
        })
        .into(),
    );
    apply_pi_event(
        &mut r,
        (PiEvent::MessageUpdate {
            delta: MessageDelta::ToolArguments {
                index: 1,
                delta: "{\"workflow\":true,\"async\":true}".into(),
            },
        })
        .into(),
    );
    p.update(&r, |_, _| true);
    assert!(code_rows(&p).is_empty());
    let text_key = p.rows[0].key;
    let matched = p.matched_atoms();
    for _ in 0..10 {
        apply_pi_event(
            &mut r,
            (PiEvent::MessageUpdate {
                delta: MessageDelta::ToolArguments {
                    index: 1,
                    delta: " ".into(),
                },
            })
            .into(),
        );
        p.update(&r, |_, _| true);
    }
    assert_eq!(p.matched_atoms(), matched);
    let blocks = vec![ContentBlock::Text(text.into()), call.clone()];
    apply_pi_event(
        &mut r,
        (PiEvent::MessageEnd {
            message: NormalizedMessage::new(MessageRole::Assistant, blocks.clone(), json!({})),
        })
        .into(),
    );
    p.update(&r, |_, _| true);
    assert_eq!(code_rows(&p)[0].key, text_key);
    assert_eq!(recovered(&p), recovered(&projected_workflow(blocks)));
    let mut neighbor = Presentation::default();
    neighbor.update(
        &resource(vec![
            execution_text(&format!("Example only\n{text}")),
            reply_workflow(vec![call]),
        ]),
        |_, _| true,
    );
    assert!(code_rows(&neighbor).is_empty());
}

#[test]
fn streaming_fences_preview_in_group_and_converge_after_completion() {
    for fence in ["```js", "~~~javascript"] {
        for closed in [false, true] {
            for invocation in [false, true] {
                let mut r = resource(vec![]);
                let mut p = Presentation::default();
                let mut groups = minipi_ui_message::groups::ActivityGroups::default();
                apply_pi_event(
                    &mut r,
                    (PiEvent::MessageStart {
                        message: NormalizedMessage::new(MessageRole::Assistant, vec![], json!({})),
                    })
                    .into(),
                );
                let mut text = String::new();
                let mut preview_key = None;
                let mut chunks = vec![
                    format!("Leading prose.\n{fence}\n"),
                    "actual".into(),
                    "();\n".into(),
                    format!("{}\n", &fence[..3]),
                ];
                if !closed {
                    chunks.pop();
                }
                for chunk in chunks {
                    text.push_str(&chunk);
                    apply_pi_event(
                        &mut r,
                        (PiEvent::MessageUpdate {
                            delta: MessageDelta::Text {
                                index: 0,
                                delta: chunk,
                            },
                        })
                        .into(),
                    );
                    p.update(&r, |_, _| true);
                    assert!(
                        code_rows(&p).is_empty(),
                        "preview is not execution evidence"
                    );
                    let previews = p.rows.iter().filter(|row| matches!(&row.body,
                    DisplayBody::Information(info) if info.kind == projection::InformationKind::CodePreview
                )).collect::<Vec<_>>();
                    assert_eq!(previews.len(), 1, "including the unclosed empty fence");
                    let preview = previews[0];
                    assert_eq!(*preview_key.get_or_insert(preview.key), preview.key);
                    let DisplayBody::Information(info) = &preview.body else {
                        unreachable!()
                    };
                    assert_eq!(
                        info.state,
                        Some(minipi_domain::ActivityState::Running),
                        "preview preserves the adapter's live message state"
                    );
                    assert!(!info.error);
                    let displayed = p
                        .rows
                        .iter()
                        .flat_map(|row| match &row.body {
                            DisplayBody::Prose { blocks, .. } => blocks
                                .iter()
                                .filter_map(|block| block.text.as_deref())
                                .collect::<Vec<_>>(),
                            DisplayBody::Information(info) => info
                                .sections
                                .iter()
                                .flat_map(|section| {
                                    section.contents.iter().map(|content| content.text.as_ref())
                                })
                                .collect(),
                            _ => vec![],
                        })
                        .collect::<String>();
                    assert_eq!(displayed, text, "each streamed byte appears exactly once");
                    groups.rebuild(&p.rows, |_| true);
                    assert_eq!(groups.headers.len(), 1);
                    let group = groups.headers.values().next().unwrap();
                    assert!(group.children.iter().any(|row| row.key == preview.key));
                    assert!(matches!(&p.rows[0].body, DisplayBody::Prose { .. }));
                }
                let mut blocks = vec![ContentBlock::Text(text.clone())];
                if invocation {
                    // The existing workflow selector supports backtick JS fences only.
                    blocks.push(reply_workflow_call("workflow", json!({"workflow":true})));
                }
                apply_pi_event(
                    &mut r,
                    (PiEvent::MessageEnd {
                        message: NormalizedMessage::new(
                            MessageRole::Assistant,
                            blocks.clone(),
                            json!({}),
                        ),
                    })
                    .into(),
                );
                p.update(&r, |_, _| true);
                assert!(!p.rows.iter().any(|row| matches!(&row.body,
                DisplayBody::Information(info) if info.kind == projection::InformationKind::CodePreview
            )));
                assert_eq!(recovered(&p), recovered(&projected_workflow(blocks)));
                if invocation && closed && fence == "```js" {
                    assert_eq!(code_rows(&p)[0].key, preview_key.unwrap());
                } else {
                    assert!(code_rows(&p).is_empty());
                    assert!(matches!(&p.rows[0].body, DisplayBody::Prose { .. }));
                }
            }
        }
    }
}
