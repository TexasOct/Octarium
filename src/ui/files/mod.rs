//! GPUI Files tree, retained editors, and dock panels.

pub(in crate::ui) mod copy;
mod editor;
mod navigator;
mod panel;
mod surface;

pub(crate) use copy::{FilesCopy, FilesText};
pub(crate) use editor::CloseRequest;
pub(crate) use panel::FilePanel;
pub(crate) use surface::{FilesExpansionChanged, FilesPanelOpened, FilesSurface};

#[cfg(test)]
pub(crate) use crate::files::resource::CloseDecision;

#[cfg(test)]
mod service_restore_tests;
