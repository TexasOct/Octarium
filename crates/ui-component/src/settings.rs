//! Shared settings actions and value-control presentation; hosts own the dialog.
use gpui_kit::{
    App, ElementId, Entity, SharedString,
    component::{
        FocusableExt as _,
        select::{Select, SelectDelegate, SelectState},
    },
};

pub use crate::shortcuts::OpenSettings;

/// Compatibility entry point; all application keys are registered centrally.
pub fn init(cx: &mut gpui_kit::App) {
    crate::shortcuts::init(cx);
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
    crate::selector::select(id, state, label, cx).focus_ring(false)
}
