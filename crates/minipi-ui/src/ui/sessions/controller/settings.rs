use super::{
    AppContext, ClosePhase, ConversationPhase, DiagnosticOrigin, Instant, RuntimeReady,
    SessionController, SessionId, SessionRuntime, json,
};
use crate::pi::protocol::{
    RpcResponse, decode_levels, decode_model, decode_models, decode_selection,
};
use crate::sessions::PendingCommand;
use crate::sessions::{SettingsFailureKind, SettingsIntent, SettingsStage};

impl<R: SessionRuntime + 'static> SessionController<R> {
    pub(super) fn refresh_after_thinking_event<C: AppContext>(
        &mut self,
        id: &SessionId,
        cx: &mut C,
    ) {
        let Some(resource) = self.resource(id).cloned() else {
            return;
        };
        if !resource.read_with(cx, |r, _| {
            matches!(r.close_phase(), ClosePhase::Open) && !r.workspace_switch_prepared()
        }) {
            return;
        }
        if resource.read_with(cx, |r, _| {
            r.settings
                .operation
                .as_ref()
                .is_some_and(|o| o.stage == SettingsStage::Setting)
        }) {
            return;
        }
        let context = resource.update(cx, |r, cx| {
            let context = r
                .settings
                .begin(SettingsStage::Synchronizing, Instant::now());
            cx.notify();
            context
        });
        self.sessions
            .get_mut(id)
            .expect("open")
            .host
            .settings_context = context;
        if resource.read_with(cx, |r, _| r.settings.catalog_loading) {
            self.deliver_settings(id, json!({"type":"get_available_models"}), cx);
        }
        self.deliver_settings(id, json!({"type":"get_state"}), cx);
    }
    pub(in crate::ui) fn settings_intent<C: AppContext>(
        &mut self,
        id: &SessionId,
        intent: SettingsIntent,
        cx: &mut C,
    ) {
        let Some(resource) = self.resource(id).cloned() else {
            return;
        };
        let mutation = matches!(
            intent,
            SettingsIntent::Model(_) | SettingsIntent::Thinking(_)
        );
        // Only a model change waits for the turn to settle; a thinking-level
        // change is valid while the session is streaming.
        let requires_settled = matches!(intent, SettingsIntent::Model(_));
        if mutation
            && resource.read_with(cx, |r, _| {
                r.settings.catalog_loading
                    || r.settings.failure.as_ref().is_some_and(|f| {
                        matches!(
                            f.kind,
                            SettingsFailureKind::Sync | SettingsFailureKind::UnknownOutcome
                        )
                    })
            })
        {
            return;
        }
        let eligible = resource.read_with(cx, |r, _| {
            matches!(r.close_phase(), ClosePhase::Open)
                && !r.workspace_switch_prepared()
                && (!requires_settled
                    || matches!(r.conversation().phase, ConversationPhase::Settled))
        }) && self.sessions.get(id).is_some_and(|o| {
            o.host.pending_settings.is_none()
                && (!requires_settled
                    || (o.host.pending_prompt.is_none()
                        && !o.host.pending.values().any(|p| p.kind == "prompt")))
        });
        if !eligible {
            resource.update(cx, |r, cx| {
                if r.settings.operation.is_none() {
                    r.settings
                        .fail(SettingsFailureKind::Busy, "Wait until the session settles");
                }
                cx.notify();
            });
            return;
        }
        let occupied = resource.read_with(cx, |r, _| r.settings.operation.is_some());
        if occupied {
            return;
        }
        if !resource.read_with(cx, |r, _| r.has_runtime()) {
            if self.sessions[id].host.start_token.is_some()
                || self.sessions[id].host.start_retry.is_some()
            {
                return;
            }
            match intent {
                SettingsIntent::Refresh | SettingsIntent::Retry => {
                    self.load_history(id, cx);
                    self.load_offline_settings(id, cx);
                }
                SettingsIntent::Model(pair) => resource.update(cx, |r, cx| {
                    let model = r
                        .settings
                        .models
                        .iter()
                        .find(|m| m.identity() == pair)
                        .cloned();
                    let capability = r
                        .settings
                        .local_capabilities
                        .iter()
                        .find(|c| c.model == pair)
                        .cloned();
                    if let (Some(model), Some(capability)) = (model, capability) {
                        r.settings.local = Some(crate::pi::protocol::SelectionSnapshot {
                            session_id: id.0.clone(),
                            model: Some(model),
                            thinking_level: Some(capability.default_thinking),
                            is_streaming: None,
                            is_compacting: None,
                            session_name: None,
                            session_file: None,
                        });
                        r.settings.local_explicit = true;
                        r.settings.failure = None;
                        r.settings.sync_local_levels();
                    } else {
                        r.settings.fail(
                            SettingsFailureKind::Rejected,
                            "Model capabilities are unavailable",
                        );
                    }
                    cx.notify();
                }),
                SettingsIntent::Thinking(level) => resource.update(cx, |r, cx| {
                    if level.is_known()
                        && r.settings.levels.contains(&level)
                        && r.settings
                            .local
                            .as_ref()
                            .and_then(|s| s.model.as_ref())
                            .map(|m| m.identity())
                            == r.settings.levels_model
                    {
                        if let Some(local) = &mut r.settings.local {
                            local.thinking_level = Some(level);
                            r.settings.local_explicit = true;
                            r.settings.failure = None;
                        }
                    } else {
                        r.settings.fail(
                            SettingsFailureKind::Rejected,
                            "Thinking level is unavailable for this model",
                        );
                    }
                    cx.notify();
                }),
            }
            return;
        }
        // Save only UNSENT work before ensure_runtime: attachment can flush it synchronously.
        self.sessions
            .get_mut(id)
            .expect("open")
            .host
            .pending_settings = Some(intent);
        self.sessions
            .get_mut(id)
            .expect("open")
            .host
            .pending_settings_deadline = Some(Instant::now() + std::time::Duration::from_secs(30));
        match self.ensure_runtime_inner(id, cx) {
            Ok(RuntimeReady::Attached) => self.flush_settings(id, cx),
            Ok(RuntimeReady::Starting) => {
                let catalog = matches!(
                    self.sessions[id].host.pending_settings,
                    Some(SettingsIntent::Refresh)
                );
                let deferred_model = matches!(
                    self.sessions[id].host.pending_settings,
                    Some(SettingsIntent::Model(_))
                );
                if catalog || deferred_model {
                    resource.update(cx, |r, cx| {
                        let recovering = r.settings.failure.as_ref().is_some_and(|f| {
                            matches!(
                                f.kind,
                                SettingsFailureKind::Sync | SettingsFailureKind::UnknownOutcome
                            )
                        });
                        r.settings.begin(
                            if recovering {
                                SettingsStage::Synchronizing
                            } else {
                                SettingsStage::Loading
                            },
                            Instant::now(),
                        );
                        r.settings.catalog_loading = catalog;
                        cx.notify();
                    });
                }
            }
            Err(super::CommandFeedback::Busy) => {}
            Err(error) => {
                self.sessions
                    .get_mut(id)
                    .expect("open")
                    .host
                    .pending_settings = None;
                self.sessions
                    .get_mut(id)
                    .expect("open")
                    .host
                    .pending_settings_deadline = None;
                resource.update(cx, |r, cx| {
                    r.settings
                        .fail(SettingsFailureKind::Read, format!("{error:?}"));
                    cx.notify();
                });
            }
        }
    }

    pub(super) fn flush_settings<C: AppContext>(&mut self, id: &SessionId, cx: &mut C) {
        let Some(owned) = self.sessions.get_mut(id) else {
            return;
        };
        if owned.host.start_token.is_some() || !owned.resource.read_with(cx, |r, _| r.has_runtime())
        {
            return;
        }
        if matches!(
            owned.host.pending_settings,
            Some(SettingsIntent::Thinking(_))
        ) && owned.resource.read_with(cx, |r, _| {
            r.settings.levels_model.is_none() && r.settings.failure.is_none()
        }) {
            return;
        }
        let Some(intent) = owned.host.pending_settings.take() else {
            return;
        };
        owned.host.pending_settings_deadline = None;
        let resource = owned.resource.clone();
        let prompt_pending = owned.host.pending_prompt.is_some()
            || owned.host.pending.values().any(|p| p.kind == "prompt");
        let mutation = matches!(
            intent,
            SettingsIntent::Model(_) | SettingsIntent::Thinking(_)
        );
        // Model changes wait for a settled turn; thinking-level changes do not.
        let requires_settled = matches!(intent, SettingsIntent::Model(_));
        let allowed = resource.read_with(cx, |r, _| {
            matches!(r.close_phase(), ClosePhase::Open)
                && !r.workspace_switch_prepared()
                && (!requires_settled
                    || (matches!(r.conversation().phase, ConversationPhase::Settled)
                        && !prompt_pending))
                && r.settings.operation.is_none()
                && match &intent {
                    SettingsIntent::Model(pair) => {
                        r.settings.models.iter().any(|m| m.identity() == *pair)
                    }
                    SettingsIntent::Thinking(level) => {
                        level.is_known()
                            && r.settings.levels_model.is_some()
                            && r.settings
                                .confirmed
                                .as_ref()
                                .and_then(|s| s.model.as_ref())
                                .is_some_and(|m| {
                                    m.reasoning
                                        || r.settings.levels
                                            != [crate::pi::protocol::ThinkingLevel::Off]
                                })
                            && r.settings.levels.contains(level)
                            && r.settings
                                .confirmed
                                .as_ref()
                                .and_then(|s| s.model.as_ref())
                                .map(|m| m.identity())
                                == r.settings.levels_model
                    }
                    _ => true,
                }
        });
        if !allowed {
            resource.update(cx, |r, cx| {
                r.settings.fail(
                    SettingsFailureKind::Busy,
                    "Selection is no longer available; refresh after the session settles",
                );
                cx.notify();
            });
            return;
        }
        if let SettingsIntent::Model(pair) = &intent
            && resource.read_with(cx, |r, _| {
                r.settings.runtime_confirmed
                    && r.settings
                        .confirmed
                        .as_ref()
                        .and_then(|s| s.model.as_ref())
                        .is_some_and(|m| m.identity() == *pair)
            })
        {
            return;
        }
        let load_catalog = matches!(intent, SettingsIntent::Refresh);
        let sync_retry = matches!(intent, SettingsIntent::Retry | SettingsIntent::Refresh)
            && resource.read_with(cx, |r, _| {
                r.settings.failure.as_ref().is_some_and(|f| {
                    matches!(
                        f.kind,
                        SettingsFailureKind::Sync | SettingsFailureKind::UnknownOutcome
                    )
                })
            });
        let stage = if mutation {
            SettingsStage::Setting
        } else if sync_retry {
            SettingsStage::Synchronizing
        } else {
            SettingsStage::Loading
        };
        let context = resource.update(cx, |r, cx| {
            let c = r.settings.begin(stage, Instant::now());
            cx.notify();
            c
        });
        self.sessions
            .get_mut(id)
            .expect("open")
            .host
            .settings_context = context;
        match intent {
            SettingsIntent::Model(pair) => self.deliver_settings(
                id,
                json!({"type":"set_model","provider":pair.provider,"modelId":pair.id}),
                cx,
            ),
            SettingsIntent::Thinking(level) => self.deliver_settings(
                id,
                json!({"type":"set_thinking_level","level":level.as_str()}),
                cx,
            ),
            SettingsIntent::Refresh | SettingsIntent::Retry => {
                if !sync_retry || load_catalog {
                    resource.update(cx, |r, cx| {
                        r.settings.catalog_loading = true;
                        r.settings.catalog_error = None;
                        cx.notify();
                    });
                    self.deliver_settings(id, json!({"type":"get_available_models"}), cx);
                }
                self.deliver_settings(id, json!({"type":"get_state"}), cx);
            }
        }
    }

    fn deliver_settings<C: AppContext>(
        &mut self,
        id: &SessionId,
        command: serde_json::Value,
        cx: &mut C,
    ) {
        let catalog = command["type"] == "get_available_models";
        if let Err(error) = self.send(id, command) {
            if catalog && let Some(resource) = self.resource(id) {
                resource.update(cx, |r, cx| {
                    r.settings.catalog_error = Some(format!("{error:?}"));
                    cx.notify();
                });
                // The catalog never reached Pi. This is still model discovery
                // failing, so the diagnostic row may offer its retry.
                self.diagnostic_with_origin(
                    id,
                    format!("{error:?}"),
                    DiagnosticOrigin::ModelDiscovery,
                    cx,
                );
            }
            self.fail_settings(id, format!("{error:?}"), false, cx);
        }
    }

    pub(super) fn fail_settings<C: AppContext>(
        &mut self,
        id: &SessionId,
        detail: String,
        uncertain: bool,
        cx: &mut C,
    ) {
        if let Some(resource) = self.resource(id) {
            resource.update(cx, |r, cx| {
                let stage = r.settings.operation.as_ref().map(|op| op.stage);
                let kind = match stage {
                    Some(SettingsStage::Setting) if uncertain => {
                        SettingsFailureKind::UnknownOutcome
                    }
                    Some(SettingsStage::Setting) => SettingsFailureKind::Rejected,
                    Some(SettingsStage::Synchronizing) => SettingsFailureKind::Sync,
                    _ => SettingsFailureKind::Read,
                };
                r.settings.fail(kind, detail);
                cx.notify();
            });
        }
    }

    /// Returns true for selection commands handled here. State identity is checked
    /// by the existing projector even when the selection context is obsolete.
    pub(super) fn project_settings<C: AppContext>(
        &mut self,
        id: &SessionId,
        receipt: &PendingCommand,
        response: &RpcResponse,
        cx: &mut C,
    ) -> bool {
        let kind = receipt.kind.as_str();
        if !matches!(
            kind,
            "get_state"
                | "get_available_models"
                | "get_available_thinking_levels"
                | "set_model"
                | "set_thinking_level"
        ) {
            return false;
        }
        let Some(resource) = self.resource(id).cloned() else {
            return true;
        };
        let current = resource.read_with(cx, |r, _| r.settings.context == receipt.context);
        if !current {
            return kind != "get_state";
        }
        if !response.success {
            let error = response
                .error
                .clone()
                .unwrap_or_else(|| "Pi rejected the request".into());
            if kind == "get_available_models" {
                resource.update(cx, |r, cx| {
                    r.settings.catalog_loading = false;
                    r.settings.catalog_error = Some(error.clone());
                    cx.notify();
                });
                self.diagnostic_with_origin(id, error, DiagnosticOrigin::ModelDiscovery, cx);
            } else {
                self.fail_settings(id, error, false, cx);
            }
            return kind != "get_state";
        }
        let data = response.data.clone().unwrap_or(serde_json::Value::Null);
        match kind {
            "set_model" | "set_thinking_level" => {
                if kind == "set_model"
                    && let Err(error) = decode_model(data)
                {
                    resource.update(cx, |r, cx| {
                        if let Some(op) = r.settings.operation.as_mut() {
                            op.stage = SettingsStage::Synchronizing;
                        }
                        cx.notify();
                    });
                    self.fail_settings(id, error, false, cx);
                    return true;
                }
                resource.update(cx, |r, cx| {
                    if let Some(op) = r.settings.operation.as_mut() {
                        op.stage = SettingsStage::Synchronizing;
                    }
                    cx.notify();
                });
                self.deliver_settings(id, json!({"type":"get_state"}), cx);
            }
            "get_available_models" => match decode_models(data) {
                Ok(models) => resource.update(cx, |r, cx| {
                    r.settings.models = models;
                    r.settings.catalog_loaded = true;
                    r.settings.catalog_loading = false;
                    cx.notify();
                }),
                Err(error) => {
                    resource.update(cx, |r, cx| {
                        r.settings.catalog_loading = false;
                        r.settings.catalog_error = Some(error.clone());
                        cx.notify();
                    });
                    self.diagnostic_with_origin(id, error, DiagnosticOrigin::ModelDiscovery, cx);
                }
            },
            "get_state" => {
                let state = match decode_selection(data) {
                    Ok(state) if state.session_id == id.0 => state,
                    Ok(_) => return false,
                    Err(error) => {
                        self.fail_settings(id, error, false, cx);
                        return false;
                    }
                };
                let synchronizing = resource.read_with(cx, |r, _| {
                    r.settings
                        .operation
                        .as_ref()
                        .is_some_and(|o| o.stage == SettingsStage::Synchronizing)
                });
                if synchronizing && (state.model.is_none() || state.thinking_level.is_none()) {
                    self.fail_settings(
                        id,
                        "Pi did not return the effective selection".into(),
                        false,
                        cx,
                    );
                    return false;
                }
                resource.update(cx, |r, cx| {
                    if matches!(r.runtime_state(), crate::domain::RuntimeState::Starting)
                        && matches!(r.conversation().phase, ConversationPhase::Settled)
                        && state.is_streaming == Some(false)
                        && state.is_compacting == Some(false)
                    {
                        r.set_runtime_state(crate::domain::RuntimeState::Idle);
                    }
                    if state.is_streaming == Some(true)
                        && matches!(r.conversation().phase, ConversationPhase::Settled)
                    {
                        r.conversation_mut().phase = ConversationPhase::Streaming;
                    }
                    if state.is_compacting == Some(true)
                        && matches!(r.conversation().phase, ConversationPhase::Settled)
                    {
                        r.conversation_mut().phase = ConversationPhase::Compacting;
                    }
                    r.settings.confirmed = Some(state);
                    r.settings.runtime_confirmed = true;
                    r.settings.local_explicit = false;
                    r.settings.levels.clear();
                    r.settings.levels_model = None;
                    if let Some(op) = r.settings.operation.as_mut() {
                        op.state_done = true;
                    }
                    cx.notify();
                });
                self.deliver_settings(id, json!({"type":"get_available_thinking_levels"}), cx);
                if synchronizing {
                    self.refresh_settings_history(id, cx);
                }
            }
            "get_available_thinking_levels" => match decode_levels(data) {
                Ok(levels) => resource.update(cx, |r, cx| {
                    r.settings.levels = levels;
                    r.settings.levels_model = r
                        .settings
                        .confirmed
                        .as_ref()
                        .and_then(|s| s.model.as_ref())
                        .map(|m| m.identity());
                    if let Some(op) = r.settings.operation.as_mut() {
                        op.levels_done = true;
                    }
                    r.settings.finish_if_ready();
                    cx.notify();
                }),
                Err(error) => self.fail_settings(id, error, false, cx),
            },
            _ => unreachable!(),
        }
        kind != "get_state"
    }

    pub(super) fn refresh_settings_history<C: AppContext>(&mut self, id: &SessionId, cx: &mut C) {
        let since = self
            .resource(id)
            .and_then(|r| r.read_with(cx, |r, _| r.conversation().last_entry_id.clone()));
        let mut command = json!({"type":"get_entries"});
        if let Some(since) = since {
            command["since"] = since.into();
        }
        self.deliver_settings(id, command, cx);
    }

    pub(super) fn settings_history_finished<C: AppContext>(
        &mut self,
        id: &SessionId,
        receipt: &PendingCommand,
        success: bool,
        cx: &mut C,
    ) {
        let refresh = self
            .sessions
            .get_mut(id)
            .is_some_and(|o| std::mem::take(&mut o.host.history_refresh));
        if refresh && success {
            self.refresh_settings_history(id, cx);
            return;
        }
        if let Some(resource) = self.resource(id).cloned() {
            let matching = resource.read_with(cx, |r, _| {
                (refresh || r.settings.context == receipt.context)
                    && r.settings
                        .operation
                        .as_ref()
                        .is_some_and(|o| o.stage == SettingsStage::Synchronizing)
            });
            if matching {
                if success {
                    resource.update(cx, |r, cx| {
                        if let Some(op) = r.settings.operation.as_mut() {
                            op.history_done = true;
                        }
                        r.settings.finish_if_ready();
                        cx.notify();
                    });
                } else {
                    self.fail_settings(id, "Could not refresh Pi history".into(), false, cx);
                }
            }
        }
    }

    pub(super) fn tick_settings<C: AppContext>(&mut self, now: Instant, cx: &mut C) {
        let ids: Vec<_> = self.sessions.keys().cloned().collect();
        for id in ids {
            if self.sessions[&id]
                .host
                .pending_settings_deadline
                .is_some_and(|deadline| now >= deadline)
            {
                let host = &mut self.sessions.get_mut(&id).expect("open").host;
                host.pending_settings = None;
                host.pending_settings_deadline = None;
                self.fail_settings(&id, "Pi settings startup timed out".into(), false, cx);
            }
            let expired = self.sessions[&id].resource.read_with(cx, |r, _| {
                r.settings
                    .operation
                    .as_ref()
                    .is_some_and(|op| now >= op.deadline)
            });
            if expired {
                self.fail_settings(&id, "Pi settings request timed out".into(), true, cx);
                let host = &mut self.sessions.get_mut(&id).expect("open").host;
                host.pending.retain(|_, p| {
                    !matches!(
                        p.kind.as_str(),
                        "get_state"
                            | "get_available_models"
                            | "get_available_thinking_levels"
                            | "set_model"
                            | "set_thinking_level"
                    )
                });
                host.history_refresh = false;
            }
            let catalog_expired = self.sessions[&id].host.pending.values().any(|p| {
                p.kind == "get_available_models"
                    && now >= p.deadline
                    && p.context == self.sessions[&id].host.settings_context
            });
            let read_expired = self.sessions[&id].host.pending.values().any(|p| {
                matches!(
                    p.kind.as_str(),
                    "get_state" | "get_available_thinking_levels"
                ) && now >= p.deadline
                    && p.context == self.sessions[&id].host.settings_context
            });
            if read_expired
                && !expired
                && self.sessions[&id]
                    .resource
                    .read_with(cx, |r, _| r.settings.failure.is_none())
            {
                self.fail_settings(&id, "Pi settings read timed out".into(), false, cx);
            }
            if catalog_expired && let Some(resource) = self.resource(&id) {
                resource.update(cx, |r, cx| {
                    r.settings.catalog_loading = false;
                    r.settings.catalog_error = Some("Pi model catalog request timed out".into());
                    cx.notify();
                });
                self.diagnostic_with_origin(
                    &id,
                    "Pi model catalog request timed out".into(),
                    DiagnosticOrigin::ModelDiscovery,
                    cx,
                );
            }
            self.sessions
                .get_mut(&id)
                .expect("open")
                .host
                .pending
                .retain(|_, p| {
                    !matches!(
                        p.kind.as_str(),
                        "get_available_models" | "get_available_thinking_levels" | "get_state"
                    ) || now < p.deadline
                });
            self.flush_settings(&id, cx);
        }
    }
}
