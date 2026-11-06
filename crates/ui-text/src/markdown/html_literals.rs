//! Source-mapped inline HTML fallback for affected Markdown blocks only.
//!
//! mdast retains HTML delimiters before Base groups formatting tags. This
//! adapter projects those blocks through public StyledText and TextSelection
//! APIs. The original document and each leaf's source positions stay intact.
use std::{
    cell::Cell,
    ops::Range,
    rc::Rc,
    sync::{Arc, OnceLock},
};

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

use crate::theme;

#[cfg(test)]
#[path = "html_literals/tests.rs"]
mod tests;

pub(super) const NAME: &str = "octarium-html-literals";

type ReferenceLookup = dyn Fn(&str) -> Option<SharedString> + Send + Sync;

/// The document owner supplies one Definition store and current typed targets.
/// Canonical inline labels use that store; this provider does not parse
/// definition lines.
#[derive(Clone)]
pub(super) struct ReferenceTargets {
    lookup: Arc<ReferenceLookup>,
    definitions: Option<super::Definitions>,
}

impl ReferenceTargets {
    pub(super) fn new(
        lookup: impl Fn(&str) -> Option<SharedString> + Send + Sync + 'static,
    ) -> Self {
        Self {
            lookup: Arc::new(lookup),
            definitions: None,
        }
    }

    pub(super) fn from_definitions(definitions: super::Definitions) -> Self {
        let targets = definitions.clone();
        Self {
            lookup: Arc::new(move |identifier| {
                targets
                    .lock()
                    .ok()?
                    .target(identifier)
                    .map(|target| target.url.clone())
            }),
            definitions: Some(definitions),
        }
    }

    fn target(&self, link: &Link) -> Option<SharedString> {
        match link {
            Link::Direct(target) => Some(target.clone()),
            Link::Reference(identifier) => (self.lookup)(identifier),
            Link::Canonical(label, identifier) => {
                let document = self.definitions.as_ref()?.lock().ok()?;
                document
                    .target_label(label)
                    .or_else(|| identifier.as_deref().and_then(|id| document.target(id)))
                    .map(|target| target.url.clone())
            }
        }
    }
}

impl Default for ReferenceTargets {
    fn default() -> Self {
        static EMPTY: OnceLock<ReferenceTargets> = OnceLock::new();
        EMPTY.get_or_init(|| Self::new(|_| None)).clone()
    }
}

#[derive(Clone, PartialEq, Eq)]
enum Link {
    Direct(SharedString),
    Reference(String),
    Canonical(String, Option<String>),
}

