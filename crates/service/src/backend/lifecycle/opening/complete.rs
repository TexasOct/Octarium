//! Opening completion phase: outcome settlement, transition fencing and selection checks.
//!
//! Retained outcomes are applied in arrival order under the current incarnation; a transition
//! fences the work it superseded instead of settling it.

use octarium_agent_protocol::ModelCatalog as OfflineSettings;
use octarium_api::{BackendError, CommandResult, ErrorCode, identity::SessionKey};

use super::{Outcome, Pending, session_error};
use crate::{
    backend::LocalBackendWorker,
    domain::{HistoryApplyMode, HistoryEffect, SessionId},
    sessions::{SettingsFailureKind, service::RuntimeAdapter},
};

impl<A: RuntimeAdapter + 'static> LocalBackendWorker<A> {
    pub(in crate::backend) fn invalidate_opening_transitions(
        &mut self,
        changed: &mut Vec<SessionId>,
    ) {
        let ids: Vec<_> = self
            .state
            .sessions
            .opening
            .sessions
            .keys()
            .cloned()
            .collect();
        for id in ids {
            if self.invalidate_opening_transition(&id) {
                changed.push(id);
            }
        }
    }

    /// Finalizes an opening fence before publishing the transition it protects.
    pub(in crate::backend) fn invalidate_opening_transition(&mut self, id: &SessionId) -> bool {
        let Some(opening) = self.state.sessions.opening.sessions.get(id) else {
            return false;
        };
        let transitioning = self.state.services.runtime.is_starting(id)
            || self.opening_workspace_prepared(&self.state.services.workspace)
            || self.state.services.runtime.generation(id).is_some()
            || self
                .state
                .sessions
                .sessions
                .get(id)
                .is_some_and(|resource| {
                    !matches!(
                        resource.close_phase(),
                        crate::sessions::resource::ClosePhase::Open
                    ) || resource.workspace_switch_prepared()
                });
        if !transitioning || opening.transitioned {
            return false;
        }
        let incarnation = self.state.sessions.opening.token();
        let opening = self
            .state
            .sessions
            .opening
            .sessions
            .get_mut(id)
            .expect("opening");
        opening.incarnation = incarnation;
        self.state
            .sessions
            .opening
            .open_epochs
            .insert(id.clone(), incarnation);
        opening.transitioned = true;
        if opening.history_loading {
            opening.history_loading = false;
            opening.history_error = Some(session_error(
                &SessionKey {
                    workspace: self.state.services.workspace.clone(),
                    session: id.clone(),
                },
                ErrorCode::ReadFailed,
                "History load interrupted by session transition; Retry after returning to the session",
            ));
        }
        self.flush_catalog_diagnostics(id);
        true
    }

    pub(in crate::backend) fn receive_opening(&mut self, changed: &mut Vec<SessionId>) {
        self.settle_history_previews();
        for _ in 0..crate::sessions::service::EVENT_QUOTA {
            let Ok(outcome) = self.state.sessions.opening.rx.try_recv() else {
                break;
            };
            if !self.state.sessions.opening.claim_producer(outcome.id) {
                continue;
            }
            match outcome.outcome {
                Outcome::PageCleanup => {}
                Outcome::Project(token, result) => {
                    if let Some(Pending::Project(completion)) =
                        self.state.sessions.opening.pending.remove(&token)
                    {
                        self.complete_opening_query(completion, result);
                    }
                }
                Outcome::Preview(token, result) => {
                    if let Some(pending) = self.state.sessions.opening.previews.get_mut(&token)
                        && pending.result.is_none()
                    {
                        pending.result = Some(result);
                    }
                    self.settle_history_previews();
                }
                Outcome::Discovery(token, result) => {
                    let Some(pending) = self.state.sessions.opening.pending.remove(&token) else {
                        continue;
                    };
                    match pending {
                        Pending::Open(key, incarnation, completion) => {
                            let result = result
                                .map_err(|detail| {
                                    session_error(&key, ErrorCode::ReadFailed, detail)
                                })
                                .and_then(|summaries| {
                                    self.validate_session(&key)?;
                                    if self.state.sessions.opening.open_epochs.get(&key.session)
                                        != Some(&incarnation)
                                    {
                                        return Err(session_error(
                                            &key,
                                            ErrorCode::Rejected,
                                            "Session opening was replaced",
                                        ));
                                    }
                                    if token == self.state.sessions.opening.discovery {
                                        self.merge_catalog_sessions(summaries)?;
                                    } else if !self
                                        .state
                                        .sessions
                                        .sessions
                                        .contains_key(&key.session)
                                    {
                                        self.merge_catalog_sessions(
                                            summaries
                                                .into_iter()
                                                .filter(|saved| saved.summary.id == key.session)
                                                .collect(),
                                        )?;
                                    }
                                    #[cfg(test)]
                                    if std::mem::take(
                                        &mut self
                                            .state
                                            .sessions
                                            .opening
                                            .hold_next_saved_registration,
                                    ) {
                                        return self.test_with_opening_producers_held(|worker| {
                                            worker.open_session(key)
                                        });
                                    }
                                    self.open_session(key)
                                });
                            self.complete_opening_command(completion, result);
                        }
                        Pending::Discover(workspace, completion) => {
                            let result = result
                                .map_err(|detail| BackendError::new(ErrorCode::ReadFailed, detail))
                                .and_then(|summaries| {
                                    self.validate_workspace(&workspace)?;
                                    if token != self.state.sessions.opening.discovery {
                                        return Err(BackendError::new(
                                            ErrorCode::Rejected,
                                            "Session discovery was superseded",
                                        ));
                                    }
                                    self.merge_catalog_sessions(summaries)?;
                                    self.discover_sessions(workspace)
                                });
                            self.complete_opening_query(completion, result);
                        }
                        Pending::Catalog(_, _) | Pending::Project(_) => {
                            unreachable!("discovery token belongs to discovery")
                        }
                    }
                }
                Outcome::History(key, incarnation, revision, result, catalog) => {
                    if !self
                        .state
                        .sessions
                        .opening
                        .sessions
                        .get(&key.session)
                        .is_some_and(|opening| opening.incarnation == incarnation)
                    {
                        continue;
                    }
                    self.state
                        .sessions
                        .opening
                        .sessions
                        .get_mut(&key.session)
                        .expect("opening")
                        .history_loading = false;
                    changed.push(key.session.clone());
                    if !self.opening_eligible(&key, incarnation)
                        || self.state.sessions.sessions[&key.session]
                            .transcript_revision()
                            .sources
                            != revision
                    {
                        let detail = "History load interrupted by session transition; Retry after returning to the session";
                        self.state
                            .sessions
                            .opening
                            .sessions
                            .get_mut(&key.session)
                            .expect("opening")
                            .history_error =
                            Some(session_error(&key, ErrorCode::ReadFailed, detail));
                        if self
                            .state
                            .services
                            .runtime
                            .generation(&key.session)
                            .is_none()
                        {
                            let resource = self
                                .state
                                .sessions
                                .sessions
                                .get_mut(&key.session)
                                .expect("resource");
                            let loading = resource.settings.catalog_loading;
                            let operation = resource.settings.operation.clone();
                            resource.settings.fail(SettingsFailureKind::Read, detail);
                            resource.settings.catalog_loading = loading;
                            if loading {
                                resource.settings.operation = operation;
                            }
                            changed.push(key.session.clone());
                        }
                        self.flush_catalog_diagnostics(&key.session);
                        continue;
                    }
                    let result = (*result).and_then(|opening| {
                        catalog.admit_opening(opening).map_err(|error| {
                            BackendError::new(ErrorCode::ReadFailed, error.to_string())
                        })
                    });
                    let native = if result.is_ok() {
                        self.state
                            .services
                            .runtime
                            .refresh_native_identity(&key.session)
                    } else {
                        None
                    };
                    let resource = self
                        .state
                        .sessions
                        .sessions
                        .get_mut(&key.session)
                        .expect("resource");
                    if let Some(native) = native {
                        resource.adopt_native_session_id(native);
                    }
                    match result {
                        Ok(opening) => {
                            let saved = opening.history;
                            resource
                                .conversation_mut()
                                .subagent_observation
                                .restore(*saved.observation);
                            for entry in &saved.batch.entries {
                                if let crate::domain::session::history::SessionEntryKind::Message(
                                    message,
                                ) = &entry.kind
                                {
                                    resource.cache_first_message(message);
                                }
                            }
                            for effect in resource
                                .apply_labeled_history_batch(saved.batch, HistoryApplyMode::Full)
                            {
                                match effect {
                                    HistoryEffect::SessionName(name) => resource.set_name(name),
                                }
                            }
                            let selection = saved.selection;
                            let conversation = resource.conversation_mut();
                            conversation.current_provider =
                                selection.model.as_ref().map(|m| m.provider.clone());
                            conversation.current_model =
                                selection.model.as_ref().map(|m| m.id.clone());
                            conversation.current_thinking_level = selection
                                .thinking
                                .as_ref()
                                .map(|level| level.as_str().to_owned());
                            resource.settings.recorded = Some(selection);
                            if !resource.settings.local_explicit
                                && !resource.settings.catalog_loading
                                && resource.settings.catalog_loaded
                                && resource.settings.catalog_error.is_none()
                                && let Some(default) = &resource.settings.local_default
                            {
                                resource.settings.local = Some(OfflineSettings::selection(
                                    &resource.settings.models,
                                    &resource.settings.local_capabilities,
                                    default,
                                    resource.settings.recorded.as_ref(),
                                    &key.session.0,
                                ));
                                resource.settings.sync_local_levels();
                            }
                            if !resource.settings.catalog_loading {
                                resource.settings.operation = None;
                            }
                            self.state
                                .sessions
                                .opening
                                .sessions
                                .get_mut(&key.session)
                                .expect("opening")
                                .source_revision = resource.transcript_revision().sources;
                        }
                        Err(error) => {
                            let detail = error.detail.clone();
                            let loading = resource.settings.catalog_loading;
                            let operation = resource.settings.operation.clone();
                            resource
                                .settings
                                .fail(SettingsFailureKind::Read, detail.clone());
                            resource.settings.catalog_loading = loading;
                            if loading {
                                resource.settings.operation = operation;
                            }
                            self.state
                                .sessions
                                .opening
                                .sessions
                                .get_mut(&key.session)
                                .expect("opening")
                                .history_error = Some(session_error(&key, error.code, detail));
                        }
                    }
                    self.flush_catalog_diagnostics(&key.session);
                    self.check_opening_selection(&key);
                    changed.push(key.session);
                }
                Outcome::Catalog(key, incarnation, token, result) => {
                    let Some(Pending::Catalog(pending_key, completion)) =
                        self.state.sessions.opening.pending.remove(&token)
                    else {
                        continue;
                    };
                    let eligible = pending_key == key
                        && self.opening_eligible(&key, incarnation)
                        && self
                            .state
                            .sessions
                            .opening
                            .sessions
                            .get(&key.session)
                            .is_some_and(|opening| {
                                opening.catalog == token
                                    && self.state.sessions.sessions[&key.session]
                                        .settings
                                        .catalog_loading
                                    && self.state.sessions.sessions[&key.session]
                                        .transcript_revision()
                                        .sources
                                        == opening.source_revision
                                    && self.state.sessions.sessions[&key.session].settings.context
                                        == opening.catalog_context
                            });
                    if !eligible {
                        if self
                            .state
                            .sessions
                            .opening
                            .sessions
                            .get(&key.session)
                            .is_some_and(|opening| {
                                opening.incarnation == incarnation
                                    && opening.catalog == token
                                    && self.state.sessions.sessions[&key.session].settings.context
                                        == opening.catalog_context
                            })
                            && self
                                .state
                                .services
                                .runtime
                                .generation(&key.session)
                                .is_none()
                        {
                            self.state.sessions.sessions.get_mut(&key.session).expect("resource").settings.fail(SettingsFailureKind::Read, "Settings load interrupted by session transition; Retry after returning to the session");
                            changed.push(key.session.clone());
                        }
                        if let Some(completion) = completion {
                            self.complete_opening_command(completion, Err(session_error(&key, ErrorCode::Rejected, "Settings load interrupted by session transition; Retry after returning to the session")));
                        }
                        continue;
                    }
                    let history_pending =
                        self.state.sessions.opening.sessions[&key.session].history_loading;
                    let history_failed = self.state.sessions.opening.sessions[&key.session]
                        .history_error
                        .is_some();
                    let resource = self
                        .state
                        .sessions
                        .sessions
                        .get_mut(&key.session)
                        .expect("resource");
                    resource.settings.catalog_loading = false;
                    let result = match result {
                        Ok(data) => {
                            if !resource.settings.local_explicit
                                && !history_pending
                                && !history_failed
                            {
                                resource.settings.local = Some(OfflineSettings::selection(
                                    &data.models,
                                    &data.capabilities,
                                    &data.default,
                                    resource.settings.recorded.as_ref(),
                                    &key.session.0,
                                ));
                            }
                            resource.settings.models = data.models;
                            resource.settings.local_capabilities = data.capabilities;
                            resource.settings.local_default = Some(data.default);
                            resource.settings.catalog_loaded = true;
                            resource.settings.catalog_error = None;
                            resource.settings.sync_local_levels();
                            resource.settings.finish_explicit_recovery();
                            resource.settings.operation = None;
                            Ok(CommandResult::Applied { revision: 0 })
                        }
                        Err(detail) => {
                            resource.settings.catalog_error = Some(detail.clone());
                            self.state
                                .sessions
                                .opening
                                .sessions
                                .get_mut(&key.session)
                                .expect("opening")
                                .deferred_catalog_diagnostics
                                .push(detail.clone());
                            resource
                                .settings
                                .fail(SettingsFailureKind::Read, detail.clone());
                            Err(session_error(&key, ErrorCode::ReadFailed, detail))
                        }
                    };
                    self.flush_catalog_diagnostics(&key.session);
                    if let Some(completion) = completion {
                        self.complete_opening_command(completion, result);
                    }
                    self.check_opening_selection(&key);
                    changed.push(key.session);
                }
            }
        }
        let queries = std::mem::take(&mut self.state.sessions.opening.history_queries);
        for (key, incarnation, since, completion) in queries {
            if !self
                .state
                .sessions
                .opening
                .sessions
                .get(&key.session)
                .is_some_and(|opening| opening.incarnation == incarnation)
            {
                self.complete_opening_query(
                    completion,
                    Err(session_error(
                        &key,
                        ErrorCode::Rejected,
                        "Session opening was replaced",
                    )),
                );
            } else if self.state.sessions.opening.sessions[&key.session].history_loading {
                self.state.sessions.opening.history_queries.push((
                    key,
                    incarnation,
                    since,
                    completion,
                ));
            } else {
                let result = self.session_history(key, since);
                self.complete_opening_query(completion, result);
            }
        }
    }

    fn opening_eligible(&self, key: &SessionKey, incarnation: u64) -> bool {
        self.state.services.workspace == key.workspace
            && !self.opening_workspace_prepared(&key.workspace)
            && self
                .state
                .sessions
                .opening
                .sessions
                .get(&key.session)
                .is_some_and(|opening| opening.incarnation == incarnation)
            && !self.state.services.runtime.is_starting(&key.session)
            && self
                .state
                .services
                .runtime
                .generation(&key.session)
                .is_none()
            && self
                .state
                .sessions
                .sessions
                .get(&key.session)
                .is_some_and(|resource| {
                    matches!(
                        resource.close_phase(),
                        crate::sessions::resource::ClosePhase::Open
                    ) && !resource.workspace_switch_prepared()
                })
    }

    fn check_opening_selection(&mut self, key: &SessionKey) {
        // Session-discovered choices are opaque until attachment. An empty
        // offline catalog cannot invalidate cached display values or authorize
        // replaying them into a different native conversation.
        if self
            .state
            .services
            .runtime
            .session_profile(&key.session)
            .is_some_and(|profile| {
                profile.settings_discovery() == octarium_agent_protocol::SettingsDiscovery::Session
            })
        {
            return;
        }
        let opening = &self.state.sessions.opening.sessions[&key.session];
        let resource = self
            .state
            .sessions
            .sessions
            .get_mut(&key.session)
            .expect("resource");
        if opening.history_loading
            || opening.history_error.is_some()
            || resource.settings.catalog_loading
            || resource.settings.catalog_error.is_some()
            || !resource.settings.catalog_loaded
        {
            return;
        }
        if resource
            .settings
            .recorded
            .as_ref()
            .is_some_and(|selection| selection.model.is_some())
            && resource
                .settings
                .local
                .as_ref()
                .and_then(|selection| selection.model.as_ref())
                .is_none()
        {
            resource.settings.fail(
                SettingsFailureKind::Read,
                "Saved model is unavailable; select an available model",
            );
        } else if resource
            .settings
            .local
            .as_ref()
            .and_then(|selection| selection.model.as_ref())
            .is_some_and(|selected| {
                !resource
                    .settings
                    .models
                    .iter()
                    .any(|model| model.identity() == selected.identity())
            })
        {
            resource.settings.fail(
                SettingsFailureKind::Read,
                "Selected model is unavailable; select an available model",
            );
        }
    }
}
