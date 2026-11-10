//! Subagent list/detail projection over domain observations (renderer-neutral).
pub mod model;

pub use model::*;

// Removed with the GPUI renderer (2026-11-09): the control, details, tree and
// The reference source for these modules now lives under the crate's
// `reference/` directory (same relative paths), so it never compiles and is not
// mistaken for an orphaned module by tooling.
// test modules are kept as reference source, not compiled.
//
// mod control;
// mod details;
// mod tree;
// #[cfg(test)]
// mod tests;
