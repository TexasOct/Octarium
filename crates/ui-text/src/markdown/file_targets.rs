use std::{path::PathBuf, rc::Rc};

use nsh_core::element::SharedString;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileTarget {
    pub original: String,
    pub path: PathBuf,
    pub line: Option<usize>,
    pub column: Option<usize>,
}

pub type FileOpenSink = Rc<dyn Fn(&FileTarget) -> bool>;

pub type AnchorOpenSink = Rc<dyn Fn(&str) -> bool>;

#[derive(Clone)]
pub struct FileOpenHost {
    pub label: SharedString,
    pub open: FileOpenSink,
    pub anchor: Option<AnchorOpenSink>,
}

pub fn parse_file_target(target: &str) -> Option<FileTarget> {
    if target.is_empty()
        || target.len() > 12_288
        || target.starts_with(['#', '~'])
        || target.chars().any(char::is_control)
    {
        return None;
    }
    let mut path = target;
    let mut line = None;
    let mut column = None;
    if let Some((head, fragment)) = path.rsplit_once('#') {
        line = Some(positive_number(fragment.strip_prefix('L')?)?);
        path = head;
    } else if let Some((head, tail)) = path.rsplit_once(':')
        && let Some(number) = positive_number(tail)
    {
        line = Some(number);
        path = head;
        if let Some((head, tail)) = path.rsplit_once(':')
            && let Some(number) = positive_number(tail)
        {
            column = line;
            line = Some(number);
            path = head;
        }
    }
    // Schemes, other fragments and URL query syntax keep the Copy fallback.
    if path.is_empty()
        || path.len() > 4096
        || path.starts_with("//")
        || path.contains([':', '#', '?'])
    {
        return None;
    }
    Some(FileTarget {
        original: target.to_owned(),
        path: path.into(),
        line,
        column,
    })
}

fn positive_number(text: &str) -> Option<usize> {
    if text.bytes().all(|byte| byte.is_ascii_digit()) {
        text.parse::<usize>().ok().filter(|value| *value > 0)
    } else {
        None
    }
}

/// A local URI names a path on the file provider (the daemon), not an OS URL
/// to launch on the client. Reject foreign authorities and URI suffixes.
pub fn parse_file_link(target: &str) -> Option<FileTarget> {
    let Some(uri) = target.strip_prefix("file://") else {
        return parse_file_target(target);
    };
    let encoded = if uri.starts_with('/') {
        uri
    } else {
        uri.strip_prefix("localhost")?
    };
    if !encoded.starts_with('/')
        || encoded.starts_with("//")
        || encoded.len() > 12_288
        || encoded.contains(['#', '?'])
    {
        return None;
    }
    let mut bytes = encoded.bytes();
    let mut path = Vec::with_capacity(encoded.len());
    while let Some(byte) = bytes.next() {
        path.push(if byte == b'%' {
            let high = (bytes.next()? as char).to_digit(16)?;
            let low = (bytes.next()? as char).to_digit(16)?;
            (high * 16 + low) as u8
        } else {
            byte
        });
    }
    let path = String::from_utf8(path).ok()?;
    if path.len() > 4096 || path.starts_with("//") || path.chars().any(char::is_control) {
        return None;
    }
    Some(FileTarget {
        original: target.to_owned(),
        path: path.into(),
        line: None,
        column: None,
    })
}

/// Recognize a path-like token in prose or terminal output. This is deliberately
/// stricter than explicit link destinations; do not turn prose or URLs into paths.
pub fn file_token(token: &str) -> Option<std::ops::Range<usize>> {
    if token.len() > 12_288 {
        return None;
    }
    let start = token.len()
        - token
            .trim_start_matches(['(', '[', '{', '<', '\'', '"', '`'])
            .len();
    let text = token[start..].trim_end_matches([
        ')', ']', '}', '>', '\'', '"', '`', ',', '.', ';', '!', '，', '。', '；',
    ]);
    let target = parse_file_link(text)?;
    let path = target.path.to_str()?;
    // Avoid interpreting fractions and trailing-slash directories as files.
    if path.ends_with('/')
        || !path.contains('/')
        || (!target.path.is_absolute() && !path.chars().any(char::is_alphabetic))
    {
        return None;
    }
    Some(start..start + text.len())
}

#[cfg(test)]
mod tests;
