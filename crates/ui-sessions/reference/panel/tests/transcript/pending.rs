//! Pending pairing keeps intent, but stable visible candidates must stop polling.
use gpui_kit::{TestAppContext, test::TestWindowExt as _};

use super::{
    activate, call, diagnostic, draw, json, key, result, setup_source, wheel, wheel_to_top,
};

#[gpui_kit::test]
fn visible_pending_pair_stops_scheduling_frames_but_wheel_rearms_it(cx: &mut TestAppContext) {
    let (mut source, resource, panel, cx) = setup_source(cx, 120);
    source.resource.conversation_mut().timeline[0] = call("pending-id", json!({"path":"file"}));
    source.publish(&resource, cx);
    activate(&panel, true, cx);
    draw(&panel, cx);
    wheel_to_top(&panel, cx);
    draw(&panel, cx);
    source.resource.conversation_mut().timeline[1] = result("pending-id", "complete output");
    source.publish(&resource, cx);
    draw(&panel, cx);
    for _ in 0..8 {
        cx.update(|window, cx| {
            window.simulate_next_frame(cx);
            window.render_frame(cx);
        });
        cx.run_until_parked();
    }
    assert!(panel.read_with(cx, |panel, _| {
        panel.transcript.presentation.borrow().pending
    }));
    assert_ne!(key(&panel, 0, 0, cx), key(&panel, 1, 0, cx));
    let before = panel.read_with(cx, |panel, _| {
        (
            panel.transcript.scheduled_frames,
            panel.transcript.layout_renders.get(),
        )
    });
    for _ in 0..12 {
        cx.update(|window, cx| {
            window.simulate_next_frame(cx);
            window.render_frame(cx);
        });
        cx.run_until_parked();
    }
    assert_eq!(
        panel.read_with(cx, |panel, _| panel.transcript.scheduled_frames),
        before.0,
        "a stable visible pending pair must not reserve more automatic frames"
    );
    assert_eq!(
        panel.read_with(cx, |panel, _| panel.transcript.layout_renders.get()),
        before.1,
        "stable pending must not force new transcript compositions"
    );
    assert!(panel.read_with(cx, |panel, _| {
        panel.transcript.presentation.borrow().pending
    }));
    // Rem/viewport and activation changes must re-arm exactly bounded checks,
    // while preserving this still-visible pair and the paused reader.
    let scheduled = panel.read_with(cx, |panel, _| panel.transcript.scheduled_frames);
    cx.update(|window, _| window.set_rem_size(gpui_kit::px(18.)));
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(700.), gpui_kit::px(650.)));
    activate(&panel, false, cx);
    activate(&panel, true, cx);
    for _ in 0..8 {
        cx.update(|window, cx| {
            window.simulate_next_frame(cx);
            window.render_frame(cx);
        });
        cx.run_until_parked();
    }
    assert!(panel.read_with(cx, |panel, _| panel.transcript.scheduled_frames) > scheduled);
    assert!(panel.read_with(cx, |panel, _| {
        panel.transcript.presentation.borrow().pending
    }));
    let stable = panel.read_with(cx, |panel, _| panel.transcript.scheduled_frames);
    for _ in 0..8 {
        cx.update(|window, cx| {
            window.simulate_next_frame(cx);
            window.render_frame(cx);
        });
        cx.run_until_parked();
    }
    assert_eq!(
        panel.read_with(cx, |panel, _| panel.transcript.scheduled_frames),
        stable
    );
    wheel(&panel, -1200., cx);
    for _ in 0..6 {
        // Consume only callbacks and notifications produced by real input;
        // no forced refresh may mask a missing wake-up path.
        cx.update(|window, cx| {
            window.simulate_next_frame(cx);
        });
        cx.run_until_parked();
    }
    assert!(!panel.read_with(cx, |panel, _| {
        panel.transcript.presentation.borrow().pending
    }));
    assert_eq!(key(&panel, 0, 0, cx), key(&panel, 1, 0, cx));
    assert!(!panel.read_with(cx, |panel, cx| {
        panel.transcript.scroller.read(cx).is_following_tail()
    }));
}

#[gpui_kit::test]
fn exhausted_restore_waits_for_real_geometry_then_finishes_on_ordinary_render(
    cx: &mut TestAppContext,
) {
    let (mut source, resource, panel, cx) = setup_source(cx, 120);
    activate(&panel, true, cx);
    for _ in 0..4 {
        super::super::paint(&panel, cx);
    }
    panel.update(cx, |panel, cx| {
        panel.transcript.scroller.update(cx, |state, cx| {
            state.scroll_to(
                gpui_kit::ListOffset {
                    item_ix: 30,
                    offset_in_item: gpui_kit::px(7.),
                },
                cx,
            );
        });
    });
    for _ in 0..4 {
        super::super::paint(&panel, cx);
    }
    source.resource.conversation_mut().timeline.insert(
        0,
        diagnostic("new head", crate::domain::DiagnosticOrigin::Unspecified),
    );
    source.publish(&resource, cx);
    cx.update(|window, cx| window.draw(cx).clear(cx));
    panel.update(cx, |panel, cx| {
        assert!(panel.transcript.restore_request.is_some());
        panel.transcript.geometry.borrow_mut().clear();
        let revision = panel.transcript.activity_groups.borrow().revision;
        let navigation = panel.transcript.scroller.read(cx).navigation();
        let expanded = panel.transcript_disclosures();
        assert!(
            panel
                .transcript
                .validate_frame_restore(revision, navigation, &expanded, cx)
        );
        assert!(
            panel
                .transcript
                .validate_frame_restore(revision, navigation, &expanded, cx)
        );
        assert!(
            !panel
                .transcript
                .validate_frame_restore(revision, navigation, &expanded, cx)
        );
    });
    // Drain already queued callbacks while probes are unavailable. Merely
    // clearing frame_pending would leave a real callback able to mask the bug.
    for _ in 0..6 {
        panel.update(cx, |panel, _| {
            panel.transcript.geometry.borrow_mut().clear()
        });
        cx.update(|window, cx| window.simulate_next_frame(cx));
        cx.run_until_parked();
    }
    panel.update(cx, |panel, cx| {
        assert!(panel.transcript.restore_request.is_some());
        assert!(!panel.transcript.frame_pending);
        panel.transcript.geometry.borrow_mut().clear();
        assert!(
            panel.transcript.begin_frame(true, cx).is_none(),
            "exhausted missing geometry must not keep polling"
        );
    });
    for _ in 0..5 {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.simulate_next_frame(cx);
        });
        cx.run_until_parked();
    }
    panel.read_with(cx, |panel, _| {
        assert!(
            panel.transcript.restore_request.is_none(),
            "ordinary render must still complete a restore once geometry arrives"
        );
        assert!(panel.transcript.verified_anchor.is_some());
    });
}
