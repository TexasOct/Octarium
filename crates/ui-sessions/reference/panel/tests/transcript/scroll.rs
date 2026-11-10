//! Scroller position, wheel navigation and scroll restoration.
use super::*;

#[gpui_kit::test]
fn wheel_motion_keeps_virtualized_work_bounded(cx: &mut TestAppContext) {
    let (r, p, cx) = setup(cx, 600);
    activate(&p, true, cx);
    draw(&p, cx);
    let metrics = r.read_with(cx, |r, _| r.performance());
    let before = (
        metrics.active_renders.get(),
        metrics.row_projections.get(),
        metrics.scroller_updates.get(),
    );
    let viewport = p.read_with(cx, |p, cx| p.transcript.scroller.read(cx).viewport_bounds());
    let navigation = p.read_with(cx, |p, cx| p.transcript.scroller.read(cx).navigation());
    let compositions = p.read_with(cx, |p, _| p.transcript.layout_renders.get());
    let notifications = p.read_with(cx, |p, cx| {
        p.transcript.scroller.read(cx).scroll_notifications()
    });
    let mut max_rows = 0;
    let mut max_visible_rows = 0;
    for _ in 0..60 {
        p.update(cx, |p, _| p.transcript.rendered_rows.borrow_mut().clear());
        wheel(&p, 48., cx);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let rows = p.read_with(cx, |p, _| p.transcript.rendered_rows.borrow().clone());
        let unique = rows
            .iter()
            .copied()
            .collect::<std::collections::BTreeSet<_>>()
            .len();
        max_rows = max_rows.max(unique);
        let visible = p.read_with(cx, |p, cx| {
            let state = p.transcript.scroller.read(cx);
            rows.iter()
                .copied()
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .filter(|index| {
                    state
                        .bounds_for_item(*index)
                        .is_some_and(|bounds| bounds.intersects(&viewport))
                })
                .count()
        });
        max_visible_rows = max_visible_rows.max(visible);
        assert!(unique < 60, "virtual list projected {unique} distinct rows");
        assert_eq!(
            p.read_with(cx, |p, cx| p.transcript.scroller.read(cx).viewport_bounds()),
            viewport
        );
    }
    let parent = metrics.active_renders.get() - before.0;
    let rows = metrics.row_projections.get() - before.1;
    let updates = metrics.scroller_updates.get() - before.2;
    let compositions = p.read_with(cx, |p, _| p.transcript.layout_renders.get()) - compositions;
    let notifications = p.read_with(cx, |p, cx| {
        p.transcript.scroller.read(cx).scroll_notifications()
    }) - notifications;
    assert_eq!(
        p.read_with(cx, |p, cx| p.transcript.scroller.read(cx).navigation()),
        navigation + 60
    );
    assert_eq!(
        updates, 0,
        "ordinary wheel motion must not reconcile transcript rows"
    );
    assert_eq!(
        compositions, 0,
        "ordinary wheel motion must reuse parent transcript composition"
    );
    assert!(rows < 60 * 120);
    assert!(max_visible_rows > 0 && max_visible_rows < 40);
    assert_eq!(notifications, 60);
    eprintln!(
        "wheel work: events=60 scroller_notifications={notifications} forced_parent_notifications=0 parent_shell_renders={parent} parent_transcript_compositions={compositions} row_projections={rows} max_distinct_rows_per_event={max_rows} max_visible_rows={max_visible_rows} scroller_updates={updates} total_rows=600"
    );
    // Reproduce the previous full-panel notification policy using the same
    // installed list, transcript and wheel input. This is a work-count control,
    // not a timing benchmark.
    p.update(cx, |p, cx| {
        p.transcript
            .scroller
            .update(cx, |s, cx| s.scroll_to_end(cx))
    });
    draw(&p, cx);
    let control_before = (
        metrics.active_renders.get(),
        metrics.row_projections.get(),
        p.read_with(cx, |p, _| p.transcript.layout_renders.get()),
    );
    let mut control_max_rows = 0;
    for _ in 0..60 {
        p.update(cx, |p, _| p.transcript.rendered_rows.borrow_mut().clear());
        wheel(&p, 48., cx);
        p.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        control_max_rows = control_max_rows.max(p.read_with(cx, |p, _| {
            p.transcript
                .rendered_rows
                .borrow()
                .iter()
                .copied()
                .collect::<std::collections::BTreeSet<_>>()
                .len()
        }));
    }
    let control_parent = metrics.active_renders.get() - control_before.0;
    let control_rows = metrics.row_projections.get() - control_before.1;
    let control_compositions =
        p.read_with(cx, |p, _| p.transcript.layout_renders.get()) - control_before.2;
    assert!(control_compositions >= 60);
    assert!(compositions < control_compositions);
    eprintln!(
        "wheel notification-policy control: events=60 forced_parent_notifications=60 parent_shell_renders={control_parent} parent_transcript_compositions={control_compositions} row_projections={control_rows} max_distinct_rows_per_event={control_max_rows} total_rows=600"
    );
    let (navigation, notifications) = p.read_with(cx, |p, cx| {
        let state = p.transcript.scroller.read(cx);
        (state.navigation(), state.scroll_notifications())
    });
    cx.update(|window, cx| {
        for _ in 0..20 {
            window.dispatch_event(
                gpui_kit::PlatformInput::Scroll(gpui_kit::ScrollEvent {
                    position: viewport.center(),
                    delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(
                        gpui_kit::px(0.),
                        gpui_kit::px(12.),
                    )),
                    ..Default::default()
                }),
                cx,
            );
        }
    });
    cx.run_until_parked();
    p.read_with(cx, |p, cx| {
        let state = p.transcript.scroller.read(cx);
        assert_eq!(state.navigation() - navigation, 20);
        assert_eq!(state.scroll_notifications() - notifications, 1);
    });
    eprintln!("wheel burst: events=20 navigation_epochs=20 deferred_scroller_notifications=1");
}

