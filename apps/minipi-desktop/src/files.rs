//! Local editor policies, structure watching and draft delivery.
pub mod drafts;
mod editor;
pub(crate) mod git;

pub use editor::LocalFileFactory;
