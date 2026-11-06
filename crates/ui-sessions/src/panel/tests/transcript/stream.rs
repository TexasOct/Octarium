//! Streaming, thinking and timeline projection behavior.
use super::*;

#[gpui_kit::test]
fn streaming_placeholder_appears_until_visible_text_and_respects_hidden(cx: &mut TestAppContext) {
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    activate(&p, true, cx);
    presentation_source.resource.conversation_mut().phase = ConversationPhase::Streaming;
    presentation_source.publish(&r, cx);
    assert_eq!(paint(&p, cx), vec![0]);
    cx.update(|w, cx| w.click("session-thinking-placeholder", cx));
    assert!(!r.read_with(cx, |r, _| r.is_expanded("session-row-0")));
    presentation_source.resource.conversation_mut().streaming = Some(StreamingMessage::default());
    presentation_source.publish(&r, cx);
    assert_eq!(paint(&p, cx), vec![0]);
    presentation_source
        .resource
        .conversation_mut()
        .streaming
        .as_mut()
        .unwrap()
        .blocks
        .insert(4, ContentBlock::Text("hello".into()));
    presentation_source.publish(&r, cx);
    paint(&p, cx);
    assert!(cx.update(|w, _| w.try_find("session-thinking-placeholder").is_none()));
    presentation_source
        .resource
        .conversation_mut()
        .streaming_hidden = true;
    presentation_source.publish(&r, cx);
    assert!(paint(&p, cx).is_empty());
}

#[gpui_kit::test]
fn tool_only_stream_replaces_thinking_placeholder_when_action_arrives(cx: &mut TestAppContext) {
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    activate(&p, true, cx);
    presentation_source.resource.conversation_mut().phase = ConversationPhase::Streaming;
    presentation_source.publish(&r, cx);
    paint(&p, cx);
    assert!(cx.update(|w, _| w.try_find("session-thinking-placeholder").is_some()));
    apply_pi_event(
        &mut presentation_source.resource,
        (PiEvent::MessageUpdate {
            delta: octarium_domain::session::message::MessageDelta::ToolStart {
                index: 7,
                id: "a".into(),
                name: "read".into(),
            },
        })
        .into(),
    );
    presentation_source.publish(&r, cx);
    draw(&p, cx);
    cx.update(|w, _| {
        assert!(w.try_find("session-thinking-placeholder").is_none());
        assert!(w.try_find("session-tool-detail-content").is_some());
    });
    assert_eq!(
        p.read_with(cx, |p, _| p.transcript.presentation.borrow().rows[0]
            .sources[0]
            .block_index),
        7
    );
}

#[gpui_kit::test]
fn working_dots_bounce_in_sequence_only_while_visible_and_motion_is_allowed(
    cx: &mut TestAppContext,
) {
    use std::time::Duration;

    use gpui_kit::px;

    use crate::domain::settings::locale::SupportedLocale;

    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    activate(&p, true, cx);
    presentation_source.resource.conversation_mut().phase = ConversationPhase::Streaming;
    presentation_source.publish(&r, cx);
    for (locale, expected) in [
        (SupportedLocale::ZhCn, "处理中"),
        (SupportedLocale::EnUs, "Working"),
    ] {
        p.update_in(cx, |p, window, cx| p.set_locale(locale, window, cx));
        draw(&p, cx);
        cx.update(|w, _| {
            assert_eq!(
                w.find("session-thinking-placeholder").label(),
                Some(expected)
            );
            for index in 0usize..3 {
                assert!(w.find(("session-working-dot", index)).visible());
            }
        });
    }
    let baseline = cx.update(|w, _| w.find(("session-working-dot", 0usize)).bounds().top());
    let label_bounds = cx.update(|w, _| w.find("session-thinking-placeholder").bounds());
    for hopping_dot in 0..3 {
        cx.executor().advance_clock(Duration::from_millis(150));
        draw(&p, cx);
        cx.update(|w, _| {
            let tops: Vec<_> = (0usize..3)
                .map(|index| w.find(("session-working-dot", index)).bounds().top())
                .collect();
            assert!(tops[hopping_dot] < baseline - px(1.), "dot tops: {tops:?}");
            for index in 0..3 {
                if index != hopping_dot {
                    assert!(tops[hopping_dot] < tops[index], "dot tops: {tops:?}");
                }
            }
            assert_eq!(
                w.find("session-thinking-placeholder").bounds(),
                label_bounds
            );
        });
    }
    assert!(cx.update(|w, cx| w.simulate_next_frame(cx)) > 0);
    cx.update(|_, cx| cx.set_reduce_motion(true));
    draw(&p, cx);
    let resting_dots = cx.update(|w, _| {
        let bounds: Vec<_> = (0usize..3)
            .map(|index| w.find(("session-working-dot", index)).bounds())
            .collect();
        assert!(bounds.iter().all(|dot| dot.top() == bounds[0].top()));
        bounds
    });
    cx.executor().advance_clock(Duration::from_millis(600));
    draw(&p, cx);
    cx.update(|w, _| {
        for (index, bounds) in resting_dots.iter().enumerate() {
            assert_eq!(w.find(("session-working-dot", index)).bounds(), *bounds);
        }
    });
    cx.update(|w, cx| w.simulate_next_frame(cx));
    assert_eq!(cx.update(|w, cx| w.simulate_next_frame(cx)), 0);
    cx.update(|_, cx| cx.set_reduce_motion(false));
    presentation_source
        .resource
        .conversation_mut()
        .streaming_hidden = true;
    presentation_source.publish(&r, cx);
    paint(&p, cx);
    cx.update(|w, cx| w.simulate_next_frame(cx));
    assert_eq!(cx.update(|w, cx| w.simulate_next_frame(cx)), 0);
}

