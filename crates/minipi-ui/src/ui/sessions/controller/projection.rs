use super::response_text_list;
use super::{
    ActivityState, AppContext, DecodedRecord, DiagnosticOrigin, HistoryApplyMode, HistoryEffect,
    Instant, Path, PiEvent, RoutedEvent, RpcResponse, RuntimeEvent, RuntimeEventKind, RuntimeState,
    SessionId, Value, decode_history_batch, json,
};
use super::{SessionController, SessionRuntime};

impl<R: SessionRuntime + 'static> SessionController<R> {
    /// Routes one normalized event to its owner resource, then projects a
    /// response through this controller. The event is moved, never cloned, and
    /// an event for an unopened identity is dropped.
    pub(super) fn route_event<C: AppContext>(&mut self, event: RuntimeEvent, cx: &mut C) {
        let id = event.session_id.clone();
        let thinking_changed = matches!(&event.kind, RuntimeEventKind::Record(DecodedRecord::Event(e)) if matches!(e.as_ref(), PiEvent::ThinkingLevelChanged { .. }));
        let settled = matches!(
            &event.kind,
            RuntimeEventKind::Record(DecodedRecord::Event(pi_event))
                if matches!(pi_event.as_ref(), PiEvent::AgentSettled)
        );
        if self.sessions.get(&id).is_some_and(|owned| {
            owned.host.quarantined == Some(event.generation)
                && !matches!(event.kind, RuntimeEventKind::Exited { .. })
        }) {
            return;
        }
        let Some(resource) = self.resource(&id).cloned() else {
            return;
        };
        let quarantined_exit = self
            .sessions
            .get(&id)
            .is_some_and(|owned| owned.host.quarantined == Some(event.generation))
            && matches!(event.kind, RuntimeEventKind::Exited { .. });
        let routed = resource.update(cx, |resource, cx| {
            let routed = resource.route_runtime_event(event);
            if quarantined_exit && matches!(routed, RoutedEvent::RuntimeExited { .. }) {
                resource.set_runtime_state(RuntimeState::Crashed {
                    reason: "Pi returned a different session identity; the runtime was stopped"
                        .to_owned(),
                });
            }
            if matches!(
                routed,
                RoutedEvent::Applied | RoutedEvent::RuntimeExited { .. }
            ) {
                #[cfg(test)]
                {
                    let metrics = resource.performance();
                    metrics.notifications.set(metrics.notifications.get() + 1);
                }
                cx.notify();
            }
            routed
        });
        match routed {
            RoutedEvent::RpcResponse(response) => self.project_response(&id, *response, cx),
            RoutedEvent::RuntimeExited { .. } => {
                if let Some(owned) = self.sessions.get_mut(&id) {
                    owned.host.clear_after_exit();
                }
            }
            RoutedEvent::Applied => {
                if thinking_changed {
                    self.refresh_after_thinking_event(&id, cx);
                }
                if let Some(owned) = self.sessions.get_mut(&id) {
                    let active = owned
                        .resource
                        .read_with(cx, |resource, _| resource.has_active_work());
                    if active {
                        owned.host.idle_since = None;
                        // Once a stop worker owns this generation, retain its
                        // reservation until the matching exit acknowledgement.
                        // A late active event cannot reopen command delivery.
                    } else if settled && owned.host.idle_release_generation.is_none() {
                        owned.host.idle_since = Some(Instant::now());
                    }
                }
            }
            RoutedEvent::Rejected(_) => {}
        }
    }

    /// Projects one RPC response for the session that issued it.
    ///
    /// Correlation rule: a response is effectful only when its request ID was
    /// issued for this session and generation. There is no id-less exception
    /// for normal RPC responses: extension replies use a separate message path.
    pub(super) fn project_response<C: AppContext>(
        &mut self,
        id: &SessionId,
        response: RpcResponse,
        cx: &mut C,
    ) {
        let correlated = {
            let Some(owned) = self.sessions.get_mut(id) else {
                return;
            };
            let Some(request) = response.id.as_ref() else {
                return;
            };
            owned.host.correlate(request)
        };
        // A response with an unknown id is not ours. Do not trust its claimed
        // command or let it consume another request's state.
        let Some(correlated) = correlated else {
            return;
        };
        let command = correlated.kind.clone();
        if self
            .sessions
            .get(id)
            .is_some_and(|owned| owned.host.quarantined.is_some())
        {
            return;
        }
        let Some(resource) = self.resource(id).cloned() else {
            return;
        };

        if self.project_settings(id, &correlated, &response, cx) {
            return;
        }

        if !response.success {
            let had_cursor = correlated.cursor;
            if command == "get_entries" && had_cursor && self.can_recover_history(id, cx) {
                self.begin_history_recovery(id, cx);
                return;
            }
            let retry_abort = command == "clear_queue" && self.abort_matches(id, &response);
            if retry_abort {
                if let Some(owned) = self.sessions.get_mut(id) {
                    owned.host.abort_after_clear = None;
                }
                if let Err(error) = self.send(id, json!({"type":"abort"})) {
                    self.diagnostic(
                        id,
                        format!("Could not abort Pi after clearing the queue failed: {error:?}"),
                        cx,
                    );
                }
            }
            if let Some(owned) = self.sessions.get_mut(id) {
                owned.host.recovering_history = false;
            }
            if command == "get_entries" {
                self.settings_history_finished(id, &correlated, false, cx);
            }
            self.diagnostic(
                id,
                format!(
                    "Pi command {command} failed: {}",
                    response.error.as_deref().unwrap_or("unknown error")
                ),
                cx,
            );
            return;
        }

        match command.as_str() {
            "get_entries" => {
                if let Some(owned) = self.sessions.get_mut(id) {
                    owned.host.recovering_history = false;
                }
                let Some(data) = response.data else {
                    return;
                };
                let batch = decode_history_batch(data);
                resource.update(cx, |resource, cx| {
                    for entry in &batch.entries {
                        if let crate::domain::session::history::SessionEntryKind::Message(message) =
                            &entry.kind
                        {
                            resource.cache_first_message(message);
                        }
                    }
                    let mode = if resource.conversation().last_entry_id.is_some() {
                        HistoryApplyMode::Incremental
                    } else {
                        HistoryApplyMode::Full
                    };
                    for effect in resource.conversation_mut().apply_history_batch(batch, mode) {
                        match effect {
                            HistoryEffect::SessionName(name) => resource.set_name(name),
                        }
                    }
                    cx.notify();
                });
                self.settings_history_finished(id, &correlated, true, cx);
            }
            "clear_queue" => {
                if !self.abort_matches(id, &response) {
                    return;
                }
                if let Some(owned) = self.sessions.get_mut(id) {
                    owned.host.abort_after_clear = None;
                }
                let data = response.data.unwrap_or(Value::Null);
                if !data.is_null() {
                    resource.update(cx, |resource, cx| {
                        resource.drafts_mut().steer = response_text_list(&data, "steering");
                        resource.drafts_mut().follow_up = response_text_list(&data, "followUp");
                        cx.notify();
                    });
                }
                if let Err(error) = self.send(id, json!({"type":"abort"})) {
                    self.diagnostic(
                        id,
                        format!("Could not abort Pi after clearing the queue: {error:?}"),
                        cx,
                    );
                }
            }
            "bash" => {
                let activity_id = response
                    .id
                    .clone()
                    .unwrap_or_else(|| "direct-bash".to_owned());
                let data = response.data.unwrap_or(response.raw);
                resource.update(cx, |resource, cx| {
                    if let Some(activity) =
                        resource.conversation_mut().activities.get_mut(&activity_id)
                    {
                        activity.latest = Some(data);
                        activity.state = ActivityState::Succeeded;
                        cx.notify();
                    }
                });
            }
            "get_state" => {
                let Some(data) = response.data else {
                    return;
                };
                let mismatched = data
                    .get("sessionId")
                    .and_then(Value::as_str)
                    .is_some_and(|actual| actual != id.0);
                if mismatched {
                    let reason =
                        "Pi returned a different session identity; the runtime was stopped";
                    self.diagnostic(id, reason.to_owned(), cx);
                    resource.update(cx, |resource, cx| {
                        resource.set_runtime_state(RuntimeState::Crashed {
                            reason: reason.to_owned(),
                        });
                        cx.notify();
                    });
                    // Quarantine this generation: no new prompt may attach
                    // while its teardown is still running.
                    if let Some(generation) =
                        resource.read_with(cx, |resource, _| resource.runtime_generation())
                    {
                        if let Some(owned) = self.sessions.get_mut(id) {
                            owned.host.quarantine(generation);
                        }
                        self.stop_async(id.clone(), generation);
                    }
                } else {
                    resource.update(cx, |resource, cx| {
                        match data.get("sessionName") {
                            None | Some(Value::Null) => resource.set_name(None),
                            Some(Value::String(name)) => resource.set_name(Some(name.clone())),
                            _ => {}
                        }
                        if let Some(path) = data.get("sessionFile").and_then(Value::as_str) {
                            resource.set_session_file(Some(Path::new(path).to_path_buf()));
                        }
                        cx.notify();
                    });
                }
            }
            "set_session_name" => {
                // The optimistic name comes from the caller; a later get_state
                // or history refresh remains the source of truth.
            }
            _ => {}
        }
    }

    /// A rejected cursor request may reset the projection and ask for a full
    /// replay exactly once. `recovering_history` plus the cursor requirement
    /// bound this: the fallback request carries no cursor, so a second failure
    /// takes the diagnostic path instead of retrying again.
    pub(super) fn can_recover_history<C: AppContext>(&self, id: &SessionId, cx: &mut C) -> bool {
        let eligible = self.sessions.get(id).is_some_and(|owned| {
            !owned.host.recovering_history && owned.host.quarantined.is_none()
        });
        eligible
            && self.resource(id).is_some_and(|resource| {
                resource.read_with(cx, |resource, _| {
                    resource.conversation().last_entry_id.is_some()
                })
            })
    }

    pub(super) fn begin_history_recovery<C: AppContext>(&mut self, id: &SessionId, cx: &mut C) {
        if let Some(owned) = self.sessions.get_mut(id) {
            owned.host.recovering_history = true;
            // A full replay already covers coalesced incremental refreshes.
            owned.host.history_refresh = false;
        }
        let Some(resource) = self.resource(id).cloned() else {
            return;
        };
        if let Err(error) = self.send(id, json!({"type":"get_entries"})) {
            if let Some(owned) = self.sessions.get_mut(id) {
                owned.host.recovering_history = false;
            }
            self.diagnostic(
                id,
                format!("Could not recover Pi entries after an invalid cursor: {error:?}"),
                cx,
            );
            self.fail_settings(id, "Could not recover Pi history".into(), false, cx);
            return;
        }
        resource.update(cx, |resource, cx| {
            resource.conversation_mut().reset_history_projection();
            cx.notify();
        });
    }

    pub(super) fn abort_matches(&self, id: &SessionId, response: &RpcResponse) -> bool {
        self.sessions.get(id).is_some_and(|owned| {
            owned.host.abort_after_clear.is_some()
                && owned.host.abort_after_clear.as_deref() == response.id.as_deref()
        })
    }

    pub(super) fn diagnostic<C: AppContext>(&self, id: &SessionId, message: String, cx: &mut C) {
        self.diagnostic_with_origin(id, message, DiagnosticOrigin::Unspecified, cx);
    }

    /// Pushes a stream diagnostic whose origin decides whether its row may offer
    /// a retry. The origin is never derived from the message text.
    pub(super) fn diagnostic_with_origin<C: AppContext>(
        &self,
        id: &SessionId,
        message: String,
        origin: DiagnosticOrigin,
        cx: &mut C,
    ) {
        if let Some(resource) = self.resource(id) {
            resource.update(cx, |resource, cx| {
                resource
                    .conversation_mut()
                    .apply(PiEvent::Diagnostic { message, origin });
                cx.notify();
            });
        }
    }
}
