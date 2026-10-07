//! Conversational Markdown over the locked Base rich-text parser and selection model.
use crate::theme;
use gpui_kit::base::{
    InlineElement, InlineRenderContext, MarkdownExtensions, MarkdownNode, MarkdownParseContext,
    MarkdownPlugin, SelectableText, SelectionFormat, TextView, TextViewStyle, markdown_ast::Node,
};
use gpui_kit::component::button::Button;
use gpui_kit::component::{IconName, StyledExt as _, WindowExt as _};
use gpui_kit::{
    App, AppContext as _, ClickEvent, ClipboardItem, HighlightStyle, InteractiveElement as _,
    IntoElement, MouseButton, Overflow, ParentElement as _, RenderOnce, SharedString,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window, div, rems,
};

#[cfg(test)]
mod tests;

#[cfg(test)]
static DOCUMENT_STATE_REPLACEMENTS: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
#[cfg(test)]
static SOURCE_COMPARISONS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
#[cfg(test)]
static BLOCK_RENDER_VISITS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
#[cfg(test)]
static DOCUMENT_SOURCE_COMPARISONS: std::sync::Mutex<std::collections::BTreeMap<String, usize>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());
#[cfg(test)]
pub(super) fn source_comparisons_for(id: &str) -> usize {
    DOCUMENT_SOURCE_COMPARISONS
        .lock()
        .unwrap()
        .get(id)
        .copied()
        .unwrap_or_default()
}
#[cfg(test)]
pub(super) fn block_render_visits() -> usize {
    BLOCK_RENDER_VISITS.load(std::sync::atomic::Ordering::Relaxed)
}
#[cfg(test)]
pub(super) fn source_comparisons() -> usize {
    SOURCE_COMPARISONS.load(std::sync::atomic::Ordering::Relaxed)
}

/// Test-only count of Markdown document-state source replacements. Stable
/// content must stay at zero after warm-up; a real source change bumps it once.
#[cfg(test)]
pub(super) fn document_state_replacements() -> usize {
    DOCUMENT_STATE_REPLACEMENTS.load(std::sync::atomic::Ordering::Relaxed)
}

/// Ordinary output is eligible for rich text only after its owner excludes
/// JSON, terminal, source code and Thinking. Incomplete inline syntax is kept
/// readable by the maintained parser.
pub(super) fn has_markdown_structure(input: &str) -> bool {
    input.contains(['`', '*', '_', '~', '[', '|', '@'])
        || input.contains("<http")
        || input.contains("<mailto:")
        || input.contains("https://")
        || input.contains("http://")
        || input.contains("www.")
        || input.lines().any(|line| {
            let line = line.trim();
            line.starts_with(['#', '>', '|'])
                || line.starts_with("- ")
                || line.starts_with("+ ")
                || (!line.is_empty() && line.chars().all(|c| c == '-' || c == '='))
                || line.split_once(['.', ')']).is_some_and(|(number, tail)| {
                    !number.is_empty()
                        && number.len() <= 9
                        && number.bytes().all(|byte| byte.is_ascii_digit())
                        && tail.starts_with(char::is_whitespace)
                })
        })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LinkPolicy {
    External,
    CopyTarget,
}

fn link_policy(target: &str) -> LinkPolicy {
    // Reject controls and whitespace before scheme matching. In particular,
    // never hand file:, javascript:, data: or custom app schemes to the OS.
    if target.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return LinkPolicy::CopyTarget;
    }
    let Some((scheme, rest)) = target.split_once(':') else {
        return LinkPolicy::CopyTarget;
    };
    let external = match scheme.to_ascii_lowercase().as_str() {
        "http" | "https" => rest
            .strip_prefix("//")
            .and_then(|rest| rest.split(['/', '?', '#']).next())
            .is_some_and(|host| !host.is_empty() && !host.contains(['\\', '@'])),
        "mailto" => !rest.is_empty() && !rest.starts_with(['/', '\\']),
        _ => false,
    };
    if external {
        LinkPolicy::External
    } else {
        LinkPolicy::CopyTarget
    }
}

