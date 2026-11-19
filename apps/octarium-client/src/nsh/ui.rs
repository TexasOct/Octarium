//! Shell chrome, dock/reading presentation, settings, pages,
//! retained host mounts and window overlays.
pub(crate) mod conversation_view;
// Sessions-list presentation and data projection are paused by product scope.
// Keep the implementation available without mounting or compiling its wiring.
// pub(crate) mod conversations;
pub(crate) mod dock;
pub(crate) mod hosts;
pub(super) mod notifications;
pub(super) mod pages;
pub(crate) mod shell;

pub(crate) use super::profile;
