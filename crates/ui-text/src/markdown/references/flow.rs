//! Reference blocks reuse the transferred public StyledText/TextSelection flow.
//! Layout uses the enclosing block width; each glyph maps to original bytes.
use std::{cell::Cell, ops::Range, rc::Rc};

use gpui_kit::{
    App, Bounds, Context, Element, ElementId, Entity, FocusHandle, FontStyle, FontWeight,
    GlobalElementId, HighlightStyle, Hitbox, HitboxBehavior, InspectorElementId,
    InteractiveElement as _, IntoElement, LayoutId, MouseButton, MouseDownEvent, MouseUpEvent,
    ParentElement as _, Pixels, Point, RenderOnce, SharedString, StatefulInteractiveElement as _,
    StrikethroughStyle, Styled as _, StyledText, TestSupportExt as _, TextLayout, Window,
    base::{
        MarkdownNode, MarkdownParseContext, SelectionFormat, TextSelectionHandle,
        TextSelectionRegistration, TextSelectionRun, markdown_ast::Node,
    },
    div, fill, px, rems,
};

use super::{Definitions, DocumentDefinitions};
use crate::theme;

pub(in super::super) const NAME: &str = "octarium-reference-block";

#[derive(Clone, Default, PartialEq, Eq)]
struct Marks {
    strong: bool,
    emphasis: bool,
    strike: bool,
    code: bool,
    link: Option<SharedString>,
}

#[derive(Clone)]
struct Run {
    display: Range<usize>,
    marks: Marks,
}

#[derive(Clone, Debug)]
struct SourcePiece {
    display: Range<usize>,
    source: Range<usize>,
}

#[derive(Clone)]
pub(in super::super) struct ReferenceBlock {
    source: SharedString,
    pub(in super::super) text: SharedString,
    pieces: Vec<SourcePiece>,
    syntax: Vec<SourcePiece>,
    runs: Vec<Run>,
    heading: Option<u8>,
    pub(in super::super) observed: Option<(String, String)>,
}

impl ReferenceBlock {
    #[cfg(test)]
    pub(super) fn label_ranges(&self, label: &str) -> Vec<Range<usize>> {
        let mut ranges = self
            .syntax
            .iter()
            .filter(|syntax| {
                self.text.get(syntax.display.clone()) == Some(label)
                    && self.runs.iter().any(|run| {
                        run.marks.link.is_some()
                            && syntax.display.start <= run.display.start
                            && run.display.end <= syntax.display.end
                    })
            })
            .map(|syntax| syntax.display.clone())
            .collect::<Vec<_>>();
        ranges.sort_by_key(|range| (range.start, range.end));
        ranges.dedup();
        ranges
    }

    fn source_range(&self, selected: Range<usize>) -> Option<Range<usize>> {
        if selected == (0..self.text.len()) {
            return Some(0..self.source.len());
        }
        let mut covered = self.pieces.iter().filter(|piece| {
            piece.display.start < selected.end && selected.start < piece.display.end
        });
        let first = covered.next()?;
        let mut range = first.source.clone();
        for piece in covered {
            range.end = piece.source.end;
        }
        // Include original delimiters when their whole rendered construct is
        // selected, while a partial word still addresses its exact occurrence.
        for syntax in &self.syntax {
            if selected.start <= syntax.display.start && syntax.display.end <= selected.end {
                range.start = range.start.min(syntax.source.start);
                range.end = range.end.max(syntax.source.end);
            }
        }
        Some(range)
    }
}

struct Projection<'a> {
    source: &'a str,
    origin: usize,
    text: String,
    pieces: Vec<SourcePiece>,
    syntax: Vec<SourcePiece>,
    runs: Vec<Run>,
    references: Vec<ResolvedReference>,
}