fn activate_link(target: &SharedString, event: &ClickEvent, window: &mut Window, cx: &mut App) {
    let activate = match event {
        ClickEvent::Mouse(click) => {
            matches!(click.up.button, MouseButton::Left | MouseButton::Middle)
        }
        ClickEvent::Keyboard(_) => true,
        ClickEvent::Touch(click) => !click.long_press,
    };
    if !activate {
        return;
    }
    match link_policy(target) {
        LinkPolicy::External => cx.open_url(target),
        LinkPolicy::CopyTarget => {
            // There is no contained file-navigation sink in this row adapter.
            // Display the original target and require the explicit Copy action.
            let target = target.clone();
            window.open_dialog(cx, move |dialog, _, _| {
                let copy = target.clone();
                dialog
                    .title(target.clone())
                    .child(
                        div()
                            .id("markdown-link-target")
                            .test_support()
                            .aria_label(target.clone())
                            .min_w_0()
                            .w_full()
                            .child(SelectableText::new("target-selection", target.clone())),
                    )
                    .footer(
                        div().h_flex().justify_end().child(
                            Button::new("markdown-copy-target")
                                .compact()
                                .icon(IconName::Copy)
                                .tooltip(target.clone())
                                .on_click(move |_, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        copy.to_string(),
                                    ));
                                }),
                        ),
                    )
            });
        }
    }
}

fn copy_selection(_: &gpui_kit::base::input::Copy, window: &mut Window, cx: &mut App) {
    let selected = gpui_kit::base::TextSelection::selected_text(window, cx);
    if !selected.is_empty() {
        cx.write_to_clipboard(ClipboardItem::new_string(selected));
        cx.stop_propagation();
    }
}

fn text_style(tokens: &theme::MaterialTokens, mono: SharedString) -> TextViewStyle {
    let mut code = div()
        .rounded(theme::shape::ROW)
        .px(theme::spacing::SM)
        .py(theme::spacing::SM)
        .font_family(mono)
        .text_size(theme::typography::BODY_SMALL.size)
        .line_height(theme::typography::BODY_SMALL.line_height);
    let mut table = gpui_kit::StyleRefinement::default();
    table.overflow.x = Some(Overflow::Scroll);
    let mut table_head = div().bg(tokens.surface.alpha(0.0));
    TextViewStyle::default()
        .with_foreground(tokens.on_surface)
        .with_muted_foreground(tokens.on_surface_variant)
        .with_link(tokens.primary)
        .with_selection(tokens.primary.alpha(0.22))
        .with_code_background(tokens.surface_container_low)
        .with_border(tokens.outline_variant)
        .with_dark(tokens.surface.l < tokens.on_surface.l)
        .with_paragraph_gap(rems(0.5))
        .with_heading(|level| {
            gpui_kit::StyleRefinement::default().text_size(if level <= 2 {
                theme::typography::TITLE_MEDIUM.size
            } else {
                theme::typography::TITLE_SMALL.size
            })
        })
        .with_code_block(code.style().clone())
        .with_inline_code(HighlightStyle {
            background_color: Some(tokens.surface_container_low),
            ..Default::default()
        })
        .with_table(table)
        .with_table_head(table_head.style().clone())
}

/// HTML and images are source text, including their delimiters and targets.
/// The inline fallback participates in Base selection without constructing an
/// image element, loading resources, or interpreting HTML.
struct LiteralInline;
impl MarkdownPlugin for LiteralInline {
    fn name(&self) -> &str {
        "minipi-literal-inline"
    }
    fn parse(&self, node: &Node, cx: &MarkdownParseContext<'_>) -> Option<MarkdownNode> {
        matches!(
            node,
            Node::Html(_) | Node::Image(_) | Node::ImageReference(_) | Node::InlineMath(_)
        )
        .then(|| literal_node(self.name(), node, cx))
        .flatten()
    }
    fn render_inline(
        &self,
        _: &MarkdownNode,
        _: &InlineRenderContext,
        _: &mut Window,
        _: &mut App,
    ) -> Option<InlineElement> {
        None
    }
}

fn literal_node(name: &str, node: &Node, cx: &MarkdownParseContext<'_>) -> Option<MarkdownNode> {
    let source = cx.node_source(node)?.to_owned();
    Some(
        MarkdownNode::new(name.to_owned(), SharedString::from(source.clone()))
            .text(source.clone())
            .markdown(source),
    )
}

