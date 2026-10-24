//! Focused tests for the retained transcript scroller: the full-width scroll
//! viewport, its shared reading column and the logical anchors that survive
//! pane and viewport changes.
//!
//! These drive the real production wheel and Jump controls on the stock `Root`
//! harness. A fixed-window pane resize keeps the window size constant while the
//! dock pane changes width, which is the case a window-sized geometry check
//! cannot see. A paused reader keeps its surviving source row; only the pixel
//! offset is clamped to the row re-measured at the new geometry.

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::component::StyledExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, Styled as _, TestAppContext, TestSupportExt as _, VisualTestContext, Window, div, px,
};

use super::super::layout::{self, ReadingColumn};
use super::super::{SessionPanel, SessionResource};
use super::{activate, message, paint_revealed as paint, summary};
use crate::resource::fixture::PresentationSource;

/// One session panel inside a dock pane whose width the test owns while the
/// window keeps its size.
struct PaneHarness {
    resource: Entity<SessionResource>,
    panel: Option<Entity<SessionPanel>>,
    pane_width: gpui_kit::Pixels,
}

impl Render for PaneHarness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .h_flex()
            .child(
                div()
                    .id("scroll-pane-left")
                    .test_support()
                    .w(self.pane_width)
                    .h_full()
                    .when_some(self.panel.clone(), |pane, panel| pane.child(panel)),
            )
            .child(
                div()
                    .id("scroll-pane-rest")
                    .test_support()
                    .flex_1()
                    .h_full(),
            )
    }
}

fn setup_pane(
    cx: &mut TestAppContext,
    timeline_rows: usize,
    pane_width: f32,
) -> (
    Entity<PaneHarness>,
    PresentationSource,
    Entity<SessionResource>,
    Entity<SessionPanel>,
    &mut VisualTestContext,
) {
    cx.update(gpui_kit::init);
    let created = Rc::new(RefCell::new(None));
    let captured = created.clone();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let harness = cx.new(|cx| PaneHarness {
            resource: cx.new(|_| SessionResource::new(summary("Scroll probe"))),
            panel: None,
            pane_width: px(pane_width),
        });
        *captured.borrow_mut() = Some(harness.clone());
        gpui_kit::component::Root::new(harness, window, cx)
    });
    let root = created
        .borrow_mut()
        .take()
        .expect("native Root creates the harness");
    let resource = root.read_with(cx, |harness, _| harness.resource.clone());
    let mut presentation_source =
        PresentationSource::new(resource.read_with(cx, |resource, _| resource.summary().clone()));
    {
        let timeline = &mut presentation_source.resource.conversation_mut().timeline;
        for index in 0..timeline_rows {
            timeline.push(message(&format!("timeline row {index}")));
        }
    }
    presentation_source.publish(&resource, cx);
    let panel = cx.update(|window, cx| {
        root.update(cx, |harness, cx| {
            let session_id = harness.resource.read(cx).session_id().clone();
            let panel =
                cx.new(|cx| SessionPanel::new(session_id, harness.resource.clone(), window, cx));
            harness.panel = Some(panel.clone());
            cx.notify();
            panel
        })
    });
    cx.run_until_parked();
    (root, presentation_source, resource, panel, cx)
}

fn draw(panel: &Entity<SessionPanel>, cx: &mut VisualTestContext) {
    for _ in 0..4 {
        paint(panel, cx);
    }
}

/// Advances real frames and repaints so a geometry change is observed and the
/// committed layout is re-read.
fn settle(panel: &Entity<SessionPanel>, cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, cx| {
            window.simulate_next_frame(cx);
        });
        cx.run_until_parked();
        draw(panel, cx);
    }
}

/// Resize the dock pane while the window keeps its size.
fn set_pane_width(harness: &Entity<PaneHarness>, width: f32, cx: &mut VisualTestContext) {
    harness.update(cx, |harness, cx| {
        harness.pane_width = px(width);
        cx.notify();
    });
    cx.run_until_parked();
}

