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
