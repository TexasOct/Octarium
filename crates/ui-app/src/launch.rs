//! Application window composition over the original retained AppView.
//!
//! Desktop initializes Kit/themes before calling this seam. Its builder supplies
//! the real Shell, Settings and startup/resource owners to `AppView::new` and
//! `begin_startup`; the framework only installs Root and intercepts window close.
use std::rc::Rc;

use gpui_kit::{App, Entity, Window};
pub use octarium_ui_framework::{WindowCloseRequest, WindowCloseSink, WindowHost};
use octarium_ui_terminal::runtime::TerminalRuntime;

use crate::AppView;

/// Open the existing application view with Shell's unchanged platform chrome.
///
/// `close` routes to the original application close coordinator. It must keep
/// the exact request pending through dirty decisions, persistence and runtime
/// cleanup, then resolve it with the originating Window. This function adds no
/// application quit handler or competing finalizer.
///
/// The concrete Desktop startup/selected-binding provider is supplied by the
/// application composition owner; no fallback or parallel AppView is created.
pub fn open_app<R: Send + 'static, T: TerminalRuntime>(
    cx: &mut App,
    close: Rc<WindowCloseSink>,
    build: impl FnOnce(&WindowHost, &mut Window, &mut App) -> Entity<AppView<R, T>>,
) -> gpui_kit::Result<(WindowHost, Entity<AppView<R, T>>)> {
    WindowHost::open(
        octarium_ui_framework::WindowSpec::new(octarium_ui_shell::app_window_options()),
        close,
        cx,
        build,
    )
}

#[cfg(test)]
mod tests;