#[gpui_kit::test]
fn empty_history_thinking_has_no_controls_rows_or_extra_gaps(cx: &mut TestAppContext) {
    let (mut source, r, p, cx) = setup_source(cx, 0);
    activate(&p, true, cx);
    for appearance in [
        crate::theme::AppearancePreference::Light,
        crate::theme::AppearancePreference::Dark,
    ] {
        theme(appearance, cx);
        for width in [400., 1200.] {
            cx.simulate_resize(gpui_kit::size(gpui_kit::px(width), gpui_kit::px(900.)));
            install_source(&mut source, &r, vec![thinking(""), thinking(" \n\t")], cx);
            draw(&p, cx);
            assert!(p.read_with(cx, |p, _| {
                p.transcript.presentation.borrow().rows.is_empty()
            }));
            cx.update(|w, _| {
                assert!(w.try_find("session-reading-column-0").is_none());
                assert!(w.try_find("session-thinking-placeholder").is_none());
                assert!(w.try_find("session-detail-summary").is_none());
            });
            let blocks = vec![
                ContentBlock::Thinking(String::new()),
                ContentBlock::Text("before".into()),
                ContentBlock::Thinking(" \n\t".into()),
                ContentBlock::Thinking("real thought".into()),
                ContentBlock::Thinking(String::new()),
                ContentBlock::Text("after".into()),
            ];
            let raw = json!({"role":"assistant","signature":"retained"});
            install_source(
                &mut source,
                &r,
                vec![TimelineItem::HistoryMessage(NormalizedMessage::new(
                    MessageRole::Assistant,
                    blocks.clone(),
                    raw.clone(),
                ))],
                cx,
            );
            draw(&p, cx);
            p.read_with(cx, |p, _| {
                let projection = p.transcript.presentation.borrow();
                assert_eq!(projection.rows.len(), 3);
                for index in [0, 2, 4] {
                    assert!(projection.source_location(0, index).is_none());
                }
                assert_eq!(projection.source_location(0, 1), Some((0, None)));
                assert_eq!(
                    projection.source_location(0, 3),
                    Some((1, Some(SectionKind::Detail)))
                );
                assert_eq!(projection.source_location(0, 5), Some((2, None)));
            });
            let id = key(&p, 0, 3, cx);
            cx.update(|w, _| {
                assert!(w.try_find("session-reading-column-3").is_none());
                let row = w.within(id.clone());
                assert_eq!(
                    row.find("session-detail-summary").label(),
                    Some("Thinking · real thought")
                );
                assert!(row.try_find("session-detail-expanded-content").is_none());
                for i in 0..2 {
                    let a = w.find(format!("session-reading-column-{i}")).bounds();
                    let b = w.find(format!("session-reading-column-{}", i + 1)).bounds();
                    assert_eq!(b.top() - a.bottom(), crate::theme::spacing::XS);
                }
            });
            click(&p, 0, 3, cx);
            draw(&p, cx);
            cx.update(|w, _| {
                assert_eq!(
                    w.within(id.clone())
                        .find("session-detail-expanded-content")
                        .label(),
                    Some("real thought")
                );
            });
            assert!(expanded(&p, 0, 3, cx));
            r.read_with(cx, |r, _| {
                let TimelineItem::HistoryMessage(source) = &r.conversation().unwrap().timeline[0]
                else {
                    unreachable!()
                };
                assert_eq!(source.blocks, blocks);
                assert_eq!(source.raw, raw);
            });
        }
    }
}

