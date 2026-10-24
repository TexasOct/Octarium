//! Shared harness for the retained settings dialog behavior shards.
use crate::{PreferenceChange, SettingsPage, SettingsView};
use gpui_kit::component::Root;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, Entity, TestAppContext, px, size};
use std::{cell::RefCell, rc::Rc};

pub(super) struct Shell;

impl gpui_kit::Render for Shell {
    fn render(
        &mut self,
        _: &mut gpui_kit::Window,
        _: &mut gpui_kit::Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        gpui_kit::div()
    }
}

pub(super) type Changes = Rc<RefCell<Vec<PreferenceChange>>>;

/// One retained settings dialog in a stock Root, with every committed change
/// recorded through the host sink.
pub(super) fn fixture(
    cx: &mut TestAppContext,
) -> (
    Entity<SettingsView>,
    Changes,
    &mut gpui_kit::VisualTestContext,
) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_reduce_motion(true);
    });
    let changes: Changes = Rc::default();
    let slot = Rc::new(RefCell::new(None));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let sink = changes.clone();
        let view =
            cx.new(|_| SettingsView::new(move |change, _, _| sink.borrow_mut().push(change)));
        *slot.borrow_mut() = Some(view.clone());
        let shell = cx.new(|_| Shell);
        Root::new(shell, window, cx)
    });
    let view = slot.borrow().as_ref().unwrap().clone();
    cx.simulate_resize(size(px(1200.), px(1000.)));
    view.update_in(cx, |view, window, cx| view.open(window, cx));
    cx.update(|window, cx| window.render_frame(cx));
    (view, changes, cx)
}

pub(super) fn page(view: &SettingsView) -> SettingsPage {
    view.page
}

// Successor of dialog/rework_tests.rs::reveal. The original fixed chrome and
// 8px reachable-content assertions remain exact.
pub(super) fn reveal(cx: &mut gpui_kit::VisualTestContext, id: &str) -> usize {
    use gpui_kit::{point, px};
    let chrome = cx.update(|window, cx| {
        window.render_frame(cx);
        (
            window.find("settings-categories").bounds(),
            window.find("settings-footer").bounds(),
        )
    });
    for step in 0..192 {
        let (target, content, visible) = cx.update(|window, cx| {
            window.render_frame(cx);
            assert_eq!(
                (
                    window.find("settings-categories").bounds(),
                    window.find("settings-footer").bounds()
                ),
                chrome,
                "wheel scroll must keep categories/footer fixed"
            );
            let target = window.find(id.to_owned());
            (
                target.bounds(),
                window.find("settings-content").bounds(),
                target.visible(),
            )
        });
        if visible
            && target.top() >= content.top() + px(8.)
            && target.bottom() <= content.bottom() - px(8.)
        {
            return step;
        }
        cx.simulate_event(gpui_kit::ScrollWheelEvent {
            position: point(content.right() - px(8.), content.center().y),
            delta: gpui_kit::ScrollDelta::Pixels(point(
                px(0.),
                // Small steps reach a 40 px control even when both navigation
                // levels leave only a few rows in a 320 px-tall dialog.
                if target.top() < content.top() + px(8.) {
                    px(4.)
                } else {
                    px(-4.)
                },
            )),
            ..Default::default()
        });
    }
    let bounds = cx.update(|window, _| {
        (
            window.find(id.to_owned()).bounds(),
            window.find("settings-content").bounds(),
        )
    });
    panic!("{id} did not become reachable through real wheel input: {bounds:?}");
}
