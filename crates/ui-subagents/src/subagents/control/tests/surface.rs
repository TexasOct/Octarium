//! Toolbar copy and dock surface composition.
use super::*;

#[gpui_kit::test]
fn canonical_toolbar_copy_uses_original_records_without_querying(cx: &mut TestAppContext) {
    let ((surface, mut source, _), cx) = setup(cx);
    let command = source.backend.next();
    let Command::InspectSubagentObservation { request, .. } = command.payload else {
        panic!("inspection only")
    };
    let entries = json!([
        {"type":"message","id":"original","parentId":null,"message":{"role":"assistant","content":[{"type":"thinking","thinking":"literal **reason**"},{"type":"toolCall","id":"call","name":"read","arguments":{"path":"x"}}]}},
        {"type":"future","id":"opaque","parentId":"original","data":{"keep":true}}
    ]);
    let reply = json!({"kind":"octarium.subagents.inspect-reply","version":1,"requestId":request.request_id,"target":request.target,"revision":1,
        "task":"different task", "messages":[],"transcript":"different summary",
        "fields":{"task":"available","transcript":"available","output":"absent"},
        "truncated":{"task":false,"messages":0,"finalOutput":false,"transcript":false},
        "history":{"version":1,"sessionId":"child","leafId":"opaque","entries":entries,"truncated":{"earlier":true,"oversizedRecords":0,"malformedRecords":0,"partialRecords":0}}});
    let inspection = octarium_domain::session::subagents::observation::ObservationInspection {
        history: Some(crate::pi::history::entry::decode_history_batch(
            json!({"entries":entries,"leafId":"opaque"}),
        )),
        source: reply.to_string(),
        reply: normalized_reply(reply),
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
            .is_some_and(|reply| reply.history.is_some())
    }));
    cx.update(|window, cx| {
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("sentinel".into()));
        window.click("sa-copy", cx);
        assert_eq!(
            cx.read_from_clipboard().and_then(|item| item.text()),
            Some(
                entries
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|entry| serde_json::to_string(entry).unwrap())
                    .collect::<Vec<_>>()
                    .join("\n")
            )
        );
    });
    assert!(
        source.backend.try_next().is_none(),
        "copy and replay must not send or launch"
    );
}

#[gpui_kit::test]
fn child_dock_reader_has_shared_body_without_fixed_chrome_or_input(cx: &mut TestAppContext) {
    let ((surface, mut source, _), cx) = setup_panel(cx, "agent-owner".into(), false);
    let command = source.backend.next();
    let Command::InspectSubagentObservation { request, .. } = command.payload else {
        panic!("inspection")
    };
    let raw = json!({"kind":"octarium.subagents.inspect-reply","version":1,
        "requestId":request.request_id,"target":request.target,"revision":1,
        "task":"inspection task is not a user message", "messages":[
          {"role":"user","kind":"text","text":"Actual user question"},
          {"role":"assistant","kind":"text","text":"Actual child answer"}],
        "fields":{"task":"available","transcript":"available","output":"absent"},
        "truncated":{"task":false,"messages":0,"finalOutput":false,"transcript":false}});
    let inspection = octarium_domain::session::subagents::observation::ObservationInspection {
        history: None,
        source: raw.to_string(),
        reply: normalized_reply(raw),
    };
    source.update(cx, |resource| {
        resource
            .conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Observation(
                ObservationEvent::Inspection(Some(Box::new(inspection))),
            )))
    });
    type_draft(&surface, "retained independent draft", cx);
    draw(cx);
    cx.update(|window, _| {
        for id in [
            "subagents-card",
            "subagents-card-heading",
            "subagents-card-title",
            "agent-toolbar",
            "agent-composer",
            "agent-send",
            "child-task-disclosure",
        ] {
            assert!(
                window.try_find(id).is_none(),
                "unexpected child chrome: {id}"
            );
        }
        assert!(window.find("session-user-bubble").visible());
        let body = window.find("agent-stream-body").bounds();
        let viewport = window.find("session-conversation").bounds();
        assert_eq!(body, viewport);
        assert!(window.find("session-reading-column-0").visible());
    });
    assert_eq!(
        surface.read_with(cx, |s, cx| s.agent_draft().read(cx).value().to_string()),
        "retained independent draft"
    );
    assert!(surface.read_with(cx, |s, _| {
        s.agent_source().unwrap().contains("Actual user question")
    }));
    assert!(
        source.backend.try_next().is_none(),
        "reading must not execute"
    );
}
