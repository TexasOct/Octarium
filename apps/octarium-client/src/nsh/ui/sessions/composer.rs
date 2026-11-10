//! Composer layer: the editor request/event protocol and its adoption binding.
//! The native AppKit editor and the attachment tray rejoin this facade as they land.

#![allow(dead_code, reason = "the native editor and its wiring land next")]
mod attachments;
pub(crate) mod binding;
pub(crate) mod completion;
mod controls;
pub(crate) mod native;
pub(crate) mod panel;
mod permissions;
mod queue;
