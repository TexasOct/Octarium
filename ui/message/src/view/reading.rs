//! Per-document Modern parts, rather than a global NSH theme override. The
//! original ui-text document, source keys, safe links and selection stay intact.
use nsh_base::text_view::{Block, CustomNode, Document, PartStyle, TextViewStyles};
use nsh_core::{element::StyleRefinement, prelude::*};
use octarium_ui_text::markdown::FileOpenHost;
use octarium_ui_theme::style::{
    self, ColorRole, ModernStyled, dimension, space, typography, weight,
};

fn part(style: StyleRefinement) -> Option<PartStyle> {
    Some(nsh_core::element::Style::from(style).into())
}

pub(super) fn modern_styles() -> TextViewStyles {
    let base = StyleRefinement::default;
    TextViewStyles {
        root: part(
            base()
                .w_full()
                .min_w(px(0.0))
                .modern_type(typography::BODY)
                .text_color(style::color(ColorRole::Body))
                .gap(px(space::MD)),
        ),
        heading: part(
            base()
                .font_weight(weight::STRONG)
                .text_color(style::color(ColorRole::Text)),
        ),
        heading1: part(
            base()
                .modern_type(typography::READING_H1)
                .letter_spacing(px(typography::READING_H1_TRACKING))
                .mb(px(dimension::READING_H1_AFTER)),
        ),
        heading2: part(
            base()
                .modern_type(typography::READING_H2)
                .letter_spacing(px(typography::READING_H2_TRACKING))
                .mb(px(dimension::READING_H2_AFTER)),
        ),
        heading3: part(
            base()
                .modern_type(typography::READING_H3)
                .mb(px(dimension::READING_H3_AFTER)),
        ),
        strong: part(
            base()
                .font_weight(weight::STRONG)
                .text_color(style::color(ColorRole::Text)),
        ),
        code: part(
            base()
                .modern_type(typography::CODE)
                .bg(style::color(ColorRole::Inset))
                .rounded(px(style::shape::CODE)),
        ),
        link: part(
            base()
                .text_color(style::color(ColorRole::Accent))
                .underline(),
        ),
        blockquote: part(
            base()
                .border_l(px(space::XXS))
                .border_l_color(style::color(ColorRole::Accent))
                .pl(px(space::LG))
                .text_color(style::color(ColorRole::Muted)),
        ),
        code_block: part(
            base()
                .w_full()
                .min_w(px(0.0))
                .bg(style::color(ColorRole::Inset))
                .rounded(px(style::shape::CODE))
                .border(px(dimension::BORDER))
                .border_color(style::color(ColorRole::SoftBorder)),
        ),
        code_block_scroll: part(base().w_full().min_w(px(0.0))),
        code_block_code: part(
            base()
                .modern_type(typography::CODE)
                .text_color(style::color(ColorRole::Body))
                .p(px(space::LG)),
        ),
        list_marker: part(base().text_color(style::color(ColorRole::Quiet))),
        rule: part(base().border_color(style::color(ColorRole::SoftBorder))),
        ..Default::default()
    }
}

/// Technical group payloads share their row's single inset. This is local to
/// that reading participant, never a global Markdown/code typography override.
pub(super) fn styles_in_context(compact: bool) -> TextViewStyles {
    let mut styles = modern_styles();
    if compact {
        let base = StyleRefinement::default;
        styles.root = part(
            base()
                .w_full()
                .min_w(px(0.0))
                .modern_type(typography::TOOL_COMMAND)
                .text_color(style::color(ColorRole::Body))
                .gap(px(space::XS)),
        );
        let heading = || part(base().modern_type(typography::TOOL).m(px(0.0)));
        styles.heading1 = heading();
        styles.heading2 = heading();
        styles.heading3 = heading();
        styles.heading4 = heading();
        styles.heading5 = heading();
        styles.heading6 = heading();
        // The native code block binds its theme fill; a bound transparent
        // override wins too (a static transparent part would not clear it).
        styles.code = part(
            base()
                .modern_type(typography::TOOL_COMMAND)
                .bg(|| AdaptiveColor::TRANSPARENT),
        );
        styles.code_block = part(
            base()
                .w_full()
                .min_w(px(0.0))
                .bg(|| AdaptiveColor::TRANSPARENT)
                .border(px(0.0))
                .rounded(px(0.0)),
        );
        // Leave code_block_scroll untouched: long code still scrolls locally.
        styles.code_block_code = part(
            base()
                .modern_type(typography::TOOL_COMMAND)
                .text_color(style::color(ColorRole::Body))
                .p(px(0.0)),
        );
    }
    styles
}

mod file_links;
pub(super) use file_links::{link_files, plain_file_links};

const MODERN_H2: &str = "octarium-modern-h2";
const MODERN_QUOTE: &str = "octarium-modern-quote";

