use gpui_kit::{
    AppContext as _, Entity, Styled as _, VisualTestContext,
    component::{ActiveTheme as _, dock::Panel as _},
    test::TestWindowExt as _,
};
use minipi_api::commands::SettingsIntent;

use super::{
    ContentBlock, MessageRole, NormalizedMessage, PiEvent, RoutedEvent, RuntimeEvent,
    RuntimeEventKind, RuntimeState, SessionPanel, SessionResource, TestAppContext, TimelineItem,
    TimelineMarker, activate, json, message, paint_revealed as paint, setup, setup_source,
    setup_with_source,
    stream_adapters::{apply_pi_event, normalize_items},
};
use crate::{
    domain::{ConversationPhase, DiagnosticOrigin, StreamingMessage},
    panel::presentation::SectionKind,
    resource::fixture::PresentationSource,
    sessions::SettingsStage,
};

fn key(
    panel: &Entity<SessionPanel>,
    source: usize,
    block: usize,
    cx: &mut VisualTestContext,
) -> String {
    panel.read_with(cx, |panel, _| {
        let projection = panel.transcript.presentation.borrow();
        let (index, _) = projection
            .source_location(source, block)
            .expect("visible source location");
        projection.rows[index].key.disclosure()
    })
}
fn expanded(
    panel: &Entity<SessionPanel>,
    source: usize,
    block: usize,
    cx: &mut VisualTestContext,
) -> bool {
    let key = key(panel, source, block, cx);
    panel.read_with(cx, |panel, cx| panel.resource.read(cx).is_expanded(&key))
}
fn click(panel: &Entity<SessionPanel>, source: usize, block: usize, cx: &mut VisualTestContext) {
    draw(panel, cx);
    let key = key(panel, source, block, cx);
    if cx.update(|window, _| window.try_find(format!("{key}-header")).is_none()) {
        reveal_child(panel, source, block, cx);
    }
    cx.update(|window, cx| window.click(format!("{key}-header"), cx));
}
fn reveal_full_input(panel: &Entity<SessionPanel>, source: usize, cx: &mut VisualTestContext) {
    let id = key(panel, source, 0, cx);
    let should_open = cx.update(|window, _| {
        window.try_find(format!("{id}-Input")).is_none()
            && window.try_find(format!("{id}-Input-disclosure")).is_some()
    });
    if should_open {
        cx.update(|window, cx| window.click(format!("{id}-Input-disclosure"), cx));
        draw(panel, cx);
    }
}
fn reveal_child(
    panel: &Entity<SessionPanel>,
    source: usize,
    block: usize,
    cx: &mut VisualTestContext,
) {
    panel.update(cx, |panel, cx| {
        let index = panel
            .transcript
            .presentation
            .borrow()
            .source_location(source, block)
            .unwrap()
            .0;
        let groups = panel.transcript.activity_groups.borrow();
        let group = &groups.headers[&groups.parent(index).unwrap()];
        group.scroll.scroll_to(gpui_kit::ListOffset {
            item_ix: index - group.range.start,
            offset_in_item: gpui_kit::px(0.),
        });
        cx.notify();
    });
    draw(panel, cx);
}
fn draw(panel: &Entity<SessionPanel>, cx: &mut VisualTestContext) {
    for _ in 0..4 {
        paint(panel, cx);
    }
}

#[path = "transcript/cold.rs"]
mod cold;
#[path = "transcript/compaction.rs"]
mod compaction;
#[path = "transcript/entry_appended.rs"]
mod entry_appended;
#[path = "transcript/groups.rs"]
mod groups;
#[path = "transcript/hooks.rs"]
mod hooks;
#[path = "transcript/payloads.rs"]
mod payloads;
#[path = "transcript/pending.rs"]
mod pending;
#[path = "transcript/source_duration.rs"]
mod source_duration;
#[path = "transcript/tagged_thinking.rs"]
mod tagged_thinking;
fn call(id: &str, arguments: serde_json::Value) -> TimelineItem {
    let mut message = NormalizedMessage::new(
        MessageRole::Assistant,
        vec![ContentBlock::ToolCall {
            id: id.into(),
            name: "read".into(),
            arguments,
            argument_buffer: String::new(),
        }],
        json!({"role":"assistant"}),
    );
    minipi_pi::tools::annotate(&mut message);
    TimelineItem::Message(message)
}

fn install_source(
    source: &mut PresentationSource,
    resource: &Entity<SessionResource>,
    items: Vec<TimelineItem>,
    cx: &mut VisualTestContext,
) {
    source.resource.conversation_mut().timeline = normalize_items(items);
    source.publish(resource, cx);
    cx.run_until_parked();
}
fn result(id: &str, text: &str) -> TimelineItem {
    let mut m = NormalizedMessage::new(
        MessageRole::ToolResult,
        vec![ContentBlock::Text(text.into())],
        json!({"role":"toolResult"}),
    );
    m.tool_call_id = Some(id.into());
    m.tool_name = Some("read".into());
    minipi_pi::tools::annotate(&mut m);
    TimelineItem::Message(m)
}
fn thinking(text: &str) -> TimelineItem {
    TimelineItem::Message(NormalizedMessage::new(
        MessageRole::Assistant,
        vec![ContentBlock::Thinking(text.into())],
        json!({"role":"assistant"}),
    ))
}

/// One stream diagnostic with an explicit origin. The retry tests build the
/// retryable origin; every other row here is a plain, non-retryable failure.
fn diagnostic(message: impl Into<String>, origin: DiagnosticOrigin) -> TimelineItem {
    TimelineItem::Diagnostic {
        message: message.into(),
        origin,
    }
}
fn theme(appearance: crate::theme::AppearancePreference, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        crate::theme::register_themes(cx);
        crate::theme::apply_theme(crate::theme::ThemePreset::Teal, appearance, window, cx);
    });
}

