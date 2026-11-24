//! Exact UTF-16 slash token bounds in one unchanged native snapshot.
use super::super::protocol::EditorSnapshot;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Query {
    pub(super) start: usize,
    end: usize,
    pub(super) prefix: String,
}

fn byte_at(text: &str, utf16: usize) -> Option<usize> {
    let mut units = 0;
    for (byte, scalar) in text.char_indices() {
        if units == utf16 {
            return Some(byte);
        }
        units += scalar.len_utf16();
    }
    (units == utf16).then_some(text.len())
}

impl Query {
    pub(super) fn capture(snapshot: &EditorSnapshot) -> Option<Self> {
        if !snapshot.editable || !snapshot.selection.collapsed() {
            return None;
        }
        let end = byte_at(&snapshot.text, snapshot.selection.head)?;
        let before = &snapshot.text[..end];
        let start = before.rfind(char::is_whitespace).map_or(0, |at| {
            at + before[at..].chars().next().expect("whitespace").len_utf8()
        });
        let prefix = before[start..].strip_prefix('/')?;
        if prefix.contains('/') || prefix.contains('@') {
            return None;
        }
        // A token's suffix is not implicitly selected by a collapsed caret.
        if snapshot.text[end..]
            .chars()
            .next()
            .is_some_and(|c| !c.is_whitespace())
        {
            return None;
        }
        Some(Self {
            start,
            end,
            prefix: prefix.to_owned(),
        })
    }

    pub(super) fn insert(
        &self,
        snapshot: &EditorSnapshot,
        command: &str,
    ) -> Option<(String, usize)> {
        if Self::capture(snapshot).as_ref() != Some(self) {
            return None;
        }
        let replacement = format!("/{command} ");
        let mut text = snapshot.text[..self.start].to_owned();
        text.push_str(&replacement);
        let caret = text.encode_utf16().count();
        text.push_str(&snapshot.text[self.end..]);
        Some((text, caret))
    }
}