impl Projection<'_> {
    fn append(&mut self, text: &str, source: Range<usize>, marks: &Marks) {
        if self.references.iter().any(|reference| {
            reference.source.start <= source.start
                && source.end <= reference.source.end
                && !(reference.label.start <= source.start && source.end <= reference.label.end)
        }) {
            return;
        }
        let mut marks = marks.clone();
        if let Some(reference) = self.references.iter().find(|reference| {
            reference.label.start <= source.start && source.end <= reference.label.end
        }) {
            marks.link = Some(reference.target.clone());
        }
        let marks = &marks;
        let start = self.text.len();
        self.text.push_str(text);
        let display = start..self.text.len();
        self.pieces.push(SourcePiece {
            display: display.clone(),
            source: source.start - self.origin..source.end - self.origin,
        });
        if let Some(run) = self.runs.last_mut()
            && run.marks == *marks
        {
            run.display.end = display.end;
        } else {
            self.runs.push(Run {
                display,
                marks: marks.clone(),
            });
        }
    }

    fn literal(&mut self, range: Range<usize>, marks: &Marks) -> Option<()> {
        let raw = self.source.get(range.clone())?;
        for (offset, ch) in raw.char_indices() {
            self.append(
                &ch.to_string(),
                range.start + offset..range.start + offset + ch.len_utf8(),
                marks,
            );
        }
        Some(())
    }

    fn decoded(&mut self, range: Range<usize>, value: &str, marks: &Marks) -> Option<()> {
        for (text, source) in mapped_text(self.source, range, value)? {
            self.append(&text, source, marks);
        }
        Some(())
    }

    fn node(&mut self, node: &Node, inherited: &Marks) -> Option<()> {
        let position = node.position()?;
        let range = position.start.offset..position.end.offset;
        let start = self.text.len();
        let mut marks = inherited.clone();
        let delimited = match node {
            Node::Text(text) => {
                self.decoded(range.clone(), &text.value, &marks)?;
                false
            }
            Node::Html(_) | Node::Image(_) | Node::ImageReference(_) | Node::InlineMath(_) => {
                self.literal(range.clone(), &marks)?;
                false
            }
            Node::Break(_) => {
                self.append("\n", range.clone(), &marks);
                false
            }
            Node::InlineCode(code) => {
                marks.code = true;
                let raw = self.source.get(range.clone())?;
                let fence = raw.bytes().take_while(|byte| *byte == b'`').count();
                let mut content = range.start + fence..range.end - fence;
                let interior = self.source.get(content.clone())?;
                let expected = code.value.replace("\r\n", " ").replace(['\r', '\n'], " ");
                let normalized = interior.replace("\r\n", " ").replace(['\r', '\n'], " ");
                if normalized != expected
                    && normalized.starts_with(' ')
                    && normalized.ends_with(' ')
                {
                    content.start += if interior.starts_with("\r\n") { 2 } else { 1 };
                    content.end -= if interior.ends_with("\r\n") { 2 } else { 1 };
                }
                // Continued code lines omit quote/list prefixes in the
                // maintained value. Keep their original suffix positions.
                let raw_lines: Vec<_> = self
                    .source
                    .get(content.clone())?
                    .split_inclusive('\n')
                    .collect();
                let value_lines: Vec<_> = code.value.split_inclusive('\n').collect();
                if raw_lines.len() != value_lines.len() {
                    return None;
                }
                let mut offset = content.start;
                for (index, (raw, value)) in raw_lines.iter().zip(value_lines).enumerate() {
                    let prefix = raw.len().checked_sub(value.len())?;
                    if !raw.ends_with(value) || (index == 0 && prefix != 0) {
                        return None;
                    }
                    let end = offset + raw.len();
                    let mut semantic = offset + prefix;
                    while semantic < end {
                        let tail = self.source.get(semantic..end)?;
                        let (value, bytes) = if tail.starts_with("\r\n") {
                            (" ".to_owned(), 2)
                        } else if tail.starts_with(['\r', '\n']) {
                            (" ".to_owned(), 1)
                        } else {
                            let ch = tail.chars().next()?;
                            (ch.to_string(), ch.len_utf8())
                        };
                        self.append(&value, semantic..semantic + bytes, &marks);
                        semantic += bytes;
                    }
                    offset = end;
                }
                if self.text[start..] != expected {
                    return None;
                }
                true
            }
            Node::Strong(_)
            | Node::Emphasis(_)
            | Node::Delete(_)
            | Node::Link(_)
            | Node::LinkReference(_) => {
                match node {
                    Node::Strong(_) => marks.strong = true,
                    Node::Emphasis(_) => marks.emphasis = true,
                    Node::Delete(_) => marks.strike = true,
                    Node::Link(link) => marks.link = Some(link.url.clone().into()),
                    Node::LinkReference(_) => {}
                    _ => unreachable!(),
                }
                for child in node.children()? {
                    self.node(child, &marks)?;
                }
                true
            }
            // Leave unsupported constructs on the maintained renderer rather
            // than guessing a display or source mapping for them.
            _ => return None,
        };
        if delimited && self.text.len() > start {
            self.syntax.push(SourcePiece {
                display: start..self.text.len(),
                source: range.start - self.origin..range.end - self.origin,
            });
        }
        Some(())
    }
}

