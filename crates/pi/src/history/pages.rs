//! Bounded, read-only append-order pages of an existing Pi v3+ JSONL file.
//!
//! This is not hydration: a page has no authoritative leaf, settings or ancestry.
//! The open reader owns its source and opaque cursors. Any source modification
//! (including append) requires a new reader/tail; no stale pages are combined.
use std::{
    fs::{File, Metadata},
    io::{BufRead, BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

use octarium_domain::session::history::SessionEntry;
use serde_json::Value;

use super::{SessionHeaderWire, entry::decode_session_entry};
use crate::domain::SessionId;

const HEADER_LIMIT: usize = 64 * 1024;
const BLOCK: usize = 4096;
/// Anchor search reads past the newest records, which may be much larger than a
/// page, so it has its own bounds. Exceeding either bound is reported, never guessed.
const ANCHOR_LINE_BYTES: usize = 16 * 1024 * 1024;
const ANCHOR_SCAN_BYTES: usize = 64 * 1024 * 1024;

/// Limits apply before JSON decoding. Decoded allocation overhead is additional,
/// but bounded by the bounded input, not the length of the session file.
#[derive(Clone, Copy, Debug)]
pub struct PageLimits {
    pub max_entries: usize,
    pub max_bytes: usize,
    pub max_scan_bytes: usize,
}
impl Default for PageLimits {
    fn default() -> Self {
        Self {
            max_entries: 512,
            max_bytes: 512 * 1024,
            max_scan_bytes: 2 * 1024 * 1024,
        }
    }
}
impl PageLimits {
    fn validate(self) -> Result<(), PageError> {
        if self.max_entries == 0
            || self.max_entries > 512
            || self.max_bytes == 0
            || self.max_bytes > 2 * 1024 * 1024
            || self.max_scan_bytes == 0
            || self.max_scan_bytes > 4 * 1024 * 1024
        {
            return Err(PageError::InvalidLimits);
        }
        Ok(())
    }
}

#[derive(Debug)]
pub enum PageError {
    Io(std::io::Error),
    InvalidLimits,
    InvalidHeader,
    UnsupportedVersion,
    SourceChanged,
    ForeignCursor,
    InvalidRecord,
    OversizedRecord,
    ScanLimit,
    AnchorNotFound,
}
impl std::fmt::Display for PageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Io(_) => "Pi history page I/O failed",
            Self::InvalidLimits => "Pi history page limits are invalid",
            Self::InvalidHeader => "Pi history page source identity does not match",
            Self::UnsupportedVersion => "Pi history pages require version 3 or later",
            Self::SourceChanged => "Pi history page source changed; request a new tail",
            Self::ForeignCursor => "Pi history page cursor belongs to another reader",
            Self::InvalidRecord => "Pi history page contains an invalid record",
            Self::OversizedRecord => "Pi history record exceeds the page byte budget",
            Self::ScanLimit => "Pi history page exceeds the scan budget",
            Self::AnchorNotFound => "Pi history anchor is not present in the source",
        })
    }
}
impl std::error::Error for PageError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}
impl From<std::io::Error> for PageError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

/// In-process capability, not a wire token or an EventCursor. Fields are private;
/// callers cannot choose arbitrary file offsets or reuse it with another reader.
#[derive(Clone, Debug)]
pub struct OlderCursor {
    owner: std::sync::Arc<()>,
    before: u64,
}

#[derive(Debug)]
pub struct HistoryPage {
    /// Physical append order, including hidden/future native records. Parent IDs
    /// may point outside this page. Never apply as a full-history replacement.
    pub entries: Vec<SessionEntry>,
    pub next_older: Option<OlderCursor>,
    /// Original record bytes, including delimiters; not an allocation estimate.
    pub source_bytes: usize,
    /// Physical bytes read for this page, including block read-ahead.
    pub scanned_bytes: usize,
}

#[derive(PartialEq, Eq)]
struct Stamp {
    len: u64,
    modified: Option<std::time::SystemTime>,
    #[cfg(unix)]
    identity: (u64, u64, i64, i64),
}
impl Stamp {
    fn new(meta: &Metadata) -> Self {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        Self {
            len: meta.len(),
            modified: meta.modified().ok(),
            #[cfg(unix)]
            identity: (meta.dev(), meta.ino(), meta.ctime(), meta.ctime_nsec()),
        }
    }
}