#[gpui_kit::test]
fn mixed_stream_empty_thinking_transitions_and_waiting_progress_render(cx: &mut TestAppContext) {
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    activate(&p, true, cx);
    for appearance in [
        crate::theme::AppearancePreference::Light,
        crate::theme::AppearancePreference::Dark,
    ] {
        theme(appearance, cx);
        for width in [400., 1200.] {
            // Each appearance/width case owns a fresh transcript; completed
            // timing records from the previous case are checked below.
            presentation_source
                .resource
                .conversation_mut()
                .timeline
                .clear();
            cx.simulate_resize(gpui_kit::size(gpui_kit::px(width), gpui_kit::px(900.)));
            apply_pi_event(
                &mut presentation_source.resource,
                (PiEvent::MessageStart {
                    message: NormalizedMessage::new(
                        MessageRole::Assistant,
                        vec![ContentBlock::Text("visible prose".into())],
                        json!({"role":"assistant"}),
                    ),
                })
                .into(),
            );
            presentation_source.publish(&r, cx);
            draw(&p, cx);
            let prose = p.read_with(cx, |p, _| p.transcript.presentation.borrow().rows[0].key);
            for text in [
                " \n\t",
                "real streamed thought",
                "",
                "another thought",
                " \n\t",
            ] {
                apply_pi_event(
                    &mut presentation_source.resource,
                    (PiEvent::MessageUpdate {
                        delta: octarium_domain::session::message::MessageDelta::ThinkingEnd {
                            index: 7,
                            content: text.into(),
                        },
                    })
                    .into(),
                );
                presentation_source.publish(&r, cx);
                draw(&p, cx);
                let visible = !text.trim().is_empty();
                let id = p.read_with(cx, |p, _| {
                    let projection = p.transcript.presentation.borrow();
                    let content = projection
                        .rows
                        .iter()
                        .filter(|row| {
                            !matches!(
                                row.body,
                                crate::panel::presentation::DisplayBody::LiveWorkTimer
                            )
                        })
                        .collect::<Vec<_>>();
                    assert_eq!(content.len(), if visible { 2 } else { 1 });
                    assert_eq!(content[0].key, prose);
                    content.get(1).map(|row| {
                        assert_eq!(row.sources[0].block_index, 7);
                        row.key.disclosure()
                    })
                });
                cx.update(|w, _| {
                    assert!(w.try_find("session-thinking-placeholder").is_none());
                    assert!(w.try_find("session-working-time").is_some());
                    // A source-less work timer has its own reading row. Stream
                    // visibility is proved by the specific canonical child below,
                    // not a fixed row ordinal that can address that footer.
                    assert_eq!(
                        w.try_find("session-thinking-detail-content").is_some(),
                        visible
                    );
                });
                if let Some(id) = id {
                    cx.update(|w, cx| w.click(format!("{id}-header"), cx));
                    draw(&p, cx);
                    cx.update(|w, _| {
                        assert_eq!(
                            w.within(id).find("session-detail-expanded-content").label(),
                            Some(text)
                        )
                    });
                }
            }
            apply_pi_event(
                &mut presentation_source.resource,
                (PiEvent::MessageStart {
                    message: NormalizedMessage::new(
                        MessageRole::Assistant,
                        vec![ContentBlock::Thinking(" \n\t".into())],
                        json!({"role":"assistant"}),
                    ),
                })
                .into(),
            );
            presentation_source.publish(&r, cx);
            draw(&p, cx);
            cx.update(|w, cx| {
                assert!(w.try_find("session-thinking-placeholder").is_none());
                assert!(w.try_find("session-working-time").is_some());
                assert!(w.try_find("session-detail-summary").is_none());
                assert!(w.try_find("session-detail-expanded-content").is_none());
                w.click("session-working-time", cx);
            });
            draw(&p, cx);
            p.read_with(cx, |p, _| {
                let projection = p.transcript.presentation.borrow();
                assert!(projection.rows.iter().all(|row| matches!(
                    row.body,
                    crate::panel::presentation::DisplayBody::LiveWorkTimer
                )));
                assert!(p.transcript.activity_groups.borrow().headers.is_empty());
                assert!(p.transcript.tracked_disclosures.is_empty());
            });
            for hidden in [true, false] {
                presentation_source
                    .resource
                    .conversation_mut()
                    .streaming_hidden = hidden;
                presentation_source.publish(&r, cx);
                draw(&p, cx);
                assert!(p.read_with(cx, |p, _| {
                    p.transcript.presentation.borrow().rows.iter().all(|row| {
                        matches!(
                            row.body,
                            crate::panel::presentation::DisplayBody::LiveWorkTimer
                        )
                    })
                }));
                cx.update(|w, _| {
                    assert!(w.try_find("session-thinking-placeholder").is_none());
                    assert!(w.try_find("session-working-time").is_some());
                });
            }
            apply_pi_event(
                &mut presentation_source.resource,
                (PiEvent::AgentSettled).into(),
            );
            presentation_source.publish(&r, cx);
            draw(&p, cx);
            p.read_with(cx, |p, cx| {
                let projection = p.transcript.presentation.borrow();
                assert_eq!(projection.rows.len(), 1);
                assert!(matches!(
                    projection.rows[0].body,
                    super::super::super::presentation::DisplayBody::WorkDuration(_)
                ));
                assert_eq!(
                    p.resource
                        .read(cx)
                        .snapshot()
                        .unwrap()
                        .conversation
                        .work_started_at,
                    None
                );
            });
            cx.update(|w, _| {
                assert!(w.try_find("session-thinking-placeholder").is_none());
                assert!(w.try_find("session-working-time").is_none());
                assert!(w.try_find("session-work-duration").is_some());
            });
        }
    }
}

