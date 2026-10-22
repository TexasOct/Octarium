//! Read-only child conversation rendering, without a SessionResource or submit path.
use crate::{
    domain::settings::locale::SupportedLocale,
    i18n::{I18n, message::MessageId},
    theme,
};
use gpui_kit::base::SelectableText;
use gpui_kit::component::{ActiveTheme as _, StyledExt as _};
use gpui_kit::{
    AnyElement, App, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, div, relative,
};
use minipi_domain::session::subagents::{
    InspectionMessageKind, observation::ObservationInspection,
};
use minipi_text_ui::markdown;

/// Render only producer-returned child evidence using the conversation's Markdown
/// implementation. The caller owns scrolling, freshness, refresh and exact steering.
/// Plain transcript fallbacks stay literal; they are never inferred message JSON.
pub fn render_subagent_stream(
    id: &str,
    inspection: &ObservationInspection,
    locale: SupportedLocale,
    cx: &App,
) -> AnyElement {
    let tokens = theme::MaterialTokens::current(cx);
    let mono = cx.theme().mono_font_family.clone();
    let mut i18n = I18n::new(locale);
    let reply = &inspection.reply;
    let mut stream = div()
        .id("agent-stream-content")
        .test_support()
        .v_flex()
        .w_full()
        .min_w_0()
        .gap(theme::spacing::MD);
    // Prefer attributable structured messages over any alternate transcript source.
    for (index, message) in reply.messages.iter().enumerate() {
        let key = format!("{id}-message-{index}");
        let tool = message.kind != InspectionMessageKind::Text;
        let user = message.role == "user" && !tool;
        let mut row = div()
            .id(SharedString::from(format!("{key}-row")))
            .test_support()
            .role(gpui_kit::Role::Group)
            .aria_label(message.role.clone())
            .v_flex()
            .min_w_0()
            .gap(theme::spacing::XS);
        if tool {
            let label = i18n.tr(
                match message.kind {
                    InspectionMessageKind::ToolCall => MessageId::SubagentsToolCall,
                    _ => MessageId::SubagentsToolResult,
                },
                &[],
            );
            row = row
                .text_size(theme::typography::LABEL_MEDIUM.size)
                .text_color(if message.is_error == Some(true) {
                    tokens.error
                } else {
                    tokens.on_surface_variant
                })
                .child(
                    div()
                        .id(("sa-message-kind", index))
                        .test_support()
                        .aria_label(label.clone())
                        .child(format!(
                            "{} {}",
                            label,
                            message.name.as_deref().unwrap_or("")
                        )),
                )
                .child(
                    div()
                        .min_w_0()
                        .font_family(mono.clone())
                        .child(SelectableText::new(
                            SharedString::from(key),
                            message.text.clone(),
                        )),
                );
        } else {
            row = row.child(markdown::render_shared(
                key,
                message.text.clone().into(),
                &tokens,
                mono.clone(),
            ));
        }
        let content = if user {
            div()
                .h_flex()
                .w_full()
                .min_w_0()
                .justify_end()
                .child(
                    row.max_w(relative(0.8))
                        .bg(tokens.surface_container_high)
                        .rounded(theme::shape::APPEARANCE_PANEL)
                        .p(theme::spacing::MD),
                )
                .into_any_element()
        } else {
            row.w_full().into_any_element()
        };
        stream = stream.child(content);
    }
    if reply.messages.is_empty() {
        if let Some(transcript) = &reply.transcript {
            stream = stream.child(SelectableText::new(
                SharedString::from(format!("{id}-transcript")),
                transcript.clone(),
            ));
        } else {
            stream = stream.child(
                div()
                    .text_color(tokens.on_surface_variant)
                    .child(i18n.tr(MessageId::SubagentsStreamUnavailable, &[])),
            );
            for (label, text) in [
                (MessageId::SubagentsTask, &reply.task),
                (MessageId::SubagentsOutput, &reply.final_output),
            ] {
                if let Some(text) = text {
                    stream = stream
                        .child(
                            div()
                                .text_size(theme::typography::LABEL_MEDIUM.size)
                                .text_color(tokens.on_surface_variant)
                                .child(i18n.tr(label, &[])),
                        )
                        .child(markdown::render_shared(
                            format!("{id}-{}", label.key()),
                            text.clone().into(),
                            &tokens,
                            mono.clone(),
                        ));
                }
            }
        }
    }
    stream.into_any_element()
}
