//! Ordered navigation projection (renderer-neutral).
pub mod model;

pub use model::{
    NavigationIntent, NavigationModel, NavigationRenameTarget, ProjectRow, WorkspaceRow,
};

// Removed with the GPUI renderer (2026-11-09): the retained navigation view and
// The reference source for these modules now lives under the crate's
// `reference/` directory (same relative paths), so it never compiles and is not
// mistaken for an orphaned module by tooling.
// its row builders/tests are kept as reference source, not compiled.
//
// mod rows;
// pub use octarium_component::shortcuts::OpenWorkspaceSearch;
// use rows::icon_action;
