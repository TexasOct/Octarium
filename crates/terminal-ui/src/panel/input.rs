use super::*;

impl<R: TerminalRuntime> TerminalPanel<R> {
    pub(super) fn key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = &event.keystroke;
        if !self.composing.is_empty() {
            return;
        }
        if (key.modifiers.platform || (key.modifiers.control && key.modifiers.shift))
            && key.key == "c"
        {
            if let Some(text) = self
                .runtime
                .as_ref()
                .and_then(|runtime| runtime.with_term(|term| term.selection_to_string()))
            {
                cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text));
            }
            cx.stop_propagation();
            return;
        }
        if (key.modifiers.platform || (key.modifiers.control && key.modifiers.shift))
            && key.key == "v"
        {
            if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                self.paste_text(&text, cx);
            }
            cx.stop_propagation();
            return;
        }
        let app_cursor = self.runtime.as_ref().is_some_and(|runtime| {
            runtime.with_term(|term| term.mode().contains(TermMode::APP_CURSOR))
        });
        if let Some(bytes) = encode_key(key, app_cursor) {
            self.write(bytes, cx);
            cx.stop_propagation();
        }
        let _ = window;
    }

    pub(super) fn paste_text(&mut self, text: &str, cx: &mut Context<Self>) {
        let bracketed = self.runtime.as_ref().is_some_and(|runtime| {
            runtime.with_term(|term| term.mode().contains(TermMode::BRACKETED_PASTE))
        });
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let bytes = if bracketed {
            format!("\x1b[200~{text}\x1b[201~").into_bytes()
        } else {
            text.replace('\n', "\r").into_bytes()
        };
        self.write(bytes, cx);
    }
}

pub(super) fn encode_key(key: &gpui_kit::Keystroke, app_cursor: bool) -> Option<Vec<u8>> {
    if key.modifiers.platform {
        return None;
    }
    let modifier = 1
        + u8::from(key.modifiers.shift)
        + 2 * u8::from(key.modifiers.alt)
        + 4 * u8::from(key.modifiers.control);
    let arrow = match key.key.as_str() {
        "up" => Some('A'),
        "down" => Some('B'),
        "right" => Some('C'),
        "left" => Some('D'),
        "home" => Some('H'),
        "end" => Some('F'),
        _ => None,
    };
    if let Some(arrow) = arrow {
        return Some(
            if modifier > 1 {
                format!("\x1b[1;{modifier}{arrow}")
            } else if app_cursor {
                format!("\x1bO{arrow}")
            } else {
                format!("\x1b[{arrow}")
            }
            .into_bytes(),
        );
    }
    let special = match key.key.as_str() {
        "enter" => Some("\r"),
        "backspace" => Some("\x7f"),
        "escape" => Some("\x1b"),
        "tab" if key.modifiers.shift => Some("\x1b[Z"),
        "tab" => Some("\t"),
        "delete" => Some("\x1b[3~"),
        "insert" => Some("\x1b[2~"),
        "pageup" => Some("\x1b[5~"),
        "pagedown" => Some("\x1b[6~"),
        "f1" => Some("\x1bOP"),
        "f2" => Some("\x1bOQ"),
        "f3" => Some("\x1bOR"),
        "f4" => Some("\x1bOS"),
        "f5" => Some("\x1b[15~"),
        "f6" => Some("\x1b[17~"),
        "f7" => Some("\x1b[18~"),
        "f8" => Some("\x1b[19~"),
        "f9" => Some("\x1b[20~"),
        "f10" => Some("\x1b[21~"),
        "f11" => Some("\x1b[23~"),
        "f12" => Some("\x1b[24~"),
        _ => None,
    };
    if let Some(special) = special {
        return Some(special.as_bytes().to_vec());
    }
    if key.modifiers.control {
        let byte = match key.key.as_str() {
            "space" | "@" | "2" => 0,
            "[" | "3" => 27,
            "\\" | "4" => 28,
            "]" | "5" => 29,
            "^" | "6" => 30,
            "_" | "7" => 31,
            "?" | "8" => 127,
            key if key.len() == 1 && key.as_bytes()[0].is_ascii_alphabetic() => {
                key.as_bytes()[0].to_ascii_uppercase() & 0x1f
            }
            _ => return None,
        };
        return Some(if key.modifiers.alt {
            vec![27, byte]
        } else {
            vec![byte]
        });
    }
    if key.modifiers.alt {
        let character = key.key_char.as_deref().unwrap_or(&key.key);
        if character.chars().count() == 1 {
            return Some(format!("\x1b{character}").into_bytes());
        }
    }
    // Ordinary Unicode text goes through GPUI's native input handler (including IME).
    None
}

#[cfg(test)]
mod tests {
    use super::*;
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
}
