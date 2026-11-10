use gpui_kit::{AppContext as _, TestAppContext, test::TestWindowExt as _};

use super::{
    super::{ShellLabels, ShellSlots, ShellView},
    support::Child,
};

#[gpui_kit::test]
fn root_keyboard_path_keeps_settings_and_retained_focus_after_hydration(cx: &mut TestAppContext) {
    use std::{cell::Cell, rc::Rc};

    use super::super::ShellAction;
    let (view, cx) = super::support::bare_shell(cx);
    let opened = Rc::new(Cell::new(false));
    let sink = opened.clone();
    let _subscription = cx.update(|_, cx| {
        cx.subscribe(&view, move |_, action: &ShellAction, _| {
            if matches!(action, ShellAction::OpenSettings) {
                sink.set(true);
            }
        })
    });
    let (focus, navigator, center) = view.read_with(cx, |view, _| {
        (
            view.focus.clone(),
            view.slots.navigator.entity_id(),
            view.slots.center.entity_id(),
        )
    });
    view.update(cx, |view, cx| {
        view.hydrate_slots(view.slots.clone(), cx);
        view.set_chrome_project(Some("A real project".into()), cx);
        view.set_chrome_title("A real workspace".into(), cx);
    });
    cx.update(|window, cx| {
        focus.focus(window, cx);
        window.render_frame(cx);
        for _ in 0..8 {
            if window.find("open-settings").focused() == Some(true) {
                break;
            }
            window.press("tab", cx);
            window.render_frame(cx);
        }
        assert_eq!(window.find("open-settings").focused(), Some(true));
        window.press("enter", cx);
    });
    assert!(opened.get());
    view.read_with(cx, |view, _| {
        assert_eq!(view.focus, focus);
        assert_eq!(view.slots.navigator.entity_id(), navigator);
        assert_eq!(view.slots.center.entity_id(), center);
    });
}

#[gpui_kit::test]
fn retained_slots_survive_drawer_toggle(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        octarium_ui_theme::register_themes(cx);
    });
    let (view, cx) = cx.add_window_view(|_, cx| {
        let navigator = cx.new(|_| Child).into();
        let center = cx.new(|_| Child).into();
        ShellView::new(
            ShellSlots {
                navigator,
                center,
                workspace: None,
            },
            ShellLabels {
                sessions: "Sessions".into(),
                files: "Files".into(),
                settings: "Settings".into(),
                dismiss: "Dismiss".into(),
                new_session: "New session".into(),
                subagents: "Subagents".into(),
            },
            cx,
        )
    });
    let identity = view.read_with(cx, |v, _| v.slots.navigator.entity_id());
    view.update(cx, |v, cx| {
        let layout = v.layout.entity_id();
        let focus = v.focus.clone();
        v.hydrate_slots(v.slots.clone(), cx);
        v.hydrate_labels(v.labels.clone(), cx);
        v.adopt_panel_preferences(v.panel_preferences(), cx);
        v.show_notice(crate::NoticeKind::Info, "temporary".into(), cx);
        let temporary = v.notices.notices[0].id;
        v.dismiss_notice(temporary, cx);
        v.clear_notices(cx);
        // Original toast IDs below remain an independent fresh fixture.
        v.notices = Default::default();
        assert_eq!(v.layout.entity_id(), layout);
        assert_eq!(v.focus, focus);
        assert_eq!(v.slots.navigator.entity_id(), identity);
    });
    view.update(cx, |v, cx| {
        v.notices.push_banner("first failure".into());
        v.notices.push_banner("second failure".into());
        cx.notify();
    });
    cx.update(|window, cx| window.render_frame(cx));
    cx.update(|window, cx| window.click("toggle-sessions", cx));
    cx.update(|window, cx| window.render_frame(cx));
    view.read_with(cx, |v, _| {
        assert!(!v.panels.session_visible);
        assert_eq!(v.slots.navigator.entity_id(), identity);
    });
    cx.update(|window, cx| window.click(("shell-toast-close", 1usize), cx));
    cx.update(|window, cx| window.render_frame(cx));
    view.read_with(cx, |v, _| {
        assert_eq!(v.notices.notices.len(), 1);
        assert_eq!(v.notices.latest_banner(), Some("second failure"));
        assert_eq!(v.slots.navigator.entity_id(), identity);
    });
    cx.update(|window, cx| window.click(("shell-toast-close", 2usize), cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find("shell-toasts").is_none(),
            "empty overlay must not intercept pane input"
        );
    });
    view.read_with(cx, |v, _| assert!(v.notices.latest_banner().is_none()));
}
