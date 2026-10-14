//! Immutable transcript inputs shared by retained resources and API observations.
use crate::domain::session::projection::StreamingMessage;
use crate::domain::session::provenance::{CompletionHandoff, StreamEpoch};
use crate::domain::{ActivityItem, ConversationPhase, TimelineItem};
use std::collections::BTreeMap;

#[derive(Clone, Copy)]
pub(in crate::ui::sessions) struct TranscriptRead<'a> {
    pub(in crate::ui::sessions) timeline: &'a [TimelineItem],
    pub(in crate::ui::sessions) streaming: Option<&'a StreamingMessage>,
    pub(in crate::ui::sessions) streaming_hidden: bool,
    pub(in crate::ui::sessions) phase: &'a ConversationPhase,
    pub(in crate::ui::sessions) activities: &'a BTreeMap<String, ActivityItem>,
    pub(in crate::ui::sessions) sources: u64,
    pub(in crate::ui::sessions) stream: u64,
    pub(in crate::ui::sessions) active: Option<&'a StreamEpoch>,
    pub(in crate::ui::sessions) retained: Option<&'a StreamEpoch>,
    pub(in crate::ui::sessions) completed: &'a [CompletionHandoff],
}

impl<'a> TranscriptRead<'a> {
    // Typed opening adoption is a later increment; this constructor defines its
    // borrowed rendering boundary without activating a second resource owner.
    #[allow(dead_code)]
    pub(in crate::ui::sessions) fn from_snapshot(
        snapshot: &'a minipi_api::snapshots::SessionSnapshot,
    ) -> Self {
        let conversation = &snapshot.conversation;
        let revision = &snapshot.transcript;
        Self {
            timeline: &conversation.timeline,
            streaming: conversation.streaming.as_ref(),
            streaming_hidden: conversation.streaming_hidden,
            phase: &conversation.phase,
            activities: &conversation.activities,
            sources: revision.sources,
            stream: revision.stream,
            active: revision.active.as_ref(),
            retained: revision.retained.as_ref(),
            completed: &revision.completed,
        }
    }

    pub(in crate::ui::sessions) fn from_legacy(
        resource: &'a crate::sessions::SessionResource,
    ) -> Self {
        let conversation = resource.conversation();
        let revision = resource.transcript_revision();
        Self {
            timeline: &conversation.timeline,
            streaming: conversation.streaming.as_ref(),
            streaming_hidden: conversation.streaming_hidden,
            phase: &conversation.phase,
            activities: &conversation.activities,
            sources: revision.sources,
            stream: revision.stream,
            active: revision.active.as_ref(),
            retained: revision.retained.as_ref(),
            completed: &revision.completed,
        }
    }
}
