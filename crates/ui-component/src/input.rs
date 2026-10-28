//! Product-owned editor presentation. Features retain entities, subscriptions,
//! validation, drafts and focus; these recipes return the original Kit controls.
use gpui_kit::{
    Entity, Styled as _,
    component::input::{Input, InputState, Textarea, TextareaState},
};
use minipi_ui_theme::shape;

/// Standard single-line field. Kit owns themed rest/focus/disabled appearance.
/// Embedded fields can retain their existing appearance overrides.
#[inline]
pub fn input(state: &Entity<InputState>) -> Input {
    Input::new(state)
        .rounded(shape::INPUT)
        // Kit centers the single line itself. Its default Medium padding leaves
        // less room than the line height at our 14px rem; the state wrapper's
        // overflow mask then clips CJK glyphs. Keep the full inner height for
        // the editor, including when callers select a compact control size.
        .py_0()
}

/// Standard multiline field, including caller-owned transparent composer frames.
#[inline]
pub fn textarea(state: &Entity<TextareaState>) -> Textarea {
    Textarea::new(state).rounded(shape::INPUT)
}

#[cfg(test)]
mod tests;
