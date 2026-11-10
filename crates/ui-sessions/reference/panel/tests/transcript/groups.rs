use super::{super::paint, *};

fn position(offset: gpui_kit::ListOffset) -> (usize, gpui_kit::Pixels) {
    (offset.item_ix, offset.offset_in_item)
}

fn draw(panel: &Entity<SessionPanel>, cx: &mut VisualTestContext) {
    for _ in 0..4 {
        paint(panel, cx);
    }
}

fn group_key(
    panel: &Entity<SessionPanel>,
    cx: &mut VisualTestContext,
) -> crate::panel::presentation::DisplayKey {
    panel.read_with(cx, |panel, _| {
        *panel
            .transcript
            .activity_groups
            .borrow()
            .headers
            .keys()
            .next()
            .unwrap()
    })
}

fn click_group(panel: &Entity<SessionPanel>, cx: &mut VisualTestContext) {
    let key = group_key(panel, cx);
    let bounds =
        cx.update(|window, _| window.find(format!("{}-header", key.disclosure())).bounds());
    cx.simulate_click(bounds.center(), gpui_kit::Modifiers::default());
    draw(panel, cx);
}

#[gpui_kit::test]
fn streaming_thinking_header_does_not_inherit_an_earlier_tool_failure(cx: &mut TestAppContext) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    let mut failed = result("failed", "actual failed output");
    let TimelineItem::Message(message) = &mut failed else {
        unreachable!()
    };
    message.is_error = true;
    install_source(
        &mut source,
        &resource,
        vec![call("failed", json!({})), failed],
        cx,
    );
    activate(&panel, true, cx);
    apply_pi_event(
        &mut source.resource,
        (PiEvent::MessageStart {
            message: NormalizedMessage::new(MessageRole::Assistant, vec![], json!({})),
        })
        .into(),
    );
    apply_pi_event(
        &mut source.resource,
        (PiEvent::MessageUpdate {
            delta: crate::domain::session::message::MessageDelta::Thinking {
                index: 0,
                delta: "Still evaluating the next step".into(),
            },
        })
        .into(),
    );
    source.publish(&resource, cx);
    draw(&panel, cx);
    for (locale, summary) in [
        (
            crate::domain::settings::locale::SupportedLocale::ZhCn,
            "正在思考",
        ),
        (
            crate::domain::settings::locale::SupportedLocale::EnUs,
            "Thinking",
        ),
    ] {
        panel.update_in(cx, |panel, window, cx| panel.set_locale(locale, window, cx));
        draw(&panel, cx);
        cx.update(|window, _| {
            assert_eq!(
                window.find("session-activity-summary").label(),
                Some(summary)
            );
            assert!(
                window.try_find("session-activity-target").is_none(),
                "Thinking action is already named by the group summary"
            );
            assert!(
                !window
                    .find("session-activity-group")
                    .label()
                    .unwrap()
                    .contains("Error:")
            );
        });
        click_group(&panel, cx);
        cx.update(|window, _| {
            let thought = window.within("session-thinking-detail-content");
            assert_eq!(
                thought.find("session-detail-action-label").label(),
                Some("Thinking"),
                "child Thinking labels stay verbatim in every UI locale"
            );
            assert_eq!(
                thought.find("session-detail-preview").label(),
                Some("Still evaluating the next step")
            );
        });
        click_group(&panel, cx);
    }
    // Token refresh must keep the same normal Thinking label as a full rebuild.
    apply_pi_event(
        &mut source.resource,
        (PiEvent::MessageUpdate {
            delta: crate::domain::session::message::MessageDelta::Thinking {
                index: 0,
                delta: " while streaming".into(),
            },
        })
        .into(),
    );
    source.publish(&resource, cx);
    draw(&panel, cx);
    cx.update(|window, _| assert!(window.try_find("session-activity-target").is_none()));
    panel.read_with(cx, |panel, _| {
        let groups = panel.transcript.activity_groups.borrow();
        let children = &groups.headers.values().next().unwrap().children;
        let crate::panel::presentation::DisplayBody::Information(tool) = &children[0].body else {
            panic!("tool")
        };
        assert!(tool.error);
        assert_eq!(tool.state, Some(crate::domain::ActivityState::Failed));
        let crate::panel::presentation::DisplayBody::Information(thought) = &children[1].body
        else {
            panic!("thinking")
        };
        assert!(!thought.error);
    });
    click_group(&panel, cx);
    let tool = key(&panel, 0, 0, cx);
    cx.update(|window, _| {
        assert_eq!(
            window.within(tool).find("session-detail-state").label(),
            Some("failed")
        )
    });
}

#[gpui_kit::test]
fn thinking_header_stays_neutral_when_a_previous_tool_fails_during_state_refresh(
    cx: &mut TestAppContext,
) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    install_source(&mut source, &resource, vec![call("live", json!({}))], cx);
    activate(&panel, true, cx);
    apply_pi_event(
        &mut source.resource,
        (PiEvent::ToolStart {
            tool_call_id: "live".into(),
            tool_name: "read".into(),
            args: json!({}),
        })
        .into(),
    );
    apply_pi_event(
        &mut source.resource,
        (PiEvent::MessageStart {
            message: NormalizedMessage::new(MessageRole::Assistant, vec![], json!({})),
        })
        .into(),
    );
    apply_pi_event(
        &mut source.resource,
        (PiEvent::MessageUpdate {
            delta: crate::domain::session::message::MessageDelta::Thinking {
                index: 0,
                delta: "Thinking continues".into(),
            },
        })
        .into(),
    );
    source.publish(&resource, cx);
    draw(&panel, cx);
    let group = group_key(&panel, cx);
    apply_pi_event(
        &mut source.resource,
        (PiEvent::ToolEnd {
            tool_call_id: "live".into(),
            tool_name: "read".into(),
            result: json!({"content":[{"type":"text","text":"actual failure"}]}),
            is_error: true,
            execution_duration: None,
        })
        .into(),
    );
    source.publish(&resource, cx);
    draw(&panel, cx);
    assert_eq!(group_key(&panel, cx), group);
    cx.update(|window, _| assert!(window.try_find("session-activity-target").is_none()));
    panel.read_with(cx, |panel, _| {
        let groups = panel.transcript.activity_groups.borrow();
        let crate::panel::presentation::DisplayBody::Information(tool) =
            &groups.headers[&group].children[0].body
        else {
            panic!("tool")
        };
        assert_eq!(tool.state, Some(crate::domain::ActivityState::Failed));
    });
}

