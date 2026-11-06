//! Tool call, result, payload and operation rows.
use super::*;

#[gpui_kit::test]
fn retained_terminal_leaf_copies_current_source_after_mutation(cx: &mut TestAppContext) {
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    let first = "  first\tline  \nsecond\n".to_string();
    install_source(
        &mut presentation_source,
        &r,
        vec![TimelineItem::Message(NormalizedMessage::new(
            MessageRole::BashExecution,
            vec![ContentBlock::Text(first.clone())],
            json!({ "role": "bashExecution" }),
        ))],
        cx,
    );
    activate(&p, true, cx);
    draw(&p, cx);
    click(&p, 0, 0, cx);
    draw(&p, cx);
    let copy = |cx: &mut VisualTestContext| {
        let id = key(&p, 0, 0, cx);
        let bounds = cx.update(|w, cx| {
            p.read(cx).composer_focus_handle(cx).focus(w, cx);
            w.within(id)
                .find("session-detail-expanded-content")
                .bounds()
        });
        cx.simulate_mouse_down(
            gpui_kit::point(
                bounds.left() + gpui_kit::px(1.),
                bounds.top() + gpui_kit::px(9.),
            ),
            gpui_kit::MouseButton::Left,
            gpui_kit::Modifiers::default(),
        );
        cx.simulate_mouse_move(
            gpui_kit::point(
                bounds.right() - gpui_kit::px(1.),
                bounds.bottom() - gpui_kit::px(9.),
            ),
            Some(gpui_kit::MouseButton::Left),
            gpui_kit::Modifiers::default(),
        );
        cx.simulate_mouse_up(
            gpui_kit::point(
                bounds.right() - gpui_kit::px(1.),
                bounds.bottom() - gpui_kit::px(9.),
            ),
            gpui_kit::MouseButton::Left,
            gpui_kit::Modifiers::default(),
        );
        draw(&p, cx);
        cx.simulate_keystrokes("cmd-c");
        cx.update(|_, cx| {
            cx.read_from_clipboard()
                .and_then(|item| item.text())
                .unwrap_or_default()
        })
    };
    assert_eq!(copy(cx), first);
    let second = "  changed\tbody  \nfinal line\n".to_string();
    install_source(
        &mut presentation_source,
        &r,
        vec![TimelineItem::Message(NormalizedMessage::new(
            MessageRole::BashExecution,
            vec![ContentBlock::Text(second.clone())],
            json!({ "role": "bashExecution" }),
        ))],
        cx,
    );
    draw(&p, cx);
    if !expanded(&p, 0, 0, cx) {
        click(&p, 0, 0, cx);
        draw(&p, cx);
    }
    assert_eq!(
        copy(cx),
        second,
        "a mutated source must copy its current text, not the stale fallback"
    );
}

#[gpui_kit::test]
fn matched_tool_call_and_result_align_while_unmatched_result_stays_standalone(
    cx: &mut TestAppContext,
) {
    let (mut source, r, p, cx) = setup_source(cx, 0);
    install_source(
        &mut source,
        &r,
        vec![
            call("a", json!({"path":"src/main.rs"})),
            result("a", "complete read output"),
            result("missing", "detached output"),
        ],
        cx,
    );
    activate(&p, true, cx);
    draw(&p, cx);
    assert_eq!(
        p.read_with(cx, |p, cx| p.transcript.scroller.read(cx).item_count()),
        1
    );
    assert_eq!(
        p.read_with(cx, |p, _| p
            .transcript
            .activity_groups
            .borrow()
            .headers
            .values()
            .next()
            .unwrap()
            .children
            .len()),
        2
    );
    assert_eq!(key(&p, 0, 0, cx), key(&p, 1, 0, cx));
    assert_ne!(key(&p, 0, 0, cx), key(&p, 2, 0, cx));
    p.update(cx, |p, cx| {
        assert_eq!(p.scroll_to_source(1, 0, cx), Some(SectionKind::Output))
    });
    draw(&p, cx);
    click(&p, 1, 0, cx);
    draw(&p, cx);
    let paired = key(&p, 0, 0, cx);
    cx.update(|w, _| {
        let scope = w.within(format!("{paired}-Output"));
        assert_eq!(
            scope.find("session-detail-expanded-content").label(),
            Some("complete read output")
        );
        assert!(w.try_find("session-row-1").is_none());
    });
    assert!(expanded(&p, 0, 0, cx));
    assert!(!expanded(&p, 2, 0, cx));
}

