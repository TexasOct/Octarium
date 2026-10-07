#[cfg(test)]
use super::CloseProgress;
#[cfg(test)]
use super::TimelineScrollState;
use super::{
    ClosePhase, ComposerMode, DEFAULT_STOP_GRACE, PresentationState, RuntimeAttachError,
    RuntimeLease, RuntimeSlot, SessionResource,
};
use super::{CloseRequest, CloseStateError, Instant, StopDirective};
use super::{
    ConversationDrafts, ConversationState, PathBuf, RuntimeState, SessionId, SessionSummary,
};
#[cfg(test)]
use std::time::Duration;

impl SessionResource {
    /// Creates the retained state for one session tab.
    pub(crate) fn new(mut summary: SessionSummary) -> Self {
        summary.name = crate::domain::session::catalog::explicit_name(summary.name.as_deref());
        summary.name_display = summary
            .name
            .as_deref()
            .map(|s| std::sync::Arc::from(crate::domain::session::catalog::display_title(s)));
        Self {
            settings: Default::default(),
            summary,
            runtime: RuntimeSlot::default(),
            conversation: ConversationState::default(),
            transcript_revision: super::TranscriptRevision::default(),
            presentation: PresentationState::default(),
            #[cfg(test)]
            scroll: TimelineScrollState::default(),
            close: ClosePhase::Open,
            workspace_preparation: None,
            stop_grace: DEFAULT_STOP_GRACE,
        }
    }

    #[cfg(test)]
    pub(crate) fn with_stop_grace(mut self, grace: Duration) -> Self {
        self.stop_grace = grace;
        self
    }

    /// Owner identity of this resource. Events for another identity are rejected.
    pub(crate) fn session_id(&self) -> &SessionId {
        &self.summary.id
    }

    /// Lightweight catalog summary: name, runtime state, last activity, badge.
    pub(crate) fn summary(&self) -> &SessionSummary {
        &self.summary
    }

    /// Renames the session. The stable [`SessionId`] and workspace root cannot
    /// be changed through this resource.
    pub(crate) fn set_name(&mut self, name: Option<String>) {
        self.summary.name = crate::domain::session::catalog::explicit_name(name.as_deref());
        self.summary.name_display = self
            .summary
            .name
            .as_deref()
            .map(|s| std::sync::Arc::from(crate::domain::session::catalog::display_title(s)));
    }

    pub(crate) fn cache_first_message(
        &mut self,
        message: &crate::domain::session::message::NormalizedMessage,
    ) {
        if self.summary.first_message.is_none() {
            self.summary.first_message = crate::domain::session::catalog::first_user_text(message)
                .map(|s| std::sync::Arc::from(crate::domain::session::catalog::display_title(&s)));
        }
    }

    /// Records the transcript file backing this session.
    pub(crate) fn set_session_file(&mut self, session_file: Option<PathBuf>) {
        self.summary.session_file = session_file;
    }

    /// Sets or clears the unread catalog badge.
    #[cfg(test)]
    pub(crate) fn set_unread_activity(&mut self, unread: bool) {
        self.summary.unread_activity = unread;
    }

    /// Records the last observed activity timestamp for the catalog.
    #[cfg(test)]
    pub(crate) fn set_last_activity(&mut self, last_activity: u64) {
        self.summary.last_activity = last_activity;
    }

    /// True when a submitted prompt uses steering/follow-up delivery and its
    /// matching draft slot. Startup blocks close, but before a turn begins its
    /// first prompt still uses plain delivery and the prompt draft.
    pub(crate) fn uses_queue_drafts(&self) -> bool {
        self.summary.runtime_state.blocks_archive()
            && !matches!(self.summary.runtime_state, RuntimeState::Starting)
    }

    /// Process generation currently attached to this resource.
    pub(crate) fn runtime_generation(&self) -> Option<u64> {
        self.runtime.lease().map(|lease| lease.generation())
    }

    pub(crate) fn has_runtime(&self) -> bool {
        self.runtime.attached
    }

    pub(crate) fn runtime_state(&self) -> &RuntimeState {
        &self.summary.runtime_state
    }

    /// Records an externally observed runtime state, such as a shell-level
    /// command failure, without touching conversation state.
    pub(crate) fn set_runtime_state(&mut self, state: RuntimeState) {
        self.summary.runtime_state = state;
    }

