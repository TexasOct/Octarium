//! Extension, editor-text and native-command interaction ownership.

mod editor_text;
mod extension;
mod native_commands;

pub(in crate::backend) use editor_text::EditorTextState;
pub(in crate::backend) use extension::ExtensionState;
pub(in crate::backend) use native_commands::PendingCompact;
