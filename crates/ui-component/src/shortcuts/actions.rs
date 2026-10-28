//! Neutral action identities; old feature paths re-export these exact types.
//! Preserve serialized action names for existing callers/keymaps.
mod settings {
    gpui_kit::actions!(settings, [OpenSettings]);
}
mod navigation {
    gpui_kit::actions!(workspace_navigation, [OpenWorkspaceSearch]);
}
mod dock {
    gpui_kit::actions!(workspace_dock, [NewAgent, NewTerminal, OpenSubagents]);
}
mod files {
    gpui_kit::actions!(file_editor, [SaveActiveFile]);
}
mod terminal {
    gpui_kit::actions!(terminal, [TerminalCopy, TerminalPaste]);
}
pub use dock::{NewAgent, NewTerminal, OpenSubagents};
pub use files::SaveActiveFile;
pub use navigation::OpenWorkspaceSearch;
pub use settings::OpenSettings;
pub use terminal::{TerminalCopy, TerminalPaste};
