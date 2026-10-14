//! Color-independent line checkpoints, parsed only by background jobs.
use std::{ops::Range, rc::Rc, sync::Arc};

use gpui_kit::base::input::{Point, Rope, RopeExt};
use syntect::parsing::{ParseState, Scope, ScopeStack};

use super::registry::Snapshot;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ScopeRun {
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

pub(super) struct ParsedDocument {
    pub display: Arc<ScopeDocument>,
    lines: Vec<Rc<Line>>,
}

/// Safe to transfer between the parser owner thread and GPUI. Oniguruma's
/// capture-bearing ParseState remains exclusively inside ParsedDocument.
pub(super) struct ScopeDocument {
    pub syntax_revision: u64,
    pub language: String,
    pub source: Rope,
    lines: Vec<Arc<ScopedLine>>,
    pub starts: Vec<usize>,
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

fn line_range(source: &Rope, row: usize) -> Range<usize> {
    let start = source.point_to_offset(Point::new(row, 0));
    let end = if row + 1 < source.lines_len() {
        source.point_to_offset(Point::new(row + 1, 0))
    } else {
        source.len()
    };
    start..end
}

/// `current` is checked between lines; superseded buffers stop consuming parser
/// work. It is also checked by the foreground owner before publication.
pub(super) fn parse(
    source: Rope,
    language: String,
    resources: Arc<Snapshot>,
    previous: Option<Rc<ParsedDocument>>,
    current: impl Fn() -> bool,
) -> Result<Option<Rc<ParsedDocument>>, String> {
    let previous = previous.filter(|cache| {
        cache.display.syntax_revision == resources.syntax_revision
            && cache.display.language == language
    });
    let count = source.lines_len();
    let starts: Vec<_> = (0..count)
        .map(|row| line_range(&source, row).start)
        .collect();
    let mut prefix = 0;
    let mut suffix = 0;
    if let Some(old) = &previous {
        while prefix < count.min(old.lines.len())
            && source
                .slice(line_range(&source, prefix))
                .to_string()
                .as_str()
                == old.lines[prefix].scopes.source.as_ref()
        {
            prefix += 1;
        }
        while suffix < count.min(old.lines.len()).saturating_sub(prefix) {
            let row = count - suffix - 1;
            if source.slice(line_range(&source, row)).to_string().as_str()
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
        let text = source.slice(line_range(&source, row)).to_string();
        let operations = parser
            .parse_line(&text, &resources.syntaxes)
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
    Ok(Some(Rc::new(ParsedDocument { display, lines })))
}
