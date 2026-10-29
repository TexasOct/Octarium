//! Product-owned input presentation.
//!
//! Single-line fields, multiline drafts and the draft composer's surface share
//! one visual language: Kit owns rest/focus/disabled appearance, this crate owns
//! the product recipes and the geometry a draft frame occupies. Features retain
//! their editor entities, validation, drafts and focus.
use gpui_kit::{
    Entity, Styled as _,
    component::input::{Input, InputState, Textarea, TextareaState},
};
use minipi_ui_theme::shape;

pub mod attachments;
pub mod composer;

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