#[derive(Clone)]
struct ListItem {
    marker: String,
    label: String,
    children: Vec<ListChild>,
}
#[derive(Clone)]
enum ListChild {
    Markdown { source: String, offset: usize },
    Code { code: CodeContent, offset: usize },
    List(Vec<ListItem>),
}

#[derive(Clone)]
struct CodeContent {
    value: SharedString,
    language: Option<String>,
}

fn code_content(node: &Node) -> Option<CodeContent> {
    let Node::Code(code) = node else { return None };
    Some(CodeContent {
        value: SharedString::from(code.value.clone()),
        language: code.lang.clone(),
    })
}

fn render_code(
    id: impl Into<SharedString>,
    code: &CodeContent,
    tokens: &theme::MaterialTokens,
    mono: SharedString,
) -> gpui_kit::Div {
    let id: SharedString = id.into();
    div()
        .v_flex()
        .w_full()
        .min_w_0()
        .rounded(theme::shape::ROW)
        .px(theme::spacing::SM)
        .py(theme::spacing::SM)
        .bg(tokens.surface_container_low)
        .font_family(mono)
        .text_size(theme::typography::BODY_SMALL.size)
        .line_height(theme::typography::BODY_SMALL.line_height)
        .children(code.language.as_ref().map(|language| {
            div()
                .text_size(theme::typography::LABEL_SMALL.size)
                .text_color(tokens.on_surface_variant)
                .child(language.clone())
        }))
        .child(super::retained_text::render(
            id.to_string(),
            code.value.clone(),
        ))
}

type Definitions = std::sync::Arc<std::sync::Mutex<std::collections::BTreeMap<usize, String>>>;

fn definitions(source: &str) -> Definitions {
    let mut options = ::markdown::ParseOptions::gfm();
    options.constructs.math_text = true;
    options.constructs.math_flow = true;
    let mut definitions = std::collections::BTreeMap::new();
    fn collect(node: &Node, source: &str, out: &mut std::collections::BTreeMap<usize, String>) {
        if matches!(node, Node::Definition(_)) {
            if let Some(position) = node.position()
                && let Some(value) = source.get(position.start.offset..position.end.offset)
            {
                out.insert(position.start.offset, value.to_owned());
            }
        } else if let Some(children) = node.children() {
            for child in children {
                collect(child, source, out);
            }
        }
    }
    if let Ok(root) = ::markdown::to_mdast(source, &options) {
        collect(&root, source, &mut definitions);
    }
    std::sync::Arc::new(std::sync::Mutex::new(definitions))
}

fn definitions_revision(definitions: &Definitions) -> u64 {
    use std::hash::{Hash as _, Hasher as _};
    let mut hash = std::hash::DefaultHasher::new();
    if let Ok(definitions) = definitions.lock() {
        definitions.hash(&mut hash);
    }
    hash.finish()
}

#[derive(Clone)]
struct ListDocument {
    items: Vec<ListItem>,
    definitions: Definitions,
}

fn fragment_with_definitions(source: &str, definitions: &Definitions) -> String {
    let mut fragment = source.to_owned();
    if let Ok(definitions) = definitions.lock() {
        for definition in definitions.values() {
            fragment.push_str("\n\n");
            fragment.push_str(definition);
        }
    }
    fragment
}

fn list_items(node: &Node, cx: &MarkdownParseContext<'_>) -> Option<Vec<ListItem>> {
    let Node::List(list) = node else { return None };
    Some(
        list.children
            .iter()
            .enumerate()
            .filter_map(|(index, node)| {
                let Node::ListItem(item) = node else {
                    return None;
                };
                let marker = match item.checked {
                    Some(true) => "☑".to_owned(),
                    Some(false) => "☐".to_owned(),
                    None if list.ordered => format!("{}.", list.start.unwrap_or(1) + index as u32),
                    None => "•".to_owned(),
                };
                let children = item
                    .children
                    .iter()
                    .filter_map(|child| {
                        if matches!(child, Node::Definition(_)) {
                            None
                        } else if let Some(code) = code_content(child) {
                            Some(ListChild::Code {
                                code,
                                offset: cx.offset() + child.position()?.start.offset,
                            })
                        } else if let Some(items) = list_items(child, cx) {
                            Some(ListChild::List(items))
                        } else {
                            Some(ListChild::Markdown {
                                source: cx.node_source(child)?.to_owned(),
                                offset: cx.offset() + child.position()?.start.offset,
                            })
                        }
                    })
                    .collect();
                Some(ListItem {
                    marker,
                    label: inline_label(node),
                    children,
                })
            })
            .collect(),
    )
}

