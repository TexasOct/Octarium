use super::{
    ContentBlock, MessageRole, NormalizedMessage, TestAppContext, TimelineItem, activate, json,
    paint_revealed as paint, setup_source,
};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{point, px};

#[gpui_kit::test]
fn authored_json_prose_remains_literal_and_selectable(cx: &mut TestAppContext) {
    let source = r#"{"pattern":"**literal**","code":"`raw`","label":"中文"}"#;
    let (mut presentation_source, resource, panel, cx) = setup_source(cx, 0);
    activate(&panel, true, cx);
    {
        let resource = &mut presentation_source.resource;
        resource.conversation_mut().timeline = vec![TimelineItem::Message(NormalizedMessage::new(
            MessageRole::Assistant,
            vec![ContentBlock::Text(source.to_owned())],
            json!({"role":"assistant"}),
        ))];
    }
    presentation_source.publish(&resource, cx);
    for _ in 0..4 {
        paint(&panel, cx);
    }
    let bounds = cx.update(|window, _| {
        let row = window.within("session-row-0");
        assert!(
            row.try_find("session-message-prose").is_none(),
            "JSON must bypass rich Markdown"
        );
        row.find("session-message-content").bounds()
    });
    cx.simulate_click(
        bounds.origin + point(px(12.), px(10.)),
        gpui_kit::Modifiers::default(),
    );
    cx.simulate_keystrokes("cmd-a");
    for _ in 0..4 {
        paint(&panel, cx);
    }
    cx.simulate_keystrokes("cmd-c");
    assert_eq!(
        cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text())),
        Some(source.to_owned())
    );
}

#[gpui_kit::test]
fn ordinary_output_routes_inline_references_setext_and_optional_pipe_tables(
    cx: &mut TestAppContext,
) {
    let (mut presentation_source, resource, panel, cx) = setup_source(cx, 0);
    activate(&panel, true, cx);
    for source in [
        "only `inline` **format**",
        "[guide]\n\n[guide]: /tmp/guide.md",
        "Title\n-----",
        "a | b\n--- | ---\nx | y",
        "<person@example.com>",
        "www.example.com",
    ] {
        {
            let resource = &mut presentation_source.resource;
            let mut message = NormalizedMessage::new(
                MessageRole::ToolResult,
                vec![ContentBlock::Text(source.to_owned())],
                json!({"role":"toolResult"}),
            );
            message.tool_name = Some("read".to_owned());
            message.tool_call_id = Some("markdown-output".to_owned());
            resource.conversation_mut().timeline = vec![TimelineItem::Message(message)];
        }
        presentation_source.publish(&resource, cx);
        for _ in 0..4 {
            paint(&panel, cx);
        }
        let display = panel.read_with(cx, |panel, _| {
            panel.presentation.borrow().rows[0].key.disclosure()
        });
        let expanded = resource.read_with(cx, |resource, _| resource.is_expanded(&display));
        if !expanded {
            cx.update(|window, cx| window.click(format!("{display}-header"), cx));
        }
        for _ in 0..4 {
            paint(&panel, cx);
        }
        cx.update(|window, _| {
            let mut row = window.within("session-row-0");
            let content = row.within("session-detail-expanded-content");
            assert!(
                content.try_find(format!("{display}-payload-0-0")).is_some(),
                "must mount actual Markdown for {source:?}"
            );
        });
    }
}
