//! The session surface, layered by what the reader does with it.
//!
//! - [`list`]: retained sessions of the selected workspace.
//! - [`conversation`]: the reading column (header, transcript, input frame).
//! - [`message`]: one row's content and container, styled by its presentation.
//! - [`composer`]: the editor request/event protocol, its adoption binding and the slash completion
//!   it feeds.

pub(crate) mod composer;
pub(crate) mod conversation;
pub(crate) mod list;
pub(crate) mod message;

/// The native editor protocol under its historical name.
pub(crate) use composer::native as native_editor;
