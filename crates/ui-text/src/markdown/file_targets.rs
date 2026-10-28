use std::{path::PathBuf, sync::Arc};

use gpui_kit::{App, SharedString, Window};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileTarget {
    pub original: String,
    pub path: PathBuf,
    pub line: Option<usize>,
    pub column: Option<usize>,
}

pub type FileOpenSink = Arc<dyn Fn(&FileTarget, &mut Window, &mut App) -> bool + Send + Sync>;

pub type AnchorOpenSink = Arc<dyn Fn(&str, &mut App) -> bool + Send + Sync>;

#[derive(Clone)]
pub struct FileOpenHost {
    pub label: SharedString,
    pub open: FileOpenSink,
    pub anchor: Option<AnchorOpenSink>,
    /// Background-only reader; absent hosts retain literal image source.
    pub images: Option<crate::image::ImageLoader>,
}

pub fn parse_file_target(target: &str) -> Option<FileTarget> {
    if target.is_empty() || target.starts_with('#') || target.chars().any(char::is_control) {
        return None;
    }
    let mut path = target;
    let mut line = None;
    let mut column = None;
    if let Some((head, tail)) = path.rsplit_once(':')
        && !tail.is_empty()
        && tail.bytes().all(|byte| byte.is_ascii_digit())
    {
        line = Some(tail.parse::<usize>().ok().filter(|value| *value > 0)?);
        path = head;
        if let Some((head, tail)) = path.rsplit_once(':')
            && !tail.is_empty()
            && tail.bytes().all(|byte| byte.is_ascii_digit())
        {
            column = line;
            line = Some(tail.parse::<usize>().ok().filter(|value| *value > 0)?);
            path = head;
        }
    }
    // Schemes, fragments and URL query syntax keep the explicit Copy fallback.
    if path.is_empty() || path.contains([':', '#', '?']) {
        return None;
    }
    Some(FileTarget {
        original: target.to_owned(),
        path: path.into(),
        line,
        column,
    })
}

#[cfg(test)]
mod tests;
