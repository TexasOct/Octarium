//! Real wire event -> Backend projection -> borrowed native transcript and Copy.
use super::*;

#[gpui_kit::test]
fn appended_custom_notice_is_readable_copyable_and_stable_after_history_confirmation(
    cx: &mut TestAppContext,
) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    activate(&panel, true, cx);
    let content = "Child requires a decision\n  keep the exact indentation\n";
    let details = json!({"requestId":"request-native","runId":"run-native","expectsReply":true,"requestBody":content});
    let entry = json!({"type":"custom_message","id":"notice-native","customType":"subagent_supervisor_request","display":true,"content":content,"details":details});
    let hidden = json!({"type":"custom_message","id":"hidden-native","customType":"subagent-notify","display":false,"content":"hidden notification","details":{"runs":[{"runId":"run-native","agent":"worker","status":"completed"}]}});
    for entry in [&entry, &hidden, &entry] {
        let crate::pi::protocol::DecodedRecord::Event(event) =
            crate::pi::protocol::decode_record(json!({"type":"entry_appended","entry":entry}))
        else {
            panic!("event")
        };
        source.resource.apply_session_event((*event).into());
    }
    source.publish(&resource, cx);
    cx.run_until_parked();
    draw(&panel, cx);
    assert_eq!(source.resource.conversation().timeline.len(), 1);
    assert_eq!(
        source.resource.conversation().hidden_history_entries.len(),
        1
    );
    assert_eq!(source.resource.conversation().history_entries.len(), 2);
    let id = key(&panel, 0, 0, cx);
    cx.update(|window, _| {
        let body = window
            .within(format!("{id}-payload-0-0"))
            .find("session-detail-expanded-content");
        assert!(body.visible());
        assert_eq!(body.label(), Some(content));
    });
    cx.update(|window, cx| window.click(format!("{id}-payload-0-0-copy-control"), cx));
    assert_eq!(
        cx.read(|cx| cx.read_from_clipboard().and_then(|c| c.text()))
            .as_deref(),
        Some(content)
    );
    source.resource.apply_labeled_history_batch(
        crate::pi::history::entry::decode_history_batch(
            json!({"entries":[entry,hidden],"leafId":"hidden-native"}),
        ),
        crate::domain::HistoryApplyMode::Full,
    );
    source.publish(&resource, cx);
    cx.run_until_parked();
    draw(&panel, cx);
    assert_eq!(key(&panel, 0, 0, cx), id);
    assert_eq!(source.resource.conversation().timeline.len(), 1);
    assert_eq!(
        source.resource.conversation().hidden_history_entries.len(),
        1
    );
    assert!(
        source.resource.conversation().activities.is_empty(),
        "no fabricated supervisor reply or run control"
    );
    cx.update(|window, cx| window.click(format!("{id}-payload-0-0-copy-control"), cx));
    assert_eq!(
        cx.read(|cx| cx.read_from_clipboard().and_then(|c| c.text()))
            .as_deref(),
        Some(content)
    );
    let TimelineItem::HistoryMessage(message) = &source.resource.conversation().timeline[0] else {
        panic!("committed")
    };
    assert_eq!(message.details.as_ref(), Some(&details));
}