#[gpui_kit::test]
fn legacy_clockless_thinking_placeholder_keeps_disclosure_and_hidden_controls(
    cx: &mut TestAppContext,
) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    activate(&panel, true, cx);
    for appearance in [
        crate::theme::AppearancePreference::Light,
        crate::theme::AppearancePreference::Dark,
    ] {
        theme(appearance, cx);
        for width in [400., 1200.] {
            cx.simulate_resize(gpui_kit::size(gpui_kit::px(width), gpui_kit::px(900.)));
            assert!(source.resource.conversation().work_started_at.is_none());
            source
                .resource
                .conversation_mut()
                .apply(PiEvent::MessageStart {
                    message: NormalizedMessage::new(
                        MessageRole::Assistant,
                        vec![ContentBlock::Thinking(" \n\t".into())],
                        json!({"role":"assistant"}),
                    ),
                });
            source.publish(&resource, cx);
            draw(&panel, cx);
            cx.update(|w, cx| {
                assert!(w.try_find("session-working-time").is_none());
                assert!(w.try_find("session-thinking-placeholder").is_some());
                assert!(w.try_find("session-detail-summary").is_none());
                assert!(w.try_find("session-detail-expanded-content").is_none());
                w.click("session-thinking-placeholder", cx);
            });
            draw(&panel, cx);
            panel.read_with(cx, |p, cx| {
                let projection = p.transcript.presentation.borrow();
                assert_eq!(projection.rows.len(), 1);
                assert!(matches!(
                    projection.rows[0].body,
                    super::super::super::presentation::DisplayBody::Placeholder
                ));
                assert!(
                    !p.resource
                        .read(cx)
                        .is_expanded(&projection.rows[0].key.disclosure())
                );
                assert!(
                    p.resource
                        .read(cx)
                        .snapshot()
                        .unwrap()
                        .conversation
                        .work_started_at
                        .is_none()
                );
            });
            for hidden in [true, false] {
                source.resource.conversation_mut().streaming_hidden = hidden;
                if !hidden {
                    source.resource.conversation_mut().phase = ConversationPhase::Settled;
                }
                source.publish(&resource, cx);
                draw(&panel, cx);
                assert!(panel.read_with(cx, |p, _| {
                    p.transcript.presentation.borrow().rows.is_empty()
                }));
                cx.update(|w, _| assert!(w.try_find("session-thinking-placeholder").is_none()));
            }
        }
    }
}

#[gpui_kit::test]
fn mixed_stream_rows_have_compact_rendered_gaps(cx: &mut TestAppContext) {
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    install_source(
        &mut presentation_source,
        &r,
        vec![
            message("answer"),
            thinking("thought"),
            call("a", json!({})),
            TimelineItem::Notification {
                message: "notice".into(),
                level: octarium_domain::session::message::ExtensionNotificationLevel::Warning,
            },
            diagnostic("error", DiagnosticOrigin::Unspecified),
        ],
        cx,
    );
    activate(&p, true, cx);
    for appearance in [
        crate::theme::AppearancePreference::Light,
        crate::theme::AppearancePreference::Dark,
    ] {
        theme(appearance, cx);
        draw(&p, cx);
        let children = p.read_with(cx, |p, _| {
            p.transcript
                .activity_groups
                .borrow()
                .headers
                .values()
                .next()
                .unwrap()
                .children
                .iter()
                .map(|row| row.key.disclosure())
                .collect::<Vec<_>>()
        });
        assert_eq!(children.len(), 4);
        cx.update(|w, _| {
            let prose = w.find("session-reading-column-0").bounds();
            let chain = w.find("session-reading-column-1").bounds();
            assert_eq!(chain.top() - prose.bottom(), crate::theme::spacing::XS);
            assert!(w.try_find("session-reading-column-2").is_none());
            for pair in children.windows(2) {
                let a = w.find(pair[0].clone()).bounds();
                let b = w.find(pair[1].clone()).bounds();
                assert_eq!(
                    b.origin.y - a.origin.y - a.size.height,
                    gpui_kit::px(1.) // one separator owned by the following row
                );
                assert!(a.size.height < gpui_kit::px(80.));
            }
        });
    }
}

