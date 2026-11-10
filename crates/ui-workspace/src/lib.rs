//! Renderer-neutral workspace and navigation values.
//!
//! The navigation model below is the only compiled surface: ordered rows,
//! disclosure, selection/busy state and exact rename targets, with no acquiring,
//! persistence or lifecycle effects. The dock, registration and snapshot views,
//! and the navigation view itself, are kept as reference source but are not
//! compiled (see the commented declarations in `navigation.rs`).

pub mod navigation;

// Removed with the GPUI renderer (2026-11-09); re-enabling needs `gpui-kit`,
// The reference source for these modules now lives under the crate's
// `reference/` directory (same relative paths), so it never compiles and is not
// mistaken for an orphaned module by tooling.
// `octarium-ui-framework`, `octarium-ui-theme`, `octarium-i18n` and
// `serde_json` back in Cargo.toml.
//
// pub mod dock;
// pub mod registration;
// pub mod snapshot;
