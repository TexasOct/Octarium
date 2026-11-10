//! Terminal wire input independent of toolkit events and runtime execution.
//!
//! Adapters own key routing, text/IME delivery, hit testing, mouse capture, wheel
//! accumulation and transport effects. These functions only produce original
//! terminal bytes using the emulator's requested modes.
use alacritty_terminal::term::TermMode;

/// Logical terminal key. `Text` holds the unmodified key name, not committed IME
/// text; `key_char` in [`encode_key`] is the optional layout-produced character.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key<'a> {
    Up,
    Down,
    Right,
    Left,
    Home,
    End,
    Enter,
    Backspace,
    Escape,
    Tab,
    Delete,
    Insert,
    PageUp,
    PageDown,
    Function(u8),
    Text(&'a str),
}

/// Platform command modifiers remain distinct from terminal Control and Alt.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    shift: bool,
    alt: bool,
    control: bool,
    platform: bool,
}

impl Modifiers {
    pub const fn new(shift: bool, alt: bool, control: bool, platform: bool) -> Self {
        Self {
            shift,
            alt,
            control,
            platform,
        }
    }

    pub const fn shift(self) -> bool {
        self.shift
    }
    pub const fn alt(self) -> bool {
        self.alt
    }
    pub const fn control(self) -> bool {
        self.control
    }
    pub const fn platform(self) -> bool {
        self.platform
    }
}

/// Encode a key owned by the terminal, or return `None` for application commands
/// and ordinary text. Function keys intentionally retain the original fixed
/// sequences even with modifiers; only cursor keys use the modifier parameter.
pub fn encode_key(
    mode: TermMode,
    key: Key<'_>,
    modifiers: Modifiers,
    key_char: Option<&str>,
) -> Option<Vec<u8>> {
    if modifiers.platform {
        return None;
    }
    let modifier = 1
        + u8::from(modifiers.shift)
        + 2 * u8::from(modifiers.alt)
        + 4 * u8::from(modifiers.control);
    let arrow = match key {
        Key::Up => Some('A'),
        Key::Down => Some('B'),
        Key::Right => Some('C'),
        Key::Left => Some('D'),
        Key::Home => Some('H'),
        Key::End => Some('F'),
        _ => None,
    };
    if let Some(arrow) = arrow {
        return Some(
            if modifier > 1 {
                format!("\x1b[1;{modifier}{arrow}")
            } else if mode.contains(TermMode::APP_CURSOR) {
                format!("\x1bO{arrow}")
            } else {
                format!("\x1b[{arrow}")
            }
            .into_bytes(),
        );
    }
    let special = match key {
        Key::Enter => Some("\r"),
        Key::Backspace => Some("\x7f"),
        Key::Escape => Some("\x1b"),
        Key::Tab if modifiers.shift => Some("\x1b[Z"),
        Key::Tab => Some("\t"),
        Key::Delete => Some("\x1b[3~"),
        Key::Insert => Some("\x1b[2~"),
        Key::PageUp => Some("\x1b[5~"),
        Key::PageDown => Some("\x1b[6~"),
        Key::Function(1) => Some("\x1bOP"),
        Key::Function(2) => Some("\x1bOQ"),
        Key::Function(3) => Some("\x1bOR"),
        Key::Function(4) => Some("\x1bOS"),
        Key::Function(5) => Some("\x1b[15~"),
        Key::Function(6) => Some("\x1b[17~"),
        Key::Function(7) => Some("\x1b[18~"),
        Key::Function(8) => Some("\x1b[19~"),
        Key::Function(9) => Some("\x1b[20~"),
        Key::Function(10) => Some("\x1b[21~"),
        Key::Function(11) => Some("\x1b[23~"),
        Key::Function(12) => Some("\x1b[24~"),
        _ => None,
    };
    if let Some(special) = special {
        return Some(special.as_bytes().to_vec());
    }
    if modifiers.control {
        let Key::Text(text) = key else {
            return None;
        };
        let byte = match text {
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
        return Some(if modifiers.alt {
            vec![27, byte]
        } else {
            vec![byte]
        });
    }
    if modifiers.alt {
        let character = key_char.or(match key {
            Key::Text(text) => Some(text),
            _ => None,
        })?;
        if character.chars().count() == 1 {
            return Some(format!("\x1b{character}").into_bytes());
        }
    }
    // Ordinary Unicode text belongs to the native text/IME adapter.
    None
}

/// Normalize clipboard newlines and apply the terminal's bracketed-paste mode.
pub fn encode_paste(mode: TermMode, text: &str) -> Vec<u8> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    if mode.contains(TermMode::BRACKETED_PASTE) {
        format!("\x1b[200~{text}\x1b[201~").into_bytes()
    } else {
        text.replace('\n', "\r").into_bytes()
    }
}

mod mouse;
pub use mouse::{Button, Cell, MouseReport, WheelDirection, encode_mouse, encode_mouse_wheel};

#[cfg(test)]
mod tests;