fn entity(source: &str) -> Option<(String, usize)> {
    let tail = source.strip_prefix('&')?;
    let end = tail.bytes().take(32).position(|byte| byte == b';')?;
    let name = tail.get(..end)?;
    let value = if let Some(number) = name.strip_prefix('#') {
        let (number, radix) = number
            .strip_prefix(['x', 'X'])
            .map_or((number, 10), |n| (n, 16));
        let limit = if radix == 16 { 6 } else { 7 };
        if number.is_empty() || number.len() > limit || u32::from_str_radix(number, radix).is_err()
        {
            return None;
        }
        ::markdown::decode_numeric(number, radix)
    } else {
        ::markdown::decode_named(name, true)?
    };
    Some((value, end + 2))
}

/// Map the maintained Text value to decoded original leaf bytes. Continued
/// container lines use their matching semantic suffix, without interpreting
/// quote/list syntax or changing the document source.
pub(in super::super) fn mapped_text(
    source: &str,
    range: Range<usize>,
    value: &str,
) -> Option<Vec<(String, Range<usize>)>> {
    let expected = value.replace("\r\n", " ").replace(['\r', '\n'], " ");
    let mut result = Vec::new();
    let mut consumed = 0;
    let mut offset = range.start;
    for (line_index, raw) in source.get(range)?.split_inclusive('\n').enumerate() {
        let end = offset + raw.len();
        let mut pieces = Vec::new();
        while offset < end {
            let tail = source.get(offset..end)?;
            let (text, bytes) = if tail.starts_with("\r\n") {
                (" ".to_owned(), 2)
            } else if tail.starts_with(['\r', '\n']) {
                (" ".to_owned(), 1)
            } else if tail.starts_with('\\')
                && tail
                    .chars()
                    .nth(1)
                    .is_some_and(|ch| ch.is_ascii_punctuation())
            {
                (tail.chars().nth(1)?.to_string(), 2)
            } else if let Some((text, bytes)) = entity(tail) {
                (text.replace("\r\n", " ").replace(['\r', '\n'], " "), bytes)
            } else {
                let ch = tail.chars().next()?;
                (ch.to_string(), ch.len_utf8())
            };
            pieces.push((text, offset..offset + bytes));
            offset += bytes;
        }
        let decoded: String = pieces.iter().map(|(text, _)| text.as_str()).collect();
        let remaining = expected.get(consumed..)?;
        let mut skipped = 0;
        let mut matched = None;
        for index in 0..=pieces.len() {
            if index > 0 {
                if line_index == 0 {
                    break;
                }
                skipped += pieces[index - 1].0.len();
            }
            let suffix = decoded.get(skipped..)?;
            if remaining.starts_with(suffix) {
                consumed += suffix.len();
                matched = Some(index);
                break;
            }
        }
        result.extend(pieces.into_iter().skip(matched?));
    }
    (consumed == expected.len()).then_some(result)
}

