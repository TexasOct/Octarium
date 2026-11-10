//! Client-global keymap defaults.
//!
//! Shortcuts are a **client appearance-class setting**: they are product policy,
//! not widget input semantics and not protocol. This module owns the command
//! identities, the per-platform default strokes, the contexts a stroke is active
//! in, and the hint formatting. A renderer adapter installs these as its own key
//! bindings; widgets keep their own text/PTY input semantics.
//!
//! User overrides are not stored yet. When they arrive they extend this module
//! (the default table stays the fallback) instead of creating a second keymap
//! owner in a UI crate.

/// Which platform's stroke column applies.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Platform {
    MacOs,
    Other,
}

impl Platform {
    pub const fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Other
        }
    }
}

/// Stable command identity used by keymap installation, hints and policy tests.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Shortcut {
    OpenSettings,
    OpenWorkspaceSearch,
    NewAgent,
    NewTerminal,
    OpenSubagents,
    SaveActiveFile,
    SelectAllRetainedText,
    TerminalCopy,
    TerminalPaste,
    TreeConfirm,
}

/// Fixed, locale-independent names of the workspace creation commands.
pub const AGENT_LABEL: &str = "Agent";
pub const TERMINAL_LABEL: &str = "Terminal";

/// Context shared by retained text participants and their scoped select-all.
pub const RETAINED_TEXT_CONTEXT: &str = "SessionDetailText";
/// Context of the terminal's application commands, never ordinary PTY bytes.
pub const TERMINAL_CONTEXT: &str = "Terminal";
/// Context of the file/resource tree's confirm command; navigation stays in the tree.
pub const TREE_CONTEXT: &str = "Tree";

struct KeySet {
    mac: &'static [&'static str],
    other: &'static [&'static str],
    context: Option<&'static str>,
}

const KEYS: [(Shortcut, KeySet); 10] = [
    (
        Shortcut::OpenSettings,
        KeySet {
            mac: &["cmd-,"],
            other: &["ctrl-,"],
            context: None,
        },
    ),
    (
        Shortcut::OpenWorkspaceSearch,
        KeySet {
            mac: &["cmd-k"],
            other: &["ctrl-k"],
            context: None,
        },
    ),
    (
        Shortcut::NewAgent,
        KeySet {
            mac: &["cmd-n"],
            other: &["ctrl-n"],
            context: None,
        },
    ),
    (
        Shortcut::NewTerminal,
        KeySet {
            mac: &["cmd-shift-t"],
            other: &["ctrl-shift-t"],
            context: None,
        },
    ),
    (
        Shortcut::OpenSubagents,
        KeySet {
            mac: &["cmd-shift-a"],
            other: &["ctrl-shift-a"],
            context: None,
        },
    ),
    (
        Shortcut::SaveActiveFile,
        KeySet {
            mac: &["cmd-s"],
            other: &["ctrl-s"],
            context: None,
        },
    ),
    (
        Shortcut::SelectAllRetainedText,
        KeySet {
            mac: &["cmd-a"],
            other: &["ctrl-a"],
            context: Some(RETAINED_TEXT_CONTEXT),
        },
    ),
    // The tree owns arrow navigation and disclosure; only confirm is an
    // application command.
    (
        Shortcut::TreeConfirm,
        KeySet {
            mac: &["enter"],
            other: &["enter"],
            context: Some(TREE_CONTEXT),
        },
    ),
    // Both terminal clipboard spellings stay available. On non-macOS the
    // conventional Ctrl+Shift form is primary; bare Ctrl+C/V still reach the PTY.
    (
        Shortcut::TerminalCopy,
        KeySet {
            mac: &["cmd-c", "ctrl-shift-c"],
            other: &["ctrl-shift-c", "cmd-c"],
            context: Some(TERMINAL_CONTEXT),
        },
    ),
    (
        Shortcut::TerminalPaste,
        KeySet {
            mac: &["cmd-v", "ctrl-shift-v"],
            other: &["ctrl-shift-v", "cmd-v"],
            context: Some(TERMINAL_CONTEXT),
        },
    ),
];

