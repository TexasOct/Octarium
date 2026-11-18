//! Native App root, shell, docking presentation and retained host mounts.
pub(crate) mod app;
pub(crate) mod conversation;
// Sessions-list presentation and data projection are paused by product scope.
// Keep the implementation available without mounting or compiling its wiring.
// pub(crate) mod conversations;
pub(crate) mod dock;
mod fonts;
pub(crate) mod hosts;
pub(super) mod notifications;
mod settings_syntax;
pub(crate) mod shell;

pub(crate) use super::profile;