#[derive(Clone)]
pub(in super::super) struct ResolvedReference {
    pub(in super::super) source: Range<usize>,
    pub(in super::super) label: Range<usize>,
    pub(in super::super) lookup: String,
    pub(in super::super) identifier: Option<String>,
    target: SharedString,
}

fn escaped(source: &str, offset: usize) -> bool {
    source[..offset]
        .bytes()
        .rev()
        .take_while(|byte| *byte == b'\\')
        .count()
        % 2
        != 0
}

fn bracket_pairs(
    source: &str,
    start: usize,
    end: usize,
    excluded: &[Range<usize>],
) -> std::collections::BTreeMap<usize, usize> {
    let mut opens = Vec::new();
    let mut pairs = std::collections::BTreeMap::new();
    let mut escaped_next = false;
    // Build once for this inline span. An unclosed candidate must not cause
    // another whole-suffix scan for every later opening bracket.
    for (offset, ch) in source[start..end].char_indices() {
        let offset = start + offset;
        let is_escaped = escaped_next;
        escaped_next = ch == '\\' && !is_escaped;
        if is_escaped || excluded.iter().any(|range| range.contains(&offset)) {
            continue;
        }
        match ch {
            '[' => opens.push(offset),
            ']' => {
                if let Some(open) = opens.pop() {
                    pairs.insert(open, offset);
                }
            }
            _ => {}
        }
    }
    pairs
}

fn decoded_label(raw: &str) -> String {
    let mut text = String::new();
    let mut offset = 0;
    while offset < raw.len() {
        let tail = &raw[offset..];
        if tail.starts_with('\\')
            && tail
                .chars()
                .nth(1)
                .is_some_and(|ch| ch.is_ascii_punctuation())
        {
            text.push(tail.chars().nth(1).unwrap());
            offset += 2;
        } else if let Some((value, bytes)) = entity(tail) {
            text.push_str(&value);
            offset += bytes;
        } else {
            let ch = tail.chars().next().unwrap();
            text.push(ch);
            offset += ch.len_utf8();
        }
    }
    text
}

fn emitted_identifiers<'a>(
    node: &'a Node,
    out: &mut std::collections::BTreeMap<usize, (&'a str, usize)>,
) {
    if let Node::LinkReference(reference) = node
        && let Some(position) = node.position()
    {
        out.insert(
            position.start.offset,
            (&reference.identifier, position.end.offset),
        );
    }
    if let Some(children) = node.children() {
        for child in children {
            emitted_identifiers(child, out);
        }
    }
}

fn link_spans(node: &Node, out: &mut Vec<Range<usize>>) {
    if matches!(node, Node::Link(_) | Node::LinkReference(_))
        && let Some(position) = node.position()
    {
        out.push(position.start.offset..position.end.offset);
    }
    if let Some(children) = node.children() {
        for child in children {
            link_spans(child, out);
        }
    }
}

fn exclusions(node: &Node, out: &mut Vec<Range<usize>>) {
    if matches!(
        node,
        Node::InlineCode(_)
            | Node::Html(_)
            | Node::Image(_)
            | Node::ImageReference(_)
            | Node::InlineMath(_)
            | Node::Link(_)
    ) {
        if let Some(position) = node.position() {
            out.push(position.start.offset..position.end.offset);
        }
    } else if let Some(children) = node.children() {
        for child in children {
            exclusions(child, out);
        }
    }
}

