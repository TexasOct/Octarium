//! Immutable transcript inputs shared by retained resources and API observations.
use crate::domain::session::projection::StreamingMessage;
use crate::domain::session::provenance::{CompletionHandoff, StreamEpoch};
use crate::domain::{ActivityItem, ConversationPhase, TimelineItem};
use minipi_api::{
    RequestId,
    history_preview::{SessionHistoryPreview, SessionHistoryPreviewSource},
};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Borrowed paint input. Saved reads never reuse canonical transcript counters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TranscriptRevision<'a> {
    Canonical(u64),
    Saved {
        request: &'a RequestId,
        source: &'a SessionHistoryPreviewSource,
    },
    NoStream,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SavedOrigin {
    request: RequestId,
    source: SessionHistoryPreviewSource,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum StoredRevision {
    Canonical(u64),
    Saved(Arc<SavedOrigin>),
    NoStream,
}

impl TranscriptRevision<'_> {
    pub(crate) fn matches(self, stored: &StoredRevision) -> bool {
        match (self, stored) {
            (Self::Canonical(value), StoredRevision::Canonical(old)) => value == *old,
            (Self::Saved { request, source }, StoredRevision::Saved(old)) => {
                *request == old.request && *source == old.source
            }
            (Self::NoStream, StoredRevision::NoStream) => true,
            _ => false,
        }
    }

    pub(crate) fn retain(self) -> StoredRevision {
        match self {
            Self::Canonical(value) => StoredRevision::Canonical(value),
            Self::Saved { request, source } => StoredRevision::Saved(Arc::new(SavedOrigin {
                request: request.clone(),
                source: source.clone(),
            })),
            Self::NoStream => StoredRevision::NoStream,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct TranscriptRead<'a> {
    pub(crate) timeline: &'a [TimelineItem],
    pub(crate) streaming: Option<&'a StreamingMessage>,
    pub(crate) streaming_hidden: bool,
    pub(crate) phase: &'a ConversationPhase,
    pub(crate) activities: &'a BTreeMap<String, ActivityItem>,
    pub(crate) sources: TranscriptRevision<'a>,
    pub(crate) stream: TranscriptRevision<'a>,
    pub(crate) active: Option<&'a StreamEpoch>,
    pub(crate) retained: Option<&'a StreamEpoch>,
    pub(crate) completed: &'a [CompletionHandoff],
    pub(crate) work_started_at: Option<std::time::Instant>,
}

impl<'a> TranscriptRead<'a> {
    pub(crate) fn from_snapshot(snapshot: &'a minipi_api::snapshots::SessionSnapshot) -> Self {
        let conversation = &snapshot.conversation;
        let revision = &snapshot.transcript;
        Self {
            timeline: &conversation.timeline,
            streaming: conversation.streaming.as_ref(),
            streaming_hidden: conversation.streaming_hidden,
            phase: &conversation.phase,
            activities: &conversation.activities,
            sources: TranscriptRevision::Canonical(revision.sources),
            stream: TranscriptRevision::Canonical(revision.stream),
            active: revision.active.as_ref(),
            retained: revision.retained.as_ref(),
            completed: &revision.completed,
            work_started_at: conversation.work_started_at,
        }
    }

    pub(crate) fn from_preview(request: &'a RequestId, preview: &'a SessionHistoryPreview) -> Self {
        let conversation = &preview.conversation;
        Self {
            timeline: &conversation.timeline,
            streaming: None,
            streaming_hidden: false,
            phase: &conversation.phase,
            activities: &conversation.activities,
            sources: TranscriptRevision::Saved {
                request,
                source: &preview.source,
            },
            stream: TranscriptRevision::NoStream,
            active: None,
            retained: None,
            completed: &[],
            work_started_at: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn from_legacy(resource: &'a crate::sessions::SessionResource) -> Self {
        let conversation = resource.conversation();
        let revision = resource.transcript_revision();
        Self {
            timeline: &conversation.timeline,
            streaming: conversation.streaming.as_ref(),
            streaming_hidden: conversation.streaming_hidden,
            phase: &conversation.phase,
            activities: &conversation.activities,
            sources: TranscriptRevision::Canonical(revision.sources),
            stream: TranscriptRevision::Canonical(revision.stream),
            active: revision.active.as_ref(),
            retained: revision.retained.as_ref(),
            completed: &revision.completed,
            work_started_at: conversation.work_started_at,
        }
    }
}