#[derive(Clone, Default, PartialEq, Eq)]
struct Marks {
    strong: bool,
    emphasis: bool,
    strike: bool,
    code: bool,
    link: Option<Link>,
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
pub(super) struct LiteralBlock {
    source: SharedString,
    pub(super) text: SharedString,
    pieces: Vec<SourcePiece>,
    syntax: Vec<SourcePiece>,
    runs: Vec<Run>,
    heading: Option<u8>,
    pub(super) observed: Option<(String, String)>,
    references: ReferenceTargets,
}

impl LiteralBlock {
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
    references: Vec<super::references::ResolvedReference>,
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
            marks.link = Some(Link::Canonical(
                reference.lookup.clone(),
                reference.identifier.clone(),
            ));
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
        for (text, source) in super::references::mapped_text(self.source, range, value)? {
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
                let expected = text.value.replace("\r\n", " ").replace(['\r', '\n'], " ");
                if !self.references.iter().any(|reference| {
                    reference.source.start < range.end && range.start < reference.source.end
                }) && self.text[start..] != expected
                {
                    return None;
                }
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
                if interior != code.value && interior.starts_with(' ') && interior.ends_with(' ') {
                    content.start += 1;
                    content.end -= 1;
                }
                // The maintained value omits container prefixes on continued
                // lines. Map each semantic line to its original suffix rather
                // than render those prefixes or reinterpret code delimiters.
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
                    self.literal(offset + prefix..offset + raw.len(), &marks)?;
                    offset += raw.len();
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
                    Node::Link(link) => marks.link = Some(Link::Direct(link.url.clone().into())),
                    Node::LinkReference(link) => {
                        marks.link = Some(Link::Reference(link.identifier.clone()));
                    }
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

fn contains_html(node: &Node) -> bool {
    matches!(node, Node::Html(_))
        || matches!(node, Node::Text(text) if incomplete_tag(&text.value))
        || node
            .children()
            .is_some_and(|children| children.iter().any(contains_html))
}

fn incomplete_tag(text: &str) -> bool {
    let Some((_, tail)) = text.rsplit_once('<') else {
        return false;
    };
    if tail.contains('>') {
        return false;
    }
    let tail = tail.strip_prefix('/').unwrap_or(tail);
    let name = tail.split_ascii_whitespace().next().unwrap_or_default();
    [
        "b", "strong", "i", "em", "u", "s", "del", "strike", "a", "code", "br", "span",
    ]
    .iter()
    .any(|tag| tag.starts_with(name) || (*tag == name && tail.len() > name.len()))
}

pub(super) fn parse(
    node: &Node,
    cx: &MarkdownParseContext<'_>,
    references: &ReferenceTargets,
) -> Option<LiteralBlock> {
    let heading = match node {
        Node::Paragraph(_) => None,
        Node::Heading(heading) => Some(heading.depth),
        _ => return None,
    };
    if !contains_html(node) {
        return None;
    }
    let resolved = if let Some(definitions) = &references.definitions {
        super::references::resolved_references(node, cx.source(), &*definitions.lock().ok()?)?
    } else {
        Vec::new()
    };
    let source: SharedString = cx.node_source(node)?.to_owned().into();
    let mut projection = Projection {
        source: cx.source(),
        origin: node.position()?.start.offset,
        text: String::new(),
        pieces: Vec::new(),
        syntax: Vec::new(),
        runs: Vec::new(),
        references: resolved,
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
    Some(LiteralBlock {
        source,
        text: projection.text.into(),
        pieces: projection.pieces,
        syntax: projection.syntax,
        runs: projection.runs,
        heading,
        observed: None,
        references: references.clone(),
    })
}

struct SelectionState {
    block: LiteralBlock,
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
    fn new(
        block: LiteralBlock,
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
                // A replaced source retires this participant's lease. An old
                // frame may still hold its handle until the frame sweep.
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
                        .and_then(|range| block.text.get(range).map(str::to_owned))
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

pub(super) fn render(
    node: &MarkdownNode,
    tokens: &theme::MaterialTokens,
    mono: SharedString,
    format: SelectionFormat,
    typography: theme::TypeToken,
) -> impl IntoElement + use<> {
    render_with_file_host(node, tokens, mono, format, typography, None)
}

pub(super) fn render_with_file_host(
    node: &MarkdownNode,
    tokens: &theme::MaterialTokens,
    mono: SharedString,
    format: SelectionFormat,
    typography: theme::TypeToken,
    file_host: Option<super::FileOpenHost>,
) -> impl IntoElement + use<> {
    #[cfg(test)]
    super::BLOCK_RENDER_VISITS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    Flow {
        id: format!(
            "html-literals-{}",
            node.source_range().map_or(0, |range| range.start)
        ),
        block: node
            .data::<LiteralBlock>()
            .expect("HTML literal parser data")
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
    block: LiteralBlock,
    tokens: theme::MaterialTokens,
    typography: theme::TypeToken,
    mono: SharedString,
    format: SelectionFormat,
    file_host: Option<super::FileOpenHost>,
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
                    color: run
                        .marks
                        .link
                        .as_ref()
                        .and_then(|link| self.block.references.target(link))
                        .map(|_| self.tokens.primary),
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
            .track_focus(&focus)
            .key_context("TextView")
            .capture_action(super::copy_selection);
        if let Some((_, label)) = observed {
            scope = scope.aria_label(label.clone());
        }
        if let Some(depth) = self.block.heading {
            let heading = super::heading_typography(self.typography, depth);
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
        scope.child(MappedText {
            styled,
            state,
            block: self.block,
            color: self.tokens.primary.alpha(0.22),
            file_host: self.file_host,
        })
    }
}

struct MappedText {
    styled: StyledText,
    state: Entity<SelectionState>,
    block: LiteralBlock,
    color: gpui_kit::Hsla,
    file_host: Option<super::FileOpenHost>,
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
        Some("mapped-html-text".into())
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
        super::text_layout::record(super::text_layout::TextRoot {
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
        tests::record(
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
                    .map(|link| (run.display.clone(), link))
            })
            .collect();
        let link_layout = layout.clone();
        let link_hitbox = hitbox.clone();
        let references = self.block.references.clone();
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
            if let Some((_, link)) = links
                .iter()
                .find(|(range, _)| range.contains(&index) && range.contains(&end))
                && let Some(target) = references.target(link)
            {
                super::activate_target_with_file_host(&target, file_host.clone(), window, cx);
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
