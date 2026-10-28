//! Shared popup search geometry and real input/forwarded navigation.
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gpui_kit::{
    TestAppContext,
    component::{Root, StyledExt as _, Theme},
    px, size,
    test::TestWindowExt as _,
};

use super::*;

struct Harness {
    field: Entity<PopupSearch>,
    target: FocusHandle,
    events: Rc<RefCell<Vec<String>>>,
    confirms: Rc<Cell<usize>>,
    _events: Subscription,
}
impl Render for Harness {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .v_flex()
            .p_3()
            .w_full()
            .child(self.field.clone())
            .child(
                div()
                    .id("search-results")
                    .test_support()
                    .h_20()
                    .track_focus(&self.target)
                    .on_action(cx.listener(|view, _: &Confirm, _, _| {
                        view.confirms.set(view.confirms.get() + 1)
                    }))
                    .on_action(cx.listener(|view, _: &SelectDown, _, _| {
                        view.events.borrow_mut().push("down".into())
                    }))
                    .on_action(cx.listener(|view, _: &SelectUp, _, _| {
                        view.events.borrow_mut().push("up".into())
                    }))
                    .on_action(cx.listener(|view, _: &Cancel, _, _| {
                        view.events.borrow_mut().push("cancel".into())
                    })),
            )
    }
}
#[gpui_kit::test]
fn popup_search_keeps_inset_geometry_text_and_keyboard_at_zoom(cx: &mut TestAppContext) {
    crate::test_support::init_themed_app(cx);
    let mut retained = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| {
            let target = cx.focus_handle();
            let navigation = target.clone();
            let field = cx.new(|cx| {
                PopupSearch::new(
                    "搜索工作区、会话或文件标签",
                    move |_| navigation.clone(),
                    window,
                    cx,
                )
            });
            let events = Rc::<RefCell<Vec<String>>>::default();
            let sink = events.clone();
            let subscription = cx.subscribe(&field, move |_, _, event, _| {
                if matches!(event, PopupSearchEvent::Cancel) {
                    sink.borrow_mut().push("cancel".into());
                }
            });
            Harness {
                field,
                target,
                events,
                confirms: Rc::default(),
                _events: subscription,
            }
        });
        retained = Some(view.clone());
        Root::new(view, window, cx)
    });
    let view = retained.unwrap();
    cx.simulate_resize(size(px(420.), px(400.)));
    for appearance in [
        theme::AppearancePreference::Light,
        theme::AppearancePreference::Dark,
    ] {
        for rem in [14., 18., 22.] {
            cx.update(|window, cx| {
                theme::apply_theme(theme::ThemePreset::Teal, appearance, window, cx);
                Theme::update(cx, |theme| theme.font_size = px(rem));
                window.render_frame(cx);
                window.render_frame(cx);
                let header = window.find("popup-search-header").bounds();
                let frame = window.find("popup-search-frame").bounds();
                let input = window.find("popup-search-input").bounds();
                let icon = window.find("popup-search-icon").bounds();
                assert_eq!(frame.left() - header.left(), px(rem * 0.5));
                assert_eq!(header.right() - frame.right(), px(rem * 0.5));
                assert_eq!(input.size.height, px(rem * 2.5));
                assert_eq!(icon.size.width, px(rem));
                assert_eq!(icon.center().y, input.center().y);
                window.click("popup-search-input", cx);
                window.press("secondary-a", cx);
                window.input("统一日志 Ag", cx);
            });
            cx.run_until_parked();
            view.read_with(cx, |view, cx| {
                assert_eq!(view.field.read(cx).query(cx), "统一日志 Ag")
            });
            cx.update(|window, cx| {
                let input = window.find("popup-search-input").bounds();
                let field = view.read(cx).field.read(cx);
                let text = field
                    .input
                    .read(cx)
                    .range_to_bounds(&(0.."统一".len()))
                    .unwrap();
                assert!(
                    text.top() >= input.top() && text.bottom() <= input.bottom(),
                    "complete CJK line fits the search frame"
                );
                assert!(window.find("clean").visible());
                window.click("clean", cx);
            });
            cx.run_until_parked();
            view.read_with(cx, |view, cx| {
                assert!(view.field.read(cx).query(cx).is_empty())
            });
        }
    }
    cx.update(|window, cx| {
        window.press("down", cx);
        window.press("up", cx);
        window.press("enter", cx);
        window.press("escape", cx);
    });
    view.read_with(cx, |view, _| {
        assert_eq!(&*view.events.borrow(), &["down", "up", "cancel"]);
        assert_eq!(view.confirms.get(), 1);
    });
    let editor = view.read_with(cx, |view, cx| view.field.read(cx).input.clone());
    cx.update(|window, cx| {
        use gpui_kit::InputHandler as _;
        let mut handler =
            gpui_kit::ElementInputHandler::new(editor.read(cx).input_bounds(), editor.clone());
        handler.replace_and_mark_text_in_range(None, "拼音", Some(2..2), window, cx);
        assert!(handler.marked_text_range(window, cx).is_some());
    });
    cx.update(|window, cx| {
        for key in ["down", "up", "enter", "escape"] {
            window.press(key, cx);
        }
    });
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.confirms.get(),
            1,
            "IME candidate confirmation must not confirm a result"
        );
        assert_eq!(
            view.events.borrow().len(),
            3,
            "IME candidate keys stay with the editor"
        );
    });
}
