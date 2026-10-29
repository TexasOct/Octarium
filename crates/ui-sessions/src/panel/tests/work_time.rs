use super::*;

#[gpui_kit::test]
fn work_footer_is_a_stream_item_and_completed_time_precedes_the_next_user(cx: &mut TestAppContext) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    let start = cx.executor().now();
    source
        .resource
        .apply_session_event((PiEvent::AgentStart).into());
    source.resource.conversation_mut().work_started_at = Some(start);
    source.resource.apply_session_event(
        (PiEvent::MessageEnd {
            message: NormalizedMessage::new(
                MessageRole::Assistant,
                vec![ContentBlock::Text("本轮真实回答".into())],
                json!({}),
            ),
        })
        .into(),
    );
    source.publish(&resource, cx);
    activate(&panel, true, cx);
    draw(&panel, cx);
    let footer_key = panel.read_with(cx, |panel, _| {
        let presentation = panel.transcript.presentation.borrow();
        let footer = presentation.rows.last().unwrap();
        assert!(matches!(
            footer.body,
            crate::panel::presentation::DisplayBody::LiveWorkTimer
        ));
        assert!(footer.sources.is_empty());
        footer.key
    });
    cx.update(|window, _| {
        let stream = window.within("session-conversation-list-viewport");
        let text = stream.find("session-message-surface").bounds();
        let timer = stream.find("session-working-time").bounds();
        assert!(timer.top() >= text.bottom());
        assert!(timer.bottom() < window.find("session-composer-column").bounds().top());
    });
    source
        .resource
        .conversation_mut()
        .finish_work(start + Duration::from_secs(17));
    source
        .resource
        .apply_session_event((PiEvent::AgentSettled).into());
    source.resource.apply_session_event(
        (PiEvent::MessageEnd {
            message: NormalizedMessage::new(
                MessageRole::User,
                vec![ContentBlock::Text("下一条用户消息".into())],
                json!({}),
            ),
        })
        .into(),
    );
    source.publish(&resource, cx);
    draw(&panel, cx);
    panel.read_with(cx, |panel, _| {
        let presentation = panel.transcript.presentation.borrow();
        let rows = &presentation.rows;
        let completed = rows
            .iter()
            .position(|row| {
                matches!(
                    row.body,
                    crate::panel::presentation::DisplayBody::WorkDuration(_)
                )
            })
            .unwrap();
        assert!(matches!(
            rows[completed + 1].body,
            crate::panel::presentation::DisplayBody::Prose {
                role: MessageRole::User,
                ..
            }
        ));
        assert!(!rows.iter().any(|row| row.key == footer_key));
    });
    cx.update(|window, _| {
        let stream = window.within("session-conversation-list-viewport");
        let completed = stream.find("session-work-duration");
        assert_eq!(completed.label(), Some("Worked for 17.0s"));
        assert!(completed.bounds().bottom() <= stream.find("session-user-bubble").bounds().top());
        assert!(window.try_find("session-working-time").is_none());
    });
}

#[gpui_kit::test]
fn settled_work_time_does_not_restart_for_late_notifications(cx: &mut TestAppContext) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    let start = cx.executor().now();
    source
        .resource
        .apply_session_event((PiEvent::AgentStart).into());
    source.resource.conversation_mut().work_started_at = Some(start);
    source.resource.apply_session_event(
        (PiEvent::MessageEnd {
            message: NormalizedMessage::new(
                MessageRole::Assistant,
                vec![ContentBlock::Text("finished".into())],
                json!({"role":"assistant"}),
            ),
        })
        .into(),
    );
    source
        .resource
        .conversation_mut()
        .finish_work(start + Duration::from_secs(23));
    source
        .resource
        .apply_session_event((PiEvent::AgentSettled).into());
    source.publish(&resource, cx);
    activate(&panel, true, cx);
    draw(&panel, cx);

    for role in [MessageRole::User, MessageRole::Custom("notice".into())] {
        let message = NormalizedMessage::new(role, vec![], json!({}));
        source.resource.apply_session_event(
            (PiEvent::MessageStart {
                message: message.clone(),
            })
            .into(),
        );
        source
            .resource
            .apply_session_event((PiEvent::MessageEnd { message }).into());
        source.publish(&resource, cx);
        draw(&panel, cx);
        cx.update(|window, _| {
            assert!(window.try_find("session-thinking-placeholder").is_none());
            assert!(window.try_find("session-working-time").is_none());
            assert_eq!(
                window.find("session-work-duration").label(),
                Some("Worked for 23.0s")
            );
        });
        assert_eq!(
            source.resource.conversation().phase,
            ConversationPhase::Settled
        );
    }
}