#[gpui_kit::test]
fn action_chain_defaults_closed_updates_latest_and_retains_child_disclosure(
    cx: &mut TestAppContext,
) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    install_source(
        &mut source,
        &resource,
        vec![
            message("I will inspect the source."),
            call("one", json!({"path":"first.rs"})),
            result("one", "complete original output\n\twith whitespace\n"),
            thinking("Deciding which file to read next."),
        ],
        cx,
    );
    activate(&panel, true, cx);
    draw(&panel, cx);
    let group = group_key(&panel, cx);
    assert_eq!(
        panel.read_with(cx, |p, cx| p.transcript.scroller.read(cx).item_count()),
        2
    );
    cx.update(|window, _| {
        assert_eq!(
            window.find("session-message-prose").label(),
            Some("I will inspect the source.")
        );
        assert!(window.try_find("session-tool-detail-content").is_none());
    });
    source
        .resource
        .conversation_mut()
        .timeline
        .push(call("two", json!({"path":"latest.rs"})));
    apply_pi_event(
        &mut source.resource,
        (PiEvent::ToolStart {
            tool_call_id: "two".into(),
            tool_name: "read".into(),
            args: json!({"path":"latest.rs"}),
        })
        .into(),
    );
    source.publish(&resource, cx);
    draw(&panel, cx);
    assert_eq!(group_key(&panel, cx), group);
    cx.update(|window, _| {
        assert!(
            window
                .find("session-activity-latest")
                .label()
                .unwrap()
                .contains("latest.rs")
        )
    });
    click_group(&panel, cx);
    assert_eq!(
        panel.read_with(cx, |p, cx| p.transcript.scroller.read(cx).item_count()),
        2
    );
    click(&panel, 1, 0, cx);
    draw(&panel, cx);
    assert!(expanded(&panel, 1, 0, cx));
    let child = key(&panel, 1, 0, cx);
    click_group(&panel, cx);
    assert!(expanded(&panel, 1, 0, cx));
    cx.update(|window, _| assert!(window.try_find(format!("{child}-Output")).is_none()));
    activate(&panel, false, cx);
    activate(&panel, true, cx);
    draw(&panel, cx);
    click_group(&panel, cx);
    cx.update(|window, _| {
        assert_eq!(
            window
                .within(format!("{child}-Output"))
                .find("session-detail-expanded-content")
                .label(),
            Some("complete original output\n\twith whitespace\n")
        )
    });
}

#[gpui_kit::test]
fn action_groups_keep_prose_boundaries_and_paused_reader(cx: &mut TestAppContext) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    install_source(
        &mut source,
        &resource,
        vec![
            call("one", json!({"path":"first.rs"})),
            message(&"Main answer\n\n".repeat(150)),
            call("two", json!({"path":"second.rs"})),
            message("Final answer."),
        ],
        cx,
    );
    activate(&panel, true, cx);
    draw(&panel, cx);
    let scroller = panel.read_with(cx, |p, _| p.transcript.scroller.entity_id());
    assert_eq!(
        panel.read_with(cx, |p, _| p
            .transcript
            .activity_groups
            .borrow()
            .headers
            .len()),
        2
    );
    panel.update(cx, |p, cx| {
        p.transcript.scroller.update(cx, |s, cx| {
            s.scroll_to(
                gpui_kit::ListOffset {
                    item_ix: 1,
                    offset_in_item: gpui_kit::px(80.),
                },
                cx,
            );
        })
    });
    draw(&panel, cx);
    let before = panel.read_with(cx, |p, cx| {
        p.transcript.scroller.read(cx).logical_scroll_top()
    });
    let first_group = panel.read_with(cx, |p, _| p.transcript.activity_groups.borrow().rows[0].key);
    panel.update(cx, |p, cx| p.toggle_activity_group(first_group, cx));
    draw(&panel, cx);
    panel.read_with(cx, |p, cx| {
        let state = p.transcript.scroller.read(cx);
        assert_eq!(p.transcript.scroller.entity_id(), scroller);
        let after = state.logical_scroll_top();
        assert_eq!(after.item_ix, before.item_ix);
        assert!((after.offset_in_item - before.offset_in_item).abs() < gpui_kit::px(1.));
        assert!(!state.is_following_tail());
    });
}

