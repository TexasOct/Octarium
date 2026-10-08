//! Session-scoped command and query dispatch for the local service.
//!
//! Every arm here performs real work over the composed services: the B1-E
//! [`RuntimeService`] owns process scheduling, reservations, receipts and exact
//! generation stops; the backend-owned [`SessionResource`] owns the retained
//! conversation, settings and close phase; the durable adapters own files and
//! the registry. This module translates the frozen `minipi_api` command/query
//! vocabulary into those operations and projects the results back. It never
//! fabricates success for an operation it cannot perform.
//!
//! Contract boundaries preserved:
//!
//! - a dormant `OpenSession`/`CreateSession` reads history and catalogs without
//!   starting Pi; a first prompt captures the selected argv;
//! - accepted-command receipts and deferred prompts come from the runtime
//!   service's own host, so dropping an observation never replays a command;
//! - close and release are staged: prepare captures exact generations, commit
//!   is the only step that acts, and a capture that no longer matches is a
//!   typed stale refusal;
//! - every emitted `BackendEvent` is published under the hub's revision barrier
//!   with stable resource identity.

use std::path::PathBuf;
use std::time::{Instant, UNIX_EPOCH};

use minipi_api::commands::{
    CommandResult, DeliveryReceipt, ExtensionAnswer, PromptMode, ReleasePreparation,
    SettingsIntent, ThinkingChoice,
};
use minipi_api::events::BackendEvent;
use minipi_api::identity::{PreparationToken, RequestId, RuntimeLease, SessionKey, WorkspaceKey};
use minipi_api::queries::QueryResult;
use minipi_api::snapshots::{ReleaseProgress, SessionRecord};
use minipi_api::{BackendError, ErrorCode};

use crate::domain::{RuntimeState, SessionId, SessionSummary};
use crate::pi::history::saved::RecordedSelection;
use crate::sessions::resource::{ComposerMode, SessionResource};
use crate::sessions::service::{ExecutionFeedback, ExecutionReady, RuntimeAdapter};
use crate::sessions::{SettingsFailureKind, SettingsStage};

use super::{LocalBackendWorker, SessionClosePreparation, WorkspaceReleasePreparation};

/// Prompt text sent for one delivery. `PromptMode::Prompt` is the plain
/// first-turn prompt; Steer/FollowUp set Pi's streaming behavior.
fn prompt_command(text: &str, mode: PromptMode) -> serde_json::Value {
    let mut command = serde_json::json!({"type": "prompt", "message": text.trim()});
    match mode {
        PromptMode::Prompt => {}
        PromptMode::Steer => {
            command["streamingBehavior"] = serde_json::Value::String("steer".to_owned());
        }
        PromptMode::FollowUp => {
            command["streamingBehavior"] = serde_json::Value::String("followUp".to_owned());
        }
    }
    command
}

/// Maps an execution refusal onto the API error vocabulary. Refusals are typed
/// and carry no fabricated receipt.
fn feedback_error(session: &SessionKey, feedback: ExecutionFeedback) -> BackendError {
    let code = match feedback {
        ExecutionFeedback::NotOpen => ErrorCode::NotOpen,
        ExecutionFeedback::Starting => ErrorCode::Starting,
        ExecutionFeedback::Stopping => ErrorCode::Stopping,
        ExecutionFeedback::Busy => ErrorCode::Busy,
        ExecutionFeedback::Backpressure => ErrorCode::Backpressure,
        ExecutionFeedback::Disconnected => ErrorCode::NotRunning,
        ExecutionFeedback::StartFailed(_) => ErrorCode::WorkerFailed,
    };
    let mut error = BackendError::new(code, format!("{feedback:?}"));
    error.resource = Some(Box::new(minipi_api::identity::ResourceKey::Session(
        session.clone(),
    )));
    error
}