fn render_list(
    items: &[ListItem],
    definitions: &Definitions,
    tokens: &theme::MaterialTokens,
    mono: SharedString,
    depth: usize,
) -> gpui_kit::Div {
    let mut list = div().v_flex().min_w_0().w_full().gap(theme::spacing::XS);
    for (index, item) in items.iter().enumerate() {
        let mut content = div().v_flex().flex_1().min_w_0().gap(theme::spacing::XS);
        for (child_index, child) in item.children.iter().enumerate() {
            content = content.child(match child {
                ListChild::Code { code, offset } => {
                    render_code(format!("list-code-{offset}"), code, tokens, mono.clone())
                        .into_any_element()
                }
                ListChild::Markdown { source, offset } => rich_text(
                    TextView::markdown(
                        format!("list-content-{offset}"),
                        fragment_with_definitions(source, definitions),
                    ),
                    tokens,
                    mono.clone(),
                    definitions.clone(),
                )
                .into_any_element(),
                ListChild::List(items) => div()
                    .id(("nested-list", child_index))
                    .test_support()
                    .min_w_0()
                    .w_full()
                    .child(render_list(
                        items,
                        definitions,
                        tokens,
                        mono.clone(),
                        depth + 1,
                    ))
                    .into_any_element(),
            });
        }
        list = list.child(
            div()
                .id(if depth == 0 {
                    format!("session-markdown-list-item-{index}")
                } else {
                    format!("session-markdown-nested-list-item-{depth}-{index}")
                })
                .test_support()
                .aria_label(item.label.clone())
                .h_flex()
                .items_start()
                .w_full()
                .min_w_0()
                .gap(theme::spacing::SM)
                .child(
                    div()
                        .id(if depth == 0 {
                            "markdown-list-marker".to_owned()
                        } else {
                            format!("markdown-nested-list-marker-{depth}")
                        })
                        .test_support()
                        .aria_label(item.marker.clone())
                        .flex_none()
                        .text_color(tokens.on_surface_variant)
                        .child(item.marker.clone()),
                )
                .child(content),
        );
    }
    list
}

fn extensions(
    tokens: &theme::MaterialTokens,
    mono: SharedString,
    definitions: Definitions,
) -> MarkdownExtensions {
    configured_extensions(None, tokens, mono, definitions, false)
}

