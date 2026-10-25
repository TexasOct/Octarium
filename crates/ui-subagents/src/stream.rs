//! Read-only child conversation rendering, without a SessionResource or submit path.
pub(crate) mod canonical;
use crate::{
    domain::settings::locale::SupportedLocale,
    i18n::{I18n, message::MessageId},
    theme,
};
use gpui_kit::base::SelectableText;
use gpui_kit::component::{ActiveTheme as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, div,
};
use minipi_domain::session::subagents::{
    InspectionMessage, InspectionMessageKind, observation::ObservationInspection,
};
use minipi_ui_text::markdown;

/// Render only producer-returned child evidence using the conversation's Markdown
/// implementation. The caller owns scrolling, freshness, refresh and exact steering.
/// Plain transcript fallbacks stay literal; they are never inferred message JSON.
pub fn render_subagent_stream(
    id: &str,
    inspection: &ObservationInspection,
    locale: SupportedLocale,
    cx: &App,
) -> AnyElement {
    if let Some(batch) = &inspection.history {
        let canonical = canonical::ChildEvidence {
            id: format!("{id}:{:?}", inspection.reply.target),
            batch: batch.clone(),
            evidence: serde_json::to_string(&inspection.reply.history).expect("history JSON"),
            locale,
        }
        .into_any_element();
        let live = live_messages(inspection);
        return div()
            .v_flex()
            .min_w_0()
            .child(canonical)
            .when(!live.is_empty(), |body| {
                body.child(render_messages(id, &live, locale, cx))
            })
            .into_any_element();
    }
    let live = live_messages(inspection);
    render_stream(
        id,
        StreamEvidence {
            messages: if inspection.reply.stream.is_some() {
                &live
            } else {
                &inspection.reply.messages
            },
            transcript: inspection.reply.transcript.as_deref(),
            task: inspection.reply.task.as_deref(),
            final_output: inspection.reply.final_output.as_deref(),
        },
        locale,
        cx,
    )
}

/// Canonical record IDs alone reconcile temporary messages. Completion and the
/// advisory cursor do not prove a message has appeared in the adopted batch.
pub(crate) fn live_messages(inspection: &ObservationInspection) -> Vec<InspectionMessage> {
    live_projections(inspection)
        .iter()
        .map(|message| InspectionMessage {
            role: message.role.clone(),
            kind: message.kind,
            text: message.text.clone(),
            name: message.name.clone(),
            is_error: Some(message.is_error),
        })
        .collect()
}

pub(crate) fn live_projections(
    inspection: &ObservationInspection,
) -> Vec<minipi_domain::session::subagents::observation::ObservationStreamMessage> {
    let Some(stream) = &inspection.reply.stream else {
        return vec![];
    };
    let ids: std::collections::HashSet<_> = inspection
        .history
        .as_ref()
        .into_iter()
        .flat_map(|batch| batch.entries.iter())
        .filter_map(|entry| entry.meta.id.as_deref())
        .collect();
    stream
        .messages
        .iter()
        .filter(|message| {
            message
                .canonical_id
                .as_deref()
                .is_none_or(|id| !ids.contains(id))
        })
        .cloned()
        .collect()
}

/// A native history read can win the race with the producer's commit adapter.
/// Keep the last coherent batch until a newer capture receipt supplies record
/// identities. Never infer a join from content, completion, or the cursor.
pub(crate) fn coherent_inspection(
    previous: Option<&ObservationInspection>,
    incoming: &ObservationInspection,
) -> ObservationInspection {
    let mut result = incoming.clone();
    let Some(stream) = &incoming.reply.stream else {
        return result;
    };
    let same_session = incoming
        .reply
        .history
        .as_ref()
        .and_then(|h| h.session_id.as_deref())
        == Some(stream.session_id.as_str());
    let previous = previous.filter(|p| {
        p.reply.target == incoming.reply.target
            && p.reply
                .stream
                .as_ref()
                .is_some_and(|old| old.session_id == stream.session_id)
    });
    let uncommitted = stream.messages.iter().any(|m| m.canonical_id.is_none());
    let known: std::collections::HashSet<_> = stream
        .messages
        .iter()
        .filter_map(|m| m.canonical_id.as_deref())
        .collect();
    let adopted: std::collections::HashSet<_> = previous
        .and_then(|p| p.history.as_ref())
        .into_iter()
        .flat_map(|batch| batch.entries.iter())
        .filter_map(|entry| entry.meta.id.as_deref())
        .collect();
    let unidentified_new_record = incoming
        .history
        .as_ref()
        .into_iter()
        .flat_map(|batch| batch.entries.iter())
        .filter(|entry| entry.meta.raw["type"] == "message")
        .filter_map(|entry| entry.meta.id.as_deref())
        .any(|id| !adopted.contains(id) && !known.contains(id));
    if !same_session || (uncommitted && unidentified_new_record) {
        result.history = previous.and_then(|p| p.history.clone());
    }
    result
}

pub(crate) fn render_messages(
    id: &str,
    messages: &[InspectionMessage],
    locale: SupportedLocale,
    cx: &App,
) -> AnyElement {
    render_stream(
        id,
        StreamEvidence {
            messages,
            transcript: None,
            task: None,
            final_output: None,
        },
        locale,
        cx,
    )
}

struct StreamEvidence<'a> {
    messages: &'a [InspectionMessage],
    transcript: Option<&'a str>,
    task: Option<&'a str>,
    final_output: Option<&'a str>,
}

fn render_stream(
    id: &str,
    reply: StreamEvidence<'_>,
    locale: SupportedLocale,
    cx: &App,
) -> AnyElement {
    let tokens = theme::MaterialTokens::current(cx);
    let mono = cx.theme().mono_font_family.clone();
    let mut i18n = I18n::new(locale);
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
        let content = row.w_full().into_any_element();
        stream = stream.child(content);
    }
    if reply.messages.is_empty() {
        if let Some(transcript) = &reply.transcript {
            stream = stream.child(SelectableText::new(
                SharedString::from(format!("{id}-transcript")),
                (*transcript).to_owned(),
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
                            (*text).into(),
                            &tokens,
                            mono.clone(),
                        ));
                }
            }
        }
    }
    stream.into_any_element()
}

/// Legacy replies pass the same request/run/child correlation before rendering.
pub(crate) fn render_legacy_stream(
    id: &str,
    inspection: &minipi_domain::session::subagents::SubagentInspection,
    locale: SupportedLocale,
    cx: &App,
) -> AnyElement {
    if let Some(batch) = &inspection.history {
        return canonical::ChildEvidence {
            id: format!(
                "{id}:{:?}:{:?}",
                inspection.reply.async_id, inspection.reply.child_id
            ),
            batch: batch.clone(),
            evidence: format!("{batch:?}"),
            locale,
        }
        .into_any_element();
    }
    render_stream(
        id,
        StreamEvidence {
            messages: &inspection.reply.messages,
            transcript: None,
            task: inspection.reply.task.as_deref(),
            final_output: inspection.reply.final_output.as_deref(),
        },
        locale,
        cx,
    )
}
