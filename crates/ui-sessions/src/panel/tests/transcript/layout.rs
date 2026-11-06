//! Transcript layout: reading column, row composition, bubbles and boundaries.
use super::*;

#[gpui_kit::test]
fn inactive_panel_suspends_row_projection_but_keeps_model_state(cx: &mut TestAppContext) {
    let (mut presentation_source, resource, panel, cx) = setup_source(cx, 4);
    assert!(paint(&panel, cx).is_empty());
    presentation_source.resource.attach_runtime(1).unwrap();
    for event in [PiEvent::AgentStart, PiEvent::AgentSettled] {
        let session_id = presentation_source.resource.session_id().clone();
        assert_eq!(
            presentation_source.resource.route_runtime_event(
                (RuntimeEvent {
                    observation: octarium_agent_protocol::AgentObservation::synthetic(),
                    session_id,
                    generation: 1,
                    kind: RuntimeEventKind::Record(crate::pi::protocol::DecodedRecord::Event(
                        Box::new(event)
                    ))
                })
                .into()
            ),
            RoutedEvent::Applied
        );
    }
    presentation_source.publish(&resource, cx);
    cx.run_until_parked();
    assert!(paint(&panel, cx).is_empty());
    assert_eq!(
        resource.read_with(cx, |r, _| r.runtime_state().clone()),
        RuntimeState::Idle
    );
    assert_eq!(
        panel.read_with(cx, |p, cx| p.tab_name(cx)),
        Some("Probe session •".into())
    );
    activate(&panel, true, cx);
    assert!(paint(&panel, cx).len() >= 4);
    assert_eq!(
        panel.read_with(cx, |p, cx| p.tab_name(cx)),
        Some("Probe session".into())
    );
}

#[gpui_kit::test]
fn long_transcripts_paint_only_the_rows_the_viewport_needs(cx: &mut TestAppContext) {
    let (mut source, r, p, cx) = setup_source(cx, 2_000);
    activate(&p, true, cx);
    draw(&p, cx);
    let rows = paint(&p, cx);
    assert!(rows.len() < 200);
    assert!(rows.contains(&1999));
    assert!(!rows.contains(&0));
    assert!(p.read_with(cx, |p, cx| {
        p.transcript.scroller.read(cx).is_following_tail()
    }));
    source
        .resource
        .conversation_mut()
        .timeline
        .push(message("appended"));
    source.publish(&r, cx);
    let rows = paint(&p, cx);
    assert!(rows.len() < 200);
    assert!(rows.contains(&2000));
    assert_eq!(
        p.read_with(cx, |p, cx| p.transcript.scroller.read(cx).item_count()),
        2001
    );
}

#[gpui_kit::test]
fn expansion_state_lives_in_the_resource_and_outlives_row_reprojection(cx: &mut TestAppContext) {
    let (mut source, r, p, cx) = setup_source(cx, 0);
    install_source(
        &mut source,
        &r,
        vec![call(
            "retained-disclosure",
            json!({"payload":"a".repeat(400)}),
        )],
        cx,
    );
    activate(&p, true, cx);
    draw(&p, cx);
    click(&p, 0, 0, cx);
    assert!(expanded(&p, 0, 0, cx));
    let before = key(&p, 0, 0, cx);
    activate(&p, false, cx);
    activate(&p, true, cx);
    draw(&p, cx);
    assert_eq!(key(&p, 0, 0, cx), before);
    assert!(expanded(&p, 0, 0, cx));
    click(&p, 0, 0, cx);
    assert!(!expanded(&p, 0, 0, cx));
}

#[gpui_kit::test]
fn expansion_click_remains_available_in_bounded_reading_column(cx: &mut TestAppContext) {
    let (mut source, r, p, cx) = setup_source(cx, 0);
    install_source(
        &mut source,
        &r,
        vec![call(
            "column-disclosure",
            json!({"payload":"detail ".repeat(80)}),
        )],
        cx,
    );
    activate(&p, true, cx);
    for width in [400., 1200.] {
        cx.simulate_resize(gpui_kit::size(
            gpui_kit::px(width * 2.),
            gpui_kit::px(1600.),
        ));
        draw(&p, cx);
        click(&p, 0, 0, cx);
        assert!(expanded(&p, 0, 0, cx));
        click(&p, 0, 0, cx);
        assert!(!expanded(&p, 0, 0, cx));
    }
}

#[gpui_kit::test]
fn user_bubble_has_tonal_surface_but_no_leading_icon(cx: &mut TestAppContext) {
    let (mut source, r, p, cx) = setup_source(cx, 0);
    install_source(
        &mut source,
        &r,
        vec![TimelineItem::Message(NormalizedMessage::new(
            MessageRole::User,
            vec![ContentBlock::Text("question".into())],
            json!({"role":"user"}),
        ))],
        cx,
    );
    activate(&p, true, cx);
    draw(&p, cx);
    cx.update(|w, _| {
        assert!(w.try_find("session-user-bubble").is_some());
        assert!(w.try_find("session-row-leading-icon").is_none());
    });
    let locale = p.read_with(cx, |p, _| p.locale.clone());
    cx.update(|_, cx| {
        let tokens = crate::theme::MaterialTokens::current(cx);
        let user = NormalizedMessage::new(
            MessageRole::User,
            vec![ContentBlock::Text("question".into())],
            serde_json::Value::Null,
        );
        let mut root = super::super::super::rows::message_row(
            &user,
            false,
            false,
            &tokens,
            &locale,
            cx.theme().mono_font_family.clone(),
        )
        .1;
        assert!(root.style().background.is_none());
    });
}