/// The composer delivery mode for one prompt mode.
fn composer_for(mode: PromptMode) -> (bool, ComposerMode) {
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
    fn service_id(&self) -> minipi_api::ServiceId {
        self.inner.identity.service.clone()
    }

    /// Rejects a session reference that is not scoped to this backend's
    /// workspace before any service call or resource mutation.
    fn validate_session(&self, key: &SessionKey) -> Result<(), BackendError> {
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
    fn workspace_root(&self, key: &WorkspaceKey) -> Result<PathBuf, BackendError> {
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
        let summary = self.dormant_summary(key)?;
        self.state
            .runtime
            .open(key.workspace.clone(), summary.clone());
        self.state
            .sessions
            .insert(key.session.clone(), SessionResource::new(summary.clone()));
        self.state.catalog.merge_discovered([summary]);
        self.publish_session(&key.session)?;
        Ok(true)
    }

    /// Publishes a fresh projected snapshot of one retained session.
    pub(super) fn publish_session(&mut self, id: &SessionId) -> Result<(), BackendError> {
        let key = SessionKey {
            workspace: self.state.workspace.clone(),
            session: id.clone(),
        };
        let Some(resource) = self.state.sessions.get(id) else {
            return Ok(());
        };
        let snapshot = super::session_snapshot(resource, &key);
        self.inner.hub.publish(|state| {
            match state
                .sessions
                .iter_mut()
                .find(|existing| existing.key.session == *id)
            {
                Some(slot) => *slot = snapshot.clone(),
                None => state.sessions.push(snapshot.clone()),
            }
            BackendEvent::SessionChanged(Box::new(snapshot.clone()))
        })?;
        Ok(())
    }

    // ---- Command arms -----------------------------------------------------

    pub(super) fn create_session(
        &mut self,
        workspace: WorkspaceKey,
    ) -> Result<CommandResult, BackendError> {
        self.retain_session(&SessionKey {
            workspace: workspace.clone(),
            session: SessionId::new_provisional(),
        })?;
        // The identity was allocated above; publish and report it.
        let id = self
            .state
            .catalog
            .active_order
            .first()
            .cloned()
            .ok_or_else(|| {
                BackendError::new(ErrorCode::WorkerFailed, "session was not retained")
            })?;
        Ok(CommandResult::SessionCreated(SessionKey {
            workspace,
            session: id,
        }))
    }

    pub(super) fn open_session(&mut self, key: SessionKey) -> Result<CommandResult, BackendError> {
        self.validate_session(&key)?;
        self.retain_session(&key)?;
        Ok(CommandResult::SessionOpened(key))
    }

    pub(super) fn prompt(
        &mut self,
        request: RequestId,
        session: SessionKey,
        text: String,
        mode: PromptMode,
    ) -> Result<CommandResult, BackendError> {
        self.validate_session(&session)?;
        if text.trim().is_empty() {
            return Err(BackendError::new(
                ErrorCode::InvalidInput,
                "prompt text is empty",
            ));
        }
        if !self.is_open(&session.session) {
            return Err(BackendError::new(ErrorCode::NotOpen, "session is not open"));
        }
        let (queue, composer) = composer_for(mode);
        // Capture the effective selection at the moment the first prompt is
        // sent, so the session is never started from an earlier state.
        let selection = self.startup_selection(&session.session);
        let readiness = self
            .state
            .runtime
            .ensure_runtime(&session.session, selection)
            .map_err(|feedback| feedback_error(&session, feedback))?;
        match readiness {
            ExecutionReady::Attached => {
                match self
                    .state
                    .runtime
                    .send_command(&session.session, prompt_command(&text, mode))
                {
                    Ok(_request_id) => {
                        let lease = self.lease_for(&session);
                        let version = self
                            .state
                            .runtime
                            .deferred_prompt(&session.session)
                            .map(|receipt| receipt.version);
                        Ok(CommandResult::Delivered(DeliveryReceipt {
                            lease,
                            request,
                            prompt_version: version,
                        }))
                    }
                    Err(ExecutionFeedback::Busy) => {
                        // A contended runtime defers the intent without replay;
                        // the deferred prompt carries its own version so the
                        // client can retry exactly once.
                        self.state.runtime.defer_prompt(
                            &session.session,
                            text.clone(),
                            queue,
                            composer,
                        );
                        Ok(CommandResult::Delivered(
                            self.deferred_receipt(request, &session),
                        ))
                    }
                    Err(feedback) => Err(feedback_error(&session, feedback)),
                }
            }
            ExecutionReady::Starting => {
                // A start is in flight: hold the first prompt as a deferred
                // intent so it is delivered exactly once on attachment.
                self.state
                    .runtime
                    .defer_prompt(&session.session, text.clone(), queue, composer);
                Ok(CommandResult::Delivered(
                    self.deferred_receipt(request, &session),
                ))
            }
        }
    }

    /// A receipt for a deferred prompt. The backend correlation is the admitted
    /// request id; the prompt version identifies the deferred intent so the
    /// client can retry it exactly once.
    fn deferred_receipt(&self, request: RequestId, session: &SessionKey) -> DeliveryReceipt {
        let version = self
            .state
            .runtime
            .deferred_prompt(&session.session)
            .map(|receipt| receipt.version);
        DeliveryReceipt {
            lease: self.lease_for(session),
            request,
            prompt_version: version,
        }
    }

    /// The exact generation receipt for a session, or a zero-generation lease
    /// placeholder for a dormant identity.
    fn lease_for(&self, session: &SessionKey) -> RuntimeLease {
        self.state
            .runtime
            .lease(&session.session)
            .unwrap_or_else(|| RuntimeLease {
                service: self.service_id(),
                session: session.clone(),
                generation: 0,
            })
    }

    fn startup_selection(&self, id: &SessionId) -> RecordedSelection {
        self.state
            .sessions
            .get(id)
            .map(|resource| resource.settings.startup_selection())
            .unwrap_or_default()
    }

    pub(super) fn rename_session(
        &mut self,
        session: SessionKey,
        name: String,
    ) -> Result<CommandResult, BackendError> {
        self.validate_session(&session)?;
        if name.trim().is_empty() {
            return Err(BackendError::new(
                ErrorCode::InvalidInput,
                "session name is empty",
            ));
        }
        let readiness = self
            .state
            .runtime
            .ensure_runtime(&session.session, self.startup_selection(&session.session))
            .map_err(|feedback| feedback_error(&session, feedback))?;
        if readiness == ExecutionReady::Starting {
            return Err(BackendError::new(
                ErrorCode::Starting,
                "runtime start is in flight",
            ));
        }
        self.state
            .runtime
            .send_command(
                &session.session,
                serde_json::json!({"type": "set_session_name", "name": name.trim()}),
            )
            .map_err(|feedback| feedback_error(&session, feedback))?;
        if let Some(resource) = self.state.sessions.get_mut(&session.session) {
            resource.set_name(Some(name.trim().to_owned()));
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
        {
            let resource = self
                .state
                .sessions
                .get_mut(&session.session)
                .ok_or_else(|| BackendError::new(ErrorCode::NotOpen, "session is not open"))?;
            // Validate lifecycle: a settled settings operation is single-flight.
            if resource.settings.operation.is_some() {
                return Err(BackendError::new(
                    ErrorCode::Busy,
                    "a settings operation is already in flight",
                ));
            }
        }
        match intent {
            SettingsIntent::Refresh | SettingsIntent::Retry => {
                // Read the workspace's offline model/thinking catalog without
                // starting Pi, then publish the refreshed snapshot. A read
                // failure is recorded on the settings and reported as a typed
                // error rather than a fabricated success.
                self.refresh_settings_catalog(&session)
            }
            SettingsIntent::Model(choice) => {
                let identity = crate::pi::protocol::ModelIdentity {
                    provider: choice.provider.clone(),
                    id: choice.id.clone(),
                };
                self.apply_setter_command(
                    &session,
                    serde_json::json!({
                        "type": "set_model",
                        "provider": identity.provider,
                        "modelId": identity.id,
                    }),
                    "model change was refused",
                )
            }
            SettingsIntent::Thinking(ThinkingChoice(level)) => {
                let parsed = crate::pi::protocol::ThinkingLevel::from(level.clone());
                self.apply_setter_command(
                    &session,
                    serde_json::json!({"type": "set_thinking_level", "level": parsed.as_str()}),
                    "thinking change was refused",
                )
            }
        }
    }

    /// Reads the workspace's offline model/thinking catalog without starting Pi
    /// and adopts it into the session settings. A read failure is recorded as a
    /// typed settings failure; a success replaces the catalog and re-derives
    /// the local selection.
    fn refresh_settings_catalog(
        &mut self,
        session: &SessionKey,
    ) -> Result<CommandResult, BackendError> {
        let workspace_root = self.workspace_root(&session.workspace)?;
        let read = (self.state.offline_reader)(&workspace_root);
        let resource = self
            .state
            .sessions
            .get_mut(&session.session)
            .ok_or_else(|| BackendError::new(ErrorCode::NotOpen, "session is not open"))?;
        resource
            .settings
            .begin(SettingsStage::Loading, Instant::now());
        match read {
            Ok(settings) => {
                resource.settings.models = settings.models;
                resource.settings.local_capabilities = settings.capabilities;
                resource.settings.local_default = Some(settings.default);
                resource.settings.catalog_loading = false;
                resource.settings.catalog_loaded = true;
                resource.settings.catalog_error = None;
                // The offline read supplies the model catalog and its levels in
                // one pass, so the state and level facts are both complete; the
                // loading stage (which already marks history done) can finish.
                if let Some(operation) = resource.settings.operation.as_mut() {
                    operation.state_done = true;
                    operation.levels_done = true;
                }
                resource.settings.finish_if_ready();
                self.publish_session(&session.session)?;
                Ok(CommandResult::Applied { revision: 0 })
            }
            Err(message) => {
                resource.settings.catalog_error = Some(message.clone());
                resource
                    .settings
                    .fail(SettingsFailureKind::Read, message.clone());
                self.publish_session(&session.session)?;
                let mut error = BackendError::new(ErrorCode::ReadFailed, message);
                error.resource = Some(Box::new(minipi_api::identity::ResourceKey::Session(
                    session.clone(),
                )));
                Err(error)
            }
        }
    }

    /// Delivers one settings setter after ensuring a live generation. A start in
    /// flight is a typed `Starting` refusal rather than an accepted command the
    /// service cannot yet deliver; a delivery refusal records a settings
    /// failure and returns the typed error.
    fn apply_setter_command(
        &mut self,
        session: &SessionKey,
        command: serde_json::Value,
        refusal: &str,
    ) -> Result<CommandResult, BackendError> {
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
        if let Some(resource) = self.state.sessions.get_mut(&session.session) {
            resource
                .settings
                .begin(SettingsStage::Setting, Instant::now());
        }
        self.state
            .runtime
            .send_command(&session.session, command)
            .map_err(|feedback| {
                if let Some(resource) = self.state.sessions.get_mut(&session.session) {
                    resource
                        .settings
                        .fail(SettingsFailureKind::Rejected, refusal);
                }
                feedback_error(session, feedback)
            })?;
        self.publish_session(&session.session)?;
        Ok(CommandResult::Applied { revision: 0 })
    }

    pub(super) fn clear_queue(
        &mut self,
        lease: RuntimeLease,
    ) -> Result<CommandResult, BackendError> {
        self.validate_lease(&lease)?;
        self.state
            .runtime
            .send_command(
                &lease.session.session,
                serde_json::json!({"type": "clear_queue"}),
            )
            .map_err(|feedback| feedback_error(&lease.session, feedback))?;
        Ok(CommandResult::Applied { revision: 0 })
    }

    pub(super) fn stop_work(&mut self, lease: RuntimeLease) -> Result<CommandResult, BackendError> {
        self.validate_lease(&lease)?;
        // Clear the queue first so queued prompts are returned; abort then stops
        // the live turn. The clear acknowledgement precedes the abort, and this
        // does not release the process.
        self.state
            .runtime
            .send_command(
                &lease.session.session,
                serde_json::json!({"type": "clear_queue"}),
            )
            .map_err(|feedback| feedback_error(&lease.session, feedback))?;
        self.state
            .runtime
            .send_command(&lease.session.session, serde_json::json!({"type": "abort"}))
            .map_err(|feedback| feedback_error(&lease.session, feedback))?;
        Ok(CommandResult::Applied { revision: 0 })
    }

    pub(super) fn release_session(
        &mut self,
        lease: RuntimeLease,
    ) -> Result<CommandResult, BackendError> {
        self.validate_lease(&lease)?;
        // Exact-generation stop/drain: schedule the stop for the leased
        // generation only. The release acknowledgement is the matching stop
        // outcome observed through the runtime service; this reports the
        // scheduled lease.
        self.state
            .runtime
            .stop_generation(lease.session.session.clone(), lease.generation);
        Ok(CommandResult::Released { lease })
    }

    pub(super) fn prepare_session_close(
        &mut self,
        session: SessionKey,
    ) -> Result<CommandResult, BackendError> {
        self.validate_session(&session)?;
        if !self.is_open(&session.session) {
            return Err(BackendError::new(ErrorCode::NotOpen, "session is not open"));
        }
        // Preparation captures the exact generation without releasing anything.
        let generation = self.state.runtime.generation(&session.session);
        let token = self.allocate_preparation();
        self.state.session_closes.insert(
            token.sequence,
            SessionClosePreparation {
                session: session.clone(),
                generation,
            },
        );
        let lease = generation.map(|generation| RuntimeLease {
            service: self.service_id(),
            session: session.clone(),
            generation,
        });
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
        Ok(CommandResult::Applied { revision: 0 })
    }

    pub(super) fn commit_session_close(
        &mut self,
        token: PreparationToken,
    ) -> Result<CommandResult, BackendError> {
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
        match preparation.generation {
            Some(generation) => {
                self.state.runtime.close_session(&id, Some(generation));
                Ok(CommandResult::Released {
                    lease: RuntimeLease {
                        service: self.service_id(),
                        session: preparation.session.clone(),
                        generation,
                    },
                })
            }
            None => {
                self.state.runtime.close_session(&id, None);
                self.remove_session(&id)?;
                Ok(CommandResult::Applied { revision: 0 })
            }
        }
    }

    fn take_session_close(
        &mut self,
        token: &PreparationToken,
    ) -> Result<SessionClosePreparation, BackendError> {
        token.service.validate_service(&self.service_id())?;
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

    fn allocate_preparation(&mut self) -> PreparationToken {
        self.state.next_preparation = self.state.next_preparation.wrapping_add(1).max(1);
        PreparationToken {
            service: self.service_id(),
            sequence: self.state.next_preparation,
            revision: self.state.next_preparation,
        }
    }

    fn remove_session(&mut self, id: &SessionId) -> Result<(), BackendError> {
        self.state.sessions.remove(id);
        self.state.catalog.sessions.remove(id);
        self.state
            .catalog
            .active_order
            .retain(|candidate| candidate != id);
        let workspace = self.state.workspace.clone();
        self.inner.hub.publish(|state| {
            state.sessions.retain(|session| session.key.session != *id);
            BackendEvent::Diagnostic {
                resource: minipi_api::identity::ResourceKey::Session(SessionKey {
                    workspace: workspace.clone(),
                    session: id.clone(),
                }),
                error: BackendError::new(ErrorCode::NotFound, "session closed"),
            }
        })?;
        Ok(())
    }

    pub(super) fn respond_to_extension(
        &mut self,
        lease: RuntimeLease,
        request: String,
        answer: ExtensionAnswer,
    ) -> Result<CommandResult, BackendError> {
        self.validate_lease(&lease)?;
        let mut response = serde_json::json!({"type": "extension_ui_response", "id": request});
        match answer {
            ExtensionAnswer::Cancel => {
                response["cancelled"] = serde_json::Value::Bool(true);
            }
            ExtensionAnswer::Confirm(confirmed) => {
                response["confirmed"] = serde_json::Value::Bool(confirmed);
            }
            ExtensionAnswer::Text(text) => {
                response["value"] = serde_json::Value::String(text);
            }
        }
        self.state
            .runtime
            .send_command(&lease.session.session, response)
            .map_err(|feedback| feedback_error(&lease.session, feedback))?;
        Ok(CommandResult::Applied { revision: 0 })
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
        // Capture exactly the generations the retained sessions own now. Commit
        // revalidates them, so a session that starts or exits in between cannot
        // satisfy the captured leases.
        let leases: Vec<RuntimeLease> = self
            .state
            .sessions
            .keys()
            .filter_map(|id| self.state.runtime.lease(id))
            .collect();
        let token = self.allocate_preparation();
        self.state.workspace_releases.insert(
            token.sequence,
            WorkspaceReleasePreparation {
                workspace: workspace.clone(),
                leases: leases.clone(),
            },
        );
        Ok(CommandResult::Prepared(ReleasePreparation {
            token,
            leases,
        }))
    }

    pub(super) fn validate_workspace_release(
        &mut self,
        token: PreparationToken,
    ) -> Result<QueryResult, BackendError> {
        token.service.validate_service(&self.service_id())?;
        let preparation = self
            .state
            .workspace_releases
            .get(&token.sequence)
            .ok_or_else(|| {
                BackendError::new(ErrorCode::NotFound, "no workspace release for this token")
            })?;
        // Every captured generation must still be the current one.
        for lease in &preparation.leases {
            let current = self.state.runtime.lease(&lease.session.session);
            match current {
                Some(current) => lease.validate_current(&current)?,
                None => {
                    return Err(BackendError::new(
                        ErrorCode::StaleGeneration,
                        "captured session no longer owns a generation",
                    ));
                }
            }
        }
        Ok(QueryResult::ReleaseValidated(ReleasePreparation {
            token,
            leases: preparation.leases.clone(),
        }))
    }

    pub(super) fn approve_workspace_release(
        &mut self,
        token: PreparationToken,
        leases: Vec<RuntimeLease>,
    ) -> Result<CommandResult, BackendError> {
        token.service.validate_service(&self.service_id())?;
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
        Ok(CommandResult::Applied { revision: 0 })
    }

    pub(super) fn cancel_workspace_release(
        &mut self,
        token: PreparationToken,
    ) -> Result<CommandResult, BackendError> {
        token.service.validate_service(&self.service_id())?;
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
        Ok(CommandResult::Applied { revision: 0 })
    }

    pub(super) fn commit_workspace_release(
        &mut self,
        token: PreparationToken,
    ) -> Result<CommandResult, BackendError> {
        token.service.validate_service(&self.service_id())?;
        let preparation = self
            .state
            .workspace_releases
            .remove(&token.sequence)
            .ok_or_else(|| {
                BackendError::new(ErrorCode::NotFound, "no workspace release for this token")
            })?;
        // Commit is not cancellable. Revalidate each captured generation, then
        // schedule the exact stop. A stop failure after commit is partial
        // teardown, never rollback.
        let mut failures = Vec::new();
        for lease in &preparation.leases {
            match self.state.runtime.lease(&lease.session.session) {
                Some(current) => {
                    if let Err(error) = lease.validate_current(&current) {
                        failures.push(error);
                        continue;
                    }
                }
                None => continue,
            }
            self.state
                .runtime
                .stop_generation(lease.session.session.clone(), lease.generation);
        }
        if !failures.is_empty() {
            let mut error = BackendError::new(
                ErrorCode::PartialTeardown,
                "workspace release committed with unreleased sessions",
            );
            error.resource = Some(Box::new(minipi_api::identity::ResourceKey::Workspace(
                preparation.workspace.clone(),
            )));
            return Err(error);
        }
        Ok(CommandResult::Applied { revision: 0 })
    }

    pub(super) fn workspace_release_progress(
        &mut self,
        token: PreparationToken,
    ) -> Result<QueryResult, BackendError> {
        token.service.validate_service(&self.service_id())?;
        let preparation = self
            .state
            .workspace_releases
            .get(&token.sequence)
            .ok_or_else(|| {
                BackendError::new(ErrorCode::NotFound, "no workspace release for this token")
            })?;
        let mut pending = Vec::new();
        let mut released = Vec::new();
        for lease in &preparation.leases {
            match self.state.runtime.lease(&lease.session.session) {
                Some(current) if &current == lease => pending.push(lease.clone()),
                _ => released.push(lease.clone()),
            }
        }
        Ok(QueryResult::ReleaseProgress(ReleaseProgress {
            pending,
            released,
            failures: Vec::new(),
        }))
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
        _since: Option<String>,
    ) -> Result<QueryResult, BackendError> {
        self.validate_session(&session)?;
        let resource = self
            .state
            .sessions
            .get(&session.session)
            .ok_or_else(|| BackendError::new(ErrorCode::NotOpen, "session is not open"))?;
        // The retained projection owns the applied history; a saved session
        // file is read back into a batch without starting Pi. An identity whose
        // file is absent reports an empty batch rather than fabricating entries.
        let batch = match resource.summary().session_file.clone() {
            Some(path) => crate::pi::history::saved::read_saved_history(&path, &session.session)
                .map(|saved| saved.batch)
                .map_err(|error| BackendError::new(ErrorCode::ReadFailed, error.to_string()))?,
            None => minipi_domain::session::history::HistoryBatch {
                entries: Vec::new(),
                leaf_id: resource.conversation().leaf_id.clone(),
            },
        };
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
        Ok(QueryResult::Settings(Box::new(super::settings_snapshot(
            resource,
        ))))
    }

    // ---- Lease helpers ----------------------------------------------------

    fn validate_lease(&self, lease: &RuntimeLease) -> Result<(), BackendError> {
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
