//! Image-only Markdown paragraphs use normal block layout, not Base's
//! MaxContent-measured inline objects. Mixed prose keeps literal source.
use super::*;

pub(super) const NAME: &str = "octarium-local-image";
#[derive(Clone)]
struct ImageBlock {
    target: FileTarget,
    alt: String,
    source: SharedString,
}

pub(super) fn parse(
    node: &Node,
    cx: &MarkdownParseContext<'_>,
    definitions: &Definitions,
) -> Option<MarkdownNode> {
    let Node::Paragraph(paragraph) = node else {
        return None;
    };
    let [image] = paragraph.children.as_slice() else {
        return None;
    };
    let (url, alt) = match image {
        Node::Image(image) => (image.url.clone(), image.alt.clone()),
        Node::ImageReference(image) => (
            definitions
                .lock()
                .ok()?
                .target(&image.identifier)?
                .url
                .to_string(),
            image.alt.clone(),
        ),
        _ => return None,
    };
    let target = parse_file_target(&url)?;
    if target.line.is_some() || target.column.is_some() {
        return None;
    }
    let source: SharedString = cx.node_source(node)?.to_owned().into();
    Some(
        MarkdownNode::new(
            NAME,
            ImageBlock {
                target,
                alt,
                source: source.clone(),
            },
        )
        .text(source.clone())
        .markdown(source),
    )
}

pub(super) fn render(
    node: &MarkdownNode,
    host: Option<FileOpenHost>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let block = node.data::<ImageBlock>().expect("image block data");
    let id = format!(
        "markdown-image-{}",
        node.source_range().map_or(0, |range| range.start)
    );
    let fallback = || super::super::retained_text::render(id.clone(), block.source.clone());
    let Some(host) = host else {
        return fallback().into_any_element();
    };
    let Some(loader) = &host.images else {
        return fallback().into_any_element();
    };
    match loader.load(&id, &block.target.path, window, cx) {
        Some(Ok(image)) => {
            let target = block.target.clone();
            let label = if block.alt.is_empty() {
                target.original.clone()
            } else {
                block.alt.clone()
            };
            let tokens = theme::MaterialTokens::current(cx);
            octarium_component::controls::content_button(id)
                .accessibility_label(label)
                .border_1()
                .border_color(tokens.surface)
                .focus_visible(move |style| style.border_color(tokens.focus))
                .hover(|style| style.opacity(0.92))
                .active(|style| style.opacity(0.8))
                .w_full()
                .min_w_0()
                .child(image.render_inline())
                .on_click(move |_, window, cx| {
                    (host.open)(&target, window, cx);
                })
                .into_any_element()
        }
        Some(Err(error)) => div()
            .v_flex()
            .w_full()
            .min_w_0()
            .child(fallback())
            .child(
                div()
                    .text_sm()
                    .text_color(theme::MaterialTokens::current(cx).on_surface_variant)
                    .child(error),
            )
            .into_any_element(),
        None => div()
            .v_flex()
            .w_full()
            .min_w_0()
            .child(fallback())
            .child(gpui_kit::component::spinner::Spinner::new())
            .into_any_element(),
    }
}

#[cfg(test)]
mod tests;
