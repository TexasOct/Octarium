use std::time::Duration;

use gpui_kit::{
    AppContext as _, Context, IntoElement, ParentElement as _, Render, TestAppContext,
    VisualTestContext, Window, component::Root, div, test::TestWindowExt as _,
};

use super::CopyButton;

struct Harness;
impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().children([
            CopyButton::new("first", Some("  **原文**\n\t".into()), "复制内容"),
            CopyButton::new("second", Some("second".into()), "Copy second"),
            CopyButton::new("missing", None, "Copy missing"),
            CopyButton::new("empty", Some("".into()), "Copy empty"),
        ])
    }
}
fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
}
fn confirmed(cx: &mut VisualTestContext, id: &str) -> bool {
    cx.update(|window, _| {
        window
            .within(id.to_owned())
            .try_find("copy-confirmation")
            .is_some()
    })
}
fn advance(cx: &mut VisualTestContext, millis: u64) {
    cx.executor().advance_clock(Duration::from_millis(millis));
    draw(cx);
}
#[gpui_kit::test]
fn copy_confirms_for_one_second_restarts_and_keeps_controls_independent(cx: &mut TestAppContext) {
    crate::test_support::init_themed_app(cx);
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|_| Harness);
        Root::new(view, window, cx)
    });
    draw(cx);
    assert!(!confirmed(cx, "first"));
    cx.update(|window, cx| {
        assert_eq!(window.find("first").label(), Some("复制内容"));
        window.click("first", cx);
        assert_eq!(
            cx.read_from_clipboard().unwrap().text().unwrap(),
            "  **原文**\n\t"
        );
    });
    draw(cx);
    assert!(confirmed(cx, "first"));
    assert!(!confirmed(cx, "second"));
    advance(cx, 600);
    cx.update(|window, cx| window.click("first", cx));
    draw(cx);
    advance(cx, 600);
    assert!(
        confirmed(cx, "first"),
        "repeat activation restarts the deadline"
    );
    advance(cx, 399);
    assert!(confirmed(cx, "first"));
    advance(cx, 1);
    assert!(!confirmed(cx, "first"));
    cx.update(|window, cx| {
        window.click("missing", cx);
        assert_eq!(
            cx.read_from_clipboard().unwrap().text().unwrap(),
            "  **原文**\n\t"
        );
        window.click("empty", cx);
        assert_eq!(
            cx.read_from_clipboard()
                .and_then(|item| item.text())
                .unwrap_or_default(),
            ""
        );
    });
    draw(cx);
    assert!(!confirmed(cx, "missing"));
    assert!(confirmed(cx, "empty"));
    cx.update(|window, cx| {
        window.click("first", cx);
        window.press("enter", cx);
        assert_eq!(
            cx.read_from_clipboard().and_then(|item| item.text()),
            Some("  **原文**\n\t".into())
        );
        window.press("space", cx);
    });
    draw(cx);
    assert!(confirmed(cx, "first"));
    advance(cx, 1000);
    assert!(!confirmed(cx, "first"));
}
