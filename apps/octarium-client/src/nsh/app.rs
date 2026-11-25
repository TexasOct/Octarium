//! NSH composition root: creates window state and injects platform and feature capabilities.
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{Arc, atomic::AtomicBool},
};

use nsh_core::prelude::*;
use octarium_ui_theme::style;

use crate::nsh::{
    ui::shell::{layout::Layout, titlebar::titlebar_attributes},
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

/// Declares the desktop main window and NSH 0.7 lifecycle policy around `content`.
pub(super) fn desktop_window<E: IntoElements>(
    content: impl Fn() -> E + 'static,
) -> impl IntoElement {
    // NSH 0.7 uses window model v2 where the app root is an invisible host;
    // declare the desktop window explicitly and quit when it closes until
    // nsh-platform-gpui supports Dock reopen.
    nsh_core::element::desktop::set_quit_mode(nsh_core::desktop::QuitMode::LastWindowClosed);
    let open = signal(true);
    nsh_core::element::desktop::on_reopen(move || open.set(true));
    nsh_core::element::desktop::window()
        .id("main")
        .title("Octarium")
        .attributes(titlebar_attributes(style::dimension::WINDOW_HEADER))
        .default_size(size(px(1180.0), px(780.0)))
        .open(open)
        .on_open_change(move |event| open.set(event.open))
        .content(content)
}

#[component]
pub fn App() -> impl IntoElement {
    adopt_nsh_runtime();
    octarium_ui_terminal::install_background_runtime(crate::async_runtime::runtime().clone());
    // The development host also mounts this root, without executable Root tokens.
    nsh_core::element::set_tokens(style::tokens());
    desktop_window(move || {
        let occlusion = octarium_ui_theme::occlusion::Occlusion::install();
        let local_ready = Arc::new(AtomicBool::new(false));
        let state = ViewState::new(local_ready.clone());
        install_window_close_guard(&state);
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
    })
}

fn install_window_close_guard(state: &ViewState) {
    let native_window = nsh_core::element::desktop::current_window();
    let mut attributes = nsh_core::desktop::WindowAttributes::default();
    attributes.close_on_press = Some(false);
    native_window.set(attributes);

    let close_state = state.clone();
    let close_window = native_window.clone();
    native_window.on_close_press(move |_| {
        let window = close_window.clone();
        close_state.request_window_close(
            crate::nsh::window::closing::policy::WindowCloseKind::CloseWindow,
            Rc::new(move || window.close()),
            Rc::new(|| {}),
        );
    });

    let quit_state = state.clone();
    nsh_core::element::desktop::on_quit_request(move || {
        quit_state.request_window_close(
            crate::nsh::window::closing::policy::WindowCloseKind::QuitApp,
            Rc::new(nsh_core::element::desktop::quit),
            Rc::new(nsh_core::element::desktop::cancel_quit_request),
        );
    });
}
