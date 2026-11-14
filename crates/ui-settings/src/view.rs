//! The Settings NSH pages. [`panel`] owns the destination, its trigger and the
//! appearance category; each other category is its own page section over the
//! same panel and selection.

#![allow(
    dead_code,
    reason = "category controls exist before every external owner mounts its side"
)]
pub mod copy;
mod fonts;
mod locale;
mod navigation;
pub mod panel;
mod preset;
pub mod syntax;