fn configured_extensions(
    id: Option<String>,
    tokens: &theme::MaterialTokens,
    mono: SharedString,
    definitions: Definitions,
    literal: bool,
) -> MarkdownExtensions {
    let tokens = *tokens;
    let positions = std::sync::Mutex::new(BlockPositions::default());
    let revision = definitions_revision(&definitions);
    let observe = id.is_some();
    let observed_mono = mono.clone();
    MarkdownExtensions::default()
        .plugin(LiteralInline)
        .block_parser(move |node, cx| {
            if literal {
                return literal_node("minipi-literal-block", node, cx);
            }
            let index = positions.lock().ok()?.index(node, cx)?;
            if observe && matches!(node, Node::Heading(_) | Node::Code(_)) {
                let source = cx.node_source(node)?.to_owned();
                return Some(
                    MarkdownNode::new(
                        "minipi-observed-block",
                        ObservedBlock {
                            index,
                            source: source.clone(),
                            label: inline_label(node),
                            definitions: definitions.clone(),
                            code: code_content(node),
                        },
                    )
                    .text(source.clone())
                    .markdown(source),
                );
            }
            if matches!(node, Node::Html(_) | Node::Math(_)) {
                return literal_node("minipi-literal-block", node, cx);
            }
            // Base 0.6.4 drops mdast List::start. Keep the maintained parser's
            // hierarchy and render its original ordinals at this seam.
            let items = list_items(node, cx)?;
            let source = cx.node_source(node)?.to_owned();
            Some(
                MarkdownNode::new(
                    "minipi-list",
                    ListDocument {
                        items,
                        definitions: definitions.clone(),
                    },
                )
                .text(source.clone())
                .markdown(source),
            )
        })
        .block_renderer("minipi-literal-block", |node, _, _| {
            #[cfg(test)]
            BLOCK_RENDER_VISITS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let id = format!(
                "literal-{}",
                node.source_range().map_or(0, |range| range.start)
            );
            div().min_w_0().w_full().child(super::retained_text::render(
                id,
                node.data::<SharedString>()
                    .expect("literal parser data")
                    .clone(),
            ))
        })
        .block_renderer("minipi-list", move |node, _, _| {
            #[cfg(test)]
            BLOCK_RENDER_VISITS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let list = node.data::<ListDocument>().expect("list parser data");
            div()
                .id(format!(
                    "list-{}",
                    node.source_range().map_or(0, |range| range.start)
                ))
                .min_w_0()
                .w_full()
                .child(render_list(
                    &list.items,
                    &list.definitions,
                    &tokens,
                    mono.clone(),
                    0,
                ))
        })
        .block_renderer("minipi-observed-block", move |node, _, _| {
            #[cfg(test)]
            BLOCK_RENDER_VISITS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let block = node
                .data::<ObservedBlock>()
                .expect("observed block parser data");
            div()
                .id(format!(
                    "{}-markdown-{}",
                    id.as_deref().unwrap_or("markdown"),
                    block.index
                ))
                .test_support()
                .aria_label(block.label.clone())
                .min_w_0()
                .w_full()
                .child(if let Some(code) = &block.code {
                    // Keep the leaf key explicit within its document/block scope.
                    render_code(
                        format!(
                            "{}-code-{}",
                            id.as_deref().unwrap_or("markdown"),
                            block.index
                        ),
                        code,
                        &tokens,
                        observed_mono.clone(),
                    )
                    .into_any_element()
                } else {
                    rich_text(
                        TextView::markdown(
                            "block-text",
                            fragment_with_definitions(&block.source, &block.definitions),
                        ),
                        &tokens,
                        observed_mono.clone(),
                        block.definitions.clone(),
                    )
                    .into_any_element()
                })
        })
        .parser_revision(revision ^ u64::from(literal))
}

#[derive(Default)]
struct BlockPositions {
    fragment: String,
    offset: usize,
    spans: std::collections::BTreeMap<usize, usize>,
}

impl BlockPositions {
    fn index(&mut self, node: &Node, cx: &MarkdownParseContext<'_>) -> Option<usize> {
        let position = node.position()?;
        if self.fragment != cx.source() || self.offset != cx.offset() {
            self.fragment = cx.source().to_owned();
            self.offset = cx.offset();
            // A full parse retires every prior span. An appended fragment
            // replaces the tail while keeping earlier block ordinals.
            self.spans.retain(|start, _| *start < cx.offset());
        }
        let start = cx.offset() + position.start.offset;
        self.spans.insert(start, cx.offset() + position.end.offset);
        let mut end = 0;
        let mut index = 0;
        for (&block_start, &block_end) in &self.spans {
            if block_start < end {
                continue;
            }
            if block_start == start {
                return Some(index);
            }
            index += 1;
            end = block_end;
        }
        None
    }
}

#[derive(Clone)]
struct ObservedBlock {
    index: usize,
    source: String,
    label: String,
    definitions: Definitions,
    code: Option<CodeContent>,
}

fn inline_label(node: &Node) -> String {
    match node {
        Node::Text(text) => text.value.clone(),
        Node::InlineCode(code) => code.value.clone(),
        Node::Code(code) => code.value.clone(),
        Node::Image(image) => image.alt.clone(),
        _ => node
            .children()
            .map(|children| children.iter().map(inline_label).collect())
            .unwrap_or_default(),
    }
}

fn observed_extensions(
    id: String,
    tokens: &theme::MaterialTokens,
    mono: SharedString,
    definitions: Definitions,
    literal: bool,
) -> MarkdownExtensions {
    configured_extensions(Some(id), tokens, mono, definitions, literal)
}

