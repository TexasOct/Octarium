//! Prose and placeholder adapters; information layout lives in information.rs.
use std::time::Duration;

use gpui_kit::{
    Animation, AnimationExt as _, InteractiveElement as _, IntoElement as _, ParentElement as _,
    Pixels, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _,
    component::{IconName, StyledExt as _},
    div,
    prelude::FluentBuilder as _,
};
use octarium_domain::session::message::MessageRole;

use super::{
    image_tile::{ImageTile, Presentation},
    layout,
    locale::SessionLocale,
};
#[cfg(any(test, feature = "test-support"))]
use crate::domain::session::message::NormalizedMessage;
use crate::{
    domain::MarkerKind,
    i18n::message::MessageId,
    theme::{self, MaterialTokens},
};

#[cfg(test)]
mod tests;

/// Horizontal inset inside the Quiet question surface. Its outer trailing edge
/// shares the prose reading boundary; the question text remains left aligned.
pub const BUBBLE_PADDING: Pixels = theme::spacing::MD;

/// Width a user bubble takes once it holds images: two tiles fit side by side
/// before the available row width caps it on a narrow pane.
pub(crate) const GALLERY_BUBBLE_WIDTH: Pixels = gpui_kit::px(440.);

/// Height of one tile in a user gallery. A message whose only image is that
/// single tile gets the taller box, because the tile is then the whole message
/// rather than one cell of a pair.
pub(crate) const GALLERY_TILE_HEIGHT: Pixels = gpui_kit::px(152.);
pub(crate) const GALLERY_SINGLE_TILE_HEIGHT: Pixels = gpui_kit::px(208.);

/// Compatibility observation for the first block of a source. Disclosure uses
/// DisplayKey, so numeric navigation positions never own expansion state.
pub fn row_key(index: usize) -> String {
    format!("session-row-{index}")
}

pub(crate) fn marker_icon(kind: MarkerKind) -> IconName {
    match kind {
        MarkerKind::ModelChange => IconName::Bot,
        MarkerKind::ThinkingLevelChange => IconName::Info,
        MarkerKind::BackgroundTask => IconName::LoaderCircle,
        MarkerKind::Subagent => IconName::User,
    }
}

#[cfg(any(test, feature = "test-support"))]
pub fn message_row(
    message: &NormalizedMessage,
    _: bool,
    _: bool,
    tokens: &MaterialTokens,
    locale: &SessionLocale,
    mono: gpui_kit::SharedString,
) -> (bool, gpui_kit::Div) {
    let blocks = if message.role == MessageRole::User {
        super::skill::user_prose_blocks(&message.blocks, message.command.as_deref())
    } else {
        super::presentation::prose_blocks(&message.blocks)
    };
    prose_row(&message.role, &blocks, tokens, locale, mono, None)
}