impl Shortcut {
    pub const ALL: &'static [Self] = &[
        Self::OpenSettings,
        Self::OpenWorkspaceSearch,
        Self::NewAgent,
        Self::NewTerminal,
        Self::OpenSubagents,
        Self::SaveActiveFile,
        Self::SelectAllRetainedText,
        Self::TerminalCopy,
        Self::TerminalPaste,
        Self::TreeConfirm,
    ];

    fn keys(self) -> &'static KeySet {
        &KEYS
            .iter()
            .find(|(id, _)| *id == self)
            .expect("declared shortcut")
            .1
    }

    /// The default strokes this command owns on `platform`, primary first.
    pub fn keystrokes(self, platform: Platform) -> &'static [&'static str] {
        match platform {
            Platform::MacOs => self.keys().mac,
            Platform::Other => self.keys().other,
        }
    }

    /// The input context this command is scoped to, or `None` for global.
    pub fn context(self) -> Option<&'static str> {
        self.keys().context
    }

    /// Primary keyboard hint, derived from the same stroke the adapter binds.
    pub fn hint(self) -> String {
        self.hint_for(Platform::current())
    }

    pub fn hint_for(self, platform: Platform) -> String {
        self.keystrokes(platform)[0]
            .split('-')
            .map(|part| match part {
                "cmd" if platform == Platform::MacOs => "⌘".to_owned(),
                "cmd" => "Super".to_owned(),
                "ctrl" => "Ctrl".to_owned(),
                "shift" => "Shift".to_owned(),
                "alt" => "Alt".to_owned(),
                key => key.to_uppercase(),
            })
            .collect::<Vec<String>>()
            .join(" ")
    }
}

/// The declared global or context-scoped command that owns `keystroke` while
/// `context` is active.
///
/// `keystroke` must use the same canonical spelling as [`Shortcut::keystrokes`]
/// (`cmd-shift-t`, `enter`, …). A widget that receives raw keystrokes before the
/// adapter resolves bindings — the terminal's PTY path — must leave those strokes
/// to the application instead of consuming them as widget input. The adapter that
/// parses platform keystrokes owns matching; this table is its single source.
pub fn command_for(context: &str, keystroke: &str) -> Option<Shortcut> {
    let platform = Platform::current();
    Shortcut::ALL.iter().copied().find(|shortcut| {
        (shortcut.context().is_none() || shortcut.context() == Some(context))
            && shortcut.keystrokes(platform).contains(&keystroke)
    })
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn catalog_is_complete_unique_and_free_of_duplicate_bindings() {
        assert_eq!(KEYS.len(), Shortcut::ALL.len());
        let ids = Shortcut::ALL.iter().copied().collect::<HashSet<_>>();
        assert_eq!(ids.len(), Shortcut::ALL.len(), "ids must be unique");
        for (id, _) in KEYS {
            assert!(ids.contains(&id), "{id:?} is not in ALL");
        }
        for platform in [Platform::MacOs, Platform::Other] {
            let mut combinations = HashSet::new();
            for shortcut in Shortcut::ALL.iter().copied() {
                let keystrokes = shortcut.keystrokes(platform);
                assert!(!keystrokes.is_empty(), "{shortcut:?} has no stroke");
                for key in keystrokes {
                    assert!(
                        combinations.insert((shortcut.context(), *key)),
                        "duplicate {platform:?} binding {key}"
                    );
                }
            }
        }
    }

    #[test]
    fn hints_follow_the_primary_stroke_of_each_platform() {
        assert_eq!(
            Shortcut::OpenWorkspaceSearch.hint_for(Platform::MacOs),
            "⌘ K"
        );
        assert_eq!(
            Shortcut::OpenWorkspaceSearch.hint_for(Platform::Other),
            "Ctrl K"
        );
        assert_eq!(Shortcut::NewTerminal.hint_for(Platform::MacOs), "⌘ Shift T");
        assert_eq!(Shortcut::TerminalCopy.hint_for(Platform::MacOs), "⌘ C");
        assert_eq!(
            Shortcut::TerminalCopy.hint_for(Platform::Other),
            "Ctrl Shift C"
        );
    }

    #[test]
    fn scoped_commands_own_their_strokes_and_globals_stay_global() {
        let platform = Platform::current();
        for shortcut in Shortcut::ALL.iter().copied() {
            let key = shortcut.keystrokes(platform)[0];
            match shortcut.context() {
                Some(context) => {
                    assert_eq!(command_for(context, key), Some(shortcut));
                    // A scoped command never answers in another context.
                    assert_ne!(command_for("SomeOtherContext", key), Some(shortcut));
                }
                None => {
                    assert_eq!(command_for("SomeOtherContext", key), Some(shortcut));
                }
            }
        }
        assert_eq!(
            command_for(TREE_CONTEXT, "enter"),
            Some(Shortcut::TreeConfirm)
        );
        assert_eq!(command_for(TERMINAL_CONTEXT, "enter"), None);
    }

    #[test]
    fn terminal_clipboard_keeps_both_prior_spellings() {
        assert_eq!(
            Shortcut::TerminalCopy.keystrokes(Platform::MacOs),
            &["cmd-c", "ctrl-shift-c"]
        );
        assert_eq!(
            Shortcut::TerminalCopy.keystrokes(Platform::Other),
            &["ctrl-shift-c", "cmd-c"]
        );
        for shortcut in [Shortcut::TerminalCopy, Shortcut::TerminalPaste] {
            assert_eq!(shortcut.context(), Some(TERMINAL_CONTEXT));
        }
    }
}
