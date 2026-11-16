//! Text validation, logical-line limits and line-ending conversion.

use std::borrow::Cow;

use octarium_domain::files::LineEnding;

use super::{FileOperationError, MAX_EDITABLE_BYTES, MAX_EDITABLE_LOGICAL_LINES};

pub(super) fn validate_editable_bytes(
    bytes: &[u8],
) -> Result<(&str, usize, LineEnding), FileOperationError> {
    if bytes.contains(&0) {
        return Err(FileOperationError::Binary);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| FileOperationError::UnsupportedEncoding)?;
    let logical_lines = logical_line_count(text);
    if logical_lines > MAX_EDITABLE_LOGICAL_LINES {
        return Err(FileOperationError::TooManyLines {
            lines: logical_lines,
            limit: MAX_EDITABLE_LOGICAL_LINES,
        });
    }
    Ok((text, logical_lines, detect_line_ending(text)))
}

pub(crate) fn validate_text_for_save(text: &str) -> Result<(), FileOperationError> {
    if text.len() as u64 > MAX_EDITABLE_BYTES {
        return Err(FileOperationError::Oversized {
            size: text.len() as u64,
            limit: MAX_EDITABLE_BYTES,
        });
    }
    validate_editable_bytes(text.as_bytes()).map(|_| ())
}

pub(super) fn logical_line_count(text: &str) -> usize {
    let bytes = text.as_bytes();
    let mut lines = 1usize;
    let mut index = 0usize;
    while index < bytes.len() {
        match bytes[index] {
            b'\n' => lines += 1,
            b'\r' if bytes.get(index + 1) != Some(&b'\n') => lines += 1,
            _ => {}
        }
        index += 1;
    }
    lines
}

pub(super) fn detect_line_ending(text: &str) -> LineEnding {
    let bytes = text.as_bytes();
    let mut has_lf = false;
    let mut has_crlf = false;
    let mut has_cr = false;
    let mut index = 0usize;
    while index < bytes.len() {
        match bytes[index] {
            b'\r' if bytes.get(index + 1) == Some(&b'\n') => {
                has_crlf = true;
                index += 1;
            }
            b'\r' => has_cr = true,
            b'\n' => has_lf = true,
            _ => {}
        }
        index += 1;
    }
    match (has_lf, has_crlf, has_cr) {
        (false, false, false) => LineEnding::None,
        (true, false, false) => LineEnding::Lf,
        (false, true, false) => LineEnding::CrLf,
        (false, false, true) => LineEnding::Cr,
        _ => LineEnding::Mixed,
    }
}

/// Encodes logical newlines for a write that must keep a file's convention.
///
/// The editor buffer holds logical newlines, so a save of a CRLF or CR file
/// would otherwise silently rewrite every line ending. The caller passes the
/// convention the loaded baseline reported:
///
/// - [`LineEnding::Lf`] collapses `\r\n` and lone `\r` to `\n`;
/// - [`LineEnding::CrLf`] and [`LineEnding::Cr`] first collapse, then expand;
/// - [`LineEnding::None`] has no stored convention, so the buffer is written as it is — LF for
///   anything the user typed;
/// - [`LineEnding::Mixed`] describes a file that was already mixed, so the buffer is written as it
///   is rather than guessing one convention.
///
/// Returns a borrow when the text needs no change, so an LF buffer costs no
/// extra allocation at the write handoff.
pub fn encode_line_endings(text: &str, line_ending: LineEnding) -> Cow<'_, str> {
    match line_ending {
        LineEnding::None | LineEnding::Mixed => Cow::Borrowed(text),
        LineEnding::Lf => collapse_to_logical_newlines(text),
        LineEnding::CrLf => Cow::Owned(collapse_to_logical_newlines(text).replace('\n', "\r\n")),
        LineEnding::Cr => Cow::Owned(collapse_to_logical_newlines(text).replace('\n', "\r")),
    }
}

/// Collapses `\r\n` and lone `\r` to `\n`, borrowing text that has no `\r`.
pub(super) fn collapse_to_logical_newlines(text: &str) -> Cow<'_, str> {
    if !text.contains('\r') {
        return Cow::Borrowed(text);
    }
    Cow::Owned(text.replace("\r\n", "\n").replace('\r', "\n"))
}