#[gpui_kit::test]
fn action_header_tracks_live_tool_state_without_reformatting_history(cx: &mut TestAppContext) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    install_source(
        &mut source,
        &resource,
        vec![call("live", json!({"path":"live.rs"}))],
        cx,
    );
    activate(&panel, true, cx);
    draw(&panel, cx);
    let group = group_key(&panel, cx);
    let before = panel.read_with(cx, |p, _| {
        let projection = p.transcript.presentation.borrow();
        (projection.committed_visits(), projection.formatted_atoms())
    });
    for (event, expected) in [
        (
            PiEvent::ToolStart {
                tool_call_id: "live".into(),
                tool_name: "read".into(),
                args: json!({"path":"live.rs"}),
            },
            "running",
        ),
        (
            PiEvent::ToolEnd {
                tool_call_id: "live".into(),
                tool_name: "read".into(),
                result: json!({"content":[]}),
                is_error: true,
                execution_duration: None,
            },
            "failed",
        ),
    ] {
        apply_pi_event(&mut source.resource, (event).into());
        source.publish(&resource, cx);
        draw(&panel, cx);
        assert_eq!(group_key(&panel, cx), group);
        cx.update(|window, _| {
            assert!(window.try_find("session-detail-state").is_none());
            assert_eq!(
                window.find("session-activity-summary").label(),
                Some(if expected == "running" {
                    "Reading files"
                } else {
                    "file reads"
                })
            );
            assert_eq!(
                window.try_find("session-activity-target").is_some(),
                expected == "running"
            );
            assert!(window.try_find("session-tool-detail-content").is_none());
        });
    }
    panel.read_with(cx, |p, _| {
        let projection = p.transcript.presentation.borrow();
        assert_eq!(
            (projection.committed_visits(), projection.formatted_atoms()),
            before
        );
        let groups = p.transcript.activity_groups.borrow();
        let crate::panel::presentation::DisplayBody::Information(info) = &groups.rows[0].body
        else {
            unreachable!()
        };
        assert!(info.error);
    });
    panel.update_in(cx, |p, window, cx| {
        p.set_locale(
            crate::domain::settings::locale::SupportedLocale::ZhCn,
            window,
            cx,
        )
    });
    draw(&panel, cx);
    cx.update(|window, _| {
        assert!(
            window
                .find("session-activity-group")
                .label()
                .unwrap()
                .starts_with("展开调用链路")
        )
    });
}

#[gpui_kit::test]
fn action_chain_stays_virtualized_and_open_when_new_actions_arrive(cx: &mut TestAppContext) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    install_source(
        &mut source,
        &resource,
        (0..300)
            .map(|i| call(&format!("tool-{i}"), json!({"path":format!("file-{i}.rs")})))
            .collect(),
        cx,
    );
    activate(&panel, true, cx);
    draw(&panel, cx);
    let group = group_key(&panel, cx);
    assert_eq!(
        panel.read_with(cx, |p, cx| p.transcript.scroller.read(cx).item_count()),
        1
    );
    click_group(&panel, cx);
    panel.read_with(cx, |p, cx| {
        assert_eq!(p.transcript.scroller.read(cx).item_count(), 1);
        assert_eq!(
            p.transcript.activity_groups.borrow().headers[&group]
                .scroll
                .item_count(),
            300
        );
        assert_eq!(
            p.transcript.scroller.read(cx).logical_scroll_top().item_ix,
            0
        );
        assert_eq!(
            p.transcript.activity_groups.borrow().headers[&group]
                .scroll
                .logical_scroll_top()
                .item_ix,
            0
        );
    });
    assert!(
        panel.read_with(cx, |p, _| p.transcript.geometry.borrow().len()) < 60,
        "only the viewport's children should be measured"
    );
    source
        .resource
        .conversation_mut()
        .timeline
        .push(call("appended", json!({"path":"newest.rs"})));
    apply_pi_event(
        &mut source.resource,
        (PiEvent::ToolStart {
            tool_call_id: "appended".into(),
            tool_name: "read".into(),
            args: json!({"path":"newest.rs"}),
        })
        .into(),
    );
    source.publish(&resource, cx);
    draw(&panel, cx);
    assert_eq!(group_key(&panel, cx), group);
    panel.read_with(cx, |p, cx| {
        assert!(p.resource.read(cx).is_expanded(&group.disclosure()));
        assert_eq!(p.transcript.scroller.read(cx).item_count(), 1);
        assert_eq!(
            p.transcript.activity_groups.borrow().headers[&group]
                .scroll
                .item_count(),
            301
        );
        assert_eq!(p.transcript.presentation.borrow().rows.len(), 301);
    });
    cx.update(|window, _| {
        assert!(
            window
                .find("session-activity-latest")
                .label()
                .unwrap()
                .contains("newest.rs")
        )
    });
    click_group(&panel, cx);
    assert_eq!(
        panel.read_with(cx, |p, cx| p.transcript.scroller.read(cx).item_count()),
        1
    );
}

#[gpui_kit::test]
fn action_chains_allow_interleaved_results_but_respect_hidden_records(cx: &mut TestAppContext) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    install_source(
        &mut source,
        &resource,
        vec![
            call("a", json!({})),
            call("b", json!({})),
            result("b", "second result"),
            result("a", "first result"),
            call("c", json!({})),
        ],
        cx,
    );
    activate(&panel, true, cx);
    draw(&panel, cx);
    panel.read_with(cx, |p, cx| {
        assert_eq!(p.transcript.presentation.borrow().rows.len(), 3);
        assert_eq!(p.transcript.activity_groups.borrow().headers.len(), 1);
        assert_eq!(p.transcript.scroller.read(cx).item_count(), 1);
    });
    install_source(
        &mut source,
        &resource,
        vec![
            call("a", json!({})),
            result("a", "first result"),
            thinking(""),
            call("c", json!({})),
        ],
        cx,
    );
    draw(&panel, cx);
    panel.read_with(cx, |p, _| {
        assert_eq!(p.transcript.activity_groups.borrow().headers.len(), 2)
    });
}

#[gpui_kit::test]
fn action_headers_stay_left_aligned_and_contain_long_targets(cx: &mut TestAppContext) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    activate(&panel, true, cx);
    for path in [
        "tiny.rs".to_owned(),
        format!("/Users/texas/{}file.rs", "very-long-directory/".repeat(80)),
    ] {
        install_source(
            &mut source,
            &resource,
            vec![
                message("Visible prose"),
                call("layout", json!({"path":path})),
            ],
            cx,
        );
        apply_pi_event(
            &mut source.resource,
            (PiEvent::ToolStart {
                tool_call_id: "layout".into(),
                tool_name: "read".into(),
                args: json!({"path":path}),
            })
            .into(),
        );
        source.publish(&resource, cx);
        for appearance in [
            crate::theme::AppearancePreference::Light,
            crate::theme::AppearancePreference::Dark,
        ] {
            theme(appearance, cx);
            for width in [360., 600., 1200.] {
                cx.simulate_resize(gpui_kit::size(gpui_kit::px(width * 2.), gpui_kit::px(900.)));
                draw(&panel, cx);
                cx.update(|window, _| {
                    let column = window.find("session-reading-column-1").bounds();
                    let text = window.find("session-activity-latest").bounds();
                    let expected = column.left()
                        + crate::panel::layout::TEXT_INSET
                        + crate::panel::information::SEMANTIC_ICON_SLOT
                        + crate::theme::spacing::SM;
                    assert!(
                        (text.left() - expected).abs() < gpui_kit::px(1.),
                        "header must align left: {text:?}, {column:?}"
                    );
                    assert!(
                        text.right()
                            <= column.right() - crate::panel::information::BODY_INSET
                                + gpui_kit::px(1.),
                        "long target escaped the reading column"
                    );
                    assert!(
                        window
                            .find("session-activity-latest")
                            .label()
                            .unwrap()
                            .contains(&path)
                    );
                });
            }
        }
    }
}