#[gpui_kit::test]
fn jump_navigation_overlays_stable_viewport_and_disappears_at_tail(cx: &mut TestAppContext) {
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    activate(&p, true, cx);
    let thought =
        "## Literal heading\n```rust\nlet value = 1;\n```\n完整思维链保留原始字符\n".repeat(30);
    let button_id: gpui_kit::ElementId = (
        gpui_kit::ElementId::from("session-conversation-list"),
        "jump-to-latest",
    )
        .into();
    for appearance in [
        crate::theme::AppearancePreference::Light,
        crate::theme::AppearancePreference::Dark,
    ] {
        theme(appearance, cx);
        for width in [400., 1200.] {
            cx.simulate_resize(gpui_kit::size(gpui_kit::px(width * 2.), gpui_kit::px(900.)));
            let mut history = vec![thinking(&thought)];
            history.extend((0..80).map(|i| message(&format!("history {i}"))));
            history.push(message("latest navigation target"));
            install_source(&mut presentation_source, &r, history, cx);
            draw(&p, cx);
            let original_viewport =
                p.read_with(cx, |p, cx| p.transcript.scroller.read(cx).viewport_bounds());
            wheel_to_top(&p, cx);
            draw(&p, cx);
            assert_eq!(
                p.read_with(cx, |p, cx| p.transcript.scroller.read(cx).viewport_bounds()),
                original_viewport
            );
            if !expanded(&p, 0, 0, cx) {
                click(&p, 0, 0, cx);
            }
            draw(&p, cx);
            cx.executor()
                .advance_clock(std::time::Duration::from_millis(250));
            cx.run_until_parked();
            draw(&p, cx);
            let (viewport, anchor) = p.read_with(cx, |p, cx| {
                let state = p.transcript.scroller.read(cx);
                assert!(!state.is_following_tail());
                (state.viewport_bounds(), state.logical_scroll_top())
            });
            let id = key(&p, 0, 0, cx);
            cx.update(|w, cx| {
                let lane = w.find("session-conversation-navigation").bounds();
                let button = w.find(button_id.clone()).bounds();
                let body = w.within(id).find("session-detail-expanded-content");
                assert_eq!(body.label(), Some(thought.as_str()));
                assert_eq!(viewport.size.width, gpui_kit::px(width));
                assert_eq!(viewport, original_viewport);
                assert_eq!(lane.size.height, gpui_kit::px(32.));
                assert!(button.top() >= viewport.top());
                assert!(button.bottom() <= lane.bottom());
                assert!(button.intersects(&viewport));
                assert!(button.right() < viewport.right());
                assert_eq!(lane.size, button.size);
                // Literal thinking retains its content and source anchor beneath
                // the overlay; navigation contributes no reading-area geometry.
                assert!(body.bounds().intersects(&viewport));
                w.click(button_id.clone(), cx);
            });
            draw(&p, cx);
            assert!(p.read_with(cx, |p, cx| {
                p.transcript.scroller.read(cx).is_following_tail()
            }));
            assert_eq!(
                p.read_with(cx, |p, cx| p.transcript.scroller.read(cx).viewport_bounds()),
                viewport
            );
            cx.executor()
                .advance_clock(std::time::Duration::from_millis(250));
            cx.run_until_parked();
            draw(&p, cx);
            let tail_viewport =
                p.read_with(cx, |p, cx| p.transcript.scroller.read(cx).viewport_bounds());
            cx.update(|w, _| {
                assert!(w.try_find(button_id.clone()).is_none());
                assert!(w.try_find("session-conversation-navigation").is_none());
                assert!(w.find("session-row-81").bounds().intersects(&tail_viewport));
            });
            presentation_source
                .resource
                .conversation_mut()
                .timeline
                .push(message("appended after Jump latest"));
            presentation_source.publish(&r, cx);
            draw(&p, cx);
            assert!(p.read_with(cx, |p, cx| {
                p.transcript.scroller.read(cx).is_following_tail()
            }));
            cx.update(|w, _| assert!(w.find("session-row-82").bounds().intersects(&tail_viewport)));
            assert_eq!(anchor.item_ix, 0);
            install_source(&mut presentation_source, &r, vec![thinking(" \n\t")], cx);
            presentation_source.resource.conversation_mut().phase = ConversationPhase::Streaming;
            presentation_source.resource.conversation_mut().streaming =
                Some(StreamingMessage::default());
            presentation_source.publish(&r, cx);
            draw(&p, cx);
            cx.update(|w, _| {
                assert!(w.try_find("session-thinking-placeholder").is_some());
                assert!(w.try_find(button_id.clone()).is_none());
                assert!(w.try_find("session-conversation-navigation").is_none());
            });
            presentation_source.resource.conversation_mut().phase = ConversationPhase::Settled;
            presentation_source.resource.conversation_mut().streaming = None;
            presentation_source.publish(&r, cx);
            draw(&p, cx);
        }
    }
}

