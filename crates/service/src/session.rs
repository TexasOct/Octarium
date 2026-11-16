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

use std::{
    path::PathBuf,
    time::{Instant, UNIX_EPOCH},
};

use octarium_agent_protocol::RecordedSelection;
use octarium_api::{
    BackendError, ErrorCode,
    commands::{
        CommandResult, ExtensionAnswer, PromptMode, ReleasePreparation, SettingsIntent,
        ThinkingChoice,
    },
    events::BackendEvent,
    identity::{PreparationToken, RuntimeLease, SessionKey, WorkspaceKey},
    queries::QueryResult,
    snapshots::{ReleaseProgress, SessionRecord},
};

use super::{LocalBackendWorker, SessionClosePreparation, WorkspaceReleasePreparation};
use crate::{
    domain::{RuntimeState, SessionId, SessionSummary},
    sessions::{
        SettingsFailureKind, SettingsStage,
        resource::{ComposerMode, SessionResource},
        service::{ExecutionFeedback, ExecutionReady, RuntimeAdapter},
    },
};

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
        if key.workspace != self.state.workspace {
            return Err(BackendError::new(
                ErrorCode::WrongBackend,
                "session belongs to another workspace scope",
            ));
        }
        Ok(())
    }

    /// True when the session is retained by this backend.
    fn is_open(&self, id: &SessionId) -> bool {
        self.state.sessions.contains_key(id)
    }

    /// Resolves the workspace root captured for a workspace from the durable
    /// registry. It never falls back to the process working directory.
    pub(super) fn workspace_root(&self, key: &WorkspaceKey) -> Result<PathBuf, BackendError> {
        let (definition, project) = self
            .state
            .registry
            .registered(&key.workspace)
            .ok_or_else(|| BackendError::new(ErrorCode::NotFound, "workspace is not registered"))?;
        debug_assert_eq!(definition.project_id, project.id);
        Ok(project.id.as_path().to_path_buf())
    }

    /// Builds the dormant summary for a session identity. Opening reads history
    /// and catalogs without starting Pi.
    fn dormant_summary(&self, key: &SessionKey) -> Result<SessionSummary, BackendError> {
        if let Some(summary) = self.state.catalog.sessions.get(&key.session) {
            return Ok(summary.clone());
        }
        Ok(SessionSummary {
            id: key.session.clone(),
            session_file: None,
            workspace_root: self.workspace_root(&key.workspace)?,
            name: None,
            name_display: None,
            first_message: None,
            last_activity: 0,
            runtime_state: RuntimeState::Dormant,
            unread_activity: false,
        })
    }

    /// Registers a dormant session in both the retained resource map and the
    /// runtime service, and records it in the backend catalog. Idempotent: a
    /// session that is already open keeps its prior execution state.
    pub(super) fn retain_session(&mut self, key: &SessionKey) -> Result<bool, BackendError> {
        let already = self.state.sessions.contains_key(&key.session);
        if already {
            return Ok(false);
        }
        self.ensure_opening_workspace(&key.workspace)?;
        let summary = self.dormant_summary(key)?;
        self.retain_session_summary(key, summary)
    }

    fn retain_session_summary(
        &mut self,
        key: &SessionKey,
        summary: SessionSummary,
    ) -> Result<bool, BackendError> {
        self.retain_session_initialized(
            key,
            summary,
            Default::default(),
            true,
            AgentAdmission::Bind,
        )
    }

    fn retain_session_initialized(
        &mut self,
        key: &SessionKey,
        mut summary: SessionSummary,
        initial: octarium_api::commands::SessionInitialState,
        use_discovered: bool,
        admission: AgentAdmission,
    ) -> Result<bool, BackendError> {
        if summary.name.is_none() {
            summary.name = initial.name;
        }
        let mut resource =
            SessionResource::new(summary.clone()).with_logger(self.state.runtime.logger().cloned());
        if let Some(logger) = self.state.runtime.logger() {
            resource = resource.with_session_identity(&crate::instrumentation::service_context(
                logger,
                &self.inner.identity.service,
                Some(&key.workspace),
                Some(&key.session.0),
            ));
        }
        if initial.model.is_some() || initial.thinking.is_some() {
            resource.settings.local = Some(octarium_agent_protocol::SessionSelection {
                settings: None,
                session_id: key.session.0.clone(),
                model: initial
                    .model
                    .map(|model| octarium_agent_protocol::AvailableModel {
                        provider: model.identity.provider,
                        id: model.identity.id,
                        name: model.name,
                        reasoning: model.reasoning,
                        metadata: Default::default(),
                    }),
                thinking_level: initial.thinking.map(|level| level.0.into()),
                is_streaming: None,
                is_compacting: None,
                session_name: None,
                session_file: None,
            });
            resource.settings.local_explicit = true;
        }
        let discovered = self
            .state
            .opening
            .discovered
            .get(&key.session)
            .filter(|saved| {
                use_discovered
                    || summary
                        .session_file
                        .as_ref()
                        .is_some_and(|path| saved.native.as_file() == Some(path.as_path()))
            })
            .cloned();
        let discovered_agent = discovered
            .as_ref()
            .and_then(|saved| saved.binding.as_ref())
            .map(|binding| binding.agent.as_str());
        if initial
            .agent
            .as_deref()
            .is_some_and(|requested| discovered_agent.is_some_and(|agent| agent != requested))
        {
            return Err(super::opening::session_error(
                key,
                ErrorCode::Rejected,
                "session agent cannot be changed",
            ));
        }
        let (agent, catalog) = self
            .state
            .runtime
            .opening_catalog(&key.session, initial.agent.as_deref().or(discovered_agent))?;
        let native = discovered
            .as_ref()
            .map(|saved| saved.native.clone())
            .or_else(|| {
                summary
                    .session_file
                    .as_ref()
                    .and_then(|path| catalog.native_ref(&summary.workspace_root, path))
            })
            .or_else(|| {
                use_discovered
                    .then(|| self.state.opening.native.get(&key.session).cloned())
                    .flatten()
            });
        if native.is_none() && summary.session_file.is_some() {
            return Err(super::opening::session_error(
                key,
                ErrorCode::Unsupported,
                "saved file locator is unsupported by this agent",
            ));
        }
        if let Some(confirmed) = self
            .state
            .runtime
            .agent_catalog()
            .confirmed_identity(&key.session)
            && native
                .as_ref()
                .is_some_and(|native| native != &confirmed.locator)
        {
            return Err(super::opening::session_error(
                key,
                ErrorCode::Rejected,
                "saved source differs from confirmed native binding",
            ));
        }
        if let Some(saved) = discovered {
            // Claim exactly this retained identity, before routing/resource/worker
            // publication. The registry refuses aliases and capacity atomically.
            self.state
                .runtime
                .agent_catalog()
                .admit_sessions(vec![saved])
                .map_err(|error| {
                    super::opening::session_error(key, ErrorCode::WriteFailed, error.to_string())
                })?;
        }
        match admission {
            AgentAdmission::Bind => self
                .state
                .runtime
                .bind_selected_agent(&key.session, agent.as_deref())?,
            AgentAdmission::BindAndSelectProject => {
                let agent = agent.as_deref().ok_or_else(|| {
                    super::opening::session_error(
                        key,
                        ErrorCode::InvalidInput,
                        "project agent selection is required",
                    )
                })?;
                self.state
                    .runtime
                    .bind_new_with_project_agent(&key.session, agent)?;
            }
        }
        if let Some(native) = &native {
            self.state
                .opening
                .native
                .insert(key.session.clone(), native.clone());
        } else {
            self.state.opening.native.remove(&key.session);
        }
        self.state
            .runtime
            .open_with_native(key.workspace.clone(), summary.clone(), native);
        self.state.sessions.insert(key.session.clone(), resource);
        self.state.extensions.pending.remove(&key.session);
        self.state.editor_text.invalidate(&key.session);
        self.state.catalog.merge_discovered([summary]);
        self.register_opening(key);
        self.publish_session(&key.session)?;
        Ok(true)
    }

    /// Publishes a fresh projected snapshot of one retained session.
    pub(super) fn publish_session(&mut self, id: &SessionId) -> Result<(), BackendError> {
        self.reconcile_session_editor_text(id);
        let key = SessionKey {
            workspace: self.state.workspace.clone(),
            session: id.clone(),
        };
        let Some(resource) = self.state.sessions.get(id) else {
            return Ok(());
        };
        let mut snapshot = super::session_snapshot(
            resource,
            &key,
            &self.inner.identity.service,
            self.state.opening.snapshot(id),
            self.extension_version(id),
            self.state.editor_text.snapshot(id),
            !self.session_preparations(&key).is_empty(),
        );
        snapshot.queue = self.projected_queue(&key);
        snapshot.input_capabilities = self.input_capabilities(id);
        self.decorate_agent_settings(id, &mut snapshot.settings);
        let snapshot = std::sync::Arc::new(snapshot);
        self.inner.hub.publish(|state| {
            match state
                .sessions
                .iter_mut()
                .find(|existing| existing.key.session == *id)
            {
                Some(slot) => *slot = snapshot.clone(),
                None => state.sessions.push(snapshot.clone()),
            }
            BackendEvent::SessionChanged(snapshot.clone())
        })?;
        Ok(())
    }

    // ---- Command arms -----------------------------------------------------

    pub(super) fn create_session(
        &mut self,
        workspace: WorkspaceKey,
    ) -> Result<CommandResult, BackendError> {
        self.create_session_initialized(workspace, Default::default())
    }

    pub(super) fn create_session_initialized(
        &mut self,
        workspace: WorkspaceKey,
        initial: octarium_api::commands::SessionInitialState,
    ) -> Result<CommandResult, BackendError> {
        self.create_session_with_admission(workspace, initial, AgentAdmission::Bind)
    }

    pub(super) fn create_session_with_project_agent(
        &mut self,
        workspace: WorkspaceKey,
        agent: String,
    ) -> Result<CommandResult, BackendError> {
        self.create_session_with_admission(
            workspace,
            octarium_api::commands::SessionInitialState {
                agent: Some(agent),
                ..Default::default()
            },
            AgentAdmission::BindAndSelectProject,
        )
    }

    fn create_session_with_admission(
        &mut self,
        workspace: WorkspaceKey,
        initial: octarium_api::commands::SessionInitialState,
        admission: AgentAdmission,
    ) -> Result<CommandResult, BackendError> {
        let key = SessionKey {
            workspace,
            session: SessionId::new_provisional(),
        };
        self.validate_session(&key)?;
        self.ensure_opening_workspace(&key.workspace)?;
        let summary = self.dormant_summary(&key)?;
        self.retain_session_initialized(&key, summary, initial, false, admission)?;
        self.publish_registry()?;
        if matches!(admission, AgentAdmission::BindAndSelectProject) {
            for id in self.state.sessions.keys().cloned().collect::<Vec<_>>() {
                self.publish_session(&id)?;
            }
        }
        Ok(CommandResult::SessionCreated(key))
    }

    pub(super) fn open_session(&mut self, key: SessionKey) -> Result<CommandResult, BackendError> {
        self.validate_session(&key)?;
        self.retain_session(&key)?;
        Ok(CommandResult::SessionOpened(key))
    }

    pub(super) fn open_session_at(
        &mut self,
        key: SessionKey,
        source: octarium_api::commands::SessionOpenSource,
        workspace_root: PathBuf,
    ) -> Result<CommandResult, BackendError> {
        self.open_session_initialized(key, source, workspace_root, Default::default())
    }

    pub(super) fn open_session_initialized(
        &mut self,
        key: SessionKey,
        source: octarium_api::commands::SessionOpenSource,
        workspace_root: PathBuf,
        initial: octarium_api::commands::SessionInitialState,
    ) -> Result<CommandResult, BackendError> {
        self.validate_session(&key)?;
        if self.is_open(&key.session) {
            return Ok(CommandResult::SessionOpened(key));
        }
        self.ensure_opening_workspace(&key.workspace)?;
        if !workspace_root.is_absolute() {
            return Err(super::opening::session_error(
                &key,
                ErrorCode::InvalidInput,
                "opening workspace root must be absolute",
            ));
        }
        let discovered_summary = match &source {
            octarium_api::commands::SessionOpenSource::Discovered(expected) => {
                let saved = self
                    .state
                    .opening
                    .discovered
                    .get(&key.session)
                    .filter(|saved| {
                        saved.summary == *expected
                            && expected.id == key.session
                            && expected.workspace_root == workspace_root
                    })
                    .ok_or_else(|| {
                        super::opening::session_error(
                            &key,
                            ErrorCode::Rejected,
                            "discovered Session source is missing or changed",
                        )
                    })?;
                Some(saved.summary.clone())
            }
            _ => None,
        };
        let session_file = match source {
            octarium_api::commands::SessionOpenSource::Discovered(ref summary) => {
                summary.session_file.clone()
            }
            octarium_api::commands::SessionOpenSource::Pathless => None,
            octarium_api::commands::SessionOpenSource::SavedFile(path) if path.is_absolute() => {
                Some(path)
            }
            octarium_api::commands::SessionOpenSource::SavedFile(_) => {
                return Err(super::opening::session_error(
                    &key,
                    ErrorCode::InvalidInput,
                    "saved Session source must be absolute",
                ));
            }
        };
        let summary = SessionSummary {
            id: key.session.clone(),
            session_file,
            workspace_root: {
                let canonical = workspace_root.canonicalize().map_err(|_| {
                    super::opening::session_error(
                        &key,
                        ErrorCode::NotFound,
                        "opening workspace is unavailable",
                    )
                })?;
                if canonical != self.state.files.service().root() {
                    return Err(super::opening::session_error(
                        &key,
                        ErrorCode::WrongBackend,
                        "opening workspace root changed",
                    ));
                }
                workspace_root
            },
            name: None,
            first_message: None,
            name_display: None,
            last_activity: 0,
            runtime_state: crate::domain::RuntimeState::Dormant,
            unread_activity: false,
        };
        let use_discovered = discovered_summary.is_some();
        self.retain_session_initialized(
            &key,
            discovered_summary.unwrap_or(summary),
            initial,
            use_discovered,
            AgentAdmission::Bind,
        )?;
        Ok(CommandResult::SessionOpened(key))
    }

    pub(super) fn startup_selection(&self, id: &SessionId) -> RecordedSelection {
        // Cached display identity is not a setter or launch instruction for an
        // agent whose settings exist only after creating/loading its session.
        if self
            .state
            .runtime
            .session_profile(id)
            .is_some_and(|profile| {
                profile.settings_discovery() == octarium_agent_protocol::SettingsDiscovery::Session
            })
        {
            return RecordedSelection::default();
        }
        self.state
            .sessions
            .get(id)
            .map(|resource| resource.settings.startup_selection())
            .unwrap_or_default()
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
            .runtime
            .runtime_intent_guard(&session.session)
            .map_err(|feedback| feedback_error(&session, feedback))?;
        self.state
            .runtime
            .validate_intent(&session.session, &command)
            .map_err(|error| feedback_error(&session, error.into()))?;
        self.state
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
            .get(&session.session)
            .ok_or_else(|| BackendError::new(ErrorCode::NotOpen, "session is not open"))?;
        if !matches!(
            resource.runtime_state(),
            crate::domain::RuntimeState::Dormant
        ) || resource.runtime_generation().is_some()
            || self.state.runtime.generation(&session.session).is_some()
            || self.state.runtime.is_starting(&session.session)
            || !matches!(
                resource.close_phase(),
                crate::sessions::resource::ClosePhase::Open
            )
            || resource.workspace_switch_prepared()
            || !self.session_preparations(&session).is_empty()
            || self.state.runtime.history_pending(&session.session)
            || self
                .state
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
            .get_mut(&session.session)
            .expect("validated retained session");
        resource.set_name(name);
        let summary = resource.summary().clone();
        if let Some(existing) = self.state.catalog.sessions.get_mut(&session.session) {
            *existing = summary;
        }
        self.publish_session(&session.session)?;
        Ok(CommandResult::Applied { revision: 0 })
    }

    pub(super) fn settings(
        &mut self,
        session: SessionKey,
        intent: SettingsIntent,
    ) -> Result<CommandResult, BackendError> {
        self.validate_session(&session)?;
        let intent = match intent {
            SettingsIntent::Fenced { fence, change } => {
                if fence.lease.session != session {
                    return Err(BackendError::new(
                        ErrorCode::Rejected,
                        "Settings belong to another session",
                    ));
                }
                self.validate_lease(&fence.lease)?;
                let valid = self
                    .state
                    .sessions
                    .get(&session.session)
                    .is_some_and(|resource| {
                        resource.settings.runtime_confirmed
                            && resource
                                .settings
                                .confirmed
                                .as_ref()
                                .and_then(|selection| selection.settings.as_ref())
                                .is_some_and(|facts| facts.revision == fence.revision)
                    });
                if !valid {
                    return Err(BackendError::new(
                        ErrorCode::Rejected,
                        "Session settings changed; choose again from the current options",
                    ));
                }
                match change {
                    octarium_api::commands::SettingsChange::Model(choice) => {
                        SettingsIntent::Model(choice)
                    }
                    octarium_api::commands::SettingsChange::Thinking(choice) => {
                        SettingsIntent::Thinking(choice)
                    }
                    octarium_api::commands::SettingsChange::Option(choice) => {
                        SettingsIntent::Option(choice)
                    }
                }
            }
            SettingsIntent::Option(_) => {
                return Err(BackendError::new(
                    ErrorCode::Rejected,
                    "Session options require the displayed runtime and revision",
                ));
            }
            intent @ (SettingsIntent::Model(_) | SettingsIntent::Thinking(_)) => {
                if self
                    .state
                    .runtime
                    .session_profile(&session.session)
                    .is_some_and(|profile| {
                        profile.settings_discovery()
                            == octarium_agent_protocol::SettingsDiscovery::Session
                    })
                {
                    return Err(BackendError::new(
                        ErrorCode::Rejected,
                        "Session-discovered settings require the displayed runtime and revision",
                    ));
                }
                intent
            }
            intent => intent,
        };
        let bootstrap_model = {
            let resource = self
                .state
                .sessions
                .get(&session.session)
                .ok_or_else(|| BackendError::new(ErrorCode::NotOpen, "session is not open"))?;
            matches!(intent, SettingsIntent::Model(_))
                && resource.settings.bootstrap_read.as_ref().is_some_and(
                    |(generation, context, request)| {
                        self.state.runtime.generation(&session.session) == Some(*generation)
                            && resource.settings.context == *context
                            && self.state.runtime.has_settings_read(
                                &session.session,
                                request,
                                *context,
                            )
                    },
                )
                && resource.settings.confirmed.is_none()
                && resource.settings.failure.is_none()
                && !resource.settings.catalog_loading
                && matches!(
                    resource.close_phase(),
                    crate::sessions::resource::ClosePhase::Open
                )
                && !resource.workspace_switch_prepared()
                && resource.settings.operation.as_ref().is_some_and(|op| {
                    op.stage == SettingsStage::Synchronizing
                        && !op.state_done
                        && !op.levels_done
                        && !op.history_done
                })
        };
        {
            let resource = self
                .state
                .sessions
                .get_mut(&session.session)
                .ok_or_else(|| BackendError::new(ErrorCode::NotOpen, "session is not open"))?;
            // Validate lifecycle: a settled settings operation is single-flight.
            if resource.settings.operation.is_some()
                && !bootstrap_model
                && !(resource.settings.catalog_loading
                    && matches!(intent, SettingsIntent::Refresh | SettingsIntent::Retry))
            {
                return Err(BackendError::new(
                    ErrorCode::Busy,
                    "a settings operation is already in flight",
                ));
            }
        }
        if self.state.runtime.generation(&session.session).is_none() {
            if self.state.runtime.is_starting(&session.session) {
                return Err(BackendError::new(
                    ErrorCode::Starting,
                    "runtime start is in flight",
                ));
            }
            let resource = self
                .state
                .sessions
                .get_mut(&session.session)
                .expect("validated open");
            if matches!(
                intent,
                SettingsIntent::Model(_) | SettingsIntent::Thinking(_)
            ) && resource.settings.failure.as_ref().is_some_and(|failure| {
                matches!(
                    failure.kind,
                    SettingsFailureKind::Sync | SettingsFailureKind::UnknownOutcome
                )
            }) {
                // Refusing a new choice must retain the accepted setter's
                // failure and confirmation until explicit recovery.
                self.publish_session(&session.session)?;
                let mut error = BackendError::new(
                    ErrorCode::Busy,
                    "Refresh or retry settings before changing the local selection",
                );
                error.resource = Some(Box::new(octarium_api::identity::ResourceKey::Session(
                    session.clone(),
                )));
                return Err(error);
            }
            if !matches!(
                resource.close_phase(),
                crate::sessions::resource::ClosePhase::Open
            ) || resource.workspace_switch_prepared()
            {
                resource.settings.fail(
                    SettingsFailureKind::Busy,
                    "Session is closing or switching workspace",
                );
                self.publish_session(&session.session)?;
                return Err(BackendError::new(
                    ErrorCode::Busy,
                    "Session is closing or switching workspace",
                ));
            }
            if matches!(
                intent,
                SettingsIntent::Model(_) | SettingsIntent::Thinking(_)
            ) {
                return self.apply_local_choice(&session, intent);
            }
        }
        match intent {
            SettingsIntent::Fenced { .. } => unreachable!("fence normalized before admission"),
            SettingsIntent::Refresh | SettingsIntent::Retry => {
                self.state.runtime.revoke_queue_dispatch(&session.session);
                let result = if self.state.runtime.generation(&session.session).is_some() {
                    self.refresh_attached_settings(&session)
                } else {
                    // Read the workspace's offline model/thinking catalog without
                    // starting Pi, then publish the refreshed snapshot. A read
                    // failure is recorded on the settings and reported as a typed
                    // error rather than a fabricated success.
                    self.refresh_settings_catalog(&session)
                };
                if result.is_ok() {
                    self.state
                        .sessions
                        .get_mut(&session.session)
                        .expect("validated session")
                        .settings
                        .arm_explicit_recovery();
                }
                result
            }
            SettingsIntent::Model(choice) => {
                let identity = octarium_agent_protocol::ModelIdentity {
                    provider: choice.provider.clone(),
                    id: choice.id.clone(),
                };
                self.apply_setter_command(
                    &session,
                    octarium_agent_protocol::SessionIntent::SetModel { model: identity },
                    "model change was refused",
                )
            }
            SettingsIntent::Option(choice) => self.apply_setter_command(
                &session,
                octarium_agent_protocol::SessionIntent::SetOption(choice),
                "session option change was refused",
            ),
            SettingsIntent::Thinking(ThinkingChoice(level)) => {
                let parsed = octarium_agent_protocol::ThinkingLevel::from(level.clone());
                self.apply_setter_command(
                    &session,
                    octarium_agent_protocol::SessionIntent::SetThinking { level: parsed },
                    "thinking change was refused",
                )
            }
        }
    }

    fn apply_local_choice(
        &mut self,
        session: &SessionKey,
        intent: SettingsIntent,
    ) -> Result<CommandResult, BackendError> {
        let thinking_supported = self
            .state
            .runtime
            .session_profile(&session.session)
            .as_ref()
            .is_none_or(|profile| {
                profile
                    .capabilities()
                    .supports(octarium_agent_protocol::Capability::ThinkingLevels)
            });
        let prompt_waits_for_reads = self.prompt_waits_for_reads(&session.session);
        let resource = self
            .state
            .sessions
            .get_mut(&session.session)
            .expect("validated open");
        if !matches!(
            resource.close_phase(),
            crate::sessions::resource::ClosePhase::Open
        ) || resource.workspace_switch_prepared()
            || resource.has_active_work()
            || resource.settings.catalog_loading
            || self
                .state
                .runtime
                .deferred_prompt(&session.session)
                .is_some()
                && !prompt_waits_for_reads
        {
            resource
                .settings
                .fail(SettingsFailureKind::Busy, "Wait until the session settles");
            self.publish_session(&session.session)?;
            return Err(BackendError::new(
                ErrorCode::Busy,
                "Wait until the session settles",
            ));
        }
        if resource
            .settings
            .local
            .as_ref()
            .is_some_and(|selection| selection.settings.is_some())
        {
            return Err(BackendError::new(
                ErrorCode::Rejected,
                "Connect the session before changing session-discovered settings",
            ));
        }
        if matches!(intent, SettingsIntent::Thinking(_)) && !thinking_supported {
            return Err(feedback_error(
                session,
                ExecutionFeedback::Unsupported {
                    capability: octarium_agent_protocol::Capability::ThinkingLevels,
                },
            ));
        }
        let settings = &mut resource.settings;
        let result = match intent {
            SettingsIntent::Model(choice) => {
                let identity = octarium_agent_protocol::ModelIdentity {
                    provider: choice.provider,
                    id: choice.id,
                };
                let model = settings
                    .models
                    .iter()
                    .find(|m| m.identity() == identity)
                    .cloned();
                let capability = settings
                    .local_capabilities
                    .iter()
                    .find(|c| c.model == identity);
                match (model, capability) {
                    (Some(model), _) if !thinking_supported => {
                        settings.local = Some(octarium_agent_protocol::SessionSelection {
                            session_id: session.session.0.clone(),
                            model: Some(model),
                            thinking_level: None,
                            ..Default::default()
                        });
                        settings.levels.clear();
                        settings.levels_model = None;
                        Ok(())
                    }
                    (Some(model), Some(capability))
                        if capability.default_thinking.is_known()
                            && capability.levels.contains(&capability.default_thinking) =>
                    {
                        settings.local = Some(octarium_agent_protocol::SessionSelection {
                            session_id: session.session.0.clone(),
                            model: Some(model),
                            thinking_level: Some(capability.default_thinking.clone()),
                            settings: None,
                            is_streaming: None,
                            is_compacting: None,
                            session_name: None,
                            session_file: None,
                        });
                        settings.sync_local_levels();
                        Ok(())
                    }
                    _ => Err("Model capabilities are unavailable"),
                }
            }
            SettingsIntent::Thinking(ThinkingChoice(level)) => {
                let level = octarium_agent_protocol::ThinkingLevel::from(level);
                let model = settings.local.as_ref().and_then(|s| s.model.as_ref());
                if level.is_known()
                    && settings.levels.contains(&level)
                    && model.is_some_and(|m| Some(m.identity()) == settings.levels_model)
                    && settings.local_capabilities.iter().any(|c| {
                        Some(&c.model) == settings.levels_model.as_ref()
                            && c.levels.contains(&level)
                    })
                {
                    settings
                        .local
                        .as_mut()
                        .expect("validated selection")
                        .thinking_level = Some(level);
                    Ok(())
                } else {
                    Err("Thinking level is unavailable for this model")
                }
            }
            _ => unreachable!(),
        };
        if let Err(message) = result {
            settings.fail(SettingsFailureKind::Rejected, message);
            self.publish_session(&session.session)?;
            let mut error = BackendError::new(ErrorCode::Rejected, message);
            error.resource = Some(Box::new(octarium_api::identity::ResourceKey::Session(
                session.clone(),
            )));
            return Err(error);
        }
        settings.local_explicit = true;
        settings.runtime_confirmed = false;
        settings.failure = None;
        self.publish_session(&session.session)?;
        Ok(CommandResult::Applied { revision: 0 })
    }

    /// Reads the workspace's offline model/thinking catalog without starting Pi
    /// and adopts it into the session settings. A read failure is recorded as a
    /// typed settings failure; a success replaces the catalog and re-derives
    /// the local selection.
    fn refresh_settings_catalog(
        &mut self,
        session: &SessionKey,
    ) -> Result<CommandResult, BackendError> {
        self.start_opening_catalog(session)
    }

    /// Delivers one settings setter after ensuring a live generation. A start in
    /// flight is a typed `Starting` refusal rather than an accepted command the
    /// service cannot yet deliver; a delivery refusal records a settings
    /// failure and returns the typed error.
    fn apply_setter_command(
        &mut self,
        session: &SessionKey,
        command: octarium_agent_protocol::SessionIntent,
        refusal: &str,
    ) -> Result<CommandResult, BackendError> {
        if let Some(resource) = self.state.sessions.get(&session.session) {
            let settings = &resource.settings;
            if settings.uncertain() {
                return Err(BackendError::new(
                    ErrorCode::Busy,
                    "The previous settings outcome is unknown; recover it before changing settings",
                ));
            }
            if matches!(
                command,
                octarium_agent_protocol::SessionIntent::SetOption(_)
            ) && (!settings.runtime_confirmed
                || settings
                    .confirmed
                    .as_ref()
                    .is_none_or(|selection| selection.settings.is_none()))
            {
                return Err(BackendError::new(
                    ErrorCode::Rejected,
                    "Session options require live discovery",
                ));
            }
            if let Some(facts) = settings
                .confirmed
                .as_ref()
                .filter(|_| settings.runtime_confirmed)
                .and_then(|selection| selection.settings.as_ref())
            {
                let available = match &command {
                    octarium_agent_protocol::SessionIntent::SetModel { model } => {
                        facts.model_available
                            && facts
                                .models
                                .iter()
                                .any(|option| option.identity() == *model)
                    }
                    octarium_agent_protocol::SessionIntent::SetThinking { level } => {
                        facts.thinking_available && facts.thinking_levels.contains(level)
                    }
                    octarium_agent_protocol::SessionIntent::SetOption(change) => facts
                        .options
                        .iter()
                        .any(|option| option.id == change.id && option.accepts(&change.value)),
                    _ => true,
                };
                if !available {
                    return Err(BackendError::new(
                        ErrorCode::Rejected,
                        "The setting is no longer advertised by this session",
                    ));
                }
            }
        }
        self.state
            .runtime
            .runtime_intent_guard(&session.session)
            .map_err(|feedback| feedback_error(session, feedback))?;
        self.state
            .runtime
            .validate_intent(&session.session, &command)
            .map_err(|error| feedback_error(session, error.into()))?;
        let readiness = self
            .state
            .runtime
            .ensure_runtime(&session.session, self.startup_selection(&session.session))
            .map_err(|feedback| feedback_error(session, feedback))?;
        if readiness == ExecutionReady::Starting {
            return Err(BackendError::new(
                ErrorCode::Starting,
                "runtime start is in flight",
            ));
        }
        self.sync_session_runtimes();
        self.state.runtime.revoke_queue_dispatch(&session.session);
        if let Some(resource) = self.state.sessions.get_mut(&session.session) {
            let context = resource
                .settings
                .begin(SettingsStage::Setting, Instant::now());
            self.state
                .runtime
                .set_settings_context(&session.session, context);
        }
        let result = self
            .state
            .runtime
            .send_settings_setter(&session.session, command)
            .map_err(|feedback| {
                if let Some(resource) = self.state.sessions.get_mut(&session.session) {
                    resource.settings.fail(
                        if feedback == ExecutionFeedback::Busy {
                            SettingsFailureKind::Busy
                        } else {
                            SettingsFailureKind::Rejected
                        },
                        refusal,
                    );
                }
                feedback_error(session, feedback)
            });
        self.publish_session(&session.session)?;
        result?;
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

    pub(super) fn prepare_session_close_at(
        &mut self,
        session: SessionKey,
        incarnation: u64,
        lease: Option<RuntimeLease>,
    ) -> Result<CommandResult, BackendError> {
        self.validate_observed_close(&session, incarnation, &lease)?;
        self.prepare_session_close(session)
    }

    pub(super) fn validate_observed_close(
        &self,
        session: &SessionKey,
        incarnation: u64,
        lease: &Option<RuntimeLease>,
    ) -> Result<(), BackendError> {
        self.validate_session(session)?;
        if incarnation == 0
            || self.state.opening.open_epochs.get(&session.session) != Some(&incarnation)
        {
            return Err(super::opening::session_error(
                session,
                ErrorCode::StaleRevision,
                "observed Session opening changed",
            ));
        }
        if let Some(lease) = lease {
            self.service_id().validate_service(&lease.service)?;
            if &lease.session != session || lease.generation == 0 {
                return Err(super::opening::session_error(
                    session,
                    ErrorCode::StaleGeneration,
                    "observed close lease changed",
                ));
            }
        }
        if self.state.runtime.generation(&session.session)
            != lease.as_ref().map(|lease| lease.generation)
        {
            return Err(super::opening::session_error(
                session,
                ErrorCode::StaleGeneration,
                "observed Session runtime changed",
            ));
        }
        Ok(())
    }

    pub(super) fn prepare_session_close(
        &mut self,
        session: SessionKey,
    ) -> Result<CommandResult, BackendError> {
        self.validate_session(&session)?;
        if !self.is_open(&session.session) {
            return Err(BackendError::new(ErrorCode::NotOpen, "session is not open"));
        }
        self.ensure_preparation_capacity()?;
        // Runtime acquisition must succeed before retiring accepted prompt work.
        let generation = self.state.runtime.generation(&session.session);
        let capture = self.capture_release_session(&session)?;
        self.apply_session_close_draft(session, generation, capture)
    }

    pub(super) fn apply_session_close_draft(
        &mut self,
        session: SessionKey,
        generation: Option<u64>,
        capture: super::release::SessionCapture,
    ) -> Result<CommandResult, BackendError> {
        self.ensure_preparation_capacity()?;
        self.reject_prompt(
            &session.session,
            ErrorCode::Rejected,
            "session close is prepared",
        );
        let capture = self.refresh_preparation_capture(capture)?;
        let token = self.allocate_preparation();
        self.state.session_closes.insert(
            token.sequence,
            SessionClosePreparation {
                session: session.clone(),
                generation,
                capture,
                token: token.clone(),
                owner: None,
            },
        );
        let lease = generation.map(|generation| RuntimeLease {
            service: self.service_id(),
            session: session.clone(),
            generation,
        });
        self.state.editor_text.invalidate(&session.session);
        if let Err(error) = self.publish_session(&session.session) {
            self.state.session_closes.remove(&token.sequence);
            return Err(error);
        }
        Ok(CommandResult::SessionClosePrepared {
            token,
            session,
            lease,
        })
    }

    pub(super) fn cancel_session_close(
        &mut self,
        token: PreparationToken,
    ) -> Result<CommandResult, BackendError> {
        let preparation = self.take_session_close(&token)?;
        // Prepare did not touch the resource, so cancellation restores the open
        // phase exactly; the runtime and drafts were never released.
        if let Some(resource) = self.state.sessions.get_mut(&preparation.session.session) {
            resource.cancel_close();
        }
        // Cancellation is already applied; a closed observation channel cannot
        // change its authoritative completion into a refusal.
        let _ = self.publish_session(&preparation.session.session);
        Ok(CommandResult::Applied { revision: 0 })
    }

    pub(super) fn commit_session_close(
        &mut self,
        token: PreparationToken,
    ) -> Result<CommandResult, BackendError> {
        self.validate_release_token(&token)?;
        let preparation = self
            .state
            .session_closes
            .get(&token.sequence)
            .ok_or_else(|| {
                BackendError::new(
                    ErrorCode::NotFound,
                    "no session-close preparation for this token",
                )
            })?;
        self.validate_release_capture(&preparation.capture)?;
        if preparation.generation.is_some() {
            return Err(BackendError::new(
                ErrorCode::InvalidInput,
                "attached close requires its original admitted completion",
            ));
        }
        let preparation = self.take_session_close(&token)?;
        let id = preparation.session.session.clone();
        // Revalidate the captured generation before acting. A generation that
        // exited or was replaced between prepare and commit cannot be released
        // by this stale token.
        let current = self.state.runtime.generation(&id);
        if current != preparation.generation {
            return Err(BackendError::new(
                ErrorCode::StaleGeneration,
                "session generation changed before commit",
            ));
        }
        self.state.runtime.close_session(&id, None);
        self.remove_session(&id)?;
        Ok(CommandResult::Applied { revision: 0 })
    }

    fn take_session_close(
        &mut self,
        token: &PreparationToken,
    ) -> Result<SessionClosePreparation, BackendError> {
        self.validate_release_token(token)?;
        let preparation = self
            .state
            .session_closes
            .remove(&token.sequence)
            .ok_or_else(|| {
                BackendError::new(
                    ErrorCode::NotFound,
                    "no session-close preparation for this token",
                )
            })?;
        Ok(preparation)
    }

    pub(super) fn preparation_capacity_ready(&self) -> Result<(), BackendError> {
        let reusable = self
            .state
            .workspace_releases
            .values()
            .filter(|p| p.terminal.as_ref().is_some_and(Result::is_ok))
            .count();
        if self.state.session_closes.len() + self.state.workspace_releases.len() - reusable
            >= super::OUTCOME_CAPACITY
        {
            return Err(BackendError::new(
                ErrorCode::Busy,
                "preparation ownership capacity reached",
            ));
        }
        Ok(())
    }

    fn ensure_preparation_capacity(&mut self) -> Result<(), BackendError> {
        while self.state.session_closes.len() + self.state.workspace_releases.len()
            >= super::OUTCOME_CAPACITY
        {
            let terminal = self
                .state
                .workspace_releases
                .iter()
                .find(|(_, preparation)| preparation.terminal.as_ref().is_some_and(Result::is_ok))
                .map(|(sequence, _)| *sequence);
            let Some(sequence) = terminal else {
                return Err(BackendError::new(
                    ErrorCode::Busy,
                    "preparation ownership capacity reached",
                ));
            };
            self.state.workspace_releases.remove(&sequence);
        }
        Ok(())
    }

    fn allocate_preparation(&mut self) -> PreparationToken {
        self.state.next_preparation = self.state.next_preparation.wrapping_add(1).max(1);
        PreparationToken {
            service: self.service_id(),
            sequence: self.state.next_preparation,
            revision: self.state.next_preparation,
        }
    }

    pub(super) fn remove_session(&mut self, id: &SessionId) -> Result<(), BackendError> {
        if self.state.queue_reconciliation.retains_session(id) {
            return Err(BackendError::new(
                ErrorCode::Busy,
                "queue reconciliation or recovery handoff remains owned",
            ));
        }
        self.reject_prompt(id, ErrorCode::NotOpen, "session closed");
        self.state.deferred_history_reads.remove(id);
        self.state.history_refresh.remove(id);
        self.state.history_recovery.remove(id);
        self.state.opening.sessions.remove(id);
        self.state.opening.open_epochs.remove(id);
        self.state.extensions.pending.remove(id);
        self.state.editor_text.invalidate(id);
        self.state.sessions.remove(id);
        self.state.catalog.sessions.remove(id);
        self.state
            .catalog
            .active_order
            .retain(|candidate| candidate != id);
        // Normal catalog removal is not a failure or a stream-loss barrier.
        // Preserve queued terminal acknowledgments and handle dormant rows too.
        let key = SessionKey {
            workspace: self.state.workspace.clone(),
            session: id.clone(),
        };
        self.inner.hub.publish(|snapshot| {
            snapshot.sessions.retain(|session| session.key != key);
            BackendEvent::SessionRemoved(key)
        })?;
        Ok(())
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
        if !self.state.catalog.restore(&session.session) {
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
        let revision = self.state.registry.flush()?;
        Ok(CommandResult::PersistenceFlushed { revision })
    }

    pub(super) fn prepare_workspace_release(
        &mut self,
        workspace: WorkspaceKey,
    ) -> Result<CommandResult, BackendError> {
        self.validate_workspace(&workspace)?;
        self.ensure_preparation_capacity()?;
        let registry = self.state.registry.capture_release_authority()?;
        // Capture exactly the generations the retained sessions own now. Commit
        // revalidates them, so a session that starts or exits in between cannot
        // satisfy the captured leases.
        let leases: Vec<RuntimeLease> = self
            .state
            .sessions
            .keys()
            .filter_map(|id| self.state.runtime.lease(id))
            .collect();
        // Preflight the complete membership before invalidating any owner.
        let captures = self
            .state
            .sessions
            .keys()
            .map(|id| {
                self.capture_release_session(&SessionKey {
                    workspace: workspace.clone(),
                    session: id.clone(),
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        self.apply_workspace_release_draft(workspace, leases, captures, registry)
    }

    pub(super) fn apply_workspace_release_draft(
        &mut self,
        workspace: WorkspaceKey,
        leases: Vec<RuntimeLease>,
        captures: Vec<super::release::SessionCapture>,
        registry: octarium_api::commands::CapturedRegistryAuthority,
    ) -> Result<CommandResult, BackendError> {
        self.state
            .registry
            .with_release_authority(&registry, || Ok(()))?;
        self.ensure_preparation_capacity()?;
        let token = self.allocate_preparation();
        let before: Vec<_> = captures
            .iter()
            .map(|capture| (capture.key.clone(), capture.opening_epoch()))
            .collect();
        self.state.workspace_releases.insert(
            token.sequence,
            WorkspaceReleasePreparation {
                workspace: workspace.clone(),
                leases: leases.clone(),
                captures: Vec::new(),
                openings: Vec::new(),
                registry: registry.clone(),
                token: token.clone(),
                approved: false,
                committed: false,
                terminal: None,
                observers: Vec::new(),
                progress: ReleaseProgress {
                    pending: leases.clone(),
                    released: Vec::new(),
                    failures: Vec::new(),
                },
            },
        );
        self.invalidate_workspace_opening(&workspace);
        let ids: Vec<_> = self.state.prompts.keys().cloned().collect();
        for id in ids {
            self.reject_prompt(&id, ErrorCode::Rejected, "Workspace release is prepared");
        }
        let captures = captures
            .into_iter()
            .map(|capture| self.refresh_preparation_capture(capture))
            .collect::<Result<Vec<_>, _>>();
        let captures = match captures {
            Ok(captures) => captures,
            Err(error) => {
                self.state.workspace_releases.remove(&token.sequence);
                return Err(error);
            }
        };
        let openings: Vec<_> = before
            .into_iter()
            .zip(&captures)
            .map(|((session, before), after)| {
                assert_eq!(
                    session, after.key,
                    "refresh preserves original capture membership"
                );
                octarium_api::commands::PreparedOpening {
                    lease: leases
                        .iter()
                        .find(|lease| lease.session == session)
                        .cloned(),
                    session,
                    before,
                    after: after.opening_epoch(),
                }
            })
            .collect();
        self.state
            .workspace_releases
            .get_mut(&token.sequence)
            .expect("prepared token")
            .openings = openings.clone();
        self.state
            .workspace_releases
            .get_mut(&token.sequence)
            .expect("prepared token")
            .captures = captures;
        let ids: Vec<_> = self.state.sessions.keys().cloned().collect();
        for id in ids {
            self.state.editor_text.invalidate(&id);
            if let Err(error) = self.publish_session(&id) {
                self.state.workspace_releases.remove(&token.sequence);
                return Err(error);
            }
        }
        Ok(CommandResult::Prepared(ReleasePreparation {
            token,
            leases,
            openings,
            registry,
        }))
    }

    pub(super) fn validate_workspace_release(
        &mut self,
        token: PreparationToken,
    ) -> Result<QueryResult, BackendError> {
        self.validate_release_token(&token)?;
        self.validate_workspace_capture(token.sequence)?;
        let preparation = self
            .state
            .workspace_releases
            .get(&token.sequence)
            .ok_or_else(|| {
                BackendError::new(ErrorCode::NotFound, "no workspace release for this token")
            })?;
        Ok(QueryResult::ReleaseValidated(ReleasePreparation {
            token,
            leases: preparation.leases.clone(),
            openings: preparation.openings.clone(),
            registry: preparation.registry.clone(),
        }))
    }

    pub(super) fn approve_workspace_release(
        &mut self,
        token: PreparationToken,
        leases: Vec<RuntimeLease>,
    ) -> Result<CommandResult, BackendError> {
        self.validate_release_token(&token)?;
        self.validate_workspace_capture(token.sequence)?;
        let preparation = self
            .state
            .workspace_releases
            .get(&token.sequence)
            .ok_or_else(|| {
                BackendError::new(ErrorCode::NotFound, "no workspace release for this token")
            })?;
        if preparation.leases != leases {
            return Err(BackendError::new(
                ErrorCode::StaleGeneration,
                "approved leases do not match the prepared release",
            ));
        }
        self.state
            .workspace_releases
            .get_mut(&token.sequence)
            .expect("validated token")
            .approved = true;
        Ok(CommandResult::Applied { revision: 0 })
    }

    pub(super) fn cancel_workspace_release(
        &mut self,
        token: PreparationToken,
    ) -> Result<CommandResult, BackendError> {
        self.validate_release_token(&token)?;
        if let Some(preparation) = self.state.workspace_releases.get(&token.sequence)
            && preparation.committed
        {
            return Err(BackendError::new(
                if preparation.terminal.is_some() {
                    ErrorCode::NotFound
                } else {
                    ErrorCode::Rejected
                },
                "workspace release is committed and non-cancellable",
            ));
        }
        if self
            .state
            .workspace_releases
            .remove(&token.sequence)
            .is_none()
        {
            return Err(BackendError::new(
                ErrorCode::NotFound,
                "no workspace release for this token",
            ));
        }
        let ids: Vec<_> = self.state.sessions.keys().cloned().collect();
        for id in ids {
            let _ = self.publish_session(&id);
        }
        Ok(CommandResult::Applied { revision: 0 })
    }

    pub(super) fn commit_workspace_release(
        &mut self,
        token: PreparationToken,
    ) -> Result<CommandResult, BackendError> {
        self.validate_release_token(&token)?;
        Err(BackendError::new(
            ErrorCode::InvalidInput,
            "workspace commit requires its original admitted completion",
        ))
    }

    pub(super) fn workspace_release_progress(
        &mut self,
        token: PreparationToken,
    ) -> Result<QueryResult, BackendError> {
        self.validate_release_token(&token)?;
        let preparation = self
            .state
            .workspace_releases
            .get(&token.sequence)
            .ok_or_else(|| {
                BackendError::new(ErrorCode::NotFound, "no workspace release for this token")
            })?;
        let mut progress = preparation.progress.clone();
        if !preparation.committed
            && let Err(error) = self.validate_workspace_capture(token.sequence)
        {
            progress.failures.push(error);
        }
        Ok(QueryResult::ReleaseProgress(progress))
    }

    // ---- Queries ----------------------------------------------------------

    pub(super) fn discover_sessions(
        &mut self,
        workspace: WorkspaceKey,
    ) -> Result<QueryResult, BackendError> {
        self.validate_workspace(&workspace)?;
        let records = self
            .state
            .catalog
            .active_order
            .iter()
            .filter_map(|id| self.state.catalog.sessions.get(id))
            .map(|summary| SessionRecord {
                key: SessionKey {
                    workspace: workspace.clone(),
                    session: summary.id.clone(),
                },
                summary: summary.clone(),
            })
            .collect();
        Ok(QueryResult::Sessions(records))
    }

    pub(super) fn session_history(
        &mut self,
        session: SessionKey,
        since: Option<String>,
    ) -> Result<QueryResult, BackendError> {
        self.validate_session(&session)?;
        let resource = self
            .state
            .sessions
            .get(&session.session)
            .ok_or_else(|| BackendError::new(ErrorCode::NotOpen, "session is not open"))?;
        if let Some(error) = self
            .state
            .opening
            .sessions
            .get(&session.session)
            .filter(|opening| {
                resource.transcript_revision().sources == opening.source_revision
                    && self.state.runtime.generation(&session.session).is_none()
            })
            .and_then(|opening| opening.history_error.as_ref())
        {
            return Err(error.clone());
        }
        let catalog = self
            .state
            .runtime
            .session_catalog(&session.session)
            .map_err(|error| {
                super::opening::session_error(&session, ErrorCode::Unsupported, error.to_string())
            })?;
        let conversation = resource.conversation();
        if catalog.requires_runtime_history(&session.session)
            && self.state.runtime.generation(&session.session).is_none()
            && conversation.history_entries.is_empty()
        {
            return Err(super::opening::session_error(
                &session,
                ErrorCode::NotRunning,
                "History requires an attached runtime",
            ));
        }
        let start = match since {
            None => 0,
            Some(cursor) => conversation
                .history_entries
                .iter()
                .position(|entry| entry.id.as_deref() == Some(&cursor))
                .map(|index| index + 1)
                .ok_or_else(|| {
                    super::opening::session_error(
                        &session,
                        ErrorCode::Rejected,
                        "History cursor is unavailable; request full history",
                    )
                })?,
        };
        let mut batch = catalog
            .retained_history(
                &conversation.history_entries[start..],
                conversation.leaf_id.clone(),
            )
            .map_err(|error| {
                super::opening::session_error(&session, ErrorCode::ReadFailed, error.to_string())
            })?;
        batch.usage = conversation.usage.clone();
        Ok(QueryResult::History(batch))
    }

    pub(super) fn session_settings(
        &mut self,
        session: SessionKey,
    ) -> Result<QueryResult, BackendError> {
        self.validate_session(&session)?;
        let resource = self
            .state
            .sessions
            .get(&session.session)
            .ok_or_else(|| BackendError::new(ErrorCode::NotOpen, "session is not open"))?;
        let mut settings =
            super::settings_snapshot(resource, &session, &self.inner.identity.service);
        self.decorate_agent_settings(&session.session, &mut settings);
        Ok(QueryResult::Settings(Box::new(settings)))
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
            .runtime
            .lease(&lease.session.session)
            .ok_or_else(|| BackendError::new(ErrorCode::NotRunning, "no generation is attached"))?;
        lease.validate_current(&current)
    }
}
