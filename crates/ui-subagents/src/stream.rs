//! Read-only child conversation rendering, without a SessionResource or submit path.
// Removed with the GPUI renderer (2026-11-09): the canonical child-transcript
// view module is kept as reference source (`stream/canonical.rs`), not compiled.
//
// pub(crate) mod canonical;
// ---- gpui_kit imports (removed with the GPUI renderer, 2026-11-09) ----
// use gpui_kit::{
//     AnyElement, App, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
//     StatefulInteractiveElement as _, Styled as _, TestSupportExt as _,
//     base::SelectableText,
//     component::{ActiveTheme as _, StyledExt as _},
//     div,
//     prelude::FluentBuilder as _,
// };
use octarium_domain::session::subagents::{
    InspectionMessage,
    observation::{InspectProducer, ObservationInspection},
};
// ---- markdown view helper (removed with the GPUI renderer, 2026-11-09) ----
// use octarium_ui_text::markdown;

/// Streams `Debug` output directly into a hasher.
pub struct DebugDigest<'a, H>(&'a mut H);
impl<H: std::hash::Hasher> std::fmt::Write for DebugDigest<'_, H> {
    fn write_str(&mut self, text: &str) -> std::fmt::Result {
        self.0.write(text.as_bytes());
        Ok(())
    }
}

/// Change-detection key for a retained child transcript.
///
/// This previously used `format!("{batch:?}:{live:?}")`, which allocated a
/// copy of the whole child history on every render and then kept that copy as
/// the transcript's revision key. The same Debug bytes now stream into two
/// independent hashers: equal content still yields an equal key, while the
/// retained key is 32 hex characters and the temporary is never materialized.
/// Two hashers make an undetected content change practically impossible.
pub fn evidence_key(value: &impl std::fmt::Debug) -> String {
    use std::{fmt::Write as _, hash::Hasher as _};
    let mut first = std::collections::hash_map::DefaultHasher::new();
    let mut second = std::collections::hash_map::DefaultHasher::new();
    first.write(b"child-evidence:first");
    second.write(b"child-evidence:second");
    let _ = write!(DebugDigest(&mut first), "{value:?}");
    let _ = write!(DebugDigest(&mut second), "{value:?}");
    format!("{:016x}{:016x}", first.finish(), second.finish())
}

/// Canonical history plus live producer projections, as one content key.
pub fn history_evidence(
    batch: &octarium_domain::session::history::HistoryBatch,
    live: &[octarium_domain::session::subagents::observation::ObservationStreamMessage],
) -> String {
    evidence_key(&(batch, live))
}

/// Bounded producer messages used by the non-canonical fallback.
pub fn messages_evidence(messages: &[InspectionMessage]) -> String {
    evidence_key(&messages)
}

/// Render inputs derived once when an inspection is adopted.
///
/// The child conversation used to rebuild the live projection vector and the
/// whole-history content digest inside its render function, so every frame
/// re-cloned the live messages and re-hashed the entire history. Both are pure
/// functions of the adopted inspections, so they are computed here instead.
#[derive(Default)]
pub struct ChildEvidenceCache {
    /// Live producer projections for the observed inspection, in adoption order.
    pub live: Vec<octarium_domain::session::subagents::observation::ObservationStreamMessage>,
    /// Revision key for the canonical history plus those live projections; empty
    /// when neither source supplies a history batch.
    pub history_key: String,
    /// Canonical-only revision; token updates must not replay history.
    pub canonical_key: String,
    pub task_entry_id: Option<String>,
    /// The same live projections as bounded producer messages, used when the
    /// conversation renders without canonical history.
    pub messages: Vec<InspectionMessage>,
    /// Revision key includes the full live identities and commit receipts.
    pub messages_key: String,
    /// Revision key for the reply's own message list (no live stream).
    pub reply_messages_key: String,
    pub unrecovered_content_loss: bool,
}

