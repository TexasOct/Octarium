//! Virtual-window tests for the outer shell and dock allocation.
//!
//! The shell splits the window into three resizable panes and hands the center
//! pane to the dock; the dock then insets its card and gives the active panel
//! that card's content box. These tests drive the real `AppView` inside a stock
//! `Root` and assert the SessionPanel's rendered allocation against its own dock
//! card: at the default window, after a divider drag at a fixed window size, in
//! a short window with both side panes visible, and while the files pane opens
//! and closes. The measurements come from actual rendered element bounds, not
//! from the resizable state's recorded sizes.

use super::{
    AppView, TestAppContext, UiStateV3, VisualTestContext, mount_test_session_dock,
    open_idle_session,
};
use crate::ui::test_support::app::init_themed_app;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Bounds, Entity, Pixels, Window, px};

/// The dock card's inset from the dock area on the sides it paints: the tab
/// group's frame applies `spacing::XS` inside the shell wrapper's `spacing::XS`.
const CARD_INSET: Pixels = px(4.);

/// Fractional layout results are compared with a sub-pixel tolerance.
const EPSILON: Pixels = px(0.5);

fn assert_close(left: Pixels, right: Pixels, what: &str) {
    assert!(
        (left - right).as_f32().abs() <= EPSILON.as_f32(),
        "{what}: {left:?} != {right:?}"
    );
}

/// The center pane's dock area, its card, and the active SessionPanel's
/// transcript region, all read from the last rendered frame.
#[derive(Clone, Copy, Debug)]
struct Allocation {
    /// The dock area inside the center pane (`dock-area`).
    area: Bounds<Pixels>,
    /// The card the dock draws for its active panel (`active-panel`). The
    /// SessionPanel is positioned against this box on every side.
    card: Bounds<Pixels>,
    /// The transcript region of the mounted SessionPanel (`session-conversation`).
    conversation: Bounds<Pixels>,
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}

fn read_allocation(window: &mut Window) -> Allocation {
    let mut layout = window.within("main-layout");
    let area = layout
        .within(("resizable-panel", 1usize))
        .find("dock-area")
        .bounds();
    let mut layout = window.within("main-layout");
    let dock = layout.within("dock-area");
    Allocation {
        area,
        card: dock.find("active-panel").bounds(),
        conversation: dock.find("session-conversation").bounds(),
    }
}

/// One frame's contract: the mounted panel never leaves its card, and the card
/// owns exactly the pane content box the shell allocated to the dock.
fn assert_card_owns_the_pane(allocation: &Allocation, context: &str) {
    let Allocation {
        area,
        card,
        conversation,
    } = *allocation;
    // The card is the dock area inset by `spacing::XS` on the three sides it
    // paints: left/right always, and the bottom because the card paints the
    // strip below the transcript.
    assert_close(card.left(), area.left() + CARD_INSET, context);
    assert_close(card.right(), area.right() - CARD_INSET, context);
    assert_close(card.bottom(), area.bottom() - CARD_INSET, context);
    assert_close(card.size.width, area.size.width - CARD_INSET * 2.0, context);
    // The transcript stays inside the card on every side and spans the card's
    // full content width: no guessed scrollbar gutter narrows it and no content
    // widens it past the card.
    assert!(
        conversation.left() >= card.left() - EPSILON,
        "{context}: transcript starts left of its card: {conversation:?} vs {card:?}"
    );
    assert!(
        conversation.right() <= card.right() + EPSILON,
        "{context}: transcript ends right of its card: {conversation:?} vs {card:?}"
    );
    assert!(
        conversation.top() >= card.top() - EPSILON,
        "{context}: transcript starts above its card: {conversation:?} vs {card:?}"
    );
    assert!(
        conversation.bottom() <= card.bottom() + EPSILON,
        "{context}: transcript ends below its card: {conversation:?} vs {card:?}"
    );
    assert_close(
        conversation.size.width,
        card.size.width,
        &format!("{context}: panel width"),
    );
}

/// Mounts an idle session against a real selected test workspace, so the center
/// branch renders the live dock rather than a placeholder.
///
/// The panel preferences are pinned here instead of read from whatever the
/// machine happens to have persisted, so the rendered pane widths are the same
/// on every run.
fn mount_session(
    cx: &mut TestAppContext,
) -> (tempfile::TempDir, Entity<AppView>, &mut VisualTestContext) {
    init_themed_app(cx);
    let directory = tempfile::tempdir().unwrap();
    let (view, cx) = cx.add_window_view(AppView::new);
    view.update_in(cx, |view, _, _| {
        view.saved.startup_metadata_request = None;
        view.saved.metadata_ready = true;
        view.saved.metadata = UiStateV3::default();
        view.saved.persistence = None;
        view.shell.shell_panels.session_width = 280.;
        view.shell.shell_panels.workspace_width = 320.;
        view.shell.shell_panels.session_visible = true;
        view.shell.shell_panels.workspace_visible = false;
    });
    let first = open_idle_session(&view, cx, directory.path().to_path_buf(), "first");
    mount_test_session_dock(&view, cx);
    view.update_in(cx, |view, window, cx| {
        view.select_session(first, window, cx)
    });
    (directory, view, cx)
}

