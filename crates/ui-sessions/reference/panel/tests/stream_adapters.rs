//! Legacy backend fixtures enter stream tests through host-side adapters only.
use crate::{
    panel::presentation::{DisplayRow, Presentation},
    sessions::SessionResource,
    transcript_input::{TranscriptRead, TranscriptRevision},
};

/// Synthetic Pi fixtures must pass through their source adapter, just as wire
/// events do in production. Presentation itself never classifies tool names.
pub(crate) fn normalize_items(
    mut items: Vec<octarium_domain::TimelineItem>,
) -> Vec<octarium_domain::TimelineItem> {
    for item in &mut items {
        if let octarium_domain::TimelineItem::Message(message)
        | octarium_domain::TimelineItem::HistoryMessage(message) = item
        {
            octarium_pi::tools::annotate(message);
        }
    }
    items
}

pub(crate) fn apply_pi_event(
    resource: &mut SessionResource,
    mut event: octarium_domain::session::event::SessionEvent,
) {
    use octarium_domain::session::message::{MessageDelta, MessageRole, NormalizedMessage};
    let original = event.clone();
    match &mut event {
        octarium_domain::session::event::SessionEvent::MessageStart { message } => {
            let state = message.state;
            octarium_pi::tools::annotate(message);
            // The event adapter already supplied the live state. Canonical
            // annotation may enrich facts, but cannot settle a start receipt.
            message.state = state;
        }
        octarium_domain::session::event::SessionEvent::MessageEnd { message } => {
            octarium_pi::tools::annotate(message)
        }
        octarium_domain::session::event::SessionEvent::MessageUpdate { delta } => {
            // Native Pi supplies the full partial assistant message. Build that
            // partial for these delta-only test fixtures, then let Pi interpret
            // its own invocation vocabulary and buffered arguments.
            let mut preview = resource.conversation().clone();
            preview.apply(original);
            if let Some(stream) = preview.streaming {
                let mut partial = NormalizedMessage::new(
                    MessageRole::Assistant,
                    stream.blocks.into_values().collect(),
                    serde_json::Value::Null,
                );
                octarium_pi::tools::annotate(&mut partial);
                *delta = MessageDelta::Batch(vec![
                    delta.clone(),
                    MessageDelta::ToolPresentations(partial.tool_presentations.clone()),
                ]);
            }
        }
        _ => {}
    }
    for event in octarium_pi::tools::events(event) {
        resource.apply_session_event(event);
    }
}

pub(crate) trait LegacyTranscriptRead<'a> {
    fn from_legacy(resource: &'a SessionResource) -> Self;
}
impl<'a> LegacyTranscriptRead<'a> for TranscriptRead<'a> {
    fn from_legacy(resource: &'a SessionResource) -> Self {
        let conversation = resource.conversation();
        let revision = resource.transcript_revision();
        Self::new(
            &conversation.timeline,
            conversation.streaming.as_ref(),
            conversation.streaming_hidden,
            &conversation.phase,
            &conversation.activities,
            TranscriptRevision::Canonical(revision.sources),
            TranscriptRevision::Canonical(revision.stream),
            revision.active.as_ref(),
            revision.retained.as_ref(),
            &revision.completed,
            conversation.work_started_at,
        )
    }
}

pub(crate) trait LegacyPresentation {
    fn update(
        &mut self,
        resource: &SessionResource,
        may_form: impl Fn(&DisplayRow, &DisplayRow) -> bool,
    ) -> bool;
}
impl LegacyPresentation for Presentation {
    /// Refresh cached payloads, then form only the pairs permitted by viewport
    /// policy. Existing invalid pairs always disappear on this pass.
    fn update(
        &mut self,
        resource: &SessionResource,
        may_form: impl Fn(&DisplayRow, &DisplayRow) -> bool,
    ) -> bool {
        self.update_read(TranscriptRead::from_legacy(resource), may_form)
    }
}
