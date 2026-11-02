use gpui_kit::{point, px, test::TestWindowExt as _};

use super::{
    ContentBlock, MessageRole, NormalizedMessage, TestAppContext, TimelineItem, activate, json,
    paint_revealed as paint, setup_source,
};

#[gpui_kit::test]
fn user_markdown_is_literal_while_assistant_markdown_still_renders(cx: &mut TestAppContext) {
    let source = "# **原文** [link](https://example.com)\n\n- item\n`code`";
    let (mut presentation_source, resource, panel, cx) = setup_source(cx, 0);
    activate(&panel, true, cx);
    for role in [MessageRole::User, MessageRole::Assistant] {
        presentation_source.resource.conversation_mut().timeline =
            vec![TimelineItem::Message(NormalizedMessage::new(
                role.clone(),
                vec![ContentBlock::Text(source.into())],
                json!({}),
            ))];
        presentation_source.publish(&resource, cx);
        for _ in 0..4 {
            paint(&panel, cx);
        }
        let bounds = cx.update(|window, _| {
            let row = window.within("session-row-0");
            assert_eq!(
                row.try_find("session-message-prose-markdown-0").is_some(),
                role == MessageRole::Assistant
            );
            row.find("session-message-prose").bounds()
        });
        cx.simulate_click(
            bounds.origin + point(px(5.), px(8.)),
            gpui_kit::Modifiers::default(),
        );
        cx.simulate_keystrokes("cmd-a");
        for _ in 0..3 {
            paint(&panel, cx);
        }
        cx.simulate_keystrokes("cmd-c");
        assert_eq!(
            cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text())),
            Some(source.to_owned())
        );
    }
}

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
            panel.transcript.presentation.borrow().rows[0]
                .key
                .disclosure()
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
            let content = row.within(format!("{display}-payload-0-0"));
            assert!(
                content
                    .try_find("session-detail-expanded-content")
                    .is_some(),
                "must mount actual Markdown for {source:?}"
            );
        });
    }
}

#[gpui_kit::test]
fn execution_split_preserves_cross_fence_reference_activation(cx: &mut TestAppContext) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    let text = "[guide][g]\n\n```js\nrunBuild();\n```\n\n[g]: https://example.com\n";
    source.resource.conversation_mut().timeline =
        super::stream_adapters::normalize_items(vec![TimelineItem::Message(
            NormalizedMessage::new(
                MessageRole::Assistant,
                vec![
                    ContentBlock::Text(text.into()),
                    ContentBlock::ToolCall {
                        id: "build".into(),
                        name: "subagent".into(),
                        arguments: json!({"workflow":true,"code":"runBuild();"}),
                        argument_buffer: String::new(),
                    },
                ],
                json!({}),
            ),
        )]);
    source.publish(&resource, cx);
    activate(&panel, true, cx);
    for _ in 0..4 {
        paint(&panel, cx);
    }
    let bounds = cx.update(|window, _| window.find("reference-link").bounds());
    cx.simulate_click(
        bounds.origin + point(px(12.), px(10.)),
        gpui_kit::Modifiers::default(),
    );
    assert_eq!(cx.opened_url(), Some("https://example.com".to_owned()));
    cx.simulate_keystrokes("cmd-a");
    for _ in 0..4 {
        paint(&panel, cx);
    }
    cx.simulate_keystrokes("cmd-c");
    assert_eq!(
        cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text())),
        Some("[guide][g]\n\n".to_owned())
    );
    panel.read_with(cx, |panel, _| {
        let p = panel.transcript.presentation.borrow();
        let crate::panel::presentation::DisplayBody::Prose { blocks, .. } = &p.rows[0].body else {
            panic!("prose range")
        };
        assert_eq!(blocks[0].text.as_deref(), Some("[guide][g]\n\n"));
        assert_eq!(blocks[0].markdown_context.as_deref(), Some(text));
    });
}

#[gpui_kit::test]
fn generated_skill_payload_never_mounts_and_visible_height_is_bounded(cx: &mut TestAppContext) {
    let wrapper = format!(
        "<skill name=\"design\" location=\"/tmp/design.md\">\nReferences are relative to /tmp.\n\n{}\n</skill>",
        "SECRET instruction\n".repeat(1000)
    );
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    activate(&panel, true, cx);
    for suffix in ["", "\n\nPlease design this."] {
        let text = format!("{wrapper}{suffix}");
        source.resource.conversation_mut().timeline =
            vec![TimelineItem::Message(NormalizedMessage::new(
                MessageRole::User,
                vec![ContentBlock::Text(text.clone())],
                json!({"role":"user", "content":text}),
            ))];
        source.publish(&resource, cx);
        for _ in 0..4 {
            paint(&panel, cx);
        }
        cx.update(|window, _| {
            let row = window.within("session-row-0");
            assert!(row.try_find("session-skill").is_none());
            assert!(row.try_find("session-skill-toggle").is_none());
            assert!(row.try_find("session-skill-detail").is_none());
            assert!(row.find("session-message-content").bounds().size.height < px(150.));
        });
        panel.read_with(cx, |panel, _| {
            let p = panel.transcript.presentation.borrow();
            let crate::panel::presentation::DisplayBody::Prose { blocks, .. } = &p.rows[0].body
            else {
                panic!("user prose");
            };
            assert_eq!(
                blocks[0].text.as_deref(),
                Some(if suffix.is_empty() {
                    "/skill:design"
                } else {
                    "/skill:design\n\nPlease design this."
                })
            );
        });
        assert_eq!(
            source.resource.conversation_mut().timeline[0],
            TimelineItem::Message(NormalizedMessage::new(
                MessageRole::User,
                vec![ContentBlock::Text(text.clone())],
                json!({"role":"user", "content":text}),
            ))
        );
    }
}