fn wheel(panel: &Entity<SessionPanel>, delta: f32, cx: &mut VisualTestContext) {
    let viewport = panel.read_with(cx, |p, cx| p.transcript.scroller.read(cx).viewport_bounds());
    cx.simulate_event(gpui_kit::ScrollEvent {
        position: viewport.center(),
        delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(
            gpui_kit::px(0.),
            gpui_kit::px(delta),
        )),
        ..Default::default()
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn wheel_to_top(panel: &Entity<SessionPanel>, cx: &mut VisualTestContext) {
    for _ in 0..40 {
        wheel(panel, 100_000., cx);
        let top = panel.read_with(cx, |p, cx| {
            p.transcript.scroller.read(cx).logical_scroll_top()
        });
        if top.item_ix == 0 && top.offset_in_item == gpui_kit::px(0.) {
            return;
        }
    }
    panic!("real wheel input did not reach the transcript start");
}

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

fn long_read_fixture(body: &str, path: &str) -> Vec<TimelineItem> {
    let mut items = vec![message("before-a"), message("before-b")];
    items.push(call("long-read", json!({ "path": path })));
    items.push(result("long-read", body));
    items.push(message("after-a"));
    items.push(message("after-b"));
    items
}

fn prepared_output(
    panel: &Entity<SessionPanel>,
    source: usize,
    cx: &VisualTestContext,
) -> minipi_ui_text::TextDocument {
    panel.read_with(cx, |panel, _| {
        let projection = panel.transcript.presentation.borrow();
        let (index, _) = projection.source_location(source, 0).unwrap();
        let super::super::presentation::DisplayBody::Information(info) =
            &projection.rows[index].body
        else {
            panic!("information")
        };
        info.sections
            .iter()
            .find(|section| section.kind == SectionKind::Output)
            .unwrap()
            .contents[0]
            .prepared_document()
            .expect("mounted provider render request")
    })
}

#[gpui_kit::test]
fn expanded_long_plain_read_output_reuses_retained_selectable_text_through_wheels(
    cx: &mut TestAppContext,
) {
    let body = (0..2000)
        .map(|i| format!("line {i}\t  trailing  \n"))
        .collect::<String>();
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    activate(&p, true, cx);
    install_source(
        &mut presentation_source,
        &r,
        long_read_fixture(&body, "notes.txt"),
        cx,
    );
    wheel_to_top(&p, cx);
    draw(&p, cx);
    click(&p, 2, 0, cx);
    draw(&p, cx);
    let document = prepared_output(&p, 2, cx);
    p.update(cx, |panel, _| {
        panel.transcript.rendered_rows.borrow_mut().clear()
    });
    for _ in 0..30 {
        wheel(&p, 48., cx);
    }
    // Cache construction/reuse/paint assertions execute in Text retained_controls
    // and viewport_controls; this half proves the mounted consumer actually renders.
    assert!(document.same_document(&prepared_output(&p, 2, cx)));
    assert_eq!(document.source().as_ref(), body);
    assert!(!p.read_with(cx, |panel, _| {
        panel.transcript.rendered_rows.borrow().is_empty()
    }));
}

#[gpui_kit::test]
fn expanded_long_skill_read_output_reuses_retained_markdown_state_through_wheels(
    cx: &mut TestAppContext,
) {
    let body = include_str!("../../../tests/fixtures/humanizer-skill.md");
    assert_eq!(
        body.len(),
        28_728,
        "fixture must stay the complete humanizer Skill"
    );
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    activate(&p, true, cx);
    install_source(
        &mut presentation_source,
        &r,
        long_read_fixture(body, "SKILL.md"),
        cx,
    );
    wheel_to_top(&p, cx);
    draw(&p, cx);
    click(&p, 2, 0, cx);
    draw(&p, cx);
    let document = prepared_output(&p, 2, cx);
    let document_id = format!("{}-payload-1-0-document", key(&p, 2, 0, cx));
    let navigation = p.read_with(cx, |p, cx| p.transcript.scroller.read(cx).navigation());
    for _ in 0..20 {
        wheel(&p, 48., cx);
    }
    // Private replacement/comparison/work invariants remain Text-owned.
    assert!(document.same_document(&prepared_output(&p, 2, cx)));
    assert_eq!(document.key(), document_id);
    assert_eq!(document.source().as_ref(), body);
    assert_eq!(
        p.read_with(cx, |p, cx| p.transcript.scroller.read(cx).navigation()),
        navigation + 20
    );
    let copy_skill = |cx: &mut VisualTestContext| {
        let viewport = p.read_with(cx, |p, cx| p.transcript.scroller.read(cx).viewport_bounds());
        let text_point = cx.update(|window, _| {
            gpui_kit::base::test_support::snapshots(window)
                .into_iter()
                .filter(|element| element.visible())
                .filter(|element| {
                    matches!(element.path().last(), Some(gpui_kit::ElementId::Name(id))
                        if id.starts_with(&document_id)
                            && (id.contains("-markdown-") || id.contains("-chunk-")))
                })
                .find_map(|element| {
                    let bounds = element.bounds().intersect(&viewport);
                    (bounds.size.width > gpui_kit::px(0.) && bounds.size.height > gpui_kit::px(0.))
                        .then(|| {
                            bounds.origin
                                + gpui_kit::point(
                                    gpui_kit::px(12.).min(bounds.size.width / 2.),
                                    gpui_kit::px(10.).min(bounds.size.height / 2.),
                                )
                        })
                })
                .expect("the Skill has a visible Markdown chunk to focus")
        });
        cx.simulate_click(text_point, gpui_kit::Modifiers::default());
        draw(&p, cx);
        cx.simulate_keystrokes("cmd-a");
        draw(&p, cx);
        cx.simulate_keystrokes("cmd-c");
        cx.update(|_, cx| {
            cx.read_from_clipboard()
                .and_then(|item| item.text())
                .unwrap_or_default()
        })
    };
    assert_eq!(
        copy_skill(cx),
        body,
        "full Skill source Copy after actual wheels"
    );
    let output_key = key(&p, 2, 0, cx);
    let wide_height = cx.update(|window, _| {
        window
            .within(format!("{output_key}-Output"))
            .find("session-detail-expanded-content")
            .bounds()
            .size
            .height
    });
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(400.), gpui_kit::px(900.)));
    draw(&p, cx);
    let narrow_height = cx.update(|window, _| {
        window
            .within(format!("{output_key}-Output"))
            .find("session-detail-expanded-content")
            .bounds()
            .size
            .height
    });
    assert!(
        narrow_height > wide_height,
        "real narrowed Skill must reflow to a taller full section"
    );
    assert_eq!(copy_skill(cx), body, "full source Copy after width reflow");
    assert!(expanded(&p, 2, 0, cx));
    eprintln!(
        "Skill measured reflow: wide_height={} narrow_height={} copied_bytes={}",
        f32::from(wide_height),
        f32::from(narrow_height),
        body.len()
    );
}