#[gpui_kit::test]
fn assistant_prose_and_tool_result_keep_accessible_role_labels(cx: &mut TestAppContext) {
    let (mut source, r, p, cx) = setup_source(cx, 0);
    install_source(
        &mut source,
        &r,
        vec![message("answer"), result("missing", "read output")],
        cx,
    );
    activate(&p, true, cx);
    draw(&p, cx);
    cx.update(|w, _| {
        assert_eq!(
            w.within("session-row-0")
                .find("session-message-content")
                .label(),
            Some("Pi")
        );
        assert_eq!(
            w.within("session-row-0")
                .find("session-message-prose")
                .label(),
            Some("answer")
        );
        assert!(
            w.within("session-row-0")
                .try_find("session-row-leading-icon")
                .is_none()
        );
        assert!(
            w.within("session-row-1")
                .find("session-tool-detail-content")
                .label()
                .unwrap()
                .starts_with("Tool result")
        );
        assert_eq!(
            w.within("session-row-1")
                .find("session-detail-preview")
                .label(),
            Some("read output")
        );
    });
}

#[gpui_kit::test]
fn user_bubbles_size_align_and_wrap_for_live_and_history_messages(cx: &mut TestAppContext) {
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    install_source(
        &mut presentation_source,
        &r,
        vec![
            message("lead"),
            TimelineItem::Message(NormalizedMessage::new(
                MessageRole::User,
                vec![ContentBlock::Text("Hi".into())],
                json!({"role":"user"}),
            )),
            TimelineItem::HistoryMessage(NormalizedMessage::new(
                MessageRole::User,
                vec![ContentBlock::Text(
                    "A long history message must wrap in a narrow panel. ".repeat(16),
                )],
                json!({"role":"user"}),
            )),
            message("answer"),
        ],
        cx,
    );
    activate(&p, true, cx);
    for appearance in [
        crate::theme::AppearancePreference::Light,
        crate::theme::AppearancePreference::Dark,
    ] {
        theme(appearance, cx);
        // Same pane crosses T=640 in both directions. Real Markdown must
        // remain contained and intrinsic; the production recipe's exact tier
        // sizing is tested with an oversized child in ui-message::rows::tests.
        for (width, expected_narrow) in [
            (1200., false),
            (703., true),
            (705., false),
            (360., true),
            (1200., false),
        ] {
            cx.simulate_resize(gpui_kit::size(
                gpui_kit::px(width * 2.),
                gpui_kit::px(1600.),
            ));
            draw(&p, cx);
            cx.update(|w, _| {
                let column = w.find("session-reading-column-1").bounds();
                let short = w
                    .within("session-row-1")
                    .find("session-user-bubble")
                    .bounds();
                let long = w
                    .within("session-row-2")
                    .find("session-user-bubble")
                    .bounds();
                assert!(short.size.width < column.size.width * 0.5);
                let inset = crate::theme::sizing::STREAM_CONTENT_INSET;
                assert_eq!(short.right(), column.right() - inset);
                assert_eq!(long.right(), column.right() - inset);
                let available = column.size.width - inset * 2.;
                let ratio = if available <= gpui_kit::px(640.) {
                    0.78
                } else {
                    0.74
                };
                assert_eq!(
                    available <= gpui_kit::px(640.),
                    expected_narrow,
                    "pane {width}: T={available:?}"
                );
                assert!(
                    long.size.width <= available * ratio + gpui_kit::px(1.),
                    "pane {width}: bubble {:?}, T {available:?}, ratio {ratio}",
                    long.size.width
                );
                // Verify the actual painted surface and radius, not a source
                // assertion or an accessibility label standing in for pixels.
                let scale = w.scale_factor();
                let painted = w
                    .painted_quads()
                    .into_iter()
                    .find(|quad| {
                        (quad.bounds.origin.x.as_f32() / scale - short.left().as_f32()).abs() < 1.
                            && (quad.bounds.origin.y.as_f32() / scale - short.top().as_f32()).abs()
                                < 1.
                            && (quad.bounds.size.width.as_f32() / scale - short.size.width.as_f32())
                                .abs()
                                < 1.
                            && quad
                                .background
                                .as_solid()
                                .is_some_and(|color| color.a == 1.)
                    })
                    .expect("the question paints one opaque surface");
                assert_eq!(
                    painted.corner_radii.top_left.as_f32() / scale,
                    crate::theme::shape::MESSAGE.as_f32()
                );
                let prose = w
                    .within("session-row-1")
                    .find("session-message-prose")
                    .bounds();
                assert_eq!(
                    prose.left() - short.left(),
                    super::super::super::rows::BUBBLE_PADDING
                );
                assert_eq!(prose.top() - short.top(), crate::theme::spacing::MD);
                assert!(
                    long.left()
                        >= column.left() + crate::theme::sizing::STREAM_CONTENT_INSET
                            - gpui_kit::px(1.)
                );
                assert!(long.size.height > short.size.height);
                assert!(long.size.width > short.size.width);
                assert_eq!(
                    w.within("session-row-1")
                        .find("session-message-content")
                        .label(),
                    Some("You")
                );
                let assistant = w
                    .within("session-row-3")
                    .find("session-message-surface")
                    .bounds();
                let lead = w
                    .within("session-row-0")
                    .find("session-message-surface")
                    .bounds();
                let turn_gap = crate::theme::spacing::LG;
                assert!(short.top() - lead.bottom() >= turn_gap);
                assert!(long.top() - short.bottom() >= turn_gap);
                assert!(assistant.top() - long.bottom() >= turn_gap);
                assert_eq!(
                    assistant.origin.x,
                    column.origin.x + crate::theme::sizing::STREAM_CONTENT_INSET
                );
            });
        }
    }
}

