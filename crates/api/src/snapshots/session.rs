//! Retained session, opening, editor and queue projections.
use octarium_domain::{ConversationSnapshot, SessionSummary};

use super::settings::SettingsSnapshot;
use crate::{
    identity::{EditorTextVersion, ExtensionRequestVersion, QueueItemId, RuntimeLease, SessionKey},
    session::SessionReadState,
};

#[derive(Clone, Debug, PartialEq)]
pub struct OpeningSnapshot {
    pub incarnation: u64,
    pub history_loading: bool,
    pub history_error: Option<crate::BackendError>,
    pub source_revision: u64,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditorTextObservation {
    pub lease: RuntimeLease,
    pub version: EditorTextVersion,
    pub text: String,
}
/// Implemented input operations of this session's immutable agent owner.
/// These observations drive presentation; Backend revalidates every operation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct InputCapabilities {
    pub queue_steering: bool,
    pub queue_follow_up: bool,
    pub compaction: bool,
    pub command_targets: bool,
    pub queue_resume: bool,
    pub model_switch: bool,
    pub thinking_levels: bool,
}

impl InputCapabilities {
    pub fn new(queue_steering: bool, queue_follow_up: bool, compaction: bool) -> Self {
        Self {
            queue_steering,
            queue_follow_up,
            compaction,
            command_targets: false,
            queue_resume: false,
            model_switch: false,
            thinking_levels: false,
        }
    }
    pub fn with_settings(mut self, model_switch: bool, thinking_levels: bool) -> Self {
        self.model_switch = model_switch;
        self.thinking_levels = thinking_levels;
        self
    }
    pub fn with_queue_resume(mut self, supported: bool) -> Self {
        self.queue_resume = supported;
        self
    }
    pub fn with_command_targets(mut self, supported: bool) -> Self {
        self.command_targets = supported;
        self
    }
}