impl ChildEvidenceCache {
    /// Derive canonical history and live projections from the observed inspection.
    pub fn derive(observed: Option<&ObservationInspection>) -> Self {
        let live = observed.map(live_projections).unwrap_or_default();
        let messages = observed.map(live_messages).unwrap_or_default();
        let batch = observed
            .and_then(|reply| reply.history.as_ref().zip(reply.reply.history.as_ref()))
            .map(|(batch, _)| batch);
        let task_entry_id = observed
            .and_then(|reply| reply.reply.stream.as_ref())
            .and_then(|stream| stream.task_entry_id.clone())
            .or_else(|| {
                observed
                    .and_then(|reply| reply.reply.history.as_ref())
                    .and_then(|history| history.task_entry_id.clone())
            });
        Self {
            unrecovered_content_loss: observed.is_some_and(has_unrecovered_content_loss),
            task_entry_id: task_entry_id.clone(),
            canonical_key: batch
                .map(|batch| evidence_key(&(batch, &task_entry_id)))
                .unwrap_or_default(),
            history_key: batch
                .map(|batch| history_evidence(batch, &live))
                .unwrap_or_default(),
            messages_key: evidence_key(&live),
            reply_messages_key: observed
                .map(|reply| messages_evidence(&reply.reply.messages))
                .unwrap_or_default(),
            live,
            messages,
        }
    }
}

// ---- view imports + render_subagent_stream/render_uncaptured_body/render_observed_body (removed
// with the GPUI renderer, 2026-11-09) ---- use crate::{
//     domain::settings::locale::SupportedLocale,
//     i18n::{I18n, message::MessageId},
//     theme,
// };

// /// Render only producer-returned child evidence using the conversation's Markdown
// /// implementation. The caller owns scrolling, freshness, refresh and exact steering.
// /// Plain transcript fallbacks stay literal; they are never inferred message JSON.
// pub fn render_subagent_stream(
//     id: &str,
//     inspection: &ObservationInspection,
//     locale: SupportedLocale,
//     cx: &App,
// ) -> AnyElement {
//     let mut i18n = I18n::new(locale);
//     let errors = [
//         ("execution-error", inspection.reply.execution_error.clone()),
//         (
//             "content-loss",
//             has_unrecovered_content_loss(inspection)
//                 .then(|| i18n.tr(MessageId::SubagentsTranscriptLoss, &[])),
//         ),
//         (
//             "inspection-error",
//             inspection.reply.error.as_ref().map(|e| e.message.clone()),
//         ),
//         (
//             "transcript-error",
//             inspection
//                 .reply
//                 .field_errors
//                 .as_ref()
//                 .and_then(|e| e.transcript.clone()),
//         ),
//         (
//             "output-error",
//             inspection
//                 .reply
//                 .field_errors
//                 .as_ref()
//                 .and_then(|e| e.output.clone()),
//         ),
//         (
//             "history-error",
//             inspection
//                 .reply
//                 .history
//                 .as_ref()
//                 .and_then(|h| h.error.clone()),
//         ),
//     ];
//     div()
//         .v_flex()
//         .flex_1()
//         .min_h_0()
//         .min_w_0()
//         .children(errors.into_iter().filter_map(|(kind, error)| {
//             error.map(|error| {
//                 div()
//                     .id(format!("{id}-{kind}"))
//                     .test_support()
//                     .min_w_0()
//                     .flex_shrink_0()
//                     .text_sm()
//                     .text_color(theme::MaterialTokens::current(cx).error)
//                     .aria_label(error.clone())
//                     .child(error)
//             })
//         }))
//         .child(render_observed_body(id, inspection, locale, cx))
//         .into_any_element()
// }

// /// Plugin previews are not conversation evidence. Without capture or typed history there is no
// /// conversation to render, and its preview text is never mirrored as one.
// fn render_uncaptured_body(id: &str, locale: SupportedLocale, cx: &App) -> AnyElement {
//     let tokens = theme::MaterialTokens::current(cx);
//     div()
//         .id(format!("{id}-uncaptured"))
//         .test_support()
//         .v_flex()
//         .w_full()
//         .flex_1()
//         .min_h_0()
//         .min_w_0()
//         .text_sm()
//         .text_color(tokens.on_surface_variant)
//         .child(I18n::new(locale).tr(MessageId::SubagentsCaptureUnavailable, &[]))
//         .into_any_element()
// }

