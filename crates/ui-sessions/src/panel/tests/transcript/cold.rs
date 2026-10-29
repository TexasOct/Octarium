//! Inactive panels release rebuildable presentation caches and keep their place.
use std::time::Duration;

use gpui_kit::{ListOffset, px, test::TestWindowExt as _};

use super::super::{
    Entity, SessionPanel, TestAppContext, VisualTestContext, activate, focus_composer, paint,
    setup_source, visible_draft,
};

fn rows(panel: &Entity<SessionPanel>, cx: &mut VisualTestContext) -> usize {
    panel.read_with(cx, |panel, _| {
        panel.transcript.presentation.borrow().rows.len()
    })
}

fn scrolled_item(panel: &Entity<SessionPanel>, cx: &mut VisualTestContext) -> usize {
    panel.read_with(cx, |panel, cx| {
        panel
            .transcript
            .scroller
            .read(cx)
            .logical_scroll_top()
            .item_ix
    })
}

fn park(panel: &Entity<SessionPanel>, item_ix: usize, cx: &mut VisualTestContext) {
    panel.update(cx, |panel, cx| {
        panel.transcript.scroller.update(cx, |state, cx| {
            state.scroll_to(
                ListOffset {
                    item_ix,
                    offset_in_item: px(0.),
                },
                cx,
            );
        });
    });
    cx.run_until_parked();
    paint(panel, cx);
}

fn advance(cx: &mut VisualTestContext, duration: Duration) {
    cx.run_until_parked();
    cx.executor().advance_clock(duration);
    cx.run_until_parked();
}

#[gpui_kit::test]
fn cold_panel_releases_derived_caches_and_returns_to_the_same_reading_position(
    cx: &mut TestAppContext,
) {
    let (_source, resource, panel, cx) = setup_source(cx, 60);
    activate(&panel, true, cx);
    focus_composer(&panel, cx);
    cx.update(|window, cx| window.input("unsent draft", cx));
    paint(&panel, cx);
    assert_eq!(rows(&panel, cx), 60);

    park(&panel, 25, cx);
    let before = scrolled_item(&panel, cx);

    // A quick tab switch stays warm: the grace period has not elapsed.
    activate(&panel, false, cx);
    advance(cx, Duration::from_secs(29));
    paint(&panel, cx);
    assert_eq!(rows(&panel, cx), 60, "the warm window is preserved");
    assert!(panel.read_with(cx, |panel, _| panel.cold_reclaim.is_some()));

    // After the grace period the rebuildable projection is gone.
    advance(cx, Duration::from_secs(2));
    paint(&panel, cx);
    assert_eq!(rows(&panel, cx), 0);
    assert!(panel.read_with(cx, |panel, _| {
        panel.transcript.activity_groups.borrow().rows.is_empty()
    }));
    assert_eq!(
        panel.read_with(cx, |panel, cx| panel
            .transcript
            .scroller
            .read(cx)
            .item_count()),
        0,
        "the virtual list forgets rows with their projection"
    );
    // Retained owners are untouched: source data, drafts and disclosure state.
    assert!(resource.read_with(cx, |resource, _| resource.conversation().is_some()));

    // Reactivation rebuilds from the retained snapshot and restores the place.
    activate(&panel, true, cx);
    paint(&panel, cx);
    assert_eq!(rows(&panel, cx), 60);
    assert_eq!(scrolled_item(&panel, cx), before);
    assert!(!panel.read_with(cx, |panel, cx| {
        panel.transcript.scroller.read(cx).is_following_tail()
    }));
    assert_eq!(visible_draft(&panel, cx), "unsent draft");
    assert!(panel.read_with(cx, |panel, _| panel.cold_reclaim.is_none()));
}

#[gpui_kit::test]
fn cold_panel_at_the_tail_resumes_following_new_output(cx: &mut TestAppContext) {
    let (_source, _resource, panel, cx) = setup_source(cx, 40);
    activate(&panel, true, cx);
    paint(&panel, cx);
    assert!(panel.read_with(cx, |panel, cx| {
        panel.transcript.scroller.read(cx).is_following_tail()
    }));

    activate(&panel, false, cx);
    advance(cx, Duration::from_secs(31));
    assert_eq!(rows(&panel, cx), 0);

    activate(&panel, true, cx);
    paint(&panel, cx);
    assert_eq!(rows(&panel, cx), 40);
    assert!(
        panel.read_with(cx, |panel, cx| panel
            .transcript
            .scroller
            .read(cx)
            .is_following_tail()),
        "a reader parked at the tail keeps following after a cold reclaim"
    );
}

#[gpui_kit::test]
fn reactivation_within_the_grace_period_keeps_the_warm_projection(cx: &mut TestAppContext) {
    let (_source, _resource, panel, cx) = setup_source(cx, 20);
    activate(&panel, true, cx);
    paint(&panel, cx);
    let warm = panel.read_with(cx, |panel, _| {
        panel.transcript.presentation.borrow().revision
    });

    activate(&panel, false, cx);
    advance(cx, Duration::from_secs(10));
    activate(&panel, true, cx);
    paint(&panel, cx);
    advance(cx, Duration::from_secs(60));

    assert_eq!(rows(&panel, cx), 20);
    assert_eq!(
        panel.read_with(cx, |panel, _| panel
            .transcript
            .presentation
            .borrow()
            .revision),
        warm,
        "a warm panel is never rebuilt by the cancelled reclaim timer"
    );
}
