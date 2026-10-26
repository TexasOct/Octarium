//! Borrowed stream inputs and retained revision identity, independent of the host.
use std::{collections::BTreeMap, sync::Arc};

use minipi_api::{
    RequestId,
    history_preview::{SessionHistoryPreview, SessionHistoryPreviewSource},
};

use crate::domain::{
    ActivityItem, ConversationPhase, TimelineItem,
    session::{
        projection::StreamingMessage,
        provenance::{CompletionHandoff, StreamEpoch},
    },
};

/// Borrowed paint input. Saved reads never reuse canonical transcript counters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TranscriptRevision<'a> {
    Canonical(u64),
    Child {
        identity: &'a str,
        evidence: &'a str,
    },
    Saved {
        request: &'a RequestId,
        source: &'a SessionHistoryPreviewSource,
    },
    NoStream,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct SavedOrigin {
    request: RequestId,
    source: SessionHistoryPreviewSource,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoredRevision {
    Canonical(u64),
    Child {
        identity: Arc<str>,
        evidence: Arc<str>,
    },
    Saved(Arc<SavedOrigin>),
    NoStream,
}

impl TranscriptRevision<'_> {
    pub fn matches(self, stored: &StoredRevision) -> bool {
        match (self, stored) {
            (
                Self::Child { identity, evidence },
                StoredRevision::Child {
                    identity: old_identity,
                    evidence: old_evidence,
                },
            ) => identity == old_identity.as_ref() && evidence == old_evidence.as_ref(),
            (Self::Canonical(value), StoredRevision::Canonical(old)) => value == *old,
            (Self::Saved { request, source }, StoredRevision::Saved(old)) => {
                *request == old.request && *source == old.source
            }
            (Self::NoStream, StoredRevision::NoStream) => true,
            _ => false,
        }
    }

    pub fn retain(self) -> StoredRevision {
        match self {
            Self::Child { identity, evidence } => StoredRevision::Child {
                identity: identity.into(),
                evidence: evidence.into(),
            },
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
#[non_exhaustive]
pub struct TranscriptRead<'a> {
    pub timeline: &'a [TimelineItem],
    pub streaming: Option<&'a StreamingMessage>,
    pub streaming_hidden: bool,
    pub phase: &'a ConversationPhase,
    pub activities: &'a BTreeMap<String, ActivityItem>,
    pub tool_timings:
        Option<&'a BTreeMap<String, minipi_domain::session::activity::ObservedToolTiming>>,
    pub sources: TranscriptRevision<'a>,
    pub stream: TranscriptRevision<'a>,
    pub active: Option<&'a StreamEpoch>,
    pub retained: Option<&'a StreamEpoch>,
    pub completed: &'a [CompletionHandoff],
    pub work_started_at: Option<std::time::Instant>,
}

impl<'a> TranscriptRead<'a> {
    pub fn from_snapshot(snapshot: &'a minipi_api::snapshots::SessionSnapshot) -> Self {
        let conversation = &snapshot.conversation;
        let revision = &snapshot.transcript;
        Self {
            timeline: &conversation.timeline,
            streaming: conversation.streaming.as_ref(),
            streaming_hidden: conversation.streaming_hidden,
            phase: &conversation.phase,
            activities: &conversation.activities,
            tool_timings: Some(&conversation.tool_timings),
            sources: TranscriptRevision::Canonical(revision.sources),
            stream: TranscriptRevision::Canonical(revision.stream),
            active: revision.active.as_ref(),
            retained: revision.retained.as_ref(),
            completed: &revision.completed,
            work_started_at: conversation.work_started_at,
        }
    }

    pub fn from_preview(request: &'a RequestId, preview: &'a SessionHistoryPreview) -> Self {
        let conversation = &preview.conversation;
        Self {
            timeline: &conversation.timeline,
            streaming: None,
            streaming_hidden: false,
            phase: &conversation.phase,
            activities: &conversation.activities,
            tool_timings: None,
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
}

impl<'a> TranscriptRead<'a> {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        timeline: &'a [TimelineItem],
        streaming: Option<&'a StreamingMessage>,
        streaming_hidden: bool,
        phase: &'a ConversationPhase,
        activities: &'a BTreeMap<String, ActivityItem>,
        sources: TranscriptRevision<'a>,
        stream: TranscriptRevision<'a>,
        active: Option<&'a StreamEpoch>,
        retained: Option<&'a StreamEpoch>,
        completed: &'a [CompletionHandoff],
        work_started_at: Option<std::time::Instant>,
    ) -> Self {
        Self {
            timeline,
            streaming,
            streaming_hidden,
            phase,
            activities,
            tool_timings: None,
            sources,
            stream,
            active,
            retained,
            completed,
            work_started_at,
        }
    }
}