// /// Retained agent windows own their error chrome separately.
// pub(crate) fn render_observed_body(
//     id: &str,
//     inspection: &ObservationInspection,
//     locale: SupportedLocale,
//     cx: &App,
// ) -> AnyElement {
//     // A plugin reply describes status unless it carries typed child records.
//     // Its preview blocks are never a conversation, so a plugin reply without
//     // records shows the explicit unavailable state instead.
//     let captured = inspection.reply.evidence_producer() == InspectProducer::Capture;
//     if !captured && inspection.reply.history.is_none() {
//         return render_uncaptured_body(id, locale, cx);
//     }
//     if let Some(batch) = &inspection.history {
//         let live = live_projections(inspection);
//         return canonical::ChildEvidence {
//             id: format!("{id}:{:?}", inspection.reply.target),
//             batch: batch.clone(),
//             evidence: history_evidence(batch, &live),
//             history_key: evidence_key(&(
//                 batch,
//                 inspection
//                     .reply
//                     .stream
//                     .as_ref()
//                     .and_then(|stream| stream.task_entry_id.as_ref()),
//             )),
//             task_entry_id: inspection
//                 .reply
//                 .stream
//                 .as_ref()
//                 .and_then(|stream| stream.task_entry_id.clone()),
//             live,
//             locale,
//         }
//         .into_any_element();
//     }
//     if inspection.reply.stream.is_some() {
//         let batch = octarium_domain::session::history::HistoryBatch {
//             entries: vec![],
//             leaf_id: None,
//             usage: None,
//             hooks: vec![],
//             hook_retention: None,
//         };
//         let live = live_projections(inspection);
//         return canonical::ChildEvidence {
//             id: format!("{id}:{:?}", inspection.reply.target),
//             evidence: history_evidence(&batch, &live),
//             history_key: history_evidence(&batch, &[]),
//             task_entry_id: inspection
//                 .reply
//                 .stream
//                 .as_ref()
//                 .and_then(|stream| stream.task_entry_id.clone()),
//             batch,
//             live,
//             locale,
//         }
//         .into_any_element();
//     }
//     let live = live_messages(inspection);
//     render_stream(
//         id,
//         StreamEvidence {
//             messages: if inspection.reply.stream.is_some() {
//                 &live
//             } else {
//                 &inspection.reply.messages
//             },
//             transcript: inspection.reply.transcript.as_deref(),
//             task: inspection.reply.task.as_deref(),
//             final_output: inspection.reply.final_output.as_deref(),
//         },
//         locale,
//         cx,
//     )
// }

