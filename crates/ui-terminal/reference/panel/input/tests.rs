use super::encode_key;

#[test]
fn terminal_control_keys_are_not_application_actions() {
    for (key, expected) in [
        ("ctrl-c", b"\x03".as_slice()),
        ("ctrl-d", b"\x04"),
        ("ctrl-z", b"\x1a"),
        ("enter", b"\r"),
        ("backspace", b"\x7f"),
        ("shift-tab", b"\x1b[Z"),
        ("ctrl-left", b"\x1b[1;5D"),
    ] {
        assert_eq!(
            encode_key(&gpui_kit::Keystroke::parse(key).unwrap(), false).as_deref(),
            Some(expected)
        );
    }
    assert_eq!(
        encode_key(&gpui_kit::Keystroke::parse("up").unwrap(), true),
        Some(b"\x1bOA".to_vec())
    );
    assert_eq!(
        encode_key(&gpui_kit::Keystroke::parse("a").unwrap(), false),
        None
    );
}

#[gpui_kit::test]
fn central_clipboard_commands_respect_terminal_scope_control_bytes_and_ime(
    cx: &mut gpui_kit::TestAppContext,
) {
    use std::sync::Arc;

    use gpui_kit::{AppContext as _, ClipboardItem, test::TestWindowExt as _};
    use octarium_component::shortcuts::{Platform, Shortcut};

    use crate::{panel::TerminalPanel, test_support::Fixture};
    cx.update(|cx| {
        gpui_kit::init(cx);
        octarium_ui_theme::register_themes(cx);
    });
    let runtime = Arc::new(Fixture::new());
    let supplied = runtime.clone();
    let mut panel = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| {
            let mut panel =
                TerminalPanel::unstarted(crate::domain::workspace::WorkspaceTerminalId::new(), cx);
            panel.runtime = Some(supplied);
            panel.focus_panel(window, cx);
            panel
        });
        panel = Some(view.clone());
        gpui_kit::component::Root::new(view, window, cx)
    });
    let panel = panel.expect("mounted terminal");
    cx.update(|window, cx| {
        window.render_frame(cx);
        cx.write_to_clipboard(ClipboardItem::new_string("hello\nworld".into()));
        window.press(
            Shortcut::TerminalPaste.keystrokes(Platform::current())[0],
            cx,
        );
    });
    assert_eq!(runtime.writes(), vec![b"hello\rworld".to_vec()]);
    cx.update(|window, cx| {
        window.press("ctrl-c", cx);
        window.press("ctrl-v", cx);
        window.press("ctrl-shift-c", cx);
    });
    assert_eq!(
        runtime.writes(),
        vec![b"hello\rworld".to_vec(), vec![3], vec![22]],
        "clipboard command is consumed but bare Ctrl remains PTY input"
    );
    panel.update(cx, |panel, _| panel.composing = "拼".into());
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.press("ctrl-shift-v", cx);
        window.press("ctrl-c", cx);
    });
    assert_eq!(
        runtime.writes().len(),
        3,
        "composition must not paste or send a control byte"
    );
}