#[gpui_kit::test]
fn mixed_message_keeps_prose_visible_while_thinking_and_tools_expand(cx: &mut TestAppContext) {
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    let mut m = NormalizedMessage::new(
        MessageRole::Assistant,
        vec![
            ContentBlock::Text("Visible assistant prose before details.".into()),
            ContentBlock::Thinking("private thought detail ".repeat(30)),
        ],
        json!({"role":"assistant"}),
    );
    m.blocks.extend(
        match call(
            "a",
            json!({"path":"src/main.rs","payload":"argument detail ".repeat(30)}),
        ) {
            TimelineItem::Message(m) => m.blocks.clone(),
            _ => unreachable!(),
        },
    );
    install_source(
        &mut presentation_source,
        &r,
        vec![TimelineItem::Message(m)],
        cx,
    );
    activate(&p, true, cx);
    draw(&p, cx);
    let prose = key(&p, 0, 0, cx);
    let thought = key(&p, 0, 1, cx);
    let tool = key(&p, 0, 2, cx);
    assert_ne!(thought, tool);
    assert_ne!(prose, thought);
    cx.update(|w, _| {
        assert_eq!(
            w.within(prose.clone())
                .find("session-message-prose")
                .label(),
            Some("Visible assistant prose before details.")
        );
        assert!(
            w.within(thought.clone())
                .try_find("session-detail-expanded-content")
                .is_none()
        );
        assert!(
            w.within(thought.clone())
                .try_find(format!("{thought}-header"))
                .is_some()
        );
        assert!(
            w.within(tool.clone())
                .try_find("session-detail-expanded-content")
                .is_none()
        );
    });
    assert!(!expanded(&p, 0, 2, cx));
    click(&p, 0, 1, cx);
    draw(&p, cx);
    assert!(expanded(&p, 0, 1, cx));
    cx.update(|w, _| {
        assert_eq!(
            w.within(thought.clone())
                .find("session-detail-expanded-content")
                .label(),
            Some("private thought detail ".repeat(30).as_str())
        );
        assert!(
            w.within(thought.clone())
                .try_find(format!("{thought}-header"))
                .is_some()
        );
        if w.try_find(tool.clone()).is_some() {
            assert!(
                w.within(tool.clone())
                    .try_find("session-detail-expanded-content")
                    .is_none()
            );
        }
    });
    assert!(!expanded(&p, 0, 2, cx));
    click(&p, 0, 2, cx);
    draw(&p, cx);
    assert!(expanded(&p, 0, 2, cx));
    assert!(expanded(&p, 0, 1, cx));
    cx.update(|w, _| {
        assert!(
            w.within(tool.clone())
                .find("session-detail-expanded-content")
                .label()
                .unwrap()
                .contains(&"argument detail ".repeat(30))
        )
    });
    click(&p, 0, 2, cx);
    draw(&p, cx);
    assert!(!expanded(&p, 0, 2, cx));
    assert!(expanded(&p, 0, 1, cx));
    reveal_child(&p, 0, 1, cx);
    cx.update(|w, _| {
        assert_eq!(
            w.within(thought)
                .find("session-detail-expanded-content")
                .label(),
            Some("private thought detail ".repeat(30).as_str())
        );
        assert_eq!(
            w.within(prose).find("session-message-prose").label(),
            Some("Visible assistant prose before details.")
        )
    });
}

#[gpui_kit::test]
fn paused_reader_defers_new_pair_and_jump_latest_applies_it(cx: &mut TestAppContext) {
    let (mut source, r, p, cx) = setup_source(cx, 120);
    source.resource.conversation_mut().timeline[0] = call("a", json!({"path":"file"}));
    source.publish(&r, cx);
    activate(&p, true, cx);
    draw(&p, cx);
    p.update(cx, |p, cx| {
        p.transcript.scroller.update(cx, |s, cx| {
            s.scroll_to_item(0, cx);
        });
    });
    draw(&p, cx);
    // Keep the call/result uninterrupted by replacing the first two sources.
    {
        let t = &mut source.resource.conversation_mut().timeline;
        t[0] = call("a", json!({"path":"file"}));
        t[1] = result("a", "complete output");
    }
    source.publish(&r, cx);
    draw(&p, cx);
    assert_ne!(key(&p, 0, 0, cx), key(&p, 1, 0, cx));
    assert!(p.read_with(cx, |p, _| p.transcript.presentation.borrow().pending));
    assert!(!p.read_with(cx, |p, cx| {
        p.transcript.scroller.read(cx).is_following_tail()
    }));
    p.update(cx, |p, cx| {
        p.transcript
            .scroller
            .update(cx, |s, cx| s.scroll_to_end(cx))
    });
    draw(&p, cx);
    assert_eq!(key(&p, 0, 0, cx), key(&p, 1, 0, cx));
    assert!(!p.read_with(cx, |p, _| p.transcript.presentation.borrow().pending));
    assert!(p.read_with(cx, |p, cx| {
        p.transcript.scroller.read(cx).is_following_tail()
    }));
}