#[gpui_kit::test]
fn action_chain_and_tool_detail_have_independent_bounded_scroll_regions(cx: &mut TestAppContext) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    let original = "complete output with tabs\tand whitespace  \n".repeat(200);
    let mut items = vec![
        call("long", json!({"path":"large.txt"})),
        result("long", &original),
    ];
    items.extend((0..30).map(|i| {
        call(
            &format!("extra-{i}"),
            json!({"path":format!("extra-{i}.rs")}),
        )
    }));
    install_source(&mut source, &resource, items, cx);
    activate(&panel, true, cx);
    draw(&panel, cx);
    click_group(&panel, cx);
    let group = group_key(&panel, cx);
    let chain = cx.update(|window, _| {
        window
            .find(format!("{}-chain-viewport", group.disclosure()))
            .bounds()
    });
    let (chain_limit, detail_limit) = cx.update(|window, _| {
        let height = window.viewport_size().height;
        (
            crate::panel::information::CHAIN_MAX_HEIGHT.min(height * 0.70),
            crate::panel::information::DETAIL_MAX_HEIGHT.min(height * 0.60),
        )
    });
    assert!(
        chain.size.height > gpui_kit::px(320.),
        "approved expanded group must be larger"
    );
    assert!(chain.size.height <= chain_limit);
    let outer = panel.read_with(cx, |p, cx| {
        p.transcript.scroller.read(cx).logical_scroll_top()
    });
    let before = panel.read_with(cx, |p, _| {
        p.transcript.activity_groups.borrow().headers[&group]
            .scroll
            .logical_scroll_top()
    });
    cx.simulate_event(gpui_kit::ScrollEvent {
        position: chain.center(),
        delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(
            gpui_kit::px(0.),
            gpui_kit::px(-100.),
        )),
        ..Default::default()
    });
    draw(&panel, cx);
    let after = panel.read_with(cx, |p, _| {
        p.transcript.activity_groups.borrow().headers[&group]
            .scroll
            .logical_scroll_top()
    });
    assert_ne!(
        position(after),
        position(before),
        "wheel inside chain must scroll its own list"
    );
    assert_eq!(
        position(panel.read_with(cx, |p, cx| {
            p.transcript.scroller.read(cx).logical_scroll_top()
        })),
        position(outer)
    );
    panel.update(cx, |p, cx| {
        p.transcript.activity_groups.borrow().headers[&group]
            .scroll
            .scroll_to(gpui_kit::ListOffset {
                item_ix: 0,
                offset_in_item: gpui_kit::px(0.),
            });
        cx.notify();
    });
    draw(&panel, cx);
    let child = key(&panel, 0, 0, cx);
    cx.update(|window, cx| window.click(format!("{child}-header"), cx));
    draw(&panel, cx);
    let detail = cx.update(|window, _| window.find(format!("{child}-detail-viewport")).bounds());
    assert!(
        detail.size.height > gpui_kit::px(240.),
        "approved expanded output must be larger"
    );
    assert!(detail.size.height <= detail_limit);
    let inner_before = panel.read_with(cx, |p, _| {
        p.transcript.activity_groups.borrow().headers[&group]
            .scroll
            .logical_scroll_top()
    });
    let tool_before = panel.read_with(cx, |p, _| {
        p.transcript.detail_scrolls.borrow()[&p.transcript.presentation.borrow().rows[0].key]
            .offset()
    });
    cx.simulate_event(gpui_kit::ScrollEvent {
        position: detail.center(),
        delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(
            gpui_kit::px(0.),
            gpui_kit::px(-100.),
        )),
        ..Default::default()
    });
    draw(&panel, cx);
    let tool_after = panel.read_with(cx, |p, _| {
        p.transcript.detail_scrolls.borrow()[&p.transcript.presentation.borrow().rows[0].key]
            .offset()
    });
    assert_ne!(
        tool_after, tool_before,
        "wheel inside output must scroll its own detail"
    );
    assert_eq!(
        position(panel.read_with(cx, |p, _| {
            p.transcript.activity_groups.borrow().headers[&group]
                .scroll
                .logical_scroll_top()
        })),
        position(inner_before)
    );
    assert_eq!(
        position(panel.read_with(cx, |p, cx| {
            p.transcript.scroller.read(cx).logical_scroll_top()
        })),
        position(outer)
    );
    let document = prepared_output(&panel, 0, cx);
    assert_eq!(document.source().as_ref(), original);
    click_group(&panel, cx);
    click_group(&panel, cx);
    assert_eq!(
        panel.read_with(cx, |p, _| p.transcript.detail_scrolls.borrow()
            [&p.transcript.presentation.borrow().rows[0].key]
            .offset()),
        tool_after,
        "collapsing the chain must retain the tool's reading position"
    );
    panel.update(cx, |p, cx| {
        p.transcript.activity_groups.borrow().headers[&group]
            .scroll
            .scroll_to(gpui_kit::ListOffset {
                item_ix: 15,
                offset_in_item: gpui_kit::px(4.),
            });
        cx.notify();
    });
    draw(&panel, cx);
    let preserved = panel.read_with(cx, |p, _| {
        p.transcript.activity_groups.borrow().headers[&group]
            .scroll
            .logical_scroll_top()
    });
    let mut items = source.resource.conversation_mut().timeline.clone();
    items.push(call("arriving", json!({"path":"new.rs"})));
    install_source(&mut source, &resource, items, cx);
    draw(&panel, cx);
    assert_eq!(
        position(panel.read_with(cx, |p, _| {
            p.transcript.activity_groups.borrow().headers[&group]
                .scroll
                .logical_scroll_top()
        })),
        position(preserved),
        "an appended action must preserve the inner list's reading position"
    );
    // Height-only resize must rebuild captured limits and invalidate nested and
    // outer list measurements without resetting canonical group/disclosure IDs.
    for height in [640., 1200.] {
        cx.simulate_resize(gpui_kit::size(gpui_kit::px(1200.), gpui_kit::px(height)));
        draw(&panel, cx);
        panel.update(cx, |panel, cx| {
            panel.transcript.activity_groups.borrow().headers[&group]
                .scroll
                .scroll_to(gpui_kit::ListOffset {
                    item_ix: 0,
                    offset_in_item: gpui_kit::px(0.),
                });
            cx.notify();
        });
        draw(&panel, cx);
        cx.update(|window, _| {
            let chain = window
                .find(format!("{}-chain-viewport", group.disclosure()))
                .bounds();
            let detail = window.find(format!("{child}-detail-viewport")).bounds();
            assert!(
                chain.size.height
                    <= crate::panel::information::CHAIN_MAX_HEIGHT
                        .min(window.viewport_size().height * 0.70)
            );
            assert!(
                detail.size.height
                    <= crate::panel::information::DETAIL_MAX_HEIGHT
                        .min(window.viewport_size().height * 0.60)
            );
        });
        assert!(expanded(&panel, 0, 0, cx));
        assert_eq!(group_key(&panel, cx), group);
    }
}

