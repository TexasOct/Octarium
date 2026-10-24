use super::super::{ShellLabels, ShellSlots, ShellView};
use super::support::Child;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, TestAppContext};

#[gpui_kit::test]
fn retained_slots_survive_drawer_toggle(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        minipi_ui_theme::register_themes(cx);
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