#[gpui_kit::test]
fn late_duplicate_splits_pair_while_paused_and_restores_known_output_header(
    cx: &mut TestAppContext,
) {
    let (mut source, r, p, cx) = setup_source(cx, 0);
    let mut items = vec![
        call("a", json!({"path":"file"})),
        result("a", &"output\n".repeat(40)),
    ];
    items.extend((0..100).map(|i| message(&format!("tail {i}"))));
    install_source(&mut source, &r, items, cx);
    activate(&p, true, cx);
    draw(&p, cx);
    p.update(cx, |p, cx| {
        p.scroll_to_source(1, 0, cx);
    });
    draw(&p, cx);
    click(&p, 1, 0, cx);
    draw(&p, cx);
    // An explicit source navigation target is valid even without section probes.
    source
        .resource
        .conversation_mut()
        .timeline
        .push(call("a", json!({"path":"duplicate"})));
    source.publish(&r, cx);
    draw(&p, cx);
    assert_ne!(key(&p, 0, 0, cx), key(&p, 1, 0, cx));
    assert!(expanded(&p, 0, 0, cx));
    assert!(expanded(&p, 1, 0, cx));
    let offset = p.read_with(cx, |p, cx| {
        p.transcript.scroller.read(cx).logical_scroll_top()
    });
    let output_index = p.read_with(cx, |p, _| {
        let canonical = p
            .transcript
            .presentation
            .borrow()
            .source_location(1, 0)
            .unwrap()
            .0;
        p.transcript
            .activity_groups
            .borrow()
            .location(canonical)
            .unwrap()
    });
    assert_eq!(offset.item_ix, output_index);
    assert_eq!(offset.offset_in_item, gpui_kit::px(0.));
    assert!(!p.read_with(cx, |p, cx| {
        p.transcript.scroller.read(cx).is_following_tail()
    }));
}

#[gpui_kit::test]
fn nonzero_survivor_offset_splice_same_count_growth_and_dormant_resize(cx: &mut TestAppContext) {
    let (mut presentation_source, r, p, cx) = setup_source(cx, 150);
    activate(&p, true, cx);
    draw(&p, cx);
    p.update(cx, |p, cx| {
        p.transcript.scroller.update(cx, |s, cx| {
            s.scroll_to(
                gpui_kit::ListOffset {
                    item_ix: 70,
                    offset_in_item: gpui_kit::px(9.),
                },
                cx,
            );
        });
    });
    draw(&p, cx);
    let source = key(&p, 70, 0, cx);
    let before = p.read_with(cx, |p, cx| {
        p.transcript.scroller.read(cx).logical_scroll_top()
    });
    presentation_source
        .resource
        .conversation_mut()
        .timeline
        .insert(5, message("inserted middle"));
    presentation_source.publish(&r, cx);
    draw(&p, cx);
    let after = p.read_with(cx, |p, cx| {
        p.transcript.scroller.read(cx).logical_scroll_top()
    });
    assert_eq!(key(&p, 71, 0, cx), source);
    assert_eq!(after.item_ix, before.item_ix + 1);
    assert_eq!(after.offset_in_item, before.offset_in_item);
    presentation_source.resource.conversation_mut().timeline[71] =
        message("changed and growing ".repeat(20).as_str());
    presentation_source.publish(&r, cx);
    draw(&p, cx);
    let offset = p.read_with(cx, |p, cx| {
        p.transcript.scroller.read(cx).logical_scroll_top()
    });
    assert_eq!(
        offset.item_ix, 72,
        "removed source uses next surviving source header"
    );
    assert_eq!(offset.offset_in_item, gpui_kit::px(0.));
    activate(&p, false, cx);
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(900.), gpui_kit::px(800.)));
    assert!(paint(&p, cx).is_empty());
    activate(&p, true, cx);
    draw(&p, cx);
    assert_eq!(
        p.read_with(cx, |p, cx| p
            .transcript
            .scroller
            .read(cx)
            .logical_scroll_top())
            .item_ix,
        72
    );
    assert!(!p.read_with(cx, |p, cx| {
        p.transcript.scroller.read(cx).is_following_tail()
    }));
}

