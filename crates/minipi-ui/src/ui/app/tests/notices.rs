use super::TestAppContext;

#[gpui_kit::test]
fn shell_errors_stack_as_floating_toasts_and_dismiss_one_at_a_time(cx: &mut TestAppContext) {
    use crate::ui::test_support::app::init_themed_app;
    use gpui_kit::test::TestWindowExt as _;

    init_themed_app(cx);
    let (view, cx) = cx.add_window_view(crate::ui::test_support::app::new_isolated_app);
    view.update_in(cx, |view, window, cx| {
        view.saved.startup_metadata_request = None;
        view.saved.metadata_ready = true;
        view.saved.metadata = crate::persistence::UiStateV3::default();
        view.saved.persistence = None;
        view.shell.push_banner("first failure".to_owned());
        view.shell.push_banner("second failure".to_owned());
        // Identical messages collapse instead of stacking copies.
        view.shell.push_banner("first failure".to_owned());
        let _ = window;
        cx.notify();
    });
    cx.update(|window, cx| window.render_frame(cx));

    cx.update(|window, _| {
        assert!(window.find("shell-toasts").visible());
        assert!(window.find(("shell-toast-close", 1usize)).visible());
        assert!(window.find(("shell-toast-close", 2usize)).visible());
        assert!(window.try_find(("shell-toast-close", 3usize)).is_none());
    });

    cx.update(|window, cx| window.click(("shell-toast-close", 1usize), cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(("shell-toast-close", 1usize)).is_none());
        assert!(window.find(("shell-toast-close", 2usize)).visible());
    });
    view.read_with(cx, |view, _| {
        assert_eq!(view.shell.latest_banner(), Some("second failure"));
    });

    cx.update(|window, cx| window.click(("shell-toast-close", 2usize), cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find("shell-toasts").is_none(),
            "the last dismissal removes the stack"
        );
    });
    view.read_with(cx, |view, _| {
        assert!(view.shell.latest_banner().is_none());
    });
}