#[gpui_kit::test]
fn session_panel_is_bounded_by_its_dock_card(cx: &mut TestAppContext) {
    let (_directory, _view, cx) = mount_session(cx);
    settle(cx);
    cx.update(|window, app| {
        window.render_frame(app);
        let allocation = read_allocation(window);
        assert_card_owns_the_pane(&allocation, "default window");
        // The transcript is given real space, not a collapsed strip.
        assert!(allocation.conversation.size.height > px(100.));
    });
}

#[gpui_kit::test]
fn dragging_the_divider_at_a_fixed_window_keeps_the_panel_inside_its_card(cx: &mut TestAppContext) {
    let (_directory, view, cx) = mount_session(cx);
    settle(cx);
    let before = cx.update(|window, app| {
        window.render_frame(app);
        read_allocation(window)
    });
    assert_card_owns_the_pane(&before, "before drag");

    // Drag the left divider inward at a fixed window size. The window never
    // changes, so the conversation pane is the only source of the new width.
    let rail = view.read_with(cx, |view, cx| {
        view.shell.main_layout.read(cx).sizes()[0].as_f32()
    });
    cx.update(|window, cx| {
        window.drag(
            gpui_kit::point(px(rail), px(500.)),
            gpui_kit::point(px(rail + 200.), px(500.)),
            cx,
        );
    });
    cx.run_until_parked();
    settle(cx);
    let after = cx.update(|window, app| {
        window.render_frame(app);
        read_allocation(window)
    });
    assert_card_owns_the_pane(&after, "after drag");
    assert!(
        after.card.size.width < before.card.size.width,
        "dragging the divider inward must give the dock card the narrower pane: {:?} -> {:?}",
        before.card.size.width,
        after.card.size.width
    );
    assert!(
        after.card.left() > before.card.left(),
        "the card origin must follow the moved pane",
    );
}

#[gpui_kit::test]
fn a_short_window_with_both_side_panes_keeps_the_panel_inside_its_card(cx: &mut TestAppContext) {
    let (_directory, view, cx) = mount_session(cx);
    view.update_in(cx, |view, _, _| {
        view.shell.shell_panels.workspace_visible = true;
    });
    settle(cx);

    // A window that still fits the three panes' minimums, but is far shorter
    // and narrower than the default. The dock card must track the real pane and
    // the transcript must stay inside the card.
    cx.simulate_resize(gpui_kit::size(px(1000.), px(520.)));
    settle(cx);
    cx.update(|window, app| {
        window.render_frame(app);
        let allocation = read_allocation(window);
        assert_card_owns_the_pane(&allocation, "short window");
        assert!(
            allocation.card.bottom() <= window.viewport_size().height,
            "the dock card must stay inside the window's height"
        );
    });

    // Re-widen the window and confirm the card tracks the growth again.
    cx.simulate_resize(gpui_kit::size(px(1920.), px(1080.)));
    settle(cx);
    cx.update(|window, app| {
        window.render_frame(app);
        let allocation = read_allocation(window);
        assert_card_owns_the_pane(&allocation, "restored window");
        assert!(
            allocation.conversation.size.height > window.viewport_size().height / 4.0,
            "the transcript must take a real share of the restored window"
        );
    });
}

#[gpui_kit::test]
fn opening_and_closing_the_files_pane_reallocates_the_card(cx: &mut TestAppContext) {
    let (_directory, view, cx) = mount_session(cx);
    settle(cx);
    let hidden = cx.update(|window, app| {
        window.render_frame(app);
        read_allocation(window)
    });
    assert_card_owns_the_pane(&hidden, "files hidden");

    // Opening the right pane takes its width out of the center pane, so the
    // dock card must shrink by exactly that amount and the transcript must stay
    // inside the narrower card.
    view.update_in(cx, |view, _, _| {
        view.shell.shell_panels.workspace_visible = true;
    });
    settle(cx);
    let shown = cx.update(|window, app| {
        window.render_frame(app);
        read_allocation(window)
    });
    assert_card_owns_the_pane(&shown, "files shown");
    assert!(
        shown.card.size.width < hidden.card.size.width,
        "opening the files pane must hand the dock a narrower pane: {:?} -> {:?}",
        hidden.card.size.width,
        shown.card.size.width
    );
    assert!(
        shown.card.right() < hidden.card.right(),
        "the card's right edge must follow the pane's new boundary"
    );

    // Closing it returns the card to the original pane width.
    view.update_in(cx, |view, _, _| {
        view.shell.shell_panels.workspace_visible = false;
    });
    settle(cx);
    let restored = cx.update(|window, app| {
        window.render_frame(app);
        read_allocation(window)
    });
    assert_card_owns_the_pane(&restored, "files hidden again");
    assert_close(
        restored.card.size.width,
        hidden.card.size.width,
        "closing the files pane restores the dock card's pane width",
    );
}
