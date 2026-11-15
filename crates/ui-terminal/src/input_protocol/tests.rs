use super::*;

#[test]
fn terminal_control_keys_are_not_application_actions() {
    let control = Modifiers::new(false, false, true, false);
    let shift = Modifiers::new(true, false, false, false);
    let none = Modifiers::default();
    for (key, modifiers, expected) in [
        (Key::Text("c"), control, b"\x03".as_slice()),
        (Key::Text("d"), control, b"\x04"),
        (Key::Text("z"), control, b"\x1a"),
        (Key::Enter, none, b"\r"),
        (Key::Backspace, none, b"\x7f"),
        (Key::Tab, shift, b"\x1b[Z"),
        (Key::Left, control, b"\x1b[1;5D"),
        (Key::Function(1), control, b"\x1b[1;5P"),
        (Key::Function(12), shift, b"\x1b[24;2~"),
        (
            Key::Text("c"),
            Modifiers::new(false, true, true, false),
            b"\x1b\x03",
        ),
    ] {
        assert_eq!(
            encode_key(TermMode::empty(), key, modifiers, None).as_deref(),
            Some(expected)
        );
    }
    assert_eq!(
        encode_key(TermMode::APP_CURSOR, Key::Up, none, None),
        Some(b"\x1bOA".to_vec())
    );
    assert_eq!(
        encode_key(TermMode::empty(), Key::Text("a"), none, None),
        None
    );
    assert_eq!(
        encode_key(
            TermMode::empty(),
            Key::Enter,
            Modifiers::new(false, false, false, true),
            None
        ),
        None
    );
    assert_eq!(
        encode_key(
            TermMode::empty(),
            Key::Text("a"),
            Modifiers::new(false, true, false, false),
            Some("å")
        ),
        Some("\x1bå".as_bytes().to_vec())
    );
    assert_eq!(encode_paste(TermMode::empty(), "a\r\nb\rc\n"), b"a\rb\rc\r");
    assert_eq!(
        encode_paste(TermMode::BRACKETED_PASTE, "a\r\nb\rc\n"),
        b"\x1b[200~a\nb\nc\n\x1b[201~"
    );
}