#[gpui_kit::test]
fn scroller_position_survives_pane_switch_and_append(cx: &mut TestAppContext) {
    let (root, mut presentation_source, r, p, cx) = setup_with_source(cx, 2_000);
    activate(&p, true, cx);
    draw(&p, cx);
    let panel_id = p.entity_id();
    let resource_id = r.entity_id();
    let scroller_id = p.read_with(cx, |p, _| p.transcript.scroller.entity_id());
    p.update(cx, |p, cx| {
        p.transcript.scroller.update(cx, |s, cx| {
            assert!(s.scroll_to_item(700, cx));
        });
    });
    assert!(paint(&p, cx).contains(&700));
    activate(&p, false, cx);
    assert!(paint(&p, cx).is_empty());
    activate(&p, true, cx);
    assert!(paint(&p, cx).contains(&700));
    for right in [true, false] {
        root.update(cx, |h, cx| {
            h.right_pane = right;
            cx.notify();
        });
        let rows = paint(&p, cx);
        assert!(rows.contains(&700));
        assert!(!rows.contains(&1999));
        cx.update(|w, _| {
            let destination = if right {
                "session-pane-right"
            } else {
                "session-pane-left"
            };
            let previous = if right {
                "session-pane-left"
            } else {
                "session-pane-right"
            };
            assert!(
                w.within(destination)
                    .try_find("session-conversation")
                    .is_some()
            );
            assert!(
                w.within(previous)
                    .try_find("session-conversation")
                    .is_none()
            );
        });
    }
    presentation_source
        .resource
        .conversation_mut()
        .timeline
        .push(message("appended"));
    presentation_source.publish(&r, cx);
    let rows = paint(&p, cx);
    assert!(rows.contains(&700));
    assert!(!rows.contains(&2000));
    assert_eq!(p.entity_id(), panel_id);
    assert_eq!(r.entity_id(), resource_id);
    assert_eq!(
        p.read_with(cx, |p, _| p.transcript.scroller.entity_id()),
        scroller_id
    );
    assert!(!p.read_with(cx, |p, cx| {
        p.transcript.scroller.read(cx).is_following_tail()
    }));
}