#[gpui_kit::test]
fn thinking_stream_updates_completion_and_remount_preserve_disclosure(cx: &mut TestAppContext) {
    let (root, mut presentation_source, r, p, cx) = setup_with_source(cx, 0);
    activate(&p, true, cx);
    let TimelineItem::Message(mut start) = thinking("  first\n\tthought") else {
        unreachable!()
    };
    apply_pi_event(
        &mut presentation_source.resource,
        (PiEvent::MessageStart {
            message: start.clone(),
        })
        .into(),
    );
    presentation_source.publish(&r, cx);
    draw(&p, cx);
    let display = p.read_with(cx, |p, _| {
        p.transcript.presentation.borrow().rows[0].key.disclosure()
    });
    assert!(!r.read_with(cx, |r, _| r.is_expanded(&display)));
    cx.update(|w, _| {
        let row = w.within(display.clone());
        assert_eq!(
            row.find("session-detail-summary").label(),
            Some("Thinking · first thought")
        );
        assert!(row.try_find("session-detail-expanded-content").is_none());
    });
    cx.update(|w, cx| w.click(format!("{display}-header"), cx));
    draw(&p, cx);
    activate(&p, false, cx);
    apply_pi_event(
        &mut presentation_source.resource,
        (PiEvent::MessageUpdate {
            delta: octarium_domain::session::message::MessageDelta::Thinking {
                index: 0,
                delta: "\n  complete".into(),
            },
        })
        .into(),
    );
    presentation_source.publish(&r, cx);
    draw(&p, cx);
    assert!(r.read_with(cx, |r, _| r.is_expanded(&display)));
    activate(&p, true, cx);
    draw(&p, cx);
    assert_eq!(
        p.read_with(cx, |p, _| p.transcript.presentation.borrow().rows[0]
            .key
            .disclosure()),
        display
    );
    cx.update(|w, _| {
        assert_eq!(
            w.within(display.clone())
                .find("session-detail-expanded-content")
                .label(),
            Some("  first\n\tthought\n  complete")
        )
    });
    start.blocks = vec![ContentBlock::Thinking(
        "  first\n\tthought\n  complete".into(),
    )];
    apply_pi_event(
        &mut presentation_source.resource,
        (PiEvent::MessageEnd { message: start }).into(),
    );
    apply_pi_event(
        &mut presentation_source.resource,
        (PiEvent::AgentSettled).into(),
    );
    presentation_source.publish(&r, cx);
    draw(&p, cx);
    assert_eq!(key(&p, 0, 0, cx), display);
    assert!(expanded(&p, 0, 0, cx));
    activate(&p, false, cx);
    let remounted = root.update_in(cx, |root, w, cx| {
        let id = r.read(cx).session_id().clone();
        let panel = cx.new(|cx| SessionPanel::new(id, r.clone(), w, cx));
        root.panel = Some(panel.clone());
        cx.notify();
        panel
    });
    activate(&remounted, true, cx);
    draw(&remounted, cx);
    assert_eq!(key(&remounted, 0, 0, cx), display);
    assert!(expanded(&remounted, 0, 0, cx));
}

#[gpui_kit::test]
fn observed_stream_disclosure_survives_batched_completion_and_next_epoch(cx: &mut TestAppContext) {
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    activate(&p, true, cx);
    let TimelineItem::Message(start) = call("a", json!({"path":"file"})) else {
        unreachable!()
    };
    apply_pi_event(
        &mut presentation_source.resource,
        (PiEvent::MessageStart {
            message: start.clone(),
        })
        .into(),
    );
    presentation_source.publish(&r, cx);
    draw(&p, cx);
    let display = p.read_with(cx, |p, _| {
        p.transcript.presentation.borrow().rows[0].key.disclosure()
    });
    cx.update(|w, cx| w.click(format!("{display}-header"), cx));
    draw(&p, cx);
    for event in [
        PiEvent::MessageEnd { message: start },
        PiEvent::TurnEnd { raw: json!({}) },
        PiEvent::AgentSettled,
        PiEvent::MessageStart {
            message: NormalizedMessage::new(
                MessageRole::Assistant,
                vec![],
                json!({"role":"assistant"}),
            ),
        },
        PiEvent::MessageEnd {
            message: NormalizedMessage::new(
                MessageRole::Assistant,
                vec![ContentBlock::Text("another completion".into())],
                json!({"role":"assistant"}),
            ),
        },
        PiEvent::AgentSettled,
        PiEvent::Diagnostic {
            message: "later notice".into(),
            origin: DiagnosticOrigin::Unspecified,
        },
    ] {
        apply_pi_event(&mut presentation_source.resource, (event).into());
    }
    presentation_source.publish(&r, cx);
    draw(&p, cx);
    assert_eq!(key(&p, 0, 0, cx), display);
    assert!(expanded(&p, 0, 0, cx));
}

#[gpui_kit::test]
fn valid_legacy_source_expansion_migrates_to_grouped_operation_and_stream_children(
    cx: &mut TestAppContext,
) {
    let (root, mut presentation_source, r, old, cx) = super::super::setup_with_source(cx, 0);
    install_source(
        &mut presentation_source,
        &r,
        vec![call("a", json!({"path":"file"})), result("a", "output")],
        cx,
    );
    activate(&old, false, cx);
    r.update(cx, |r, _| r.set_expanded("session-row-1", true));
    apply_pi_event(
        &mut presentation_source.resource,
        (PiEvent::MessageStart {
            message: NormalizedMessage::new(
                MessageRole::Assistant,
                vec![ContentBlock::ToolCall {
                    id: "stream".into(),
                    name: "read".into(),
                    arguments: json!({"path":"stream file"}),
                    argument_buffer: String::new(),
                }],
                json!({"role":"assistant"}),
            ),
        })
        .into(),
    );
    presentation_source.publish(&r, cx);
    r.update(cx, |r, _| r.set_expanded("session-row-2", true));
    let p = root.update_in(cx, |root, w, cx| {
        let id = r.read(cx).session_id().clone();
        let p = cx.new(|cx| SessionPanel::new(id, r.clone(), w, cx));
        root.panel = Some(p.clone());
        cx.notify();
        p
    });
    activate(&p, true, cx);
    draw(&p, cx);
    assert_eq!(key(&p, 0, 0, cx), key(&p, 1, 0, cx));
    assert!(expanded(&p, 0, 0, cx));
    let stream = p.read_with(cx, |p, cx| {
        let rows = &p.transcript.presentation.borrow().rows;
        let stream = rows
            .iter()
            .find(|row| {
                row.sources
                    .iter()
                    .any(|source| source.timeline_index.is_none())
            })
            .expect("live tool row, not the source-less work-clock footer");
        p.resource.read(cx).is_expanded(&stream.key.disclosure())
    });
    assert!(stream);
    assert!(!r.read_with(cx, |r, _| r.is_expanded("session-row-1")
        || r.is_expanded("session-row-2")));
}

