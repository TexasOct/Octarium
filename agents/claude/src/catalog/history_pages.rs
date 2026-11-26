//! Bounded, read-only pages over one pinned Claude Code transcript.
//!
//! A page is a contiguous tail window of complete source lines. The continuation
//! is the byte offset of the oldest returned line inside this opened view, so a
//! later page can never combine two different file revisions.
use std::{
    io::{Read as _, Seek as _, SeekFrom},
    path::{Path, PathBuf},
    time::SystemTime,
};

use octarium_agent_protocol::{
    AgentCatalogError, HistoryContinuation, HistoryCursorScope, HistoryOpenLimits, HistoryPage,
    HistoryPageError, HistoryPageLimits, HistoryPageSource,
};
use octarium_domain::session::history::HistoryBatch;

use crate::history;

/// Largest transcript one page source will consider at all.
const MAX_SOURCE: u64 = 512 * 1024 * 1024;
/// Default scanned-byte window when the caller supplies no byte budget.
const DEFAULT_WINDOW: u64 = 8 * 1024 * 1024;

pub(crate) fn open(
    path: &Path,
    limits: HistoryOpenLimits,
) -> Result<Box<dyn HistoryPageSource>, HistoryPageError> {
    let metadata = std::fs::metadata(path).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            HistoryPageError::Catalog(AgentCatalogError::SourceMissing {
                detail: path.display().to_string(),
            })
        } else {
            HistoryPageError::Catalog(AgentCatalogError::Io {
                detail: error.to_string(),
            })
        }
    })?;
    if !metadata.is_file() {
        return Err(HistoryPageError::Catalog(AgentCatalogError::Corrupt {
            detail: "Claude Code transcript is not a regular file".into(),
        }));
    }
    if metadata.len() > MAX_SOURCE {
        return Err(HistoryPageError::ScanLimit);
    }
    // Opening inspects metadata only; the first page still respects its own
    // byte budget instead of assuming the whole source fits `limits`.
    let _ = limits;
    let file = std::fs::File::open(path).map_err(|error| {
        HistoryPageError::Catalog(AgentCatalogError::Io {
            detail: error.to_string(),
        })
    })?;
    Ok(Box::new(PageSource {
        file,
        path: path.to_path_buf(),
        scope: HistoryCursorScope::new(),
        pinned: (metadata.len(), metadata.modified().ok()),
        len: metadata.len(),
    }))
}

struct PageSource {
    file: std::fs::File,
    path: PathBuf,
    scope: HistoryCursorScope,
    pinned: (u64, Option<SystemTime>),
    len: u64,
}

fn offset(payload: &[u8]) -> Result<u64, HistoryPageError> {
    let bytes: [u8; 8] = payload
        .try_into()
        .map_err(|_| HistoryPageError::InvalidContinuation)?;
    Ok(u64::from_le_bytes(bytes))
}

impl HistoryPageSource for PageSource {
    fn validate_view(&self) -> Result<(), HistoryPageError> {
        let metadata = std::fs::metadata(&self.path).map_err(|error| {
            HistoryPageError::Catalog(AgentCatalogError::Io {
                detail: error.to_string(),
            })
        })?;
        if metadata.len() != self.pinned.0 || metadata.modified().ok() != self.pinned.1 {
            return Err(HistoryPageError::ResetRequired);
        }
        Ok(())
    }

    fn read(
        &mut self,
        before: Option<&HistoryContinuation>,
        limits: HistoryPageLimits,
    ) -> Result<HistoryPage, HistoryPageError> {
        self.validate_view()?;
        let cursor = match before {
            Some(cursor) => offset(self.scope.resolve(cursor)?)?,
            None => self.len,
        };
        if cursor > self.len {
            return Err(HistoryPageError::InvalidContinuation);
        }
        let window = limits
            .byte_budget()
            .map(|(_, scanned)| scanned as u64)
            .unwrap_or(DEFAULT_WINDOW)
            .min(cursor);
        let start = cursor - window;
        let mut buffer = vec![0u8; window as usize];
        self.file
            .seek(SeekFrom::Start(start))
            .and_then(|_| self.file.read_exact(&mut buffer))
            .map_err(|error| {
                HistoryPageError::Catalog(AgentCatalogError::Io {
                    detail: error.to_string(),
                })
            })?;

        // Absolute start offset and bytes of every complete line in the window.
        let mut lines: Vec<(u64, &[u8])> = Vec::new();
        let mut line_start = 0usize;
        for (index, byte) in buffer.iter().enumerate() {
            if *byte == b'\n' {
                lines.push((start + line_start as u64, &buffer[line_start..index]));
                line_start = index + 1;
            }
        }
        if line_start < buffer.len() && cursor == self.len {
            // A final line without a newline is still a complete source record.
            lines.push((start + line_start as u64, &buffer[line_start..]));
        }
        if start > 0 && !lines.is_empty() {
            // The window's first line may be cut; it is never returned.
            lines.remove(0);
        }
        if lines.is_empty() {
            return Ok(HistoryPage::new(Vec::new(), None, 0, window as usize));
        }

        let returned_budget = limits.byte_budget().map(|(returned, _)| returned);
        let mut retained = Vec::new();
        let mut source_bytes = 0usize;
        for (line_offset, line) in lines.iter().rev() {
            if retained.len() >= limits.max_entries() {
                break;
            }
            let Ok(raw) = serde_json::from_slice::<serde_json::Value>(line) else {
                return Err(HistoryPageError::InvalidRecord);
            };
            let Some(entry) = history::entry(&raw) else {
                continue;
            };
            if let Some(budget) = returned_budget
                && source_bytes + line.len() > budget
            {
                if retained.is_empty() {
                    return Err(HistoryPageError::OversizedEntry);
                }
                break;
            }
            source_bytes += line.len();
            retained.push((*line_offset, entry));
        }
        retained.reverse();
        let earliest = retained
            .first()
            .map(|(line_offset, _)| *line_offset)
            .unwrap_or(lines[0].0);
        let next_older = if earliest == 0 {
            None
        } else {
            Some(
                self.scope
                    .continuation(&earliest.to_le_bytes())
                    .map_err(|_| HistoryPageError::InvalidContinuation)?,
            )
        };
        Ok(HistoryPage::new(
            retained.into_iter().map(|(_, entry)| entry).collect(),
            next_older,
            source_bytes,
            window as usize,
        ))
    }

    fn read_exact_history(
        &mut self,
        since: Option<&str>,
    ) -> Result<HistoryBatch, HistoryPageError> {
        let bytes = history::read_file(&self.path).map_err(HistoryPageError::Catalog)?;
        let batch = history::decode(&bytes, None).map_err(HistoryPageError::Catalog)?;
        let Some(since) = since else {
            return Ok(batch);
        };
        let index = batch
            .entries
            .iter()
            .position(|entry| entry.meta.id.as_deref() == Some(since))
            .ok_or(HistoryPageError::AnchorNotFound)?;
        Ok(HistoryBatch {
            entries: batch.entries[index + 1..].to_vec(),
            ..batch
        })
    }
}