#[gpui_kit::test]
fn transcript_and_input_share_a_centered_bounded_column(cx: &mut TestAppContext) {
    let (_, p, cx) = setup(cx, 2);
    activate(&p, true, cx);
    for appearance in [
        crate::theme::AppearancePreference::Light,
        crate::theme::AppearancePreference::Dark,
    ] {
        theme(appearance, cx);
        // The middle entry puts the pane in the 880..912 px band, where a column
        // capped only by the maximum width used to be wider than a composer frame
        // that is also inset by `composer_spacing`'s `spacing::LG`.
        for width in [1200., 590., 470., 360.] {
            cx.simulate_resize(gpui_kit::size(
                gpui_kit::px(width * 2.),
                gpui_kit::px(1600.),
            ));
            draw(&p, cx);
            cx.update(|w, _| {
                let pane = w.find("session-pane-left").bounds();
                let c = w.find("session-reading-column-1").bounds();
                let input = w.find("session-composer-column").bounds();
                assert!(
                    c.right() <= input.right(),
                    "width {width}: the reading column reaches {:?} past the input container {:?}",
                    c.right(),
                    input.right()
                );
                assert!(c.size.width <= crate::theme::sizing::SESSION_CONTENT_MAX_WIDTH);
                assert_eq!(c.origin.x, input.origin.x);
                assert_eq!(c.size.width, input.size.width);
                assert!(c.origin.x >= pane.origin.x);
                assert!(c.right() <= pane.right());
                assert!(
                    ((c.origin.x - pane.origin.x) - (pane.right() - c.right())).abs()
                        <= gpui_kit::px(2.)
                );
                if width == 1200. {
                    assert_eq!(
                        c.size.width,
                        crate::theme::sizing::SESSION_CONTENT_MAX_WIDTH
                    );
                }
            });
        }
    }
}

#[gpui_kit::test]
fn short_panel_keeps_single_frame_composer_visible_below_shrinking_transcript(
    cx: &mut TestAppContext,
) {
    let (_, p, cx) = setup(cx, 24);
    cx.update(|_, cx| {
        let tokens = crate::theme::MaterialTokens::current(cx);
        let mut outer = super::super::super::composer::composer_spacing();
        let mut inner = super::super::super::composer::composer_input_frame(&tokens);
        let mut default = gpui_kit::div();
        assert!(outer.style().background.is_none());
        assert!(outer.style().border_color.is_none());
        assert_eq!(outer.style().border_widths, default.style().border_widths);
        // Quiet gives the retained editor one opaque inset and a single soft
        // outline; the existing focus treatment recolours that boundary.
        assert_eq!(
            inner.style().background,
            Some(tokens.surface_container.into())
        );
        assert_eq!(inner.style().border_color, Some(tokens.outline_variant));
    });
    activate(&p, true, cx);
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(720.), gpui_kit::px(420.)));
    draw(&p, cx);
    let before = cx.update(|w, _| w.find("session-conversation").bounds().size.height);
    p.update(cx, |p, cx| {
        p.notice = Some(super::super::super::SessionNotice::warning(
            crate::i18n::message::UiText::verbatim(
                "A long warning that wraps across narrow panels. ".repeat(5),
            ),
        ));
        cx.notify();
    });
    draw(&p, cx);
    cx.update(|w, _| {
        let pane = w.find("session-pane-left").bounds();
        let transcript = w.find("session-conversation").bounds();
        let composer = w.find("session-composer-column").bounds();
        assert!(transcript.size.height > gpui_kit::px(0.));
        assert!(transcript.size.height < before);
        assert!(transcript.bottom() <= composer.origin.y);
        assert!(composer.bottom() <= pane.bottom());
    });
}