#[gpui_kit::test]
fn guardian_review_has_localized_action_summary_and_original_tool_details(cx: &mut TestAppContext) {
    use crate::domain::{
        ActivityState,
        session::tool::{ToolCategory, ToolPresentation},
    };
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    activate(&panel, true, cx);
    for (locale, active, settled, statuses) in [
        (
            crate::domain::settings::locale::SupportedLocale::EnUs,
            "Reviewing actions",
            "file reads, action reviews",
            ["running", "done", "failed"],
        ),
        (
            crate::domain::settings::locale::SupportedLocale::ZhCn,
            "正在审查操作",
            "读取文件、操作审查",
            ["运行中", "已完成", "失败"],
        ),
    ] {
        panel.update_in(cx, |panel, window, cx| panel.set_locale(locale, window, cx));
        for (state, status) in [
            ActivityState::Running,
            ActivityState::Succeeded,
            ActivityState::Failed,
        ]
        .into_iter()
        .zip(statuses)
        {
            let mut facts = ToolPresentation::default();
            facts.category = ToolCategory::Review;
            facts.state = Some(state);
            let mut review = NormalizedMessage::new(
                MessageRole::Assistant,
                vec![ContentBlock::ToolCall {
                    id: "guardian_assessment:review-1".into(),
                    name: "GuardianReview".into(),
                    arguments: json!({"reviewId":"review-1","action":{"type":"command"}}),
                    argument_buffer: String::new(),
                }],
                json!({}),
            );
            review
                .tool_presentations
                .insert("guardian_assessment:review-1".into(), facts.clone());
            let mut output = NormalizedMessage::new(
                MessageRole::ToolResult,
                vec![ContentBlock::Text("Assessment details".into())],
                json!({}),
            );
            output.tool_call_id = Some("guardian_assessment:review-1".into());
            output.tool_name = Some("GuardianReview".into());
            output.state = Some(state);
            output.is_error = state == ActivityState::Failed;
            output.result_presentation = Some(facts);
            let mut items = normalize_items(vec![
                call("read", json!({"path":"source.rs"})),
                result("read", "source"),
            ]);
            // ACP has already supplied normalized facts. The Pi fixture helper
            // would deliberately replace them with Pi's own classification.
            items.extend([TimelineItem::Message(review), TimelineItem::Message(output)]);
            source.resource.conversation_mut().timeline = items;
            source.publish(&resource, cx);
            cx.run_until_parked();
            draw(&panel, cx);
            let group = group_key(&panel, cx);
            panel.read_with(cx, |panel, _| {
                let groups = panel.transcript.activity_groups.borrow();
                assert_eq!(
                    groups.headers.len(),
                    1,
                    "review does not introduce a new group boundary"
                );
                assert_eq!(
                    groups.headers[&group].children.len(),
                    2,
                    "each call/result remains one operation"
                );
            });
            cx.update(|window, _| {
                assert_eq!(
                    window.find("session-activity-summary").label(),
                    Some(if state == ActivityState::Running {
                        active
                    } else {
                        settled
                    })
                )
            });
            click_group(&panel, cx);
            reveal_child(&panel, 2, 0, cx);
            let review = key(&panel, 2, 0, cx);
            cx.update(|window, _| {
                assert_eq!(
                    window
                        .within(review.clone())
                        .find("session-detail-action-label")
                        .label(),
                    Some("GuardianReview")
                );
                assert_eq!(
                    window.within(review).find("session-detail-state").label(),
                    Some(status)
                );
            });
            click(&panel, 2, 0, cx);
            draw(&panel, cx);
            let review = key(&panel, 2, 0, cx);
            cx.update(|window, _| {
                assert_eq!(
                    window
                        .within(format!("{review}-Output"))
                        .find("session-detail-expanded-content")
                        .label(),
                    Some("Assessment details"),
                )
            });
            click(&panel, 2, 0, cx);
            click_group(&panel, cx);
        }
    }
}

