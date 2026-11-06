//! Large and bounded evidence payloads plus mounted stream rendering.
use super::*;

#[gpui_kit::test]
fn agent_same_wire_history_adopts_full_batches_and_copies_selected_records(
    cx: &mut TestAppContext,
) {
    let ((surface, mut source, _), cx) = setup(cx);
    let command = source.backend.next();
    let Command::InspectSubagentObservation { request, .. } = command.payload else {
        panic!("inspection")
    };
    let entries: Vec<_> = (0..301usize)
        .map(|n| {
            json!({"type":"message","id":format!("m{n}"),
        "parentId":n.checked_sub(1).map(|p|format!("m{p}")),
        "message":{"role":"user","content":format!("Original record {n}")}})
        })
        .collect();
    let reply = json!({"kind":"octarium.subagents.inspect-reply","version":1,"requestId":request.request_id,
        "target":request.target,"revision":1,"task":"task","messages":[],
        "fields":{"task":"available","transcript":"available","output":"absent"},
        "truncated":{"task":false,"messages":299,"finalOutput":false,"transcript":true},
        "history":{"version":1,"sessionId":"child","leafId":"m299","entries":[entries[299]],
        "truncated":{"earlier":true,"oversizedRecords":0,"malformedRecords":0,"partialRecords":0}}});
    // The producer's wire source never changes, only the backend's full batch does.
    for count in [1, 300, 301] {
        let selected = if count == 1 {
            vec![entries[299].clone()]
        } else {
            entries[..count].to_vec()
        };
        let leaf = if count == 1 {
            "m299".into()
        } else {
            format!("m{}", count - 1)
        };
        let inspection = octarium_domain::session::subagents::observation::ObservationInspection {
            history: Some(crate::pi::history::entry::decode_history_batch(
                json!({"entries":selected,"leafId":leaf}),
            )),
            source: reply.to_string(),
            reply: normalized_reply(reply.clone()),
        };
        source.update(cx, |resource| {
            resource
                .conversation_mut()
                .apply(PiEvent::Subagents(SubagentEvent::Observation(
                    ObservationEvent::Inspection(Some(Box::new(inspection))),
                )))
        });
        draw(cx);
        let transcript = surface.read_with(cx, |surface, _| surface.child_transcript.clone());
        transcript.read_with(cx, |view, _| {
            assert_eq!(view.retained_history().len(), count);
            assert_eq!(
                view.retained_history().last().unwrap().id.as_deref(),
                Some(leaf.as_str())
            );
        });
        cx.update(|window, cx| {
            window.click("sa-copy", cx);
            assert_eq!(
                cx.read_from_clipboard().and_then(|item| item.text()),
                Some(
                    selected
                        .iter()
                        .map(|entry| serde_json::to_string(entry).unwrap())
                        .collect::<Vec<_>>()
                        .join("\n")
                )
            );
        });
    }
    assert!(source.backend.try_next().is_none());
}

#[gpui_kit::test]
fn bounded_tool_evidence_toolbar_copies_exact_original_transcript_source(cx: &mut TestAppContext) {
    let ((surface, mut source, _), cx) = setup(cx);
    let command = source.backend.next();
    let Command::InspectSubagentObservation { request, .. } = command.payload else {
        panic!("inspection only")
    };
    let answer = "Actual assistant output";
    let input = " {\"path\":\"中文.rs\"} ";
    let result = "original result\n".repeat(1000);
    let raw = json!({"kind":"octarium.subagents.inspect-reply","version":1,
        "requestId":request.request_id,"target":request.target,"revision":1,
        "messages":[
            {"role":"assistant","kind":"text","text":answer},
            {"role":"assistant","kind":"toolCall","name":"read","text":input},
            {"role":"toolResult","kind":"toolResult","name":"read","text":result}
        ],
        "fields":{"task":"absent","transcript":"available","output":"absent"},
        "truncated":{"task":false,"messages":0,"finalOutput":false,"transcript":false}});
    let inspection = ObservationInspection {
        history: None,
        source: raw.to_string(),
        reply: normalized_reply(raw),
    };
    source.update(cx, |resource| {
        resource
            .conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Observation(
                ObservationEvent::Inspection(Some(Box::new(inspection))),
            )));
    });
    draw(cx);
    assert!(surface.read_with(cx, |surface, _| {
        surface
            .observed_reply
            .as_ref()
            .is_some_and(|reply| reply.history.is_none())
    }));
    cx.update(|window, cx| {
        assert!(window.find("child-canonical-conversation").visible());
        window.click("sa-copy", cx);
        assert_eq!(
            cx.read_from_clipboard().and_then(|item| item.text()),
            Some([answer, input, &result].join("\n\n"))
        );
    });
    assert!(
        source.backend.try_next().is_none(),
        "source Copy neither inspects nor submits"
    );
}

