//! Native rich-document preparation. The parser remains NSH's, with only the
//! application's source-preserving literal/reference compensation intercepted.
use std::{collections::HashMap, sync::Arc};

use nsh_base::text_view::{
    Block, Document, Inline, MarkdownOptions, MarkdownPlugin, MarkdownPlugins, ParseContext,
    Parser, TextViewCodeAction, TextViewElement, TextViewLinkPressEvent, TextViewLinks, text_view,
};
use nsh_core::{
    element::{open_url, set_clipboard},
    prelude::*,
};

use super::{Definitions, FileOpenHost, Node, SourceContext, html_literals, references};

#[derive(Clone)]
enum MappedBlock {
    Literal(html_literals::LiteralBlock),
    Reference(references::flow::ReferenceBlock),
}
impl MappedBlock {
    fn native_block(&self) -> Block {
        match self {
            Self::Literal(b) => b.native_block(),
            Self::Reference(b) => b.native_block(),
        }
    }
    fn source_range(&self, range: std::ops::Range<usize>) -> Option<std::ops::Range<usize>> {
        match self {
            Self::Literal(b) => b.source_range(range),
            Self::Reference(b) => b.source_range(range),
        }
    }
}

#[derive(Clone)]
struct MappedEntry {
    range: std::ops::Range<usize>,
    node: Node,
    block: MappedBlock,
    alert: Option<(Node, MappedBlock)>,
}

/// Byte boundaries in NSH's normalized input, pointing into immutable source.
/// CRLF collapses to one LF; all other UTF-8 bytes retain their relative width.
struct SourceOffsets {
    original: Vec<usize>,
}
impl SourceOffsets {
    fn normalize(source: &str) -> (String, Self) {
        let mut normalized = String::with_capacity(source.len());
        let mut original = vec![0];
        let mut chars = source.char_indices().peekable();
        while let Some((offset, ch)) = chars.next() {
            if ch == '\r' {
                let end = if chars.peek().is_some_and(|(_, next)| *next == '\n') {
                    chars.next().unwrap().0 + 1
                } else {
                    offset + 1
                };
                normalized.push('\n');
                original.push(end);
            } else {
                normalized.push(ch);
                original.extend((1..=ch.len_utf8()).map(|bytes| offset + bytes));
            }
        }
        (normalized, Self { original })
    }
    fn range(&self, range: std::ops::Range<usize>) -> Option<std::ops::Range<usize>> {
        Some(*self.original.get(range.start)?..*self.original.get(range.end)?)
    }
}

/// Mirror only the pinned NSH alert rewrite. Keep its exact offered AST for the
/// guard, and a second AST whose first Text range excludes the removed marker.
/// The latter is a source projection, never a selected-text identity search.
fn alert_paragraph(node: &Node, source: &str) -> Option<(Node, Node)> {
    let Node::Paragraph(paragraph) = node else {
        return None;
    };
    let Node::Text(text) = paragraph.children.first()? else {
        return None;
    };
    let rest = text.value.strip_prefix("[!")?;
    let end = rest.find(']')?;
    if !matches!(
        rest[..end].to_ascii_uppercase().as_str(),
        "NOTE" | "TIP" | "IMPORTANT" | "WARNING" | "CAUTION"
    ) {
        return None;
    }
    let rest = rest[end + 1..].trim_start_matches([' ', '\t']);
    let mut offered = paragraph.clone();
    let mut projected = paragraph.clone();
    if rest.is_empty() {
        let removed = match paragraph.children.get(1) {
            None => 1,
            Some(Node::Break(_)) => 2,
            Some(_) => return None,
        };
        offered.children.drain(..removed);
        projected.children.drain(..removed);
    } else {
        let rest = rest.strip_prefix('\n')?;
        if let Some(Node::Text(first)) = offered.children.first_mut() {
            first.value = rest.to_owned();
        }
        if let Some(Node::Text(first)) = projected.children.first_mut() {
            first.value = rest.to_owned();
            let position = first.position.as_mut()?;
            // Use the parser Text's decoded-byte map, not a search for its
            // remaining value: escapes/entities and container prefixes need
            // not have the same width as the removed semantic marker line.
            let pieces = references::mapped_text(
                source,
                position.start.offset..position.end.offset,
                &text.value,
            )?;
            let removed = text.value.len() - rest.len();
            let mut consumed = 0;
            let mut start = position.end.offset;
            for (value, range) in pieces {
                if consumed == removed {
                    start = range.start;
                    break;
                }
                consumed += value.len();
            }
            if consumed != removed {
                return None;
            }
            position.start.offset = start;
            position.start.line += 1;
            position.start.column = 1;
        }
    }
    if offered.children.is_empty() {
        return None;
    }
    Some((Node::Paragraph(offered), Node::Paragraph(projected)))
}

