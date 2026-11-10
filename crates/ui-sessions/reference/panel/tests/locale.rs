use super::{TestAppContext, activate, focus_composer, setup};
use crate::domain::settings::locale::SupportedLocale;

#[gpui_kit::test]
async fn rename_dialog_localizes_live_and_preserves_guarded_save(cx: &mut TestAppContext) {
    use std::{
        cell::{Cell, RefCell},
        rc::Rc,
    };

    use gpui_kit::{component::WindowExt as _, px, size, test::TestWindowExt as _};
    let (_, panel, cx) = setup(cx, 0);
    activate(&panel, true, cx);
    focus_composer(&panel, cx);
    let names = Rc::new(RefCell::new(Vec::new()));
    let accepted = Rc::new(Cell::new(false));
    panel.update_in(cx, |panel, window, cx| {
        let names = names.clone();
        let accepted = accepted.clone();
        panel.rename_sink = Some(Rc::new(move |_, name, _| {
            names.borrow_mut().push(name);
            accepted.get()
        }));
        panel.set_locale(SupportedLocale::ZhCn, window, cx);
        panel.open_rename(window, cx);
    });
    for rem in [14., 18., 22., 14.] {
        cx.update(|_, cx| {
            gpui_kit::component::Theme::update(cx, |theme| theme.font_size = px(rem));
        });
        for width in [1200., 390., 320.] {
            cx.simulate_resize(size(px(width), px(800.)));
            cx.update(|window, cx| {
                window.render_frame(cx);
                let input = window.find("session-rename-input").bounds();
                assert!(
                    input.size.width > px(0.)
                        && input.left() >= px(0.)
                        && input.right() <= px(width)
                );
                // The form must reserve a comfortable, zoom-relative editor
                // frame, rather than the ineffective multiline-only h(36).
                assert!(input.size.height >= window.rem_size() * 2.5);
                let save = window.find("save-session-rename");
                let cancel = window.find("cancel-session-rename");
                assert!(save.visible() && cancel.visible());
                assert!(save.bounds().top() >= input.bottom());
                assert!(cancel.bounds().top() >= input.bottom());
            });
        }
    }
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("session-rename-input").label(),
            Some("会话名称")
        );
        assert_eq!(window.find("save-session-rename").label(), Some("保存"));
        assert_eq!(window.find("cancel-session-rename").label(), Some("取消"));
        window.click("session-rename-input", cx);
    });
    cx.simulate_keystrokes("cmd-a backspace enter");
    assert!(names.borrow().is_empty());
    cx.update(|window, cx| assert!(window.has_active_dialog(cx)));
    cx.update(|window, cx| window.input("  新的名称  ", cx));
    panel.update_in(cx, |panel, window, cx| {
        panel.set_locale(SupportedLocale::EnUs, window, cx)
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("session-rename-input").label(),
            Some("Session name")
        );
        assert_eq!(window.find("save-session-rename").label(), Some("Save"));
        window.click("save-session-rename", cx);
        assert!(
            window.has_active_dialog(cx),
            "refused rename must stay open"
        );
    });
    assert_eq!(names.borrow().as_slice(), &["新的名称"]);
    accepted.set(true);
    cx.update(|window, cx| window.click("session-rename-input", cx));
    cx.simulate_keystrokes("enter");
    cx.update(|window, cx| {
        assert!(!window.has_active_dialog(cx));
        assert!(panel.read(cx).composer_focus_handle(cx).is_focused(window));
    });
    assert_eq!(names.borrow().as_slice(), &["新的名称", "新的名称"]);
    panel.update_in(cx, |panel, window, cx| panel.open_rename(window, cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("cancel-session-rename", cx);
        assert!(!window.has_active_dialog(cx));
    });
    assert_eq!(names.borrow().len(), 2, "cancel must not rename");
    panel.update_in(cx, |panel, window, cx| panel.open_rename(window, cx));
    cx.simulate_keystrokes("escape");
    cx.update(|window, cx| assert!(!window.has_active_dialog(cx)));
    assert_eq!(names.borrow().len(), 2, "Escape must not rename");
}

#[gpui_kit::test]
async fn locale_switch_keeps_panel_widgets_and_updates_app_placeholder(cx: &mut TestAppContext) {
    let (_, panel, cx) = setup(cx, 2);
    activate(&panel, true, cx);
    focus_composer(&panel, cx);
    panel.update_in(cx, |panel, window, cx| {
        let scroller = panel.transcript.scroller.entity_id();
        panel.composer_state.composer.update(cx, |composer, cx| {
            composer.set_value("draft survives".to_owned(), window, cx);
        });
        panel.set_locale(SupportedLocale::ZhCn, window, cx);
        assert_eq!(panel.transcript.scroller.entity_id(), scroller);
        assert_eq!(
            panel.composer_state.composer.read(cx).value().as_ref(),
            "draft survives"
        );
        assert_eq!(
            panel.text(crate::i18n::message::MessageId::SessionComposerPlaceholder),
            "给 Pi 发送消息或输入队列指令"
        );
    });
}
