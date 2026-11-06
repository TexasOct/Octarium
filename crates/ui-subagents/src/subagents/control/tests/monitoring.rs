//! Monitoring, canonical history and bounded stream projection.
use super::*;

#[gpui_kit::test]
fn monitoring_stream_admission_rejects_regression_retired_attempt_and_foreign_target(
    cx: &mut TestAppContext,
) {
    let ((surface, mut source, _), cx) = setup(cx);
    source.backend.next();
    let SubagentInspectionRequest::Observation(request) =
        surface.read_with(cx, |s, _| s.request.clone().unwrap());
    let mut raw = json!({"kind":"octarium.subagents.inspect-reply","version":1,"requestId":request.request_id,"target":request.target,"revision":1,
        "messages":[],"fields":{"task":"absent","transcript":"available","output":"absent"},"truncated":{"task":false,"messages":0,"transcript":false,"finalOutput":false},
        "stream":{"attempt":"first","sequence":2,"sessionId":"child","messages":[{"key":"one","role":"assistant","kind":"text","text":"answer","phase":"streaming"}]}});
    for (attempt, revision, sequence, node, expected) in [
        ("first", 1, 2, "child:0", "first"),
        ("first", 1, 1, "child:0", "first"),
        ("second", 2, 1, "child:0", "first"),
        ("foreign", 3, 99, "child:0", "first"),
        ("third", 4, 100, "same-name-foreign", "first"),
    ] {
        raw["stream"]["attempt"] = json!(attempt);
        raw["stream"]["sequence"] = json!(sequence);
        raw["revision"] = json!(revision);
        raw["target"]["nodeId"] = json!(node);
        let incoming = ObservationInspection {
            history: None,
            source: raw.to_string(),
            reply: normalized_reply(raw.clone()),
        };
        source.update(cx, |r| {
            r.conversation_mut()
                .apply(PiEvent::Subagents(SubagentEvent::Observation(
                    ObservationEvent::Inspection(Some(Box::new(incoming))),
                )))
        });
        draw(cx);
        assert_eq!(
            surface.read_with(cx, |s, _| s
                .observed_reply
                .as_ref()
                .unwrap()
                .reply
                .stream
                .as_ref()
                .unwrap()
                .attempt
                .clone()),
            expected
        );
    }
}