#[gpui_kit::test]
fn skill_invocation_stays_visible_as_ordinary_text_in_the_user_message(cx: &mut TestAppContext) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    activate(&panel, true, cx);
    let wrapper = "<skill name=\"grill-me\" location=\"/tmp/skills/grill-me/SKILL.md\">\nReferences are relative to /tmp/skills/grill-me.\n\nCall the Skill tool.\n</skill>";
    // A reworded baseDir preamble must not hide a generated prompt either.
    let drifted = wrapper.replace("References are relative to", "References:");
    for (raw, expected) in [
        (wrapper.to_owned(), "/skill:grill-me"),
        (
            format!("{wrapper}\n\n针对日志的人可读性进行细化"),
            "/skill:grill-me\n\n针对日志的人可读性进行细化",
        ),
        (
            format!("{drifted}\n\nKeep this request"),
            "/skill:grill-me\n\nKeep this request",
        ),
        ("/skill:grill-me".into(), "/skill:grill-me"),
    ] {
        source.resource.conversation_mut().timeline =
            vec![TimelineItem::Message(NormalizedMessage::new(
                MessageRole::User,
                vec![ContentBlock::Text(raw.clone())],
                json!({"role":"user","content":raw}),
            ))];
        source.publish(&resource, cx);
        for _ in 0..4 {
            paint(&panel, cx);
        }
        cx.update(|window, _| {
            let row = window.within("session-row-0");
            assert!(
                row.try_find("session-skill").is_none()
                    && row.try_find("session-skill-toggle").is_none()
                    && row.try_find("session-skill-detail").is_none(),
                "the invocation is ordinary text, not a special disclosure"
            );
            let content = row.find("session-message-content").bounds();
            assert!(
                content.size.height > px(20.) && content.size.width > px(20.),
                "a command-only user message must stay mounted: {content:?}"
            );
        });
        panel.read_with(cx, |panel, _| {
            let p = panel.transcript.presentation.borrow();
            let crate::panel::presentation::DisplayBody::Prose { blocks, .. } = &p.rows[0].body
            else {
                panic!("user prose");
            };
            assert_eq!(blocks[0].text.as_deref(), Some(expected));
        });
        assert_eq!(
            source.resource.conversation_mut().timeline[0],
            TimelineItem::Message(NormalizedMessage::new(
                MessageRole::User,
                vec![ContentBlock::Text(raw.clone())],
                json!({"role":"user","content":raw}),
            ))
        );
    }
}

#[gpui_kit::test]
fn submitted_command_stays_ordinary_text_before_its_expansion(cx: &mut TestAppContext) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    activate(&panel, true, cx);
    for (body, expected) in [
        (
            "# Start Session\n\nInitialize the session.",
            "/trellis-start\n\n# Start Session\n\nInitialize the session.",
        ),
        ("", "/trellis-start"),
    ] {
        let mut message = NormalizedMessage::new(
            MessageRole::User,
            vec![ContentBlock::Text(body.to_owned())],
            json!({"role":"user","content":body}),
        );
        message.command = Some("/trellis-start".into());
        source.resource.conversation_mut().timeline = vec![TimelineItem::Message(message)];
        source.publish(&resource, cx);
        for _ in 0..4 {
            paint(&panel, cx);
        }
        cx.update(|window, _| {
            let row = window.within("session-row-0");
            assert!(
                row.try_find("session-skill").is_none(),
                "a command is ordinary text, not a disclosure"
            );
            let content = row.find("session-message-content").bounds();
            assert!(
                content.size.height > px(20.) && content.size.width > px(20.),
                "a command-only user message must stay mounted: {content:?}"
            );
        });
        panel.read_with(cx, |panel, _| {
            let p = panel.transcript.presentation.borrow();
            let crate::panel::presentation::DisplayBody::Prose { blocks, .. } = &p.rows[0].body
            else {
                panic!("user prose");
            };
            assert_eq!(blocks[0].text.as_deref(), Some(expected));
        });
        assert_eq!(
            source.resource.conversation_mut().timeline[0],
            TimelineItem::Message({
                let mut message = NormalizedMessage::new(
                    MessageRole::User,
                    vec![ContentBlock::Text(body.to_owned())],
                    json!({"role":"user","content":body}),
                );
                message.command = Some("/trellis-start".into());
                message
            })
        );
    }
}
