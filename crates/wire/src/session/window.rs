//! Explicit observer history windows. Execution state and originals stay with the daemon.
#[cfg(test)]
mod tests;
use octarium_api::snapshots::{ReadingWindow, SessionSnapshot};
use serde::{Deserialize, Serialize};

use super::WireSessionSnapshot;
use crate::error::WireBackendError;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireReadingWindow {
    pub timeline_start: u64,
    pub omitted_entries: u64,
}
impl From<ReadingWindow> for WireReadingWindow {
    fn from(value: ReadingWindow) -> Self {
        Self {
            timeline_start: value.timeline_start,
            omitted_entries: value.omitted_entries,
        }
    }
}
impl From<WireReadingWindow> for ReadingWindow {
    fn from(value: WireReadingWindow) -> Self {
        Self {
            timeline_start: value.timeline_start,
            omitted_entries: value.omitted_entries,
        }
    }
}

impl WireSessionSnapshot {
    /// Encode an observer window selected by the API snapshot contract.
    ///
    /// `timeline_limit` is the caller's observation policy. Wire only encodes
    /// the resulting snapshot; it never decides how much history is retained.
    pub fn windowed(
        value: &SessionSnapshot,
        timeline_limit: usize,
    ) -> Result<Self, WireBackendError> {
        let windowed = value.windowed(timeline_limit);
        Self::with_reading(
            &windowed,
            crate::conversation::WireConversationSnapshot::try_from(&windowed.conversation)?,
            crate::conversation::WireTranscriptSnapshot::from(&windowed.transcript),
            windowed.reading_window.map(Into::into),
            // A title preview, not a second channel for the first full prompt.
            crate::catalog::WireSessionSummary::with_preview_limit(&value.summary, 1024),
        )
    }
}