#[gpui_kit::test]
fn monitoring_dirty_in_flight_drains_once_and_idle_close_reconnect_are_event_driven(
    cx: &mut TestAppContext,
) {
    let ((surface, mut source, _), cx) = setup(cx);
    let initial = surface.read_with(cx, |s, _| s.request.clone().unwrap());
    let initial_command = source.backend.next();
    if let Command::InspectSubagentObservation { lease, request } = initial_command.payload {
        initial_command
            .completion
            .complete(Ok(CommandResult::ObservationInspectionDispatched {
                lease,
                request,
            }))
            .unwrap();
        source.sessions.drain(cx);
    }
    let bump = |source: &mut SessionSource, revision, cx: &mut VisualTestContext| {
        source.update(cx, |r| {
            let mut snapshot = r
                .conversation()
                .subagent_observation
                .snapshot
                .clone()
                .unwrap();
            snapshot.revision = revision;
            r.conversation_mut()
                .apply(PiEvent::Subagents(SubagentEvent::Observation(
                    ObservationEvent::Snapshot(Some(Box::new(snapshot))),
                )));
        });
        draw(cx);
    };
    bump(&mut source, 2, cx);
    bump(&mut source, 3, cx);
    assert_eq!(
        surface.read_with(cx, |s, _| s.request.clone()),
        Some(initial.clone())
    );
    assert!(
        source.backend.try_next().is_none(),
        "dirty pending requests coalesce"
    );
    let reply_for = |request: &SubagentInspectionRequest, revision| {
        let SubagentInspectionRequest::Observation(request) = request;
        let raw = json!({"kind":"octarium.subagents.inspect-reply","version":1,"requestId":request.request_id,"target":request.target,"revision":revision,
            "messages":[],"fields":{"task":"absent","transcript":"available","output":"absent"},
            "truncated":{"task":false,"messages":0,"finalOutput":false,"transcript":false},
            "stream":{"attempt":"attempt","sequence":revision,"sessionId":"child","messages":[{"key":"text","role":"assistant","kind":"text","text":"live answer","phase":"streaming"}]}});
        ObservationInspection {
            history: None,
            source: raw.to_string(),
            reply: normalized_reply(raw),
        }
    };
    let publish = |source: &mut SessionSource, reply, cx: &mut VisualTestContext| {
        source.update(cx, |r| {
            r.conversation_mut()
                .apply(PiEvent::Subagents(SubagentEvent::Observation(
                    ObservationEvent::Inspection(Some(Box::new(reply))),
                )))
        });
        draw(cx);
    };
    publish(&mut source, reply_for(&initial, 1), cx);
    let next = surface.read_with(cx, |s, _| {
        s.request.clone().unwrap_or_else(|| {
            panic!(
                "request missing: failure={:?} loading={} dirty={}",
                s.failure, s.loading, s.detail_dirty
            )
        })
    });
    assert_ne!(
        initial, next,
        "in-flight invalidation survives the older reply"
    );
    let dispatched = source.backend.next();
    let Command::InspectSubagentObservation { lease, request } = dispatched.payload else {
        panic!("replacement inspect")
    };
    dispatched
        .completion
        .complete(Ok(CommandResult::ObservationInspectionDispatched {
            lease,
            request,
        }))
        .unwrap();
    let withdrawal = source.backend.next();
    assert!(matches!(
        withdrawal.payload,
        Command::CancelSubagentInspection { .. }
    ));
    withdrawal
        .completion
        .complete(Ok(CommandResult::Applied { revision: 0 }))
        .unwrap();
    source.sessions.drain(cx);
    publish(&mut source, reply_for(&initial, 99), cx);
    assert!(
        surface.read_with(cx, |s, _| s.loading),
        "late request cannot settle newer request"
    );
    publish(&mut source, reply_for(&next, 3), cx);
    for _ in 0..4 {
        source.publish(cx);
        draw(cx);
    }
    assert!(
        source.backend.try_next().is_none(),
        "own detail publications must not inspect"
    );
    cx.executor().advance_clock(Duration::from_secs(8));
    draw(cx);
    assert!(
        source.backend.try_next().is_none(),
        "idle has no timer reads"
    );
    source.update(cx, |r| {
        r.conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Observation(
                ObservationEvent::Snapshot(None),
            )))
    });
    draw(cx);
    assert!(
        surface.read_with(cx, |s, _| s.observed_reply.is_some()),
        "disconnect retains actual last evidence"
    );
    let withdrawal = source.backend.next();
    assert!(matches!(
        withdrawal.payload,
        Command::CancelSubagentInspection { .. }
    ));
    withdrawal
        .completion
        .complete(Ok(CommandResult::Applied { revision: 0 }))
        .unwrap();
    source.sessions.drain(cx);
    bump(&mut source, 4, cx);
    assert!(matches!(
        source.backend.next().payload,
        Command::InspectSubagentObservation { .. }
    ));
    surface.update(cx, |s, cx| s.set_agent_active(false, cx));
    draw(cx);
    source.backend.next();
    bump(&mut source, 5, cx);
    assert!(
        source.backend.try_next().is_none(),
        "inactive closes observer and read lease"
    );
}

