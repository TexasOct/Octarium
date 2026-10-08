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

#[path = "markdown/file_targets.rs"]
mod file_targets;
#[path = "markdown/html_literals.rs"]
mod html_literals;
#[path = "markdown/mapped_view.rs"]
mod mapped_view;
#[path = "markdown/references.rs"]
mod references;
#[cfg(test)]
#[path = "markdown/tests.rs"]
mod tests;
#[path = "markdown/updates.rs"]
mod updates;
pub(crate) use file_targets::{FileOpenHost, parse_file_target};
pub(crate) type FileOpenSink = file_targets::FileOpenSink;
pub(crate) type FileTarget = file_targets::FileTarget;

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
    activate_link_with_file_host(target, event, None, window, cx);
}

fn activate_link_with_file_host(
    target: &SharedString,
    event: &ClickEvent,
    host: Option<FileOpenHost>,
    window: &mut Window,
    cx: &mut App,
) {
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
    if let Some(host) = host {
        activate_target_with_file_host(target, Some(host), window, cx);
    } else {
        activate_target(target, window, cx);
    }
}

fn activate_target(target: &SharedString, window: &mut Window, cx: &mut App) {
    activate_target_with_file_host(target, None, window, cx);
}

fn activate_target_with_file_host(
    target: &SharedString,
    host: Option<FileOpenHost>,
    window: &mut Window,
    cx: &mut App,
) {
    match link_policy(target) {
        LinkPolicy::External => cx.open_url(target),
        LinkPolicy::CopyTarget => {
            let target = target.clone();
            let open = host.zip(parse_file_target(&target));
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
                        div()
                            .h_flex()
                            .justify_end()
                            .children(open.clone().map(|(host, target)| {
                                Button::new("markdown-open-file")
                                    .label(host.label.clone())
                                    .on_click(move |_, window, cx| {
                                        if (host.open)(&target, window, cx) {
                                            window.close_dialog(cx);
                                        }
                                    })
                            }))
                            .child(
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

type Definitions = std::sync::Arc<std::sync::Mutex<references::DocumentDefinitions>>;

fn definitions(source: &str) -> Definitions {
    std::sync::Arc::new(std::sync::Mutex::new(definition_sources(source)))
}

fn definition_sources(source: &str) -> references::DocumentDefinitions {
    let mut options = ::markdown::ParseOptions::gfm();
    options.constructs.math_text = true;
    options.constructs.math_flow = true;
    let mut definitions = references::DocumentDefinitions::default();
    fn collect(node: &Node, source: &str, out: &mut references::DocumentDefinitions) {
        if let Node::Definition(definition) = node {
            if let Some(position) = node.position()
                && let Some(value) = source.get(position.start.offset..position.end.offset)
            {
                out.insert(position.start.offset, value.to_owned(), definition);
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
    definitions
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
    references: html_literals::ReferenceTargets,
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
    references: &html_literals::ReferenceTargets,
    tokens: &theme::MaterialTokens,
    mono: SharedString,
    depth: usize,
    file_host: Option<FileOpenHost>,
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
                .markdown_extensions(configured_extensions_with_reference_targets(
                    None,
                    tokens,
                    mono.clone(),
                    definitions.clone(),
                    false,
                    references.clone(),
                ))
                .file_host(file_host.clone())
                .into_any_element(),
                ListChild::List(items) => div()
                    .id(("nested-list", child_index))
                    .test_support()
                    .min_w_0()
                    .w_full()
                    .child(render_list(
                        items,
                        definitions,
                        references,
                        tokens,
                        mono.clone(),
                        depth + 1,
                        file_host.clone(),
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
    let revision = definitions_revision(&definitions);
    configured_extensions_at_revision(id, tokens, mono, definitions, literal, revision)
}

fn configured_extensions_at_revision(
    id: Option<String>,
    tokens: &theme::MaterialTokens,
    mono: SharedString,
    definitions: Definitions,
    literal: bool,
    revision: u64,
) -> MarkdownExtensions {
    let reference_targets = html_literals::ReferenceTargets::from_definitions(definitions.clone());
    configured_extensions_at_revision_with_reference_targets(
        id,
        tokens,
        mono,
        definitions,
        literal,
        revision,
        reference_targets,
        None,
    )
}

fn configured_extensions_with_reference_targets(
    id: Option<String>,
    tokens: &theme::MaterialTokens,
    mono: SharedString,
    definitions: Definitions,
    literal: bool,
    references: html_literals::ReferenceTargets,
) -> MarkdownExtensions {
    let revision = definitions_revision(&definitions);
    configured_extensions_at_revision_with_reference_targets(
        id,
        tokens,
        mono,
        definitions,
        literal,
        revision,
        references,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
fn configured_extensions_at_revision_with_reference_targets(
    id: Option<String>,
    tokens: &theme::MaterialTokens,
    mono: SharedString,
    definitions: Definitions,
    literal: bool,
    revision: u64,
    references: html_literals::ReferenceTargets,
    file_host: Option<FileOpenHost>,
) -> MarkdownExtensions {
    let tokens = *tokens;
    let positions = std::sync::Mutex::new(BlockPositions::default());
    let observe = id.is_some();
    #[cfg(test)]
    let parser_id = id.clone();
    let observed_mono = mono.clone();
    let html_mono = mono.clone();
    let reference_mono = mono.clone();
    let adapted_document_id = id.clone();
    let list_host = file_host.clone();
    MarkdownExtensions::default()
        .plugin(LiteralInline)
        .block_parser(move |node, cx| {
            #[cfg(test)]
            if let Some(id) = &parser_id {
                updates::record_parse(id);
            }
            if literal {
                return literal_node("minipi-literal-block", node, cx);
            }
            let index = positions.lock().ok()?.index(node, cx);
            // HTML owns mixed blocks so its maintained multiline-code and Plain
            // range conventions remain explicit. Each block has one participant.
            if let Some(mut block) = html_literals::parse(node, cx, &references) {
                if observe && matches!(node, Node::Heading(_)) {
                    let index = index?;
                    block.observed = Some((
                        format!(
                            "{}-markdown-{index}",
                            adapted_document_id.as_deref().unwrap_or("markdown")
                        ),
                        inline_label(node),
                    ));
                }
                let source = cx.node_source(node)?.to_owned();
                return Some(
                    MarkdownNode::new(html_literals::NAME, block.clone())
                        .text(block.text.clone())
                        .markdown(source),
                );
            }
            if let Some(mut block) = references::parse(node, cx, &definitions) {
                if observe && matches!(node, Node::Heading(_)) {
                    let index = index?;
                    block.observed = Some((
                        format!(
                            "{}-markdown-{index}",
                            adapted_document_id.as_deref().unwrap_or("markdown")
                        ),
                        inline_label(node),
                    ));
                }
                let source = cx.node_source(node)?.to_owned();
                return Some(
                    MarkdownNode::new(references::NAME, block.clone())
                        .text(block.text.clone())
                        .markdown(source),
                );
            }
            let index = index?;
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
                        references: references.clone(),
                    },
                )
                .text(source.clone())
                .markdown(source),
            )
        })
        .block_renderer(html_literals::NAME, move |node, _, _| {
            html_literals::render(node, &tokens, html_mono.clone(), SelectionFormat::Source)
        })
        .block_renderer(references::NAME, move |node, _, _| {
            references::render(
                node,
                &tokens,
                reference_mono.clone(),
                SelectionFormat::Source,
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
                    &list.references,
                    &tokens,
                    mono.clone(),
                    0,
                    list_host.clone(),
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
                    .file_host(file_host.clone())
                    .into_any_element()
                })
        })
        // Keep mode in its own bit: a definition revision advance and a mode
        // toggle in the same frame must both invalidate the parser.
        .parser_revision(revision.wrapping_mul(2) | u64::from(literal))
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
    revision: u64,
    file_host: Option<FileOpenHost>,
) -> MarkdownExtensions {
    let references = html_literals::ReferenceTargets::from_definitions(definitions.clone());
    configured_extensions_at_revision_with_reference_targets(
        Some(id),
        tokens,
        mono,
        definitions,
        literal,
        revision,
        references,
        file_host,
    )
}

fn rich_text(
    view: TextView,
    tokens: &theme::MaterialTokens,
    mono: SharedString,
    definitions: Definitions,
) -> mapped_view::MappedTextView {
    styled_rich_text(view, tokens, mono.clone()).markdown_extensions(extensions(
        tokens,
        mono,
        definitions,
    ))
}

fn styled_rich_text(
    view: TextView,
    tokens: &theme::MaterialTokens,
    mono: SharedString,
) -> mapped_view::MappedTextView {
    mapped_view::MappedTextView::new(
        view.style(text_style(tokens, mono.clone()))
            .selection_format(SelectionFormat::Source)
            .selectable(true)
            .scrollable(false)
            .on_link_click(activate_link)
            .min_w_0()
            .w_full()
            .text_size(theme::typography::BODY_MEDIUM.size)
            .line_height(theme::typography::BODY_MEDIUM.line_height),
        *tokens,
        mono,
    )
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
        file_host: None,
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
    render_shared_with_file_host(id, source, tokens, mono, None)
}

pub(super) fn render_shared_with_file_host(
    id: impl Into<String>,
    source: SharedString,
    tokens: &theme::MaterialTokens,
    mono: SharedString,
    file_host: Option<FileOpenHost>,
) -> impl IntoElement {
    MarkdownView {
        id: id.into(),
        source,
        tokens: *tokens,
        mono,
        literal: false,
        file_host,
    }
}

struct DocumentState {
    updates: updates::DocumentUpdates,
    view: gpui_kit::Entity<gpui_kit::base::TextViewState>,
}

#[derive(IntoElement)]
struct MarkdownView {
    id: String,
    source: SharedString,
    tokens: theme::MaterialTokens,
    mono: SharedString,
    literal: bool,
    file_host: Option<FileOpenHost>,
}

impl RenderOnce for MarkdownView {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let source = self.source.clone();
        let state =
            window.use_keyed_state(format!("{}-document-state", self.id), cx, move |_, cx| {
                DocumentState {
                    view: cx.new(|cx| gpui_kit::base::TextViewState::markdown(&source, cx)),
                    updates: updates::DocumentUpdates::new(source),
                }
            });
        let view = state.update(cx, |state, cx| {
            let update = state.updates.update(self.source.clone());
            if update.compared {
                #[cfg(test)]
                {
                    SOURCE_COMPARISONS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    *DOCUMENT_SOURCE_COMPARISONS
                        .lock()
                        .unwrap()
                        .entry(self.id.clone())
                        .or_default() += 1;
                }
            }
            if update.changed {
                #[cfg(test)]
                DOCUMENT_STATE_REPLACEMENTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                // set_text is a full parse. push_str would omit definitions
                // outside Base's reparsed tail and lose appended references.
                state
                    .view
                    .update(cx, |view, cx| view.set_text(&self.source, cx));
            }
            #[cfg(test)]
            updates::record(&self.id, &state.updates, state.view.entity_id());
            (
                state.view.clone(),
                state.updates.definitions.clone(),
                state.updates.definition_revision,
            )
        });
        let (view, definitions, revision) = view;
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
                styled_rich_text(TextView::new(&view), &self.tokens, self.mono.clone())
                    .file_host(self.file_host.clone())
                    .markdown_extensions(observed_extensions(
                        self.id,
                        &self.tokens,
                        self.mono,
                        definitions,
                        self.literal,
                        revision,
                        self.file_host,
                    )),
            )
    }
}