fn rich_text(
    view: TextView,
    tokens: &theme::MaterialTokens,
    mono: SharedString,
    definitions: Definitions,
) -> TextView {
    view.style(text_style(tokens, mono.clone()))
        .markdown_extensions(extensions(tokens, mono, definitions))
        .selection_format(SelectionFormat::Source)
        .selectable(true)
        .scrollable(false)
        .on_link_click(activate_link)
        .min_w_0()
        .w_full()
        .text_size(theme::typography::BODY_MEDIUM.size)
        .line_height(theme::typography::BODY_MEDIUM.line_height)
}

pub(super) fn render(
    id: impl Into<String>,
    text: &str,
    tokens: &theme::MaterialTokens,
    mono: SharedString,
) -> impl IntoElement {
    render_shared(id, SharedString::from(text), tokens, mono)
}

pub(super) fn render_literal(
    id: impl Into<String>,
    text: &str,
    tokens: &theme::MaterialTokens,
    mono: SharedString,
) -> impl IntoElement {
    MarkdownView {
        id: id.into(),
        source: SharedString::from(text),
        tokens: *tokens,
        mono,
        literal: true,
    }
}

/// Shared-payload entry point. The caller owns an already-prepared `SharedString`
/// so a stable body avoids an owned `String` per redraw.
pub(super) fn render_shared(
    id: impl Into<String>,
    source: SharedString,
    tokens: &theme::MaterialTokens,
    mono: SharedString,
) -> impl IntoElement {
    MarkdownView {
        id: id.into(),
        source,
        tokens: *tokens,
        mono,
        literal: false,
    }
}

struct DocumentState {
    source: SharedString,
    view: gpui_kit::Entity<gpui_kit::base::TextViewState>,
    definitions: Definitions,
}

#[derive(IntoElement)]
struct MarkdownView {
    id: String,
    source: SharedString,
    tokens: theme::MaterialTokens,
    mono: SharedString,
    literal: bool,
}

impl RenderOnce for MarkdownView {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let source = self.source.clone();
        let state =
            window.use_keyed_state(format!("{}-document-state", self.id), cx, move |_, cx| {
                DocumentState {
                    definitions: definitions(&source),
                    view: cx.new(|cx| gpui_kit::base::TextViewState::markdown(&source, cx)),
                    source,
                }
            });
        let view = state.update(cx, |state, cx| {
            // Stable content reuses the same allocation, so pointer identity
            // skips the whole-string equality scan on ordinary wheel redraws.
            let changed = if std::ptr::eq(state.source.as_ptr(), self.source.as_ptr()) {
                false
            } else {
                #[cfg(test)]
                {
                    SOURCE_COMPARISONS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    *DOCUMENT_SOURCE_COMPARISONS
                        .lock()
                        .unwrap()
                        .entry(self.id.clone())
                        .or_default() += 1;
                }
                state.source != self.source
            };
            if changed {
                #[cfg(test)]
                DOCUMENT_STATE_REPLACEMENTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                *state.definitions.lock().expect("definitions lock") = definitions(&self.source)
                    .lock()
                    .expect("new definitions lock")
                    .clone();
                state
                    .view
                    .update(cx, |view, cx| view.set_text(&self.source, cx));
            }
            state.source = self.source.clone();
            (state.view.clone(), state.definitions.clone())
        });
        let (view, definitions) = view;
        let select_view = view.clone();
        div()
            .id(self.id.clone())
            .test_support()
            .aria_label(self.source)
            .v_flex()
            .min_w_0()
            .w_full()
            .text_color(self.tokens.on_surface)
            // Base's TextView Copy handler trims payload whitespace. Capture
            // it before that handler so source bytes survive Copy unchanged.
            .capture_action(copy_selection)
            .capture_action(move |_: &gpui_kit::base::input::SelectAll, window, cx| {
                gpui_kit::base::TextSelection::clear(window, cx);
                let focus = select_view.read(cx).focus_handle().clone();
                focus.focus(window, cx);
                select_view.update(cx, |view, cx| view.select_all(cx));
                cx.stop_propagation();
            })
            .child(
                rich_text(
                    TextView::new(&view),
                    &self.tokens,
                    self.mono.clone(),
                    definitions.clone(),
                )
                .markdown_extensions(observed_extensions(
                    self.id,
                    &self.tokens,
                    self.mono,
                    definitions,
                    self.literal,
                )),
            )
    }
}
