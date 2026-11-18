//! Adapter bridge: generic callers never see native offsets or file stamps.
use std::path::Path;

use octarium_agent_protocol::{
    AgentCatalogError, HistoryContinuation, HistoryCursorScope, HistoryOpenLimits, HistoryPage,
    HistoryPageError, HistoryPageLimits, HistoryPageSource,
};
use octarium_logging::{EventSpec, FieldKind, FieldSpec, Level, LogContext, Logger};

use super::{OlderCursor, PageError, PageLimits, SavedHistoryPages};

static NATIVE_FAILURE: EventSpec = EventSpec::new(
    "octarium::pi::history",
    Level::Info,
    "pi.history.native_failure",
    "Pi native history operation could not complete",
    &[
        FieldSpec::new(
            "stage",
            FieldKind::Label(&["open", "tail", "anchor", "older"]),
        ),
        FieldSpec::new(
            "cause",
            FieldKind::Label(&[
                "io",
                "invalid_limits",
                "invalid_header",
                "unsupported_version",
                "source_changed",
                "foreign_cursor",
                "invalid_record",
                "scan_limit",
                "anchor_not_found",
            ]),
        ),
    ],
);

pub(crate) fn open(
    path: &Path,
    expected: &octarium_domain::SessionId,
    workspace: &Path,
    limits: HistoryOpenLimits,
    logger: Option<Logger>,
) -> Result<Box<dyn HistoryPageSource>, HistoryPageError> {
    let reader =
        SavedHistoryPages::open_bounded(path, expected, workspace, limits.max_read_bytes())
            .map_err(|error| native_error(logger.as_ref(), "open", error))?;
    Ok(Box::new(Source {
        reader,
        cursors: HistoryCursorScope::new(),
        logger,
    }))
}

struct Source {
    reader: SavedHistoryPages,
    cursors: HistoryCursorScope,
    logger: Option<Logger>,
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
            .map_err(|error| {
                native_error(
                    self.logger.as_ref(),
                    if before.is_some() { "older" } else { "tail" },
                    error,
                )
            })?;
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
            .map_err(|error| native_error(self.logger.as_ref(), "anchor", error))?;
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
    }
}
fn native_error(
    logger: Option<&Logger>,
    stage: &'static str,
    error: PageError,
) -> HistoryPageError {
    if let Some(logger) = logger {
        let cause = match &error {
            PageError::Io(_) => "io",
            PageError::InvalidLimits => "invalid_limits",
            PageError::InvalidHeader => "invalid_header",
            PageError::UnsupportedVersion => "unsupported_version",
            PageError::SourceChanged => "source_changed",
            PageError::ForeignCursor => "foreign_cursor",
            PageError::InvalidRecord => "invalid_record",
            PageError::ScanLimit => "scan_limit",
            PageError::AnchorNotFound => "anchor_not_found",
        };
        logger.emit(&NATIVE_FAILURE, &LogContext::new(), |fields| {
            fields.label("stage", stage).label("cause", cause);
        });
    }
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
        PageError::ScanLimit => HistoryPageError::ScanLimit,
        PageError::AnchorNotFound => HistoryPageError::AnchorNotFound,
    }
}
