use super::{
    AppContext, ClosePhase, ComposerMode, ConversationPhase, Instant, RuntimeCommandError,
    RuntimeState, SessionId, Value, json,
};
use super::{
    CommandFeedback, DeferredIntent, MAX_INTENT_ATTEMPTS, PromptReceipt, RuntimeReady,
    SessionController, SessionRuntime,
};

impl<R: SessionRuntime + 'static> SessionController<R> {
    pub(super) fn defer_intent(
        &mut self,
        id: &SessionId,
        intent: DeferredIntent,
    ) -> CommandFeedback {
        if let Some(owned) = self.sessions.get_mut(id) {
            owned.host.defer(intent);
        }
        CommandFeedback::Deferred
    }

    /// Return an unsent intent to its original draft slot if the panel cleared
    /// it on deferred admission. Preserve any text edited since admission.
    pub(super) fn restore_unsent_prompt<C: AppContext>(&mut self, id: &SessionId, cx: &mut C) {
        let Some(owned) = self.sessions.get_mut(id) else {
            return;
        };
        let Some(pending) = owned.host.pending_prompt.take() else {
            return;
        };
        let DeferredIntent::Prompt {
            text,
            images,
            queue,
            mode,
        } = pending.intent;
        owned.resource.update(cx, |resource, cx| {
            let drafts = resource.drafts_mut();
            let slot = match (queue, mode) {
                (false, _) => minipi_domain::session::DraftMode::Prompt,
                (true, ComposerMode::Steer) => minipi_domain::session::DraftMode::Steer,
                (true, ComposerMode::FollowUp) => minipi_domain::session::DraftMode::FollowUp,
            };
            if images.is_empty() {
                if drafts.draft(slot).is_empty() {
                    drafts.set_draft(slot, text);
                }
            } else {
                drafts.restore_payload(slot, text, images);
            }
            cx.notify();
        });
    }

    pub(super) fn refuse_uncertain_deferred<C: AppContext>(
        &mut self,
        id: &SessionId,
        cx: &mut C,
    ) -> bool {
        let uncertain = self.sessions.get(id).is_some_and(|owned| {
            owned.host.pending_prompt.is_some()
                && owned.resource.read_with(cx, |r, _| {
                    r.settings.failure.as_ref().is_some_and(|failure| {
                        matches!(
                            failure.kind,
                            crate::sessions::SettingsFailureKind::Sync
                                | crate::sessions::SettingsFailureKind::UnknownOutcome
                        )
                    })
                })
        });
        if !uncertain {
            return false;
        }
        self.restore_unsent_prompt(id, cx);
        let owned = self.sessions.get_mut(id).expect("session open");
        owned.host.start_retry = None;
        owned.host.last_feedback = Some(CommandFeedback::Busy);
        self.diagnostic(
            id,
            "Pi refused deferred prompt: settings outcome uncertain; draft kept".into(),
            cx,
        );
        true
    }

    pub(super) fn flush_deferred<C: AppContext>(&mut self, id: &SessionId, cx: &mut C) {
        if self.refuse_uncertain_deferred(id, cx) {
            return;
        }
        let Some(owned) = self.sessions.get(id) else {
            return;
        };
        if owned.host.start_token.is_some()
            || owned.host.idle_release_generation.is_some()
            || owned.host.quarantined.is_some()
            || self.retiring_starts.contains_key(id)
            || !owned.resource.read_with(cx, |resource, _| {
                resource.has_runtime()
                    && matches!(resource.close_phase(), ClosePhase::Open)
                    && !resource.workspace_switch_prepared()
            })
        {
            return;
        }
        let mut failure = None;
        if let Some(pending) = self
            .sessions
            .get(id)
            .and_then(|owned| owned.host.pending_prompt.as_ref())
        {
            let version = pending.version;
            let result = match &pending.intent {
                DeferredIntent::Prompt {
                    text,
                    images,
                    queue,
                    mode,
                } => {
                    let text = text.clone();
                    let images = images.clone();
                    self.deliver_prompt(id, &text, &images, *queue, *mode, cx)
                }
            };
            let owned = self.sessions.get_mut(id).expect("session open");
            let slot = &mut owned.host.pending_prompt;
            match result {
                Ok(request_id) => {
                    let delivered = slot.take().expect("pending intent");
                    match delivered.intent {
                        DeferredIntent::Prompt {
                            text,
                            images,
                            queue,
                            mode,
                        } => {
                            owned.host.last_prompt_delivery = Some(PromptReceipt {
                                version,
                                text,
                                images,
                                queue,
                                mode,
                                request_id: Some(request_id),
                            });
                        }
                    }
                }
                Err(error)
                    if matches!(
                        error,
                        CommandFeedback::Busy
                            | CommandFeedback::Starting
                            | CommandFeedback::Backpressure
                    ) && slot
                        .as_ref()
                        .is_some_and(|pending| pending.attempts < MAX_INTENT_ATTEMPTS) =>
                {
                    slot.as_mut().expect("pending intent").attempts += 1;
                    owned.host.last_feedback = None;
                }
                Err(error) => {
                    failure = Some(error.clone());
                    self.restore_unsent_prompt(id, cx);
                    self.diagnostic(
                        id,
                        format!("Pi did not accept deferred command: {error:?}; draft kept"),
                        cx,
                    );
                }
            }
        }
        #[cfg(test)]
        if let Some(error) = self.flush_deferred_rename(id, cx) {
            failure = Some(error);
        }
        if let Some(error) = failure {
            self.sessions
                .get_mut(id)
                .expect("session open")
                .host
                .last_feedback = Some(error);
        }
    }

    #[cfg(test)]
    fn defer_rename(&mut self, id: &SessionId, name: String) -> CommandFeedback {
        if let Some(owned) = self.sessions.get_mut(id) {
            if !owned
                .pending_rename
                .as_ref()
                .is_some_and(|pending| pending.name == name)
            {
                owned.host.next_prompt_version =
                    owned.host.next_prompt_version.wrapping_add(1).max(1);
                owned.pending_rename = Some(super::PendingRename {
                    name,
                    attempts: 0,
                    version: owned.host.next_prompt_version,
                });
            }
            owned.host.last_feedback = None;
        }
        CommandFeedback::Deferred
    }

    #[cfg(test)]
    fn flush_deferred_rename<C: AppContext>(
        &mut self,
        id: &SessionId,
        cx: &mut C,
    ) -> Option<CommandFeedback> {
        let pending = self.sessions.get(id)?.pending_rename.as_ref()?;
        let name = pending.name.clone();
        let version = pending.version;
        let result = self.deliver_rename(id, &name, cx);
        let owned = self.sessions.get_mut(id).expect("session open");
        let slot = &mut owned.pending_rename;
        debug_assert_eq!(slot.as_ref().expect("pending rename").version, version);
        match result {
            Ok(_) => {
                slot.take();
                None
            }
            Err(error)
                if matches!(
                    error,
                    CommandFeedback::Busy
                        | CommandFeedback::Starting
                        | CommandFeedback::Backpressure
                ) && slot
                    .as_ref()
                    .is_some_and(|pending| pending.attempts < MAX_INTENT_ATTEMPTS) =>
            {
                slot.as_mut().expect("pending rename").attempts += 1;
                owned.host.last_feedback = None;
                None
            }
            Err(error) => {
                slot.take();
                self.diagnostic(
                    id,
                    format!("Pi did not accept deferred command: {error:?}; draft kept"),
                    cx,
                );
                Some(error)
            }
        }
    }

    /// Typed, bounded, non-blocking command delivery.
    ///
    /// The pending entry is registered only after the runtime accepted the
    /// command. A refusal records per-session feedback and changes nothing
    /// else: no draft is cleared and no phantom request is left behind.
    pub(in crate::ui) fn send(
        &mut self,
        id: &SessionId,
        command: Value,
    ) -> Result<String, CommandFeedback> {
        if self.backend_authority.is_some() {
            return match command.get("type").and_then(Value::as_str) {
                Some("clear_queue") => self.backend_queue_command(id, false),
                Some("abort") => self.backend_queue_command(id, true),
                _ => Err(CommandFeedback::InvalidCommand),
            };
        }
        self.send_inner(id, command, None)
    }

    fn send_inner(
        &mut self,
        id: &SessionId,
        command: Value,
        generation: Option<u64>,
    ) -> Result<String, CommandFeedback> {
        let quarantined = self
            .sessions
            .get(id)
            .map(|owned| owned.host.quarantined.is_some())
            .ok_or(CommandFeedback::NotOpen)?;
        if quarantined
            || self.retiring_starts.contains_key(id)
            || self
                .sessions
                .get(id)
                .is_some_and(|owned| owned.host.idle_release_generation.is_some())
        {
            return Err(CommandFeedback::Stopping);
        }
        if self
            .sessions
            .get(id)
            .is_some_and(|owned| owned.host.start_token.is_some())
        {
            return Err(self.refuse_startup(id, CommandFeedback::Starting));
        }
        let kind = command
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("unknown")
            .to_owned();
        // Composer/extension commands can reload registration. Discovery never survives them.
        if matches!(
            kind.as_str(),
            "prompt" | "reload" | "new_session" | "switch_session"
        ) {
            self.invalidate_inspection(id);
        }
        let cursor = kind == "get_entries" && command.get("since").is_some();
        if kind == "get_entries"
            && let Some(owned) = self.sessions.get_mut(id)
            && let Some((request, _)) = owned
                .host
                .pending
                .iter()
                .find(|(_, p)| p.kind == "get_entries")
        {
            let request = request.clone();
            owned.host.history_refresh = true;
            return Ok(request);
        }
        let result = match self.lock_ui() {
            Ok(mut runtime) => match generation.map(|expected| (expected, runtime.status(id))) {
                Some((expected, super::RuntimeStatus::Running { generation: live }))
                    if expected != live =>
                {
                    Err(CommandFeedback::Stopping)
                }
                Some((_, super::RuntimeStatus::Stopping { .. })) => Err(CommandFeedback::Stopping),
                Some((_, super::RuntimeStatus::NotRunning)) => Err(CommandFeedback::NotRunning),
                _ => runtime.send_command(id, command).map_err(Into::into),
            },
            Err(feedback) => Err(feedback),
        };
        let Some(owned) = self.sessions.get_mut(id) else {
            return Err(CommandFeedback::NotOpen);
        };
        match result {
            Ok(request_id) => {
                owned.host.accepted(request_id.clone(), kind, cursor);
                Ok(request_id)
            }
            Err(error) => {
                owned.host.last_feedback = Some(error.clone());
                Err(error)
            }
        }
    }

    /// Routes one composer prompt to the right draft slot.
    ///
    /// A queued session sends `streamingBehavior` and clears the steer or
    /// follow-up draft; an idle session sends a plain prompt and clears the
    /// prompt draft. Clearing happens only after a successful send. While
    /// unsent, changed submissions replace the pending prompt and identical
    /// submissions reuse its version. The caller stores edits in the resource
    /// first; delivery clears only a draft still matching the submitted text.
    pub(in crate::ui) fn submit_prompt<C: AppContext>(
        &mut self,
        id: &SessionId,
        text: &str,
        cx: &mut C,
    ) -> Result<String, CommandFeedback> {
        self.submit_prompt_with_images(id, text, Vec::new(), cx)
    }

    pub(in crate::ui) fn submit_prompt_with_images<C: AppContext>(
        &mut self,
        id: &SessionId,
        text: &str,
        images: Vec<minipi_domain::session::PromptImage>,
        cx: &mut C,
    ) -> Result<String, CommandFeedback> {
        if self.backend_authority.is_some() {
            return self.submit_backend_prompt(id, text, images, cx);
        }
        let result = self.submit_prompt_inner(id, text, images, cx);
        if let Err(error) = &result
            && *error != CommandFeedback::Deferred
        {
            if let Some(owned) = self.sessions.get_mut(id) {
                owned.host.last_feedback = Some(error.clone());
            }
            self.diagnostic(id, format!("Pi refused prompt: {error:?}; draft kept"), cx);
        }
        result
    }

    fn submit_prompt_inner<C: AppContext>(
        &mut self,
        id: &SessionId,
        text: &str,
        images: Vec<minipi_domain::session::PromptImage>,
        cx: &mut C,
    ) -> Result<String, CommandFeedback> {
        if text.trim().is_empty() && images.is_empty() {
            return Err(CommandFeedback::InvalidCommand);
        }
        let resource = self.resource(id).cloned().ok_or(CommandFeedback::NotOpen)?;
        if resource.read_with(cx, |resource, _| {
            resource.workspace_switch_prepared()
                || !matches!(resource.close_phase(), ClosePhase::Open)
        }) || self
            .sessions
            .get(id)
            .is_some_and(|owned| owned.host.quarantined.is_some())
            || self.retiring_starts.contains_key(id)
        {
            return Err(CommandFeedback::Stopping);
        }
        if resource.read_with(cx, |r, _| {
            r.settings.failure.as_ref().is_some_and(|f| {
                matches!(
                    f.kind,
                    crate::sessions::SettingsFailureKind::Sync
                        | crate::sessions::SettingsFailureKind::UnknownOutcome
                )
            })
        }) {
            return Err(CommandFeedback::Busy);
        }
        // Route from the state *before* this prompt reaches a working runtime,
        // exactly as the shell does. `SessionResource::uses_queue_drafts` is
        // the single source of truth for the delivery mode and draft slot: it
        // already excludes `RuntimeState::Starting`, so the first prompt of an
        // idle session (including the retry after an asynchronous start) stays
        // a plain prompt on the prompt draft.
        let (queue, mode) = resource.read_with(cx, |resource, _| {
            (resource.uses_queue_drafts(), resource.composer_mode())
        });
        if self
            .sessions
            .get(id)
            .is_some_and(|owned| owned.host.idle_release_generation.is_some())
        {
            let feedback = self.defer_intent(
                id,
                DeferredIntent::Prompt {
                    text: text.to_owned(),
                    images: images.clone(),
                    queue,
                    mode,
                },
            );
            self.sessions
                .get_mut(id)
                .expect("open")
                .host
                .start_retry
                .get_or_insert(0);
            return Err(feedback);
        }
        // Replace before checking readiness: an already-running generation
        // discovered by ensure_runtime_inner may attach and flush immediately.
        let replacing_version = if self
            .sessions
            .get(id)
            .is_some_and(|owned| owned.host.pending_prompt.is_some())
        {
            self.defer_intent(
                id,
                DeferredIntent::Prompt {
                    text: text.to_owned(),
                    images: images.clone(),
                    queue,
                    mode,
                },
            );
            Some(
                self.sessions[id]
                    .host
                    .pending_prompt
                    .as_ref()
                    .expect("pending prompt")
                    .version,
            )
        } else {
            None
        };
        let readiness = match self.ensure_runtime_inner(id, cx) {
            Ok(ready) => ready,
            Err(CommandFeedback::Busy) => {
                return Err(self.defer_intent(
                    id,
                    DeferredIntent::Prompt {
                        text: text.to_owned(),
                        images: images.clone(),
                        queue,
                        mode,
                    },
                ));
            }
            Err(error) => return Err(error),
        };
        if let Some(version) = replacing_version {
            if readiness == RuntimeReady::Starting {
                return Err(CommandFeedback::Deferred);
            }
            self.flush_deferred(id, cx);
            let owned = self.sessions.get(id).expect("session open");
            return if owned.host.pending_prompt.is_some() {
                Err(CommandFeedback::Deferred)
            } else if let Some(receipt) = &owned.host.last_prompt_delivery
                && receipt.version == version
            {
                Ok(receipt.request_id.clone().expect("accepted receipt"))
            } else {
                Err(owned
                    .host
                    .last_feedback
                    .clone()
                    .unwrap_or(CommandFeedback::NotRunning))
            };
        }
        if readiness == RuntimeReady::Starting {
            let result = self.defer_intent(
                id,
                DeferredIntent::Prompt {
                    text: text.to_owned(),
                    images: images.clone(),
                    queue,
                    mode,
                },
            );
            return Err(result);
        }
        match self.deliver_prompt(id, text, &images, queue, mode, cx) {
            Err(error)
                if matches!(error, CommandFeedback::Busy | CommandFeedback::Starting)
                    || (error == CommandFeedback::Backpressure && !images.is_empty()) =>
            {
                Err(self.defer_intent(
                    id,
                    DeferredIntent::Prompt {
                        text: text.to_owned(),
                        images,
                        queue,
                        mode,
                    },
                ))
            }
            other => other,
        }
    }

    pub(super) fn deliver_prompt<C: AppContext>(
        &mut self,
        id: &SessionId,
        text: &str,
        images: &[minipi_domain::session::PromptImage],
        queue: bool,
        mode: ComposerMode,
        cx: &mut C,
    ) -> Result<String, CommandFeedback> {
        let mut command = minipi_domain::session::prompt::prompt_command(text, images);
        if queue {
            command["streamingBehavior"] = Value::String(
                match mode {
                    ComposerMode::Steer => "steer",
                    ComposerMode::FollowUp => "followUp",
                }
                .to_owned(),
            );
        }
        let generation = self.resource(id).and_then(|resource| {
            resource.read_with(cx, |resource, _| resource.runtime_generation())
        });
        let request_id = match self.send_inner(id, command, generation) {
            Err(CommandFeedback::NotRunning) if generation.is_some() => {
                if self.reconcile_missing_runtime(id, generation.expect("attached"), cx)? {
                    self.ensure_runtime_inner(id, cx)?;
                    return Err(CommandFeedback::Starting);
                }
                return Err(CommandFeedback::NotRunning);
            }
            other => other?,
        };
        if let Some(owned) = self.sessions.get_mut(id) {
            owned.host.retain_prompt(
                request_id.clone(),
                text.to_owned(),
                images.to_vec(),
                queue,
                mode,
            );
        }
        let resource = self.resource(id).cloned().ok_or(CommandFeedback::NotOpen)?;
        resource.update(cx, |resource, cx| {
            let drafts = resource.drafts_mut();
            let slot = match (queue, mode) {
                (false, _) => minipi_domain::session::DraftMode::Prompt,
                (true, ComposerMode::Steer) => minipi_domain::session::DraftMode::Steer,
                (true, ComposerMode::FollowUp) => minipi_domain::session::DraftMode::FollowUp,
            };
            drafts.replace_if_matches(slot, text, images, String::new(), Vec::new());
            cx.notify();
        });
        Ok(request_id)
    }

    /// Renames through Pi's `set_session_name`. The optimistic rename is only
    /// applied after the command was delivered.
    #[cfg(test)]
    pub(in crate::ui) fn rename<C: AppContext>(
        &mut self,
        id: &SessionId,
        name: &str,
        cx: &mut C,
    ) -> Result<String, CommandFeedback> {
        let readiness = match self.ensure_runtime_inner(id, cx) {
            Ok(ready) => ready,
            Err(CommandFeedback::Busy) => {
                return Err(self.defer_rename(id, name.trim().into()));
            }
            Err(error) => return Err(error),
        };
        if readiness == RuntimeReady::Starting {
            return Err(self.defer_rename(id, name.trim().into()));
        }
        // Keep one pending rename as well; a direct send must not leave an
        // older unsent rename behind to overwrite the newly accepted name.
        if self
            .sessions
            .get(id)
            .is_some_and(|owned| owned.pending_rename.is_some())
        {
            return Err(self.defer_rename(id, name.trim().into()));
        }
        match self.deliver_rename(id, name, cx) {
            Err(CommandFeedback::Busy) => Err(self.defer_rename(id, name.trim().into())),
            other => other,
        }
    }

    #[cfg(test)]
    pub(super) fn deliver_rename<C: AppContext>(
        &mut self,
        id: &SessionId,
        name: &str,
        cx: &mut C,
    ) -> Result<String, CommandFeedback> {
        let request = self.send(id, json!({"type":"set_session_name", "name":name.trim()}))?;
        if let Some(resource) = self.resource(id) {
            resource.update(cx, |resource, cx| {
                resource.set_name(Some(name.trim().to_owned()));
                cx.notify();
            });
        }
        Ok(request)
    }

    /// Stop: clear the queue, then abort once the response is correlated.
    ///
    /// The clear happens first so queued prompts are returned to their drafts;
    /// abort then stops the live turn. Duplicate Stop requests cannot race the
    /// same queue, and a leftover abort marker never fires for another session.
    pub(in crate::ui) fn stop_work(&mut self, id: &SessionId) -> Result<(), CommandFeedback> {
        if self.backend_authority.is_some() {
            return self.backend_stop_work(id);
        }
        let Some(owned) = self.sessions.get(id) else {
            return Err(CommandFeedback::NotOpen);
        };
        if owned.host.abort_after_clear.is_some() {
            return Ok(());
        }
        let request = self.send(id, json!({"type":"clear_queue"}))?;
        if let Some(owned) = self.sessions.get_mut(id) {
            owned.host.abort_after_clear = Some(request);
        }
        Ok(())
    }

    /// Answers the pending extension dialog.
    ///
    /// An elapsed deadline clears the dialog and is reported as
    /// [`CommandFeedback::ExpiredExtension`]; a late UI response must never
    /// reach Pi. A successful response clears the dialog and returns the
    /// session to streaming.
    pub(in crate::ui) fn respond_to_extension<C: AppContext>(
        &mut self,
        id: &SessionId,
        value: Value,
        now: Instant,
        cx: &mut C,
    ) -> Result<(), CommandFeedback> {
        if self.backend_authority.is_some() {
            return self.respond_backend_extension(id, value, cx);
        }
        let resource = self.resource(id).cloned().ok_or(CommandFeedback::NotOpen)?;
        if resource.read_with(cx, |resource, _| resource.workspace_switch_prepared()) {
            return Err(CommandFeedback::Stopping);
        }
        let expired = resource.update(cx, |resource, cx| {
            let expired = resource.conversation_mut().expire_extension_request(now);
            if expired {
                resource.set_runtime_state(RuntimeState::Running);
                cx.notify();
            }
            expired
        });
        if expired {
            return Err(CommandFeedback::ExpiredExtension);
        }
        let request_id = resource
            .read_with(cx, |resource, _| {
                resource
                    .conversation()
                    .pending_extension_request
                    .as_ref()
                    .map(|request| request.id.clone())
            })
            .ok_or(CommandFeedback::NoExtensionRequest)?;
        if self
            .sessions
            .get(id)
            .is_some_and(|owned| owned.host.idle_release_generation.is_some())
        {
            return Err(CommandFeedback::Stopping);
        }
        match self.lock_ui() {
            Ok(mut runtime) => {
                runtime
                    .extension_response(id, &request_id, value)
                    .map_err(|error| {
                        error
                            .downcast_ref::<RuntimeCommandError>()
                            .cloned()
                            .map_or_else(
                                || CommandFeedback::StartFailed(error.to_string()),
                                CommandFeedback::from,
                            )
                    })
            }
            Err(feedback) => Err(feedback),
        }?;
        resource.update(cx, |resource, cx| {
            let conversation = resource.conversation_mut();
            conversation.pending_extension_request = None;
            conversation.pending_extension_deadline = None;
            conversation.phase = ConversationPhase::Streaming;
            resource.set_runtime_state(RuntimeState::Running);
            cx.notify();
        });
        Ok(())
    }
}