/// Render a cached prose row.
///
/// The blocks arrive already classified and borrowed from the projection cache, so
/// this path neither parses text nor clones it. One tool result in this workspace
/// can hold tens of kilobytes, and the row is rebuilt whenever the list repaints.
#[cfg(any(test, feature = "test-support"))]
pub(crate) fn prose_row(
    role: &MessageRole,
    blocks: &[super::presentation::ProseBlock],
    tokens: &MaterialTokens,
    locale: &SessionLocale,
    mono: gpui_kit::SharedString,
    file_host: Option<super::FileOpenHost>,
) -> (bool, gpui_kit::Div) {
    prose_row_with_images(role, blocks, tokens, locale, mono, file_host, None, None)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn prose_row_with_images(
    role: &MessageRole,
    blocks: &[super::presentation::ProseBlock],
    tokens: &MaterialTokens,
    locale: &SessionLocale,
    mono: gpui_kit::SharedString,
    file_host: Option<super::FileOpenHost>,
    open_image: Option<super::information::ImageOpenSink>,
    reading_width: Option<Pixels>,
) -> (bool, gpui_kit::Div) {
    let user = *role == MessageRole::User;
    let image_count = blocks.iter().filter(|block| block.image.is_some()).count();
    let has_images = image_count > 0;
    let single_image = image_count == 1;
    // The accepted preview sets the prompt text apart from its image group by one
    // 12 px step. Rows without images keep the tighter block gap.
    let body_gap = if user && has_images {
        theme::spacing::MD
    } else {
        theme::spacing::SM
    };
    let mut body = div().v_flex().min_w_0().gap(body_gap);
    let mut image_run = Vec::new();
    for (block_index, block) in blocks.iter().enumerate() {
        if let Some(image) = &block.image {
            image_run.push((block_index, image));
            if blocks
                .get(block_index + 1)
                .is_none_or(|next| next.image.is_none())
            {
                let mut gallery = div()
                    .id(format!("session-user-gallery-{block_index}"))
                    .test_support()
                    .v_flex()
                    .w_full()
                    .min_w_0()
                    .gap(theme::spacing::SM);
                for pair in image_run.chunks(2) {
                    let mut row = div().h_flex().w_full().min_w_0().gap(theme::spacing::SM);
                    for (image_index, image) in pair {
                        let label = locale.text(MessageId::SessionImageOpen);
                        let fallback = blocks[*image_index]
                            .text
                            .clone()
                            .unwrap_or_else(|| locale.text(MessageId::SessionImagePreview).into());
                        let mut tile = ImageTile::new(
                            format!("session-user-image-{image_index}"),
                            image.image().clone(),
                            label,
                            fallback,
                            if single_image {
                                Presentation::GallerySingle
                            } else {
                                Presentation::Gallery
                            },
                        )
                        .inherit_fallback_tone();
                        if let Some(open) = open_image.clone() {
                            tile = tile.on_open(locale.text(MessageId::SessionImagePreview), open);
                        }
                        row = row.child(tile.render(tokens).flex_1().min_w_0());
                    }
                    gallery = gallery.child(row);
                }
                body = body.child(gallery);
                image_run.clear();
            }
            continue;
        }
        if let Some(text) = &block.text {
            let document = block.document.document(
                if block.literal_json {
                    "session-literal-json"
                } else {
                    "session-message-prose"
                }
                .into(),
                text.clone(),
            );
            // DisplayKey scopes the row in transcript.rs; this scope keeps
            // separate prose blocks independent within that retained row. The
            // text arrives shared, so each repaint clones a refcount rather than
            // copying the payload.
            let prose = if user {
                div()
                    .id(document.key().to_owned())
                    .test_support()
                    .w_full()
                    .min_w_0()
                    .text_size(gpui_kit::rems(1.))
                    .line_height(gpui_kit::rems(20. / 14.))
                    .text_color(tokens.on_surface)
                    .child(octarium_ui_text::render_plain(
                        "user-message-text".into(),
                        document.source().clone(),
                    ))
                    .into_any_element()
            } else if block.literal_json {
                octarium_ui_text::markdown::render_literal_shared(
                    document.key(),
                    document.source().clone(),
                    tokens,
                    mono.clone(),
                )
                .into_any_element()
            } else if let Some(context) = &block.markdown_context {
                octarium_ui_text::markdown::render_fragment_shared(
                    document.key(),
                    document.source().clone(),
                    context.clone(),
                    tokens,
                    mono.clone(),
                    file_host.clone(),
                    theme::typography::BODY_MEDIUM,
                )
                .into_any_element()
            } else if file_host.is_some() {
                block
                    .document
                    .render_markdown(
                        document,
                        tokens,
                        mono.clone(),
                        file_host.clone(),
                        theme::typography::BODY_MEDIUM,
                    )
                    .into_any_element()
            } else {
                block
                    .document
                    .render_markdown(
                        document,
                        tokens,
                        mono.clone(),
                        None,
                        theme::typography::BODY_MEDIUM,
                    )
                    .into_any_element()
            };
            body = body.child(
                div()
                    .id(("session-message-block", block_index))
                    // A definite width, so the Markdown document measures and
                    // wraps against the box it paints in instead of a wider
                    // ancestor. Without it a long line could render past the
                    // block and be cut at the column edge.
                    .w_full()
                    .min_w_0()
                    .child(prose),
            );
        }
    }
    let mut content = div().v_flex().min_w_0().whitespace_normal().child(body);
    if user {
        content = question_surface(content, has_images, reading_width, tokens);
    } else {
        // A Markdown body needs a definite render width, not a fit-content one.
        // With `w_auto` the document measured its own natural width, so a wide
        // block (a table, a long unbreakable token) could measure past the row and
        // paint outside the boundary. Filling the bounded row gives the renderer
        // the exact area it may use, and everything inside wraps to it.
        content = content.w_full();
    }
    let role_label = super::locale::role(role)
        .map(|id| locale.text(id))
        .unwrap_or_else(|| role.label().to_owned());
    (
        false,
        div()
            .v_flex()
            .min_w_0()
            .items_start()
            .when(user, |row| row.items_end())
            .px(layout::TEXT_INSET)
            .py(if user {
                theme::spacing::MD
            } else {
                theme::spacing::XS
            })
            .child(
                div()
                    .id("session-message-content")
                    .test_support()
                    .aria_label(role_label)
                    .min_w_0()
                    .w_full()
                    .h_flex()
                    .when(user, |row| row.justify_end())
                    .child(
                        content
                            .id(if user {
                                "session-user-bubble"
                            } else {
                                "session-message-surface"
                            })
                            .test_support(),
                    ),
            ),
    )
}

fn question_surface(
    content: gpui_kit::Div,
    has_images: bool,
    reading_width: Option<Pixels>,
    tokens: &MaterialTokens,
) -> gpui_kit::Div {
    content
        .w_auto()
        .when(has_images, |bubble| bubble.w(GALLERY_BUBBLE_WIDTH))
        // Resolve the tier from the actual shared reading region, never the
        // window (which may contain several independently sized panes).
        .max_w(gpui_kit::relative(question_width_ratio(reading_width)))
        .rounded(theme::shape::MESSAGE)
        .overflow_hidden()
        .bg(tokens.question_surface)
        .px(BUBBLE_PADDING)
        .py(theme::spacing::MD)
}

fn question_width_ratio(reading_width: Option<Pixels>) -> f32 {
    if reading_width.is_some_and(|width| width <= gpui_kit::px(640.)) {
        0.78
    } else {
        0.74
    }
}

pub(crate) fn working_placeholder_row(
    tokens: &MaterialTokens,
    locale: &SessionLocale,
) -> (bool, gpui_kit::Div) {
    (
        false,
        working_row(
            tokens,
            locale.text(MessageId::SessionWorking).into(),
            "session-thinking-placeholder",
        ),
    )
}

pub(crate) fn working_row(
    tokens: &MaterialTokens,
    text: gpui_kit::SharedString,
    id: &'static str,
) -> gpui_kit::Div {
    // A fixed ellipsis slot keeps the row and label still while each dot hops.
    // All dots rest on the baseline at progress zero, including reduced motion.
    let mut dots = div()
        .id("session-working-dots")
        .test_support()
        .relative()
        .flex_shrink_0()
        .w(gpui_kit::px(15.))
        .h(gpui_kit::px(16.));
    for index in 0usize..3 {
        dots = dots.child(
            div()
                .id(("session-working-dot", index))
                .test_support()
                .absolute()
                .left(gpui_kit::px(index as f32 * 6.))
                .size(gpui_kit::px(3.))
                .rounded_full()
                .bg(tokens.tertiary)
                .with_animation(
                    ("session-working-dot-bounce", index),
                    Animation::new(Duration::from_millis(1200)).repeat_synced(),
                    move |dot, progress| {
                        let phase = (progress - index as f32 * 0.125).rem_euclid(1.);
                        let lift = if phase < 0.3 {
                            (phase / 0.3 * std::f32::consts::PI).sin() * 3.
                        } else {
                            0.
                        };
                        dot.top(gpui_kit::px(10. - lift))
                    },
                ),
        );
    }
    div()
        .h_flex()
        .items_center()
        .gap(theme::spacing::SM)
        .px(layout::TEXT_INSET)
        .py(theme::spacing::XS)
        .text_color(tokens.on_surface_variant)
        .child(
            div()
                // Keep the existing observation id used by transcript probes.
                .id(id)
                .test_support()
                .aria_label(text.clone())
                .text_size(theme::typography::BODY_SMALL.size)
                .line_height(theme::typography::BODY_SMALL.line_height)
                .child(text),
        )
        .child(dots)
}