#[gpui_kit::test]
fn action_summary_ranks_operations_and_hides_settled_details(cx: &mut TestAppContext) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    let command = TimelineItem::Message(NormalizedMessage::new(
        MessageRole::Assistant,
        vec![ContentBlock::ToolCall {
            id: "command".into(),
            name: "functions.bash".into(),
            arguments: json!({"command":"pwd"}),
            argument_buffer: String::new(),
        }],
        json!({"role":"assistant"}),
    ));
    let mut command_result = result("command", "/workspace");
    if let TimelineItem::Message(message) = &mut command_result {
        message.tool_name = Some("functions.bash".into());
    }
    install_source(
        &mut source,
        &resource,
        vec![
            call("one", json!({"path":"one.rs"})),
            result("one", "first"),
            call("two", json!({"path":"two.rs"})),
            result("two", "second"),
            command,
            command_result,
        ],
        cx,
    );
    activate(&panel, true, cx);
    draw(&panel, cx);
    cx.update(|window, _| {
        assert_eq!(
            window.find("session-activity-summary").label(),
            Some("file reads, commands")
        );
        assert_eq!(
            window.find("session-activity-latest").label(),
            Some("file reads, commands")
        );
        assert!(window.try_find("session-activity-target").is_none());
        assert_eq!(
            window.find("session-activity-count").label(),
            Some("3 operations")
        );
        assert_eq!(
            window.find("session-activity-group").label(),
            Some("Expand action chain: file reads, commands · 3 operations")
        );
    });
    panel.update_in(cx, |p, window, cx| {
        p.set_locale(
            crate::domain::settings::locale::SupportedLocale::ZhCn,
            window,
            cx,
        )
    });
    draw(&panel, cx);
    cx.update(|window, _| {
        assert_eq!(
            window.find("session-activity-summary").label(),
            Some("读取文件、运行命令")
        );
        assert_eq!(
            window.find("session-activity-count").label(),
            Some("3 个操作")
        );
    });
    source
        .resource
        .conversation_mut()
        .timeline
        .push(thinking("Choose the next step."));
    source.publish(&resource, cx);
    draw(&panel, cx);
    cx.update(|window, _| {
        assert_eq!(
            window.find("session-activity-summary").label(),
            Some("读取文件、运行命令、思考等操作")
        );
        assert_eq!(
            window.find("session-activity-count").label(),
            Some("4 个操作")
        );
    });
}

#[gpui_kit::test]
fn splitting_an_action_chain_transfers_its_scroll_state_only_to_the_readers_chain(
    cx: &mut TestAppContext,
) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    install_source(
        &mut source,
        &resource,
        vec![
            call("one", json!({})),
            result("one", "one"),
            call("two", json!({})),
            result("two", "two"),
            message("prose boundary"),
        ],
        cx,
    );
    activate(&panel, true, cx);
    draw(&panel, cx);
    let canonical = panel.read_with(cx, |p, _| p.transcript.presentation.borrow().rows.clone());
    assert_eq!(canonical.len(), 3);
    let mut groups = crate::panel::groups::ActivityGroups::default();
    groups.rebuild(&canonical, |_| true);
    let original = groups.headers.values().next().unwrap();
    original.scroll.scroll_to(gpui_kit::ListOffset {
        item_ix: 1,
        offset_in_item: gpui_kit::px(5.),
    });
    groups.rebuild(
        &[
            canonical[0].clone(),
            canonical[2].clone(),
            canonical[1].clone(),
        ],
        |_| true,
    );
    assert_eq!(groups.headers.len(), 2);
    for group in groups.headers.values() {
        assert_eq!(
            group.scroll.item_count(),
            group.children.len(),
            "split groups must own independent lists"
        );
        let offset = group.scroll.logical_scroll_top();
        assert_eq!(offset.item_ix, 0);
        if group.children[0].key == canonical[1].key {
            assert_eq!(offset.offset_in_item, gpui_kit::px(5.));
        } else {
            assert_eq!(offset.offset_in_item, gpui_kit::px(0.));
        }
    }
}

#[gpui_kit::test]
fn inner_wheel_releases_deferred_pair_without_moving_the_outer_reader(cx: &mut TestAppContext) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    let mut items = vec![
        call("arriving-result", json!({"path":"file.rs"})),
        thinking("before result"),
    ];
    items.extend((0..30).map(|i| {
        call(
            &format!("other-{i}"),
            json!({"path":format!("other-{i}.rs")}),
        )
    }));
    items.extend((0..60).map(|i| message(&format!("after chain {i}"))));
    install_source(&mut source, &resource, items, cx);
    activate(&panel, true, cx);
    draw(&panel, cx);
    panel.update(cx, |p, cx| {
        p.transcript
            .scroller
            .update(cx, |s, cx| s.scroll_to_item(0, cx));
    });
    draw(&panel, cx);
    click_group(&panel, cx);
    source.resource.conversation_mut().timeline[1] = result("arriving-result", "complete result");
    source.publish(&resource, cx);
    draw(&panel, cx);
    assert!(panel.read_with(cx, |p, _| p.transcript.presentation.borrow().pending));
    assert_ne!(key(&panel, 0, 0, cx), key(&panel, 1, 0, cx));
    let (outer, epoch) = panel.read_with(cx, |p, cx| {
        (
            p.transcript.scroller.read(cx).logical_scroll_top(),
            p.transcript.scroller.read(cx).navigation(),
        )
    });
    let group = group_key(&panel, cx);
    let bounds = cx.update(|window, _| {
        window
            .find(format!("{}-chain-viewport", group.disclosure()))
            .bounds()
    });
    cx.simulate_event(gpui_kit::ScrollEvent {
        position: bounds.center(),
        delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(
            gpui_kit::px(0.),
            gpui_kit::px(-240.),
        )),
        ..Default::default()
    });
    for _ in 0..4 {
        draw(&panel, cx);
        cx.update(|window, cx| window.simulate_next_frame(cx));
    }
    assert!(!panel.read_with(cx, |p, _| p.transcript.presentation.borrow().pending));
    assert_eq!(key(&panel, 0, 0, cx), key(&panel, 1, 0, cx));
    panel.read_with(cx, |p, cx| {
        assert!(p.transcript.scroller.read(cx).navigation() > epoch);
        assert_eq!(
            position(p.transcript.scroller.read(cx).logical_scroll_top()),
            position(outer)
        );
        assert!(p.transcript.restore_request.is_none());
    });
}