/// TestPlatform establishes mounted geometry and accessibility labels here;
/// colours and glyph shapes require style/source inspection or native pixels.
#[gpui_kit::test]
fn tool_headers_keep_real_icon_only_status_in_the_leading_slot(cx: &mut TestAppContext) {
    use crate::domain::{
        ActivityItem, ActivityKind, ActivityState, settings::locale::SupportedLocale,
    };
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    activate(&panel, true, cx);
    install_source(
        &mut source,
        &resource,
        vec![call("status", json!({"path":"/repo/long/file.rs"}))],
        cx,
    );
    for locale in [SupportedLocale::EnUs, SupportedLocale::ZhCn] {
        panel.update_in(cx, |panel, window, cx| panel.set_locale(locale, window, cx));
        for state in [
            ActivityState::Queued,
            ActivityState::Running,
            ActivityState::WaitingForInput,
            ActivityState::Succeeded,
            ActivityState::Failed,
            ActivityState::Cancelled,
            ActivityState::Interrupted,
        ] {
            source.resource.conversation_mut().activities.insert(
                "status".into(),
                ActivityItem::new(
                    "status".into(),
                    "read".into(),
                    ActivityKind::Tool,
                    state,
                    None,
                ),
            );
            source.publish(&resource, cx);
            let expected = panel.read_with(cx, |panel, _| {
                panel
                    .locale
                    .text(super::super::super::locale::activity_state(state))
            });
            for appearance in [
                crate::theme::AppearancePreference::Light,
                crate::theme::AppearancePreference::Dark,
            ] {
                theme(appearance, cx);
                for width in [360., 1200.] {
                    cx.simulate_resize(gpui_kit::size(
                        gpui_kit::px(width * 2.),
                        gpui_kit::px(1600.),
                    ));
                    draw(&panel, cx);
                    let id = key(&panel, 0, 0, cx);
                    cx.update(|window, _| {
                        let row = window.within(id.clone());
                        let header = row.find("session-detail-summary");
                        let status = row.find("session-detail-state");
                        assert!(status.visible());
                        assert_eq!(status.label(), Some(expected.as_str()));
                        assert_eq!(
                            status.bounds().size,
                            gpui_kit::size(
                                super::super::super::information::SEMANTIC_ICON_SIZE,
                                super::super::super::information::SEMANTIC_ICON_SIZE
                            )
                        );
                        assert!(header.bounds().contains(&status.bounds().center()));
                        assert!(
                            status.bounds().right()
                                <= row.find("session-detail-text-column").bounds().left()
                        );
                        assert_ne!(
                            row.find("session-detail-leading-chevron").visible(),
                            row.find("session-row-leading-icon").visible(),
                            "the leading slot paints exactly one glyph"
                        );
                    });
                }
            }
        }
    }
}

#[gpui_kit::test]
fn real_tool_events_repaint_status_without_body_changes_or_disclosure_loss(
    cx: &mut TestAppContext,
) {
    use crate::domain::ActivityState;
    let (mut presentation_source, resource, panel, cx) = setup_source(cx, 0);
    activate(&panel, true, cx);
    install_source(
        &mut presentation_source,
        &resource,
        vec![call("events", json!({"path":"/repo/events.rs"}))],
        cx,
    );
    draw(&panel, cx);
    click(&panel, 0, 0, cx);
    draw(&panel, cx);
    let display = key(&panel, 0, 0, cx);
    for (event, state) in [
        (
            PiEvent::ToolStart {
                tool_call_id: "events".into(),
                tool_name: "read".into(),
                args: json!({"path":"/repo/events.rs"}),
            },
            ActivityState::Running,
        ),
        (
            PiEvent::ToolEnd {
                tool_call_id: "events".into(),
                tool_name: "read".into(),
                execution_duration: None,
                result: json!({"content":[{"type":"text","text":"missing file"}]}),
                is_error: true,
            },
            ActivityState::Failed,
        ),
    ] {
        apply_pi_event(&mut presentation_source.resource, (event).into());
        presentation_source.publish(&resource, cx);
        draw(&panel, cx);
        assert_eq!(key(&panel, 0, 0, cx), display);
        assert!(expanded(&panel, 0, 0, cx));
        let expected = panel.read_with(cx, |panel, _| {
            panel
                .locale
                .text(super::super::super::locale::activity_state(state))
        });
        cx.update(|window, _| {
            let row = window.within(display.clone());
            assert_eq!(
                row.find("session-detail-state").label(),
                Some(expected.as_str())
            );
            assert!(row.find("session-detail-expanded-content").visible());
        });
    }
}