#[gpui_kit::test]
fn work_time_pause_keeps_tool_pairing_and_its_record_outside_the_action_chain(
    cx: &mut TestAppContext,
) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    let call = NormalizedMessage::new(
        MessageRole::Assistant,
        vec![ContentBlock::ToolCall {
            id: "paused-tool".into(),
            name: "read".into(),
            arguments: json!({"path":"file.rs"}),
            argument_buffer: String::new(),
        }],
        json!({"role":"assistant"}),
    );
    let mut result = NormalizedMessage::new(
        MessageRole::ToolResult,
        vec![ContentBlock::Text("exact output".into())],
        json!({"role":"toolResult"}),
    );
    result.tool_call_id = Some("paused-tool".into());
    result.tool_name = Some("read".into());
    source.resource.conversation_mut().timeline = vec![
        TimelineItem::Message(call),
        TimelineItem::WorkDuration(Duration::from_secs(2)),
        TimelineItem::Message(result),
    ];
    source.publish(&resource, cx);
    activate(&panel, true, cx);
    draw(&panel, cx);
    panel.read_with(cx, |p, _| {
        use crate::panel::presentation::{DisplayBody, SectionKind};
        let projection = p.transcript.presentation.borrow();
        assert_eq!(projection.rows.len(), 2);
        let DisplayBody::Information(info) = &projection.rows[0].body else {
            panic!("paired tool missing")
        };
        assert!(
            info.sections
                .iter()
                .any(|section| section.kind == SectionKind::Input)
        );
        assert!(info.sections.iter().any(|section| {
            section.kind == SectionKind::Output
                && section
                    .contents
                    .iter()
                    .any(|content| content.text.as_ref() == "exact output")
        }));
        assert_eq!(
            projection.rows[0]
                .sources
                .iter()
                .filter_map(|source| source.timeline_index)
                .collect::<Vec<_>>(),
            vec![0, 2]
        );
        let groups = p.transcript.activity_groups.borrow();
        assert_eq!(groups.headers.len(), 1);
        assert_eq!(groups.headers.values().next().unwrap().children.len(), 1);
        assert_eq!(groups.rows.len(), 2);
        assert_eq!(
            groups.rows[1].body,
            DisplayBody::WorkDuration(Duration::from_secs(2))
        );
    });
    cx.update(|window, _| {
        assert_eq!(
            window.find("session-work-duration").label(),
            Some("Worked for 2.0s")
        )
    });
}

fn draw(panel: &Entity<SessionPanel>, cx: &mut VisualTestContext) {
    for _ in 0..4 {
        paint(panel, cx);
    }
}

#[test]
fn compact_work_time_keeps_millis_tenths_and_expands_to_whole_minutes_and_hours() {
    for (elapsed, text) in [
        (Duration::ZERO, "0ms"),
        (Duration::from_micros(400), "0ms"),
        (Duration::from_millis(4), "4ms"),
        (Duration::from_millis(999), "999ms"),
        (Duration::from_secs(1), "1.0s"),
        (Duration::from_millis(1900), "1.9s"),
        (Duration::from_millis(59_999), "59.9s"),
        (Duration::from_secs(60), "1m 0s"),
        (Duration::from_secs(61), "1m 1s"),
        (Duration::from_secs(1742), "29m 2s"),
        (Duration::from_secs(3600), "1h 0m 0s"),
        (Duration::from_secs(3661), "1h 1m 1s"),
    ] {
        assert_eq!(crate::panel::work_time::duration_text(elapsed), text);
    }
}

