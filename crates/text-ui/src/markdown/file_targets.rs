use gpui_kit::{App, SharedString, Window};
use std::{path::PathBuf, sync::Arc};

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
mod tests {
    use super::parse_file_target;
    #[test]
    fn stream_file_targets_keep_original_and_positive_locations() {
        for (source, path, line, column) in [
            ("src/go.mod", "src/go.mod", None, None),
            (
                "/project/src/go.mod:1",
                "/project/src/go.mod",
                Some(1),
                None,
            ),
            ("src/my file.rs:12:3", "src/my file.rs", Some(12), Some(3)),
        ] {
            let target = parse_file_target(source).unwrap();
            assert_eq!(target.original, source);
            assert_eq!(target.path.to_str(), Some(path));
            assert_eq!((target.line, target.column), (line, column));
        }
        for source in [
            "javascript:alert(1)",
            "file:///tmp/a",
            "data:text/plain,x",
            "https://example.com",
            "#anchor",
            "a:0",
            "a:2:0",
            "a\n",
        ] {
            assert!(parse_file_target(source).is_none(), "{source}");
        }
    }
}