#[gpui_kit::test]
fn informational_rows_have_inline_content_without_standalone_title_lines(cx: &mut TestAppContext) {
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    let mut items: Vec<_> = [
        octarium_domain::session::message::ExtensionNotificationLevel::Info,
        octarium_domain::session::message::ExtensionNotificationLevel::Warning,
        octarium_domain::session::message::ExtensionNotificationLevel::Error,
        octarium_domain::session::message::ExtensionNotificationLevel::Unknown("custom".into()),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, level)| TimelineItem::Notification {
        message: format!("notice {i}"),
        level,
    })
    .collect();
    items.extend([
        diagnostic("real diagnostic failure", DiagnosticOrigin::Unspecified),
        thinking("a brief thought"),
        TimelineItem::Unknown(crate::domain::UnknownTimelineItem {
            source_entry_id: None,
            label: "custom event".into(),
            raw: json!({"detail":"raw record"}),
            source: crate::domain::TimelineSource::Live,
        }),
        call("a", json!({})),
    ]);
    install_source(&mut presentation_source, &r, items, cx);
    activate(&p, true, cx);
    for appearance in [
        crate::theme::AppearancePreference::Light,
        crate::theme::AppearancePreference::Dark,
    ] {
        theme(appearance, cx);
        draw(&p, cx);
        let mut text_x = None;
        let mut icon_x = None;
        for i in 0..8 {
            // The information chain is virtualized; inspect each row only
            // after revealing it in the bounded child viewport.
            reveal_child(&p, i, 0, cx);
            draw(&p, cx);
            cx.update(|w, _| {
                let row = w.within(format!("session-row-{i}"));
                let text = row.find("session-detail-text-column").bounds().origin.x;
                let icon = row.find("session-row-leading-icon").bounds().origin.x;
                if i == 5 || i == 7 {
                    assert_eq!(icon, icon_x.unwrap());
                    assert_eq!(text, text_x.unwrap());
                    assert!(row.try_find("session-detail-expand-affordance").is_some());
                    assert_ne!(
                        row.find("session-row-leading-icon").visible(),
                        row.find("session-detail-leading-chevron").visible()
                    );
                } else {
                    assert_eq!(*text_x.get_or_insert(text), text);
                    assert_eq!(*icon_x.get_or_insert(icon), icon);
                    assert!(row.try_find("session-detail-expand-affordance").is_none());
                    assert!(row.find("session-detail-expanded-content").visible());
                }
            });
        }
        reveal_child(&p, 4, 0, cx);
        draw(&p, cx);
        cx.update(|w, _| {
            assert!(
                w.within("session-row-4")
                    .find("session-diagnostic-content")
                    .label()
                    .unwrap()
                    .contains("real diagnostic failure")
            );
        });
    }
    assert!(!expanded(&p, 6, 0, cx));
    reveal_child(&p, 6, 0, cx);
    draw(&p, cx);
    cx.update(|w, _| {
        assert!(
            w.within("session-row-6")
                .find("session-detail-expanded-content")
                .label()
                .unwrap()
                .contains("raw record")
        )
    });
}

#[gpui_kit::test]
fn operational_rows_use_the_preview_header_height_and_start_collapsed(cx: &mut TestAppContext) {
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    install_source(
        &mut presentation_source,
        &r,
        vec![
            message("Readable answer.\nSecond line."),
            call("a", json!({"path":"src"})),
            result("missing", "output"),
            diagnostic("diagnostic", DiagnosticOrigin::Unspecified),
        ],
        cx,
    );
    activate(&p, true, cx);
    draw(&p, cx);
    cx.update(|w, _| {
        assert!(w.find("session-row-0").bounds().size.height > gpui_kit::px(0.));
        for i in 1..3 {
            let row = w.within(format!("session-row-{i}"));
            assert_eq!(
                row.find("session-detail-summary").bounds().size.height,
                super::super::super::information::DISCLOSURE_HEADER_HEIGHT
            );
            assert!(row.try_find("session-detail-expanded-content").is_none());
        }
    });
    click(&p, 1, 0, cx);
    assert!(expanded(&p, 1, 0, cx));
}

#[gpui_kit::test]
fn row_roots_and_nested_details_have_no_persistent_card_style(cx: &mut TestAppContext) {
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    install_source(
        &mut presentation_source,
        &r,
        vec![
            thinking("thought"),
            call("a", json!({"path":"file"})),
            result("missing", "output"),
            diagnostic("error", DiagnosticOrigin::Unspecified),
        ],
        cx,
    );
    activate(&p, true, cx);
    draw(&p, cx);
    let locale = p.read_with(cx, |p, _| p.locale.clone());
    let rows = p.read_with(cx, |p, _| p.transcript.presentation.borrow().rows.clone());
    cx.update(|_, cx| {
        let tokens = crate::theme::MaterialTokens::current(cx);
        let mut plain = gpui_kit::div();
        let default = plain.style().clone();
        for row in rows {
            let mut body = super::super::super::information::render(
                &row,
                false,
                super::super::super::information::InformationStyle::new(
                    &tokens,
                    cx.theme().mono_font_family.clone(),
                    &p.read(cx).focus_handle,
                    None,
                ),
                &locale,
                std::rc::Rc::default(),
                super::super::super::information::FrameStamp::new(1, 0, 0),
                |_, _, _| {},
            );
            let style = body.style();
            assert!(style.background.is_none());
            assert!(style.border_color.is_none());
            assert_eq!(style.border_widths, default.border_widths);
            assert_eq!(style.corner_radii, default.corner_radii);
            assert!(style.box_shadow.as_ref().is_none_or(Vec::is_empty));
        }
    });
}

