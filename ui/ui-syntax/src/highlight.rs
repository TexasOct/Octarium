//! Theme projection of accepted scopes. [`parsing::ScopeDocument`] stays
//! color-independent: this module resolves one requested byte range against the
//! accepted theme, so an appearance change repaints the same document and never
//! reaches the parser.
//!
//! [`parsing::ScopeDocument`]: super::parsing::ScopeDocument
use std::ops::Range;

use syntect::highlighting::{FontStyle, Highlighter, Style};

use super::{parsing::ScopeDocument, registry::Snapshot};

/// Opaque sRGB color, as a theme state carries it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

/// How one accepted scope run is painted. A run without a font attribute keeps
/// the surface's own weight and slant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextStyle {
    pub color: Rgba,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HighlightSpan {
    pub range: Range<usize>,
    pub style: TextStyle,
}

/// One contiguous paint for exactly the requested range. `diagnostic` reports a
/// selected theme ID that the accepted resources do not contain; the projection
/// then uses the built-in light/dark default, exactly like retained editors.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Highlight {
    pub spans: Vec<HighlightSpan>,
    pub diagnostic: Option<String>,
}

/// Paints exactly `range` of `document` from `snapshot`'s accepted themes. No
/// parser checkpoint is read, so this is the theme-only path: call it again with
/// another selection instead of resubmitting the source.
pub fn project(
    document: &ScopeDocument,
    snapshot: &Snapshot,
    dark: bool,
    selected: Option<&str>,
    range: &Range<usize>,
) -> Highlight {
    let (theme, diagnostic) = snapshot.theme(dark, selected);
    let highlighter = Highlighter::new(&theme);
    // Resolve each distinct scope stack once per projection: a grammar emits the
    // same stack on many runs of a line.
    let mut resolved: Vec<(Vec<_>, TextStyle)> = Vec::new();
    let mut spans = Vec::new();
    for run in document.runs(range) {
        let style = match resolved.iter().find(|(scopes, _)| *scopes == run.scopes) {
            Some((_, style)) => *style,
            None => {
                let style = text_style(highlighter.style_for_stack(&run.scopes));
                resolved.push((run.scopes.clone(), style));
                style
            }
        };
        spans.push(HighlightSpan {
            range: run.range,
            style,
        });
    }
    Highlight { spans, diagnostic }
}

fn text_style(style: Style) -> TextStyle {
    let color = style.foreground;
    TextStyle {
        color: Rgba {
            r: color.r,
            g: color.g,
            b: color.b,
            a: color.a,
        },
        bold: style.font_style.contains(FontStyle::BOLD),
        italic: style.font_style.contains(FontStyle::ITALIC),
        underline: style.font_style.contains(FontStyle::UNDERLINE),
    }
}
