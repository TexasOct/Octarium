//! Shared fixtures selected by consumer dev-dependencies.

pub mod backend;
pub mod performance;
pub mod pi;

// Removed with the GPUI renderer (2026-11-09): the hosted test app installed
// theme/component registries that no longer exist. It is not retained; headless
// fixtures live in `backend`, `performance` and `pi`.