#[gpui_kit::test]
fn tools_and_direct_information_share_icon_and_text_columns(cx: &mut TestAppContext) {
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    activate(&p, true, cx);
    let cases = vec![
        (call("tool-arrow", json!({"path":"/repo/main.rs"})), true),
        (result("unmatched-tool-arrow", "complete tool result"), true),
        (
            TimelineItem::Message(NormalizedMessage::new(
                MessageRole::BashExecution,
                vec![ContentBlock::Text("complete terminal output".into())],
                json!({"role":"bashExecution","command":"cargo check"}),
            )),
            true,
        ),
        (thinking(&"complete thinking detail ".repeat(12)), true),
        (
            TimelineItem::Message(NormalizedMessage::new(
                MessageRole::CompactionSummary,
                vec![ContentBlock::Text(
                    "## Context\n\nComplete compacted context".into(),
                )],
                json!({"role":"compactionSummary", "summary":"## Context\n\nComplete compacted context"}),
            )),
            true,
        ),
        (
            TimelineItem::Notification {
                message: "Auto-compacted context during team run".into(),
                level: octarium_domain::session::message::ExtensionNotificationLevel::Info,
            },
            false,
        ),
        (
            TimelineItem::Notification {
                message: "Auto-compacted context during team run，保留完整信息。".repeat(12),
                level: octarium_domain::session::message::ExtensionNotificationLevel::Info,
            },
            false,
        ),
        (
            TimelineItem::Marker(TimelineMarker {
                id: "marker-without-arrow".into(),
                kind: crate::domain::MarkerKind::ModelChange,
                title: "Model changed".into(),
                detail: Some("openai / gpt-6.1-sol".into()),
                state: None,
                raw: Some(
                    json!({"type":"model_change","provider":"openai","modelId":"gpt-6.1-sol"}),
                ),
                source: crate::domain::TimelineSource::History,
            }),
            false,
        ),
        (
            TimelineItem::Notification {
                message: "complete warning detail ".repeat(12),
                level: octarium_domain::session::message::ExtensionNotificationLevel::Warning,
            },
            false,
        ),
        (
            diagnostic(
                "complete diagnostic detail ".repeat(12),
                DiagnosticOrigin::Unspecified,
            ),
            false,
        ),
        (
            TimelineItem::Unknown(crate::domain::UnknownTimelineItem {
                source_entry_id: None,
                label: "raw event".into(),
                raw: json!({"payload":"complete raw detail"}),
                source: crate::domain::TimelineSource::Live,
            }),
            false,
        ),
    ];
    for (item, tool_arrow) in cases {
        let compact_source = match &item {
            TimelineItem::Message(message) if message.role == MessageRole::CompactionSummary => {
                Some("## Context\n\nComplete compacted context")
            }
            _ => None,
        };
        install_source(&mut presentation_source, &r, vec![item], cx);
        for appearance in [
            crate::theme::AppearancePreference::Light,
            crate::theme::AppearancePreference::Dark,
        ] {
            theme(appearance, cx);
            for width in [400., 1200.] {
                cx.simulate_resize(gpui_kit::size(
                    gpui_kit::px(width * 2.),
                    gpui_kit::px(1600.),
                ));
                draw(&p, cx);
                let id = key(&p, 0, 0, cx);
                let header = cx.update(|window, _| {
                    let row_bounds = window.find(id.clone()).bounds();
                    let row = window.within(id.clone());
                    let icon = row.find("session-row-leading-icon");
                    let column = row.find("session-detail-text-column");
                    let slot = row.try_find("session-detail-expand-affordance");
                    let icon_width = super::super::super::information::SEMANTIC_ICON_SLOT;
                    assert_eq!(icon.bounds().size.width, icon_width);
                    let glyph = row.find("session-row-semantic-glyph");
                    assert_eq!(
                        glyph.bounds().size.width,
                        super::super::super::information::SEMANTIC_ICON_SIZE
                    );
                    assert_eq!(glyph.bounds().center().x, icon.bounds().center().x);
                    assert_eq!(
                        icon.bounds().origin.x,
                        row_bounds.origin.x + crate::theme::sizing::STREAM_CONTENT_INSET
                    );
                    assert_eq!(
                        column.bounds().origin.x,
                        icon.bounds().origin.x + icon_width + crate::theme::spacing::SM
                    );
                    if tool_arrow {
                        let slot = slot.expect("a disclosure row shares the icon slot");
                        assert_eq!(slot.bounds(), icon.bounds());
                        let chevron = row.find("session-detail-leading-chevron");
                        assert_eq!(chevron.bounds().center(), slot.bounds().center());
                        assert_eq!(
                            chevron.bounds().size.width,
                            super::super::super::information::SEMANTIC_ICON_SIZE
                        );
                        assert_ne!(icon.visible(), chevron.visible());
                        assert!(row.try_find("session-detail-expanded-content").is_none());
                        Some(row.find("session-detail-summary").bounds())
                    } else {
                        assert!(slot.is_none());
                        assert!(row.try_find("session-detail-leading-chevron").is_none());
                        assert!(row.try_find(format!("{id}-header")).is_none());
                        let notification = row.try_find("session-notification-content").is_some();
                        let payload = window
                            .within(format!("{id}-payload-0-0"))
                            .find("session-detail-expanded-content");
                        assert!(payload.visible());
                        // Direct information keeps its payload block aligned with
                        // the header text column. A filled payload insets the text
                        // by its own horizontal padding; plain text stays flush.
                        let block = window.find(format!("{id}-payload-0-0"));
                        assert_eq!(block.bounds().origin.x, column.bounds().origin.x);
                        if notification {
                            let first_line_center = payload.bounds().origin.y
                                + super::super::super::information::DIRECT_LINE_HEIGHT / 2.;
                            assert_eq!(glyph.bounds().center().y, first_line_center);
                            let copy = window.find(format!("{id}-payload-0-0-copy"));
                            assert_eq!(copy.bounds().center().y, first_line_center);
                        }
                        let inset = payload.bounds().origin.x - block.bounds().origin.x;
                        assert!(
                            inset == gpui_kit::px(0.) || inset == crate::theme::spacing::MD,
                            "payload text inset was {inset:?}"
                        );
                        None
                    }
                });
                if !tool_arrow {
                    cx.update(|window, cx| window.click(format!("{id}-payload-0-0"), cx));
                    draw(&p, cx);
                    assert!(!expanded(&p, 0, 0, cx));
                    assert_eq!(key(&p, 0, 0, cx), id);
                    cx.update(|window, _| {
                        assert!(
                            window
                                .within(id.clone())
                                .find("session-detail-expanded-content")
                                .visible()
                        )
                    });
                    continue;
                }
                click(&p, 0, 0, cx);
                draw(&p, cx);
                reveal_full_input(&p, 0, cx);
                assert!(expanded(&p, 0, 0, cx));
                assert_eq!(key(&p, 0, 0, cx), id);
                if let Some(source) = compact_source {
                    cx.update(|window, cx| {
                        window.click(format!("{id}-payload-0-0-copy-control"), cx);
                        assert_eq!(
                            cx.read_from_clipboard()
                                .and_then(|item| item.text())
                                .as_deref(),
                            Some(source)
                        );
                    });
                }
                cx.update(|window, _| {
                    let row = window.within(id.clone());
                    assert_eq!(Some(row.find("session-detail-summary").bounds()), header);
                    assert_eq!(
                        row.try_find("session-detail-leading-chevron").is_some(),
                        tool_arrow
                    );
                    assert!(
                        window
                            .within(format!("{id}-payload-0-0"))
                            .find("session-detail-expanded-content")
                            .visible()
                    );
                });
                click(&p, 0, 0, cx);
                draw(&p, cx);
                assert!(!expanded(&p, 0, 0, cx));
                let keystroke = gpui_kit::Keystroke::parse("space").unwrap();
                cx.simulate_event(gpui_kit::KeyDownEvent {
                    keystroke: keystroke.clone(),
                    is_held: false,
                    prefer_character_input: false,
                });
                cx.simulate_event(gpui_kit::KeyUpEvent { keystroke });
                draw(&p, cx);
                assert!(
                    expanded(&p, 0, 0, cx),
                    "disclosure headers support keyboard expansion"
                );
                let keystroke = gpui_kit::Keystroke::parse("enter").unwrap();
                cx.simulate_event(gpui_kit::KeyDownEvent {
                    keystroke: keystroke.clone(),
                    is_held: false,
                    prefer_character_input: false,
                });
                cx.simulate_event(gpui_kit::KeyUpEvent { keystroke });
                draw(&p, cx);
                assert!(!expanded(&p, 0, 0, cx));
            }
        }
    }
}

