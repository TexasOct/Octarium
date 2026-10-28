//! Approved result-first reading through the actual native transcript controls.
use super::*;

#[path = "payloads/style.rs"]
mod style;

#[gpui_kit::test]
fn settled_output_precedes_closed_input_and_adapter_source_is_explicit(cx: &mut TestAppContext) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    let original = "  first block\n\ttrailing  \n";
    let raw = json!({"role":"toolResult","toolCallId":"payload","toolName":"read","content":[
        {"type":"text","text":original},
        {"type":"text","text":"second block\n","futureBlock":"retained"}
    ],"details":{"opaque":[1,2]},"futureEnvelope":true});
    let message = crate::pi::protocol::normalize_message(raw.clone());
    install_source(
        &mut source,
        &resource,
        vec![
            call("payload", json!({"path":"notes.txt"})),
            TimelineItem::Message(message),
        ],
        cx,
    );
    activate(&panel, true, cx);
    draw(&panel, cx);
    click(&panel, 0, 0, cx);
    draw(&panel, cx);
    let id = key(&panel, 0, 0, cx);
    cx.update(|window, _| {
        assert!(
            window.try_find(format!("{id}-Input")).is_none(),
            "complete input starts closed"
        );
        assert!(
            window.try_find(format!("{id}-Source")).is_none(),
            "opaque source never expands automatically"
        );
        assert!(
            window.find(format!("{id}-Output")).bounds().top()
                < window.find(format!("{id}-Input-disclosure")).bounds().top()
        );
        assert_eq!(
            window
                .within(format!("{id}-payload-1-0"))
                .find("session-detail-expanded-content")
                .label(),
            Some(original)
        );
        assert_eq!(
            window
                .within(format!("{id}-payload-1-1"))
                .find("session-detail-expanded-content")
                .label(),
            Some("second block\n")
        );
    });
    cx.update(|window, cx| window.click(format!("{id}-payload-1-0-copy-control"), cx));
    assert_eq!(
        cx.read(|cx| cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .unwrap()),
        original
    );
    let measured_height = |cx: &mut VisualTestContext| {
        panel.read_with(cx, |panel, _| {
            let groups = panel.transcript.activity_groups.borrow();
            let group = groups.headers.values().next().unwrap();
            group.scroll.bounds_for_item(0).unwrap().size.height
        })
    };
    let closed_height = measured_height(cx);
    reveal_full_input(&panel, 0, cx);
    assert!(
        measured_height(cx) > closed_height,
        "secondary input must invalidate its measured child height"
    );
    cx.update(|window, _| assert!(window.find(format!("{id}-Input")).visible()));
    let input_height = measured_height(cx);
    cx.update(|window, cx| window.click(format!("{id}-Source-disclosure"), cx));
    draw(&panel, cx);
    assert!(
        measured_height(cx) > input_height,
        "source disclosure must invalidate retained row geometry"
    );
    cx.update(|window, _| {
        let source = window
            .within(format!("{id}-Source"))
            .find("session-detail-expanded-content");
        let value: serde_json::Value = serde_json::from_str(source.label().unwrap()).unwrap();
        assert_eq!(value["details"], json!({"opaque":[1,2]}));
        assert_eq!(value["content"], json!([{}, {"futureBlock":"retained"}]));
    });
    panel.read_with(cx, |panel, _| {
        let projection = panel.transcript.presentation.borrow();
        assert_eq!(
            projection.rows.len(),
            1,
            "multiple blocks/source metadata do not add operations"
        );
        assert_eq!(
            projection.source_location(1, 0).unwrap().1,
            Some(SectionKind::Output)
        );
    });
    let group = panel.read_with(cx, |panel, _| {
        *panel
            .transcript
            .activity_groups
            .borrow()
            .headers
            .keys()
            .next()
            .unwrap()
    });
    cx.update(|window, cx| window.click(format!("{}-header", group.disclosure()), cx));
    draw(&panel, cx);
    cx.update(|window, cx| window.click(format!("{}-header", group.disclosure()), cx));
    draw(&panel, cx);
    cx.update(|window, _| {
        assert!(
            window.find(format!("{id}-Input")).visible(),
            "input reading disclosure survives group close/reopen"
        );
        assert!(
            window.find(format!("{id}-Source")).visible(),
            "source reading disclosure survives group close/reopen"
        );
    });
    resource.read_with(cx, |resource, _| {
        let TimelineItem::Message(message) = &resource.conversation().unwrap().timeline[1] else {
            panic!("message")
        };
        assert_eq!(message.raw, raw);
    });
}