fn wheel(panel: &Entity<SessionPanel>, delta: f32, cx: &mut VisualTestContext) {
    let viewport = panel.read_with(cx, |p, cx| p.transcript.scroller.read(cx).viewport_bounds());
    cx.simulate_event(gpui_kit::ScrollWheelEvent {
        position: viewport.center(),
        delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(
            gpui_kit::px(0.),
            gpui_kit::px(delta),
        )),
        ..Default::default()
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn anchor(panel: &Entity<SessionPanel>, cx: &mut VisualTestContext) -> (usize, gpui_kit::Pixels) {
    let top = panel.read_with(cx, |p, cx| {
        p.transcript.scroller.read(cx).logical_scroll_top()
    });
    (top.item_ix, top.offset_in_item)
}

fn viewport_changes(panel: &Entity<SessionPanel>, cx: &mut VisualTestContext) -> usize {
    panel.read_with(cx, |p, cx| {
        p.transcript.scroller.read(cx).viewport_changes()
    })
}

fn following_tail(panel: &Entity<SessionPanel>, cx: &mut VisualTestContext) -> bool {
    panel.read_with(cx, |p, cx| {
        p.transcript.scroller.read(cx).is_following_tail()
    })
}

#[gpui_kit::test]
fn scroll_viewport_spans_the_pane_while_the_column_stays_bounded(cx: &mut TestAppContext) {
    let (_harness, _presentation_source, _r, p, cx) = setup_pane(cx, 2, 700.);
    activate(&p, true, cx);
    for pane_width in [1200., 912., 470., 360.] {
        cx.simulate_resize(gpui_kit::size(px(pane_width), px(900.)));
        draw(&p, cx);
        cx.update(|window, _| {
            let pane = window.find("scroll-pane-left").bounds();
            let viewport = window.find("session-conversation").bounds();
            let column = window.find("session-reading-column-0").bounds();
            let expected = ReadingColumn::for_pane(pane.size.width);
            // The scroll region owns the full pane width; the reading column is
            // centred and bounded inside it.
            assert_eq!(viewport.size.width, pane.size.width, "pane {pane_width}");
            assert_eq!(viewport.origin.x, pane.origin.x, "pane {pane_width}");
            assert_eq!(
                column.size.width,
                expected.width(),
                "pane {pane_width}: column must equal the shared reading column"
            );
            assert!(column.size.width <= layout::MAX_COLUMN_WIDTH);
            assert!(
                (column.origin.x - pane.origin.x - expected.origin_x()).abs() <= px(1.),
                "pane {pane_width}: column origin {:?} pane {:?}",
                column.origin.x,
                pane.origin.x
            );
        });
    }
}

#[gpui_kit::test]
fn tail_mode_keeps_following_across_pane_resizes(cx: &mut TestAppContext) {
    let (harness, _presentation_source, _r, p, cx) = setup_pane(cx, 80, 800.);
    cx.simulate_resize(gpui_kit::size(px(1600.), px(700.)));
    activate(&p, true, cx);
    draw(&p, cx);
    assert!(following_tail(&p, cx));
    for width in [300., 1000., 200., 800.] {
        set_pane_width(&harness, width, cx);
        settle(&p, cx);
        assert!(
            following_tail(&p, cx),
            "pane {width} must keep following tail"
        );
        cx.update(|window, _| {
            let viewport = window.find("session-conversation").bounds();
            let last = window.find("session-reading-column-79").bounds();
            assert!(
                last.intersects(&viewport),
                "pane {width}: the last row must stay in the viewport"
            );
            // Zero last-row gap: only the list's own `py_2` bottom padding sits
            // below the final row.
            assert!(
                viewport.bottom() - last.bottom() <= px(9.),
                "pane {width}: trailing gap {:?}",
                viewport.bottom() - last.bottom()
            );
        });
    }
}

#[gpui_kit::test]
fn paused_reader_keeps_its_source_row_across_a_fixed_window_pane_resize(cx: &mut TestAppContext) {
    let (harness, _presentation_source, _r, p, cx) = setup_pane(cx, 200, 600.);
    cx.simulate_resize(gpui_kit::size(px(1600.), px(900.)));
    activate(&p, true, cx);
    draw(&p, cx);
    // Pause above the tail with the production wheel.
    for _ in 0..12 {
        wheel(&p, 120., cx);
    }
    draw(&p, cx);
    assert!(!following_tail(&p, cx));
    assert_eq!(viewport_changes(&p, cx), 0);
    let before = anchor(&p, cx);
    set_pane_width(&harness, 360., cx);
    settle(&p, cx);
    let after = anchor(&p, cx);
    assert_eq!(
        after.0, before.0,
        "the paused reader keeps its surviving source row"
    );
    assert!(!following_tail(&p, cx));
    assert!(
        viewport_changes(&p, cx) >= 1,
        "the fixed-window pane resize is observed as a viewport change"
    );
    let height = p.read_with(cx, |p, cx| {
        p.transcript
            .scroller
            .read(cx)
            .bounds_for_item(after.0)
            .map(|b| b.size.height)
    });
    if let Some(height) = height {
        assert!(
            after.1 <= height,
            "offset {:?} must stay within the surviving row {:?}",
            after.1,
            height
        );
    }
}

#[gpui_kit::test]
fn pending_restore_remeasures_after_a_fixed_window_pane_resize(cx: &mut TestAppContext) {
    let (harness, mut presentation_source, resource, panel, cx) = setup_pane(cx, 160, 600.);
    cx.simulate_resize(gpui_kit::size(px(1600.), px(900.)));
    activate(&panel, true, cx);
    settle(&panel, cx);
    for _ in 0..10 {
        wheel(&panel, 120., cx);
    }
    settle(&panel, cx);
    assert!(!following_tail(&panel, cx));
    let window_size = cx.update(|window, _| window.viewport_size());

    // A production resource update queues restoration of the paused source
    // row. Do not advance the frame that will verify its geometry yet.
    presentation_source
        .resource
        .conversation_mut()
        .timeline
        .insert(0, message("inserted before the paused source"));
    presentation_source.publish(&resource, cx);
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let key = panel.read_with(cx, |panel, _| {
        let request = panel
            .transcript
            .restore_request
            .as_ref()
            .expect("restore is queued");
        let (key, width) = request.source_layout();
        assert_eq!(width, px(600.));
        assert!(panel.transcript.verified_anchor.is_none());
        key
    });

    set_pane_width(&harness, 360., cx);
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(cx.update(|window, _| window.viewport_size()), window_size);
    assert_eq!(
        panel.read_with(cx, |panel, cx| panel
            .transcript
            .scroller
            .read(cx)
            .viewport_size()
            .width),
        px(360.)
    );
    cx.update(|window, cx| window.simulate_next_frame(cx));
    panel.read_with(cx, |panel, _| {
        let request = panel
            .transcript
            .restore_request
            .as_ref()
            .expect("new-width geometry still needs a painted frame");
        let (restored_key, width) = request.source_layout();
        assert_eq!(restored_key, key, "the source identity survives");
        assert_eq!(width, px(360.));
        if let Some(geometry) = panel.transcript.geometry.borrow().get(&key) {
            assert!(
                (geometry.bounds.size.width - ReadingColumn::for_pane(px(360.)).width()).abs()
                    < px(1.),
                "any repopulated anchor geometry belongs to the narrow layout"
            );
        }
    });

    settle(&panel, cx);
    panel.read_with(cx, |panel, cx| {
        let (verified_key, verified_offset) = panel
            .transcript
            .verified_anchor
            .expect("restoration is verified against the painted narrow layout");
        assert_eq!(verified_key, key);
        assert!(panel.transcript.restore_request.is_none());
        let scroller = panel.transcript.scroller.read(cx);
        let actual = scroller.logical_scroll_top();
        assert_eq!(actual.item_ix, verified_offset.item_ix);
        assert_eq!(actual.offset_in_item, verified_offset.offset_in_item);
        assert_eq!(
            panel.transcript.activity_groups.borrow().rows[actual.item_ix].key,
            key
        );
        assert_eq!(scroller.viewport_size().width, px(360.));
        assert!(!scroller.is_following_tail());
    });
}

#[gpui_kit::test]
fn pane_resize_clamps_an_out_of_range_offset_to_the_surviving_row(cx: &mut TestAppContext) {
    let (harness, _presentation_source, _r, p, cx) = setup_pane(cx, 60, 600.);
    cx.simulate_resize(gpui_kit::size(px(1600.), px(900.)));
    activate(&p, true, cx);
    draw(&p, cx);
    p.update(cx, |p, cx| {
        p.transcript.scroller.update(cx, |s, cx| {
            s.scroll_to(
                gpui_kit::ListOffset {
                    item_ix: 20,
                    offset_in_item: px(0.),
                },
                cx,
            );
        });
    });
    draw(&p, cx);
    let height = p.read_with(cx, |p, cx| {
        p.transcript
            .scroller
            .read(cx)
            .bounds_for_item(20)
            .map(|b| b.size.height)
    });
    // Force an offset past the row so the reflow clamp has work to do.
    p.update(cx, |p, cx| {
        p.transcript.scroller.update(cx, |s, cx| {
            s.scroll_to(
                gpui_kit::ListOffset {
                    item_ix: 20,
                    offset_in_item: px(100.),
                },
                cx,
            );
        });
    });
    draw(&p, cx);
    assert_eq!(anchor(&p, cx), (20, px(100.)));
    set_pane_width(&harness, 601., cx);
    settle(&p, cx);
    let after = anchor(&p, cx);
    assert_eq!(after.0, 20, "the source row survives the reflow");
    assert_eq!(
        after.1,
        height.expect("measured anchor row"),
        "the offset is clamped to the re-measured row height"
    );
}

#[gpui_kit::test]
fn repeated_pane_width_changes_keep_the_same_source_row(cx: &mut TestAppContext) {
    let (harness, _presentation_source, _r, p, cx) = setup_pane(cx, 150, 700.);
    cx.simulate_resize(gpui_kit::size(px(1600.), px(900.)));
    activate(&p, true, cx);
    draw(&p, cx);
    for _ in 0..10 {
        wheel(&p, 150., cx);
    }
    draw(&p, cx);
    let anchor_item = anchor(&p, cx).0;
    assert!(!following_tail(&p, cx));
    for width in [1200., 470., 900., 360., 1200., 600.] {
        set_pane_width(&harness, width, cx);
        settle(&p, cx);
        assert_eq!(
            anchor(&p, cx).0,
            anchor_item,
            "pane {width}: the source row is stable across repeated width changes"
        );
        assert!(!following_tail(&p, cx));
        cx.update(|window, _| {
            let pane = window.find("scroll-pane-left").bounds();
            let column = window
                .find(format!("session-reading-column-{anchor_item}"))
                .bounds();
            assert_eq!(
                column.size.width,
                ReadingColumn::for_pane(pane.size.width).width(),
                "pane {width}: the reading column tracks the actual pane"
            );
        });
    }
}

#[gpui_kit::test]
fn expanded_section_anchor_survives_width_reflow(cx: &mut TestAppContext) {
    let (harness, mut presentation_source, r, p, cx) = setup_pane(cx, 0, 600.);
    presentation_source.resource.conversation_mut().timeline =
        vec![crate::domain::TimelineItem::Message(
            crate::pi::protocol::NormalizedMessage::new(
                crate::pi::protocol::MessageRole::Assistant,
                vec![crate::pi::protocol::ContentBlock::ToolCall {
                    id: "wide".into(),
                    name: "read".into(),
                    arguments: serde_json::json!({ "path": "notes.txt" }),
                    argument_buffer: String::new(),
                }],
                serde_json::json!({ "role": "assistant" }),
            ),
        )];
    presentation_source.publish(&r, cx);
    cx.run_until_parked();
    activate(&p, true, cx);
    draw(&p, cx);
    let display = p.read_with(cx, |p, _| {
        p.transcript.presentation.borrow().rows[0].key.disclosure()
    });
    cx.update(|window, cx| window.click(format!("{display}-header"), cx));
    draw(&p, cx);
    assert!(r.read_with(cx, |r, _| r.is_expanded(&display)));
    p.update(cx, |p, cx| {
        p.transcript.scroller.update(cx, |s, cx| {
            s.scroll_to(
                gpui_kit::ListOffset {
                    item_ix: 1,
                    offset_in_item: px(0.),
                },
                cx,
            );
        });
    });
    draw(&p, cx);
    let before = anchor(&p, cx);
    for width in [360., 1200., 470.] {
        set_pane_width(&harness, width, cx);
        settle(&p, cx);
        assert!(
            r.read_with(cx, |r, _| r.is_expanded(&display)),
            "pane {width}: the expanded subsection stays expanded"
        );
        assert_eq!(
            anchor(&p, cx).0,
            before.0,
            "pane {width}: the expanded row stays the anchor"
        );
    }
}

#[gpui_kit::test]
fn available_viewport_height_change_keeps_the_paused_anchor(cx: &mut TestAppContext) {
    let (_harness, _presentation_source, _r, p, cx) = setup_pane(cx, 120, 700.);
    cx.simulate_resize(gpui_kit::size(px(1000.), px(900.)));
    activate(&p, true, cx);
    draw(&p, cx);
    for _ in 0..10 {
        wheel(&p, 120., cx);
    }
    draw(&p, cx);
    let before = anchor(&p, cx);
    let tall = p.read_with(cx, |p, cx| {
        p.transcript.scroller.read(cx).viewport_size().height
    });
    cx.simulate_resize(gpui_kit::size(px(1000.), px(520.)));
    settle(&p, cx);
    let after = anchor(&p, cx);
    assert_eq!(
        after.0, before.0,
        "the anchor row survives a shorter viewport"
    );
    assert!(!following_tail(&p, cx));
    let short = p.read_with(cx, |p, cx| {
        p.transcript.scroller.read(cx).viewport_size().height
    });
    assert!(
        short < tall,
        "the viewport actually shrank: {short:?} !< {tall:?}"
    );
}

#[gpui_kit::test]
fn jump_latest_after_a_resize_resumes_tail(cx: &mut TestAppContext) {
    let (harness, _presentation_source, _r, p, cx) = setup_pane(cx, 120, 600.);
    cx.simulate_resize(gpui_kit::size(px(1200.), px(700.)));
    activate(&p, true, cx);
    draw(&p, cx);
    for _ in 0..10 {
        wheel(&p, 120., cx);
    }
    draw(&p, cx);
    set_pane_width(&harness, 500., cx);
    settle(&p, cx);
    assert!(!following_tail(&p, cx));
    let button: gpui_kit::ElementId = (
        gpui_kit::ElementId::from("session-conversation-list"),
        "jump-to-latest",
    )
        .into();
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(250));
    cx.run_until_parked();
    draw(&p, cx);
    cx.update(|window, cx| window.click(button.clone(), cx));
    settle(&p, cx);
    assert!(
        following_tail(&p, cx),
        "Jump latest after a resize resumes tail following"
    );
    cx.update(|window, _| {
        let viewport = window.find("session-conversation").bounds();
        let last = window.find("session-reading-column-119").bounds();
        assert!(last.intersects(&viewport));
    });
}

#[test]
fn reading_column_arithmetic_matches_the_scroller_derivation() {
    // The scroller resolves its column through the shared `ReadingColumn`, so a
    // zero or fractional viewport clamps exactly like the foundation.
    assert_eq!(ReadingColumn::for_pane(px(0.)).width(), px(0.));
    assert_eq!(ReadingColumn::for_pane(px(-10.)).width(), px(0.));
    assert_eq!(
        ReadingColumn::for_pane(px(400.)).width(),
        px(400.) - layout::GUTTER * 2.
    );
    assert_eq!(
        ReadingColumn::for_pane(px(1200.)).width(),
        layout::MAX_COLUMN_WIDTH
    );
}