#[gpui_kit::test]
fn wheel_applies_pending_pair_after_its_visible_span_leaves(cx: &mut TestAppContext) {
    let (mut source, r, p, cx) = setup_source(cx, 120);
    source.resource.conversation_mut().timeline[0] = call("wheel-pair", json!({"path":"file"}));
    source.publish(&r, cx);
    activate(&p, true, cx);
    draw(&p, cx);
    wheel_to_top(&p, cx);
    draw(&p, cx);
    source.resource.conversation_mut().timeline[1] = result("wheel-pair", "complete output");
    source.publish(&r, cx);
    draw(&p, cx);
    assert!(p.read_with(cx, |p, _| p.transcript.presentation.borrow().pending));
    assert_ne!(key(&p, 0, 0, cx), key(&p, 1, 0, cx));
    wheel(&p, -1200., cx);
    draw(&p, cx);
    for _ in 0..4 {
        cx.update(|window, cx| window.simulate_next_frame(cx));
        draw(&p, cx);
    }
    assert!(!p.read_with(cx, |p, _| p.transcript.presentation.borrow().pending));
    assert_eq!(key(&p, 0, 0, cx), key(&p, 1, 0, cx));
    assert!(!p.read_with(cx, |p, cx| {
        p.transcript.scroller.read(cx).is_following_tail()
    }));
}

#[gpui_kit::test]
fn scrollbar_applies_pending_pair_after_its_visible_span_leaves(cx: &mut TestAppContext) {
    let (mut source, r, p, cx) = setup_source(cx, 120);
    source.resource.conversation_mut().timeline[0] = call("scrollbar-pair", json!({"path":"file"}));
    source.publish(&r, cx);
    activate(&p, true, cx);
    draw(&p, cx);
    wheel_to_top(&p, cx);
    draw(&p, cx);
    source.resource.conversation_mut().timeline[1] = result("scrollbar-pair", "complete output");
    source.publish(&r, cx);
    draw(&p, cx);
    assert!(p.read_with(cx, |p, _| p.transcript.presentation.borrow().pending));
    assert_ne!(key(&p, 0, 0, cx), key(&p, 1, 0, cx));
    let viewport = p.read_with(cx, |p, cx| p.transcript.scroller.read(cx).viewport_bounds());
    let target = gpui_kit::point(viewport.right() - gpui_kit::px(3.), viewport.center().y);
    cx.simulate_mouse_move(target, None, gpui_kit::Modifiers::default());
    draw(&p, cx);
    cx.simulate_mouse_down(
        target,
        gpui_kit::MouseButton::Left,
        gpui_kit::Modifiers::default(),
    );
    cx.simulate_mouse_up(
        target,
        gpui_kit::MouseButton::Left,
        gpui_kit::Modifiers::default(),
    );
    assert!(p.read_with(
        cx,
        |p, cx| p.transcript.scroller.read(cx).logical_scroll_top().item_ix > 1
    ));
    for _ in 0..4 {
        cx.update(|window, cx| window.simulate_next_frame(cx));
        draw(&p, cx);
    }
    assert!(!p.read_with(cx, |p, _| p.transcript.presentation.borrow().pending));
    assert_eq!(key(&p, 0, 0, cx), key(&p, 1, 0, cx));
    assert!(!p.read_with(cx, |p, cx| {
        p.transcript.scroller.read(cx).is_following_tail()
    }));
}