/// Scan only inline reference delimiters inside this maintained paragraph.
/// Targets and first-definition precedence come from typed Definition data.
pub(in super::super) fn resolved_references(
    node: &Node,
    source: &str,
    definitions: &DocumentDefinitions,
) -> Option<Vec<ResolvedReference>> {
    let position = node.position()?;
    let end = position.end.offset;
    let mut excluded = Vec::new();
    exclusions(node, &mut excluded);
    let mut emitted = std::collections::BTreeMap::new();
    emitted_identifiers(node, &mut emitted);
    let mut links = Vec::new();
    link_spans(node, &mut links);
    let label_pairs = bracket_pairs(source, position.start.offset, end, &excluded);
    let lookup_pairs = bracket_pairs(source, position.start.offset, end, &[]);
    let mut references = Vec::new();
    let mut offset = position.start.offset;
    while offset < end {
        let ch = source.get(offset..end)?.chars().next()?;
        if ch != '['
            || escaped(source, offset)
            || excluded.iter().any(|range| range.contains(&offset))
            || (offset > 0 && source.as_bytes()[offset - 1] == b'!' && !escaped(source, offset - 1))
        {
            offset += ch.len_utf8();
            continue;
        }
        let emitted_reference = emitted.get(&offset);
        let boundary = emitted_reference.map_or(end, |(_, end)| *end);
        let Some(close) = label_pairs
            .get(&offset)
            .copied()
            .filter(|close| *close < boundary)
        else {
            offset += 1;
            continue;
        };
        // The maintained parser only permits the deepest link. A missing-node
        // fallback cannot wrap a link that it already emitted.
        if emitted_reference.is_none()
            && links
                .iter()
                .any(|range| offset < range.start && range.end <= close)
        {
            // Keep visiting the rejected label: it can contain an emitted
            // reference whose target still needs application compensation.
            offset += 1;
            continue;
        }
        let label = offset + 1..close;
        let mut reference_end = close + 1;
        let lookup = if source.as_bytes().get(reference_end) == Some(&b'[') {
            let Some(second_close) = lookup_pairs
                .get(&reference_end)
                .copied()
                .filter(|close| *close < boundary)
            else {
                offset += 1;
                continue;
            };
            let explicit = reference_end + 1..second_close;
            reference_end = second_close + 1;
            if explicit.is_empty() {
                label.clone()
            } else {
                explicit
            }
        } else if source.as_bytes().get(reference_end) == Some(&b'(') {
            offset += 1;
            continue;
        } else {
            label.clone()
        };
        let raw = source.get(lookup)?;
        if raw.chars().take(1000).count() > 999 || raw.is_empty() || raw.contains(['[', ']']) {
            offset += 1;
            continue;
        }
        if let Some(target) = definitions
            .target_label(&decoded_label(raw))
            .or_else(|| emitted_reference.and_then(|(id, _)| definitions.target(id)))
        {
            references.push(ResolvedReference {
                source: offset..emitted_reference.map_or(reference_end, |(_, end)| *end),
                label,
                lookup: decoded_label(raw),
                identifier: emitted_reference.map(|(id, _)| (*id).to_owned()),
                target: target.url.clone(),
            });
            offset = reference_end;
        } else {
            offset += 1;
        }
    }
    Some(references)
}

pub(in super::super) fn parse(
    node: &Node,
    cx: &MarkdownParseContext<'_>,
    definitions: &Definitions,
) -> Option<ReferenceBlock> {
    let heading = match node {
        Node::Paragraph(_) => None,
        Node::Heading(heading) => Some(heading.depth),
        _ => return None,
    };
    let references = resolved_references(node, cx.source(), &*definitions.lock().ok()?)?;
    if references.is_empty() {
        return None;
    }
    let source: SharedString = cx.node_source(node)?.to_owned().into();
    let mut projection = Projection {
        source: cx.source(),
        origin: node.position()?.start.offset,
        text: String::new(),
        pieces: Vec::new(),
        syntax: Vec::new(),
        runs: Vec::new(),
        references,
    };
    for child in node.children()? {
        projection.node(child, &Marks::default())?;
    }
    for reference in &projection.references {
        let mut covered = projection.pieces.iter().filter(|piece| {
            reference.label.start <= piece.source.start + projection.origin
                && piece.source.end + projection.origin <= reference.label.end
        });
        if let Some(first) = covered.next() {
            let end = covered
                .next_back()
                .map_or(first.display.end, |piece| piece.display.end);
            projection.syntax.push(SourcePiece {
                display: first.display.start..end,
                source: reference.source.start - projection.origin
                    ..reference.source.end - projection.origin,
            });
        }
    }
    Some(ReferenceBlock {
        source,
        text: projection.text.into(),
        pieces: projection.pieces,
        syntax: projection.syntax,
        runs: projection.runs,
        heading,
        observed: None,
    })
}

