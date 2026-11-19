//! Toolkit-neutral UTF-8 source and color-independent worker-local checkpoints.
use std::{fmt, ops::Range, rc::Rc, sync::Arc};

use syntect::parsing::{ParseState, Scope, ScopeStack, SyntaxSet};

use super::registry::Snapshot;

/// Immutable UTF-8 source with LF-based byte offsets. Empty source has one
/// line; a final LF adds an empty final line. CR and all other bytes are kept.
/// Clones share both text and index. Convert toolkit storage only when submitting
/// changed source, not when requesting painted ranges or recoloring scopes.
#[derive(Clone, Debug, Eq)]
pub struct SourceText {
    text: Arc<str>,
    starts: Arc<[usize]>,
}

impl SourceText {
    pub fn as_str(&self) -> &str {
        &self.text
    }

    pub fn len(&self) -> usize {
        self.text.len()
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    fn line(&self, row: usize) -> &str {
        let start = self.starts[row];
        let end = self.starts.get(row + 1).copied().unwrap_or(self.len());
        &self.text[start..end]
    }
}

impl PartialEq for SourceText {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.text, &other.text) || self.text == other.text
    }
}

impl From<Arc<str>> for SourceText {
    fn from(text: Arc<str>) -> Self {
        let starts = std::iter::once(0)
            .chain(
                text.bytes()
                    .enumerate()
                    .filter_map(|(offset, byte)| (byte == b'\n').then_some(offset + 1)),
            )
            .collect();
        Self { text, starts }
    }
}

impl From<&str> for SourceText {
    fn from(text: &str) -> Self {
        Self::from(Arc::<str>::from(text))
    }
}

impl From<String> for SourceText {
    fn from(text: String) -> Self {
        Self::from(Arc::<str>::from(text))
    }
}

impl AsRef<str> for SourceText {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl PartialEq<&str> for SourceText {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == *other
    }
}

impl fmt::Display for SourceText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScopeRun {
    pub range: Range<usize>,
    pub scopes: Vec<Scope>,
}

struct Line {
    after_parse: ParseState,
    after_scopes: ScopeStack,
    scopes: Arc<ScopedLine>,
}

struct ScopedLine {
    source: Arc<str>,
    runs: Vec<ScopeRun>,
}

/// Worker-local checkpoints. Never transfer this value between threads; transfer
/// only `display`. Reuse requires the same accepted syntax allocation/revision.
pub struct ParsedDocument {
    pub display: Arc<ScopeDocument>,
    syntaxes: Arc<SyntaxSet>,
    lines: Vec<Rc<Line>>,
}

/// Safe to transfer between the parser owner thread and any UI. Oniguruma's
/// capture-bearing ParseState remains exclusively inside ParsedDocument.
pub struct ScopeDocument {
    pub syntax_revision: u64,
    pub language: String,
    pub source: SourceText,
    lines: Vec<Arc<ScopedLine>>,
    pub starts: Arc<[usize]>,
    pub parsed_lines: usize,
    pub reused_lines: usize,
}

impl ScopeDocument {
    /// Returns only the requested lines. Cached ranges are line-relative so
    /// unchanged suffixes survive edits that shift UTF-8 offsets or line count.
    pub fn runs(&self, range: &Range<usize>) -> Vec<ScopeRun> {
        if range.is_empty() {
            return Vec::new();
        }
        let first = self
            .starts
            .partition_point(|start| *start <= range.start)
            .saturating_sub(1);
        let mut runs = Vec::new();
        for row in first..self.lines.len() {
            let offset = self.starts[row];
            if offset >= range.end {
                break;
            }
            for run in &self.lines[row].runs {
                let start = (offset + run.range.start).max(range.start);
                let end = (offset + run.range.end).min(range.end);
                if start < end {
                    runs.push(ScopeRun {
                        range: start..end,
                        scopes: run.scopes.clone(),
                    });
                }
            }
        }
        runs
    }
}

