use gpui_kit::{
    AppContext as _, Context, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    Styled as _, TestAppContext, Window,
    component::{Root, StyledExt as _},
    div,
    test::TestWindowExt as _,
};

use super::PaneSelection;

struct Harness {
    panes: [PaneSelection; 2],
}
impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .h_flex()
            .children(self.panes.iter().enumerate().map(|(ix, pane)| {
                pane.wrap(
                    div()
                        .id(if ix == 0 { "left" } else { "right" })
                        .w_1_2()
                        .h_full()
                        .child(crate::clipboard::CopyButton::new(
                            "copy",
                            Some(if ix == 0 {
                                "left".into()
                            } else {
                                "right".into()
                            }),
                            "Copy",
                        )),
                )
            }))
    }
}
#[gpui_kit::test]
fn first_press_in_another_pane_activates_once_and_keeps_feedback_local(cx: &mut TestAppContext) {
    crate::test_support::init_themed_app(cx);
    let (_, cx) = cx.add_window_view(|window, cx| {
        let panes = [
            PaneSelection::new(window, cx),
            PaneSelection::new(window, cx),
        ];
        Root::new(cx.new(|_| Harness { panes }), window, cx)
    });
    for _ in 0..3 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
    for pane in ["right", "left", "right"] {
        cx.update(|window, cx| window.within(pane).click("copy", cx));
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert_eq!(
                cx.read_from_clipboard().and_then(|item| item.text()),
                Some(pane.into())
            );
            assert!(
                window
                    .within(pane)
                    .within("copy")
                    .find("copy-confirmation")
                    .visible()
            );
        });
    }
}