#[gpui_kit::test]
fn restore_is_verified_after_layout_and_user_navigation_cancels_old_request(
    cx: &mut TestAppContext,
) {
    // This test observes queued restores, so do not introduce a second
    // disclosure transaction while verifying the original request.
    fn draw(panel: &Entity<SessionPanel>, cx: &mut VisualTestContext) {
        for _ in 0..4 {
            super::super::paint(panel, cx);
        }
    }
    let (mut presentation_source, r, p, cx) = setup_source(cx, 120);
    activate(&p, true, cx);
    draw(&p, cx);
    p.update(cx, |p, cx| {
        p.transcript.scroller.update(cx, |s, cx| {
            s.scroll_to(
                gpui_kit::ListOffset {
                    item_ix: 30,
                    offset_in_item: gpui_kit::px(7.),
                },
                cx,
            );
        });
    });
    draw(&p, cx);
    presentation_source
        .resource
        .conversation_mut()
        .timeline
        .insert(0, diagnostic("inserted", DiagnosticOrigin::Unspecified));
    presentation_source.publish(&r, cx);
    cx.update(|w, cx| w.draw(cx).clear(cx));
    assert!(p.read_with(cx, |p, _| p.transcript.restore_request.is_some()));
    assert!(p.read_with(cx, |p, _| p.transcript.verified_anchor.is_none()));
    // A cached layout may not have published a probe for the current mount yet.
    p.update(cx, |p, _| p.transcript.geometry.borrow_mut().clear());
    cx.update(|w, cx| {
        w.simulate_next_frame(cx);
    });
    assert!(p.read_with(cx, |p, _| p.transcript.restore_request.is_some()));
    assert!(p.read_with(cx, |p, _| p.transcript.verified_anchor.is_none()));
    draw(&p, cx);
    cx.update(|w, cx| {
        w.simulate_next_frame(cx);
    });
    p.read_with(cx, |p, cx| {
        let (key, actual) = p
            .transcript
            .verified_anchor
            .expect("verified from painted geometry");
        let geometry = p.transcript.geometry.borrow();
        let measured = &geometry[&key];
        let state = p.transcript.scroller.read(cx);
        let top = state.logical_scroll_top();
        assert_eq!(actual.item_ix, top.item_ix);
        assert_eq!(actual.offset_in_item, top.offset_in_item);
        assert_eq!(
            measured.stamp.revision,
            p.transcript.activity_groups.borrow().revision
        );
        assert_eq!(measured.stamp.navigation, state.navigation());
        assert_eq!(measured.stamp.mount, p.transcript.mount_revision);
        assert_eq!(
            measured.bounds.top() - state.viewport_bounds().top(),
            gpui_kit::px(8.) - actual.offset_in_item
        );
        assert!(p.transcript.restore_request.is_none());
    });
    presentation_source
        .resource
        .conversation_mut()
        .timeline
        .insert(
            0,
            diagnostic("second insertion", DiagnosticOrigin::Unspecified),
        );
    presentation_source.publish(&r, cx);
    cx.update(|w, cx| w.draw(cx).clear(cx));
    assert!(p.read_with(cx, |p, _| p.transcript.restore_request.is_some()));
    wheel(&p, -500., cx);
    let wheel_top = p.read_with(cx, |p, cx| {
        p.transcript.scroller.read(cx).logical_scroll_top()
    });
    cx.update(|w, cx| {
        w.simulate_next_frame(cx);
    });
    assert!(p.read_with(cx, |p, _| p.transcript.verified_anchor.is_none()));
    assert!(p.read_with(cx, |p, _| p.transcript.restore_request.is_none()));
    let actual = p.read_with(cx, |p, cx| {
        p.transcript.scroller.read(cx).logical_scroll_top()
    });
    assert_eq!(actual.item_ix, wheel_top.item_ix);
    assert_eq!(actual.offset_in_item, wheel_top.offset_in_item);
}

#[gpui_kit::test]
fn scrollbar_restore_race_cases(cx: &mut TestAppContext) {
    for (label, thumb) in [("thumb", true), ("track", false)] {
        eprintln!("scrollbar restore race case: {label}");
        scrollbar_restore_race(cx, thumb);
    }
}