#[gpui_kit::test]
fn quiet_action_chain_is_flat_when_closed_and_has_one_inset_surface(cx: &mut TestAppContext) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    install_source(
        &mut source,
        &resource,
        vec![
            call("quiet-pair", json!({"path":"real-file.rs"})),
            result("quiet-pair", "actual output\n\twith spaces  \n"),
            thinking("A separate retained record"),
        ],
        cx,
    );
    activate(&panel, true, cx);
    for appearance in [
        crate::theme::AppearancePreference::Light,
        crate::theme::AppearancePreference::Dark,
    ] {
        theme(appearance, cx);
        for width in [360., 1200.] {
            cx.simulate_resize(gpui_kit::size(
                gpui_kit::px(width * 2.),
                gpui_kit::px(1600.),
            ));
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
            panel.update(cx, |panel, cx| {
                if panel.resource.read(cx).is_expanded(&group.disclosure()) {
                    panel.toggle_activity_group(group, cx);
                }
            });
            for _ in 0..4 {
                super::super::paint(&panel, cx);
            }
            let viewport_id = format!("{}-chain-viewport", group.disclosure());
            cx.update(|window, _| {
                let header = window.find("session-activity-group");
                assert_eq!(header.expanded(), Some(false));
                assert_eq!(
                    header.bounds().size.height,
                    super::super::super::information::DISCLOSURE_HEADER_HEIGHT
                );
                assert!(window.try_find(viewport_id.clone()).is_none());
                let count = window.find("session-activity-count");
                assert_eq!(
                    count.label(),
                    Some("2 operations"),
                    "a call/result pair counts once"
                );
                assert!(
                    count.bounds().left()
                        >= window.find("session-activity-latest").bounds().right()
                );
            });
            cx.update(|window, cx| window.click(format!("{}-header", group.disclosure()), cx));
            for _ in 0..4 {
                super::super::paint(&panel, cx);
            }
            cx.update(|window, cx| {
                let column = window.find("session-reading-column-0").bounds();
                let viewport = window.find(viewport_id.clone()).bounds();
                assert_eq!(
                    viewport.left(),
                    column.left() + crate::theme::sizing::STREAM_CONTENT_INSET
                );
                assert_eq!(
                    viewport.right(),
                    column.right() - crate::theme::sizing::STREAM_CONTENT_INSET
                );
                let scale = window.scale_factor();
                let tokens = crate::theme::MaterialTokens::current(cx);
                let surface = window
                    .painted_quads()
                    .into_iter()
                    .find(|quad| {
                        quad.background.as_solid() == Some(tokens.surface_container_high)
                            && (quad.bounds.origin.x.as_f32() / scale - viewport.left().as_f32())
                                .abs()
                                < 1.
                            && (quad.bounds.origin.y.as_f32() / scale - viewport.top().as_f32())
                                .abs()
                                < 1.
                            && (quad.bounds.size.width.as_f32() / scale
                                - viewport.size.width.as_f32())
                            .abs()
                                < 1.
                    })
                    .expect("expanded list paints its shared opaque inset surface");
                assert_eq!(
                    surface.corner_radii.top_left.as_f32() / scale,
                    crate::theme::shape::CONTROL.as_f32()
                );
                assert_eq!(surface.background.as_solid().unwrap().a, 1.);
                assert!(viewport.size.height <= super::super::super::information::CHAIN_MAX_HEIGHT);
            });
        }
    }
}