#[gpui_kit::test]
fn measured_output_with_metadata_splits_to_its_header_without_explicit_navigation(
    cx: &mut TestAppContext,
) {
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    let output = "source output\n".repeat(90);
    let TimelineItem::Message(mut result) = result("a", &output) else {
        unreachable!()
    };
    result.raw = json!({"role":"toolResult","content":[{"type":"text","text":output}],"details":{"exitCode":0}});
    result.details = Some(json!({"exitCode":0}));
    let mut items = vec![
        call("a", json!({"path":"source.rs"})),
        TimelineItem::Message(result),
    ];
    items.extend((0..100).map(|i| message(&format!("after {i}"))));
    install_source(&mut presentation_source, &r, items, cx);
    activate(&p, true, cx);
    draw(&p, cx);
    p.update(cx, |p, cx| {
        p.transcript.scroller.update(cx, |s, cx| {
            s.scroll_to_item(0, cx);
        })
    });
    draw(&p, cx);
    click(&p, 0, 0, cx);
    draw(&p, cx);
    let offset = p.read_with(cx, |p, _| {
        let rows = p.transcript.presentation.borrow();
        let row = &rows.rows[0];
        let output = row
            .sources
            .iter()
            .find(|source| source.timeline_index == Some(1))
            .unwrap()
            .key;
        let measurements = p.transcript.geometry.borrow();
        let measured = measurements.get(&row.key).unwrap();
        measured.sections[&output].origin.y
            - p.transcript.detail_scrolls.borrow()[&row.key]
                .bounds()
                .top()
            + gpui_kit::px(20.)
    });
    p.update(cx, |p, cx| {
        let key = p.transcript.presentation.borrow().rows[0].key;
        p.transcript.detail_scrolls.borrow()[&key]
            .set_offset(gpui_kit::point(gpui_kit::px(0.), -offset));
        cx.notify();
    });
    draw(&p, cx);
    assert!(p.read_with(cx, |p, _| p.transcript.navigation_source.is_none()));
    p.read_with(cx, |p, _| {
        let projection = p.transcript.presentation.borrow();
        let row = &projection.rows[0];
        let source = row
            .sources
            .iter()
            .find(|s| s.timeline_index == Some(1))
            .unwrap()
            .key;
        let geometry = p.transcript.geometry.borrow();
        let boundary = p.transcript.detail_scrolls.borrow()[&row.key]
            .bounds()
            .top();
        assert!(geometry[&row.key].sections[&source].top() <= boundary);
        assert!(geometry[&row.key].sections[&source].bottom() > boundary);
    });
    presentation_source
        .resource
        .conversation_mut()
        .timeline
        .push(call("a", json!({"path":"duplicate.rs"})));
    presentation_source.publish(&r, cx);
    draw(&p, cx);
    let location = p.read_with(cx, |p, _| {
        let canonical = p
            .transcript
            .presentation
            .borrow()
            .source_location(1, 0)
            .unwrap()
            .0;
        p.transcript
            .activity_groups
            .borrow()
            .location(canonical)
            .unwrap()
    });
    let top = p.read_with(cx, |p, cx| {
        p.transcript.scroller.read(cx).logical_scroll_top()
    });
    assert_eq!(top.item_ix, location);
    assert_eq!(top.offset_in_item, gpui_kit::px(0.));
    assert!(expanded(&p, 1, 0, cx));
    p.read_with(cx, |p, _| {
        let index = p
            .transcript
            .presentation
            .borrow()
            .source_location(1, 0)
            .unwrap()
            .0;
        let groups = p.transcript.activity_groups.borrow();
        let group = &groups.headers[&groups.parent(index).unwrap()];
        let inner = group.scroll.viewport_bounds();
        let result = group
            .scroll
            .bounds_for_item(index - group.range.start)
            .unwrap();
        // The last child's header is restored as high as the physical end of
        // this bounded viewport permits; do not require trailing blank space.
        let expected = inner.top() + (inner.size.height - result.size.height).max(gpui_kit::px(0.));
        assert!((result.top() - expected).abs() <= gpui_kit::px(1.));
        assert!(result.intersects(&inner));
    });
}
