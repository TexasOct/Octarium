//! Client editor state, draft persistence and daemon-backed file presentation.
mod access;
mod image_path;
mod watch;
pub use access::FileAccess;
pub mod drafts;
mod editor;
pub(crate) mod git;

pub use editor::LocalFileFactory;