#[gpui_kit::test]
fn short_and_multiline_tool_and_bash_results_start_collapsed_and_toggle(cx: &mut TestAppContext) {
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    let payloads = [
        "short",
        "first output\n  second output\n\tthird output",
        "  leading  spaces\n\tcolumn\n",
        "long output ",
    ];
    let items = payloads
        .iter()
        .enumerate()
        .map(|(i, text)| {
            let mut m = NormalizedMessage::new(
                if i < 2 {
                    MessageRole::ToolResult
                } else {
                    MessageRole::BashExecution
                },
                vec![ContentBlock::Text(if i == 3 {
                    text.repeat(100)
                } else {
                    text.to_string()
                })],
                json!({"role":"toolResult"}),
            );
            m.tool_name = Some(if i < 2 { "read" } else { "bash" }.into());
            TimelineItem::Message(m)
        })
        .collect();
    install_source(&mut presentation_source, &r, items, cx);
    activate(&p, true, cx);
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(2400.), gpui_kit::px(2400.)));
    draw(&p, cx);
    for (i, payload) in payloads.iter().enumerate() {
        assert!(!expanded(&p, i, 0, cx));
        let id = key(&p, i, 0, cx);
        cx.update(|w, _| {
            let row = w.within(id);
            assert!(row.try_find("session-detail-expanded-content").is_none());
            assert_eq!(
                row.find("session-detail-expand-affordance").label(),
                Some("Expand full output")
            );
            assert!(
                row.find("session-detail-preview")
                    .label()
                    .unwrap()
                    .chars()
                    .count()
                    <= 61
            );
        });
        click(&p, i, 0, cx);
        draw(&p, cx);
        assert!(expanded(&p, i, 0, cx));
        let id = key(&p, i, 0, cx);
        cx.update(|w, _| {
            let detail = w
                .within(format!("{id}-Output"))
                .find("session-detail-expanded-content");
            let expected = if i == 3 {
                payload.repeat(100)
            } else {
                payload.to_string()
            };
            assert_eq!(detail.label(), Some(expected.as_str()));
            if i >= 2 {
                assert!(
                    w.within(id.clone())
                        .try_find(format!("{id}-Metadata-1"))
                        .is_none(),
                    "structured details metadata must be omitted"
                );
            }
            assert_eq!(
                w.within(id)
                    .find("session-detail-expand-affordance")
                    .label(),
                Some("Collapse full output")
            );
        });
        click(&p, i, 0, cx);
        draw(&p, cx);
        assert!(!expanded(&p, i, 0, cx));
    }
}

#[gpui_kit::test]
fn single_disclosure_stable_header_full_payload_and_detail_selection(cx: &mut TestAppContext) {
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    let input = json!({"path":"/repo/src/main.rs","offset":12,"content":"完整 payload\n  line"});
    install_source(
        &mut presentation_source,
        &r,
        vec![
            call("a", input.clone()),
            result("a", "  terminal [done]\n\t\"quoted\" output\n"),
        ],
        cx,
    );
    activate(&p, true, cx);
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
            let before = cx.update(|w, _| {
                let row = w.within(id.clone());
                let header = row.find("session-detail-summary");
                let preview = row.find("session-detail-preview");
                assert!(!preview.label().unwrap().contains("main.rs"));
                assert!(row.try_find("session-detail-target-label").is_some());
                assert_eq!(
                    header.bounds().size.height,
                    super::super::super::information::DISCLOSURE_HEADER_HEIGHT
                );
                (
                    header.bounds().size,
                    row.find("session-detail-text-column").bounds().origin.x,
                    header.label().unwrap().to_string(),
                )
            });
            click(&p, 0, 0, cx);
            draw(&p, cx);
            reveal_full_input(&p, 0, cx);
            cx.update(|w, cx| {
                let row = w.within(id.clone());
                let header = row.find("session-detail-summary");
                assert_eq!(header.bounds().size, before.0);
                assert_eq!(header.label(), Some(before.2.as_str()));
                // The expanded body keeps a small indent from the row edge rather
                // than aligning under the header text column, which is what the
                // retired 48 px inset produced.
                let row_bounds = w.find("session-row-0").bounds();
                let block = w
                    .within(format!("{id}-Input"))
                    .find(format!("{id}-payload-0-0"));
                assert_eq!(
                    block.bounds().origin.x,
                    row_bounds.origin.x + super::super::super::information::BODY_INSET
                );
                assert!(block.bounds().origin.x < before.1);
                let payload = w
                    .within(format!("{id}-Input"))
                    .find("session-detail-expanded-content");
                assert_eq!(
                    payload.bounds().origin.x,
                    block.bounds().origin.x + crate::theme::spacing::MD
                );
                assert_eq!(
                    payload.label(),
                    Some(serde_json::to_string_pretty(&input).unwrap().as_str())
                );
                w.click(format!("{id}-payload-0-0"), cx);
            });
            assert!(expanded(&p, 0, 0, cx), "detail activation cannot toggle");
            // Native button handles Enter/Space while focus stays on the header.
            let header_id = format!("{id}-header");
            cx.update(|w, cx| w.click(header_id, cx));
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
            assert!(expanded(&p, 0, 0, cx));
            click(&p, 0, 0, cx);
            draw(&p, cx);
        }
    }
}

