use super::{FrameStamp, Geometry, InformationStyle, section_probe};
use crate::i18n::message::MessageId;
use crate::theme;
use crate::ui::sessions::panel::locale::SessionLocale;
use crate::ui::sessions::panel::presentation::{
    DetailSection, DisplayBody, DisplayRow, InformationKind, SectionKind,
};
use gpui_kit::component::StyledExt as _;
use gpui_kit::{
    InteractiveElement as _, IntoElement as _, ParentElement as _, Pixels,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, div,
};

pub(super) struct SectionStyle<'a, 'b> {
    pub(super) information: &'a InformationStyle<'b>,
    pub(super) locale: &'a SessionLocale,
    pub(super) geometry: Geometry,
    pub(super) stamp: FrameStamp,
    pub(super) expanded: bool,
    pub(super) inset: Pixels,
    pub(super) labels: bool,
    pub(super) file_host: Option<super::super::FileOpenHost>,
}

pub(super) fn render(
    row: &DisplayRow,
    section: &DetailSection,
    section_index: usize,
    style: &SectionStyle<'_, '_>,
) -> gpui_kit::AnyElement {
    let tokens = style.information.tokens;
    let mut body = div()
        .id(format!("{}-{:?}", row.key.disclosure(), section.kind))
        .test_support()
        .v_flex()
        .relative()
        .w_full()
        .min_w_0()
        .pl(style.inset)
        .pr(theme::spacing::XS)
        .gap(theme::spacing::XS)
        .child(section_probe(
            row.key,
            section.sources.iter().map(|source| source.key).collect(),
            style.stamp,
            style.expanded,
            style.geometry.clone(),
        ));
    let label = match section.kind {
        SectionKind::Input => Some(MessageId::SessionInput),
        SectionKind::Output => Some(MessageId::SessionOutput),
        SectionKind::Detail => None,
    };
    if style.labels
        && let Some(label) = label
    {
        body = body.child(
            div()
                .text_color(tokens.on_surface_variant)
                .text_size(theme::typography::LABEL_SMALL.size)
                .child(style.locale.text(label)),
        );
    }
    for (content_index, content) in section.contents.iter().enumerate() {
        let payload_id = format!(
            "{}-payload-{section_index}-{content_index}",
            row.key.disclosure()
        );
        let selection_focus = style.information.selection_focus.clone();
        let mut payload = div()
            .id(payload_id.clone())
            .test_support()
            .aria_label(content.text.clone())
            .min_w_0()
            .w_full()
            .text_color(tokens.on_surface)
            .capture_any_mouse_down(move |event, window, cx| {
                if event.button == gpui_kit::MouseButton::Left {
                    selection_focus.focus(window, cx);
                }
            });
        if content.has_surface() {
            payload = payload
                .ml(-theme::spacing::SM)
                .mr(-theme::spacing::XS)
                .px(theme::spacing::SM)
                .py(theme::spacing::SM)
                .rounded(theme::shape::ROW)
                .bg(tokens.surface_container_low);
        }
        let plain_value = matches!(
            &row.body,
            DisplayBody::Information(info)
                if matches!(info.kind, InformationKind::Thinking
                    | InformationKind::Marker(crate::domain::MarkerKind::ModelChange
                        | crate::domain::MarkerKind::ThinkingLevelChange))
        );
        let rendered = if !plain_value && content.markdown {
            if style.file_host.is_some() {
                super::super::markdown::render_shared_with_file_host(
                    payload_id.clone(),
                    content.text.clone(),
                    tokens,
                    style.information.mono.clone(),
                    style.file_host.clone(),
                )
                .into_any_element()
            } else {
                content
                    .render_markdown(payload_id.clone(), tokens, style.information.mono.clone())
                    .into_any_element()
            }
        } else {
            content
                .render(
                    format!("{payload_id}-selection"),
                    style.information.mono.clone(),
                )
                .into_any_element()
        };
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
    body.pb(theme::spacing::XS).into_any_element()
}