pub struct SavedHistoryPages {
    file: File,
    path: PathBuf,
    stamp: Stamp,
    start: u64,
    owner: std::sync::Arc<()>,
}
impl SavedHistoryPages {
    /// Caller supplies its admitted native path and exact expected workspace;
    /// this method does not discover files, migrate history or start a runtime.
    pub fn open(path: &Path, expected: &SessionId, workspace: &Path) -> Result<Self, PageError> {
        Self::open_bounded(path, expected, workspace, HEADER_LIMIT + 1)
    }

    pub(crate) fn open_bounded(
        path: &Path,
        expected: &SessionId,
        workspace: &Path,
        max_read_bytes: usize,
    ) -> Result<Self, PageError> {
        if max_read_bytes == 0 {
            return Err(PageError::InvalidLimits);
        }
        let path = path.canonicalize()?;
        let mut options = std::fs::OpenOptions::new();
        options.read(true);
        // Reject special files without blocking if a path is replaced with a FIFO
        // between admission and open. This flag has no effect on regular files.
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.custom_flags(libc::O_NONBLOCK);
        }
        let mut file = options.open(&path)?;
        if !file.metadata()?.is_file() {
            return Err(PageError::InvalidHeader);
        }
        let stamp = Stamp::new(&file.metadata()?);
        let mut header = Vec::new();
        // Bound input before read_until: even a giant first line is bounded.
        BufReader::new((&mut file).take(max_read_bytes.min(HEADER_LIMIT + 1) as u64))
            .read_until(b'\n', &mut header)?;
        if header.len() > HEADER_LIMIT {
            return Err(PageError::InvalidHeader);
        }
        if header.last() != Some(&b'\n') && header.len() >= max_read_bytes {
            return Err(PageError::ScanLimit);
        }
        if header.last() != Some(&b'\n') {
            return Err(PageError::InvalidHeader);
        }
        let raw: Value = serde_json::from_slice(&header).map_err(|_| PageError::InvalidHeader)?;
        if !raw.is_object() {
            return Err(PageError::InvalidHeader);
        }
        let fields: SessionHeaderWire =
            serde_json::from_value(raw).map_err(|_| PageError::InvalidHeader)?;
        if fields.record_type.as_deref() != Some("session")
            || fields.id.as_deref() != Some(expected.0.as_str())
            || fields.cwd.as_deref().map(Path::new) != Some(workspace)
        {
            return Err(PageError::InvalidHeader);
        }
        if fields.version.unwrap_or(1) < 3 {
            return Err(PageError::UnsupportedVersion);
        }
        let reader = Self {
            file,
            path,
            stamp,
            start: header.len() as u64,
            owner: std::sync::Arc::new(()),
        };
        reader.check_source()?;
        Ok(reader)
    }

    /// `None` reads the tail. A continuation is exclusive and tied to this exact
    /// reader/source. Return errors rather than a successful truncated history.
    pub fn read(
        &mut self,
        before: Option<&OlderCursor>,
        limits: PageLimits,
    ) -> Result<HistoryPage, PageError> {
        limits.validate()?;
        if before.is_some_and(|cursor| !std::sync::Arc::ptr_eq(&cursor.owner, &self.owner)) {
            return Err(PageError::ForeignCursor);
        }
        self.check_source()?;
        let end = before.map_or(self.stamp.len, |cursor| cursor.before);
        let result = read_page(&mut self.file, self.start, end, limits, &self.owner);
        self.check_source()?;
        result
    }

    /// Tail page strictly older than the native record `anchor`. The boundary is
    /// located once and then read exactly like any other continuation.
    pub fn read_before_entry(
        &mut self,
        anchor: &str,
        limits: PageLimits,
    ) -> Result<HistoryPage, PageError> {
        limits.validate()?;
        self.check_source()?;
        let position = older_end(&mut self.file, self.start, self.stamp.len, anchor)?;
        let cursor = OlderCursor {
            owner: self.owner.clone(),
            before: position,
        };
        self.read(Some(&cursor), limits)
    }

    fn check_source(&self) -> Result<(), PageError> {
        let path = std::fs::metadata(&self.path).map_err(|_| PageError::SourceChanged)?;
        if Stamp::new(&self.file.metadata()?) != self.stamp || Stamp::new(&path) != self.stamp {
            return Err(PageError::SourceChanged);
        }
        Ok(())
    }
}

