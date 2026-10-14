use super::{
    AppContext, Arc, CloseRequest, Instant, RuntimeStatus, RuntimeStopOutcome, SessionId,
    StopDirective, WorkspaceSwitchCommit, WorkspaceSwitchError, WorkspaceSwitchPrepare, json,
};
use super::{ClosePhase, RuntimeEvent, RuntimeEventKind, RuntimeState};
use super::{
    CommandFeedback, RetiringStart, STOP_TIMEOUT, SessionController, SessionRuntime,
    WorkspaceCommitOutcome, WorkspaceCommitRecord, WorkspacePrepareOutcome,
    WorkspaceReleaseProgress, WorkspaceValidateOutcome,
};

impl<R: SessionRuntime + 'static> SessionController<R> {
    /// Compatibility spelling used by controller lifecycle tests; production
    /// closes through `request_close` only.
    #[cfg(test)]
    pub(super) fn end<C: AppContext>(
        &mut self,
        id: &SessionId,
        now: Instant,
        cx: &mut C,
    ) -> Option<CloseRequest> {
        self.request_close(id, now, cx)
    }

    /// Product tab close entry point. An idle attached runtime is released
    /// through its matching stop acknowledgement; active work awaits a decision.
    /// The panel must never close the resource directly.
    pub(in crate::ui) fn request_close<C: AppContext>(
        &mut self,
        id: &SessionId,
        now: Instant,
        cx: &mut C,
    ) -> Option<CloseRequest> {
        if self.backend_authority.is_some() {
            return self.request_backend_close(id, now, None, cx);
        }
        let resource = self.resource(id)?.clone();
        self.invalidate_inspection(id);
        let request = resource.update(cx, |resource, cx| {
            let request = resource.request_close(now);
            cx.notify();
            request
        });
        match request {
            CloseRequest::ReleaseImmediately => self.remove_closed(id),
            CloseRequest::ReleaseRuntime { generation } => self.stop_async(id.clone(), generation),
            CloseRequest::AwaitDecision | CloseRequest::AlreadyClosing => {}
        }
        Some(request)
    }

    pub(in crate::ui) fn request_close_until<C: AppContext>(
        &mut self,
        id: &SessionId,
        now: Instant,
        lifecycle_deadline: Option<Instant>,
        cx: &mut C,
    ) -> Option<CloseRequest> {
        if self.backend_authority.is_some() {
            self.request_backend_close(id, now, lifecycle_deadline, cx)
        } else {
            self.request_close(id, now, cx)
        }
    }

    /// Prepare one explicit session ID for a workspace switch. This path never
    /// stops or removes the session, including when it is idle or dormant.
    pub(in crate::ui) fn prepare_workspace_switch<C: AppContext>(
        &mut self,
        id: &SessionId,
        token: u64,
        cx: &mut C,
    ) -> WorkspacePrepareOutcome {
        let Some(resource) = self.resource(id).cloned() else {
            return WorkspacePrepareOutcome::Missing;
        };
        let owned = &self.sessions[id];
        if owned.host.idle_release_generation.is_some()
            || owned.host.quarantined.is_some()
            || owned.host.start_token.is_some()
            || owned.host.start_retry.is_some()
            || self.retiring_starts.contains_key(id)
        {
            return WorkspacePrepareOutcome::Stale;
        }
        match resource.update(cx, |resource, cx| {
            let result = resource.prepare_workspace_switch(token);
            if result.is_ok() {
                cx.notify();
            }
            result
        }) {
            Ok(prepared) => {
                self.invalidate_inspection(id);
                WorkspacePrepareOutcome::Prepared(prepared)
            }
            Err(_) => WorkspacePrepareOutcome::Stale,
        }
    }

    /// Approve the active-work decision for one captured workspace resource.
    pub(in crate::ui) fn approve_workspace_switch<C: AppContext>(
        &mut self,
        id: &SessionId,
        token: u64,
        generation: Option<u64>,
        cx: &mut C,
    ) -> WorkspacePrepareOutcome {
        let Some(resource) = self.resource(id).cloned() else {
            return WorkspacePrepareOutcome::Missing;
        };
        if self.sessions.get(id).is_some_and(|owned| {
            owned.host.idle_release_generation.is_some() || owned.host.quarantined.is_some()
        }) {
            return WorkspacePrepareOutcome::Stale;
        }
        let result = resource.update(cx, |resource, cx| {
            let result = resource.approve_workspace_switch(token, generation);
            if result.is_ok() {
                cx.notify();
            }
            result
        });
        match result {
            Ok(()) => {
                WorkspacePrepareOutcome::Prepared(WorkspaceSwitchPrepare::Ready { generation })
            }
            Err(_) => WorkspacePrepareOutcome::Stale,
        }
    }

    /// Cancel only the matching pending workspace preparation.
    pub(in crate::ui) fn cancel_workspace_switch<C: AppContext>(
        &mut self,
        id: &SessionId,
        token: u64,
        cx: &mut C,
    ) -> WorkspacePrepareOutcome {
        let Some(resource) = self.resource(id).cloned() else {
            return WorkspacePrepareOutcome::Missing;
        };
        let (result, generation) = resource.update(cx, |resource, cx| {
            let generation = resource.workspace_switch_generation(token);
            let result = resource.cancel_workspace_switch(token);
            if result.is_ok() {
                cx.notify();
            }
            (result, generation)
        });
        match (result, generation) {
            (Ok(()), Some(generation)) => {
                WorkspacePrepareOutcome::Prepared(WorkspaceSwitchPrepare::Ready { generation })
            }
            (Ok(()), None) => WorkspacePrepareOutcome::Stale,
            (Err(_), _) => WorkspacePrepareOutcome::Stale,
        }
    }

    /// Read-only preflight for one exact captured resource. The owner must
    /// validate all IDs before committing any of them.
    pub(in crate::ui) fn validate_workspace_switch<C: AppContext>(
        &self,
        id: &SessionId,
        token: u64,
        generation: Option<u64>,
        cx: &mut C,
    ) -> WorkspaceValidateOutcome {
        let Some(owned) = self.sessions.get(id) else {
            return WorkspaceValidateOutcome::Missing;
        };
        if owned.host.idle_release_generation.is_some()
            || owned.host.quarantined.is_some()
            || owned.host.start_token.is_some()
            || owned.host.start_retry.is_some()
            || self.retiring_starts.contains_key(id)
        {
            return WorkspaceValidateOutcome::Stale;
        }
        match owned.resource.read_with(cx, |resource, _| {
            resource.validate_workspace_switch(token, generation)
        }) {
            Ok(()) => WorkspaceValidateOutcome::Ready,
            Err(WorkspaceSwitchError::DecisionRequired) => {
                WorkspaceValidateOutcome::DecisionRequired
            }
            Err(_) => WorkspaceValidateOutcome::Stale,
        }
    }

    /// Commit a previously prepared exact session ID/generation. The owner
    /// must resolve every decision, validate the full captured set, and freeze
    /// opens/commands/close actions before calling this without yielding.
    /// Drain lifecycle results and wait for every resource to report Released
    /// before installing the target. A later stop can fail after an earlier
    /// release; those sessions cannot be resurrected. Keep the outgoing mount
    /// and controller on failure, and show the partial teardown error.
    pub(in crate::ui) fn commit_workspace_switch<C: AppContext>(
        &mut self,
        id: &SessionId,
        token: u64,
        generation: Option<u64>,
        now: Instant,
        cx: &mut C,
    ) -> WorkspaceCommitOutcome {
        match self.validate_workspace_switch(id, token, generation, cx) {
            WorkspaceValidateOutcome::Missing => return WorkspaceCommitOutcome::Missing,
            WorkspaceValidateOutcome::Stale => return WorkspaceCommitOutcome::Stale,
            WorkspaceValidateOutcome::DecisionRequired => {
                return WorkspaceCommitOutcome::DecisionRequired;
            }
            WorkspaceValidateOutcome::Ready => {}
        }
        let Some(resource) = self.resource(id).cloned() else {
            return WorkspaceCommitOutcome::Missing;
        };
        let result = resource.update(cx, |resource, cx| {
            let result = resource.commit_workspace_switch(token, generation, now);
            if result.is_ok() {
                cx.notify();
            }
            result
        });
        match result {
            Ok(WorkspaceSwitchCommit::Released) => {
                self.workspace_commits.insert(
                    id.clone(),
                    WorkspaceCommitRecord {
                        generation,
                        progress: WorkspaceReleaseProgress::Released,
                    },
                );
                self.remove_closed(id);
                WorkspaceCommitOutcome::Released
            }
            Ok(WorkspaceSwitchCommit::Stop { generation }) => {
                self.workspace_commits.insert(
                    id.clone(),
                    WorkspaceCommitRecord {
                        generation: Some(generation),
                        progress: WorkspaceReleaseProgress::Stopping { generation },
                    },
                );
                self.stop_async(id.clone(), generation);
                WorkspaceCommitOutcome::StopScheduled { generation }
            }
            Err(WorkspaceSwitchError::DecisionRequired) => WorkspaceCommitOutcome::DecisionRequired,
            Err(_) => WorkspaceCommitOutcome::Stale,
        }
    }

    /// Observe the normal stop/force-stop acknowledgement. Only Released
    /// authorizes teardown. Keep this controller alive while Stopping,
    /// TimedOut or RetiringStart; Missing/Stale/Failed are not success. Reopening
    /// an ID clears its old completion, including dormant (None) generations.
    pub(in crate::ui) fn workspace_release_progress<C: AppContext>(
        &self,
        id: &SessionId,
        generation: Option<u64>,
        _cx: &mut C,
    ) -> WorkspaceReleaseProgress {
        if self.retiring_starts.contains_key(id) {
            return WorkspaceReleaseProgress::RetiringStart;
        }
        let Some(record) = self.workspace_commits.get(id) else {
            return WorkspaceReleaseProgress::Missing;
        };
        if record.generation != generation {
            return WorkspaceReleaseProgress::Stale;
        }
        record.progress
    }

    /// Cancel: withdraw a pending Stop and Close decision. The runtime, drafts,
    /// queues, scroll state, and generation are untouched. A product close
    /// dialog must route Cancel here, not schedule any stop worker.
    pub(in crate::ui) fn cancel_close<C: AppContext>(
        &mut self,
        id: &SessionId,
        cx: &mut C,
    ) -> bool {
        if self.backend_authority.is_some() {
            return self
                .backend_close_key(id)
                .is_some_and(|key| self.cancel_close_intent(&key, cx));
        }
        self.resource(id).is_some_and(|resource| {
            resource.update(cx, |resource, cx| {
                let cancelled = resource.cancel_close();
                if cancelled {
                    cx.notify();
                }
                cancelled
            })
        })
    }

    /// Accepts Stop and Close and opens the bounded graceful deadline.
    pub(in crate::ui) fn confirm_stop_and_close<C: AppContext>(
        &mut self,
        id: &SessionId,
        now: Instant,
        cx: &mut C,
    ) -> Result<StopDirective, CommandFeedback> {
        if self.backend_authority.is_some() {
            let key = self.backend_close_key(id).ok_or(CommandFeedback::NotOpen)?;
            return self.commit_close_intent(&key, now, cx);
        }
        let resource = self.resource(id).cloned().ok_or(CommandFeedback::NotOpen)?;
        let directive = resource
            .update(cx, |resource, cx| {
                let result = resource.confirm_stop_and_close(now);
                cx.notify();
                result
            })
            .map_err(|error| CommandFeedback::StartFailed(error.to_string()))?;
        match directive {
            StopDirective::Stop { generation } => {
                // Abort is best effort when the queue is already under pressure;
                // shutdown still closes input and forces termination if needed.
                let _ = self.send(id, json!({"type":"abort"}));
                self.stop_async(id.clone(), generation);
            }
            StopDirective::ReleaseImmediately => self.remove_closed(id),
            StopDirective::AlreadyStopping => {}
        }
        Ok(directive)
    }

    /// Bounded, off-thread stop of exactly one generation.
    ///
    /// A live process for a different generation makes this a no-op: a late
    /// close worker must never stop, or report on, a replacement runtime. When
    /// no process is registered the matching generation is reported as already
    /// stopped, so a resource that still owns the generation can be released.
    pub(super) fn stop_async(&self, id: SessionId, generation: u64) {
        if self.backend_authority.is_some() {
            return;
        }
        let runtime = Arc::clone(&self.runtime);
        let tx = self.stop_tx.clone();
        let wake = self.worker_wake.clone();
        let failure_tx = self
            .workspace_commits
            .get(&id)
            .filter(|record| record.generation == Some(generation))
            .map(|_| self.workspace_stop_failure_tx.clone());
        self.workers.spawn(Box::new(move || {
            let report_failure = || {
                if let Some(tx) = &failure_tx
                    && tx.send((id.clone(), generation)).is_ok()
                    && let Some(wake) = &wake
                {
                    wake();
                }
            };
            let outcome = match runtime.lock() {
                Ok(mut runtime) => match runtime.status(&id) {
                    RuntimeStatus::Running { generation: live }
                    | RuntimeStatus::Stopping { generation: live }
                        if live != generation =>
                    {
                        report_failure();
                        return;
                    }
                    RuntimeStatus::NotRunning => RuntimeStopOutcome::Stopped {
                        session_id: id.clone(),
                        generation,
                        code: None,
                    },
                    RuntimeStatus::Running { .. } | RuntimeStatus::Stopping { .. } => {
                        runtime.stop(&id, STOP_TIMEOUT)
                    }
                },
                Err(_) => {
                    report_failure();
                    return;
                }
            };
            if outcome.session_id() != &id {
                report_failure();
                return;
            }
            if tx.send(outcome).is_ok() {
                if let Some(wake) = &wake {
                    wake();
                }
            } else {
                report_failure();
            }
        }));
    }

    pub(super) fn remove_closed(&mut self, id: &SessionId) {
        self.invalidate_inspection(id);
        if let Some(owned) = self.sessions.remove(id)
            && let Some(token) = owned.host.start_token
        {
            // Keep the identity reserved until the start worker has reported
            // its generation and that generation has actually stopped. A new
            // tab cannot adopt a process started for the removed resource.
            self.retiring_starts
                .insert(id.clone(), RetiringStart::Pending(token));
        }
        if self.focused.as_ref() == Some(id) {
            self.focused = None;
        }
    }
    /// Locate the automatic retirement owner without admitting a replacement
    /// attachment or an explicit lifecycle transition.
    fn idle_stop_owner<C: AppContext>(&self, id: &SessionId, cx: &mut C) -> Option<u64> {
        let owned = self.sessions.get(id)?;
        let generation = owned.host.idle_release_generation?;
        (owned.host.quarantined.is_none()
            && !self.retiring_starts.contains_key(id)
            && owned.resource.read_with(cx, |r, _| {
                matches!(r.close_phase(), ClosePhase::Open)
                    && !r.workspace_switch_prepared()
                    && r.runtime_generation().is_none_or(|live| live == generation)
            }))
        .then_some(generation)
    }

    /// A generation-less stop result alone cannot retire an attachment. Check
    /// authoritative absence and the retained idle owner before synthesizing
    /// the exact acknowledgement; contention moves that check to a worker.
    fn reconcile_idle_absence<C: AppContext>(
        &mut self,
        id: &SessionId,
        generation: u64,
        cx: &mut C,
    ) -> bool {
        if self.idle_stop_owner(id, cx) != Some(generation) {
            return false;
        }
        let status = self.lock_ui().map(|runtime| runtime.status(id));
        match status {
            Ok(RuntimeStatus::NotRunning) => {
                self.apply_stop_outcome(
                    RuntimeStopOutcome::Stopped {
                        session_id: id.clone(),
                        generation,
                        code: None,
                    },
                    cx,
                );
                true
            }
            Err(CommandFeedback::Busy) => {
                self.stop_async(id.clone(), generation);
                true
            }
            Err(error) => {
                self.restore_unsent_prompt(id, cx);
                self.diagnostic(
                    id,
                    format!("Could not verify idle retirement: {error:?}; draft kept"),
                    cx,
                );
                false
            }
            Ok(RuntimeStatus::Running { .. } | RuntimeStatus::Stopping { .. }) => false,
        }
    }

    /// Apply the acknowledgement only to the matching retained generation.
    pub(super) fn apply_stop_outcome<C: AppContext>(
        &mut self,
        outcome: RuntimeStopOutcome,
        cx: &mut C,
    ) {
        let id = outcome.session_id().clone();
        match outcome {
            RuntimeStopOutcome::Stopped {
                generation, code, ..
            }
            | RuntimeStopOutcome::Forced {
                generation, code, ..
            } => {
                if self.retiring_starts.get(&id) == Some(&RetiringStart::Stopping(generation)) {
                    self.retiring_starts.remove(&id);
                    if let Some(resource) = self.resource(&id) {
                        resource.update(cx, |resource, cx| {
                            if !resource.has_runtime()
                                && matches!(resource.close_phase(), ClosePhase::Open)
                                && matches!(resource.runtime_state(), RuntimeState::Starting)
                            {
                                resource.set_runtime_state(RuntimeState::Idle);
                                cx.notify();
                            }
                        });
                    }
                    return;
                }
                let Some(resource) = self.resource(&id).cloned() else {
                    return;
                };
                let quarantined = self
                    .sessions
                    .get(&id)
                    .and_then(|owned| owned.host.quarantined)
                    == Some(generation);
                let closed = resource.update(cx, |resource, cx| {
                    let closed = resource.note_stopped(generation);
                    if !closed && resource.runtime_generation() == Some(generation) {
                        // A stop we requested outside a close (an identity
                        // mismatch) still has to retire the attached runtime.
                        let _ = resource.route_runtime_event(RuntimeEvent {
                            session_id: id.clone(),
                            generation,
                            kind: RuntimeEventKind::Exited { code },
                        });
                        if quarantined {
                            resource.set_runtime_state(RuntimeState::Crashed {
                                reason: "Pi returned a different session identity; the runtime was stopped".to_owned(),
                            });
                        }
                    }
                    cx.notify();
                    closed
                });
                if closed {
                    if let Some(record) = self.workspace_commits.get_mut(&id)
                        && record.generation == Some(generation)
                    {
                        record.progress = WorkspaceReleaseProgress::Released;
                    }
                    self.remove_closed(&id);
                } else if quarantined && let Some(owned) = self.sessions.get_mut(&id) {
                    owned.host.quarantined = None;
                    owned.host.pending.clear();
                } else if let Some(owned) = self.sessions.get_mut(&id)
                    && owned.host.idle_release_generation == Some(generation)
                {
                    // The matching generation was detached by the exit
                    // projection above. Retain its panel and conversation.
                    owned.host.idle_release_generation = None;
                    owned.host.idle_since = None;
                    owned.host.pending.clear();
                    owned.host.abort_after_clear = None;
                    owned.host.recovering_history = false;
                }
            }
            RuntimeStopOutcome::TimedOut { generation, .. } => {
                if let Some(record) = self.workspace_commits.get_mut(&id)
                    && record.generation == Some(generation)
                {
                    record.progress = WorkspaceReleaseProgress::TimedOut { generation };
                }
                if self.retiring_starts.get(&id) == Some(&RetiringStart::Stopping(generation)) {
                    self.stop_async(id, generation);
                    return;
                }
                if self.reconcile_idle_absence(&id, generation, cx) {
                    return;
                }
                let still_owned = self.resource(&id).is_some_and(|resource| {
                    resource.read_with(cx, |resource, _| resource.runtime_generation())
                        == Some(generation)
                });
                if still_owned || self.idle_stop_owner(&id, cx) == Some(generation) {
                    // A timeout retains the supervisor's stopping reservation
                    // and our release marker. Commands remain rejected while
                    // the worker retries the same generation.
                    self.stop_async(id, generation);
                }
            }
            RuntimeStopOutcome::NotRunning { .. } => {
                if let Some(record) = self.workspace_commits.get_mut(&id) {
                    record.progress = WorkspaceReleaseProgress::Stale;
                }
                if let Some(generation) = self.idle_stop_owner(&id, cx) {
                    self.reconcile_idle_absence(&id, generation, cx);
                }
            }
        }
    }
    /// Stop an orphaned start without attaching its stale generation.
    pub(super) fn stop_stale_start(&self, id: SessionId, generation: u64) {
        self.stop_async(id, generation);
    }
}
