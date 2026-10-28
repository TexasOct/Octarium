mod commands;

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gpui_kit::{
    AppContext as _, Context, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, TestAppContext, VisualTestContext, Window,
    component::{Root, menu::PopupMenuItem},
    div,
    test::TestWindowExt as _,
};

use super::DropdownMenu as _;
use crate::{controls::button, test_support::init_themed_app};

struct LongMenu {
    chosen: Rc<Cell<Option<usize>>>,
}

impl Render for LongMenu {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        use gpui_kit::Styled as _;
        let chosen = self.chosen.clone();
        div()
            .p_2()
            .child(button("long-menu-trigger").label("Commands").dropdown_menu(
                move |mut menu, _, _| {
                    for ix in 0..40 {
                        let chosen = chosen.clone();
                        menu = menu.item(
                            PopupMenuItem::new(format!(
                                "Command {ix}: a long localized label that needs a bounded viewport"
                            ))
                            .on_click(move |_, _, _| chosen.set(Some(ix))),
                        );
                    }
                    menu
                },
            ))
    }
}

#[gpui_kit::test]
fn long_menu_keeps_its_last_command_reachable_in_a_small_window_at_large_text(
    cx: &mut TestAppContext,
) {
    use gpui_kit::{px, size};
    init_themed_app(cx);
    cx.update(|cx| gpui_kit::component::Theme::update(cx, |theme| theme.font_size = px(20.)));
    let chosen = Rc::new(Cell::new(None));
    let handle = cx.open_window(size(px(320.), px(240.)), {
        let chosen = chosen.clone();
        move |window, cx| {
            let view = cx.new(|_| LongMenu { chosen });
            Root::new(view, window, cx)
        }
    });
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("long-menu-trigger", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let popup = window.find("popup-menu").bounds();
        assert!(popup.left() >= gpui_kit::Pixels::ZERO);
        assert!(popup.right() <= window.viewport_size().width);
        assert!(popup.size.height <= window.viewport_size().height);
        for _ in 0..40 {
            window.press("down", cx);
        }
        assert!(window.within("popup-menu").find(39usize).visible());
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(chosen.get(), Some(39));
}

struct MenuHarness {
    focus: FocusHandle,
    chosen: Rc<Cell<usize>>,
    disabled: Rc<Cell<usize>>,
    opened: Rc<RefCell<Vec<bool>>>,
}

impl Render for MenuHarness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let chosen = self.chosen.clone();
        let disabled = self.disabled.clone();
        let opened = self.opened.clone();
        div().track_focus(&self.focus).tab_group().child(
            button("shared-menu-trigger")
                .label("Commands")
                .dropdown_menu(move |menu, _, _| {
                    let chosen = chosen.clone();
                    let disabled = disabled.clone();
                    menu.item(
                        PopupMenuItem::new("Unavailable")
                            .disabled(true)
                            .on_click(move |_, _, _| disabled.set(disabled.get() + 1)),
                    )
                    .item(
                        PopupMenuItem::new("Choose")
                            .on_click(move |_, _, _| chosen.set(chosen.get() + 1)),
                    )
                })
                .on_open_change(move |open, _, _| opened.borrow_mut().push(*open)),
        )
    }
}

fn draw(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}

#[gpui_kit::test]
fn shared_dropdown_preserves_activation_pointer_disabled_dismissal_and_focus(
    cx: &mut TestAppContext,
) {
    init_themed_app(cx);
    let chosen = Rc::new(Cell::new(0));
    let disabled = Rc::new(Cell::new(0));
    let opened = Rc::new(RefCell::new(Vec::new()));
    let retained = Rc::new(RefCell::new(None));
    let (_, cx) = cx.add_window_view({
        let chosen = chosen.clone();
        let disabled = disabled.clone();
        let opened = opened.clone();
        let retained = retained.clone();
        move |window, cx| {
            let view = cx.new(|cx| MenuHarness {
                focus: cx.focus_handle(),
                chosen,
                disabled,
                opened,
            });
            *retained.borrow_mut() = Some(view.read(cx).focus.clone());
            Root::new(view, window, cx)
        }
    });
    draw(cx);
    let focus = retained.borrow_mut().take().unwrap();
    cx.update(|window, cx| focus.focus(window, cx));
    draw(cx);
    cx.update(|window, cx| {
        window.press("tab", cx);
        assert_eq!(window.find("shared-menu-trigger").focused(), Some(true));
        window.press("enter", cx);
    });
    draw(cx);
    cx.update(|window, cx| {
        assert!(window.find("popup-menu").visible());
        window.press("escape", cx);
    });
    draw(cx);
    cx.update(|window, cx| {
        assert!(window.try_find("popup-menu").is_none());
        assert_eq!(window.find("shared-menu-trigger").focused(), Some(true));
        window.press("enter", cx);
    });
    draw(cx);
    cx.update(|window, cx| {
        window.within("popup-menu").click(0usize, cx);
        assert_eq!(disabled.get(), 0);
        window.hover("shared-menu-trigger", cx);
        // Kit 0.7 selects row zero on the first Down even when it is disabled.
        // This seam delegates navigation; select the known enabled second row.
        // The upstream disabled-keyboard defect is recorded in the style guide.
        window.press("down", cx);
        window.press("down", cx);
        window.press("enter", cx);
    });
    draw(cx);
    assert_eq!(chosen.get(), 1);
    assert_eq!(disabled.get(), 0);
    assert_eq!(*opened.borrow(), [true, false, true, false]);
}