#[gpui_kit::test]
fn execution_failure_remains_visible_when_canonical_history_recovers_projection_loss(
    cx: &mut TestAppContext,
) {
    let ((surface, mut source, _), cx) = setup(cx);
    let SubagentInspectionRequest::Observation(request) =
        surface.read_with(cx, |s, _| s.request.clone().unwrap());
    source.backend.next();
    let raw = json!({"kind":"octarium.subagents.inspect-reply","version":1,"requestId":request.request_id,"target":request.target,"revision":1,
        "status":"failed","executionError":"Subagent timed out after 1800000ms.",
        "fields":{"task":"absent","transcript":"available","output":"absent"},
        "truncated":{"task":false,"messages":0,"transcript":false,"finalOutput":false},
        "history":{"version":1,"sessionId":"child","entries":[],"leafId":null,"executionLeafId":"canonical",
            "error":"Native monitoring failed; Refresh to retry","truncated":{"earlier":true,"oversizedRecords":0,"malformedRecords":0,"partialRecords":0}},
        "stream":{"attempt":"a","sequence":2,"sessionId":"child","contentLoss":{"canonicalIds":["canonical"],"unidentified":false},"messages":[
            {"key":"one","role":"assistant","kind":"text","text":"bounded prefix","canonicalId":"canonical","phase":"complete"}]}});
    let mut inspection = ObservationInspection {
        history: None,
        source: raw.to_string(),
        reply: normalized_reply(raw),
    };
    source.update(cx, |r| {
        r.conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Observation(
                ObservationEvent::Inspection(Some(Box::new(inspection.clone()))),
            )))
    });
    draw(cx);
    cx.update(|window, _| {
        assert!(window.find("agent-content-loss").visible());
        assert!(window.find("agent-execution-error").visible());
        assert!(window.find("agent-history-error").visible());
    });
    cx.update(|window, cx| {
        assert!(window.find("session-message-prose").visible());
        window.click("sa-copy", cx);
        let copied = cx.read_from_clipboard().unwrap().text().unwrap();
        assert!(copied.contains("bounded prefix"));
        assert!(!copied.contains("resumed attempt B"));
    });
    inspection.history = Some(crate::pi::history::entry::decode_history_batch(
        json!({"leafId":"canonical","entries":[
        {"type":"message","id":"canonical","parentId":null,"message":{"role":"assistant","content":"complete committed answer"}},
        {"type":"message","id":"successor-B","parentId":"canonical","message":{"role":"assistant","content":"resumed attempt B"}}]}),
    ));
    source.update(cx, |r| {
        r.conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Observation(
                ObservationEvent::Inspection(Some(Box::new(inspection))),
            )))
    });
    draw(cx);
    cx.update(|window, _| {
        assert!(window.try_find("agent-content-loss").is_none());
        assert!(window.find("agent-execution-error").visible());
        assert!(window.find("agent-history-error").visible());
    });
    cx.update(|window, cx| {
        assert!(window.find("session-message-prose").visible());
        window.click("sa-copy", cx);
        let copied = cx.read_from_clipboard().unwrap().text().unwrap();
        assert!(copied.contains("complete committed answer"));
        assert!(!copied.contains("bounded prefix"));
        assert!(!copied.contains("resumed attempt B"));
    });
    assert_eq!(
        surface
            .read_with(cx, |s, _| s
                .observed_reply
                .as_ref()
                .unwrap()
                .reply
                .execution_error
                .clone())
            .as_deref(),
        Some("Subagent timed out after 1800000ms.")
    );
}

#[gpui_kit::test]
fn bounded_copy_canonical_handoff_cases(cx: &mut TestAppContext) {
    for (label, thinking) in [("two text blocks", false), ("answer after thinking", true)] {
        eprintln!("multiblock copy handoff case: {label}");
        assert_multiblock_copy_handoff(cx, thinking);
    }
}

