use gpui_kit::{
    ClipboardItem, InteractiveElement as _, IntoElement as _, ParentElement as _, Pixels,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _,
    component::{Icon, IconName, StyledExt as _},
    div,
    prelude::FluentBuilder as _,
    px,
};

use super::{
    super::{
        content::{Content, ContentKind},
        image_tile::{ImageTile, Presentation},
        locale::SessionLocale,
        presentation::{DetailSection, DisplayBody, DisplayRow, InformationKind, SectionKind},
    },
    FrameStamp, Geometry, InformationStyle, PAYLOAD_COPY_CONTROL, PAYLOAD_COPY_SLOT, section_probe,
};
use crate::{i18n::message::MessageId, theme};

pub(super) struct SectionStyle<'a, 'b> {
    pub(super) information: &'a InformationStyle<'b>,
    pub(super) locale: &'a SessionLocale,
    pub(super) geometry: Geometry,
    pub(super) stamp: FrameStamp,
    pub(super) expanded: bool,
    pub(super) inset: Pixels,
    /// Right padding for a section, kept separate from `inset` because the two
    /// render paths reach the shared right boundary from different starting
    /// points: the disclosure path from the row edge, direct information from a
    /// body that already carries the inset.
    pub(super) right_inset: Pixels,
    pub(super) labels: bool,
    pub(super) file_host: Option<super::super::FileOpenHost>,
}

/// Format label for a filled payload. Plain text and literal Thinking render no
/// label, because their content already says what it is; the filled payloads do,
/// because structured JSON, source code and terminal output are not
/// distinguishable from their own text.
fn payload_format(content: &Content) -> Option<MessageId> {
    match content.kind {
        ContentKind::Json => Some(MessageId::SessionPayloadJson),
        ContentKind::IncompleteJson => Some(MessageId::SessionPayloadIncompleteJson),
        ContentKind::Code => Some(MessageId::SessionPayloadCode),
        ContentKind::Terminal => Some(MessageId::SessionPayloadTerminal),
        ContentKind::Text | ContentKind::Thinking | ContentKind::Image => None,
    }
}

/// One format label for the section, and only when every filled payload agrees.
/// A mixed section stays unlabelled rather than naming one payload's format for
/// the whole section.
fn shared_format(section: &DetailSection) -> Option<MessageId> {
    let mut formats = section.contents.iter().filter_map(payload_format);
    let first = formats.next()?;
    formats.all(|format| format == first).then_some(first)
}

