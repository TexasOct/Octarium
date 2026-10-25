//! Shared settings actions and value-control presentation; hosts own the dialog.
use gpui_kit::component::FocusableExt as _;
use gpui_kit::component::select::{Select, SelectDelegate, SelectState};
use gpui_kit::{App, ElementId, Entity, SharedString, Styled as _};
use minipi_ui_theme::MaterialTokens;

gpui_kit::actions!(settings, [OpenSettings]);

pub fn init(cx: &mut gpui_kit::App) {
    #[cfg(target_os = "macos")]
    let shortcut = "cmd-,";
    #[cfg(not(target_os = "macos"))]
    let shortcut = "ctrl-,";
    cx.bind_keys([gpui_kit::KeyBinding::new(shortcut, OpenSettings, None)]);
}

/// Neutral value control for settings forms, with a focused/open border and no
/// outer ring. Callers retain the Select state, identity, commands and layout.
/// Returns the stock control so callers can still use its full builder API.
#[inline]
pub fn value_select<D: SelectDelegate + 'static>(
    id: impl Into<ElementId>,
    state: &Entity<SelectState<D>>,
    label: impl Into<SharedString>,
    cx: &App,
) -> Select<D> {
    crate::selector::select(id, state, label, cx)
        .focus_ring(false)
        .bg(MaterialTokens::current(cx).surface_container)
}