fn assert_multiblock_copy_handoff(cx: &mut TestAppContext, thinking: bool) {
    let ((surface, mut source, _), cx) = setup(cx);
    let SubagentInspectionRequest::Observation(request) =
        surface.read_with(cx, |s, _| s.request.clone().unwrap());
    source.backend.next();
    let first_text = "first block **exact** 中文\n";
    let answer = "final answer tail *must survive* 🦀\n";
    let first = if thinking {
        json!({"type":"thinking","thinking":first_text})
    } else {
        json!({"type":"text","text":first_text})
    };
    let last = json!({"type":"text","text":answer});
    let original = json!({"role":"assistant","content":[first,last],"provider":"child-provider","model":"child-model","durationMs":42});
    // Match the real producer's per-block envelopes, then cross the Pi adapter.
    // Adjacent messageKey/blockOffset projections merge into one typed message;
    // the first projection's preview remains only first_text.
    let projections: Vec<_> = [first.clone(), last.clone()]
        .into_iter()
        .enumerate()
        .map(|(offset, block)| {
            let mut envelope = original.clone();
            envelope["content"] = json!([block]);
            json!({"key":format!("one:{offset}"),"messageKey":"one","blockOffset":offset,
            "role":"assistant","kind":"text","text":if offset == 0 {first_text} else {answer},
            "rawMessage":envelope,"content":[block],"canonicalId":"canonical","phase":"complete"})
        })
        .collect();
    let raw = json!({"kind":"octarium.subagents.inspect-reply","version":1,"requestId":request.request_id,"target":request.target,"revision":1,
        "status":"failed","executionError":"Attempt A execution failed",
        "fields":{"task":"absent","transcript":"available","output":"absent"},
        "truncated":{"task":false,"messages":0,"transcript":false,"finalOutput":false},
        "history":{"version":1,"sessionId":"child","entries":[],"leafId":null,"executionLeafId":"canonical",
            "error":"Native history unavailable; Refresh to retry","truncated":{"earlier":true,"oversizedRecords":0,"malformedRecords":0,"partialRecords":0}},
        "stream":{"attempt":"a","sequence":2,"sessionId":"child","contentLoss":{"canonicalIds":["canonical"],"unidentified":false},"messages":projections}});
    let mut inspection = ObservationInspection {
        history: None,
        source: raw.to_string(),
        reply: normalized_reply(raw),
    };
    let stream = inspection.reply.stream.as_ref().unwrap();
    assert_eq!(stream.messages.len(), 1, "actual adapter rejoins blocks");
    assert_eq!(
        stream.messages[0].text, first_text,
        "preview does not represent the merged message"
    );
    assert_eq!(
        stream.messages[0]
            .normalized
            .as_ref()
            .unwrap()
            .message
            .blocks
            .len(),
        2
    );
    source.update(cx, |r| {
        r.conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Observation(
                ObservationEvent::Inspection(Some(Box::new(inspection.clone()))),
            )))
    });
    draw(cx);
    let live_source = surface.read_with(cx, |s, _| s.agent_source().unwrap());
    cx.update(|window, cx| {
        assert!(
            window
                .within("session-reading-column-1")
                .find("session-message-prose")
                .visible()
        );
        assert!(window.find("agent-content-loss").visible());
        assert!(window.find("agent-execution-error").visible());
        assert!(window.find("agent-history-error").visible());
        window.click("sa-copy", cx);
        let copied = cx.read_from_clipboard().unwrap().text().unwrap();
        assert!(
            copied.contains("final answer tail"),
            "complete answer must survive merged preview: {copied}"
        );
        assert_eq!(
            copied, live_source,
            "toolbar and production Agent menu share agent_source"
        );
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&copied).unwrap(),
            original,
            "Copy retains all blocks and original metadata"
        );
    });
    inspection.history = Some(crate::pi::history::entry::decode_history_batch(
        json!({"leafId":"canonical","entries":[
            {"type":"message","id":"canonical","parentId":null,"message":original},
            {"type":"message","id":"successor-B","parentId":"canonical","message":{"role":"assistant","content":"resumed attempt B must stay hidden"}}
        ]}),
    ));
    source.update(cx, |r| {
        r.conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Observation(
                ObservationEvent::Inspection(Some(Box::new(inspection))),
            )))
    });
    draw(cx);
    let canonical_source = surface.read_with(cx, |s, _| s.agent_source().unwrap());
    cx.update(|window, cx| {
        assert!(
            window
                .within("session-reading-column-1")
                .find("session-message-prose")
                .visible()
        );
        assert!(window.try_find("agent-content-loss").is_none());
        assert!(window.find("agent-execution-error").visible());
        assert!(window.find("agent-history-error").visible());
        window.click("sa-copy", cx);
        let copied = cx.read_from_clipboard().unwrap().text().unwrap();
        assert_eq!(copied, canonical_source);
        assert!(copied.contains("final answer tail"));
        assert!(!copied.contains("successor-B"));
        assert!(!copied.contains("resumed attempt B"));
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&copied).unwrap()["message"],
            original
        );
    });
    assert!(
        source.backend.try_next().is_none(),
        "Copy/hydration never submits or refreshes"
    );
}

