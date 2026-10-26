//! Read-only child conversation rendering, without a SessionResource or submit path.
pub(crate) mod canonical;
use gpui_kit::{
    AnyElement, App, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    Styled as _, TestSupportExt as _,
    base::SelectableText,
    component::{ActiveTheme as _, StyledExt as _},
    div,
    prelude::FluentBuilder as _,
};
use minipi_domain::session::subagents::{InspectionMessage, observation::ObservationInspection};
use minipi_ui_text::markdown;

use crate::{
    domain::settings::locale::SupportedLocale,
    i18n::{I18n, message::MessageId},
    theme,
};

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
        let live = live_projections(inspection);
        return canonical::ChildEvidence {
            id: format!("{id}:{:?}", inspection.reply.target),
            batch: batch.clone(),
            evidence: format!("{batch:?}:{live:?}"),
            live,
            locale,
        }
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
            tool_call_id: message.tool_call_id.clone(),
            content: message.content.clone(),
            phase: Some(message.phase),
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
    if !reply.messages.is_empty() {
        return div()
            .id("agent-stream-content")
            .test_support()
            .v_flex()
            .w_full()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .child(canonical::ChildMessages {
                id: id.to_owned(),
                messages: reply.messages.to_vec(),
                locale,
            })
            .into_any_element();
    }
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
                    if label == MessageId::SubagentsTask {
                        stream = stream.child(TaskEvidence {
                            id: format!("{id}-task"),
                            text: (*text).to_owned(),
                            locale,
                        });
                        continue;
                    }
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
            live: Vec::new(),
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

/// Retains disclosure without parsing or rewriting the producer's task text.
#[derive(gpui_kit::IntoElement)]
struct TaskEvidence {
    id: String,
    text: String,
    locale: SupportedLocale,
}
impl gpui_kit::RenderOnce for TaskEvidence {
    fn render(self, window: &mut gpui_kit::Window, cx: &mut App) -> impl IntoElement {
        let expanded = window.use_keyed_state(self.id.clone(), cx, |_, _| false);
        let mut i18n = I18n::new(self.locale);
        let tokens = theme::MaterialTokens::current(cx);
        let copy = self.text.clone();
        let toggle = expanded.clone();
        div()
            .v_flex()
            .min_w_0()
            .child(
                div()
                    .h_flex()
                    .flex_wrap()
                    .gap_1()
                    .min_w_0()
                    .child(
                        minipi_component::controls::quiet_action("child-task-disclosure")
                            .icon(if *expanded.read(cx) {
                                gpui_kit::component::IconName::ChevronDown
                            } else {
                                gpui_kit::component::IconName::ChevronRight
                            })
                            .label(i18n.tr(MessageId::SubagentsTask, &[]))
                            .compact()
                            .on_click(move |_, _, cx| {
                                toggle.update(cx, |open, cx| {
                                    *open = !*open;
                                    cx.notify();
                                })
                            }),
                    )
                    .child(
                        minipi_component::controls::quiet_action("child-task-copy")
                            .icon(gpui_kit::component::IconName::Copy)
                            .label(i18n.tr(MessageId::SubagentsCopy, &[]))
                            .compact()
                            .on_click(move |_, _, cx| {
                                cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(
                                    copy.clone(),
                                ))
                            }),
                    ),
            )
            .when(*expanded.read(cx), |body| {
                body.child(markdown::render_shared(
                    format!("{}-source", self.id),
                    self.text.into(),
                    &tokens,
                    cx.theme().mono_font_family.clone(),
                ))
            })
    }
}
