//! Retained client presentation for one service-owned session.
//! Observations are immutable API values; only drafts and presentation mutate here.

use client::ClientPresentation;
use octarium_api::snapshots::{SessionSnapshot, SettingsSnapshot};
pub use octarium_domain::session::presentation::{
    ClosePhase, CloseRequest, ComposerMode, StopDirective,
};
use octarium_domain::session::{DraftMode, PromptImage};

use crate::domain::{
    ConversationDrafts, ConversationSnapshot, RuntimeState, SessionId, SessionSummary,
};

pub(super) mod client;
#[cfg(test)]
pub(crate) use crate::transcript_input::StoredRevision;
pub(crate) use crate::transcript_input::TranscriptRead;
mod observation;
pub(crate) use observation::TypedObservation;

/// Selects retained view behavior without changing Backend execution ownership.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SessionsViewPolicy {
    #[default]
    Live,
    ReadOnlySavedHistory,
}

#[cfg(test)]
pub(crate) mod fixture;

#[derive(Debug)]
pub struct SessionResource {
    presentation: ClientPresentation,
    typed_observation: Option<TypedObservation>,
    typed_close_phase: ClosePhase,
    // Draft-owner lifetime receipts survive controller/consumer replacement.
    adopted_queue_recoveries: Vec<octarium_api::commands::QueueRecoveryKey>,
    draft_loading: bool,
    #[cfg(not(test))]
    active_renders: std::cell::Cell<usize>,
    #[cfg(test)]
    performance: std::rc::Rc<crate::test_support::performance::PerformanceCounters>,
}

