//! Product-owned editor presentation. Features retain entities, subscriptions,
//! validation, drafts and focus; these recipes return the original Kit controls.
use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::{Entity, Styled as _};
use minipi_ui_theme::shape;

/// Standard single-line field. Kit owns themed rest/focus/disabled appearance.
/// Embedded search/rename fields can retain their existing appearance overrides.
#[inline]
pub fn input(state: &Entity<InputState>) -> Input {
    Input::new(state).rounded(shape::CONTROL)
}

/// Standard multiline field, including caller-owned transparent composer frames.
#[inline]
pub fn textarea(state: &Entity<TextareaState>) -> Textarea {
    Textarea::new(state).rounded(shape::CONTROL)
}

#[cfg(test)]
mod tests;
