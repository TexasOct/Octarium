//! Prose and placeholder adapters; information layout lives in information.rs.
use super::locale::SessionLocale;
use super::{
    ConversationPhase, IconName, MarkerKind, MaterialTokens, MessageRole, RuntimeState, div,
    layout, theme,
};
#[cfg(test)]
use crate::domain::session::message::NormalizedMessage;
use crate::i18n::message::MessageId;
use gpui_kit::component::StyledExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Hsla, InteractiveElement as _, IntoElement as _, ParentElement as _, Pixels,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _,
};

/// Horizontal padding the user bubble draws inside its tonal surface on each
/// side. The bubble is a surface: its own frame reaches one padding past the
/// shared text right edge so the text at the bubble's inner edge lands on the
/// same boundary unboxed prose uses, rather than stopping one padding short of
/// it. With the 16 px text inset this puts the bubble's outer right edge four
/// pixels inside the reading column.
pub(super) const BUBBLE_PADDING: Pixels = theme::spacing::MD;

/// Compatibility observation for the first block of a source. Disclosure uses
/// DisplayKey, so numeric navigation positions never own expansion state.
pub(super) fn row_key(index: usize) -> String {
    format!("session-row-{index}")
}

pub(super) fn runtime_color(state: &RuntimeState, tokens: &MaterialTokens) -> Hsla {
    match state {
        RuntimeState::Dormant => tokens.on_surface_variant,
        RuntimeState::Starting | RuntimeState::Running => tokens.tertiary,
        RuntimeState::Idle => tokens.success,
        RuntimeState::WaitingForInput
        | RuntimeState::Retrying
        | RuntimeState::Compacting
        | RuntimeState::Stopping => tokens.warning,
        RuntimeState::Crashed { .. } => tokens.error,
    }
}
pub(super) fn phase_appearance(
    phase: &ConversationPhase,
    tokens: &MaterialTokens,
) -> Option<(Hsla, &'static str)> {
    Some(match phase {
        ConversationPhase::Settled => return None,
        ConversationPhase::Queued => (tokens.tertiary, "queued"),
        ConversationPhase::Streaming => (tokens.tertiary, "streaming"),
        ConversationPhase::Retrying => (tokens.warning, "retrying"),
        ConversationPhase::Compacting => (tokens.warning, "compacting"),
        ConversationPhase::WaitingForInput => (tokens.warning, "waiting for input"),
        ConversationPhase::Failed => (tokens.error, "failed"),
        ConversationPhase::Aborted => (tokens.on_surface_variant, "aborted"),
    })
}
pub(super) fn marker_icon(kind: MarkerKind) -> IconName {
    match kind {
        MarkerKind::ModelChange => IconName::Bot,
        MarkerKind::ThinkingLevelChange => IconName::Info,
        MarkerKind::BackgroundTask => IconName::LoaderCircle,
        MarkerKind::Subagent => IconName::User,
    }
}

#[cfg(test)]
pub(super) fn message_row(
    message: &NormalizedMessage,
    _: bool,
    _: bool,
    tokens: &MaterialTokens,
    locale: &SessionLocale,
    mono: gpui_kit::SharedString,
) -> (bool, gpui_kit::Div) {
    let blocks = super::presentation::prose_blocks(&message.blocks);
    prose_row(&message.role, &blocks, tokens, locale, mono, None)
}

/// Render a cached prose row.
///
/// The blocks arrive already classified and borrowed from the projection cache, so
/// this path neither parses text nor clones it. One tool result in this workspace
/// can hold tens of kilobytes, and the row is rebuilt whenever the list repaints.
pub(super) fn prose_row(
    role: &MessageRole,
    blocks: &[super::presentation::ProseBlock],
    tokens: &MaterialTokens,
    locale: &SessionLocale,
    mono: gpui_kit::SharedString,
    file_host: Option<super::FileOpenHost>,
) -> (bool, gpui_kit::Div) {
    let user = *role == MessageRole::User;
    let mut body = div().v_flex().min_w_0().gap(theme::spacing::SM);
    for (block_index, block) in blocks.iter().enumerate() {
        if let Some(text) = &block.text {
            // DisplayKey scopes the row in transcript.rs; this scope keeps
            // separate prose blocks independent within that retained row. The
            // text arrives shared, so each repaint clones a refcount rather than
            // copying the payload.
            let prose = if block.literal_json {
                super::markdown::render_literal_shared(
                    "session-literal-json",
                    text.clone(),
                    tokens,
                    mono.clone(),
                )
                .into_any_element()
            } else if file_host.is_some() {
                super::markdown::render_shared_with_file_host(
                    "session-message-prose",
                    text.clone(),
                    tokens,
                    mono.clone(),
                    file_host.clone(),
                )
                .into_any_element()
            } else {
                super::markdown::render_shared(
                    "session-message-prose",
                    text.clone(),
                    tokens,
                    mono.clone(),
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
        content = content
            .w_auto()
            .max_w(gpui_kit::relative(0.8))
            // The bubble's own right frame reaches one padding past the shared
            // text right edge, so its inner text right edge lands on `T.right`
            // and matches unboxed prose. The row still insets both sides
            // symmetrically; only the bubble's surface overhangs by its own
            // padding on the right.
            .mr(-BUBBLE_PADDING)
            .rounded(theme::shape::APPEARANCE_PANEL)
            .bg(tokens.surface_container_high)
            .px(BUBBLE_PADDING)
            .py(theme::spacing::SM);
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
            // Symmetric side insets from the shared content-frame text inset.
            // The reading column and the composer's frame share one pair of
            // edges, so insetting both sides by the stream text inset keeps the
            // stream's left and right boundaries identical, off the box edge,
            // and inside the input container.
            .px(layout::TEXT_INSET)
            .py(theme::spacing::XS)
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

pub(super) fn thinking_placeholder_row(
    tokens: &MaterialTokens,
    locale: &SessionLocale,
) -> (bool, gpui_kit::Div) {
    let text: gpui_kit::SharedString = locale.text(MessageId::SessionThinking).into();
    (
        false,
        div()
            .h_flex()
            .items_center()
            .gap(theme::spacing::SM)
            .px(layout::TEXT_INSET)
            .py(theme::spacing::XS)
            .text_color(tokens.on_surface_variant)
            .child(
                gpui_kit::component::spinner::Spinner::new()
                    .icon(IconName::LoaderCircle)
                    .color(tokens.tertiary),
            )
            .child(
                div()
                    .id("session-thinking-placeholder")
                    .test_support()
                    .aria_label(text.clone())
                    .text_size(theme::typography::BODY_SMALL.size)
                    .line_height(theme::typography::BODY_SMALL.line_height)
                    .child(text),
            ),
    )
}