/// Project only layout-bearing blocks. Inline runs, source documents, anchors,
/// alert kinds and every other block are retained verbatim.
pub(super) fn project(mut document: Document) -> Document {
    fn blocks(nodes: &mut [Block]) {
        for block in nodes {
            match block {
                Block::Heading {
                    level: 2,
                    content,
                    anchor,
                } => {
                    let mut node = CustomNode::new(MODERN_H2).with_content(std::mem::take(content));
                    if let Some(anchor) = anchor.take() {
                        node = node.with_attribute("anchor", anchor);
                    }
                    *block = Block::Custom(node);
                }
                Block::Blockquote {
                    children,
                    alert: None,
                } => {
                    blocks(children);
                    *block = Block::Custom(
                        CustomNode::new(MODERN_QUOTE).with_children(std::mem::take(children)),
                    );
                }
                Block::Blockquote { children, .. } | Block::Details { children, .. } => {
                    blocks(children)
                }
                Block::List { items, .. } => {
                    for item in items {
                        blocks(&mut item.children);
                    }
                }
                Block::Custom(node) => blocks(&mut node.children),
                _ => {}
            }
        }
    }
    blocks(&mut document.blocks);
    for footnote in &mut document.footnotes {
        blocks(&mut footnote.children);
    }
    document
}

pub(super) fn render_custom_in_context(
    node: &CustomNode,
    compact: Memo<bool>,
    file_host: Option<FileOpenHost>,
) -> AnyElement {
    // PreparedMarkdown's public adapter preserves its Report-only safe URL
    // policy. Nested TextViews explicitly inherit selection, recursion,
    // Modern parts and the disabled unsupported Copy actions.
    let document = if !node.children.is_empty() {
        Document::new(node.children.clone())
    } else if !node.content.is_empty() {
        Document::new(vec![Block::paragraph(node.content.clone())])
    } else {
        Document::new(vec![Block::paragraph(vec![
            nsh_base::text_view::Inline::text(node.text.clone()),
        ])])
    };
    let content = octarium_ui_text::markdown::prepare("".into())
        .render("modern-nested", file_host.clone())
        .document(Some(document))
        .selectable(true)
        .links(nsh_base::text_view::TextViewLinks::Report)
        .code_block_actions(Vec::new())
        .render_custom(move |node: &CustomNode| {
            render_custom_in_context(node, compact, file_host.clone())
        })
        .styles({
            let name = node.name.clone();
            move || {
                if compact.get() {
                    styles_in_context(true)
                } else {
                    nested_styles(&name)
                }
            }
        })
        .flex_1()
        .min_w(px(0.0));
    match node.name.as_str() {
        MODERN_H2 => view()
            .flex_row()
            .w_full()
            .min_w(px(0.0))
            .items_center()
            .gap(px(dimension::READING_H2_MARK_GAP))
            .mt(px(dimension::READING_HEADING_GAP))
            .mb(px(dimension::READING_H2_AFTER))
            .style_when(move || compact.get(), |s| s.my(px(space::XXS)))
            .role(nsh_core::AccessibilityRole::Header)
            .child(
                view()
                    .flex_none()
                    .w(px(dimension::READING_H2_MARK_WIDTH))
                    .h(px(dimension::READING_H2_MARK_HEIGHT))
                    .rounded(px(dimension::READING_H2_MARK_RADIUS))
                    .bg(style::color(ColorRole::Accent))
                    .accessibility_elements_hidden(true),
            )
            .child(
                content
                    .modern_type(typography::READING_H2)
                    .font_weight(weight::STRONG)
                    .letter_spacing(px(typography::READING_H2_TRACKING))
                    .style_when(move || compact.get(), |s| s.modern_type(typography::TOOL)),
            )
            .into_element(),
        MODERN_QUOTE => view()
            .flex_col()
            .w_full()
            .min_w(px(0.0))
            .my(px(dimension::READING_QUOTE_MARGIN))
            .py(px(dimension::READING_QUOTE_INSET_Y))
            .pl(px(dimension::READING_QUOTE_INSET_X))
            .border_l(px(space::XXS))
            .border_l_color(style::color(ColorRole::SelectionBorder))
            .text_color(style::color(ColorRole::Muted))
            .style_when(
                move || compact.get(),
                |s| s.my(px(space::XXS)).pl(px(space::SM)),
            )
            .child(content)
            .into_element(),
        _ => content.into_element(),
    }
}

fn nested_styles(name: &str) -> TextViewStyles {
    let mut styles = modern_styles();
    styles.root = part(
        (match name {
            MODERN_H2 => StyleRefinement::default()
                .modern_type(typography::READING_H2)
                .font_weight(weight::STRONG)
                .letter_spacing(px(typography::READING_H2_TRACKING))
                .text_color(style::color(ColorRole::Text)),
            MODERN_QUOTE => StyleRefinement::default()
                .modern_type(typography::BODY)
                .text_color(style::color(ColorRole::Muted)),
            _ => StyleRefinement::default()
                .modern_type(typography::BODY)
                .text_color(style::color(ColorRole::Body)),
        })
        .w_full()
        .min_w(px(0.0)),
    );
    styles
}