#[gpui_kit::test]
fn mounted_stream_resource_updates_render_partial_output_without_refresh(cx: &mut TestAppContext) {
    use octarium_ui_message::presentation::DisplayBody;
    let ((surface, mut source, _), cx) = setup(cx);
    source.backend.next();
    let SubagentInspectionRequest::Observation(request) =
        surface.read_with(cx, |s, _| s.request.clone().unwrap());
    let mut raw = json!({"kind":"octarium.subagents.inspect-reply","version":1,"requestId":request.request_id,"target":request.target,"revision":1,
        "messages":[],"fields":{"task":"absent","transcript":"available","output":"absent"},"truncated":{"task":false,"messages":0,"transcript":false,"finalOutput":false},
        "stream":{"attempt":"mounted","sequence":1,"sessionId":"child","taskMessageKey":"delegated-task","messages":[
            {"key":"task","messageKey":"delegated-task","blockOffset":0,"role":"user","kind":"text","text":"long original task ".repeat(60),"phase":"complete"},
            {"key":"call","role":"assistant","kind":"toolCall","name":"bash","text":"{}","toolCallId":"mounted-call","content":[{"type":"toolCall","id":"mounted-call","name":"bash","arguments":{"command":"printf partial"}}],"phase":"complete"},
            {"key":"result","role":"toolResult","kind":"toolResult","name":"bash","text":"first partial","toolCallId":"mounted-call","content":[{"type":"text","text":"first partial"}],"phase":"streaming"}]}});
    let publish =
        |source: &mut SessionSource, raw: &serde_json::Value, cx: &mut VisualTestContext| {
            let inspection = ObservationInspection {
                history: raw.get("history").map(|history| {
                    crate::pi::history::entry::decode_history_batch(history.clone())
                }),
                source: raw.to_string(),
                reply: normalized_reply(raw.clone()),
            };
            source.update(cx, |r| {
                r.conversation_mut()
                    .apply(PiEvent::Subagents(SubagentEvent::Observation(
                        ObservationEvent::Inspection(Some(Box::new(inspection))),
                    )));
            });
            draw(cx);
        };
    publish(&mut source, &raw, cx);
    let transcript = surface.read_with(cx, |s, _| s.child_transcript.clone());
    let (key, group) = transcript.read_with(cx, |view, _| {
        let state = view.transcript_state();
        let presentation = state.presentation.borrow();
        let (index, row) = presentation.rows.iter().enumerate().find(|(_, row)| matches!(&row.body, DisplayBody::Information(info) if info.kind.is_tool())).expect("the real invocation is a tool or terminal row");
        let group = state.activity_groups.borrow().headers.iter().find(|(_, group)| group.range.contains(&index)).map(|(key, _)| key.disclosure());
        (row.key.disclosure(), group)
    });
    if let Some(group) = group {
        cx.update(|window, cx| window.click(format!("{group}-header"), cx));
        draw(cx);
    }
    cx.update(|window, cx| window.click(format!("{key}-header"), cx));
    draw(cx);
    for (sequence, text) in [(1, "first partial"), (2, "second partial")] {
        if sequence == 2 {
            raw["stream"]["sequence"] = json!(sequence);
            raw["stream"]["messages"][2]["text"] = json!(text);
            raw["stream"]["messages"][2]["content"][0]["text"] = json!(text);
            publish(&mut source, &raw, cx);
        }
        cx.update(|window, cx| {
            let payload = window.find(format!("{key}-payload-1-0"));
            assert!(payload.visible());
            assert_eq!(payload.label(), Some(text));
            window.click(format!("{key}-payload-1-0-copy-control"), cx);
            assert_eq!(
                cx.read_from_clipboard().and_then(|item| item.text()),
                Some(text.into())
            );
        });
        transcript.read_with(cx, |view, _| {
            let state = view.transcript_state();
            let presentation = state.presentation.borrow();
            assert_eq!(
                presentation.rows.len(),
                2,
                "a normal user message and one actual-ID tool"
            );
            assert!(matches!(
                &presentation.rows[0].body,
                DisplayBody::Prose {
                    role: octarium_domain::session::message::MessageRole::User,
                    ..
                }
            ));
            let DisplayBody::Information(info) = &presentation.rows[1].body else {
                panic!("tool")
            };
            assert_eq!(info.state, Some(octarium_domain::ActivityState::Running));
        });
    }
    raw["stream"]["sequence"] = json!(3);
    raw["stream"]["messages"][2]["phase"] = json!("complete");
    raw["stream"]["messages"][2]["text"] = json!("final output");
    raw["stream"]["messages"][2]["content"][0]["text"] = json!("final output");
    publish(&mut source, &raw, cx);
    transcript.read_with(cx, |view, _| {
        let state = view.transcript_state();
        let presentation = state.presentation.borrow();
        assert_eq!(presentation.rows.len(), 2);
        let DisplayBody::Information(info) = &presentation.rows[1].body else {
            panic!("tool")
        };
        assert_eq!(info.state, Some(octarium_domain::ActivityState::Succeeded));
    });
    raw["stream"]["sequence"] = json!(4);
    raw["stream"]["taskEntryId"] = json!("task-record");
    raw["stream"]["messages"][0]["canonicalId"] = json!("task-record");
    raw["stream"]["messages"][1]["canonicalId"] = json!("call-record");
    raw["stream"]["messages"][2]["canonicalId"] = json!("result-record");
    raw["history"] = json!({
        "version":1,"sessionId":"child","leafId":"result-record",
        "entries":[
            {"type":"message","id":"task-record","parentId":null,"message":{"role":"user","content":raw["stream"]["messages"][0]["text"]}},
            {"type":"message","id":"call-record","parentId":"task-record","message":{"role":"assistant","content":raw["stream"]["messages"][1]["content"]}},
            {"type":"message","id":"result-record","parentId":"call-record","message":{"role":"toolResult","toolCallId":"mounted-call","toolName":"bash","content":[{"type":"text","text":"final output"}]}}
        ],
        "truncated":{"earlier":false,"oversizedRecords":0,"malformedRecords":0,"partialRecords":0},"error":null
    });
    publish(&mut source, &raw, cx);
    let (final_key, final_group) = transcript.read_with(cx, |view, _| {
        assert_eq!(view.retained_history().len(), 3);
        let state = view.transcript_state();
        let presentation = state.presentation.borrow();
        assert_eq!(
            presentation.rows.len(),
            2,
            "canonical handoff must not duplicate live records"
        );
        assert!(matches!(&presentation.rows[0].body,
            DisplayBody::Prose { role: octarium_domain::session::message::MessageRole::User, blocks }
                if blocks.iter().any(|block| block.text.as_deref() == Some("long original task ".repeat(60).as_str()))
        ), "marked delegated user remains visible after canonical commit");
        let DisplayBody::Information(info) = &presentation.rows[1].body else {
            panic!("tool")
        };
        assert_eq!(info.state, Some(octarium_domain::ActivityState::Succeeded));
        let output: Vec<_> = info
            .sections
            .iter()
            .filter(|section| section.kind == octarium_ui_message::presentation::SectionKind::Output)
            .flat_map(|section| {
                section
                    .contents
                    .iter()
                    .map(|content| content.text.to_string())
            })
            .collect();
        assert_eq!(output, vec!["final output"]);
        let group = state
            .activity_groups
            .borrow()
            .headers
            .iter()
            .find(|(_, group)| group.range.contains(&1))
            .map(|(key, _)| key.disclosure());
        (presentation.rows[1].key.disclosure(), group)
    });
    if let Some(group) = final_group {
        let collapsed =
            cx.update(|window, _| window.try_find(format!("{final_key}-header")).is_none());
        if collapsed {
            cx.update(|window, cx| window.click(format!("{group}-header"), cx));
            draw(cx);
        }
    }
    cx.update(|window, _| {
        assert!(
            window
                .within(final_key)
                .find("session-detail-summary")
                .visible()
        );
    });
    assert!(
        source.backend.try_next().is_none(),
        "resource publications do not request Refresh"
    );
}
