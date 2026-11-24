//! NSH composition root: creates window state and injects platform and feature capabilities.
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{Arc, atomic::AtomicBool},
};

use nsh_core::prelude::*;
use octarium_ui_theme::style;

use crate::nsh::{
    ui::shell::layout::Layout,
    window::{ViewState, pane::projection::Pane},
};

mod bindings;
mod feedback;
mod preferences;
mod surfaces;

#[cfg(test)]
mod tests;

type Locale = ReadSignal<Rc<RefCell<octarium_i18n::I18n>>>;

/// Adopts NSH's ambient `nsh-tasks` Tokio runtime handle so client async
/// tasks share that runtime instead of starting a separate `octarium-async`
/// worker pool.
fn capture_nsh_runtime() -> Option<tokio::runtime::Handle> {
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    drop(nsh_core::element::blocking(move || {
        let _ = tx.send(tokio::runtime::Handle::current());
    }));
    rx.recv().ok()
}

fn adopt_nsh_runtime() {
    if crate::async_runtime::is_initialized() {
        return;
    }
    if let Some(handle) = capture_nsh_runtime() {
        crate::async_runtime::install_shared_handle(handle);
    }
}

#[component]
pub fn App() -> impl IntoElement {
    adopt_nsh_runtime();
    octarium_ui_terminal::install_background_runtime(crate::async_runtime::runtime().clone());
    // The development host also mounts this root, without executable Root tokens.
    nsh_core::element::set_tokens(style::tokens());
    let occlusion = octarium_ui_theme::occlusion::Occlusion::install();
    let local_ready = Arc::new(AtomicBool::new(false));
    let state = ViewState::new(local_ready.clone());
    let pane = Pane::new(&state);
    let notifications = feedback::install(&state);
    let layout = Layout::new(&state, &pane);
    bindings::install_escape(&state, &layout);
    let (settings, copy, syntax) = preferences::install(&state, local_ready);
    provide_context(octarium_ui_sessions::composer::view::ComposerShortcuts(
        settings.shortcuts(),
    ));
    bindings::install(&state, &layout, &settings, occlusion);
    let overlays = state.clone();
    surfaces::mount(state, layout, settings, copy, syntax)
        .child(crate::nsh::ui::dock::confirmation::close(
            overlays.clone(),
            copy,
        ))
        .child(crate::nsh::ui::shell::naming::naming(overlays, copy))
        .child(notifications.host(copy))
}