/// Rich tool output uses smaller, secondary text while assistant prose keeps
/// its body typography and each copy control retains the complete source.
#[gpui_kit::test]
fn rich_tool_output_stays_secondary_to_prose_and_copies_its_source(cx: &mut TestAppContext) {
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    let source = "Readable **output** with `inline code`.\n";
    install_source(
        &mut presentation_source,
        &r,
        vec![
            message(source),
            call("secondary-text", json!({})),
            result("secondary-text", source),
        ],
        cx,
    );
    activate(&p, true, cx);
    draw(&p, cx);
    click(&p, 1, 0, cx);
    draw(&p, cx);
    let tool = key(&p, 1, 0, cx);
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
            p.update(cx, |_, cx| cx.notify());
            draw(&p, cx);
            let tokens = cx.update(|_, cx| crate::theme::MaterialTokens::current(cx));
            // Observe caller inputs only after the actual provider render call.
            // Provider-private paired controls separately verify these inputs paint.
            p.read_with(cx, |panel, _| {
                let projection = panel.transcript.presentation.borrow();
                let (prose, _) = projection.source_location(0, 0).unwrap();
                let super::super::super::presentation::DisplayBody::Prose { blocks, .. } =
                    &projection.rows[prose].body
                else {
                    panic!("prose")
                };
                assert_eq!(
                    blocks[0].document.rendered_style(),
                    Some((gpui_kit::px(14.), tokens.on_surface))
                );
                assert_eq!(
                    blocks[0].document.prepared().unwrap().source().as_ref(),
                    source
                );
                let (tool, _) = projection.source_location(1, 0).unwrap();
                let super::super::super::presentation::DisplayBody::Information(info) =
                    &projection.rows[tool].body
                else {
                    panic!("tool")
                };
                let content = &info
                    .sections
                    .iter()
                    .find(|section| section.kind == SectionKind::Output)
                    .unwrap()
                    .contents[0];
                assert_eq!(
                    content.rendered_style(),
                    Some((gpui_kit::px(12.), tokens.on_surface_variant))
                );
                assert_eq!(
                    content.prepared_document().unwrap().source().as_ref(),
                    source
                );
            });
            cx.update(|window, _| {
                let bounds = window
                    .within(format!("{tool}-Output"))
                    .find("session-detail-expanded-content")
                    .bounds();
                assert!(
                    bounds.size.height > gpui_kit::px(0.) && bounds.size.width > gpui_kit::px(0.)
                );
            });
            // Both original painted-root predicates (14/on_surface and
            // 12/on_surface_variant) execute in Text's production_request_tool_text
            // fixture for these same widths/appearances (provider full124).
            cx.update(|window, cx| {
                window.click(format!("{tool}-payload-1-0-copy-control"), cx);
                assert_eq!(
                    cx.read_from_clipboard().unwrap().text().as_deref(),
                    Some(source)
                );
            });
        }
    }
}