impl SessionResource {
    pub(crate) fn transcript_read(&self) -> Option<TranscriptRead<'_>> {
        self.presentation.transcript_read()
    }

    pub(crate) fn transcript_parts_mut(
        &mut self,
    ) -> Option<(TranscriptRead<'_>, &mut std::collections::HashSet<String>)> {
        self.presentation.transcript_parts_mut()
    }

    pub(crate) fn new(summary: SessionSummary) -> Self {
        Self::with_view_policy(summary, SessionsViewPolicy::Live)
    }

    pub(crate) fn with_view_policy(summary: SessionSummary, policy: SessionsViewPolicy) -> Self {
        Self {
            presentation: ClientPresentation::new(summary, policy),
            typed_observation: None,
            typed_close_phase: ClosePhase::Open,
            adopted_queue_recoveries: Vec::new(),
            draft_loading: false,
            #[cfg(not(test))]
            active_renders: Default::default(),
            #[cfg(test)]
            performance: std::rc::Rc::default(),
        }
    }

    /// Actual active panel render invocations for this retained UI resource.
    pub fn active_render_count(&self) -> usize {
        #[cfg(test)]
        {
            self.performance.active_renders.get()
        }
        #[cfg(not(test))]
        {
            self.active_renders.get()
        }
    }

    pub(crate) fn record_active_render(&self) {
        let next = self.active_render_count() + 1;
        #[cfg(test)]
        self.performance.active_renders.set(next);
        #[cfg(not(test))]
        self.active_renders.set(next);
    }

    pub fn close_phase(&self) -> ClosePhase {
        self.typed_close_phase
    }

    /// Local close presentation; this schedules no execution or release.
    pub(crate) fn present_backend_close(&mut self, phase: ClosePhase) {
        self.typed_close_phase = phase;
    }

    pub(crate) fn session_id(&self) -> &SessionId {
        &self.summary().id
    }

    pub fn summary(&self) -> &SessionSummary {
        self.presentation.summary()
    }

    pub(crate) fn snapshot(&self) -> Option<&SessionSnapshot> {
        self.presentation.snapshot()
    }

    /// None is real initial loading, before the first service observation.
    pub fn conversation(&self) -> Option<&ConversationSnapshot> {
        self.presentation.conversation()
    }

    pub fn is_read_only_history(&self) -> bool {
        self.presentation.is_read_only_history()
    }

    pub fn settings(&self) -> Option<&SettingsSnapshot> {
        self.snapshot().map(|snapshot| &snapshot.settings)
    }

    pub(crate) fn permissions(&self) -> &[octarium_domain::session::permission::PermissionRequest] {
        self.snapshot()
            .map_or(&[], |snapshot| snapshot.permissions.as_slice())
    }

    pub fn drafts(&self) -> &ConversationDrafts {
        self.presentation.drafts()
    }

    pub(crate) fn drafts_mut(&mut self) -> &mut ConversationDrafts {
        self.presentation.drafts_mut()
    }

    pub(crate) fn drafts_ready(&self) -> bool {
        !self.draft_loading
    }

    pub(crate) fn begin_draft_loading(&mut self) {
        self.draft_loading = true;
        self.presentation.begin_draft_loading();
    }

    pub(crate) fn hydrate_drafts(&mut self, document: &octarium_api::SessionDraft) {
        self.presentation.hydrate_drafts(document.drafts().clone());
        self.adopted_queue_recoveries = document.imported().to_vec();
        self.draft_loading = false;
    }

    pub(crate) fn draft_imports(&self) -> &[octarium_api::QueueRecoveryKey] {
        &self.adopted_queue_recoveries
    }

    /// A commit can retain older proofs not present in its replacement. Adopt
    /// their stable order without losing imports made while that IO was pending.
    pub(crate) fn reconcile_draft_imports(
        &mut self,
        retained: &[octarium_api::QueueRecoveryKey],
    ) -> bool {
        let mut imported = retained.to_vec();
        for receipt in &self.adopted_queue_recoveries {
            if !imported.contains(receipt) {
                imported.push(receipt.clone());
            }
        }
        if imported == self.adopted_queue_recoveries {
            return false;
        }
        self.adopted_queue_recoveries = imported;
        true
    }

    pub(crate) fn has_adopted_queue_recovery(
        &self,
        key: &octarium_api::commands::QueueRecoveryKey,
    ) -> bool {
        self.adopted_queue_recoveries.contains(key)
    }

    pub(crate) fn record_adopted_queue_recovery(
        &mut self,
        key: octarium_api::commands::QueueRecoveryKey,
    ) {
        if !self.has_adopted_queue_recovery(&key) {
            self.adopted_queue_recoveries.push(key);
        }
    }

    pub(crate) fn draft_images(&self, mode: DraftMode) -> &[PromptImage] {
        self.drafts().draft_images(mode)
    }

    pub(crate) fn set_draft_images(&mut self, mode: DraftMode, images: Vec<PromptImage>) {
        self.drafts_mut().set_draft_images(mode, images);
    }

    pub fn set_draft(&mut self, mode: DraftMode, text: String) {
        self.drafts_mut().set_draft(mode, text);
    }

    pub(crate) fn set_active(&mut self, active: bool) {
        self.presentation.set_active(active);
    }

    pub fn is_active(&self) -> bool {
        self.presentation.is_active()
    }

    pub(crate) fn composer_mode(&self) -> ComposerMode {
        match self.presentation.composer_mode() {
            DraftMode::FollowUp => ComposerMode::FollowUp,
            DraftMode::Prompt | DraftMode::Steer => ComposerMode::Steer,
        }
    }

    pub(crate) fn set_composer_mode(&mut self, mode: ComposerMode) {
        self.presentation.set_composer_mode(match mode {
            ComposerMode::Steer => DraftMode::Steer,
            ComposerMode::FollowUp => DraftMode::FollowUp,
        });
    }

    pub(crate) fn is_expanded(&self, item: &str) -> bool {
        self.presentation.is_expanded(item)
    }

    pub(crate) fn set_expanded(&mut self, item: impl Into<String>, expanded: bool) {
        self.presentation.set_expanded(item, expanded);
    }

    pub fn mounts_conversation(&self) -> bool {
        self.is_active()
            && (self.snapshot().is_some() || self.is_read_only_history())
            && matches!(
                self.close_phase(),
                ClosePhase::Open | ClosePhase::Decision { .. }
            )
    }

    /// Runtime generation from the last service observation adopted by this view.
    pub fn runtime_generation(&self) -> Option<u64> {
        self.snapshot().and_then(|snapshot| snapshot.generation)
    }

    #[cfg(test)]
    pub(crate) fn has_runtime(&self) -> bool {
        self.runtime_generation().is_some()
    }

    /// Observed close/release preparation; callers still revalidate mutations.
    pub fn transition_prepared(&self) -> bool {
        self.snapshot()
            .is_some_and(|snapshot| snapshot.transition_prepared)
    }

    pub(crate) fn runtime_state(&self) -> &RuntimeState {
        &self.summary().runtime_state
    }

    pub(crate) fn delivery(&self) -> crate::input_policy::Delivery {
        let settings_blocked = self.settings().is_some_and(|settings| {
            settings.operation.is_some()
                || settings.failure.as_ref().is_some_and(|failure| {
                    matches!(
                        failure.code,
                        octarium_api::ErrorCode::SynchronizationFailed
                            | octarium_api::ErrorCode::UnknownOutcome
                    )
                })
        });
        crate::input_policy::resolve(
            self.runtime_state(),
            match self.composer_mode() {
                ComposerMode::Steer => DraftMode::Steer,
                ComposerMode::FollowUp => DraftMode::FollowUp,
            },
            self.snapshot()
                .and_then(|snapshot| snapshot.input_capabilities),
            self.snapshot().is_some_and(|snapshot| {
                snapshot.queue_state.is_some()
                    && snapshot
                        .queue
                        .iter()
                        .any(|item| item.mode == octarium_api::commands::PromptMode::FollowUp)
            }),
            self.is_read_only_history()
                || !self.drafts_ready()
                || self.transition_prepared()
                || !matches!(self.close_phase(), ClosePhase::Open)
                || settings_blocked,
        )
    }

    /// Revalidate the current lease's negotiated policy. A disconnected draft
    /// can stage images for the original input's automatic connection; Backend
    /// must discover and validate them before sending. An attached session with
    /// a missing policy still fails closed, never using a retired observation.
    pub(crate) fn validate_input(
        &self,
        text: &str,
        images: &[octarium_domain::session::PromptImage],
    ) -> Result<(), octarium_domain::session::prompt::PromptInputError> {
        use octarium_domain::session::prompt::{CommandTarget, PromptInputError, targeted_command};
        if let Some(target) =
            targeted_command(text).map_err(|_| PromptInputError::CommandTargetInvalid)?
        {
            if target.target() == CommandTarget::Application {
                // The panel's application-command owner validates this route
                // before ordinary submission. Backend/adapters reject it if a
                // caller bypasses that owner; presentation must not disable its Send.
                return Ok(());
            }
            if !self.supports_command_targets() {
                return Err(PromptInputError::CommandTargetUnsupported);
            }
            let current = self
                .snapshot()
                .zip(
                    self.typed_observation()
                        .and_then(|observation| observation.lease.as_ref()),
                )
                .filter(|(snapshot, lease)| {
                    snapshot.key == lease.session && snapshot.generation == Some(lease.generation)
                });
            if !current
                .and_then(|(snapshot, _)| snapshot.commands.as_ref())
                .is_some_and(|inventory| {
                    inventory
                        .commands
                        .iter()
                        .any(|command| command.name == target.name())
                })
            {
                return Err(PromptInputError::CommandUnavailable);
            }
        }
        let Some(settings) = self.settings() else {
            return Ok(());
        };
        let input = settings
            .confirmed_lease
            .as_ref()
            .and(settings.session_settings.as_ref())
            .and_then(|facts| facts.input);
        match input {
            Some(policy) => policy.validate(text, images),
            None if settings.session_settings_required
                && !images.is_empty()
                && self.runtime_generation().is_some() =>
            {
                Err(PromptInputError::DiscoveryRequired)
            }
            None => Ok(()),
        }
    }

    pub(crate) fn supports_command_targets(&self) -> bool {
        self.snapshot()
            .and_then(|snapshot| snapshot.input_capabilities)
            .is_some_and(|capabilities| capabilities.command_targets)
    }

    pub(crate) fn supports_compaction(&self) -> bool {
        self.snapshot()
            .and_then(|snapshot| snapshot.input_capabilities)
            .is_some_and(|capabilities| capabilities.compaction)
    }

    pub(crate) fn images_available(&self) -> bool {
        if !self.drafts_ready() {
            return false;
        }
        let Some(settings) = self.settings() else {
            return true;
        };
        settings
            .confirmed_lease
            .as_ref()
            .and(settings.session_settings.as_ref())
            .and_then(|facts| facts.input)
            .map_or(
                !settings.session_settings_required || self.runtime_generation().is_none(),
                |policy| policy.images,
            )
    }

    pub(crate) fn uses_queue_drafts(&self) -> bool {
        self.delivery().slot != DraftMode::Prompt
    }

    pub fn has_active_work(&self) -> bool {
        self.has_work_to_stop()
            || (!self.is_read_only_history()
                && self
                    .settings()
                    .is_some_and(|settings| settings.catalog_loading))
    }

    /// Read-only catalog/history loading does not require approval to stop a turn.
    pub(crate) fn has_work_to_stop(&self) -> bool {
        if self.is_read_only_history() {
            return false;
        }
        self.settings()
            .is_some_and(|settings| settings.operation.is_some())
            || self.runtime_state().blocks_archive()
            || self
                .conversation()
                .is_some_and(|conversation| !conversation.is_idle())
    }

    pub fn has_retained_work(&self) -> bool {
        if self.is_read_only_history() {
            return false;
        }
        self.has_active_work()
            || self
                .conversation()
                .is_some_and(ConversationSnapshot::has_retained_extension_work)
    }

    #[cfg(test)]
    pub(crate) fn is_disposed(&self) -> bool {
        matches!(self.close_phase(), ClosePhase::Closed)
    }

    #[cfg(test)]
    pub(crate) fn performance(
        &self,
    ) -> std::rc::Rc<crate::test_support::performance::PerformanceCounters> {
        self.performance.clone()
    }
}

#[cfg(test)]
pub(crate) use crate::test_support::performance::RenderSample;

/// Read-only presentation probes for dependent feature crates' tests.
#[cfg(any(test, feature = "test-support"))]
impl SessionResource {
    pub fn test_composer_mode(&self) -> ComposerMode {
        self.composer_mode()
    }

    pub fn test_is_expanded(&self, item: &str) -> bool {
        self.is_expanded(item)
    }
}