#[gpui_kit::test]
fn execution_code_summary_expands_independently_and_retains_source(cx: &mut TestAppContext) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    let code = "```js\nconst runtime = await runs.run({ task: 'build' });\n```\n";
    let invoke = TimelineItem::Message(NormalizedMessage::new(
        MessageRole::Assistant,
        vec![
            ContentBlock::Text(code.into()),
            ContentBlock::ToolCall {
                id: "workflow".into(),
                name: "subagent".into(),
                arguments: json!({"workflow":true,"code":"const runtime = await runs.run({ task: 'build' });"}),
                argument_buffer: String::new(),
            },
        ],
        json!({}),
    ));
    install_source(
        &mut source,
        &resource,
        vec![thinking("Inspecting build targets"), invoke],
        cx,
    );
    activate(&panel, true, cx);
    draw(&panel, cx);
    assert_eq!(
        panel.read_with(cx, |p, _| p
            .transcript
            .activity_groups
            .borrow()
            .headers
            .len()),
        1
    );
    cx.update(|window, _| assert!(window.try_find("session-code-detail-content").is_none()));
    click_group(&panel, cx);
    assert!(!expanded(&panel, 1, 0, cx));
    assert!(!expanded(&panel, 1, 1, cx));
    click(&panel, 1, 0, cx);
    draw(&panel, cx);
    assert!(expanded(&panel, 1, 0, cx));
    assert!(!expanded(&panel, 1, 1, cx));
    cx.update(|window, _| assert!(window.try_find("session-code-detail-content").is_some()));
    let code_key = key(&panel, 1, 0, cx);
    apply_pi_event(&mut source.resource, (PiEvent::ToolStart {
        tool_call_id: "workflow".into(),
        tool_name: "subagent".into(),
        args: json!({"workflow":true,"code":"const runtime = await runs.run({ task: 'build' });"}),
    }).into());
    source.publish(&resource, cx);
    draw(&panel, cx);
    assert_eq!(key(&panel, 1, 0, cx), code_key);
    assert!(expanded(&panel, 1, 0, cx));
    click_group(&panel, cx);
    click_group(&panel, cx);
    assert!(expanded(&panel, 1, 0, cx));
    click(&panel, 1, 0, cx);
    draw(&panel, cx);
    assert!(!expanded(&panel, 1, 0, cx));
    assert!(!expanded(&panel, 1, 1, cx));
    let mut output = result("workflow", "original execution output\n\tcomplete bytes\n");
    if let TimelineItem::Message(message) = &mut output {
        message.tool_name = Some("subagent".into());
        octarium_pi::tools::annotate(message);
    }
    source.resource.conversation_mut().timeline.push(output);
    source.publish(&resource, cx);
    draw(&panel, cx);
    click(&panel, 1, 1, cx);
    draw(&panel, cx);
    assert!(expanded(&panel, 1, 1, cx));
    assert!(!expanded(&panel, 1, 0, cx));
    click(&panel, 1, 0, cx);
    draw(&panel, cx);
    assert!(expanded(&panel, 1, 0, cx));
    assert!(expanded(&panel, 1, 1, cx));
}