/// Complete current-lease command replacement. Version is observation order,
/// not authority to execute a command or a settings revision.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct SessionCommandInventory {
    pub version: u64,
    pub commands: Vec<crate::queries::SessionCommand>,
}
impl SessionCommandInventory {
    pub fn new(version: u64, commands: Vec<crate::queries::SessionCommand>) -> Self {
        Self { version, commands }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SessionSnapshot {
    pub key: SessionKey,
    pub summary: SessionSummary,
    pub opening: Option<OpeningSnapshot>,
    pub generation: Option<u64>,
    /// None means no profile evidence, not permission to use optional operations.
    pub input_capabilities: Option<InputCapabilities>,
    /// Pending requests belong only to this snapshot's exact runtime generation.
    pub permissions: Vec<octarium_domain::session::permission::PermissionRequest>,
    /// Last expired permission request in this generation, retained through exit
    /// so coalesced observers can display timeout feedback exactly once.
    pub permission_timeout: Option<(u64, String)>,
    /// None is undiscovered, distinct from a known empty command list.
    pub commands: Option<SessionCommandInventory>,
    /// A canonical session-close or nonterminal workspace-release capture is
    /// retained. This is an observation; mutations still validate authority.
    pub transition_prepared: bool,
    /// Eligibility token for the conversation's current blocking dialog.
    pub extension_request_version: Option<ExtensionRequestVersion>,
    /// Latest accepted editor intent; Some(empty) is an observed clear.
    pub editor_text: Option<EditorTextObservation>,
    pub revision: u64,
    pub transcript: octarium_domain::session::provenance::TranscriptSnapshot,
    /// Backend projection excludes unsubmitted client drafts.
    pub conversation: ConversationSnapshot,
    /// Observer-only historical coverage. None means a complete source inventory.
    /// Controls, permissions, drafts and runtime authority are never inferred from this window.
    pub reading_window: Option<ReadingWindow>,
    /// Service-persisted read position. This is not client-local progress.
    pub read_state: SessionReadState,
    pub settings: SettingsSnapshot,
    pub runtime: octarium_domain::RuntimeState,
    pub queue: Vec<QueueItemSnapshot>,
    /// None is unobserved/remote-owned, not proof that a paused queue is running.
    pub queue_state: Option<octarium_domain::session::queue::QueueState>,
}
impl SessionSnapshot {
    /// Contiguous observer window over the historical timeline.
    ///
    /// Retains a suffix of `timeline_limit` items plus only the activity and
    /// history metadata referenced by that suffix. Payload size does not
    /// shorten the window or exclude an individual retained entry. The reading
    /// marker is present even for an empty suffix: it is not evidence that the
    /// source conversation is empty. Controls, permissions and runtime
    /// authority are copied unchanged; only historical coverage narrows.
    pub fn windowed(&self, timeline_limit: usize) -> Self {
        let source = &self.conversation;
        // Build from an empty history instead of cloning then clearing it.
        let mut body = ConversationSnapshot::from(
            &octarium_domain::session::projection::ConversationState::default(),
        );
        macro_rules! keep {
            ($($field:ident),* $(,)?) => {
                $(body.$field = source.$field.clone();)*
            };
        }
        keep!(
            suspended_streams,
            hook_retention,
            plan,
            work_started_at,
            streaming,
            streaming_hidden,
            steering_queue,
            follow_up_queue,
            pending_extension_request,
            pending_extension_deadline,
            extension_statuses,
            extension_widgets,
            subagents,
            subagent_observation,
            subagent_protocol_error,
            session_liveness,
            subagent_status_uncertain,
            extension_title,
            phase,
            last_entry_id,
            leaf_id,
            current_provider,
            current_model,
            current_thinking_level,
            context_tokens,
            usage,
            observation_watermark
        );
        // Retain a contiguous suffix by item count only.
        let start = source.timeline.len().saturating_sub(timeline_limit);
        body.timeline = source.timeline[start..].to_vec();
        body.timeline_sequences = source
            .timeline_sequences
            .iter()
            .skip(start)
            .copied()
            .collect();
        let mut transcript = self.transcript.clone();
        transcript.completed = transcript
            .completed
            .iter()
            .filter(|handoff| handoff.timeline_index >= start)
            .map(|handoff| {
                let mut retained = handoff.clone();
                retained.timeline_index -= start;
                retained
            })
            .collect();
        // Metadata for retained entries only; native append-order pages remain separate.
        let ids: std::collections::HashSet<_> = body
            .timeline
            .iter()
            .filter_map(|item| match item {
                octarium_domain::TimelineItem::Message(message)
                | octarium_domain::TimelineItem::HistoryMessage(message) => {
                    message.source_entry_id.as_deref()
                }
                octarium_domain::TimelineItem::Compaction(item) => item.producer_id(),
                _ => None,
            })
            .collect();
        body.history_entries = source
            .history_entries
            .iter()
            .filter(|entry| entry.id.as_deref().is_some_and(|id| ids.contains(id)))
            .map(|entry| {
                octarium_domain::session::history::EntryMeta::without_raw(
                    entry.id.clone(),
                    entry.parent_id.clone(),
                    entry.timestamp.clone(),
                )
            })
            .collect();
        // Completed activities stay only while referenced by the retained suffix;
        // their outputs are not byte-truncated. Live work stays observable.
        for (id, activity) in &source.activities {
            let live = matches!(
                activity.state,
                octarium_domain::session::activity::ActivityState::Queued
                    | octarium_domain::session::activity::ActivityState::Running
                    | octarium_domain::session::activity::ActivityState::WaitingForInput
            );
            let referenced = body.timeline.iter().any(|item| match item {
                octarium_domain::TimelineItem::Message(message)
                | octarium_domain::TimelineItem::HistoryMessage(message) => {
                    message.tool_call_id.as_ref() == Some(id)
                        || message.blocks.iter().any(|block| {
                            matches!(block, octarium_domain::session::message::ContentBlock::ToolCall { id: call, .. } if call == id)
                        })
                }
                _ => false,
            });
            if !live && !referenced {
                continue;
            }
            body.activities.insert(id.clone(), activity.clone());
        }
        body.tool_timings = source
            .tool_timings
            .iter()
            .filter(|(id, _)| body.activities.contains_key(*id))
            .map(|(id, timing)| (id.clone(), timing.clone()))
            .collect();
        let omitted = source
            .history_entries
            .len()
            .saturating_sub(body.history_entries.len())
            .saturating_add(source.hidden_history_entries.len());
        Self {
            conversation: body,
            transcript,
            reading_window: Some(ReadingWindow {
                timeline_start: start as u64,
                omitted_entries: omitted as u64,
            }),
            ..self.clone()
        }
    }
}

/// Explicitly incomplete historical reading; never a reducer replacement or absence proof.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadingWindow {
    pub timeline_start: u64,
    pub omitted_entries: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct QueueItemSnapshot {
    pub item: QueueItemId,
    pub mode: crate::commands::PromptMode,
    pub text: String,
    pub image_count: usize,
    /// Observed full-inventory/lifecycle eligibility; commands revalidate it.
    pub mutable: bool,
}