/// Non-tool disclosures swap their semantic icon on hover without moving
/// neighbouring rows. Tool rows with a real state keep that state visible; the
/// separate all-state tool-header regression covers that path.
#[gpui_kit::test]
fn semantic_icons_swap_to_disclosure_arrows_only_on_the_hovered_row(cx: &mut TestAppContext) {
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    activate(&p, true, cx);
    install_source(
        &mut presentation_source,
        &r,
        vec![
            thinking("first expandable thinking record"),
            thinking("second expandable thinking record"),
            TimelineItem::Diagnostic {
                message: "directly visible detail".into(),
                origin: crate::domain::DiagnosticOrigin::Unspecified,
            },
        ],
        cx,
    );
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(2400.), gpui_kit::px(1600.)));
    draw(&p, cx);
    let first = key(&p, 0, 0, cx);
    let second = key(&p, 1, 0, cx);
    let direct = key(&p, 2, 0, cx);
    // (semantic icon visible, arrow visible, announced affordance action)
    let leading = |cx: &mut VisualTestContext, id: &str| {
        cx.update(|window, _| {
            let row = window.within(id.to_owned());
            (
                row.find("session-row-leading-icon").visible(),
                row.try_find("session-detail-leading-chevron")
                    .map(|chevron| chevron.visible()),
                row.try_find("session-detail-expand-affordance")
                    .and_then(|slot| slot.label().map(str::to_owned)),
            )
        })
    };
    // Semantic icons show at rest.
    assert_eq!(
        leading(cx, &first),
        (true, Some(false), Some("Expand full output".to_owned()))
    );
    assert_eq!(
        leading(cx, &second),
        (true, Some(false), Some("Expand full output".to_owned()))
    );
    // A row without disclosure never gains an arrow or an affordance slot.
    assert_eq!(leading(cx, &direct), (true, None, None));
    let header_bounds = cx.update(|window, _| {
        window
            .within(first.clone())
            .find("session-detail-summary")
            .bounds()
    });
    // Hovering the text swaps the first row's icon.
    cx.update(|window, cx| {
        window
            .within(first.clone())
            .hover("session-detail-text-column", cx)
    });
    draw(&p, cx);
    assert_eq!(
        leading(cx, &first),
        (false, Some(true), Some("Expand full output".to_owned())),
        "hovering header text exposes the expansion arrow"
    );
    cx.update(|window, cx| {
        window
            .within(first.clone())
            .hover("session-detail-expand-affordance", cx)
    });
    draw(&p, cx);
    assert_eq!(
        leading(cx, &first),
        (false, Some(true), Some("Expand full output".to_owned())),
        "hovering the shared slot keeps the arrow visible"
    );
    assert_eq!(
        leading(cx, &second),
        (true, Some(false), Some("Expand full output".to_owned())),
        "neighbouring rows keep their own glyphs visible"
    );
    assert_eq!(leading(cx, &direct), (true, None, None));
    // Expanding changes the announced action and the chevron direction.
    cx.update(|window, cx| {
        window
            .within(first.clone())
            .click(format!("{first}-header"), cx)
    });
    draw(&p, cx);
    assert!(expanded(&p, 0, 0, cx));
    assert_eq!(
        leading(cx, &first),
        (false, Some(true), Some("Collapse full output".to_owned()))
    );
    cx.update(|window, cx| {
        window
            .within(first.clone())
            .hover("session-detail-expand-affordance", cx)
    });
    draw(&p, cx);
    assert_eq!(
        leading(cx, &first),
        (false, Some(true), Some("Collapse full output".to_owned()))
    );
    cx.update(|window, cx| {
        assert_eq!(
            window
                .within(first.clone())
                .find("session-detail-summary")
                .bounds(),
            header_bounds
        );
        window
            .within(format!("{first}-payload-0-0"))
            .hover("session-detail-expanded-content", cx);
    });
    draw(&p, cx);
    assert_eq!(
        leading(cx, &first),
        (false, Some(true), Some("Collapse full output".to_owned()))
    );
    // Leaving restores the semantic icon and keeps the collapse action.
    cx.simulate_mouse_move(
        gpui_kit::point(gpui_kit::px(1.), gpui_kit::px(1.)),
        None,
        gpui_kit::Modifiers::default(),
    );
    draw(&p, cx);
    assert_eq!(
        leading(cx, &first),
        (true, Some(false), Some("Collapse full output".to_owned()))
    );
    assert_eq!(
        leading(cx, &second),
        (true, Some(false), Some("Expand full output".to_owned()))
    );
}

