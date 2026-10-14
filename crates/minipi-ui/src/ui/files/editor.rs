//! Retained file editor integration for the workspace Files surface.
//!
//! Phase B1 covers the non-visual half of the files/editor child:
//!
//! - [`resource`] — one retained editor owner per `WorkspaceFileId`, holding
//!   the editor entity, the Phase A `FileResource` state machine, and typed
//!   presentation status.
//! - Background filesystem requests and results live in `minipi_backend::files`.
//! - [`controller`] — the resource registry, active-file routing, the
//!   external-change policy, and the Save/Discard/Cancel close protocol.
//!
//! Pane placement and panel removal are injected through
//! [`controller::PanelCommand`], so this module never imports the dock layout.
//! The Files navigator and the visible panel renderer are the next
//! continuation; they consume only the contracts re-exported here.

mod controller;

mod resource;

pub(crate) use crate::files::CloseRequest;
pub(crate) use controller::FileEditorController;
pub(crate) use controller::LanguageCommand;
pub(super) use resource::{FileEditorResource, FileEditorStatus};

use gpui_kit::{App, KeyBinding};

gpui_kit::actions!(file_editor, [SaveActiveFile]);

/// Binds `Cmd+S` on macOS and `Ctrl+S` elsewhere to [`SaveActiveFile`].
///
/// The binding carries no key context, so the focused file panel receives it
/// wherever the editor has focus. The handler routes to the controller, which
/// writes the active resource only and ignores the action when no file is
/// active.
pub fn init_file_editor_keybindings(cx: &mut App) {
    #[cfg(target_os = "macos")]
    let binding = KeyBinding::new("cmd-s", SaveActiveFile, None);
    #[cfg(not(target_os = "macos"))]
    let binding = KeyBinding::new("ctrl-s", SaveActiveFile, None);
    cx.bind_keys([binding]);
}