pub(super) fn render(
    row: &DisplayRow,
    section: &DetailSection,
    section_index: usize,
    style: &SectionStyle<'_, '_>,
) -> gpui_kit::AnyElement {
    let tokens = style.information.tokens;
    let disclosure = row.key.disclosure();
    let label = match section.kind {
        SectionKind::Input => Some(MessageId::SessionInput),
        SectionKind::Output => Some(MessageId::SessionOutput),
        SectionKind::Detail => None,
    };
    let labelled = style.labels && label.is_some();
    let failed_output = section.kind == SectionKind::Output
        && matches!(&row.body, DisplayBody::Information(info) if info.error || info.state == Some(crate::domain::ActivityState::Failed));
    let mut payload_tokens = *tokens;
    if labelled {
        payload_tokens.on_surface = if failed_output {
            tokens.error
        } else {
            tokens.on_surface_variant
        };
    }
    let mut body = div()
        .id(format!("{disclosure}-{:?}", section.kind))
        .test_support()
        .v_flex()
        .relative()
        .w_full()
        .min_w_0()
        .pl(style.inset)
        .pr(style.right_inset)
        .gap(if labelled {
            theme::spacing::XS
        } else {
            theme::spacing::SM
        })
        .child(section_probe(
            row.key,
            section.sources.iter().map(|source| source.key).collect(),
            style.stamp,
            style.expanded,
            style.geometry.clone(),
        ));
    let copy_label = style.locale.text(MessageId::SessionCopyPayload);
    for (content_index, content) in section.contents.iter().enumerate() {
        let payload_id = format!("{disclosure}-payload-{section_index}-{content_index}");
        // The renderers below consume `payload_id`, so the copy control's ids are
        // derived up front rather than after that move.
        let copy_id = format!("{payload_id}-copy");
        let copy_control_id = format!("{payload_id}-copy-control");
        let heading_id = format!("{payload_id}-heading");
        // Anchor the control to the payload's first text line: a filled surface
        // starts its text one `spacing::SM` step in, a plain payload at its top.
        let copy_top = if content.has_surface() {
            theme::spacing::SM
        } else {
            px(0.)
        };
        let selection_focus = style.information.selection_focus.clone();
        let mut payload = div()
            .id(payload_id.clone())
            .test_support()
            .aria_label(content.text.clone())
            .min_w_0()
            .w_full()
            .relative()
            .text_color(if failed_output {
                tokens.error
            } else if labelled {
                tokens.on_surface_variant
            } else {
                tokens.on_surface
            })
            .when(labelled, |payload| {
                payload
                    .text_size(super::TOOL_TEXT.size)
                    .line_height(if content.has_surface() {
                        super::TOOL_TEXT.line_height
                    } else {
                        super::TOOL_PLAIN_LINE_HEIGHT
                    })
            })
            .capture_any_mouse_down(move |event, window, cx| {
                if event.button == gpui_kit::MouseButton::Left {
                    selection_focus.focus(window, cx);
                }
            });
        if content.has_surface() {
            // The expanded chain already owns one opaque surface. Do not stack
            // filled cards within it; direct structured information keeps its
            // standalone code surface and existing source-selection inset.
            payload = payload.pl(theme::spacing::MD).py(theme::spacing::SM).when(
                !style.labels,
                |payload| {
                    payload
                        .rounded(theme::shape::ROW)
                        .bg(tokens.surface_container_low)
                },
            );
        }
        // The copy control overlays this payload's top-right corner, so the slot is
        // reserved whether or not the payload carries a filled surface. Setting the
        // right padding after the surface keeps `pl` from being overwritten.
        payload = payload.pr(if labelled && content.has_surface() {
            theme::spacing::MD
        } else if labelled {
            px(0.)
        } else {
            PAYLOAD_COPY_SLOT
        });
        let plain_value = matches!(
            &row.body,
            DisplayBody::Information(info)
                if matches!(info.kind, InformationKind::Thinking | InformationKind::MessageError
                    | InformationKind::Marker(crate::domain::MarkerKind::ModelChange
                        | crate::domain::MarkerKind::ThinkingLevelChange))
        );
        let rendered = if let Some(thumbnail) = image_thumbnail(content, &payload_id, style) {
            thumbnail
        } else if labelled && content.markdown {
            content
                .render_rich(
                    format!("{payload_id}-document"),
                    &payload_tokens,
                    style.information.mono.clone(),
                    style.file_host.clone(),
                    super::TOOL_TEXT,
                )
                .into_any_element()
        } else if !plain_value && content.markdown {
            content
                .render_rich(
                    format!("{payload_id}-document"),
                    &payload_tokens,
                    style.information.mono.clone(),
                    style.file_host.clone(),
                    theme::TypeToken {
                        line_height: if style.labels {
                            theme::typography::BODY_MEDIUM.line_height
                        } else {
                            super::DIRECT_LINE_HEIGHT
                        },
                        ..theme::typography::BODY_MEDIUM
                    },
                )
                .into_any_element()
        } else {
            content
                .render(
                    format!("{payload_id}-selection"),
                    style.information.mono.clone(),
                )
                .into_any_element()
        };
        let copy = div()
            .id(copy_id)
            .test_support()
            .aria_label(copy_label.clone())
            .flex_shrink_0()
            .child(
                minipi_component::controls::content_button(copy_control_id)
                    .accessibility_label(copy_label.clone())
                    .w(PAYLOAD_COPY_CONTROL)
                    .h(PAYLOAD_COPY_CONTROL)
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(theme::shape::BADGE)
                    .cursor_pointer()
                    .text_color(tokens.on_surface_variant)
                    .hover(|style| style.bg(tokens.hover))
                    .on_click({
                        let source = content.text.clone();
                        move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(source.to_string()))
                        }
                    })
                    .child(Icon::new(IconName::Copy).size(super::STATUS_ICON_SIZE)),
            );
        if labelled {
            let label = label.unwrap();
            body = body.child(
                div()
                    .id(heading_id)
                    .test_support()
                    .h_flex()
                    .items_center()
                    .min_h(PAYLOAD_COPY_CONTROL)
                    .gap(theme::spacing::SM)
                    .text_color(tokens.on_surface_variant)
                    .text_size(super::TOOL_TEXT.size)
                    .line_height(super::TOOL_TEXT.line_height)
                    .border_b_1()
                    .border_color(tokens.outline_variant)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .when(content_index == 0, |label_row| {
                                label_row.child(style.locale.text(label))
                            }),
                    )
                    .when_some(
                        (content_index == 0)
                            .then(|| shared_format(section))
                            .flatten(),
                        |header, format| {
                            let format = style.locale.text(format);
                            header.child(
                                div()
                                    .id("payload-format")
                                    .test_support()
                                    .aria_label(format.clone())
                                    .flex_shrink_0()
                                    .child(format),
                            )
                        },
                    )
                    .child(copy),
            );
        } else {
            payload = payload.child(
                copy.absolute()
                    .top(copy_top)
                    .right(PAYLOAD_COPY_SLOT - PAYLOAD_COPY_CONTROL),
            );
        }
        body = body.child(
            payload.child(
                div()
                    .id("session-detail-expanded-content")
                    .test_support()
                    .aria_label(content.text.clone())
                    .min_w_0()
                    .w_full()
                    .child(rendered),
            ),
        );
    }
    body.when(!style.labels, |body| body.pb(theme::spacing::XS))
        .into_any_element()
}

/// One bounded in-memory image payload. The payload's prepared bytes are the
/// element source; the text placeholder remains available to the collapse
/// preview and to a corrupt payload that decodes to no frame.
fn image_thumbnail(
    content: &Content,
    payload_id: &str,
    style: &SectionStyle<'_, '_>,
) -> Option<gpui_kit::AnyElement> {
    let image = content.image_payload()?;
    let label = style.locale.text(MessageId::SessionImageOpen);
    let tone = style.information.tokens.on_surface_variant;
    let mut tile = ImageTile::new(
        format!("{payload_id}-image"),
        image.clone(),
        label,
        content.text.clone(),
        Presentation::Thumbnail,
    );
    if let Some(open) = style.information.open_image.clone() {
        tile = tile.on_open(content.text.clone(), open);
    }
    // The accepted preview sets the picture's format beside it. It has no name
    // to print: Pi's image block carries only a mime type and base64 data.
    let format: gpui_kit::SharedString = image.format().mime_type().into();
    Some(
        div()
            .h_flex()
            .items_center()
            .gap(theme::spacing::MD)
            .child(tile.render(style.information.tokens))
            .child(
                div()
                    .id(format!("{payload_id}-image-format"))
                    .test_support()
                    .aria_label(format.clone())
                    .min_w_0()
                    .truncate()
                    .text_size(theme::typography::LABEL_SMALL.size)
                    .line_height(theme::typography::LABEL_SMALL.line_height)
                    .text_color(tone)
                    .child(format),
            )
            .into_any_element(),
    )
}
