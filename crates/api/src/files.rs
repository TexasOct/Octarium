//! Contained file results. Live identity resolution remains a backend operation.
pub use octarium_domain::files::{FileFingerprint, LineEnding};
use serde::{Deserialize, Serialize};

use crate::identity::FileKey;

mod epoch;
pub mod operations;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct EditableText {
    pub file: FileKey,
    pub text: String,
    pub fingerprint: FileFingerprint,
    pub line_ending: LineEnding,
    pub logical_lines: usize,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct DirectoryEntry {
    pub name: String,
    pub file: FileKey,
    pub is_directory: bool,
    pub is_symlink: bool,
    pub size: Option<u64>,
    pub modified: Option<u64>,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Preview {
    Text {
        content: String,
        size: u64,
        modified: Option<u64>,
    },
    Binary {
        size: u64,
    },
    Oversized {
        size: u64,
        limit: u64,
    },
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum SaveTarget {
    Existing { expected: FileFingerprint },
    RecreateConfirmed,
}
