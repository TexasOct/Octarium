use super::*;

impl<R: TerminalRuntime> TerminalPanel<R> {
    pub(super) fn copy_selection(&mut self, cx: &mut Context<Self>) {
        if self.composing.is_empty()
            && let Some(text) = self
                .runtime
                .as_ref()
                .and_then(|runtime| runtime.with_term(|term| term.selection_to_string()))
        {
            cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text));
        }
        cx.stop_propagation();
    }

    pub(super) fn paste_clipboard(&mut self, cx: &mut Context<Self>) {
        if self.composing.is_empty()
            && let Some(text) = cx.read_from_clipboard().and_then(|item| item.text())
        {
            self.paste_text(&text, cx);
        }
        cx.stop_propagation();
    }

    pub(super) fn paste_text(&mut self, text: &str, cx: &mut Context<Self>) {
        let mode = self.runtime.as_ref().map_or(TermMode::empty(), |runtime| {
            runtime.with_term(|term| *term.mode())
        });
        let bytes = crate::input_protocol::encode_paste(mode, text);
        self.write(bytes, cx);
    }
}

// Convert toolkit names only; all byte policy belongs to input_protocol.
pub(super) fn encode_key(key: &gpui_kit::Keystroke, app_cursor: bool) -> Option<Vec<u8>> {
    use crate::input_protocol::{self, Key};
    let logical = match key.key.as_str() {
        "up" => Key::Up,
        "down" => Key::Down,
        "right" => Key::Right,
        "left" => Key::Left,
        "home" => Key::Home,
        "end" => Key::End,
        "enter" => Key::Enter,
        "backspace" => Key::Backspace,
        "escape" => Key::Escape,
        "tab" => Key::Tab,
        "delete" => Key::Delete,
        "insert" => Key::Insert,
        "pageup" => Key::PageUp,
        "pagedown" => Key::PageDown,
        "f1" => Key::Function(1),
        "f2" => Key::Function(2),
        "f3" => Key::Function(3),
        "f4" => Key::Function(4),
        "f5" => Key::Function(5),
        "f6" => Key::Function(6),
        "f7" => Key::Function(7),
        "f8" => Key::Function(8),
        "f9" => Key::Function(9),
        "f10" => Key::Function(10),
        "f11" => Key::Function(11),
        "f12" => Key::Function(12),
        name => Key::Text(name),
    };
    let mode = if app_cursor {
        TermMode::APP_CURSOR
    } else {
        TermMode::empty()
    };
    input_protocol::encode_key(
        mode,
        logical,
        modifiers(key.modifiers),
        key.key_char.as_deref(),
    )
}

pub(super) fn modifiers(modifiers: gpui_kit::Modifiers) -> crate::input_protocol::Modifiers {
    crate::input_protocol::Modifiers::new(
        modifiers.shift,
        modifiers.alt,
        modifiers.control,
        modifiers.platform,
    )
}

#[cfg(test)]
mod tests;
