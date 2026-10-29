//! Compatibility facade over the shared input recipes.
//!
//! `minipi-ui-composer` owns the product input presentation; this module keeps the
//! existing `minipi_component::input::*` call sites and the component-level
//! tests intact while features that only need inputs depend on the smaller
//! crate.
pub use gpui_kit::component::input::{InputState, TextareaState};
pub use minipi_ui_composer::{input, textarea};

#[cfg(test)]
mod tests;