    /// Attaches the generation returned by the runtime supervisor.
    ///
    /// One resource owns at most one live runtime, so a second attach is an
    /// error rather than a restart. This is what keeps reopening an existing
    /// session on the focus path. A pending close decision also refuses a new
    /// runtime: the caller must cancel or confirm the close first.
    pub(crate) fn attach_runtime(
        &mut self,
        generation: u64,
    ) -> Result<RuntimeLease, RuntimeAttachError> {
        if self.workspace_switch_prepared() {
            return Err(RuntimeAttachError::Closing);
        }
        match self.close {
            ClosePhase::Closed => return Err(RuntimeAttachError::Disposed),
            ClosePhase::Decision { .. } | ClosePhase::Stopping { .. } => {
                return Err(RuntimeAttachError::Closing);
            }
            ClosePhase::ForceStopping { .. } => {
                return Err(RuntimeAttachError::Closing);
            }
            ClosePhase::Open => {}
        }
        if self.runtime.attached {
            return Err(RuntimeAttachError::AlreadyAttached {
                generation: self.runtime.generation,
            });
        }
        if generation <= self.runtime.latest {
            return Err(RuntimeAttachError::StaleGeneration {
                generation,
                latest: self.runtime.latest,
            });
        }
        self.runtime = RuntimeSlot {
            generation,
            attached: true,
            latest: generation,
        };
        self.settings.invalidate_runtime();
        self.transcript_revision.retire();
        self.summary.runtime_state = RuntimeState::Starting;
        Ok(RuntimeLease { generation })
    }

    /// Forgets the attached runtime after the process is gone.
    ///
    /// Only detaches when `lease` still names the attached generation, so a
    /// completion for a superseded runtime cannot detach its replacement. The
    /// generation high-water mark is kept so late events from the old runtime
    /// still fail the generation check.
    #[cfg(test)]
    pub(crate) fn detach_runtime(&mut self, lease: RuntimeLease) -> bool {
        if self.runtime.attached && self.runtime.generation == lease.generation {
            self.runtime.attached = false;
            self.transcript_revision.retire();
            true
        } else {
            false
        }
    }

    /// Normalized conversation projection of this session.
    pub(crate) fn conversation(&self) -> &ConversationState {
        &self.conversation
    }

    pub(crate) fn conversation_mut(&mut self) -> &mut ConversationState {
        self.transcript_revision.invalidate();
        &mut self.conversation
    }

    pub(crate) fn transcript_revision(&self) -> &super::TranscriptRevision {
        &self.transcript_revision
    }

    /// Per-session composer drafts. These live in the conversation projection,
    /// so this is a convenience accessor rather than a second copy.
    pub(crate) fn drafts(&self) -> &ConversationDrafts {
        &self.conversation.drafts
    }

    pub(crate) fn drafts_mut(&mut self) -> &mut ConversationDrafts {
        &mut self.conversation.drafts
    }

    /// Marks this session as the mounted foreground tab, or as a retained
    /// background tab.
    ///
    /// Activating clears the unread badge. Deactivating never touches the
    /// runtime, drafts, queues, or scroll state.
    pub(crate) fn set_active(&mut self, active: bool) {
        self.presentation.set_active(active);
        if active {
            self.summary.unread_activity = false;
        }
    }

    #[cfg(test)]
    pub(crate) fn is_active(&self) -> bool {
        self.presentation.is_active()
    }

    pub(crate) fn composer_mode(&self) -> ComposerMode {
        self.presentation.composer_mode()
    }

    pub(crate) fn set_composer_mode(&mut self, mode: ComposerMode) {
        self.presentation.set_composer_mode(mode);
    }

    pub(crate) fn is_expanded(&self, item_id: &str) -> bool {
        self.presentation.is_expanded(item_id)
    }

    pub(crate) fn set_expanded(&mut self, item_id: impl Into<String>, expanded: bool) {
        self.presentation.set_expanded(item_id, expanded);
    }

    /// Whether heavy, presentation-only conversation work is warranted.
    ///
    /// An inactive or closing resource keeps applying model updates without
    /// mounting its conversation view.
    pub(crate) fn mounts_conversation(&self) -> bool {
        self.presentation.is_active()
            && matches!(self.close, ClosePhase::Open | ClosePhase::Decision { .. })
    }

    #[cfg(test)]
    pub(crate) fn scroll(&self) -> &TimelineScrollState {
        &self.scroll
    }

    #[cfg(test)]
    pub(crate) fn scroll_mut(&mut self) -> &mut TimelineScrollState {
        &mut self.scroll
    }

    /// True while this session owns work that a close must not silently drop.
    ///
    /// Covers runtime states that block archive and conversation work: queued
    /// prompts, a pending extension dialog, and queued/running/waiting
    /// activities.
    pub(crate) fn has_active_work(&self) -> bool {
        self.settings.operation.is_some()
            || self.settings.catalog_loading
            || self.summary.runtime_state.blocks_archive()
            || !self.conversation.is_idle()
    }
}

impl SessionResource {
    pub(crate) fn close_phase(&self) -> ClosePhase {
        self.close
    }

    #[cfg(test)]
    pub(crate) fn is_disposed(&self) -> bool {
        matches!(self.close, ClosePhase::Closed)
    }

