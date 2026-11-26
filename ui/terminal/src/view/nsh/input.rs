//! Terminal input: the key table and the committed-text diff.
//!
//! The grid only reports what the user did; every command still leaves through
//! the protocol encoder, so keys are one table instead of per-handler logic.
use super::protocol::{Command, MouseKind};

/// A named key, the protocol key it names and its modifiers.
pub(super) const NAMED: &[(&str, &str, bool, bool, bool)] = &[
    ("enter", "Enter", false, false, false),
    ("tab", "Tab", false, false, false),
    ("shift+tab", "Tab", true, false, false),
    ("escape", "Escape", false, false, false),
    ("backspace", "Backspace", false, false, false),
    ("alt+backspace", "Backspace", false, true, false),
    ("delete", "Delete", false, false, false),
    ("insert", "Insert", false, false, false),
    ("home", "Home", false, false, false),
    ("end", "End", false, false, false),
    ("pageup", "PageUp", false, false, false),
    ("pagedown", "PageDown", false, false, false),
    ("up", "ArrowUp", false, false, false),
    ("down", "ArrowDown", false, false, false),
    ("left", "ArrowLeft", false, false, false),
    ("right", "ArrowRight", false, false, false),
    ("shift+up", "ArrowUp", true, false, false),
    ("shift+down", "ArrowDown", true, false, false),
    ("shift+left", "ArrowLeft", true, false, false),
    ("shift+right", "ArrowRight", true, false, false),
    ("ctrl+left", "ArrowLeft", false, false, true),
    ("ctrl+right", "ArrowRight", false, false, true),
    ("alt+left", "ArrowLeft", false, true, false),
    ("alt+right", "ArrowRight", false, true, false),
    ("alt+up", "ArrowUp", false, true, false),
    ("alt+down", "ArrowDown", false, true, false),
    ("f1", "F1", false, false, false),
    ("f2", "F2", false, false, false),
    ("f3", "F3", false, false, false),
    ("f4", "F4", false, false, false),
    ("f5", "F5", false, false, false),
    ("f6", "F6", false, false, false),
    ("f7", "F7", false, false, false),
    ("f8", "F8", false, false, false),
    ("f9", "F9", false, false, false),
    ("f10", "F10", false, false, false),
    ("f11", "F11", false, false, false),
    ("f12", "F12", false, false, false),
];

/// The protocol command of a key the table binds.
pub(super) fn named(name: &str, shift: bool, alt: bool, control: bool) -> Command {
    Command::Key {
        key: name.to_owned(),
        shift,
        alt,
        control,
        platform: false,
        character: None,
    }
}

/// A printable key held with Control or Alt: the terminal encodes the byte,
/// not the input's committed text.
pub(super) fn modified(key: &str, shift: bool, alt: bool) -> Command {
    Command::Key {
        key: key.to_owned(),
        shift,
        alt,
        control: !alt,
        platform: false,
        character: Some(key.to_owned()),
    }
}

/// A mouse report or a viewport selection, whichever the mode allows.
pub(super) fn mouse(
    column: u16,
    row: u16,
    kind: MouseKind,
    shift: bool,
    alt: bool,
    control: bool,
) -> Command {
    Command::Mouse {
        column,
        row,
        kind,
        button: Some(super::protocol::Button::Left),
        shift,
        alt,
        control,
    }
}

/// What the hidden input's text has that the program does not, as `nsh-base`
/// does: the input is never emptied, so its growing prefix is the typed text
/// and a composition sends only its commit.
#[derive(Default)]
pub(super) struct SinkText {
    sent: String,
    composing: bool,
    pending: Option<String>,
}

impl SinkText {
    pub(super) fn changed(&mut self, text: &str) -> String {
        if self.composing {
            self.pending = Some(text.to_owned());
            return String::new();
        }
        self.commit(text)
    }

    pub(super) fn composed(&mut self, composing: bool) -> String {
        self.composing = composing;
        if composing {
            return String::new();
        }
        match self.pending.take() {
            Some(text) => self.commit(&text),
            None => String::new(),
        }
    }

    /// Takes `text` as sent without sending it (its key went out as bytes).
    pub(super) fn skip(&mut self, text: &str) {
        let _ = self.commit(text);
    }

    fn commit(&mut self, text: &str) -> String {
        let shared: usize = self
            .sent
            .chars()
            .zip(text.chars())
            .take_while(|(a, b)| a == b)
            .map(|(a, _)| a.len_utf8())
            .sum();
        let typed = text[shared..].to_owned();
        text.clone_into(&mut self.sent);
        typed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_growing_prefix_sends_only_what_is_new() {
        let mut text = SinkText::default();
        assert_eq!(text.changed("a"), "a");
        assert_eq!(text.changed("ab"), "b");
        assert_eq!(text.changed("ab"), "");
    }

    #[test]
    fn a_composition_sends_only_its_commit() {
        let mut text = SinkText::default();
        assert_eq!(text.composed(true), "");
        assert_eq!(text.changed("ni"), "");
        assert_eq!(text.changed("你"), "");
        assert_eq!(text.composed(false), "你");
        assert_eq!(text.changed("你a"), "a");
    }

    #[test]
    fn a_native_reset_sends_what_follows_the_shared_part() {
        let mut text = SinkText::default();
        assert_eq!(text.changed("abc"), "abc");
        assert_eq!(text.changed("x"), "x");
    }

    #[test]
    fn named_keys_keep_their_protocol_name_and_modifiers() {
        assert_eq!(
            named("Backspace", false, false, false),
            Command::Key {
                key: "Backspace".into(),
                shift: false,
                alt: false,
                control: false,
                platform: false,
                character: None,
            }
        );
        assert!(matches!(
            named("Tab", true, false, false),
            Command::Key { shift: true, .. }
        ));
    }

    #[test]
    fn modified_printable_keys_carry_their_character() {
        assert_eq!(
            modified("a", false, true),
            Command::Key {
                key: "a".into(),
                shift: false,
                alt: true,
                control: false,
                platform: false,
                character: Some("a".into()),
            }
        );
    }
}