#[derive(Clone)]
struct SourceSemantics {
    /// Native parser offsets address its normalized input. Build this index
    /// once, never normalize or scan source prefixes during block rendering.
    indexed: Arc<HashMap<(usize, usize), MappedEntry>>,
}
impl MarkdownPlugin for SourceSemantics {
    fn configure(&self, options: &mut ::markdown::ParseOptions) {
        // Recognize math for literal fallback, without NSH's TeX source rewrite.
        options.constructs.math_text = true;
        options.constructs.math_flow = true;
    }

    fn name(&self) -> &str {
        "octarium-source-semantics"
    }
    fn block(&self, node: &Node, cx: &mut ParseContext<'_>) -> Option<Block> {
        let position = node.position()?;
        if let Some(entry) = self
            .indexed
            .get(&(position.start.offset, position.end.offset))
        {
            // Only an exact pinned-parser rewrite may replace a changed AST.
            // In particular, never reinstate an alert's removed marker.
            if &entry.node == node {
                return Some(entry.block.native_block());
            }
            if let Some((offered, block)) = &entry.alert
                && offered == node
            {
                return Some(block.native_block());
            }
        }
        // Flow HTML remains literal, never interpreted as active UI.
        if matches!(node, Node::Html(_) | Node::Math(_)) {
            return Some(Block::paragraph(vec![Inline::text(cx.node_source(node)?)]));
        }
        None
    }
    fn inline(&self, node: &Node, cx: &mut ParseContext<'_>) -> Option<Inline> {
        matches!(
            node,
            Node::Html(_) | Node::Image(_) | Node::ImageReference(_) | Node::InlineMath(_)
        )
        .then(|| cx.node_source(node).map(Inline::text))
        .flatten()
    }
}

/// Exact source plus NSH's rich blocks and the original compensation byte maps.
/// Mounts share preparation, not selection state. Native Copy is visible text;
/// use TextDocument::copy_source for the original immutable payload.
#[derive(Clone)]
pub struct PreparedMarkdown {
    source: SharedString,
    document: Document,
    mapped: Arc<Vec<MappedEntry>>,
    offsets: Arc<SourceOffsets>,
}
impl PreparedMarkdown {
    pub fn source(&self) -> &SharedString {
        &self.source
    }
    pub fn document(&self) -> &Document {
        &self.document
    }
    /// Map a UTF-8 display range in an HTML/reference-compensated block back to
    /// the document's original source. Native selection does not provide these
    /// coordinates, so callers must not infer them by matching selected text.
    pub fn mapped_source_range(
        &self,
        block_start: usize,
        selected: std::ops::Range<usize>,
    ) -> Option<std::ops::Range<usize>> {
        let entry = self
            .mapped
            .iter()
            .find(|entry| self.offsets.original.get(entry.range.start) == Some(&block_start))?;
        // Alert entries expose exactly the marker-free projection rendered by
        // NSH, but all returned bytes still address the immutable source.
        let block = entry
            .alert
            .as_ref()
            .map_or(&entry.block, |(_, block)| block);
        let range = block.source_range(selected)?;
        self.offsets
            .range(entry.range.start + range.start..entry.range.start + range.end)
    }
    pub fn render(&self, key: &str, file_host: Option<FileOpenHost>) -> TextViewElement {
        text_view()
            .key(key.to_owned())
            .document(Some(self.document.clone()))
            .selectable(true)
            .links(TextViewLinks::Report)
            .code_block_actions(vec![
                TextViewCodeAction::new("copy").with_label("Copy code"),
            ])
            .on_link_press(move |event: &TextViewLinkPressEvent| {
                activate_target(&event.url, file_host.as_ref())
            })
    }
}

pub fn prepare(source: SharedString) -> PreparedMarkdown {
    let parser_source = source.to_string();
    prepare_input(source, parser_source, None)
}