/// `current` is checked between lines; superseded buffers stop consuming parser
/// work. It must also be checked by the foreground owner before publication.
/// Ranges are UTF-8 byte offsets in exactly `source`; LF stays in its preceding
/// line. Previous checkpoints must have been created on this same worker thread.
pub fn parse(
    source: SourceText,
    language: String,
    resources: Arc<Snapshot>,
    previous: Option<Rc<ParsedDocument>>,
    current: impl Fn() -> bool,
) -> Result<Option<Rc<ParsedDocument>>, String> {
    let previous = previous.filter(|cache| {
        cache.display.syntax_revision == resources.syntax_revision
            && Arc::ptr_eq(&cache.syntaxes, &resources.syntaxes)
            && cache.display.language == language
    });
    let count = source.starts.len();
    let starts = source.starts.clone();
    let mut prefix = 0;
    let mut suffix = 0;
    if let Some(old) = &previous {
        while prefix < count.min(old.lines.len())
            && source.line(prefix) == old.lines[prefix].scopes.source.as_ref()
        {
            prefix += 1;
        }
        while suffix < count.min(old.lines.len()).saturating_sub(prefix) {
            let row = count - suffix - 1;
            if source.line(row)
                != old.lines[old.lines.len() - suffix - 1]
                    .scopes
                    .source
                    .as_ref()
            {
                break;
            }
            suffix += 1;
        }
    }
    if !current() {
        return Ok(None);
    }
    let mut lines = previous
        .as_ref()
        .map(|old| old.lines[..prefix].to_vec())
        .unwrap_or_default();
    let (mut parser, mut scopes) = lines
        .last()
        .map(|line| (line.after_parse.clone(), line.after_scopes.clone()))
        .unwrap_or_else(|| {
            (
                ParseState::new(resources.syntax(&language)),
                ScopeStack::new(),
            )
        });
    let mut parsed_lines = 0;
    for row in prefix..count {
        if !current() {
            return Ok(None);
        }
        // At an unchanged suffix boundary, matching checkpoint state proves
        // the rest of the old parse is reusable, even after insert/delete.
        if row >= count - suffix
            && let Some(old) = &previous
        {
            let old_row = old.lines.len() - (count - row);
            let matches = if old_row == 0 {
                parser == ParseState::new(resources.syntax(&language)) && scopes.is_empty()
            } else {
                parser == old.lines[old_row - 1].after_parse
                    && scopes == old.lines[old_row - 1].after_scopes
            };
            if matches {
                lines.extend_from_slice(&old.lines[old_row..]);
                break;
            }
        }
        let text = source.line(row);
        let operations = parser
            .parse_line(text, &resources.syntaxes)
            .map_err(|e| format!("Line {}: {e}", row + 1))?;
        let mut runs = Vec::new();
        let mut offset = 0;
        for (position, operation) in operations {
            if position > text.len() || !text.is_char_boundary(position) {
                return Err(format!(
                    "Line {}: grammar emitted an invalid UTF-8 byte offset",
                    row + 1
                ));
            }
            if offset < position {
                runs.push(ScopeRun {
                    range: offset..position,
                    scopes: scopes.as_slice().to_vec(),
                });
            }
            scopes.apply(&operation).map_err(|e| e.to_string())?;
            offset = position;
        }
        if offset < text.len() {
            runs.push(ScopeRun {
                range: offset..text.len(),
                scopes: scopes.as_slice().to_vec(),
            });
        }
        lines.push(Rc::new(Line {
            after_parse: parser.clone(),
            after_scopes: scopes.clone(),
            scopes: Arc::new(ScopedLine {
                source: text.into(),
                runs,
            }),
        }));
        parsed_lines += 1;
    }
    let reused_lines = lines.len() - parsed_lines;
    let display = Arc::new(ScopeDocument {
        syntax_revision: resources.syntax_revision,
        language,
        source,
        lines: lines.iter().map(|line| line.scopes.clone()).collect(),
        starts,
        parsed_lines,
        reused_lines,
    });
    Ok(Some(Rc::new(ParsedDocument {
        display,
        syntaxes: resources.syntaxes.clone(),
        lines,
    })))
}