#[gpui_kit::test]
fn work_time_start_replaces_legacy_placeholder_without_a_content_revision(cx: &mut TestAppContext) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    source.resource.conversation_mut().phase = ConversationPhase::Streaming;
    source.publish(&resource, cx);
    activate(&panel, true, cx);
    draw(&panel, cx);
    cx.update(|window, _| assert!(window.try_find("session-thinking-placeholder").is_some()));
    let before = (
        source.resource.transcript_revision().sources,
        source.resource.transcript_revision().stream,
    );
    source
        .resource
        .apply_session_event((PiEvent::AgentStart).into());
    let after = source.resource.transcript_revision();
    assert_eq!(before.0, after.sources);
    assert_eq!(before.1, after.stream);
    source.publish(&resource, cx);
    draw(&panel, cx);
    cx.update(|window, _| {
        assert!(window.try_find("session-thinking-placeholder").is_none());
        assert_eq!(
            window.find("session-working-time").label(),
            Some("Working for 0ms")
        );
    });
}

#[gpui_kit::test]
fn work_time_is_continuous_through_content_ticks_without_reformatting_and_reopens_at_elapsed_time(
    cx: &mut TestAppContext,
) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    let start = cx.executor().now();
    source
        .resource
        .apply_session_event((PiEvent::AgentStart).into());
    source.resource.conversation_mut().work_started_at = Some(start);
    source.publish(&resource, cx);
    activate(&panel, true, cx);
    draw(&panel, cx);
    cx.update(|window, _| {
        assert_eq!(
            window.find("session-working-time").label(),
            Some("Working for 0ms")
        )
    });
    for blocks in [
        vec![ContentBlock::Text("visible prose".into())],
        vec![ContentBlock::Thinking("visible thought".into())],
        vec![ContentBlock::ToolCall {
            id: "read".into(),
            name: "read".into(),
            arguments: json!({"path":"file.rs"}),
            argument_buffer: String::new(),
        }],
    ] {
        source.resource.apply_session_event(
            (PiEvent::MessageStart {
                message: NormalizedMessage::new(
                    MessageRole::Assistant,
                    blocks,
                    json!({"role":"assistant"}),
                ),
            })
            .into(),
        );
        source.publish(&resource, cx);
        draw(&panel, cx);
        cx.update(|window, _| {
            assert_eq!(
                window.find("session-working-time").label(),
                Some("Working for 0ms")
            );
            assert!(window.try_find("session-thinking-placeholder").is_none());
            let footer = window.find("session-working-time").bounds();
            assert_eq!(
                window
                    .within("session-conversation-list-viewport")
                    .find("session-working-time")
                    .bounds(),
                footer,
                "the clock scrolls with this turn rather than sitting above the composer"
            );
            let composer = window.find("session-composer-column").bounds();
            assert!(footer.bottom() <= composer.top());
            let column = window.find("session-reading-column-0").bounds();
            assert_eq!(
                footer.left(),
                column.left() + crate::panel::layout::TEXT_INSET
            );
        });
    }
    let before = panel.read_with(cx, |p, _| {
        (
            p.transcript.layout_renders.get(),
            p.transcript.presentation.borrow().formatted_atoms(),
        )
    });
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_secs(2));
    cx.run_until_parked();
    draw(&panel, cx);
    cx.update(|window, _| {
        assert_eq!(
            window.find("session-working-time").label(),
            Some("Working for 2.0s")
        )
    });
    assert_eq!(
        panel.read_with(cx, |p, _| (
            p.transcript.layout_renders.get(),
            p.transcript.presentation.borrow().formatted_atoms()
        )),
        before
    );
    activate(&panel, false, cx);
    let ticks = panel.read_with(cx, |p, cx| p.work_timer.read(cx).ticks());
    cx.executor().advance_clock(Duration::from_secs(1740));
    cx.run_until_parked();
    assert_eq!(
        panel.read_with(cx, |p, cx| p.work_timer.read(cx).ticks()),
        ticks
    );
    panel.update_in(cx, |p, window, cx| {
        p.set_locale(
            crate::domain::settings::locale::SupportedLocale::ZhCn,
            window,
            cx,
        )
    });
    activate(&panel, true, cx);
    draw(&panel, cx);
    cx.update(|window, _| {
        assert_eq!(
            window.find("session-working-time").label(),
            Some("正在工作 29m 2s")
        )
    });
    source.resource.apply_session_event(
        (PiEvent::MessageEnd {
            message: NormalizedMessage::new(
                MessageRole::Assistant,
                vec![ContentBlock::Text("finished".into())],
                json!({"role":"assistant"}),
            ),
        })
        .into(),
    );
    source
        .resource
        .conversation_mut()
        .finish_work(start + Duration::from_secs(1742));
    source
        .resource
        .apply_session_event((PiEvent::AgentSettled).into());
    source.publish(&resource, cx);
    draw(&panel, cx);
    cx.update(|window, _| {
        assert!(window.try_find("session-working-time").is_none());
        assert_eq!(
            window.find("session-work-duration").label(),
            Some("工作了 29m 2s")
        );
    });
    let second = cx.executor().now();
    source
        .resource
        .apply_session_event((PiEvent::AgentStart).into());
    source.resource.conversation_mut().work_started_at = Some(second);
    source.publish(&resource, cx);
    draw(&panel, cx);
    cx.update(|window, _| {
        assert_eq!(
            window.find("session-working-time").label(),
            Some("正在工作 0ms")
        );
        assert_eq!(
            window.find("session-work-duration").label(),
            Some("工作了 29m 2s")
        );
    });
    source
        .resource
        .conversation_mut()
        .finish_work(second + Duration::from_secs(5));
    source
        .resource
        .apply_session_event((PiEvent::AgentSettled).into());
    source.publish(&resource, cx);
    draw(&panel, cx);
    let rows = panel.read_with(cx, |p, _| {
        p.transcript
            .activity_groups
            .borrow()
            .rows
            .iter()
            .filter_map(|row| {
                if let crate::panel::presentation::DisplayBody::WorkDuration(elapsed) = row.body {
                    Some((row.key.disclosure(), elapsed))
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
    });
    assert_eq!(rows.len(), 2);
    for (key, elapsed) in rows {
        cx.update(|window, _| {
            assert_eq!(
                window.within(key).find("session-work-duration").label(),
                Some(
                    format!("工作了 {}", crate::panel::work_time::duration_text(elapsed)).as_str()
                )
            )
        });
    }
}

#[gpui_kit::test]
fn stopped_partial_stream_keeps_its_duration_after_the_unfinished_content(cx: &mut TestAppContext) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    let start = cx.executor().now();
    source.resource.apply_session_event(
        (PiEvent::MessageStart {
            message: NormalizedMessage::new(
                MessageRole::Assistant,
                vec![ContentBlock::Text("unfinished source".into())],
                json!({"role":"assistant"}),
            ),
        })
        .into(),
    );
    source.resource.conversation_mut().work_started_at = Some(start);
    source
        .resource
        .conversation_mut()
        .finish_work(start + Duration::from_secs(7));
    source
        .resource
        .apply_session_event((PiEvent::AgentSettled).into());
    source.publish(&resource, cx);
    activate(&panel, true, cx);
    draw(&panel, cx);
    panel.read_with(cx, |p, _| {
        let rows = p.transcript.activity_groups.borrow();
        assert!(matches!(
            rows.rows[0].body,
            crate::panel::presentation::DisplayBody::Prose { .. }
        ));
        assert_eq!(
            rows.rows[1].body,
            crate::panel::presentation::DisplayBody::WorkDuration(Duration::from_secs(7))
        );
    });
    cx.update(|window, _| {
        assert_eq!(
            window.find("session-work-duration").label(),
            Some("Worked for 7.0s")
        )
    });
}

#[gpui_kit::test]
fn tool_row_observed_time_keeps_reserved_trailing_lane(cx: &mut TestAppContext) {
    use minipi_domain::session::activity::{ActivityTiming, ObservedToolTiming};
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    let start = cx.executor().now();
    let conversation = source.resource.conversation_mut();
    conversation.timeline = vec![TimelineItem::Message(NormalizedMessage::new(
        MessageRole::Assistant,
        vec![ContentBlock::ToolCall {
            id: "first".into(),
            name: "read".into(),
            arguments: json!({"path":"很长的中文目录和源文件".repeat(40)}),
            argument_buffer: String::new(),
        }],
        json!({}),
    ))];
    conversation.tool_timings.insert(
        "first".into(),
        ObservedToolTiming {
            tool_name: "read".into(),
            timing: ActivityTiming::Running { started_at: start },
        },
    );
    source.publish(&resource, cx);
    activate(&panel, true, cx);
    draw(&panel, cx);
    let group = panel.read_with(cx, |p, _| {
        p.transcript.activity_groups.borrow().rows[0]
            .key
            .disclosure()
    });
    cx.update(|window, cx| window.click(format!("{group}-header"), cx));
    draw(&panel, cx);
    // Resume the live edge after the explicit disclosure's paused anchor.
    panel.update(cx, |p, cx| {
        p.transcript
            .scroller
            .update(cx, |s, cx| s.scroll_to_end(cx))
    });
    // A fresh observation after resuming tail settles the explicit paused restore.
    source
        .resource
        .conversation_mut()
        .tool_timings
        .get_mut("first")
        .unwrap()
        .timing = ActivityTiming::Running {
        started_at: start - Duration::from_secs(1),
    };
    source.publish(&resource, cx);
    // Settle disclosure geometry before measuring clock-only invalidation.
    for _ in 0..4 {
        draw(&panel, cx);
        cx.run_until_parked();
    }
    let before = panel.read_with(cx, |p, _| {
        (
            p.transcript.layout_renders.get(),
            p.transcript.presentation.borrow().formatted_atoms(),
        )
    });
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_secs(3));
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.update(|window, _| {
        assert_eq!(window.find("session-tool-elapsed").label(), Some("4.0s"));
        let lane = window.find("session-tool-time-lane").bounds();
        let header = window.find("session-detail-summary").bounds();
        let text = window.find("session-detail-text-column").bounds();
        assert!(text.right() <= lane.left());
        assert!(lane.right() <= header.right());
    });
    assert_eq!(
        panel.read_with(cx, |p, _| (
            p.transcript.layout_renders.get(),
            p.transcript.presentation.borrow().formatted_atoms()
        )),
        before
    );
    source
        .resource
        .conversation_mut()
        .tool_timings
        .get_mut("first")
        .unwrap()
        .timing = ActivityTiming::Completed {
        elapsed: Duration::from_secs(4),
    };
    source.publish(&resource, cx);
    draw(&panel, cx);
    cx.executor().advance_clock(Duration::from_secs(10));
    cx.run_until_parked();
    draw(&panel, cx);
    cx.update(|window, _| assert_eq!(window.find("session-tool-elapsed").label(), Some("4.0s")));
    let tool = panel.read_with(cx, |p, _| {
        p.transcript.presentation.borrow().rows[0].key.disclosure()
    });
    for rem in [16., 20.] {
        cx.update(|window, cx| {
            gpui_kit::component::Theme::global_mut(cx).font_size = gpui_kit::px(rem);
            window.set_rem_size(gpui_kit::px(rem));
        });
        for width in [320., 420.] {
            cx.simulate_resize(gpui_kit::size(gpui_kit::px(width * 2.), gpui_kit::px(900.)));
            draw(&panel, cx);
            cx.update(|window, _| {
                let scope = window.within(tool.clone());
                let time = scope.find("session-tool-time-lane").bounds();
                let text = scope.find("session-detail-text-column").bounds();
                let header = scope.find("session-detail-summary").bounds();
                let status = scope.find("session-row-semantic-glyph").bounds();
                assert!(text.right() <= time.left());
                assert!(time.right() <= header.right());
                assert!(status.right() <= text.left());
                assert!(time.size.width > gpui_kit::px(0.));
            });
        }
    }
    cx.update(|window, cx| window.click(format!("{tool}-header"), cx));
    draw(&panel, cx);
    let expected =
        serde_json::to_string_pretty(&json!({"path":"很长的中文目录和源文件".repeat(40)})).unwrap();
    cx.update(|window, cx| window.click(format!("{tool}-payload-0-0-copy-control"), cx));
    assert_eq!(
        cx.update(|_, cx| cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .unwrap_or_default()),
        expected
    );
}
