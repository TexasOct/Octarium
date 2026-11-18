//! Adapter bridge: generic callers never see native offsets or file stamps.
use std::path::Path;

use octarium_agent_protocol::{
    AgentCatalogError, HistoryContinuation, HistoryCursorScope, HistoryOpenLimits, HistoryPage,
    HistoryPageError, HistoryPageLimits, HistoryPageSource,
};

use super::{OlderCursor, PageError, PageLimits, SavedHistoryPages};

pub(crate) fn open(
    path: &Path,
    expected: &octarium_domain::SessionId,
    workspace: &Path,
    limits: HistoryOpenLimits,
) -> Result<Box<dyn HistoryPageSource>, HistoryPageError> {
    let reader =
        SavedHistoryPages::open_bounded(path, expected, workspace, limits.max_read_bytes())
            .map_err(error)?;
    Ok(Box::new(Source {
        reader,
        cursors: HistoryCursorScope::new(),
    }))
}

struct Source {
    reader: SavedHistoryPages,
    cursors: HistoryCursorScope,
}
impl HistoryPageSource for Source {
    fn read(
        &mut self,
        before: Option<&HistoryContinuation>,
        limits: HistoryPageLimits,
    ) -> Result<HistoryPage, HistoryPageError> {
        let cursor = before
            .map(|cursor| {
                let bytes: [u8; 8] = self
                    .cursors
                    .resolve(cursor)?
                    .try_into()
                    .map_err(|_| HistoryPageError::InvalidContinuation)?;
                Ok::<_, HistoryPageError>(OlderCursor {
                    owner: self.reader.owner.clone(),
                    before: u64::from_be_bytes(bytes),
                })
            })
            .transpose()?;
        let page = self
            .reader
            .read(cursor.as_ref(), page_limits(limits))
            .map_err(error)?;
        self.publish(page)
    }

    fn read_tail_before(
        &mut self,
        anchor: &str,
        limits: HistoryPageLimits,
    ) -> Result<HistoryPage, HistoryPageError> {
        let page = self
            .reader
            .read_before_entry(anchor, page_limits(limits))
            .map_err(error)?;
        self.publish(page)
    }
}
impl Source {
    /// Converts a native page into the generic page; the native offset is hidden
    /// behind a scope-bound continuation.
    fn publish(&mut self, page: super::HistoryPage) -> Result<HistoryPage, HistoryPageError> {
        let next = page
            .next_older
            .map(|cursor| self.cursors.continuation(&cursor.before.to_be_bytes()))
            .transpose()?;
        Ok(HistoryPage::new(
            page.entries,
            next,
            page.source_bytes,
            page.scanned_bytes,
        ))
    }
}
fn page_limits(limits: HistoryPageLimits) -> PageLimits {
    PageLimits {
        max_entries: limits.max_entries(),
        max_bytes: limits.max_bytes(),
        max_scan_bytes: limits.max_scan_bytes(),
    }
}
fn error(error: PageError) -> HistoryPageError {
    match error {
        PageError::Io(error) => AgentCatalogError::Io {
            detail: error.to_string(),
        }
        .into(),
        PageError::InvalidLimits => HistoryPageError::InvalidLimits,
        PageError::InvalidHeader => AgentCatalogError::Corrupt {
            detail: "history source identity does not match".into(),
        }
        .into(),
        PageError::UnsupportedVersion => AgentCatalogError::UnsupportedFormat {
            detail: "bounded Pi history requires version 3 or later".into(),
        }
        .into(),
        PageError::SourceChanged => HistoryPageError::ResetRequired,
        PageError::ForeignCursor => HistoryPageError::ForeignContinuation,
        PageError::InvalidRecord => HistoryPageError::InvalidRecord,
        PageError::OversizedRecord => HistoryPageError::OversizedEntry,
        PageError::ScanLimit => HistoryPageError::ScanLimit,
        PageError::AnchorNotFound => HistoryPageError::AnchorNotFound,
    }
}
