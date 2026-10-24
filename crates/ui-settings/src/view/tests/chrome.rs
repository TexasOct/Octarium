//! Dialog chrome: the fixed Material rail and footer above the scrolling page.
use super::support::{Shell, reveal};
use crate::SettingsView;
use gpui_kit::component::Root;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{AppContext as _, TestAppContext};
use std::{cell::RefCell, rc::Rc};

#[gpui_kit::test]
async fn rework_fixed_footer_wheel_reveals_retained_font_controls(cx: &mut TestAppContext) {
    use gpui_kit::{px, size};
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_reduce_motion(true);
    });
    let slot = Rc::new(RefCell::new(None));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|_| SettingsView::new(|_, _, _| {}));
        *slot.borrow_mut() = Some(view);
        let shell = cx.new(|_| Shell);
        Root::new(shell, window, cx)
    });
    let view = slot.borrow().as_ref().unwrap().clone();
    cx.simulate_resize(size(px(1200.), px(1000.)));
    view.update_in(cx, |view, window, cx| view.open(window, cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings-page-0", cx);
        window.render_frame(cx);
        window.click("settings-section-2", cx);
    });
    let mut wheels = 0;
    for width in [1200., 760., 390., 320.] {
        cx.simulate_resize(size(px(width), px(320.)));
        wheels += reveal(cx, "font-3");
        cx.update(|window, cx| {
            window.render_frame(cx);
            let outer = window.find("font-3");
            assert!(outer.visible());
            assert!(outer.bounds().size.width > px(0.));
            assert!(outer.bounds().right() <= window.find("settings-content").bounds().right());
        });
    }
    assert!(
        wheels > 0,
        "actual wheel input must reveal the final font control"
    );
}

/// The dialog paints the shell's Material chrome: a fixed category rail beside
/// the page and a footer whose primary action closes the row. These are the
/// proportions the design previews fix, so the port must not re-derive them.
#[gpui_kit::test]
async fn painted_shell_keeps_material_rail_and_footer_alignment(cx: &mut TestAppContext) {
    use gpui_kit::{px, size};
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_reduce_motion(true);
    });
    let slot = Rc::new(RefCell::new(None));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|_| SettingsView::new(|_, _, _| {}));
        *slot.borrow_mut() = Some(view);
        let shell = cx.new(|_| Shell);
        Root::new(shell, window, cx)
    });
    let view = slot.borrow().as_ref().unwrap().clone();
    cx.simulate_resize(size(px(1200.), px(1000.)));
    view.update_in(cx, |view, window, cx| view.open(window, cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        let rail = window.find("settings-categories").bounds();
        let content = window.find("settings-content").bounds();
        assert_eq!(
            rail.size.width,
            px(210.),
            "categories are a fixed rail, not a wrapping row of chips"
        );
        assert!(
            rail.right() <= content.left() + px(1.),
            "the rail sits beside the page rather than above it"
        );
        let mut previous_bottom = None;
        for index in 0..2 {
            let tab = window.find(format!("settings-page-{index}")).bounds();
            assert_eq!(
                tab.size.height,
                px(44.),
                "category controls keep the compact control height"
            );
            if let Some(bottom) = previous_bottom {
                assert!(
                    tab.top() >= bottom - px(1.),
                    "categories stack down the rail"
                );
            }
            previous_bottom = Some(tab.bottom());
        }
        let footer = window.find("settings-footer").bounds();
        let reset = window.find("settings-reset").bounds();
        let done = window.find("settings-done").bounds();
        assert!(
            reset.left() - footer.left() <= px(1.),
            "the scoped reset starts the footer row"
        );
        assert!(
            footer.right() - done.right() <= px(1.),
            "the primary action ends the footer row"
        );
    });
}