pub(super) struct SelectionState {
    block: ReferenceBlock,
    format: SelectionFormat,
    handle: TextSelectionHandle,
    focus: FocusHandle,
    geometry: Option<(TextLayout, Bounds<Pixels>)>,
    link_down: Rc<Cell<Option<LinkPress>>>,
}

#[derive(Clone, Copy)]
struct LinkPress {
    position: Point<Pixels>,
    button: MouseButton,
    index: usize,
}

impl SelectionState {
    #[cfg(test)]
    pub(super) fn lease(&self) -> (TextSelectionHandle, FocusHandle) {
        (self.handle.clone(), self.focus.clone())
    }

    fn new(
        block: ReferenceBlock,
        format: SelectionFormat,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        let handle = Self::new_handle(&block.source, &focus, window, cx);
        Self {
            block,
            format,
            handle,
            focus,
            geometry: None,
            link_down: Rc::default(),
        }
    }

    fn new_handle(
        source: &str,
        focus: &FocusHandle,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> TextSelectionHandle {
        let handle = TextSelectionHandle::new(source.to_owned(), cx);
        let participant = handle.entity_id();
        let participant_focus = focus.clone();
        handle.focus_with(move |window, cx| participant_focus.focus(window, cx), cx);
        handle.refresh_window_on_change(window, cx).detach();
        let owner = cx.entity().downgrade();
        handle.copy_with(
            move |cx| {
                let Some(owner) = owner.upgrade() else {
                    return String::new();
                };
                let (block, handle, geometry, format) = owner.read_with(cx, |state, _| {
                    (
                        state.block.clone(),
                        state.handle.clone(),
                        state.geometry.clone(),
                        state.format,
                    )
                });
                if handle.entity_id() != participant {
                    return String::new();
                }
                if handle.has_local_selection(cx) {
                    return if format == SelectionFormat::Plain {
                        block.text.to_string()
                    } else {
                        block.source.to_string()
                    };
                }
                let Some((layout, bounds)) = geometry else {
                    return String::new();
                };
                let selected = handle.update_runs(
                    &[TextSelectionRun::new(block.text.clone(), layout, bounds)],
                    cx,
                );
                let selected = selected.ranges().first().cloned().flatten();
                if format == SelectionFormat::Plain {
                    selected
                        .and_then(|range| block.text.get(range).map(|text| format!("{text}\n")))
                        .unwrap_or_default()
                } else {
                    selected
                        .and_then(|range| block.source_range(range))
                        .and_then(|range| block.source.get(range).map(str::to_owned))
                        .unwrap_or_default()
                }
            },
            cx,
        );
        handle
    }
}

pub(in super::super) fn render(
    node: &MarkdownNode,
    tokens: &theme::MaterialTokens,
    mono: SharedString,
    format: SelectionFormat,
    typography: theme::TypeToken,
) -> impl IntoElement + use<> {
    render_with_file_host(node, tokens, mono, format, typography, None)
}

pub(in super::super) fn render_with_file_host(
    node: &MarkdownNode,
    tokens: &theme::MaterialTokens,
    mono: SharedString,
    format: SelectionFormat,
    typography: theme::TypeToken,
    file_host: Option<super::super::FileOpenHost>,
) -> impl IntoElement + use<> {
    #[cfg(test)]
    super::super::BLOCK_RENDER_VISITS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    Flow {
        id: format!(
            "reference-flow-{}",
            node.source_range().map_or(0, |range| range.start)
        ),
        block: node
            .data::<ReferenceBlock>()
            .expect("reference block parser data")
            .clone(),
        tokens: *tokens,
        typography,
        mono,
        format,
        file_host,
    }
}

#[derive(IntoElement)]
struct Flow {
    id: String,
    block: ReferenceBlock,
    tokens: theme::MaterialTokens,
    typography: theme::TypeToken,
    mono: SharedString,
    format: SelectionFormat,
    file_host: Option<super::super::FileOpenHost>,
}

impl RenderOnce for Flow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let block = self.block.clone();
        let state = window.use_keyed_state(format!("{}-selection", self.id), cx, |window, cx| {
            SelectionState::new(block, self.format, window, cx)
        });
        let focus = state.update(cx, |state, cx| {
            if state.block.source != self.block.source {
                state.geometry = None;
                state.link_down.set(None);
                state.handle =
                    SelectionState::new_handle(&self.block.source, &state.focus, window, cx);
            }
            state.block = self.block.clone();
            state.format = self.format;
            state.focus.clone()
        });
        let highlights = self.block.runs.iter().map(|run| {
            (
                run.display.clone(),
                HighlightStyle {
                    color: run.marks.link.as_ref().map(|_| self.tokens.primary),
                    underline: run.marks.link.as_ref().map(|_| gpui_kit::UnderlineStyle {
                        thickness: px(1.),
                        ..Default::default()
                    }),
                    font_weight: run.marks.strong.then_some(FontWeight::BOLD),
                    font_style: run.marks.emphasis.then_some(FontStyle::Italic),
                    strikethrough: run.marks.strike.then_some(StrikethroughStyle {
                        thickness: px(1.),
                        color: None,
                    }),
                    background_color: run.marks.code.then_some(self.tokens.surface_container_low),
                    ..Default::default()
                },
            )
        });
        let families = self
            .block
            .runs
            .iter()
            .filter(|run| run.marks.code)
            .map(|run| (run.display.clone(), self.mono.clone()));
        let styled = StyledText::new(self.block.text.clone())
            .with_highlights(highlights)
            .with_font_family_overrides(families);
        let observed = self.block.observed.as_ref();
        // Observed headings keep their established block selector. The parent
        // document's id remains in the current element scope.
        let mut scope = div()
            .id(observed.map_or_else(|| self.id.clone(), |(id, _)| id.clone()))
            .test_support()
            .min_w_0()
            .w_full()
            .flex()
            .flex_col()
            .items_start()
            .track_focus(&focus)
            .key_context("TextView")
            .capture_action(super::super::copy_selection);
        if let Some((_, label)) = observed {
            scope = scope.aria_label(label.clone());
        }
        if let Some(depth) = self.block.heading {
            let heading = super::super::heading_typography(self.typography, depth);
            let weight = match depth {
                1 => FontWeight::BOLD,
                2..=5 => FontWeight::SEMIBOLD,
                _ => FontWeight::MEDIUM,
            };
            scope = scope
                .font_weight(weight)
                .pb(rems(0.3))
                .text_size(heading.size)
                .line_height(heading.line_height);
        }
        scope.child(
            div()
                .id("reference-link")
                .test_support()
                .min_w_0()
                .max_w_full()
                .child(MappedText {
                    styled,
                    state,
                    block: self.block,
                    color: self.tokens.primary.alpha(0.22),
                    file_host: self.file_host,
                }),
        )
    }
}