#[gpui_kit::test]
fn expanded_skill_measures_remaining_full_document_traversal(cx: &mut TestAppContext) {
    let body = include_str!("../../../tests/fixtures/humanizer-skill.md");
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    activate(&p, true, cx);
    let mut mounted_measurements = Vec::new();
    for repeats in [1, 3] {
        let source = body.repeat(repeats);
        install_source(
            &mut presentation_source,
            &r,
            long_read_fixture(&source, "SKILL.md"),
            cx,
        );
        p.update(cx, |panel, cx| {
            panel
                .transcript
                .scroller
                .update(cx, |state, cx| state.scroll_to_end(cx))
        });
        draw(&p, cx);
        wheel_to_top(&p, cx);
        draw(&p, cx);
        if !expanded(&p, 2, 0, cx) {
            click(&p, 2, 0, cx);
            draw(&p, cx);
        }
        let document = prepared_output(&p, 2, cx);
        for _ in 0..20 {
            wheel(&p, -24., cx);
        }
        assert!(document.same_document(&prepared_output(&p, 2, cx)));
        assert_eq!(document.source().as_ref(), source);
        // Exact private replacement equality and 1x/3x, twenty-wheel visit
        // inequality execute in Text's production Skill request control (126).
        // Text's private chunk controls preserve the original render-visit bound.
        // Here measure actual mounted visible chunks for both complete sources.
        let visited = cx.update(|window, _| {
            gpui_kit::base::test_support::snapshots(window).into_iter()
                .filter(|element| element.visible())
                .filter(|element| matches!(element.path().last(), Some(gpui_kit::ElementId::Name(id))
                    if id.starts_with(document.key()) && (id.contains("-chunk-") || id.contains("-markdown-"))))
                .count()
        });
        assert!(visited > 0, "actual visible provider chunks must paint");
        mounted_measurements.push(visited);
        eprintln!(
            "mounted Markdown: complete_skill_repetitions={repeats} body_bytes={} wheel_events=20 visible_provider_chunks={visited}",
            source.len()
        );
    }
    assert!(
        mounted_measurements[1] < mounted_measurements[0] * 2,
        "mounted visible chunks must stay bounded as the complete source triples"
    );
}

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
fn multiple_markdown_code_blocks_copy_independently_through_wheels_and_mutation(
    cx: &mut TestAppContext,
) {
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    let first = "  first 中文\n\twrapped source keeps spaces  ";
    let second = "second 😀\n\n  final tab\t";
    let body = format!("```\n{first}\n```\n\n```\n{second}\n```\n");
    let mut items = long_read_fixture(&body, "blocks.md");
    items.extend((0..80).map(|index| message(&format!("surrounding {index}"))));
    activate(&p, true, cx);
    install_source(&mut presentation_source, &r, items.clone(), cx);
    wheel_to_top(&p, cx);
    draw(&p, cx);
    click(&p, 2, 0, cx);
    draw(&p, cx);
    let copy = |index: usize, cx: &mut VisualTestContext| {
        reveal_child(&p, 2, 0, cx);
        let document = format!("{}-payload-1-0-document", key(&p, 2, 0, cx));
        let leaf =
            cx.update(|window, _| window.find(format!("{document}-markdown-{index}")).bounds());
        p.update(cx, |panel, cx| {
            let projection = panel.transcript.presentation.borrow();
            let row = &projection.rows[projection.source_location(2, 0).unwrap().0];
            let scrolls = panel.transcript.detail_scrolls.borrow();
            let scroll = &scrolls[&row.key];
            let shift = scroll.bounds().center().y - leaf.center().y;
            scroll.set_offset(scroll.offset() + gpui_kit::point(gpui_kit::px(0.), shift));
            cx.notify();
        });
        draw(&p, cx);
        let (bounds, horizontal_inset, vertical_inset) = cx.update(|window, cx| {
            p.read(cx).composer_focus_handle(cx).focus(window, cx);
            // ui-text's private text probe is not compiled in this consumer.
            // Its public code surface uses px_3/py_2: exclude that real rem inset
            // rather than dragging inside decorative padding.
            (
                window.find(format!("{document}-markdown-{index}")).bounds(),
                window.rem_size() * 0.75,
                window.rem_size() * 0.5,
            )
        });
        let start = gpui_kit::point(
            bounds.left() + horizontal_inset + gpui_kit::px(1.),
            bounds.top() + vertical_inset + gpui_kit::px(1.),
        );
        let end = gpui_kit::point(
            bounds.right() - horizontal_inset - gpui_kit::px(1.),
            bounds.bottom() - vertical_inset - gpui_kit::px(1.),
        );
        let visible = p.read_with(cx, |panel, _| {
            let projection = panel.transcript.presentation.borrow();
            panel.transcript.detail_scrolls.borrow()
                [&projection.rows[projection.source_location(2, 0).unwrap().0].key]
                .bounds()
        });
        assert!(
            visible.contains(&start) && visible.contains(&end),
            "copy endpoints must be inside the tool viewport"
        );
        cx.simulate_mouse_down(
            start,
            gpui_kit::MouseButton::Left,
            gpui_kit::Modifiers::default(),
        );
        cx.simulate_mouse_move(
            end,
            Some(gpui_kit::MouseButton::Left),
            gpui_kit::Modifiers::default(),
        );
        cx.simulate_mouse_up(
            end,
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
    assert_eq!(copy(0, cx), first);
    assert_eq!(copy(1, cx), second);
    let document = prepared_output(&p, 2, cx);
    for _ in 0..3 {
        wheel(&p, -12., cx);
    }
    assert_eq!(
        cx.update(gpui_kit::base::TextSelection::selected_text),
        second
    );
    assert_eq!(copy(0, cx), first);
    assert_eq!(copy(1, cx), second);
    // Repeated code-leaf construction is asserted by Text's private controls.
    assert!(document.same_document(&prepared_output(&p, 2, cx)));
    let changed = format!("```\nchanged first\n```\n\n```\n{second}\n```\n");
    items[3] = result("long-read", &changed);
    install_source(&mut presentation_source, &r, items, cx);
    p.update(cx, |panel, cx| {
        panel
            .transcript
            .scroller
            .update(cx, |state, cx| state.scroll_to_end(cx))
    });
    draw(&p, cx);
    wheel_to_top(&p, cx);
    draw(&p, cx);
    if !expanded(&p, 2, 0, cx) {
        click(&p, 2, 0, cx);
        draw(&p, cx);
    }
    assert_eq!(copy(0, cx), "changed first");
    assert_eq!(copy(1, cx), second);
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
fn inactive_panel_suspends_row_projection_but_keeps_model_state(cx: &mut TestAppContext) {
    let (mut presentation_source, resource, panel, cx) = setup_source(cx, 4);
    assert!(paint(&panel, cx).is_empty());
    presentation_source.resource.attach_runtime(1).unwrap();
    for event in [PiEvent::AgentStart, PiEvent::AgentSettled] {
        let session_id = presentation_source.resource.session_id().clone();
        assert_eq!(
            presentation_source.resource.route_runtime_event(
                (RuntimeEvent {
                    observation: minipi_agent_protocol::AgentObservation::synthetic(),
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
            delta: minipi_domain::session::message::MessageDelta::ToolStart {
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
fn prose_and_plain_output_render_markdown_structure(cx: &mut TestAppContext) {
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    activate(&p, true, cx);
    install_source(
        &mut presentation_source,
        &r,
        vec![
            TimelineItem::Message(NormalizedMessage::new(
                MessageRole::Assistant,
                vec![ContentBlock::Text(
                    "## Result\n\n- first item\n- second item\n\n```rust\nlet value = 1;\n```"
                        .into(),
                )],
                json!({"role":"assistant"}),
            )),
            result(
                "missing",
                "### Output\n\n- rendered item\n\n```\nraw block\n```",
            ),
        ],
        cx,
    );
    draw(&p, cx);
    let output_display = key(&p, 1, 0, cx);
    cx.update(|w, cx| {
        let prose = w.within("session-row-0");
        assert_eq!(
            prose.find("session-message-prose-markdown-0").label(),
            Some("Result")
        );
        assert_eq!(
            prose.find("session-markdown-list-item-0").label(),
            Some("first item")
        );
        assert_eq!(
            prose.find("session-message-prose-markdown-2").label(),
            Some("let value = 1;")
        );

        w.click(format!("{output_display}-header"), cx);
    });
    draw(&p, cx);
    cx.update(|w, _| {
        let output = w.within("session-row-1");
        assert_eq!(
            output.find("session-markdown-list-item-0").label(),
            Some("rendered item")
        );
        assert_eq!(
            output
                .find(format!("{output_display}-payload-0-0-document-markdown-2"))
                .label(),
            Some("raw block")
        );
    });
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
        let mut root = super::super::rows::message_row(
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

#[gpui_kit::test]
fn marker_rows_render_from_the_retained_timeline(cx: &mut TestAppContext) {
    let (mut source, r, p, cx) = setup_source(cx, 0);
    install_source(
        &mut source,
        &r,
        vec![TimelineItem::Marker(TimelineMarker {
            id: "marker".into(),
            kind: crate::domain::MarkerKind::BackgroundTask,
            title: "Background task started".into(),
            detail: Some("cargo test".into()),
            state: Some(crate::domain::ActivityState::Running),
            raw: None,
            source: crate::domain::TimelineSource::Live,
        })],
        cx,
    );
    activate(&p, true, cx);
    let mut rendered = paint(&p, cx);
    rendered.sort_unstable();
    assert_eq!(rendered, vec![0]);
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
        1
    );
    cx.update(|w, _| {
        assert!(
            w.find("session-marker-content")
                .label()
                .unwrap()
                .contains("Background task started")
        )
    });
}

#[gpui_kit::test]
fn unmatched_marker_details_have_one_plain_body_and_retain_distinct_raw_data(
    cx: &mut TestAppContext,
) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    activate(&panel, true, cx);
    for raw in [
        None,
        Some(json!({"detail":"different raw detail","extra":42})),
    ] {
        install_source(
            &mut source,
            &resource,
            vec![TimelineItem::Marker(TimelineMarker {
                id: "unmatched-marker".into(),
                kind: crate::domain::MarkerKind::BackgroundTask,
                title: "Background task updated".into(),
                detail: Some("cargo test".into()),
                state: None,
                raw: raw.clone(),
                source: crate::domain::TimelineSource::Live,
            })],
            cx,
        );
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
                draw(&panel, cx);
                let display = key(&panel, 0, 0, cx);
                cx.update(|window, _| {
                    let row = window.within("session-row-0");
                    assert!(row.try_find("session-detail-preview").is_none());
                    assert!(row.try_find(format!("{display}-header")).is_none());
                    assert_eq!(
                        row.find(format!("{display}-payload-0-0")).label(),
                        Some("cargo test")
                    );
                    if let Some(raw) = &raw {
                        assert_eq!(
                            serde_json::from_str::<serde_json::Value>(
                                row.find(format!("{display}-payload-0-1")).label().unwrap()
                            )
                            .unwrap(),
                            *raw
                        );
                    } else {
                        assert!(row.try_find(format!("{display}-payload-0-1")).is_none());
                    }
                });
                assert!(!expanded(&panel, 0, 0, cx));
            }
        }
    }
}

#[gpui_kit::test]
fn full_markers_keep_localized_activity_states_visible_and_accessible(cx: &mut TestAppContext) {
    use crate::domain::settings::locale::SupportedLocale;
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    activate(&panel, true, cx);
    for locale in [SupportedLocale::EnUs, SupportedLocale::ZhCn] {
        panel.update_in(cx, |panel, window, cx| panel.set_locale(locale, window, cx));
        for state in [
            crate::domain::ActivityState::Queued,
            crate::domain::ActivityState::Running,
        ] {
            let expected = panel.read_with(cx, |panel, _| {
                panel
                    .locale
                    .text(super::super::locale::activity_state(state))
            });
            install_source(
                &mut source,
                &resource,
                vec![TimelineItem::Marker(TimelineMarker {
                    id: "activity-state".into(),
                    kind: crate::domain::MarkerKind::BackgroundTask,
                    title: "Background task updated".into(),
                    detail: Some("cargo test".into()),
                    state: Some(state),
                    raw: None,
                    source: crate::domain::TimelineSource::Live,
                })],
                cx,
            );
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
                    draw(&panel, cx);
                    let display = key(&panel, 0, 0, cx);
                    cx.update(|window, _| {
                        let row = window.within("session-row-0");
                        let status = row.find("session-detail-state");
                        assert!(status.visible());
                        assert_eq!(status.label(), Some(expected.as_str()));
                        assert!(
                            row.find("session-marker-content")
                                .label()
                                .unwrap()
                                .contains(&expected)
                        );
                        assert_eq!(
                            row.find(format!("{display}-payload-0-0")).label(),
                            Some("cargo test")
                        );
                        assert!(row.try_find("session-detail-leading-chevron").is_none());
                        assert!(row.try_find("session-detail-expand-affordance").is_none());
                        assert!(row.try_find("session-detail-preview").is_none());
                    });
                    assert!(!expanded(&panel, 0, 0, cx));
                }
            }
        }
    }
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
                    .text(super::super::locale::activity_state(state))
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
                                super::super::information::SEMANTIC_ICON_SIZE,
                                super::super::information::SEMANTIC_ICON_SIZE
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
                .text(super::super::locale::activity_state(state))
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
fn event_markers_show_complete_details_without_repeating_the_header_summary(
    cx: &mut TestAppContext,
) {
    let (mut source, r, p, cx) = setup_source(cx, 0);
    activate(&p, true, cx);
    const LONG_MODEL: &str = "gpt-complete-model-identifier-that-must-remain-in-the-raw-payload-after-the-header-summary-is-truncated";
    const LONG_DETAIL: &str = "openai / gpt-complete-model-identifier-that-must-remain-in-the-raw-payload-after-the-header-summary-is-truncated";
    for (kind, title, detail, raw) in [
        (
            crate::domain::MarkerKind::ModelChange,
            "Model changed",
            "openai / gpt-6.1-sol",
            json!({"type":"model_change","id":"model","parentId":"previous","timestamp":"2026-10-03T16:15:44.184Z","provider":"openai","modelId":"gpt-6.1-sol"}),
        ),
        (
            crate::domain::MarkerKind::ThinkingLevelChange,
            "Thinking level changed",
            "low",
            json!({"type":"thinking_level_change","id":"low","thinkingLevel":"low"}),
        ),
        (
            crate::domain::MarkerKind::ThinkingLevelChange,
            "Thinking level changed",
            "xhigh",
            json!({"type":"thinking_level_change","id":"xhigh","thinkingLevel":"xhigh"}),
        ),
        (
            crate::domain::MarkerKind::ModelChange,
            "Model changed",
            LONG_DETAIL,
            json!({"type":"model_change","id":"long-model","provider":"openai","modelId":LONG_MODEL}),
        ),
    ] {
        install_source(
            &mut source,
            &r,
            vec![TimelineItem::Marker(TimelineMarker {
                id: title.into(),
                kind,
                title: title.into(),
                detail: Some(detail.into()),
                state: None,
                raw: Some(raw.clone()),
                source: crate::domain::TimelineSource::History,
            })],
            cx,
        );
        r.read_with(cx, |r, _| {
            let TimelineItem::Marker(marker) = &r.conversation().unwrap().timeline[0] else {
                unreachable!()
            };
            assert_eq!(marker.raw.as_ref(), Some(&raw));
        });
        let mut retained_display = None;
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
                let display = key(&p, 0, 0, cx);
                if let Some(previous) = retained_display.as_ref() {
                    assert_eq!(&display, previous);
                } else {
                    retained_display = Some(display.clone());
                }
                let header = cx.update(|window, _| {
                    let row = window.within("session-row-0");
                    assert!(row.try_find("session-detail-preview").is_none());
                    assert!(row.try_find(format!("{display}-header")).is_none());
                    assert!(row.try_find("session-detail-leading-chevron").is_none());
                    assert!(row.try_find("session-detail-expand-affordance").is_none());
                    let payload = row.find(format!("{display}-payload-0-0"));
                    assert_eq!(payload.label(), Some(detail));
                    assert!(
                        row.try_find(format!("{display}-payload-0-1")).is_none(),
                        "no standalone summary and second raw payload"
                    );
                    row.find("session-detail-summary").bounds()
                });
                cx.update(|window, cx| window.click(format!("{display}-payload-0-0"), cx));
                draw(&p, cx);
                assert!(!expanded(&p, 0, 0, cx));
                assert_eq!(key(&p, 0, 0, cx), display);
                cx.update(|window, _| {
                    let row = window.within("session-row-0");
                    assert_eq!(row.find("session-detail-summary").bounds(), header);
                    assert!(row.find(format!("{display}-payload-0-0")).visible());
                });
            }
        }
    }
}

#[gpui_kit::test]
fn readable_markers_preserve_literal_markdown_selection_and_copy(cx: &mut TestAppContext) {
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    activate(&p, true, cx);
    let original = "# literal model/level\n```rust\n  value [unchanged]\n```";
    for kind in [
        crate::domain::MarkerKind::ModelChange,
        crate::domain::MarkerKind::ThinkingLevelChange,
    ] {
        install_source(
            &mut presentation_source,
            &r,
            vec![TimelineItem::Marker(TimelineMarker {
                id: "literal-marker".into(),
                kind,
                title: "Readable marker".into(),
                detail: Some(original.into()),
                state: None,
                raw: Some(json!({"detail":"different retained raw"})),
                source: crate::domain::TimelineSource::History,
            })],
            cx,
        );
        draw(&p, cx);
        let id = key(&p, 0, 0, cx);
        let bounds = cx.update(|w, cx| {
            p.read(cx).composer_focus_handle(cx).focus(w, cx);
            let row = w.within(id.clone());
            assert!(
                row.try_find(format!("{id}-payload-0-0-markdown-0"))
                    .is_none()
            );
            row.find("session-detail-expanded-content").bounds()
        });
        let start = gpui_kit::point(
            bounds.left() + gpui_kit::px(1.),
            bounds.top() + gpui_kit::px(9.),
        );
        let end = gpui_kit::point(
            bounds.right() - gpui_kit::px(1.),
            bounds.bottom() - gpui_kit::px(9.),
        );
        cx.simulate_mouse_down(
            start,
            gpui_kit::MouseButton::Left,
            gpui_kit::Modifiers::default(),
        );
        cx.simulate_mouse_move(
            end,
            Some(gpui_kit::MouseButton::Left),
            gpui_kit::Modifiers::default(),
        );
        cx.simulate_mouse_up(
            end,
            gpui_kit::MouseButton::Left,
            gpui_kit::Modifiers::default(),
        );
        draw(&p, cx);
        cx.update(|w, cx| {
            assert_eq!(
                gpui_kit::base::TextSelection::selected_text(w, cx),
                original
            )
        });
        cx.simulate_keystrokes("cmd-c");
        cx.update(|_, cx| {
            assert_eq!(
                cx.read_from_clipboard().and_then(|item| item.text()),
                Some(original.to_owned())
            )
        });
        assert!(!expanded(&p, 0, 0, cx));
    }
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
                        delta: minipi_domain::session::message::MessageDelta::ThinkingEnd {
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
                    super::super::presentation::DisplayBody::WorkDuration(_)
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
                    super::super::presentation::DisplayBody::Placeholder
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
                level: minipi_domain::session::message::ExtensionNotificationLevel::Warning,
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
                super::paint(&panel, cx);
            }
            let viewport_id = format!("{}-chain-viewport", group.disclosure());
            cx.update(|window, _| {
                let header = window.find("session-activity-group");
                assert_eq!(header.expanded(), Some(false));
                assert_eq!(
                    header.bounds().size.height,
                    super::super::information::DISCLOSURE_HEADER_HEIGHT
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
                super::paint(&panel, cx);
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
                assert!(viewport.size.height <= super::super::information::CHAIN_MAX_HEIGHT);
            });
        }
    }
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
                    super::super::rows::BUBBLE_PADDING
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
        let mut outer = super::super::composer::composer_spacing();
        let mut inner = super::super::composer::composer_input_frame(&tokens);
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
        p.notice = Some(super::super::SessionNotice::warning(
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
        minipi_domain::session::message::ExtensionNotificationLevel::Info,
        minipi_domain::session::message::ExtensionNotificationLevel::Warning,
        minipi_domain::session::message::ExtensionNotificationLevel::Error,
        minipi_domain::session::message::ExtensionNotificationLevel::Unknown("custom".into()),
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
                super::super::information::DISCLOSURE_HEADER_HEIGHT
            );
            assert!(row.try_find("session-detail-expanded-content").is_none());
        }
    });
    click(&p, 1, 0, cx);
    assert!(expanded(&p, 1, 0, cx));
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
fn raw_unknown_and_long_diagnostics_are_complete_without_disclosure(cx: &mut TestAppContext) {
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    let raw = "raw secret detail ".repeat(30);
    let diag = "diagnostic long detail ".repeat(30);
    install_source(
        &mut presentation_source,
        &r,
        vec![
            TimelineItem::Unknown(crate::domain::UnknownTimelineItem {
                source_entry_id: None,
                label: "raw event".into(),
                raw: json!({"payload":raw}),
                source: crate::domain::TimelineSource::Live,
            }),
            diagnostic(diag.clone(), DiagnosticOrigin::Unspecified),
        ],
        cx,
    );
    activate(&p, true, cx);
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(2400.), gpui_kit::px(1800.)));
    draw(&p, cx);
    for i in 0..2 {
        reveal_child(&p, i, 0, cx);
        let id = key(&p, i, 0, cx);
        cx.update(|w, _| {
            let row = w.within(id.clone());
            assert!(row.try_find(format!("{id}-header")).is_none());
            assert!(row.try_find("session-detail-leading-chevron").is_none());
            let full = row.find("session-detail-expanded-content");
            assert!(
                full.label()
                    .unwrap()
                    .contains(if i == 0 { &raw } else { &diag })
            );
        });
        cx.update(|w, cx| w.click(format!("{id}-payload-0-0"), cx));
        draw(&p, cx);
        assert!(!expanded(&p, i, 0, cx));
    }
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
            let mut body = super::super::information::render(
                &row,
                false,
                super::super::information::InformationStyle::new(
                    &tokens,
                    cx.theme().mono_font_family.clone(),
                    &p.read(cx).focus_handle,
                    None,
                ),
                &locale,
                std::rc::Rc::default(),
                super::super::information::FrameStamp::new(1, 0, 0),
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
fn long_tools_expand_while_long_diagnostics_are_always_complete(cx: &mut TestAppContext) {
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    install_source(
        &mut presentation_source,
        &r,
        vec![
            call("a", json!({"payload":"tool argument\n".repeat(60)})),
            diagnostic(
                "diagnostic line\n".repeat(60),
                DiagnosticOrigin::Unspecified,
            ),
        ],
        cx,
    );
    activate(&p, true, cx);
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(2400.), gpui_kit::px(2400.)));
    draw(&p, cx);
    for _ in 0..2 {
        let before = cx.update(|w, _| w.find("session-row-0").bounds().size.height);
        click(&p, 0, 0, cx);
        draw(&p, cx);
        let after = cx.update(|w, _| w.find("session-row-0").bounds().size.height);
        assert!(after > before);
        click(&p, 0, 0, cx);
        draw(&p, cx);
        assert!(!expanded(&p, 0, 0, cx));
    }
    cx.update(|w, _| {
        let row = w.within("session-row-1");
        assert!(row.try_find("session-detail-leading-chevron").is_none());
        assert_eq!(
            row.find("session-detail-expanded-content").label(),
            Some("diagnostic line\n".repeat(60).as_str())
        );
    });
}

#[gpui_kit::test]
fn diagnostic_retry_is_only_rendered_for_a_retryable_origin(cx: &mut TestAppContext) {
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    install_source(
        &mut presentation_source,
        &r,
        vec![
            diagnostic("model discovery failed", DiagnosticOrigin::ModelDiscovery),
            diagnostic("malformed record", DiagnosticOrigin::Unspecified),
        ],
        cx,
    );
    activate(&p, true, cx);
    draw(&p, cx);
    let retryable = key(&p, 0, 0, cx);
    let plain = key(&p, 1, 0, cx);
    cx.update(|w, _| {
        {
            let row = w.within(retryable.clone());
            let retry = row.find(format!("{retryable}-diagnostic-retry"));
            assert_eq!(retry.role(), Some(gpui_kit::Role::Button));
            assert_eq!(retry.label(), Some("Retry"));
            // The payload keeps its own single copy affordance; retry does not
            // replace or duplicate it.
            assert_eq!(
                row.find(format!("{retryable}-payload-0-0-copy")).label(),
                Some("Copy payload")
            );
        }
        // The plain origin gets no control at all.
        assert!(
            w.within(plain.clone())
                .try_find(format!("{plain}-diagnostic-retry"))
                .is_none()
        );
    });
}

#[gpui_kit::test]
fn diagnostic_retry_dispatches_the_settings_refresh_intent(cx: &mut TestAppContext) {
    let (mut source, r, p, cx) = setup_source(cx, 0);
    let intents = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let received = intents.clone();
    let submissions = std::rc::Rc::new(std::cell::Cell::new(0));
    let submitted = submissions.clone();
    p.update(cx, |panel, _| {
        panel.set_settings_sink(std::rc::Rc::new(move |id, intent, _| {
            received.borrow_mut().push((id.clone(), intent));
        }));
        panel.set_submit_sink(std::rc::Rc::new(move |_, _, _| {
            submitted.set(submitted.get() + 1);
            true
        }));
    });
    install_source(
        &mut source,
        &r,
        vec![diagnostic(
            "model discovery failed",
            DiagnosticOrigin::ModelDiscovery,
        )],
        cx,
    );
    activate(&p, true, cx);
    draw(&p, cx);
    let retry = key(&p, 0, 0, cx);
    cx.update(|window, cx| window.click(format!("{retry}-diagnostic-retry"), cx));
    cx.run_until_parked();
    assert_eq!(intents.borrow().len(), 1);
    assert_eq!(intents.borrow()[0].0.0, "session-probe");
    assert_eq!(intents.borrow()[0].1, SettingsIntent::Refresh);
    assert_eq!(submissions.get(), 0);
}

#[gpui_kit::test]
fn diagnostic_retry_is_disabled_while_a_settings_operation_is_pending(cx: &mut TestAppContext) {
    let (mut source, r, p, cx) = setup_source(cx, 0);
    let intents = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let received = intents.clone();
    p.update(cx, |panel, _| {
        panel.set_settings_sink(std::rc::Rc::new(move |_, intent, _| {
            received.borrow_mut().push(intent);
        }));
    });
    install_source(
        &mut source,
        &r,
        vec![diagnostic(
            "model discovery failed",
            DiagnosticOrigin::ModelDiscovery,
        )],
        cx,
    );
    source
        .resource
        .settings
        .begin(SettingsStage::Loading, std::time::Instant::now());
    source.publish(&r, cx);
    activate(&p, true, cx);
    draw(&p, cx);
    let retry = key(&p, 0, 0, cx);
    // The locked Button omits its native disabled flag; activation proves
    // suppression, as with the settings footer's pending retry.
    cx.update(|window, cx| window.click(format!("{retry}-diagnostic-retry"), cx));
    cx.run_until_parked();
    assert!(intents.borrow().is_empty());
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
                    super::super::information::DISCLOSURE_HEADER_HEIGHT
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
                    row_bounds.origin.x + super::super::information::BODY_INSET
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
                level: minipi_domain::session::message::ExtensionNotificationLevel::Info,
            },
            false,
        ),
        (
            TimelineItem::Notification {
                message: "Auto-compacted context during team run，保留完整信息。".repeat(12),
                level: minipi_domain::session::message::ExtensionNotificationLevel::Info,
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
                level: minipi_domain::session::message::ExtensionNotificationLevel::Warning,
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
                    let icon_width = super::super::information::SEMANTIC_ICON_SLOT;
                    assert_eq!(icon.bounds().size.width, icon_width);
                    let glyph = row.find("session-row-semantic-glyph");
                    assert_eq!(
                        glyph.bounds().size.width,
                        super::super::information::SEMANTIC_ICON_SIZE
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
                            super::super::information::SEMANTIC_ICON_SIZE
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
                                + super::super::information::DIRECT_LINE_HEIGHT / 2.;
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
                let super::super::presentation::DisplayBody::Prose { blocks, .. } =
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
                let super::super::presentation::DisplayBody::Information(info) =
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
    const SENTINEL: &str = "minipi-copy-sentinel";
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
fn terminal_selection_recovers_whitespace_and_does_not_toggle(cx: &mut TestAppContext) {
    selection_recovers_whitespace(cx, false);
}

#[gpui_kit::test]
fn thinking_selection_recovers_whitespace_and_does_not_toggle(cx: &mut TestAppContext) {
    selection_recovers_whitespace(cx, true);
}

fn selection_recovers_whitespace(cx: &mut TestAppContext, thought: bool) {
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    let original = if thought {
        "# Keep this heading literal\n  first  spaces\n\tsecond \"quote\"\n```rust\n  third [done]\n```"
    } else {
        "  first  spaces\n\tsecond \"quote\"\n  third [done]"
    };
    install_source(
        &mut presentation_source,
        &r,
        vec![TimelineItem::Message(NormalizedMessage::new(
            if thought {
                MessageRole::Assistant
            } else {
                MessageRole::BashExecution
            },
            vec![if thought {
                ContentBlock::Thinking(original.into())
            } else {
                ContentBlock::Text(original.into())
            }],
            if thought {
                json!({"role":"assistant","signature":"hidden"})
            } else {
                json!({"role":"bashExecution"})
            },
        ))],
        cx,
    );
    activate(&p, true, cx);
    draw(&p, cx);
    click(&p, 0, 0, cx);
    draw(&p, cx);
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
    cx.update(|w, cx| {
        assert!(p.read(cx).focus_handle.contains_focused(w, cx));
        assert!(!p.read(cx).composer_focus_handle(cx).is_focused(w));
        assert_eq!(
            gpui_kit::base::TextSelection::selected_text(w, cx),
            original
        )
    });
    cx.simulate_keystrokes("cmd-c");
    cx.update(|_, cx| {
        assert_eq!(
            cx.read_from_clipboard().and_then(|item| item.text()),
            Some(original.to_owned())
        )
    });
    assert!(expanded(&p, 0, 0, cx));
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
            delta: minipi_domain::session::message::MessageDelta::Thinking {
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
fn restore_is_verified_after_layout_and_user_navigation_cancels_old_request(
    cx: &mut TestAppContext,
) {
    // This test observes queued restores, so do not introduce a second
    // disclosure transaction while verifying the original request.
    fn draw(panel: &Entity<SessionPanel>, cx: &mut VisualTestContext) {
        for _ in 0..4 {
            super::paint(panel, cx);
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

fn scrollbar_restore_race(cx: &mut TestAppContext, drag: bool) {
    let (mut presentation_source, r, p, cx) = setup_source(cx, 120);
    presentation_source.resource.conversation_mut().timeline[0] =
        message(&"tall anchor line\n\n".repeat(300));
    presentation_source.publish(&r, cx);
    activate(&p, true, cx);
    draw(&p, cx);
    wheel_to_top(&p, cx);
    draw(&p, cx);
    p.update(cx, |p, cx| {
        p.transcript.scroller.update(cx, |s, cx| {
            s.scroll_to(
                gpui_kit::ListOffset {
                    item_ix: 0,
                    offset_in_item: gpui_kit::px(70.),
                },
                cx,
            );
        });
    });
    draw(&p, cx);
    let viewport = p.read_with(cx, |p, cx| p.transcript.scroller.read(cx).viewport_bounds());
    let thumb = gpui_kit::point(
        viewport.right() - gpui_kit::px(6.),
        viewport.top() + gpui_kit::px(20.),
    );
    cx.simulate_mouse_move(thumb, None, gpui_kit::Modifiers::default());
    draw(&p, cx);
    presentation_source
        .resource
        .conversation_mut()
        .timeline
        .insert(0, diagnostic("inserted", DiagnosticOrigin::Unspecified));
    presentation_source.publish(&r, cx);
    cx.update(|w, cx| w.draw(cx).clear(cx));
    assert!(p.read_with(cx, |p, _| p.transcript.restore_request.is_some()));
    let (before, epoch, notifications) = p.read_with(cx, |p, cx| {
        let s = p.transcript.scroller.read(cx);
        (
            s.logical_scroll_top(),
            s.navigation(),
            s.scroll_notifications(),
        )
    });
    let target = if drag {
        thumb
    } else {
        gpui_kit::point(thumb.x, viewport.top() + viewport.size.height * 0.3)
    };
    cx.simulate_mouse_down(
        target,
        gpui_kit::MouseButton::Left,
        gpui_kit::Modifiers::default(),
    );
    assert_eq!(
        p.read_with(cx, |p, cx| p.transcript.scroller.read(cx).navigation()),
        epoch + 1
    );
    if drag {
        cx.simulate_mouse_move(
            target + gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(1.)),
            Some(gpui_kit::MouseButton::Left),
            gpui_kit::Modifiers::default(),
        );
    }
    let moved = p.read_with(cx, |p, cx| {
        let s = p.transcript.scroller.read(cx);
        assert!(
            s.navigation() == epoch + if drag { 2 } else { 1 },
            "actual scrollbar input advances before next frame"
        );
        s.logical_scroll_top()
    });
    assert_eq!(
        moved.item_ix, before.item_ix,
        "movement stays in the same tall source row"
    );
    assert_ne!(moved.offset_in_item, before.offset_in_item);
    assert!(moved.offset_in_item > gpui_kit::px(0.));
    let released_at = if drag {
        target + gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(1.))
    } else {
        target
    };
    cx.simulate_mouse_up(
        released_at,
        gpui_kit::MouseButton::Left,
        gpui_kit::Modifiers::default(),
    );
    assert_eq!(
        p.read_with(cx, |p, cx| p.transcript.scroller.read(cx).navigation()),
        epoch + if drag { 3 } else { 1 }
    );
    let released = p.read_with(cx, |p, cx| {
        p.transcript.scroller.read(cx).logical_scroll_top()
    });
    for _ in 0..4 {
        cx.update(|w, cx| w.simulate_next_frame(cx));
        draw(&p, cx);
    }
    p.read_with(cx, |p, cx| {
        assert!(p.transcript.restore_request.is_none());
        let s = p.transcript.scroller.read(cx);
        assert!(
            s.scroll_notifications() > notifications,
            "notified retained scroller consumes the observer flag"
        );
        let actual = s.logical_scroll_top();
        assert_eq!(actual.item_ix, released.item_ix);
        assert_eq!(actual.offset_in_item, released.offset_in_item);
    });
}

#[gpui_kit::test]
fn scrollbar_thumb_cancels_same_row_pending_restore(cx: &mut TestAppContext) {
    scrollbar_restore_race(cx, true);
}

#[gpui_kit::test]
fn scrollbar_track_cancels_same_row_pending_restore(cx: &mut TestAppContext) {
    scrollbar_restore_race(cx, false);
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
        assert!(row.bounds.size.height > super::super::information::HEADER_HEIGHT);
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
            super::super::information::DISCLOSURE_HEADER_HEIGHT
        );
    });
    p.update(cx, |p, cx| {
        let group = p.transcript.activity_groups.borrow().parent(0).unwrap();
        p.toggle_activity_group(group, cx);
    });
    for _ in 0..4 {
        super::paint(&p, cx);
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
        super::super::information::DISCLOSURE_HEADER_HEIGHT + crate::theme::spacing::XS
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

#[gpui_kit::test]
fn valid_legacy_source_expansion_migrates_to_grouped_operation_and_stream_children(
    cx: &mut TestAppContext,
) {
    let (root, mut presentation_source, r, old, cx) = super::setup_with_source(cx, 0);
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

#[gpui_kit::test]
fn wide_markdown_table_stays_inside_the_reading_column(cx: &mut TestAppContext) {
    let (mut presentation_source, r, p, cx) = setup_source(cx, 0);
    activate(&p, true, cx);
    // One cell holds an unbreakable token wider than the column, and the prose
    // around the table must still wrap at the column rather than at the table.
    let long = "/Users/someone/Workspace/a-very-long-project-name/crates/ui/src/ui/sessions/panel/markdown.rs";
    let source = format!(
        "布局说明见下表：\n\n| 目录 | 角色 | 对应实验 |\n|---|---|---|\n| mr/ | MapReduce coordinator / worker / rpc | Lab 1 |\n| main/ | 多个独立入口 {long} | Lab 1 及历史入口 |\n| models1/ | kv.go, KV 语义模型 | Lab 2 |\n\n这一段文字应该按阅读列换行，而不是被上面的表格撑宽，因为表格的轨道宽度不应该参与文档的宽度测量。"
    );
    let table_span = source.find('|').expect("table start");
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
    for width in [1200., 360.] {
        cx.simulate_resize(gpui_kit::size(
            gpui_kit::px(width * 2.),
            gpui_kit::px(1600.),
        ));
        draw(&p, cx);
        cx.update(|w, _| {
            let column = w.find("session-reading-column-0").bounds();
            let markdown = w.find("session-message-prose").bounds();
            // The render area is the bounded row width, not a fit-content one, so
            // the table wraps inside it instead of measuring the document wider.
            let bounded = column.size.width - crate::theme::sizing::STREAM_CONTENT_INSET * 2.;
            assert_eq!(
                markdown.size.width, bounded,
                "window {width}: the Markdown render area must be the bounded row width"
            );
            assert!(
                w.try_find(("table", table_span)).is_none()
                    || w.find(("table", table_span)).bounds().size.width <= bounded,
                "window {width}: the table block measures wider than its render area"
            );
            assert!(
                markdown.size.width <= crate::theme::sizing::SESSION_CONTENT_MAX_WIDTH,
                "window {width}: markdown root measured {:?} wide, column {:?}",
                markdown.size,
                column.size
            );
            assert!(
                markdown.right() <= column.right() + gpui_kit::px(1.),
                "window {width}: markdown right {:?} passes the column right {:?}",
                markdown.right(),
                column.right()
            );
        });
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