/// Start offset of the record whose native `id` is `anchor`, scanning backwards from
/// `end`. Returns the same boundary `read_page` would publish as its continuation.
/// Lines are matched as bytes first; only candidates are decoded.
fn older_end(
    source: &mut (impl Read + Seek),
    start: u64,
    end: u64,
    anchor: &str,
) -> Result<u64, PageError> {
    let needle = anchor.as_bytes();
    if needle.is_empty() {
        return Err(PageError::AnchorNotFound);
    }
    let mut scan = Reverse {
        source,
        start,
        position: end,
        block: Vec::new(),
        block_start: end,
        scanned: 0,
        limit: ANCHOR_SCAN_BYTES,
    };
    while scan.position > start {
        let (raw, _) = scan.line(ANCHOR_LINE_BYTES).map_err(|error| match error {
            PageError::OversizedRecord => PageError::ScanLimit,
            other => other,
        })?;
        if !raw.windows(needle.len()).any(|window| window == needle) {
            continue;
        }
        // A candidate that is not JSON is not this record. Records actually returned
        // by a page are still validated strictly by `read_page`.
        let Ok(value) = serde_json::from_slice::<Value>(&raw) else {
            continue;
        };
        if value["type"] != "session" && value["id"].as_str() == Some(anchor) {
            return Ok(scan.position);
        }
    }
    Err(PageError::AnchorNotFound)
}

fn read_page(
    source: &mut (impl Read + Seek),
    start: u64,
    end: u64,
    limits: PageLimits,
    owner: &std::sync::Arc<()>,
) -> Result<HistoryPage, PageError> {
    let mut scan = Reverse {
        source,
        start,
        position: end,
        block: Vec::new(),
        block_start: end,
        scanned: 0,
        limit: limits.max_scan_bytes,
    };
    let mut entries = Vec::new();
    let mut ids = std::collections::HashSet::new();
    let mut bytes = 0;
    while scan.position > start && entries.len() < limits.max_entries {
        let before = scan.position;
        let (raw, size) = match scan.line(limits.max_bytes) {
            Ok(line) => line,
            Err(PageError::OversizedRecord) if !entries.is_empty() => {
                scan.position = before;
                break;
            }
            Err(error) => return Err(error),
        };
        if raw.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        if size > limits.max_bytes - bytes {
            if entries.is_empty() {
                return Err(PageError::OversizedRecord);
            }
            scan.position = before;
            break;
        }
        let value: Value = serde_json::from_slice(&raw).map_err(|_| PageError::InvalidRecord)?;
        // Stable native IDs/parents are essential for deduplication; keep unknown
        // record bodies untouched. Do not infer ancestry from page membership.
        super::entry::validate_child_history_records(std::slice::from_ref(&value), None)
            .map_err(|_| PageError::InvalidRecord)?;
        if value["type"] == "session" || !ids.insert(value["id"].as_str().unwrap().to_owned()) {
            return Err(PageError::InvalidRecord);
        }
        entries.push(decode_session_entry(value));
        bytes += size;
    }
    entries.reverse();
    Ok(HistoryPage {
        entries,
        next_older: (scan.position > start).then(|| OlderCursor {
            owner: owner.clone(),
            before: scan.position,
        }),
        source_bytes: bytes,
        scanned_bytes: scan.scanned,
    })
}

struct Reverse<'a, R> {
    source: &'a mut R,
    start: u64,
    position: u64,
    block: Vec<u8>,
    block_start: u64,
    scanned: usize,
    limit: usize,
}
impl<R: Read + Seek> Reverse<'_, R> {
    fn peek(&mut self) -> Result<u8, PageError> {
        let target = self.position - 1;
        if target < self.block_start || target >= self.block_start + self.block.len() as u64 {
            let len = ((self.position - self.start).min(BLOCK as u64) as usize)
                .min(self.limit - self.scanned);
            if len == 0 {
                return Err(PageError::ScanLimit);
            }
            self.block_start = self.position - len as u64;
            self.block.resize(len, 0);
            self.source.seek(SeekFrom::Start(self.block_start))?;
            self.source.read_exact(&mut self.block)?;
            self.scanned += len;
        }
        Ok(self.block[(target - self.block_start) as usize])
    }
    fn line(&mut self, max: usize) -> Result<(Vec<u8>, usize), PageError> {
        let end = self.position;
        if self.position > self.start && self.peek()? == b'\n' {
            self.position -= 1;
        }
        let mut raw = Vec::new();
        while self.position > self.start && self.peek()? != b'\n' {
            if raw.len() == max {
                return Err(PageError::OversizedRecord);
            }
            raw.push(self.peek()?);
            self.position -= 1;
        }
        raw.reverse();
        let size = (end - self.position) as usize;
        Ok((raw, size))
    }
}

mod port;
pub(crate) use port::open as open_port;

#[cfg(test)]
mod tests;