/// A labelled Input/Output section also names its payload's format, because
/// structured JSON, source code and terminal output are not distinguishable
/// from their own text. Plain text keeps the label alone, and a streaming
/// argument buffer reads as unfinished JSON rather than as complete input.
#[gpui_kit::test]
fn labelled_sections_name_their_payload_format(cx: &mut TestAppContext) {
    use crate::{domain::settings::locale::SupportedLocale, i18n::message::MessageId};
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    activate(&p, true, cx);
    // Streaming arguments differ from their parsed value, which is what selects
    // the incomplete-JSON payload.
    let streaming = TimelineItem::Message(NormalizedMessage::new(
        MessageRole::Assistant,
        vec![ContentBlock::ToolCall {
            id: "streaming".into(),
            name: "read".into(),
            arguments: json!({"path":"/repo/src/main.rs"}),
            argument_buffer: "{\"path\":\"/repo/src/ma".into(),
        }],
        json!({"role":"assistant"}),
    ));
    let bash = TimelineItem::Message(NormalizedMessage::new(
        MessageRole::BashExecution,
        vec![ContentBlock::Text("$ cargo check".into())],
        json!({"role":"bashExecution","command":"cargo check"}),
    ));
    let mut plain = NormalizedMessage::new(
        MessageRole::ToolResult,
        vec![ContentBlock::Text("three matching lines".into())],
        json!({"role":"toolResult"}),
    );
    plain.tool_call_id = Some("plain".into());
    plain.tool_name = Some("grep".into());
    /// One fixture: its name, the timeline it installs, and each labelled
    /// section with the format it must name (`None` for a section that must
    /// stay unlabelled).
    type Section = (&'static str, Option<MessageId>);
    type Case = (&'static str, Vec<TimelineItem>, Vec<Section>);
    let cases: Vec<Case> = vec![
        (
            "grouped tool call and result",
            vec![
                call("a", json!({"path":"/repo/src/main.rs"})),
                result("a", "pub fn main() {}\n"),
            ],
            vec![
                ("Input", Some(MessageId::SessionPayloadJson)),
                ("Output", Some(MessageId::SessionPayloadCode)),
            ],
        ),
        (
            "streaming arguments",
            vec![streaming],
            vec![("Input", Some(MessageId::SessionPayloadIncompleteJson))],
        ),
        (
            "bash execution",
            vec![bash],
            vec![("Output", Some(MessageId::SessionPayloadTerminal))],
        ),
        (
            "plain text result",
            vec![TimelineItem::Message(plain)],
            vec![("Output", None)],
        ),
    ];
    for locale in [SupportedLocale::EnUs, SupportedLocale::ZhCn] {
        p.update_in(cx, |panel, window, cx| panel.set_locale(locale, window, cx));
        for (name, items, sections) in &cases {
            install_source(&mut presentation_source, &r, items.clone(), cx);
            if !expanded(&p, 0, 0, cx) {
                click(&p, 0, 0, cx);
            }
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
                    reveal_full_input(&p, 0, cx);
                    let expected: Vec<(String, Option<String>)> = p.read_with(cx, |panel, _| {
                        sections
                            .iter()
                            .map(|(section, format)| {
                                (
                                    section.to_string(),
                                    format.map(|format| panel.locale.text(format)),
                                )
                            })
                            .collect()
                    });
                    cx.update(|window, _| {
                        for (section, format) in &expected {
                            let section_id = format!("{id}-{section}");
                            assert!(
                                window
                                    .within(section_id.clone())
                                    .find("session-detail-expanded-content")
                                    .visible(),
                                "{name}: {section} body is not visible"
                            );
                            match (format, window.within(section_id).try_find("payload-format")) {
                                (Some(format), Some(chip)) => assert_eq!(
                                    chip.label(),
                                    Some(format.as_str()),
                                    "{name}: {section} format label"
                                ),
                                (Some(format), None) => {
                                    panic!("{name}: {section} is missing the {format} label")
                                }
                                (None, Some(chip)) => panic!(
                                    "{name}: {section} should not name a format, found {:?}",
                                    chip.label()
                                ),
                                (None, None) => {}
                            }
                        }
                    });
                }
            }
        }
    }
}

