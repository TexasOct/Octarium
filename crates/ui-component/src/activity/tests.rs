use gpui_kit::{
    Context, IntoElement, ParentElement as _, Render, TestAppContext, Window, div,
    test::TestWindowExt as _,
};

use crate::test_support::init_themed_app;

struct Harness {
    pulse: bool,
}
impl Render for Harness {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().child(super::dot(
            "activity",
            "工作中",
            octarium_ui_theme::MaterialTokens::current(cx).tertiary,
            self.pulse,
        ))
    }
}

#[gpui_kit::test]
fn pulse_is_accessible_and_stops_scheduling_for_reduced_motion_or_steady_state(
    cx: &mut TestAppContext,
) {
    init_themed_app(cx);
    let (view, cx) = cx.add_window_view(|_, _| Harness { pulse: true });
    cx.update(|window, cx| {
        cx.set_reduce_motion(false);
        window.render_frame(cx);
        assert_eq!(window.find("activity").label(), Some("工作中"));
        assert!(window.find("activity").visible());
        assert!(window.simulate_next_frame(cx) > 0);
        cx.set_reduce_motion(true);
        window.simulate_next_frame(cx);
        window.render_frame(cx);
        assert!(window.find("activity").visible());
        assert_eq!(window.simulate_next_frame(cx), 0);
    });
    view.update(cx, |view, cx| {
        view.pulse = false;
        cx.set_reduce_motion(false);
        cx.notify();
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(window.simulate_next_frame(cx), 0);
        assert!(window.find("activity").visible());
    });
}
