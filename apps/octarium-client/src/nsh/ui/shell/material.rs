//! One native BehindWindow material for the GPUI host, with separate shell and
//! workspace tint coverage. Full screen, unknown window state and Reduce
//! Transparency use a solid shell.
//!
//! The AppKit host has none: its transparency never took effect, so `shell.rs`
//! compiles this module only for the `gpui` feature.

use std::time::Duration;

use nsh_core::{
    desktop::{Backdrop, WindowAttributes, WindowMode},
    element::{desktop as window, run_on_main_thread, timer},
    prelude::*,
};
use octarium_domain::settings::material::MaterialPreferences;
use octarium_ui_theme::style::{self, ColorRole, material as tokens};

fn material_enabled(mode: Option<WindowMode>, reduce_transparency: bool, requested: bool) -> bool {
    requested
        && !reduce_transparency
        && matches!(mode, Some(WindowMode::Normal | WindowMode::Maximized))
}

fn attributes(enabled: bool) -> WindowAttributes {
    // Incremental attributes leave titlebar, traffic lights and geometry alone.
    let mut attributes = WindowAttributes::default();
    attributes.transparent = Some(enabled);
    attributes.backdrop = Some(if enabled {
        Backdrop::Window
    } else {
        Backdrop::None
    });
    attributes
}

fn install(
    reduce_transparency: ReadSignal<bool>,
    preferences: Memo<MaterialPreferences>,
) -> Memo<bool> {
    let native_window = window::current_window();
    let observed_window = native_window.clone();
    let enabled = computed(move || {
        material_enabled(
            observed_window.state().map(|state| state.mode),
            reduce_transparency.get(),
            preferences.get().enabled,
        )
    });
    effect(move || {
        // GPUI applies the incremental attributes itself, mapping
        // `Backdrop::Window` onto its blurred window appearance.
        native_window.set(attributes(enabled.get()));
    });
    enabled
}

fn surface(enabled: Memo<bool>, preferences: Memo<MaterialPreferences>) -> View {
    view().absolute().inset(px(0.0)).bg(move || {
        if enabled.get() {
            style::tint(
                ColorRole::Shell,
                tokens::shell_tint(preferences.get().intensity),
            )
        } else {
            style::color(ColorRole::Shell)
        }
    })
}

fn workspace_opacity(
    enabled: Memo<bool>,
    preferences: Memo<MaterialPreferences>,
    dark: Memo<bool>,
) -> Memo<f32> {
    computed(move || {
        if enabled.get() {
            tokens::workspace_tint(preferences.get().intensity, dark.get())
        } else {
            1.0
        }
    })
}

/// Install one window backdrop and share its effective mode with the reading plane.
pub(crate) fn mount(preferences: Memo<MaterialPreferences>, dark: Memo<bool>) -> (View, Memo<f32>) {
    // Fail closed until AppKit has supplied its accessibility setting. NSH's
    // environment exposes Reduce Motion, but not Reduce Transparency yet.
    let reduce_transparency = signal(true);
    spawn(async move {
        loop {
            let reduce = run_on_main_thread(|| {
                use nsh_platform_macos::{objc2::MainThreadMarker, objc2_app_kit::NSWorkspace};
                if MainThreadMarker::new().is_none() {
                    return true;
                }
                NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceTransparency()
            })
            .await
            .unwrap_or(true);
            if reduce_transparency.get() != reduce {
                reduce_transparency.set(reduce);
            }
            // Owner-scoped polling covers both AppKit and the opt-in GPUI host;
            // only a bool crosses threads, and disposal cancels the task/timer.
            timer(Duration::from_millis(500)).await;
        }
    });
    let enabled = install(reduce_transparency.read_only(), preferences);
    (
        surface(enabled, preferences),
        workspace_opacity(enabled, preferences, dark),
    )
}

#[cfg(test)]
mod tests;