#[gpui_kit::test]
fn actual_geometry_probes_share_row_frame_and_respect_top_padding(cx: &mut TestAppContext) {
    let (mut source, r, p, cx) = setup_source(cx, 0);
    install_source(
        &mut source,
        &r,
        vec![call("a", json!({"path":"file"})), result("a", "output")],
        cx,
    );
    activate(&p, true, cx);
    draw(&p, cx);
    click(&p, 0, 0, cx);
    draw(&p, cx);
    p.read_with(cx, |p, cx| {
        let projection = p.transcript.presentation.borrow();
        let row = &projection.rows[0];
        let geometry = p.transcript.geometry.borrow();
        let measured = geometry.get(&row.key).unwrap();
        assert_eq!(
            measured.stamp.revision,
            p.transcript.activity_groups.borrow().revision
        );
        assert!(measured.expanded);
        let viewport = p.transcript.scroller.read(cx).viewport_bounds();
        let groups = p.transcript.activity_groups.borrow();
        let (group_key, group) = groups.headers.iter().next().unwrap();
        let raw = group.scroll.bounds_for_item(0).unwrap();
        assert_eq!(measured.bounds.origin.y, raw.origin.y);
        let outer = p.transcript.scroller.read(cx).bounds_for_item(0).unwrap();
        assert_eq!(
            geometry[group_key].bounds.top() - outer.top(),
            gpui_kit::px(8.)
        );
        assert!(measured.bounds.origin.y >= viewport.origin.y);
        for source in &row.sources {
            assert!(measured.sections.contains_key(&source.key));
        }
    });
}

#[gpui_kit::test]
fn selection_recovers_whitespace_cases(cx: &mut TestAppContext) {
    for (label, thinking) in [("terminal selection", false), ("thinking selection", true)] {
        eprintln!("selection whitespace case: {label}");
        selection_recovers_whitespace(cx, thinking);
    }
}

#[gpui_kit::test]
fn no_stream_content_crosses_the_user_bubble_right_boundary(cx: &mut TestAppContext) {
    use crate::domain::DiagnosticOrigin;
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    activate(&p, true, cx);
    install_source(
        &mut presentation_source,
        &r,
        vec![
            TimelineItem::Message(NormalizedMessage::new(
                MessageRole::User,
                vec![ContentBlock::Text("你好".into())],
                json!({"role":"user"}),
            )),
            TimelineItem::Message(NormalizedMessage::new(
                MessageRole::Assistant,
                vec![ContentBlock::Text(
                    "正文段落需要足够长才能看出右边界在哪里，所以这里重复一些文字。".repeat(8),
                )],
                json!({"role":"assistant"}),
            )),
            call("boundary", json!({"path":"/repo/main.rs"})),
            TimelineItem::Diagnostic {
                message: "直接显示的信息也应该停在同一条右边界上。".repeat(4),
                origin: DiagnosticOrigin::Unspecified,
            },
        ],
        cx,
    );
    click(&p, 2, 0, cx);
    draw(&p, cx);
    let tool = key(&p, 2, 0, cx);
    let diagnostic = key(&p, 3, 0, cx);
    for width in [1200., 360.] {
        cx.simulate_resize(gpui_kit::size(
            gpui_kit::px(width * 2.),
            gpui_kit::px(1600.),
        ));
        draw(&p, cx);
        cx.update(|w, _| {
            // The user bubble is the reference boundary for every other row.
            let bubble = w
                .within("session-row-0")
                .find("session-user-bubble")
                .bounds()
                .right();
            // The stream content shares the column with the bubble and is inset by
            // `STREAM_CONTENT_INSET` on both sides, so the bubble's own right edge
            // is the boundary it must stay within.
            let limit = bubble;
            let assistant = w
                .within("session-row-1")
                .find("session-message-prose")
                .bounds()
                .right();
            let payload = w
                .within(tool.clone())
                .find("session-detail-expanded-content")
                .bounds()
                .right();
            // `session-diagnostic-content` is the full-width body box, so its own
            // bounds are the row edge; the payload inside it is the content edge.
            let direct = w
                .within("session-row-3")
                .find(format!("{diagnostic}-payload-0-0"))
                .bounds()
                .right();
            for (name, right) in [
                ("assistant markdown", assistant),
                ("expanded payload", payload),
                ("direct information", direct),
            ] {
                assert!(
                    right <= limit,
                    "window {width}: {name} right {right:?} crosses the bubble boundary {limit:?} (bubble {bubble:?})"
                );
            }
        });
    }
}