    /// Asks to close this session tab.
    ///
    /// A session with neither a runtime nor active work releases immediately. A
    /// session with active work records a pending decision and changes nothing
    /// else, so a later [`Self::cancel_close`] restores exactly the
    /// pre-request state. An idle session that still owns a live process gets a
    /// generation-bearing release directive instead of an immediate release:
    /// the caller stops that generation and acknowledges with
    /// [`Self::note_stopped`], and the resource keeps ownership until then.
    /// An idle close never prompts the user.
    ///
    pub(crate) fn request_close(&mut self, now: Instant) -> CloseRequest {
        match self.close {
            ClosePhase::Open => {
                if self.has_active_work() {
                    self.close = ClosePhase::Decision {
                        generation: self.runtime.lease().map(|lease| lease.generation()),
                    };
                    CloseRequest::AwaitDecision
                } else if let Some(lease) = self.runtime.lease() {
                    let generation = lease.generation();
                    self.close = ClosePhase::Stopping {
                        generation,
                        deadline: now + self.stop_grace,
                    };
                    self.summary.runtime_state = RuntimeState::Stopping;
                    CloseRequest::ReleaseRuntime { generation }
                } else {
                    self.close = ClosePhase::Closed;
                    CloseRequest::ReleaseImmediately
                }
            }
            ClosePhase::Decision { .. } | ClosePhase::Stopping { .. } | ClosePhase::Closed => {
                CloseRequest::AlreadyClosing
            }
            ClosePhase::ForceStopping { .. } => CloseRequest::AlreadyClosing,
        }
    }

    /// Withdraws a pending Stop and Close / Cancel decision.
    ///
    /// Returns true when a decision was pending. The runtime, drafts, queues,
    /// scroll state, and runtime generation are untouched either way.
    pub(crate) fn cancel_close(&mut self) -> bool {
        match self.close {
            ClosePhase::Decision { .. } => {
                self.close = ClosePhase::Open;
                true
            }
            ClosePhase::Open | ClosePhase::Stopping { .. } | ClosePhase::Closed => false,
            ClosePhase::ForceStopping { .. } => false,
        }
    }

    /// Accepts Stop and Close; the controller schedules bounded shutdown.
    ///
    /// The stop directive is built from the lease the resource holds right now,
    /// not from the generation cached when the decision was recorded. A process
    /// that exited during the decision therefore releases without a stop
    /// command aimed at a generation that is already gone.
    pub(crate) fn confirm_stop_and_close(
        &mut self,
        now: Instant,
    ) -> Result<StopDirective, CloseStateError> {
        match self.close {
            ClosePhase::Decision { .. } => match self.runtime.lease() {
                Some(lease) => {
                    let generation = lease.generation();
                    self.close = ClosePhase::Stopping {
                        generation,
                        deadline: now + self.stop_grace,
                    };
                    self.summary.runtime_state = RuntimeState::Stopping;
                    Ok(StopDirective::Stop { generation })
                }
                None => {
                    self.close = ClosePhase::Closed;
                    Ok(StopDirective::ReleaseImmediately)
                }
            },
            ClosePhase::Stopping { .. } => Ok(StopDirective::AlreadyStopping),
            ClosePhase::ForceStopping { .. } => Ok(StopDirective::AlreadyStopping),
            ClosePhase::Open => Err(CloseStateError::NoDecisionPending),
            ClosePhase::Closed => Err(CloseStateError::Released),
        }
    }

    /// Reports whether the graceful deadline elapsed in isolated tests.
    #[cfg(test)]
    pub(crate) fn poll_close(&mut self, now: Instant) -> CloseProgress {
        match self.close {
            ClosePhase::Stopping {
                generation,
                deadline,
            } => {
                if now >= deadline {
                    self.close = ClosePhase::ForceStopping { generation };
                    CloseProgress::ForceStopRequired { generation }
                } else {
                    CloseProgress::Stopping {
                        remaining: deadline.saturating_duration_since(now),
                    }
                }
            }
            ClosePhase::ForceStopping { generation } => {
                CloseProgress::ForceStopRequired { generation }
            }
            ClosePhase::Closed => CloseProgress::Released,
            ClosePhase::Open | ClosePhase::Decision { .. } => CloseProgress::NotClosing,
        }
    }

    /// Records that the owned runtime stopped, graceful or forced.
    ///
    /// `generation` must match the generation the close is waiting on. A
    /// completion for any other generation is ignored, so a stale callback
    /// cannot close, or detach, a replacement runtime. Returns true once the
    /// resource is released and the caller may remove the tab and drop it.
    pub(crate) fn note_stopped(&mut self, generation: u64) -> bool {
        let matches_pending = match self.close {
            ClosePhase::Stopping {
                generation: pending,
                ..
            } => pending == generation,
            ClosePhase::ForceStopping {
                generation: pending,
            } => pending == generation,
            ClosePhase::Open | ClosePhase::Decision { .. } | ClosePhase::Closed => false,
        };
        if !matches_pending {
            return false;
        }
        self.close = ClosePhase::Closed;
        self.runtime.attached = false;
        self.transcript_revision.retire();
        true
    }
}