struct MappedText {
    styled: StyledText,
    state: Entity<SelectionState>,
    block: ReferenceBlock,
    color: gpui_kit::Hsla,
    file_host: Option<super::super::FileOpenHost>,
}

impl IntoElement for MappedText {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for MappedText {
    type RequestLayoutState = ();
    type PrepaintState = Hitbox;
    fn id(&self) -> Option<ElementId> {
        Some("mapped-reference-text".into())
    }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }
    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        self.styled.request_layout(id, inspector, window, cx)
    }
    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Hitbox {
        self.styled
            .prepaint(id, inspector, bounds, &mut (), window, cx);
        #[cfg(test)]
        super::super::text_layout::record(super::super::text_layout::TextRoot {
            content_width: bounds.size.width,
            rem_size: window.rem_size(),
            text_style: window.text_style(),
        });
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        let layout = self.styled.layout().clone();
        let handle = self.state.update(cx, |state, _| {
            state.geometry = Some((layout, bounds));
            state.handle.clone()
        });
        handle.register(
            TextSelectionRegistration::new(hitbox.clone(), bounds)
                .with_text_bounds(vec![bounds])
                .with_rendered_element(&handle, window, cx),
            window,
            cx,
        );
        hitbox
    }
    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        hitbox: &mut Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        let (handle, down) = self.state.read_with(cx, |state, _| {
            (state.handle.clone(), state.link_down.clone())
        });
        let layout = self.styled.layout().clone();
        let selected = handle.update_runs(
            &[TextSelectionRun::new(
                self.block.text.clone(),
                layout.clone(),
                bounds,
            )],
            cx,
        );
        // Opaque inline-code backgrounds belong below selection, glyphs above.
        // StyledText::paint combines both passes and would hide selected code.
        layout
            .paint_background(window, cx)
            .expect("prepainted Markdown background");
        for range in selected.ranges().iter().flatten() {
            paint_selection(&layout, range.clone(), self.color, window);
        }
        layout
            .paint_foreground(window, cx)
            .expect("prepainted Markdown foreground");
        #[cfg(test)]
        super::tests::record(
            self.state.clone(),
            self.block.clone(),
            layout.clone(),
            bounds,
        );
        let links: Vec<_> = self
            .block
            .runs
            .iter()
            .filter_map(|run| {
                run.marks
                    .link
                    .clone()
                    .map(|target| (run.display.clone(), target))
            })
            .collect();
        let link_layout = layout.clone();
        let link_hitbox = hitbox.clone();
        let link_down = down.clone();
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, _| {
            if phase.bubble()
                && link_hitbox.is_hovered(window)
                && matches!(event.button, MouseButton::Left | MouseButton::Middle)
                && let Ok(index) = link_layout.index_for_position(event.position)
            {
                link_down.set(Some(LinkPress {
                    position: event.position,
                    button: event.button,
                    index,
                }));
            }
        });
        let link_hitbox = hitbox.clone();
        let file_host = self.file_host.clone();
        window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
            if !phase.bubble() {
                return;
            }
            let Some(LinkPress {
                position,
                button,
                index,
            }) = down.take()
            else {
                return;
            };
            if button != event.button
                || !link_hitbox.is_hovered(window)
                || (position.x - event.position.x).abs() > px(3.)
                || (position.y - event.position.y).abs() > px(3.)
            {
                return;
            }
            let Ok(end) = layout.index_for_position(event.position) else {
                return;
            };
            if let Some((_, target)) = links
                .iter()
                .find(|(range, _)| range.contains(&index) && range.contains(&end))
            {
                super::super::activate_target_with_file_host(target, file_host.clone(), window, cx);
            }
        });
    }
}

fn paint_selection(
    layout: &TextLayout,
    selected: Range<usize>,
    color: gpui_kit::Hsla,
    window: &mut Window,
) {
    let (Some(start), Some(end)) = (
        layout.position_for_index(selected.start),
        layout.position_for_index(selected.end),
    ) else {
        return;
    };
    let line_height = layout.line_height();
    let mut top = start.y;
    while top <= end.y {
        let left = if top == start.y {
            start.x
        } else {
            layout.bounds().left()
        };
        let right = if top == end.y {
            end.x
        } else {
            layout.bounds().right()
        };
        if right > left {
            window.paint_quad(fill(
                Bounds::from_corners(Point::new(left, top), Point::new(right, top + line_height)),
                color,
            ));
        }
        if line_height <= Pixels::ZERO {
            break;
        }
        top += line_height;
    }
}