/// Context contributes only typed definitions, never visible prose or Copy
/// bytes. The retained source and exported source ranges address the fragment.
pub fn prepare_fragment(
    source: SharedString,
    context: &super::DocumentUpdates,
) -> PreparedMarkdown {
    prepare_input(
        source.clone(),
        context.fragment_with_definitions(&source),
        Some(context.definitions.clone()),
    )
}

fn prepare_input(
    source: SharedString,
    parser_source: String,
    definitions: Option<Definitions>,
) -> PreparedMarkdown {
    // Parse exactly NSH's normalized input; retain original fragment boundaries
    // separately so appended definitions cannot become source-copy coordinates.
    let (normalized, _) = SourceOffsets::normalize(&parser_source);
    let (_, offsets) = SourceOffsets::normalize(&source);
    let definitions = definitions.unwrap_or_else(|| super::definitions(&normalized));
    let mut mapped = Vec::new();
    fn project(node: &Node, source: &str, definitions: &Definitions) -> Option<MappedBlock> {
        let context = SourceContext::new(source);
        let targets = html_literals::ReferenceTargets::from_definitions(definitions.clone());
        html_literals::parse(node, &context, &targets)
            .map(MappedBlock::Literal)
            .or_else(|| references::parse(node, &context, definitions).map(MappedBlock::Reference))
    }
    fn collect(
        node: &Node,
        source: &str,
        definitions: &Definitions,
        mapped: &mut Vec<MappedEntry>,
        alert_first: bool,
    ) {
        let alert = alert_first
            .then(|| alert_paragraph(node, source))
            .flatten()
            .and_then(|(offered, projected)| {
                Some((offered, project(&projected, source, definitions)?))
            });
        if let Some(block) = project(node, source, definitions) {
            if let Some(p) = node.position() {
                mapped.push(MappedEntry {
                    range: p.start.offset..p.end.offset,
                    node: node.clone(),
                    block,
                    alert,
                });
            }
        } else if let Some(children) = node.children() {
            for (index, child) in children.iter().enumerate() {
                collect(
                    child,
                    source,
                    definitions,
                    mapped,
                    matches!(node, Node::Blockquote(_)) && index == 0,
                );
            }
        }
    }
    let mut options = ::markdown::ParseOptions::gfm();
    options.constructs.math_text = true;
    options.constructs.math_flow = true;
    if let Ok(root) = ::markdown::to_mdast(&normalized, &options) {
        collect(&root, &normalized, &definitions, &mut mapped, false);
    }
    let semantics = SourceSemantics {
        indexed: Arc::new(
            mapped
                .iter()
                .cloned()
                .map(|entry| ((entry.range.start, entry.range.end), entry))
                .collect(),
        ),
    };
    let plugins = MarkdownPlugins::new().with(semantics.clone());
    let document = Parser::new()
        .options(MarkdownOptions {
            // Preserve malformed source; do not synthesize closing delimiters.
            streaming: false,
            math: false,
            html: false,
            ..MarkdownOptions::default()
        })
        .plugins(&plugins)
        .markdown(&parser_source);
    PreparedMarkdown {
        source,
        document,
        mapped: Arc::new(mapped),
        offsets: Arc::new(offsets),
    }
}

pub fn render(key: impl Into<String>, source: &str, host: Option<FileOpenHost>) -> AnyElement {
    render_shared(key, source.to_owned().into(), host)
}
pub fn render_shared(
    key: impl Into<String>,
    source: SharedString,
    host: Option<FileOpenHost>,
) -> AnyElement {
    crate::TextDocument::new(key, source).render_markdown(host)
}

/// Route only approved external schemes. Native report mode prevents a second
/// default open; local targets remain subject to the caller's authorization.
pub(crate) fn activate_target(target: &str, host: Option<&FileOpenHost>) {
    if let Some(fragment) = target.strip_prefix('#')
        && let Some(anchor) = host.and_then(|host| host.anchor.as_ref())
        && anchor(fragment)
    {
        return;
    }
    match super::link_policy(target) {
        super::LinkPolicy::External => {
            drop(open_url(target.to_owned()));
        }
        super::LinkPolicy::CopyTarget => {
            if let Some(host) = host
                && let Some(file) = super::parse_file_target(target)
                && (host.open)(&file)
            {
                return;
            }
            set_clipboard(target.to_owned());
        }
    }
}
