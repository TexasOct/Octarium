//! Session-scoped command and query dispatch for the local service.
//!
//! Every arm here performs real work over the composed services: the B1-E
//! [`RuntimeService`] owns process scheduling, reservations, receipts and exact
//! generation stops; the backend-owned [`SessionResource`] owns the retained
//! conversation, settings and close phase; the durable adapters own files and
//! the registry. This module translates the frozen `octarium_api` command/query
//! vocabulary into those operations and projects the results back. It never
//! fabricates success for an operation it cannot perform.
//!
//! Contract boundaries preserved:
//!
//! - a dormant `OpenSession`/`CreateSession` reads history and catalogs without starting Pi; a
//!   first prompt captures the selected argv;
//! - accepted-command receipts and deferred prompts come from the runtime service's own host, so
//!   dropping an observation never replays a command;
//! - close and release are staged: prepare captures exact generations, commit is the only step that
//!   acts, and a capture that no longer matches is a typed stale refusal;
//! - every emitted `BackendEvent` is published under the hub's revision barrier with stable
//!   resource identity.

use std::{path::PathBuf, time::UNIX_EPOCH};

use octarium_api::{
    BackendError, ErrorCode,
    commands::{CommandResult, ExtensionAnswer, PromptMode},
    identity::{RuntimeLease, SessionKey, WorkspaceKey},
};

use crate::{
    backend::LocalBackendWorker,
    sessions::{
        resource::ComposerMode,
        service::{ExecutionFeedback, RuntimeAdapter},
    },
};

mod admission;
mod close;
mod draft_agent;
mod interaction;
mod permissions;
mod projection;
mod prompt;
mod queries;
pub(in crate::backend) mod reading;
pub(in crate::backend) mod settings;
mod settings_commands;
mod workspace_release;

pub(in crate::backend) use interaction::{EditorTextState, ExtensionState, PendingCompact};
pub(in crate::backend) use permissions::{PendingDecision, withdrawn};
pub(in crate::backend) use prompt::{PendingPrompt, PendingRuntimeIntent};

#[derive(Clone, Copy)]
enum AgentAdmission {
    Bind,
    BindAndSelectProject,
}

/// Maps an execution refusal onto the API error vocabulary. Refusals are typed
/// and carry no fabricated receipt.
pub(super) fn feedback_error(session: &SessionKey, feedback: ExecutionFeedback) -> BackendError {
    let code = match feedback {
        ExecutionFeedback::NotOpen => ErrorCode::NotOpen,
        ExecutionFeedback::Starting => ErrorCode::Starting,
        ExecutionFeedback::Stopping => ErrorCode::Stopping,
        ExecutionFeedback::Busy => ErrorCode::Busy,
        ExecutionFeedback::Backpressure => ErrorCode::Backpressure,
        ExecutionFeedback::Disconnected => ErrorCode::NotRunning,
        ExecutionFeedback::StartFailed(_) => ErrorCode::WorkerFailed,
        ExecutionFeedback::Unsupported { .. } => ErrorCode::Unsupported,
    };
    let mut error = BackendError::new(code, format!("{feedback:?}"));
    error.resource = Some(Box::new(octarium_api::identity::ResourceKey::Session(
        session.clone(),
    )));
    error
}

/// The composer delivery mode for one prompt mode.
pub(super) fn composer_for(mode: PromptMode) -> (bool, ComposerMode) {
    match mode {
        PromptMode::Prompt => (false, ComposerMode::Steer),
        PromptMode::Steer => (true, ComposerMode::Steer),
        PromptMode::FollowUp => (true, ComposerMode::FollowUp),
    }
}

fn now_epoch_seconds() -> u64 {
    std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}

