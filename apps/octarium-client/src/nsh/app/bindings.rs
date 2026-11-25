use nsh_core::prelude::*;
use octarium_domain::settings::shortcuts::{Platform, Shortcut};
use octarium_ui_settings::view::panel::SettingsPanel;
use octarium_ui_theme::occlusion::Occlusion;

use crate::nsh::{
    ui::shell::layout::Layout,
    window::{ViewState, pane::projection::Pane},
};

pub(super) fn install_escape(state: &ViewState, layout: &Layout) {
    let escape_layout = layout.clone();
    let escape_state = state.clone();
    effect(move || {
        if escape_layout.escape_enabled(&escape_state) {
            let layout = escape_layout.clone();
            let state = escape_state.clone();
            nsh_core::element::on_key_with(
                "escape",
                nsh_core::element::KeyOptions {
                    when: nsh_core::keymap::When::Always,
                    repeat: false,
                    // This binding only exists for one dismissible overlay with
                    // clear IME/owner pins. Consume that Escape, as NSH 0.4 did;
                    // never let it also cancel a focused editor/terminal action.
                    pass_through: false,
                    ..Default::default()
                },
                move |_| layout.dismiss_overlay(&state),
            );
        }
    });
}

pub(super) fn install(
    state: &ViewState,
    layout: &Layout,
    settings: &SettingsPanel,
    occlusion: Occlusion,
) {
    let settings_open = settings.is_open();
    bind_settings_navigation(settings, layout);
    install_shortcuts(state, layout, settings, occlusion);
    let settings_lease = octarium_ui_theme::occlusion::Lease::new();
    effect(move || settings_lease.set(settings_open.get()));
    let focus_state = state.clone();
    let focus_layout = layout.clone();
    effect(move || {
        let other = focus_state.file_name_visible()
            || settings_open.get()
            || focus_layout.focus_overlay_open()
            || focus_state
                .naming
                .with(|n| n.as_ref().is_some_and(|n| n.visible.get()))
            || focus_state
                .closes
                .with(|q| q.unavailable || !q.requests.is_empty())
            || focus_state.window_close.with(|w| w.is_some())
            || focus_state
                .terminal_projection
                .with(|p| p.values().any(|p| p.actions.confirmation_open.get()));
        focus_state.update_terminal_focus_blockers(occlusion, other);
    });
    let close_state = state.clone();
    effect(move || {
        if !settings_open.get()
            && !close_state.navigation_blocked()
            && close_state
                .closes
                .with(|q| q.requests.is_empty() && !q.unavailable)
            && close_state.window_close.with(|w| w.is_none())
        {
            let state = close_state.clone();
            nsh_core::element::on_key_with(
                "mod+w",
                nsh_core::element::KeyOptions {
                    when: nsh_core::keymap::When::Always,
                    ..Default::default()
                },
                move |_| {
                    let pane = Pane::new(&state.active());
                    if let Some(item) = pane.selected().get_untracked() {
                        pane.close(&item);
                    } else {
                        pane.close_leaf();
                    }
                },
            );
        }
    });
}

fn install_shortcuts(
    state: &ViewState,
    layout: &Layout,
    settings: &SettingsPanel,
    occlusion: Occlusion,
) {
    let keys = settings.shortcuts();
    let settings_open = settings.is_open();
    let composing = state.composition_blocked();
    let state = state.clone();
    let layout = layout.clone();
    effect(move || {
        if settings_open.get()
            || composing.get()
            || occlusion.blocked()
            || state.navigation_blocked()
        {
            return;
        }
        let keys = keys.get();
        for action in [
            Shortcut::OpenSettings,
            Shortcut::ToggleSidebar,
            Shortcut::ToggleInspector,
        ] {
            let Some(stroke) = keys.stroke(action, Platform::current()) else {
                continue;
            };
            let stroke = stroke.replace('-', "+");
            let state = state.clone();
            let layout = layout.clone();
            nsh_core::element::on_key_with(
                &stroke,
                nsh_core::element::KeyOptions {
                    when: nsh_core::keymap::When::Always,
                    repeat: false,
                    pass_through: false,
                    ..Default::default()
                },
                move |_| {
                    if settings_open.get_untracked()
                        || composing.get_untracked()
                        || occlusion.blocked()
                        || state.navigation_blocked()
                    {
                        return;
                    }
                    match action {
                        Shortcut::OpenSettings => settings_open.set(true),
                        Shortcut::ToggleSidebar => layout.toggle_navigation(&state),
                        Shortcut::ToggleInspector => layout.toggle_auxiliary(&state),
                        _ => unreachable!(),
                    }
                },
            );
        }
    });
}

/// Explicit directory activation dismisses the compact drawer, including a
/// repeated activation. Scrollspy and resizing do not issue this request.
pub(super) fn bind_settings_navigation(settings: &SettingsPanel, layout: &Layout) {
    let requests = settings.navigation_requests();
    let compact = layout.compact;
    let overlay = layout.navigation_overlay_open;
    let previous = std::cell::Cell::new(requests.get_untracked());
    effect(move || {
        let revision = requests.get();
        if revision != previous.replace(revision) && compact.get_untracked() {
            overlay.set(false);
        }
    });
}