#[gpui_kit::test]
fn monitoring_canonical_id_merge_and_history_failure_keep_good_batch(cx: &mut TestAppContext) {
    let ((surface, mut source, _), cx) = setup(cx);
    let SubagentInspectionRequest::Observation(request) =
        surface.read_with(cx, |s, _| s.request.clone().unwrap());
    source.backend.next();
    let entry = json!({"type":"message","id":"canonical","parentId":null,"message":{"role":"assistant","content":[{"type":"text","text":"committed"}]}});
    let raw = json!({"kind":"octarium.subagents.inspect-reply","version":1,"requestId":request.request_id,"target":request.target,"revision":1,
        "messages":[{"kind":"text","role":"assistant","text":"compatibility duplicate"}],
        "fields":{"task":"absent","transcript":"available","output":"absent"},"truncated":{"task":false,"messages":0,"transcript":false,"finalOutput":false},
        "history":{"version":1,"sessionId":"child","entries":[],"leafId":null,"error":"Native monitoring failed; Refresh to retry","truncated":{"earlier":false,"oversizedRecords":0,"malformedRecords":0,"partialRecords":0}},
        "stream":{"attempt":"a","sequence":2,"sessionId":"child","committedThrough":"advisory","messages":[
            {"key":"one","role":"assistant","kind":"text","text":"committed","canonicalId":"canonical","phase":"complete"},
            {"key":"two","role":"assistant","kind":"text","text":"last live text","canonicalId":"not-adopted-yet","phase":"complete"}]}});
    let inspection = ObservationInspection {
        history: Some(crate::pi::history::entry::decode_history_batch(
            json!({"entries":[entry],"leafId":"canonical"}),
        )),
        source: raw.to_string(),
        reply: normalized_reply(raw),
    };
    assert_eq!(
        crate::stream::live_messages(&inspection)
            .iter()
            .map(|m| m.text.as_str())
            .collect::<Vec<_>>(),
        ["last live text"]
    );
    source.update(cx, |r| {
        r.conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Observation(
                ObservationEvent::Inspection(Some(Box::new(inspection))),
            )))
    });
    draw(cx);
    cx.update(|window, _| assert!(window.find("agent-history-error").visible()));
    let transcript = surface.read_with(cx, |s, _| s.child_transcript.clone());
    assert_eq!(
        transcript.read_with(cx, |s, _| s.retained_history().len()),
        1
    );
    assert!(source.backend.try_next().is_none());
}

#[gpui_kit::test]
fn monitoring_history_before_commit_mapping_keeps_coherent_capture_until_exact_id(
    cx: &mut TestAppContext,
) {
    let ((surface, mut source, _), cx) = setup(cx);
    source.backend.next();
    let SubagentInspectionRequest::Observation(request) =
        surface.read_with(cx, |s, _| s.request.clone().unwrap());
    let mut raw = json!({"kind":"octarium.subagents.inspect-reply","version":1,"requestId":request.request_id,"target":request.target,"revision":1,
        "messages":[],"fields":{"task":"absent","transcript":"available","output":"absent"},"truncated":{"task":false,"messages":0,"transcript":false,"finalOutput":false},
        "history":{"version":1,"sessionId":"child","entries":[],"leafId":null,"truncated":{"earlier":false,"oversizedRecords":0,"malformedRecords":0,"partialRecords":0}},
        "stream":{"attempt":"a","sequence":1,"sessionId":"child","messages":[{"key":"one","role":"assistant","kind":"text","text":"answer","phase":"complete"}]}});
    let batch = crate::pi::history::entry::decode_history_batch(
        json!({"entries":[{"type":"message","id":"actual-record","parentId":null,"message":{"role":"assistant","content":"answer"}}],"leafId":"actual-record"}),
    );
    for phase in 0..4 {
        if phase == 2 {
            raw["stream"]["sequence"] = json!(2);
        }
        if phase == 3 {
            raw["stream"]["sequence"] = json!(3);
            raw["stream"]["messages"][0]["canonicalId"] = json!("actual-record");
        }
        let incoming = ObservationInspection {
            history: (phase > 0).then(|| batch.clone()),
            source: raw.to_string(),
            reply: normalized_reply(raw.clone()),
        };
        source.update(cx, |r| {
            r.conversation_mut()
                .apply(PiEvent::Subagents(SubagentEvent::Observation(
                    ObservationEvent::Inspection(Some(Box::new(incoming))),
                )))
        });
        draw(cx);
        let adopted = surface.read_with(cx, |s, _| s.observed_reply.clone().unwrap());
        assert_eq!(adopted.history.is_some(), phase == 3);
        assert_eq!(
            crate::stream::live_messages(&adopted).len(),
            usize::from(phase < 3)
        );
        // Render inputs are cached once per adoption. Recomputing them here is
        // the reference, so an adoption path that forgot to refresh the cache
        // fails instead of showing stale evidence.
        let (cached, expected) = surface.read_with(cx, |s, _| {
            (
                s.child_evidence.history_key.clone(),
                crate::stream::ChildEvidenceCache::derive(s.observed_reply.as_ref()).history_key,
            )
        });
        assert_eq!(cached, expected, "adoption must refresh the evidence cache");
    }
    assert!(
        source.backend.try_next().is_none(),
        "native history adoption never self-inspects"
    );
}