#[gpui_kit::test]
fn scroller_rejects_invalid_indexes_sanitizes_offsets_and_clamps_collapse(cx: &mut TestAppContext) {
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    let mut items = vec![result("unknown", &"line output\n".repeat(120))];
    items
        .extend((0..100).map(|i| diagnostic(format!("notice {i}"), DiagnosticOrigin::Unspecified)));
    items.extend((0..40).map(|i| message(&format!("following prose {i}"))));
    install_source(&mut presentation_source, &r, items, cx);
    activate(&p, true, cx);
    draw(&p, cx);
    p.update(cx, |p, cx| {
        let key = p.transcript.presentation.borrow().rows[0].key;
        p.resource
            .update(cx, |r, _| r.set_expanded(key.disclosure(), true));
        p.remeasure_information(key, cx);
        p.transcript.scroller.update(cx, |s, cx| {
            s.remeasure_items(0..1, cx);
            assert!(s.scroll_to_item(0, cx));
        });
    });
    draw(&p, cx);
    assert!(expanded(&p, 0, 0, cx));
    p.read_with(cx, |p, cx| {
        let viewport = p.transcript.scroller.read(cx).viewport_bounds();
        let geometry = p.transcript.geometry.borrow();
        let key = p.transcript.presentation.borrow().rows[0].key;
        let row = &geometry[&key];
        assert!(row.expanded);
        assert!(row.bounds.intersects(&viewport));
        assert!(row.bounds.size.height > super::super::super::information::HEADER_HEIGHT);
    });
    p.update(cx, |p, cx| {
        p.transcript.scroller.update(cx, |s, cx| {
            assert!(!s.scroll_to(
                gpui_kit::ListOffset {
                    item_ix: s.item_count(),
                    offset_in_item: gpui_kit::px(1.)
                },
                cx
            ));
            for value in [f32::NAN, -10.] {
                assert!(s.scroll_to(
                    gpui_kit::ListOffset {
                        item_ix: 0,
                        offset_in_item: gpui_kit::px(value)
                    },
                    cx
                ));
                assert_eq!(s.logical_scroll_top().offset_in_item, gpui_kit::px(0.));
            }
            s.scroll_to(
                gpui_kit::ListOffset {
                    item_ix: 0,
                    offset_in_item: gpui_kit::px(150.),
                },
                cx,
            );
        })
    });
    draw(&p, cx);
    p.update(cx, |p, cx| {
        let k = p.transcript.presentation.borrow().rows[0].key;
        p.resource
            .update(cx, |r, _| r.set_expanded(k.disclosure(), false));
        p.remeasure_information(k, cx);
    });
    draw(&p, cx);
    p.read_with(cx, |p, _| {
        let groups = p.transcript.activity_groups.borrow();
        let group = &groups.headers[&groups.parent(0).unwrap()];
        assert_eq!(
            group.scroll.bounds_for_item(0).unwrap().size.height,
            super::super::super::information::DISCLOSURE_HEADER_HEIGHT
        );
    });
    p.update(cx, |p, cx| {
        let group = p.transcript.activity_groups.borrow().parent(0).unwrap();
        p.toggle_activity_group(group, cx);
    });
    for _ in 0..4 {
        super::super::paint(&p, cx);
        cx.update(|window, cx| window.simulate_next_frame(cx));
    }
    let offset = p.read_with(cx, |p, cx| {
        p.transcript.scroller.read(cx).logical_scroll_top()
    });
    let measured = p.read_with(cx, |p, cx| {
        p.transcript
            .scroller
            .read(cx)
            .bounds_for_item(offset.item_ix)
            .unwrap()
            .size
            .height
    });
    assert_eq!(offset.item_ix, 0);
    assert_eq!(
        measured,
        super::super::super::information::DISCLOSURE_HEADER_HEIGHT + crate::theme::spacing::XS
    );
    assert!(offset.offset_in_item <= measured);
    assert!(!p.read_with(cx, |p, cx| {
        p.transcript.scroller.read(cx).is_following_tail()
    }));
    install_source(&mut presentation_source, &r, vec![], cx);
    draw(&p, cx);
    assert_eq!(
        p.read_with(cx, |p, cx| p.transcript.scroller.read(cx).item_count()),
        0
    );
    p.read_with(cx, |p, cx| {
        let state = p.transcript.scroller.read(cx);
        assert_eq!(state.logical_scroll_top().item_ix, 0);
        assert_eq!(state.logical_scroll_top().offset_in_item, gpui_kit::px(0.));
        assert!(state.is_following_tail());
    });
}
