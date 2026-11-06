//! Octarium-owned shortcut policy. Features handle actions; this module owns keys,
//! platform variants, contexts, hints and once-per-App registration.
//!
//! Kit's editor/menu/navigation bindings and terminal protocol encoding remain
//! with those owners. They are widget input semantics, not global commands.
use gpui_kit::{App, Global, KeyBinding};

mod actions;
pub use actions::{
    NewAgent, NewTerminal, OpenSettings, OpenSubagents, OpenWorkspaceSearch, SaveActiveFile,
    TerminalCopy, TerminalPaste,
};

/// Fixed, locale-independent names of the workspace creation commands.
pub const AGENT_LABEL: &str = "Agent";
pub const TERMINAL_LABEL: &str = "Terminal";

/// Context shared by retained text participants and their scoped SelectAll.
pub const RETAINED_TEXT_CONTEXT: &str = "SessionDetailText";
/// Context of the terminal's application commands, never ordinary PTY bytes.
pub const TERMINAL_CONTEXT: &str = "Terminal";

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

/// Stable command identity used by registration, UI hints and policy tests.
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

struct Definition {
    id: Shortcut,
    mac: &'static [&'static str],
    other: &'static [&'static str],
    context: Option<&'static str>,
    /// GPUI 0.3.10 requires static keystroke sources; `KeyBinding::load` handles
    /// dynamic strings, which this policy never needs.
    binding: fn(&'static str, Option<&str>) -> KeyBinding,
}

const DEFINITIONS: &[Definition] = &[
    Definition {
        id: Shortcut::OpenSettings,
        mac: &["cmd-,"],
        other: &["ctrl-,"],
        context: None,
        binding: |key, context| KeyBinding::new(key, OpenSettings, context),
    },
    Definition {
        id: Shortcut::OpenWorkspaceSearch,
        mac: &["cmd-k"],
        other: &["ctrl-k"],
        context: None,
        binding: |key, context| KeyBinding::new(key, OpenWorkspaceSearch, context),
    },
    Definition {
        id: Shortcut::NewAgent,
        mac: &["cmd-n"],
        other: &["ctrl-n"],
        context: None,
        binding: |key, context| KeyBinding::new(key, NewAgent, context),
    },
    Definition {
        id: Shortcut::NewTerminal,
        mac: &["cmd-shift-t"],
        other: &["ctrl-shift-t"],
        context: None,
        binding: |key, context| KeyBinding::new(key, NewTerminal, context),
    },
    Definition {
        id: Shortcut::OpenSubagents,
        mac: &["cmd-shift-a"],
        other: &["ctrl-shift-a"],
        context: None,
        binding: |key, context| KeyBinding::new(key, OpenSubagents, context),
    },
    Definition {
        id: Shortcut::SaveActiveFile,
        mac: &["cmd-s"],
        other: &["ctrl-s"],
        context: None,
        binding: |key, context| KeyBinding::new(key, SaveActiveFile, context),
    },
    Definition {
        id: Shortcut::SelectAllRetainedText,
        mac: &["cmd-a"],
        other: &["ctrl-a"],
        context: Some(RETAINED_TEXT_CONTEXT),
        binding: |key, context| KeyBinding::new(key, gpui_kit::base::input::SelectAll, context),
    },
    // Kit Tree owns arrow navigation/disclosure, but does not bind Confirm.
    Definition {
        id: Shortcut::TreeConfirm,
        mac: &["enter"],
        other: &["enter"],
        context: Some("Tree"),
        binding: |key, context| {
            KeyBinding::new(
                key,
                gpui_kit::base::actions::Confirm { secondary: false },
                context,
            )
        },
    },
    // Retain both existing terminal clipboard forms. On non-macOS the
    // conventional Ctrl+Shift form is primary; bare Ctrl+C/V still reach PTY.
    Definition {
        id: Shortcut::TerminalCopy,
        mac: &["cmd-c", "ctrl-shift-c"],
        other: &["ctrl-shift-c", "cmd-c"],
        context: Some(TERMINAL_CONTEXT),
        binding: |key, context| KeyBinding::new(key, TerminalCopy, context),
    },
    Definition {
        id: Shortcut::TerminalPaste,
        mac: &["cmd-v", "ctrl-shift-v"],
        other: &["ctrl-shift-v", "cmd-v"],
        context: Some(TERMINAL_CONTEXT),
        binding: |key, context| KeyBinding::new(key, TerminalPaste, context),
    },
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

    fn definition(self) -> &'static Definition {
        DEFINITIONS
            .iter()
            .find(|definition| definition.id == self)
            .expect("declared shortcut")
    }

    pub fn keystrokes(self, platform: Platform) -> &'static [&'static str] {
        let definition = self.definition();
        match platform {
            Platform::MacOs => definition.mac,
            Platform::Other => definition.other,
        }
    }

    pub fn context(self) -> Option<&'static str> {
        self.definition().context
    }

    /// Every stroke this shortcut declares on `platform`.
    pub fn declared(self, platform: Platform) -> impl Iterator<Item = gpui_kit::Keystroke> {
        self.keystrokes(platform)
            .iter()
            .filter_map(|key| gpui_kit::Keystroke::parse(key).ok())
    }

    /// Primary keyboard hint, derived from the same stroke used for binding.
    pub fn hint(self) -> String {
        self.hint_for(Platform::current())
    }

    pub fn hint_for(self, platform: Platform) -> String {
        self.keystrokes(platform)[0]
            .split('-')
            .map(|part| match part {
                "cmd" if platform == Platform::MacOs => "⌘".into(),
                "cmd" => "Super".into(),
                "ctrl" => "Ctrl".into(),
                "shift" => "Shift".into(),
                "alt" => "Alt".into(),
                key => key.to_uppercase(),
            })
            .collect::<Vec<String>>()
            .join(" ")
    }
}

/// The declared global or context-specific command that owns `keystroke` while
/// `context` is active. A widget that receives raw keystrokes before key bindings resolve
/// (the terminal's PTY key path) must leave these strokes to the application
/// instead of consuming them as widget input.
pub fn command_in(context: &str, keystroke: &gpui_kit::Keystroke) -> Option<Shortcut> {
    let platform = Platform::current();
    Shortcut::ALL.iter().copied().find(|shortcut| {
        (shortcut.context().is_none() || shortcut.context() == Some(context))
            && shortcut.keystrokes(platform).iter().any(|declared| {
                (shortcut.definition().binding)(declared, shortcut.context())
                    .match_keystrokes(std::slice::from_ref(keystroke))
                    == Some(false)
            })
    })
}

struct Initialized;
impl Global for Initialized {}

/// Install the entire application keymap once per App, before native menus.
/// Standalone feature hosts may call this too; repeated calls are harmless.
pub fn init(cx: &mut App) {
    if cx.has_global::<Initialized>() {
        return;
    }
    cx.bind_keys(DEFINITIONS.iter().flat_map(|definition| {
        definition
            .id
            .keystrokes(Platform::current())
            .iter()
            .map(|key| (definition.binding)(key, definition.context))
    }));
    cx.set_global(Initialized);
}

#[cfg(test)]
mod tests;
