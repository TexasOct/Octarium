//! Independent opening workers never acquire the runtime supervisor mutex.
use super::{
    AppContext, ClosePhase, DiagnosticOrigin, HistoryApplyMode, HistoryEffect, SessionController,
    SessionId, SessionRuntime,
};
use crate::pi::history::saved::{SavedHistory, read_saved_history};
use crate::pi::offline::OfflineSettings;
use crate::sessions::{SettingsFailureKind, SettingsStage};

pub(super) struct LoadOutcome {
    id: SessionId,
    open: u64,
    token: u64,
    result: LoadResult,
}
enum LoadResult {
    History {
        revision: u64,
        result: Result<SavedHistory, String>,
    },
    Settings(Result<OfflineSettings, String>),
}

impl<R: SessionRuntime + 'static> SessionController<R> {
    pub(super) fn load_history<C: AppContext>(&mut self, id: &SessionId, cx: &mut C) {
        let Some(owned) = self.sessions.get_mut(id) else {
            return;
        };
        if owned.history_loading || owned.history_loaded {
            return;
        }
        let Some(path) = owned
            .resource
            .read_with(cx, |r, _| r.summary().session_file.clone())
        else {
            return;
        };
        owned.history_loading = true;
        let open = owned.open_token;
        let revision = owned
            .resource
            .read_with(cx, |r, _| r.transcript_revision().sources);
        let id = id.clone();
        let tx = self.load_tx.clone();
        let wake = self.worker_wake.clone();
        self.workers.spawn(Box::new(move || {
            let result = read_saved_history(&path, &id).map_err(|e| e.to_string());
            if tx
                .send(LoadOutcome {
                    id,
                    open,
                    token: open,
                    result: LoadResult::History { revision, result },
                })
                .is_ok()
                && let Some(wake) = wake
            {
                wake();
            }
        }));
    }

    pub(super) fn load_offline_settings<C: AppContext>(&mut self, id: &SessionId, cx: &mut C) {
        let Some(reader) = self.offline_reader.clone() else {
            return;
        };
        let Some(owned) = self.sessions.get_mut(id) else {
            return;
        };
        self.next_load_token += 1;
        let token = self.next_load_token;
        owned.catalog_token = token;
        let open = owned.open_token;
        let workspace = owned
            .resource
            .read_with(cx, |r, _| r.summary().workspace_root.clone());
        owned.resource.update(cx, |r, cx| {
            r.settings
                .begin(SettingsStage::Loading, super::Instant::now());
            r.settings.catalog_loading = true;
            r.settings.catalog_error = None;
            cx.notify();
        });
        let tx = self.load_tx.clone();
        let wake = self.worker_wake.clone();
        let id = id.clone();
        self.workers.spawn(Box::new(move || {
            let result = reader(&workspace);
            if tx
                .send(LoadOutcome {
                    id,
                    open,
                    token,
                    result: LoadResult::Settings(result),
                })
                .is_ok()
                && let Some(wake) = wake
            {
                wake();
            }
        }));
    }

    pub(super) fn receive_opening<C: AppContext>(&mut self, cx: &mut C) -> bool {
        let mut ready = false;
        for _ in 0..super::LIFECYCLE_QUOTA {
            let Ok(outcome) = self.load_rx.try_recv() else {
                break;
            };
            ready = true;
            let Some(owned) = self.sessions.get_mut(&outcome.id) else {
                continue;
            };
            if owned.open_token != outcome.open {
                continue;
            }
            let eligible = owned.host.start_token.is_none()
                && owned.resource.read_with(cx, |r, _| {
                    !r.has_runtime()
                        && matches!(r.close_phase(), ClosePhase::Open)
                        && !r.workspace_switch_prepared()
                });
            match outcome.result {
                LoadResult::History { revision, result } => {
                    owned.history_loading = false;
                    if !eligible {
                        owned.resource.update(cx, |r, cx| {
                            if !r.has_runtime() {
                                let loading = r.settings.catalog_loading;
                                let operation = r.settings.operation.clone();
                                r.settings.fail(SettingsFailureKind::Read, "History load interrupted by session transition; Retry after returning to the session");
                                r.settings.catalog_loading = loading;
                                if loading { r.settings.operation = operation; }
                                cx.notify();
                            }
                        });
                        continue;
                    }
                    if owned
                        .resource
                        .read_with(cx, |r, _| r.transcript_revision().sources != revision)
                    {
                        continue;
                    }
                    owned.history_loaded = result.is_ok();
                    owned.resource.update(cx, |r, cx| {
                        match result {
                            Ok(saved) => {
                                r.conversation_mut().subagent_observation.restore(*saved.observation);
                                let selection = saved.selection;
                                for entry in &saved.batch.entries {
                                    if let crate::domain::session::history::SessionEntryKind::Message(message) = &entry.kind {
                                        r.cache_first_message(message);
                                    }
                                }
                                for effect in r
                                    .conversation_mut()
                                    .apply_history_batch(saved.batch, HistoryApplyMode::Full)
                                {
                                    match effect {
                                        HistoryEffect::SessionName(name) => r.set_name(name),
                                    }
                                }
                                // The reducer preserves append order; the toolbar uses active ancestry.
                                r.conversation_mut().current_provider =
                                    selection.model.as_ref().map(|m| m.provider.clone());
                                r.conversation_mut().current_model =
                                    selection.model.as_ref().map(|m| m.id.clone());
                                r.conversation_mut().current_thinking_level =
                                    selection.thinking.as_ref().map(|l| l.as_str().to_owned());
                                r.settings.recorded = Some(selection.clone());
                                if !r.settings.local_explicit {
                                    if let Some(default) = &r.settings.local_default {
                                        let local = OfflineSettings::selection(
                                            &r.settings.models,
                                            &r.settings.local_capabilities,
                                            default,
                                            Some(&selection),
                                            &outcome.id.0,
                                        );
                                        r.settings.local = Some(local);
                                    }
                                    r.settings.sync_local_levels();
                                }
                                if !r.settings.catalog_loading {
                                    r.settings.operation = None;
                                    if r.settings.catalog_loaded
                                        && selection.model.is_some()
                                        && r.settings
                                            .local
                                            .as_ref()
                                            .and_then(|s| s.model.as_ref())
                                            .is_none()
                                    {
                                        r.settings.fail(
                                            SettingsFailureKind::Read,
                                            "Saved model is unavailable; select an available model",
                                        );
                                    }
                                }
                            }
                            Err(error) => {
                                let loading = r.settings.catalog_loading;
                                let operation =
                                    loading.then(|| r.settings.operation.clone()).flatten();
                                r.settings.fail(SettingsFailureKind::Read, error.clone());
                                // This failure belongs to history, not the independent catalog worker.
                                r.settings.catalog_loading = loading;
                                if loading {
                                    r.settings.operation = operation;
                                }
                                r.conversation_mut()
                                    .apply(crate::pi::protocol::PiEvent::Diagnostic {
                                        message: error,
                                        origin: DiagnosticOrigin::Unspecified,
                                    });
                            }
                        }
                        cx.notify();
                    });
                }
                LoadResult::Settings(result) => {
                    if owned.catalog_token != outcome.token {
                        continue;
                    }
                    if !eligible {
                        owned.resource.update(cx, |r, cx| {
                            if !r.has_runtime() {
                                r.settings.fail(SettingsFailureKind::Read, "Settings load interrupted by session transition; Retry after returning to the session");
                                cx.notify();
                            }
                        });
                        continue;
                    }
                    let history_pending = owned.history_loading;
                    owned.resource.update(cx, |r, cx| {
                        if !history_pending {
                            r.settings.operation = None;
                        }
                        r.settings.catalog_loading = false;
                        match result {
                            Ok(data) => {
                                if !r.settings.local_explicit && !history_pending {
                                    r.settings.local = Some(OfflineSettings::selection(
                                        &data.models,
                                        &data.capabilities,
                                        &data.default,
                                        r.settings.recorded.as_ref(),
                                        &outcome.id.0,
                                    ));
                                }
                                r.settings.local_default = Some(data.default);
                                // A restored explicit choice keeps its identity and
                                // thinking, while the reader supplies model metadata.
                                if let Some(selected) =
                                    r.settings.local.as_mut().and_then(|s| s.model.as_mut())
                                    && selected.metadata.is_empty()
                                    && let Some(model) = data
                                        .models
                                        .iter()
                                        .find(|model| model.identity() == selected.identity())
                                {
                                    selected.metadata = model.metadata.clone();
                                }
                                r.settings.models = data.models;
                                r.settings.local_capabilities = data.capabilities;
                                r.settings.catalog_loaded = true;
                                r.settings.catalog_error = None;
                                r.settings.sync_local_levels();
                                if r.settings
                                    .recorded
                                    .as_ref()
                                    .and_then(|s| s.model.as_ref())
                                    .is_some()
                                    && r.settings
                                        .local
                                        .as_ref()
                                        .and_then(|s| s.model.as_ref())
                                        .is_none()
                                {
                                    r.settings.fail(
                                        SettingsFailureKind::Read,
                                        "Saved model is unavailable; select an available model",
                                    );
                                } else if r
                                    .settings
                                    .local
                                    .as_ref()
                                    .and_then(|s| s.model.as_ref())
                                    .is_some_and(|selected| {
                                        !r.settings
                                            .models
                                            .iter()
                                            .any(|m| m.identity() == selected.identity())
                                    })
                                {
                                    r.settings.fail(
                                        SettingsFailureKind::Read,
                                        "Selected model is unavailable; select an available model",
                                    );
                                }
                            }
                            Err(error) => {
                                r.settings.catalog_error = Some(error.clone());
                                r.settings.fail(SettingsFailureKind::Read, error.clone());
                                // The dormant SDK catalog is model discovery: tag
                                // the row so the Stream can offer its retry.
                                r.conversation_mut().apply(
                                    crate::pi::protocol::PiEvent::Diagnostic {
                                        message: error,
                                        origin: DiagnosticOrigin::ModelDiscovery,
                                    },
                                );
                            }
                        }
                        cx.notify();
                    });
                }
            }
        }
        ready
    }
}