impl<A: RuntimeAdapter + 'static> LocalBackendWorker<A> {
    /// Service identity this worker is scoped to, for building receipts.
    fn service_id(&self) -> octarium_api::ServiceId {
        self.inner.identity.service.clone()
    }

    /// Rejects a session reference that is not scoped to this backend's
    /// workspace before any service call or resource mutation.
    pub(super) fn validate_session(&self, key: &SessionKey) -> Result<(), BackendError> {
        self.inner
            .identity
            .service
            .validate_workspace(&key.workspace)?;
        if key.workspace != self.state.services.workspace {
            return Err(BackendError::new(
                ErrorCode::WrongBackend,
                "session belongs to another workspace scope",
            ));
        }
        Ok(())
    }

    /// Resolves the workspace root captured for a workspace from the durable
    /// registry. It never falls back to the process working directory.
    pub(super) fn workspace_root(&self, key: &WorkspaceKey) -> Result<PathBuf, BackendError> {
        let (definition, project) = self
            .state
            .services
            .registry
            .registered(&key.workspace)
            .ok_or_else(|| BackendError::new(ErrorCode::NotFound, "workspace is not registered"))?;
        debug_assert_eq!(definition.project_id, project.id);
        Ok(project.id.as_path().to_path_buf())
    }

    pub(super) fn rename_session(
        &mut self,
        lease: RuntimeLease,
        name: String,
    ) -> Result<CommandResult, BackendError> {
        self.validate_lease(&lease)?;
        let session = lease.session;
        if self.prompt_prepared(&session) {
            return Err(BackendError::new(
                ErrorCode::Busy,
                "session is prepared for release",
            ));
        }
        if name.trim().is_empty() {
            return Err(BackendError::new(
                ErrorCode::InvalidInput,
                "session name is empty",
            ));
        }
        let command = octarium_agent_protocol::SessionIntent::RenameSession {
            name: Some(name.trim().to_owned()),
        };
        self.state
            .services
            .runtime
            .runtime_intent_guard(&session.session)
            .map_err(|feedback| feedback_error(&session, feedback))?;
        self.state
            .services
            .runtime
            .validate_intent(&session.session, &command)
            .map_err(|error| feedback_error(&session, error.into()))?;
        self.state
            .services
            .runtime
            .send_command(&session.session, command)
            .map_err(|feedback| feedback_error(&session, feedback))?;
        if let Some(resource) = self.state.sessions.get_mut(&session.session) {
            resource.set_name(Some(name.trim().to_owned()));
        }
        self.publish_session(&session.session)?;
        Ok(CommandResult::Applied { revision: 0 })
    }

    pub(super) fn set_session_title(
        &mut self,
        session: SessionKey,
        name: Option<String>,
    ) -> Result<CommandResult, BackendError> {
        self.validate_session(&session)?;
        let resource = self
            .state
            .sessions
            .sessions
            .get(&session.session)
            .ok_or_else(|| BackendError::new(ErrorCode::NotOpen, "session is not open"))?;
        if !matches!(
            resource.runtime_state(),
            crate::domain::RuntimeState::Dormant
        ) || resource.runtime_generation().is_some()
            || self
                .state
                .services
                .runtime
                .generation(&session.session)
                .is_some()
            || self.state.services.runtime.is_starting(&session.session)
            || !matches!(
                resource.close_phase(),
                crate::sessions::resource::ClosePhase::Open
            )
            || resource.workspace_switch_prepared()
            || !self.session_preparations(&session).is_empty()
            || self
                .state
                .services
                .runtime
                .history_pending(&session.session)
            || self
                .state
                .sessions
                .opening
                .snapshot(&session.session)
                .is_some_and(|opening| opening.history_loading)
        {
            return Err(BackendError::new(
                ErrorCode::Busy,
                "session title requires an unprepared dormant session without pending history",
            ));
        }
        let resource = self
            .state
            .sessions
            .sessions
            .get_mut(&session.session)
            .expect("validated retained session");
        resource.set_name(name);
        let summary = resource.summary().clone();
        if let Some(existing) = self
            .state
            .services
            .catalog
            .sessions
            .get_mut(&session.session)
        {
            *existing = summary;
        }
        self.publish_session(&session.session)?;
        Ok(CommandResult::Applied { revision: 0 })
    }

    pub(super) fn clear_queue(
        &mut self,
        lease: RuntimeLease,
    ) -> Result<CommandResult, BackendError> {
        self.validate_lease(&lease)?;
        Err(BackendError::new(
            ErrorCode::InvalidInput,
            "queue control requires its original admitted completion",
        ))
    }

    pub(super) fn stop_work(&mut self, lease: RuntimeLease) -> Result<CommandResult, BackendError> {
        self.validate_lease(&lease)?;
        Err(BackendError::new(
            ErrorCode::InvalidInput,
            "queue control requires its original admitted completion",
        ))
    }

    pub(super) fn release_session(
        &mut self,
        lease: RuntimeLease,
    ) -> Result<CommandResult, BackendError> {
        self.validate_lease(&lease)?;
        Err(BackendError::new(
            ErrorCode::InvalidInput,
            "release requires its original admitted completion",
        ))
    }

    pub(super) fn respond_to_extension(
        &mut self,
        lease: RuntimeLease,
        request: String,
        version: octarium_api::identity::ExtensionRequestVersion,
        answer: ExtensionAnswer,
    ) -> Result<CommandResult, BackendError> {
        let key = lease.session.clone();
        self.answer_extension(lease, request, version, answer)
            .map_err(|mut error| {
                error.resource = Some(Box::new(octarium_api::identity::ResourceKey::Session(key)));
                error
            })
    }

    pub(super) fn archive_session(
        &mut self,
        session: SessionKey,
        archived_at: u64,
    ) -> Result<CommandResult, BackendError> {
        self.validate_session(&session)?;
        // Archive is refused while work is live so a running session is not
        // hidden from its owner.
        if let Some(resource) = self.state.sessions.get(&session.session)
            && resource.has_active_work()
        {
            return Err(BackendError::new(
                ErrorCode::Rejected,
                "session has active work",
            ));
        }
        let archived_at = if archived_at == 0 {
            now_epoch_seconds()
        } else {
            archived_at
        };
        self.state
            .services
            .catalog
            .archive(&session.session, archived_at)
            .map_err(|message| BackendError::new(ErrorCode::Rejected, message))?;
        Ok(CommandResult::Applied { revision: 0 })
    }

    pub(super) fn restore_session(
        &mut self,
        session: SessionKey,
    ) -> Result<CommandResult, BackendError> {
        self.validate_session(&session)?;
        if !self.state.services.catalog.restore(&session.session) {
            return Err(BackendError::new(
                ErrorCode::NotFound,
                "session is not archived",
            ));
        }
        Ok(CommandResult::Applied { revision: 0 })
    }

    // ---- Workspace release ------------------------------------------------

    pub(super) fn flush_persistence(&mut self) -> Result<CommandResult, BackendError> {
        // The backend registry owner is durable per mutation; this explicit
        // flush re-syncs it and reports its revision. Client-owned persistence
        // (drafts/preferences) is composed by the desktop adapter in B2-L2; the
        // backend never fabricates a client flush it does not own.
        let revision = self.state.services.registry.flush()?;
        Ok(CommandResult::PersistenceFlushed { revision })
    }

    // ---- Lease helpers ----------------------------------------------------

    pub(super) fn validate_lease(&self, lease: &RuntimeLease) -> Result<(), BackendError> {
        self.inner
            .identity
            .service
            .validate_service(&lease.service)?;
        self.validate_session(&lease.session)?;
        let current = self
            .state
            .services
            .runtime
            .lease(&lease.session.session)
            .ok_or_else(|| BackendError::new(ErrorCode::NotRunning, "no generation is attached"))?;
        lease.validate_current(&current)
    }
}