/// Every expanded payload owns a copy control, and each one writes that payload's
/// exact source: a control never copies a sibling's text, a Thinking body is
/// covered even though its section carries no label row, and the control works
/// beside the selection-Copy path rather than replacing it.
#[gpui_kit::test]
fn expanded_payload_copy_controls_write_their_own_source(cx: &mut TestAppContext) {
    use gpui_kit::ClipboardItem;

    use crate::{domain::settings::locale::SupportedLocale, i18n::message::MessageId};
    const SENTINEL: &str = "octarium-copy-sentinel";
    let clipboard = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            cx.read_from_clipboard()
                .and_then(|item| item.text())
                .unwrap_or_default()
        })
    };
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    activate(&p, true, cx);
    install_source(
        &mut presentation_source,
        &r,
        vec![
            call("a", json!({"path":"/repo/src/main.rs"})),
            result("a", "pub fn main() {}\n"),
            thinking("literal **thought** markers"),
        ],
        cx,
    );
    // Each case names its timeline source and the sections inside its row, with
    // the index each section occupies so the payload ids can be derived.
    type Section = (&'static str, usize);
    type Case = (&'static str, usize, Vec<Section>);
    let cases: Vec<Case> = vec![
        (
            "grouped tool call and result",
            0,
            vec![("Input", 0), ("Output", 1)],
        ),
        ("thinking", 2, vec![("Detail", 0)]),
    ];
    for locale in [SupportedLocale::EnUs, SupportedLocale::ZhCn] {
        p.update_in(cx, |panel, window, cx| panel.set_locale(locale, window, cx));
        for (name, source, sections) in &cases {
            if !expanded(&p, *source, 0, cx) {
                click(&p, *source, 0, cx);
            }
            draw(&p, cx);
            let id = key(&p, *source, 0, cx);
            let label = p.read_with(cx, |panel, _| {
                panel.locale.text(MessageId::SessionCopyPayload)
            });
            for (section, index) in sections {
                if *section == "Input" {
                    reveal_full_input(&p, *source, cx);
                }
                let payload_id = format!("{id}-payload-{index}-0");
                let copy_id = format!("{payload_id}-copy");
                let control_id = format!("{payload_id}-copy-control");
                let (expected, control_inside) = cx.update(|window, _| {
                    let payload = window.within(payload_id.clone());
                    let expected = payload
                        .find("session-detail-expanded-content")
                        .label()
                        .unwrap_or_else(|| panic!("{name}: {section} has no payload text"))
                        .to_string();
                    // A missing control panics here rather than passing quietly.
                    let control = window.find(copy_id.clone());
                    assert_eq!(
                        control.label(),
                        Some(label.as_str()),
                        "{name}: {section} copy control label"
                    );
                    let payload_bounds = window.find(payload_id.clone()).bounds();
                    (
                        expected,
                        if *section == "Detail" {
                            payload_bounds.contains(&control.bounds().center())
                        } else {
                            control.bounds().bottom() <= payload_bounds.top()
                                && window
                                    .find(format!("{payload_id}-heading"))
                                    .bounds()
                                    .contains(&control.bounds().center())
                        },
                    )
                });
                assert!(
                    control_inside,
                    "{name}: {section} copy control escaped its owning section"
                );
                // A sentinel makes a click that never reached the control visible
                // instead of silently matching whatever was already on the clipboard.
                cx.update(|_, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(SENTINEL.into()))
                });
                cx.update(|window, cx| window.click(control_id.clone(), cx));
                assert_eq!(
                    clipboard(cx),
                    expected,
                    "{name}: {section} copy wrote the wrong source"
                );
                // The same visible quiet Button remains the keyboard entry,
                // including whitespace that must never come from shaped text.
                cx.update(|window, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(SENTINEL.into()));
                    window.press("space", cx);
                });
                assert_eq!(clipboard(cx), expected, "{name}: keyboard Copy source");
            }
        }
    }
}
