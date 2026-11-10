//! Session-local feedback expires without changing drafts, focus or command state.
use gpui_kit::{TestAppContext, VisualTestContext, test::TestWindowExt as _};

use super::{
    Duration, Rc, activate, focus_composer, paint, setup, setup_ab, setup_with_root, visible_draft,
};

fn advance(cx: &mut VisualTestContext, duration: Duration) {
    cx.run_until_parked();
    cx.executor().advance_clock(duration);
    cx.run_until_parked();
}

#[gpui_kit::test]
fn busy_notice_expires_and_returns_space_to_the_transcript(cx: &mut TestAppContext) {
    let (_, panel, cx) = setup(cx, 40);
    activate(&panel, true, cx);
    focus_composer(&panel, cx);
    cx.update(|window, cx| window.input("unsent draft", cx));
    panel.update(cx, |panel, cx| {
        panel.show_command_failure("Busy".into(), cx)
    });
    paint(&panel, cx);
    let stream_height = panel.read_with(cx, |panel, cx| panel.stream_viewport(cx).size.height);
    cx.update(|window, _| {
        assert_eq!(window.find("session-notice").label(), Some("Busy"));
        assert!(window.find("session-notice").visible());
    });

    advance(cx, Duration::from_millis(4_999));
    paint(&panel, cx);
    cx.update(|window, _| assert!(window.try_find("session-notice").is_some()));
    advance(cx, Duration::from_millis(1));
    paint(&panel, cx);
    cx.update(|window, _| assert!(window.try_find("session-notice").is_none()));
    assert!(panel.read_with(cx, |panel, _| panel.command_notice_text().is_none()));
    assert!(panel.read_with(cx, |panel, cx| {
        panel.stream_viewport(cx).size.height > stream_height
    }));
    assert_eq!(visible_draft(&panel, cx), "unsent draft");
    // Dismissal must leave the retained textarea focused and editable.
    cx.update(|window, cx| window.input(" still editing", cx));
    assert_eq!(visible_draft(&panel, cx), "unsent draft still editing");
}

#[gpui_kit::test]
fn disconnected_and_refused_send_notices_expire_without_consuming_the_draft(
    cx: &mut TestAppContext,
) {
    for connected in [false, true] {
        let (resource, panel, cx) = setup(cx, 0);
        if connected {
            panel.update(cx, |panel, _| {
                panel.set_submit_sink(Rc::new(|_, _, _| false));
            });
        }
        activate(&panel, true, cx);
        focus_composer(&panel, cx);
        cx.update(|window, cx| {
            window.input("keep this draft", cx);
            window.press("enter", cx);
        });
        assert!(panel.read_with(cx, |panel, _| panel.notice.is_some()));
        advance(cx, Duration::from_secs(5));
        paint(&panel, cx);
        cx.update(|window, _| assert!(window.try_find("session-notice").is_none()));
        assert_eq!(visible_draft(&panel, cx), "keep this draft");
        assert_eq!(
            resource.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
            "keep this draft"
        );
    }
}

#[gpui_kit::test]
fn replacing_a_notice_restarts_its_full_lifetime_even_for_the_same_message(
    cx: &mut TestAppContext,
) {
    let (_, panel, cx) = setup(cx, 0);
    for replacement in ["Busy", "Another failure"] {
        panel.update(cx, |panel, cx| {
            panel.show_command_failure("Busy".into(), cx)
        });
        advance(cx, Duration::from_secs(4));
        panel.update(cx, |panel, cx| {
            panel.show_command_failure(replacement.into(), cx)
        });
        advance(cx, Duration::from_secs(1));
        assert_eq!(
            panel.read_with(cx, |panel, _| panel.command_notice_text()),
            Some(replacement.into()),
            "the previous timer must not clear the replacement"
        );
        advance(cx, Duration::from_millis(3_999));
        assert!(panel.read_with(cx, |panel, _| panel.notice.is_some()));
        advance(cx, Duration::from_millis(1));
        assert!(panel.read_with(cx, |panel, _| panel.notice.is_none()));
        assert!(panel.read_with(cx, |panel, _| panel.notice_dismissal.is_none()));
    }
}

#[gpui_kit::test]
fn successful_send_cancels_the_old_timeout_before_a_new_notice(cx: &mut TestAppContext) {
    let (_, panel, cx) = setup(cx, 0);
    panel.update(cx, |panel, _| {
        panel.set_submit_sink(Rc::new(|_, _, _| true))
    });
    activate(&panel, true, cx);
    focus_composer(&panel, cx);
    panel.update(cx, |panel, cx| {
        panel.show_command_failure("Busy".into(), cx)
    });
    advance(cx, Duration::from_secs(4));
    cx.update(|window, cx| {
        window.input("send this", cx);
        window.press("enter", cx);
    });
    assert_eq!(visible_draft(&panel, cx), "");
    assert!(panel.read_with(cx, |panel, _| {
        panel.notice.is_none() && panel.notice_dismissal.is_none()
    }));
    panel.update(cx, |panel, cx| {
        panel.show_command_failure("Busy".into(), cx)
    });
    advance(cx, Duration::from_secs(1));
    assert!(panel.read_with(cx, |panel, _| panel.notice.is_some()));
    advance(cx, Duration::from_secs(4));
    assert!(panel.read_with(cx, |panel, _| panel.notice.is_none()));
}

#[gpui_kit::test]
fn retained_panels_expire_independently_including_inactive_tabs(cx: &mut TestAppContext) {
    let (_, _, _, first, second, cx) = setup_ab(cx);
    first.update(cx, |panel, cx| {
        panel.show_command_failure("First".into(), cx)
    });
    advance(cx, Duration::from_secs(3));
    second.update(cx, |panel, cx| {
        panel.show_command_failure("Second".into(), cx)
    });
    activate(&first, false, cx);
    advance(cx, Duration::from_secs(2));
    assert!(first.read_with(cx, |panel, _| panel.notice.is_none()));
    assert_eq!(
        second.read_with(cx, |panel, _| panel.command_notice_text()),
        Some("Second".into())
    );
    activate(&first, true, cx);
    assert!(first.read_with(cx, |panel, _| panel.notice.is_none()));
    advance(cx, Duration::from_secs(3));
    assert!(second.read_with(cx, |panel, _| panel.notice.is_none()));
}

#[gpui_kit::test]
fn pending_dismissal_does_not_keep_a_removed_panel_alive(cx: &mut TestAppContext) {
    let (root, _, panel, cx) = setup_with_root(cx, 0);
    panel.update(cx, |panel, cx| {
        panel.show_command_failure("Busy".into(), cx)
    });
    cx.run_until_parked();
    let weak = panel.downgrade();
    root.update(cx, |root, cx| {
        root.panel = None;
        cx.notify();
    });
    cx.update(|window, cx| window.render_frame(cx));
    drop(panel);
    advance(cx, Duration::from_secs(6));
    assert!(weak.upgrade().is_none());
}
