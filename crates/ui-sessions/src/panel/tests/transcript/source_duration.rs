//! Saved and live producer timing through native rows, without timestamp guesses.
use super::*;

fn event(source: &mut PresentationSource, value: serde_json::Value) {
    let crate::pi::protocol::DecodedRecord::Event(event) =
        crate::pi::protocol::decode_record(value)
    else {
        panic!("event")
    };
    source.resource.apply_session_event((*event).into());
}

#[gpui_kit::test]
fn source_duration_native_live_then_history_and_fresh_open_keep_reported_value_and_copy(
    cx: &mut TestAppContext,
) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    activate(&panel, true, cx);
    event(
        &mut source,
        json!({"type":"message_end","message":{"role":"assistant","durationMs":120000,"content":[{"type":"toolCall","id":"timed","name":"read","arguments":{"path":"timing.txt"}}]}}),
    );
    event(
        &mut source,
        json!({"type":"tool_execution_start","toolCallId":"timed","toolName":"read","args":{}}),
    );
    event(
        &mut source,
        json!({"type":"tool_execution_end","toolCallId":"timed","toolName":"read","durationMs":57321,"result":{"content":[{"type":"text","text":"output\n  exact"}]},"isError":false}),
    );
    source.publish(&resource, cx);
    cx.run_until_parked();
    draw(&panel, cx);
    click(&panel, 0, 0, cx);
    draw(&panel, cx);
    let key_before = key(&panel, 0, 0, cx);
    cx.update(|window, _| {
        assert_eq!(
            window
                .within(key_before.clone())
                .find("session-tool-elapsed")
                .label(),
            Some("57.3s")
        )
    });
    let batch = || {
        crate::pi::history::entry::decode_history_batch(json!({"entries":[
        {"type":"message","id":"call-entry","message":{"role":"assistant","durationMs":120000,"content":[{"type":"toolCall","id":"timed","name":"read","arguments":{"path":"timing.txt"}}]}},
        {"type":"message","id":"result-entry","message":{"role":"toolResult","toolCallId":"timed","toolName":"read","durationMs":57321,"content":[{"type":"text","text":"output\n  exact"}]}}
    ],"leafId":"result-entry"}))
    };
    source
        .resource
        .apply_labeled_history_batch(batch(), crate::domain::HistoryApplyMode::Full);
    source.publish(&resource, cx);
    cx.run_until_parked();
    draw(&panel, cx);
    assert_eq!(key(&panel, 0, 0, cx), key_before);
    cx.update(|window, _| {
        assert_eq!(
            window
                .within(key_before.clone())
                .find("session-tool-elapsed")
                .label(),
            Some("57.3s")
        )
    });
    if !expanded(&panel, 0, 0, cx) {
        click(&panel, 0, 0, cx);
        draw(&panel, cx);
    }
    let id = key(&panel, 0, 0, cx);
    cx.update(|window, cx| window.click(format!("{id}-payload-1-0-copy-control"), cx));
    assert_eq!(
        cx.read(|cx| cx.read_from_clipboard().and_then(|c| c.text()))
            .as_deref(),
        Some("output\n  exact")
    );
    // Fresh domain reconstruction has no local clocks or observed execution events.
    *source.resource.conversation_mut() = crate::domain::ConversationState::default();
    source
        .resource
        .apply_labeled_history_batch(batch(), crate::domain::HistoryApplyMode::Full);
    assert!(source.resource.conversation().tool_timings.is_empty());
    source.publish(&resource, cx);
    cx.run_until_parked();
    draw(&panel, cx);
    let id = key(&panel, 0, 0, cx);
    cx.update(|window, _| {
        assert_eq!(
            window.within(id).find("session-tool-elapsed").label(),
            Some("57.3s")
        )
    });
}
