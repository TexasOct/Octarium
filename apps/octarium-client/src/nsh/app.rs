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

#[component]
pub fn App() -> impl IntoElement {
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