#[gpui_kit::test]
fn streaming_code_preview_uses_code_group_and_disclosure(cx: &mut TestAppContext) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    install_source(&mut source, &resource, vec![], cx);
    activate(&panel, true, cx);
    apply_pi_event(
        &mut source.resource,
        (PiEvent::MessageStart {
            message: NormalizedMessage::new(MessageRole::Assistant, vec![], json!({})),
        })
        .into(),
    );
    apply_pi_event(
        &mut source.resource,
        (PiEvent::MessageUpdate {
            delta: crate::domain::session::message::MessageDelta::Thinking {
                index: 0,
                delta: "Inspecting the workflow".into(),
            },
        })
        .into(),
    );
    apply_pi_event(
        &mut source.resource,
        (PiEvent::MessageUpdate {
            delta: crate::domain::session::message::MessageDelta::Text {
                index: 1,
                delta: "```js\nconst result = await run();".into(),
            },
        })
        .into(),
    );
    source.resource.conversation_mut().streaming_hidden = true;
    source.publish(&resource, cx);
    draw(&panel, cx);
    panel.read_with(cx, |panel, _| {
        assert!(panel.transcript.activity_groups.borrow().headers.is_empty());
        // The independent work-clock footer is not hidden message content.
        // Every stream/body row must still be absent.
        assert!(
            panel
                .transcript
                .presentation
                .borrow()
                .rows
                .iter()
                .all(|row| {
                    matches!(
                        row.body,
                        crate::panel::presentation::DisplayBody::LiveWorkTimer
                    ) && row.sources.is_empty()
                })
        );
    });
    source.resource.conversation_mut().streaming_hidden = false;
    source.publish(&resource, cx);
    draw(&panel, cx);
    let preview_key = panel.read_with(cx, |panel, _| {
        let groups = panel.transcript.activity_groups.borrow();
        assert_eq!(groups.headers.len(), 1);
        let group = groups.headers.values().next().unwrap();
        assert_eq!(group.children.len(), 2);
        let crate::panel::presentation::DisplayBody::Information(thought) = &group.children[0].body
        else {
            panic!("expected thinking")
        };
        assert_eq!(
            thought.kind,
            crate::panel::presentation::InformationKind::Thinking
        );
        assert_eq!(thought.state, Some(crate::domain::ActivityState::Running));
        let row = &group.children[1];
        let crate::panel::presentation::DisplayBody::Information(info) = &row.body else {
            panic!("expected preview")
        };
        assert_eq!(
            info.kind,
            crate::panel::presentation::InformationKind::CodePreview
        );
        assert_eq!(info.state, Some(crate::domain::ActivityState::Running));
        row.key
    });
    click_group(&panel, cx);
    let bounds = cx.update(|window, _| {
        window
            .find(format!("{}-header", preview_key.disclosure()))
            .bounds()
    });
    cx.simulate_click(bounds.center(), gpui_kit::Modifiers::default());
    draw(&panel, cx);
    cx.update(|window, _| assert!(window.try_find("session-code-detail-content").is_some()));
    let thought_key = panel.read_with(cx, |panel, _| {
        panel
            .transcript
            .activity_groups
            .borrow()
            .headers
            .values()
            .next()
            .unwrap()
            .children[0]
            .key
    });
    let bounds = cx.update(|window, _| {
        window
            .find(format!("{}-header", thought_key.disclosure()))
            .bounds()
    });
    cx.simulate_click(bounds.center(), gpui_kit::Modifiers::default());
    draw(&panel, cx);
    cx.update(|window, _| {
        assert!(window.try_find("session-thinking-detail-content").is_some());
        assert!(window.try_find("session-code-detail-content").is_some());
    });

    apply_pi_event(
        &mut source.resource,
        (PiEvent::MessageUpdate {
            delta: crate::domain::session::message::MessageDelta::TextEnd {
                index: 1,
                content: "```js\nconst result = await run();\n```\n".into(),
            },
        })
        .into(),
    );
    apply_pi_event(
        &mut source.resource,
        (PiEvent::MessageUpdate {
            delta: crate::domain::session::message::MessageDelta::ToolEnd {
                index: 2,
                block: ContentBlock::ToolCall {
                    id: "workflow".into(),
                    name: "subagent".into(),
                    arguments: json!({"workflow":true,"code":"const result = await run();"}),
                    argument_buffer: String::new(),
                },
            },
        })
        .into(),
    );
    source.publish(&resource, cx);
    draw(&panel, cx);

    apply_pi_event(
        &mut source.resource,
        (PiEvent::MessageEnd {
            message: NormalizedMessage::new(
                MessageRole::Assistant,
                vec![
                    ContentBlock::Thinking("Inspecting the workflow".into()),
                    ContentBlock::Text("```js\nconst result = await run();\n```\n".into()),
                    ContentBlock::ToolCall {
                        id: "workflow".into(),
                        name: "subagent".into(),
                        arguments: json!({"workflow":true,"code":"const result = await run();"}),
                        argument_buffer: String::new(),
                    },
                ],
                json!({}),
            ),
        })
        .into(),
    );
    apply_pi_event(&mut source.resource, (PiEvent::AgentSettled).into());
    source.publish(&resource, cx);
    draw(&panel, cx);
    panel.read_with(cx, |panel, _| {
        let groups = panel.transcript.activity_groups.borrow();
        assert_eq!(groups.headers.len(), 1);
        let children = &groups.headers.values().next().unwrap().children;
        assert_eq!(children.len(), 3);
        for (row, kind) in children.iter().zip([
            crate::panel::presentation::InformationKind::Thinking,
            crate::panel::presentation::InformationKind::ExecutionCode,
            crate::panel::presentation::InformationKind::Tool,
        ]) {
            let crate::panel::presentation::DisplayBody::Information(info) = &row.body else {
                panic!("expected completed activity")
            };
            assert_eq!(info.kind, kind);
        }
        assert!(
            children
                .iter()
                .flat_map(|row| &row.sources)
                .all(|source| source.timeline_index.is_some())
        );
    });
    if !expanded(&panel, 0, 0, cx) {
        click(&panel, 0, 0, cx);
        draw(&panel, cx);
    }
    if !expanded(&panel, 0, 1, cx) {
        click(&panel, 0, 1, cx);
        draw(&panel, cx);
    }
    assert!(expanded(&panel, 0, 0, cx));
    assert!(expanded(&panel, 0, 1, cx));
    click(&panel, 0, 0, cx);
    draw(&panel, cx);
    assert!(!expanded(&panel, 0, 0, cx));
    assert!(expanded(&panel, 0, 1, cx));
}

#[gpui_kit::test]
fn thinking_groups_keep_prose_and_empty_thinking_boundaries_with_code(cx: &mut TestAppContext) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    install_source(
        &mut source,
        &resource,
        vec![
            thinking("Before the answer"),
            message("The answer stays outside the activity groups."),
            thinking("After the answer"),
            thinking(" \n\t"),
            message("```js\nawait run();\n```\n"),
            TimelineItem::Message(NormalizedMessage::new(
                MessageRole::Assistant,
                vec![ContentBlock::ToolCall {
                    id: "workflow".into(),
                    name: "subagent".into(),
                    arguments: json!({"workflow":true,"code":"await run();"}),
                    argument_buffer: String::new(),
                }],
                json!({}),
            )),
        ],
        cx,
    );
    activate(&panel, true, cx);
    draw(&panel, cx);
    panel.read_with(cx, |panel, _| {
        let groups = panel.transcript.activity_groups.borrow();
        assert_eq!(groups.headers.len(), 3);
        assert_eq!(groups.rows.len(), 4);
        assert!(groups.parent(0).is_some());
        assert!(
            groups.parent(1).is_none(),
            "assistant prose must stay outside groups"
        );
        assert!(groups.parent(2).is_some());
        assert!(groups.parent(3).is_some());
        assert_ne!(groups.parent(0), groups.parent(2));
        assert_ne!(
            groups.parent(2),
            groups.parent(3),
            "empty thinking retains its hidden boundary"
        );
        assert_eq!(groups.headers[&groups.parent(0).unwrap()].children.len(), 1);
        assert_eq!(groups.headers[&groups.parent(2).unwrap()].children.len(), 1);
        assert_eq!(groups.headers[&groups.parent(3).unwrap()].children.len(), 2);
    });
}
