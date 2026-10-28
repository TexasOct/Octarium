use gpui_kit::{
    Styled as _,
    component::{IconName, Theme, ThemeMode},
    px, size,
};

use super::*;
use crate::{
    menu::{command_item, command_menu},
    shortcuts::Shortcut,
};

struct Commands(Rc<Cell<usize>>);
impl Render for Commands {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let chosen = self.0.clone();
        div()
            .p_2()
            .child(button("command-trigger").label("Create").dropdown_menu(
                move |menu, window, _| {
                    let chosen = chosen.clone();
                    command_menu(menu, window)
                        .item(
                            command_item(
                                "create-agent",
                                "Agent",
                                IconName::Plus,
                                Some(Shortcut::NewAgent),
                            )
                            .on_click(move |_, _, _| chosen.set(chosen.get() + 1)),
                        )
                        .item(command_item(
                            "create-terminal",
                            "Terminal",
                            IconName::SquareTerminal,
                            Some(Shortcut::NewTerminal),
                        ))
                },
            ))
    }
}

#[gpui_kit::test]
fn command_rows_scale_and_keep_stock_keyboard_dismissal(cx: &mut TestAppContext) {
    init_themed_app(cx);
    let chosen = Rc::new(Cell::new(0));
    let retained = Rc::new(RefCell::new(None));
    let (_, cx) = cx.add_window_view({
        let chosen = chosen.clone();
        let retained = retained.clone();
        move |window, cx| {
            let view = cx.new(|_| Commands(chosen));
            *retained.borrow_mut() = Some(view.clone());
            Root::new(view, window, cx)
        }
    });
    cx.simulate_resize(size(px(420.), px(500.)));
    for mode in [ThemeMode::Light, ThemeMode::Dark] {
        for font in [14., 20.] {
            cx.update(|_, cx| {
                Theme::change(mode, None, cx);
                Theme::update(cx, |theme| theme.font_size = px(font));
            });
            draw(cx);
            cx.update(|window, cx| window.click("command-trigger", cx));
            draw(cx);
            cx.update(|window, cx| {
                let popup = window.find("popup-menu").bounds();
                let agent = window.find("create-agent");
                let terminal = window.find("create-terminal");
                assert_eq!(agent.label(), Some("Agent"));
                assert_eq!(terminal.label(), Some("Terminal"));
                assert_eq!(agent.bounds().size.height, window.rem_size() * 2.5);
                assert_eq!(agent.bounds().left(), terminal.bounds().left());
                assert!(agent.bounds().bottom() <= terminal.bounds().top());
                assert!(popup.left() >= gpui_kit::Pixels::ZERO);
                assert!(popup.right() <= window.viewport_size().width);
                assert!(agent.bounds().right() <= popup.right());
                let icon = window
                    .find((gpui_kit::SharedString::from("create-agent"), 0usize))
                    .bounds();
                let label = window
                    .find((gpui_kit::SharedString::from("create-agent"), 1usize))
                    .bounds();
                let hint = window
                    .find((gpui_kit::SharedString::from("create-agent"), 2usize))
                    .bounds();
                assert_eq!(icon.size, size(window.rem_size(), window.rem_size()));
                assert_eq!(label.left() - icon.right(), window.rem_size() * 0.5);
                assert!(hint.left() >= label.right());
                assert!(hint.right() <= popup.right());
                window.hover("command-trigger", cx);
                window.press("down", cx);
                window.press("enter", cx);
            });
            draw(cx);
            cx.update(|window, cx| {
                assert!(window.try_find("popup-menu").is_none());
                window.click("command-trigger", cx);
            });
            draw(cx);
            cx.update(|window, cx| window.press("escape", cx));
            draw(cx);
            cx.update(|window, _| {
                assert!(window.try_find("popup-menu").is_none());
                // Pointer opening restores the prior content focus; it does
                // not make the trigger a focused keyboard stop.
                assert!(window.find("command-trigger").visible());
            });
        }
    }
    assert_eq!(chosen.get(), 4);
}