/// Canonical record IDs alone reconcile temporary messages. Completion and the
/// advisory cursor do not prove a message has appeared in the adopted batch.
pub fn live_messages(inspection: &ObservationInspection) -> Vec<InspectionMessage> {
    live_projections(inspection)
        .iter()
        .filter(|message| {
            message.canonical_id.as_deref().is_none_or(|id| {
                !inspection.history.as_ref().is_some_and(|batch| {
                    batch
                        .entries
                        .iter()
                        .any(|entry| entry.meta.id.as_deref() == Some(id))
                })
            })
        })
        .map(|message| InspectionMessage {
            normalized: message.normalized.clone(),
            raw_message: message.raw_message.clone(),
            tool_event: message.tool_event.clone(),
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

pub fn live_projections(
    inspection: &ObservationInspection,
) -> Vec<octarium_domain::session::subagents::observation::ObservationStreamMessage> {
    if inspection.reply.evidence_producer() == InspectProducer::Plugin {
        return vec![];
    }
    let Some(stream) = &inspection.reply.stream else {
        return vec![];
    };
    // Keep commit receipts through adoption so the shared renderer can preserve
    // disclosure identity. It suppresses rows whose actual record is in history.
    // Delegated tasks are real user messages too. Keep them in the stream;
    // inspector prompt visibility is a separate presentation policy.
    stream.messages.clone()
}

/// A native history read can win the race with the producer's commit adapter.
/// Keep the last coherent batch until a newer capture receipt supplies record
/// identities. Never infer a join from content, completion, or the cursor.
pub fn coherent_inspection(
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
    let adopted = active_history_ids(previous.and_then(|p| p.history.as_ref()));
    let incoming_ids = active_history_ids(incoming.history.as_ref());
    let unidentified_new_record = incoming
        .history
        .as_ref()
        .into_iter()
        .flat_map(|batch| batch.entries.iter())
        .filter(|entry| {
            entry
                .meta
                .id
                .as_deref()
                .is_some_and(|id| incoming_ids.contains(id))
        })
        .filter(|entry| entry.meta.raw["type"] == "message")
        .filter_map(|entry| entry.meta.id.as_deref())
        .any(|id| !adopted.contains(id) && !known.contains(id));
    if !same_session || (uncommitted && unidentified_new_record) {
        result.history = previous.and_then(|p| p.history.clone());
    }
    result
}

/// Loss is a property of unrepresented evidence, not a historical sticky flag.
/// Only the adopted batch's real IDs (never the advisory cursor) recover it.
pub fn has_unrecovered_content_loss(inspection: &ObservationInspection) -> bool {
    let Some(loss) = inspection
        .reply
        .stream
        .as_ref()
        .and_then(|s| s.content_loss.as_ref())
    else {
        return false;
    };
    if loss.unidentified {
        return true;
    }
    let adopted = active_history_ids(inspection.history.as_ref());
    loss.canonical_ids
        .iter()
        .any(|id| !adopted.contains(id.as_str()))
}

pub fn active_history_ids(
    batch: Option<&octarium_domain::session::history::HistoryBatch>,
) -> std::collections::HashSet<&str> {
    let mut adopted = std::collections::HashSet::new();
    if let Some(batch) = batch {
        let by_id: std::collections::HashMap<_, _> = batch
            .entries
            .iter()
            .filter_map(|entry| entry.meta.id.as_deref().map(|id| (id, entry)))
            .collect();
        let mut next = batch.leaf_id.as_deref();
        while let Some(id) = next {
            let Some(entry) = by_id.get(id) else {
                break;
            };
            if !adopted.insert(id) {
                break;
            }
            next = entry.meta.parent_id.as_deref();
        }
    }
    adopted
}

// ---- StreamEvidence / render_stream / TaskEvidence (removed with the GPUI renderer, 2026-11-09)
// ---- struct StreamEvidence<'a> {
//     messages: &'a [InspectionMessage],
//     transcript: Option<&'a str>,
//     task: Option<&'a str>,
//     final_output: Option<&'a str>,
// }

// fn render_stream(
//     id: &str,
//     reply: StreamEvidence<'_>,
//     locale: SupportedLocale,
//     cx: &App,
// ) -> AnyElement {
//     if !reply.messages.is_empty() {
//         return div()
//             .id("agent-stream-content")
//             .test_support()
//             .v_flex()
//             .w_full()
//             .flex_1()
//             .min_h_0()
//             .min_w_0()
//             .child(canonical::ChildMessages {
//                 id: id.to_owned(),
//                 messages: reply.messages.to_vec(),
//                 locale,
//             })
//             .into_any_element();
//     }
//     let tokens = theme::MaterialTokens::current(cx);
//     let mono = cx.theme().mono_font_family.clone();
//     let mut i18n = I18n::new(locale);
//     let mut stream = div()
//         .id("agent-stream-content")
//         .test_support()
//         .v_flex()
//         .w_full()
//         .min_w_0()
//         .gap(theme::spacing::MD);
//     if reply.messages.is_empty() {
//         if let Some(transcript) = &reply.transcript {
//             stream = stream.child(SelectableText::new(
//                 SharedString::from(format!("{id}-transcript")),
//                 (*transcript).to_owned(),
//             ));
//         } else {
//             stream = stream.child(
//                 div()
//                     .text_color(tokens.on_surface_variant)
//                     .child(i18n.tr(MessageId::SubagentsStreamUnavailable, &[])),
//             );
//             for (label, text) in [
//                 (MessageId::SubagentsTask, &reply.task),
//                 (MessageId::SubagentsOutput, &reply.final_output),
//             ] {
//                 if let Some(text) = text {
//                     if label == MessageId::SubagentsTask {
//                         stream = stream.child(TaskEvidence {
//                             id: format!("{id}-task"),
//                             text: (*text).to_owned(),
//                             locale,
//                         });
//                         continue;
//                     }
//                     stream = stream
//                         .child(
//                             div()
//                                 .text_size(theme::typography::LABEL_MEDIUM.size)
//                                 .text_color(tokens.on_surface_variant)
//                                 .child(i18n.tr(label, &[])),
//                         )
//                         .child(markdown::render_shared(
//                             format!("{id}-{}", label.key()),
//                             (*text).into(),
//                             &tokens,
//                             mono.clone(),
//                         ));
//                 }
//             }
//         }
//     }
//     stream.into_any_element()
// }

// /// Retains disclosure without parsing or rewriting the producer's task text.
// #[derive(gpui_kit::IntoElement)]
// struct TaskEvidence {
//     id: String,
//     text: String,
//     locale: SupportedLocale,
// }
// impl gpui_kit::RenderOnce for TaskEvidence {
//     fn render(self, window: &mut gpui_kit::Window, cx: &mut App) -> impl IntoElement {
//         let expanded = window.use_keyed_state(self.id.clone(), cx, |_, _| false);
//         let mut i18n = I18n::new(self.locale);
//         let tokens = theme::MaterialTokens::current(cx);
//         let copy = self.text.clone();
//         let toggle = expanded.clone();
//         div()
//             .v_flex()
//             .min_w_0()
//             .child(
//                 div()
//                     .h_flex()
//                     .flex_wrap()
//                     .gap_1()
//                     .min_w_0()
//                     .child(
//                         octarium_component::controls::quiet_action("child-task-disclosure")
//                             .icon(if *expanded.read(cx) {
//                                 gpui_kit::component::IconName::ChevronDown
//                             } else {
//                                 gpui_kit::component::IconName::ChevronRight
//                             })
//                             .label(i18n.tr(MessageId::SubagentsTask, &[]))
//                             .compact()
//                             .on_click(move |_, _, cx| {
//                                 toggle.update(cx, |open, cx| {
//                                     *open = !*open;
//                                     cx.notify();
//                                 })
//                             }),
//                     )
//                     .child(
//                         octarium_component::clipboard::CopyButton::new(
//                             "child-task-copy",
//                             Some(copy.into()),
//                             i18n.tr(MessageId::SubagentsCopy, &[]),
//                         )
//                         .caption(i18n.tr(MessageId::SubagentsCopy, &[])),
//                     ),
//             )
//             .when(*expanded.read(cx), |body| {
//                 body.child(markdown::render_shared(
//                     format!("{}-source", self.id),
//                     self.text.into(),
//                     &tokens,
//                     cx.theme().mono_font_family.clone(),
//                 ))
//             })
//     }
// }

// ---- evidence_tests (GPUI) (removed with the GPUI renderer, 2026-11-09) ----
// #[cfg(test)]
// mod evidence_tests {
//     use octarium_domain::session::subagents::{InspectionMessage, InspectionMessageKind};
//     use serde_json::json;

//     use super::*;

//     fn batch(text: &str) -> octarium_domain::session::history::HistoryBatch {
//         octarium_pi::history::entry::decode_history_batch(json!({
//             "leafId": "m1",
//             "entries": [{
//                 "type": "message",
//                 "id": "m1",
//                 "parentId": null,
//                 "message": {"role": "assistant", "content": text}
//             }]
//         }))
//     }

//     fn message(text: &str) -> InspectionMessage {
//         InspectionMessage {
//             normalized: None,
//             raw_message: None,
//             tool_event: None,
//             tool_call_id: None,
//             content: None,
//             phase: None,
//             role: "assistant".into(),
//             kind: InspectionMessageKind::Text,
//             text: text.into(),
//             name: None,
//             is_error: None,
//         }
//     }

//     fn assert_key(key: &str) {
//         assert_eq!(key.len(), 32, "the retained key is two 64-bit digests");
//         assert!(key.chars().all(|character| character.is_ascii_hexdigit()));
//     }

//     #[test]
//     fn history_evidence_is_compact_equal_for_equal_content_and_changes_with_text() {
//         let first = history_evidence(&batch("first answer"), &[]);
//         assert_key(&first);
//         assert_eq!(
//             first,
//             history_evidence(&batch("first answer"), &[]),
//             "equal history must keep one revision key"
//         );
//         assert_ne!(
//             first,
//             history_evidence(&batch("second answer"), &[]),
//             "changed history must produce a new key"
//         );
//     }

//     #[test]
//     fn large_child_history_keeps_a_constant_size_evidence_key() {
//         let mut entries = Vec::new();
//         for index in 0..40 {
//             entries.push(json!({
//                 "type": "message",
//                 "id": format!("m{index}"),
//                 "parentId": if index == 0 { serde_json::Value::Null } else { json!(format!("m{}",
// index - 1)) },                 "message": {"role": "assistant", "content": format!("row {index}
// ").repeat(256)}             }));
//         }
//         let batch = octarium_pi::history::entry::decode_history_batch(json!({
//             "leafId": "m39",
//             "entries": entries
//         }));
//         // The removed key was `format!("{batch:?}")`, roughly the whole history.
//         assert!(format!("{batch:?}").len() > 100_000);
//         let key = history_evidence(&batch, &[]);
//         assert_key(&key);
//         let mut changed = Vec::new();
//         for index in 0..40 {
//             changed.push(json!({
//                 "type": "message",
//                 "id": format!("m{index}"),
//                 "parentId": if index == 0 { serde_json::Value::Null } else { json!(format!("m{}",
// index - 1)) },                 "message": {"role": "assistant", "content": format!("row {index}
// ").repeat(256)}             }));
//         }
//         if let Some(serde_json::Value::Object(fields)) = changed.get_mut(39) {
//             fields.insert(
//                 "message".into(),
//                 json!({"role": "assistant", "content": "last row changed"}),
//             );
//         }
//         let changed = octarium_pi::history::entry::decode_history_batch(json!({
//             "leafId": "m39",
//             "entries": changed
//         }));
//         assert_ne!(key, history_evidence(&changed, &[]));
//         assert_eq!(history_evidence(&changed, &[]).len(), 32);
//     }

//     #[test]
//     fn message_evidence_tracks_empty_and_nonempty_producer_messages() {
//         let empty = messages_evidence(&[]);
//         assert_key(&empty);
//         assert_eq!(empty, messages_evidence(&[]));
//         assert_ne!(empty, messages_evidence(&[message("partial")]));
//         assert_eq!(
//             messages_evidence(&[message("partial")]),
//             messages_evidence(&[message("partial")])
//         );
//         assert_ne!(
//             messages_evidence(&[message("partial")]),
//             messages_evidence(&[message("partial again")])
//         );
//     }
// }

#[cfg(test)]
mod live_revision_tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn pinned_attempt_ignores_successor_records_during_live_handoff() {
        let inspection = ObservationInspection {
            reply: serde_json::from_value(json!({
                "kind":"octarium.subagents.inspect-reply","version":1,"requestId":"request","revision":1,
                "target":{"ownerSessionUuid":"owner","providerId":"pi-subagents","runId":"run","nodeId":"node","epoch":"epoch"},
                "fields":{"task":"absent","transcript":"available","output":"absent"},
                "truncated":{"task":false,"messages":0,"finalOutput":false,"transcript":false},
                "history":{"version":1,"sessionId":"child","executionLeafId":"A","entries":[],"leafId":null,
                    "truncated":{"earlier":true,"oversizedRecords":0,"malformedRecords":0,"partialRecords":0}},
                "stream":{"attempt":"attempt","sequence":1,"sessionId":"child","messages":[
                    {"key":"one","role":"assistant","kind":"text","text":"A","phase":"complete","canonicalId":"A"},
                    {"key":"two","role":"toolResult","kind":"toolResult","text":"progress","phase":"streaming"}]}
            })).unwrap(),
            history: Some(octarium_pi::history::entry::decode_history_batch(json!({"leafId":"A","entries":[
                {"type":"message","id":"A","parentId":null,"message":{"role":"assistant","content":"A"}},
                {"type":"message","id":"B","parentId":"A","message":{"role":"user","content":"resume"}}
            ]}))), source: String::new(),
        };
        assert!(coherent_inspection(None, &inspection).history.is_some());
    }

    #[test]
    fn content_loss_recovers_only_from_adopted_active_ancestry() {
        let mut inspection = ObservationInspection {
            reply: serde_json::from_value(json!({
                "kind":"octarium.subagents.inspect-reply","version":1,"requestId":"request","revision":1,
                "target":{"ownerSessionUuid":"owner","providerId":"pi-subagents","runId":"run","nodeId":"node","epoch":"epoch"},
                "fields":{"task":"absent","transcript":"available","output":"absent"},
                "truncated":{"task":false,"messages":0,"finalOutput":false,"transcript":false},
                "stream":{"attempt":"attempt","sequence":1,"sessionId":"child","committedThrough":"lost",
                    "contentLoss":{"canonicalIds":["lost"],"unidentified":false},"messages":[]}
            })).unwrap(), history: None, source: String::new(),
        };
        assert!(ChildEvidenceCache::derive(Some(&inspection)).unrecovered_content_loss);
        let entries = json!([
            {"type":"message","id":"lost","parentId":null,"message":{"role":"assistant","content":"same"}},
            {"type":"message","id":"other","parentId":null,"message":{"role":"assistant","content":"same"}}
        ]);
        inspection.history = Some(octarium_pi::history::entry::decode_history_batch(
            json!({"entries":entries,"leafId":"other"}),
        ));
        assert!(
            has_unrecovered_content_loss(&inspection),
            "equal text and abandoned branches do not recover loss"
        );
        inspection.history.as_mut().unwrap().leaf_id = Some("lost".into());
        assert!(!ChildEvidenceCache::derive(Some(&inspection)).unrecovered_content_loss);
        inspection
            .reply
            .stream
            .as_mut()
            .unwrap()
            .content_loss
            .as_mut()
            .unwrap()
            .unidentified = true;
        assert!(
            has_unrecovered_content_loss(&inspection),
            "unknown loss cannot be cleared by a cursor or terminal state"
        );
    }

    #[test]
    fn live_only_revision_includes_message_identity_and_commit_receipts() {
        let mut reply: octarium_domain::session::subagents::observation::ObservationInspectReply = serde_json::from_value(json!({
            "kind":"octarium.subagents.inspect-reply","version":1,"requestId":"request","revision":1,
            "target":{"ownerSessionUuid":"owner","providerId":"pi-subagents","runId":"run","nodeId":"node","epoch":"epoch"},
            "fields":{"task":"absent","transcript":"available","output":"absent"},
            "truncated":{"task":false,"messages":0,"finalOutput":false,"transcript":false},
            "stream":{"attempt":"attempt","sequence":1,"sessionId":"child","messages":[
                {"key":"first","role":"assistant","kind":"text","text":"same","phase":"complete"}
            ]}
        })).unwrap();
        let key =
            |reply: &octarium_domain::session::subagents::observation::ObservationInspectReply| {
                ChildEvidenceCache::derive(Some(&ObservationInspection {
                    history: None,
                    source: String::new(),
                    reply: reply.clone(),
                }))
                .messages_key
            };
        let first = key(&reply);
        reply.stream.as_mut().unwrap().messages[0].key = "second".into();
        let second = key(&reply);
        assert_ne!(first, second);
        reply.stream.as_mut().unwrap().messages[0].canonical_id = Some("record".into());
        assert_ne!(second, key(&reply));
    }
}