#[gpui_kit::test]
fn no_painted_transcript_content_crosses_the_shared_right_boundary(cx: &mut TestAppContext) {
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    activate(&p, true, cx);
    // The shape from the reported screenshot: headings, an inline-code chip, a
    // fenced code block, a blockquote and long CJK prose.
    let source = [
        "### 现状核对",
        "",
        "3A 目前是过的：",
        "",
        "```",
        "go test -run '3A' -count=1 ./raft1/   ->  ok  6.5840/raft1  13.801s",
        "```",
        "",
        "但加 `-race` 之后 TestManyElections3A 直接失败，这就是进 3B 之前该处理的部分。",
        "",
        "> Read at 0x1a2b3c4d5e6f by goroutine 42",
        "",
        "报告里出现的行号还包括 172、199、273、284、344、386。修法很简单：sendHeartbeat 开头加锁取 term，Call 返回后再加锁判断任期和状态；becomeLeader 派生出的那些 goroutine 同理。",
    ]
    .join("\n");
    install_source(
        &mut presentation_source,
        &r,
        vec![TimelineItem::Message(NormalizedMessage::new(
            MessageRole::Assistant,
            vec![ContentBlock::Text(source)],
            json!({"role":"assistant"}),
        ))],
        cx,
    );
    for width in [1200., 900.] {
        cx.simulate_resize(gpui_kit::size(
            gpui_kit::px(width * 2.),
            gpui_kit::px(1600.),
        ));
        draw(&p, cx);
        cx.update(|window, _| {
            let scale = window.scale_factor();
            let column = window.find("session-reading-column-0").bounds();
            // Every row insets its content by `STREAM_CONTENT_INSET` from the
            // reading column's right edge, which is the input container's right
            // edge.
            let boundary = column.right() - crate::theme::sizing::STREAM_CONTENT_INSET;
            let composer_top = window.find("session-composer-column").bounds().top();
            // Content lives inside the reading column; anything above it is chrome.
            let column_top = gpui_kit::ScaledPixels::from(column.top().as_f32() * scale);
            let boundary = gpui_kit::ScaledPixels::from(boundary.as_f32() * scale);
            let composer_top = gpui_kit::ScaledPixels::from(composer_top.as_f32() * scale);
            let left = gpui_kit::ScaledPixels::from(column.left().as_f32() * scale);
            let offenders = window
                .painted_quads()
                .into_iter()
                // Skip the full-bleed pane fills; keep quads that start inside the
                // reading column and sit above the composer.
                .filter(|q| {
                    q.bounds.origin.x >= left
                        && q.bounds.origin.y >= column_top
                        && q.bounds.origin.y < composer_top
                        // A fractional layout may land on a sub-pixel edge.
                        && q.bounds.right() > boundary + gpui_kit::ScaledPixels::from(scale)
                })
                .map(|q| (q.bounds.origin.x, q.bounds.origin.y, q.bounds.right()))
                .collect::<Vec<_>>();
            assert!(
                offenders.is_empty(),
                "window {width}: boundary {boundary:?} column left {left:?}: {} quads cross (x, y, right in scaled px): {:?}",
                offenders.len(),
                &offenders[..offenders.len().min(8)]
            );
        });
    }
}

#[gpui_kit::test]
fn a_scrollable_stream_keeps_the_composer_column(cx: &mut TestAppContext) {
    // The short fixtures above never scroll, so they never paint a scrollbar.
    // A long stream does, and that is the case the shared content box has to
    // survive: the reading column and the composer frame must still be one box.
    let (_, p, cx) = setup(cx, 60);
    activate(&p, true, cx);
    for width in [1200., 470.] {
        cx.simulate_resize(gpui_kit::size(gpui_kit::px(width * 2.), gpui_kit::px(700.)));
        draw(&p, cx);
        cx.update(|w, _| {
            let input = w.find("session-composer-column").bounds();
            let column = (0..60usize)
                .find_map(|index| {
                    w.try_find(format!("session-reading-column-{index}"))
                        .map(|snapshot| snapshot.bounds())
                })
                .expect("a scrollable stream paints at least one reading column");
            assert_eq!(column.origin.x, input.origin.x, "width {width}");
            assert_eq!(column.size.width, input.size.width, "width {width}");
            assert!(
                column.right() <= input.right(),
                "width {width}: column {:?} input {:?}",
                column.right(),
                input.right()
            );
        });
    }
}
