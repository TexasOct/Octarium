use super::{
    AppContext, Arc, ClosePhase, DiagnosticOrigin, Duration, Instant, Ordering, PiEvent,
    RuntimeState, RuntimeStatus, SessionId, Value, json,
};
use super::{
    CommandFeedback, DrainResult, EVENT_BUDGET, EVENT_QUOTA, LIFECYCLE_QUOTA, MAX_START_RETRIES,
    RetiringStart, RuntimeReady, START_TIMEOUT, SessionController, SessionRuntime, StartOutcome,
    WorkspaceReleaseProgress,
};

impl<R: SessionRuntime + 'static> SessionController<R> {
    /// Expire timed extension dialogs without releasing their parent runtime.
    pub(in crate::ui) fn tick_extension_deadlines<C: AppContext>(
        &mut self,
        now: Instant,
        cx: &mut C,
    ) {
        if self.backend_authority.is_some() {
            return;
        }
        for owned in self.sessions.values() {
            let expired = owned.resource.read_with(cx, |resource, _| {
                matches!(resource.close_phase(), ClosePhase::Open)
                    && resource
                        .conversation()
                        .pending_extension_deadline
                        .is_some_and(|deadline| deadline <= now)
            });
            if expired {
                owned.resource.update(cx, |resource, cx| {
                    if resource.conversation_mut().expire_extension_request(now) {
                        resource.set_runtime_state(RuntimeState::Running);
                        cx.notify();
                    }
                });
            }
        }
    }

    /// Inject the former idle retirement policy for lifecycle recovery tests.
    /// Production maintenance keeps started runtimes attached until teardown.
    #[cfg(test)]
    pub(in crate::ui) fn tick_idle<C: AppContext>(
        &mut self,
        now: Instant,
        grace: Duration,
        cx: &mut C,
    ) {
        self.tick_extension_deadlines(now, cx);
        let mut candidates = Vec::new();
        for (id, owned) in &mut self.sessions {
            if owned
                .resource
                .read_with(cx, |resource, _| resource.workspace_switch_prepared())
            {
                continue;
            }
            let (generation, idle) = owned.resource.read_with(cx, |resource, _| {
                (
                    resource.runtime_generation(),
                    !resource.has_retained_work()
                        && matches!(resource.close_phase(), ClosePhase::Open),
                )
            });
            let idle = idle
                && owned.host.pending_settings.is_none()
                && !owned.host.pending.values().any(|p| {
                    matches!(
                        p.kind.as_str(),
                        "set_model"
                            | "set_thinking_level"
                            | "get_available_models"
                            | "get_available_thinking_levels"
                    )
                });
            // Queued/dialog/activity work can appear after settlement. A later
            // quiet tick must not reuse that earlier settlement timestamp.
            if !idle || generation.is_none() {
                owned.host.idle_since = None;
                continue;
            }
            if let (Some(since), Some(generation)) = (owned.host.idle_since, generation)
                && now.saturating_duration_since(since) >= grace
                && owned.host.idle_release_generation.is_none()
            {
                candidates.push((id.clone(), generation));
            }
        }

        for (id, generation) in candidates {
            // Never block a frame. If a command or worker owns the mutex, the
            // idle timer remains and the next tick retries this generation.
            if self.runtime.try_lock().is_err() {
                continue;
            }
            let Some(owned) = self.sessions.get_mut(&id) else {
                continue;
            };
            let still_matches = owned.resource.read_with(cx, |resource, _| {
                resource.runtime_generation() == Some(generation)
                    && !resource.has_retained_work()
                    && !resource.workspace_switch_prepared()
                    && matches!(resource.close_phase(), ClosePhase::Open)
            });
            if !still_matches || owned.host.idle_release_generation.is_some() {
                continue;
            }
            owned.host.idle_release_generation = Some(generation);
            self.invalidate_inspection(&id);
            self.stop_async(id, generation);
        }
    }

    /// Expire stalled starts and retry unsent user intents without blocking a
    /// frame on the shared supervisor. The drain invokes this once per pass;
    /// the shell's subsequent maintenance pass must not invoke it again.
    pub(in crate::ui) fn tick_startups<C: AppContext>(&mut self, now: Instant, cx: &mut C) {
        if self.backend_authority.is_some() {
            return;
        }
        self.tick_inspections(now, cx);
        self.tick_settings(now, cx);
        let expired: Vec<_> = self
            .sessions
            .iter()
            .filter_map(|(id, owned)| {
                (owned
                    .host
                    .start_deadline
                    .is_some_and(|deadline| now >= deadline))
                .then_some(id.clone())
            })
            .collect();
        for id in expired {
            let owned = self
                .sessions
                .get_mut(&id)
                .expect("expired session still open");
            let token = owned.host.start_token.take().expect("deadline has token");
            let attached = owned
                .resource
                .read_with(cx, |resource, _| resource.has_runtime());
            owned.host.start_deadline = None;
            owned.host.start_retry = None;
            if attached {
                // The already-running attachment is authoritative. A worker
                // racing that attach must not turn it into a startup failure
                // or retire its live generation. Its eventual outcome is
                // checked against the attached generation below.
                owned.resource.update(cx, |resource, cx| {
                    if matches!(resource.close_phase(), ClosePhase::Open)
                        && matches!(resource.runtime_state(), RuntimeState::Starting)
                    {
                        resource.set_runtime_state(RuntimeState::Running);
                        cx.notify();
                    }
                });
                continue;
            }
            // fail_start restores this unsent intent if the panel cleared its
            // draft, then retires it so a later start cannot replay it.
            #[cfg(test)]
            {
                owned.pending_rename = None;
            }
            owned.host.pending_settings = None;
            owned.host.pending_settings_deadline = None;
            self.retiring_starts
                .insert(id.clone(), RetiringStart::Pending(token));
            let message = "Pi session startup timed out".to_owned();
            self.fail_start(&id, message, cx);
        }
        let ids: Vec<_> = self.sessions.keys().cloned().collect();
        for id in ids {
            if !self.sessions[&id].resource.read_with(cx, |resource, _| {
                matches!(resource.close_phase(), ClosePhase::Open)
                    && !resource.workspace_switch_prepared()
            }) {
                // A close decision pauses retries; Cancel resumes them. Confirm
                // removes the owning session and cannot revive this reservation.
                continue;
            }
            if self.refuse_uncertain_deferred(&id, cx) {
                continue;
            }
            if self.sessions[&id].host.idle_release_generation.is_some() {
                // The stop worker still owns this exact generation. Waiting
                // for its acknowledgement spends no startup/delivery retries.
                continue;
            }
            if self.sessions[&id].host.pending_prompt.is_some()
                && self.sessions[&id].host.start_token.is_none()
                && !self.sessions[&id]
                    .resource
                    .read_with(cx, |r, _| r.has_runtime())
            {
                self.sessions
                    .get_mut(&id)
                    .expect("open")
                    .host
                    .start_retry
                    .get_or_insert(0);
            }
            if let Some(attempts) = self
                .sessions
                .get(&id)
                .and_then(|owned| owned.host.start_retry)
            {
                // Opening readers own their deadlines. UI drain frequency must
                // not spend supervisor-contention retries while they run.
                let owned = &self.sessions[&id];
                if owned.history_loading
                    || owned
                        .resource
                        .read_with(cx, |r, _| r.settings.catalog_loading)
                {
                    continue;
                }
                if attempts >= MAX_START_RETRIES {
                    self.sessions
                        .get_mut(&id)
                        .expect("session open")
                        .host
                        .start_retry = None;
                    self.fail_start(&id, "Pi session startup remained busy".into(), cx);
                } else {
                    // `ensure_runtime_inner` checks close, quarantine and
                    // retirement before touching the shared supervisor.
                    match self.ensure_runtime_inner(&id, cx) {
                        Err(CommandFeedback::Busy) => {
                            self.sessions
                                .get_mut(&id)
                                .expect("session open")
                                .host
                                .start_retry = Some(attempts + 1);
                        }
                        Ok(_) => {
                            self.sessions
                                .get_mut(&id)
                                .expect("session open")
                                .host
                                .start_retry = None;
                        }
                        Err(error) => {
                            self.sessions
                                .get_mut(&id)
                                .expect("session open")
                                .host
                                .start_retry = None;
                            self.fail_start(&id, format!("{error:?}"), cx);
                        }
                    }
                }
            }
            self.flush_deferred(&id, cx);
        }
    }

    pub(super) fn fail_start<C: AppContext>(
        &mut self,
        id: &SessionId,
        message: String,
        cx: &mut C,
    ) {
        self.restore_unsent_prompt(id, cx);
        if let Some(owned) = self.sessions.get_mut(id) {
            owned.host.last_feedback = Some(CommandFeedback::StartFailed(message.clone()));
            owned.host.pending_prompt = None;
            #[cfg(test)]
            {
                owned.pending_rename = None;
            }
            owned.host.pending_settings = None;
            owned.host.pending_settings_deadline = None;
            owned.host.start_retry = None;
            owned.resource.update(cx, |resource, cx| {
                resource
                    .settings
                    .fail(crate::sessions::SettingsFailureKind::Read, message.clone());
                if matches!(resource.close_phase(), ClosePhase::Open) && !resource.has_runtime() {
                    resource.set_runtime_state(RuntimeState::Crashed {
                        reason: message.clone(),
                    });
                    resource.conversation_mut().apply(PiEvent::Diagnostic {
                        message: format!("Could not start Pi session: {message}"),
                        origin: DiagnosticOrigin::Unspecified,
                    });
                    cx.notify();
                }
            });
        }
    }

    /// Requests the session's runtime start without doing filesystem or process
    /// work on the UI thread. It reports success for both a newly scheduled
    /// start and an already-attached generation, so a shell that calls it on
    /// session creation never shows a startup notice. A missing or closing
    /// session is still a typed refusal.
    #[cfg(test)]
    pub(in crate::ui) fn ensure_runtime<C: AppContext>(
        &mut self,
        id: &SessionId,
        cx: &mut C,
    ) -> Result<(), CommandFeedback> {
        self.ensure_runtime_inner(id, cx).map(|_| ())
    }

    /// Whether the session's runtime is attached now or its start is pending.
    ///
    /// The return value is `Starting` until a matching worker outcome attaches
    /// its generation in `receive_workers`; callers retry their command after
    /// that frame. Accepted commands are never stored or replayed here.
    ///
    /// A monotonically increasing per-controller token deduplicates startup.
    /// Only one worker can be outstanding for an open session, and only its
    /// matching completion can attach. A close decision/stop reservation blocks
    /// start both before and after the worker acquires the shared runtime mutex.
    pub(super) fn ensure_runtime_inner<C: AppContext>(
        &mut self,
        id: &SessionId,
        cx: &mut C,
    ) -> Result<RuntimeReady, CommandFeedback> {
        if self.backend_authority.is_some() {
            return Err(CommandFeedback::InvalidCommand);
        }
        let Some(owned) = self.sessions.get(id) else {
            return Err(CommandFeedback::NotOpen);
        };
        if owned.host.quarantined.is_some()
            || owned.host.idle_release_generation.is_some()
            || self.retiring_starts.contains_key(id)
        {
            return Err(CommandFeedback::Stopping);
        }
        let resource = owned.resource.clone();
        if !matches!(
            resource.read_with(cx, |resource, _| (
                resource.close_phase(),
                resource.workspace_switch_prepared()
            )),
            (ClosePhase::Open, false)
        ) {
            return Err(CommandFeedback::Stopping);
        }
        if let Some(generation) =
            resource.read_with(cx, |resource, _| resource.runtime_generation())
            && !self.reconcile_missing_runtime(id, generation, cx)?
        {
            return Ok(RuntimeReady::Attached);
        }
        if self.sessions[id].history_loading
            || resource.read_with(cx, |r, _| r.settings.catalog_loading)
        {
            self.sessions
                .get_mut(id)
                .expect("open")
                .host
                .start_retry
                .get_or_insert(0);
            return Err(CommandFeedback::Busy);
        }
        if self
            .sessions
            .get(id)
            .is_some_and(|owned| owned.host.start_token.is_some())
        {
            // A duplicate request during startup must not spawn a second
            // process or issue a second seed command.
            return Ok(RuntimeReady::Starting);
        }

        // Read only the runtime status on the UI thread, through try_lock. This
        // permits an already-running process to be attached without restarting
        // it, while all potentially blocking start work remains on a worker.
        let status = self.lock_ui().map(|runtime| runtime.status(id));
        let generation = match status {
            Ok(status) => status,
            Err(CommandFeedback::Busy) => {
                self.sessions
                    .get_mut(id)
                    .expect("session open")
                    .host
                    .start_retry
                    .get_or_insert(0);
                return Err(CommandFeedback::Busy);
            }
            Err(error) => return Err(error),
        };
        let generation = match generation {
            RuntimeStatus::Running { generation } => Some(generation),
            RuntimeStatus::Stopping { .. } => return Err(CommandFeedback::Stopping),
            RuntimeStatus::NotRunning => None,
        };
        if let Some(generation) = generation {
            self.attach_started_runtime(id, generation, cx)?;
            return Ok(RuntimeReady::Attached);
        }

        self.next_start_token = self.next_start_token.wrapping_add(1).max(1);
        let token = self.next_start_token;
        let summary = resource.read_with(cx, |resource, _| resource.summary().clone());
        let selection = resource.read_with(cx, |r, _| r.settings.startup_selection());
        let session_root = self.session_root.clone();
        let runtime = Arc::clone(&self.runtime);
        let tx = self.start_tx.clone();
        let wake = self.worker_wake.clone();
        let start_session_id = id.clone();
        let Some(owned) = self.sessions.get_mut(id) else {
            return Err(CommandFeedback::NotOpen);
        };
        assert!(
            owned
                .host
                .reserve_start(token, Instant::now() + START_TIMEOUT)
        );
        owned.catalog_token = 0;
        resource.update(cx, |resource, cx| {
            resource.set_runtime_state(RuntimeState::Starting);
            cx.notify();
        });
        self.workers.spawn(Box::new(move || {
            let result = std::fs::create_dir_all(&session_root)
                .map_err(|error| error.to_string())
                .and_then(|()| {
                    let mut runtime = runtime
                        .lock()
                        .map_err(|_| "runtime supervisor lock is poisoned".to_owned())?;
                    match runtime.status(&start_session_id) {
                        RuntimeStatus::Running { generation } => Ok(generation),
                        RuntimeStatus::Stopping { .. } => Err("runtime is stopping".to_owned()),
                        RuntimeStatus::NotRunning => runtime
                            .start_selected(
                                start_session_id.clone(),
                                &summary.workspace_root,
                                &session_root,
                                summary.session_file.as_deref(),
                                &selection,
                            )
                            .map_err(|error| error.to_string()),
                    }
                });
            if tx
                .send(StartOutcome {
                    session_id: start_session_id,
                    token,
                    result,
                })
                .is_ok()
                && let Some(wake) = wake
            {
                wake();
            }
        }));
        Ok(RuntimeReady::Starting)
    }

    /// An authoritative absence may retire only the attachment we inspected.
    /// Provider errors and a live/stopping replacement never authorize recovery.
    pub(super) fn reconcile_missing_runtime<C: AppContext>(
        &mut self,
        id: &SessionId,
        generation: u64,
        cx: &mut C,
    ) -> Result<bool, CommandFeedback> {
        let status = self.lock_ui()?.status(id);
        match status {
            RuntimeStatus::Running { generation: live } if live == generation => return Ok(false),
            RuntimeStatus::Running { .. } | RuntimeStatus::Stopping { .. } => {
                return Err(CommandFeedback::Stopping);
            }
            RuntimeStatus::NotRunning => {}
        }
        let eligible = self.sessions.get(id).is_some_and(|owned| {
            owned.host.idle_release_generation.is_none()
                && owned.host.quarantined.is_none()
                && !self.retiring_starts.contains_key(id)
                && owned.resource.read_with(cx, |r, _| {
                    r.runtime_generation() == Some(generation)
                        && matches!(r.close_phase(), ClosePhase::Open)
                        && !r.workspace_switch_prepared()
                        && !r.settings.operation.as_ref().is_some_and(|op| {
                            matches!(
                                op.stage,
                                crate::sessions::SettingsStage::Setting
                                    | crate::sessions::SettingsStage::Synchronizing
                            )
                        })
                })
        });
        if !eligible {
            return Err(CommandFeedback::Stopping);
        }
        self.route_event(
            super::RuntimeEvent {
                session_id: id.clone(),
                generation,
                kind: super::RuntimeEventKind::Exited { code: None },
            },
            cx,
        );
        Ok(true)
    }

    /// Attaches a worker-accepted generation only after the receive side has
    /// matched its token against the still-open resource. This is the single
    /// seed point for each accepted generation.
    pub(super) fn attach_started_runtime<C: AppContext>(
        &mut self,
        id: &SessionId,
        generation: u64,
        cx: &mut C,
    ) -> Result<(), CommandFeedback> {
        let Some(resource) = self.resource(id).cloned() else {
            return Err(CommandFeedback::NotOpen);
        };
        if !matches!(
            resource.read_with(cx, |resource, _| resource.close_phase()),
            ClosePhase::Open
        ) {
            return Err(CommandFeedback::Stopping);
        }
        if resource.read_with(cx, |resource, _| resource.has_runtime()) {
            return Ok(());
        }
        self.invalidate_inspection(id);
        if let Some(owned) = self.sessions.get_mut(id) {
            owned.catalog_token = 0;
            owned.history_loaded = false;
            owned.host.idle_since = None;
            owned.host.idle_release_generation = None;
            owned.host.start_retry = None;
        }
        resource.update(cx, |resource, cx| {
            resource
                .attach_runtime(generation)
                .map_err(|error| CommandFeedback::StartFailed(error.to_string()))?;
            cx.notify();
            Ok::<(), CommandFeedback>(())
        })?;
        if let Some(owned) = self.sessions.get_mut(id) {
            owned.host.settings_context = resource.read_with(cx, |r, _| r.settings.context);
        }
        // Attachment resolves a pending start even when another path observed
        // the running generation first. Do not leave its deadline armed: the
        // resource's Starting state now belongs to the attached process and
        // will be updated by its normal state/events, not a worker timeout.
        if let Some(owned) = self.sessions.get_mut(id)
            && let Some(token) = owned.host.start_token
        {
            owned.host.finish_start(token);
        }
        let since = resource.read_with(cx, |resource, _| {
            resource.conversation().last_entry_id.clone()
        });
        // Best-effort seeding: delivery failure is visible but must not cause a
        // later duplicate start to re-seed this already-attached generation.
        for mut command in [json!({"type":"get_state"}), json!({"type":"get_entries"})] {
            if command.get("type").and_then(Value::as_str) == Some("get_entries")
                && let Some(since) = since.clone()
            {
                command["since"] = Value::String(since);
            }
            if let Err(error) = self.send(id, command) {
                self.diagnostic(
                    id,
                    format!("Could not seed Pi session state: {error:?}"),
                    cx,
                );
            }
        }
        // A prompt or rename held while the start was in flight is delivered
        // once, now that a generation is attached.
        self.flush_deferred(id, cx);
        self.flush_settings(id, cx);
        Ok(())
    }

    /// Schedules one runtime poll on a worker.
    ///
    /// `RuntimeSupervisor::poll` can drain an arbitrarily long producer queue,
    /// so it never runs in a UI frame. Returns true when a job was scheduled,
    /// false while a poll is in flight or its previous batch/queued projection
    /// remains. The batch is delivered even when empty: the receive side
    /// clears its in-flight marker from that message.
    pub(in crate::ui) fn request_poll(&mut self) -> bool {
        if self.backend_authority.is_some() {
            return false;
        }
        if self.poll_in_flight || !self.poll_batch.is_empty() || !self.events.is_empty() {
            return false;
        }
        #[cfg(test)]
        if let Ok(runtime) = self.runtime.try_lock() {
            self.performance.peak_runtime_queue = self
                .performance
                .peak_runtime_queue
                .max(runtime.test_pending_events());
        }
        self.poll_in_flight = true;
        let runtime = Arc::clone(&self.runtime);
        let tx = self.poll_tx.clone();
        let wake = self.worker_wake.clone();
        let polled_epoch = self.event_wake_epoch.load(Ordering::SeqCst);
        self.workers.spawn(Box::new(move || {
            let events = match runtime.lock() {
                Ok(mut runtime) => runtime.poll(),
                Err(_) => Vec::new(),
            };
            if tx.send((polled_epoch, events)).is_ok()
                && let Some(wake) = wake
            {
                // Even an empty completion needs one frame: its producer
                // token may have been consumed before the result arrived.
                // The drain will not repoll unchanged empty queues, so this
                // completion cannot start a frame loop.
                wake();
            }
        }));
        true
    }

    /// Number of events waiting for a later frame.
    pub(in crate::ui) fn queued_events(&self) -> usize {
        self.events.len() + self.poll_batch.len()
    }

    /// Production drain: best-effort 4 ms intake and projection window,
    /// remainder deferred. At least one event progresses when available; one
    /// event or lifecycle outcome may itself exceed the window.
    pub(in crate::ui) fn drain<C: AppContext>(&mut self, cx: &mut C) -> DrainResult {
        self.drain_with_budget(EVENT_BUDGET, Instant::now, cx)
    }

    /// Budget can be injected by deterministic tests.
    pub(super) fn drain_with_budget<C: AppContext>(
        &mut self,
        budget: Duration,
        now: impl Fn() -> Instant,
        cx: &mut C,
    ) -> DrainResult {
        if self.backend_authority.is_some() {
            return self.drain_backend(budget, now, cx);
        }
        let started = now();
        #[cfg(test)]
        let measured = Instant::now();
        let worker_ready = self.receive_lifecycle(started, budget, &now, cx);
        let received_poll = self.receive_poll_batch();
        // A start worker can be delayed behind another session's stop. Expire
        // any deadline that elapsed even if the shell only drains.
        self.tick_startups(now(), cx);
        let (typed_processed, typed_deferred, typed_changed) =
            self.receive_typed(started, budget, &now);
        let mut moved = 0;
        while moved < EVENT_QUOTA - typed_processed && !self.poll_batch.is_empty() {
            if moved > 0 && now().saturating_duration_since(started) >= budget {
                break;
            }
            self.events
                .push_back(self.poll_batch.pop_front().expect("non-empty above"));
            moved += 1;
        }
        let mut processed = 0;
        while processed < EVENT_QUOTA - typed_processed && !self.events.is_empty() {
            // Always project at least one event so a zero budget still makes
            // forward progress; stop as soon as the budget is spent.
            if processed > 0 && now().saturating_duration_since(started) >= budget {
                break;
            }
            let event = self.events.pop_front().expect("non-empty above");
            self.route_event(event, cx);
            processed += 1;
        }
        if self.queued_events() == 0 && (received_poll != Some(false) || moved > 0) {
            // Only poll once the queue is drained, so a slow budget applies
            // backpressure to the runtime instead of growing this queue.
            self.request_poll();
        }
        let deferred = self.queued_events() + typed_deferred;
        #[cfg(test)]
        {
            self.performance
                .batches
                .push((processed, measured.elapsed()));
            self.performance.peak_queue = self.performance.peak_queue.max(deferred + processed);
            // A retained poll batch is only the UI's share of queue pressure.
            // The test fake exposes its producer queue as well; never acquire
            // the runtime lock in a production drain to sample it.
            if let Ok(runtime) = self.runtime.try_lock() {
                self.performance.peak_runtime_queue = self
                    .performance
                    .peak_runtime_queue
                    .max(runtime.test_pending_events());
            }
        }
        DrainResult {
            processed: processed + typed_processed,
            deferred,
            poll_scheduled: self.poll_in_flight,
            needs_frame: deferred > 0
                || typed_changed
                || worker_ready
                || !self.deferred_stops.is_empty()
                || !self.deferred_starts.is_empty()
                || (received_poll.is_some() && moved > 0),
        }
    }

    /// Observation never reduces Backend facts into legacy retained resources.
    /// Reserve one completion poll before bounded event intake so a flood cannot
    /// starve the admitted catalog. Quiet/Busy/Pending alone schedule no frame.
    fn receive_typed(
        &mut self,
        started: Instant,
        budget: Duration,
        now: &impl Fn() -> Instant,
    ) -> (usize, usize, bool) {
        use super::typed_client::ClientObservation;
        let Some(client) = &mut self.typed_client else {
            return (0, 0, false);
        };
        let mut changed = client.poll_catalog_completion();
        let mut processed = 0;
        // Leave half the shared quota for legacy events. The final poll is a
        // bounded lookahead retained only when it discovers actual work.
        for index in 0..EVENT_QUOTA / 2 {
            let retain = index == EVENT_QUOTA / 2 - 1
                || (index > 0 && now().saturating_duration_since(started) >= budget);
            let observation = match client.poll_observation() {
                Ok(ClientObservation::Empty) | Err(_) => break,
                Ok(observation) => observation,
            };
            processed += 1;
            if retain {
                client.retain_observation(observation);
                return (processed, 1, changed);
            }
            changed |= match observation {
                ClientObservation::Snapshot(snapshot) => {
                    // Validate/adopt the atomic pair inside the observer only.
                    let _cursor = snapshot.cursor;
                    true
                }
                ClientObservation::Event(event) => {
                    let _cursor = event.cursor;
                    true
                }
                ClientObservation::Closed => true,
                ClientObservation::Ignored | ClientObservation::Empty => false,
            };
        }
        (processed, 0, changed)
    }

    /// Lifecycle completions get their own quota before event intake so a
    /// long poll batch cannot delay a matching stop/start acknowledgement.
    pub(super) fn receive_lifecycle<C: AppContext>(
        &mut self,
        started: Instant,
        budget: Duration,
        now: &impl Fn() -> Instant,
        cx: &mut C,
    ) -> bool {
        let mut ready = self.receive_opening(cx);
        for _ in 0..LIFECYCLE_QUOTA {
            let Ok((id, generation)) = self.workspace_stop_failure_rx.try_recv() else {
                break;
            };
            ready = true;
            if let Some(record) = self.workspace_commits.get_mut(&id)
                && record.generation == Some(generation)
            {
                record.progress = WorkspaceReleaseProgress::Failed { generation };
            }
        }
        // One extra receive observes whether a quota/budget-limited queue still
        // needs a frame, without draining an unbounded stream of completions.
        while self.deferred_stops.len() <= LIFECYCLE_QUOTA {
            let Ok(outcome) = self.stop_rx.try_recv() else {
                break;
            };
            self.deferred_stops.push_back(outcome);
        }
        while self.deferred_starts.len() <= LIFECYCLE_QUOTA {
            let Ok(outcome) = self.start_rx.try_recv() else {
                break;
            };
            self.deferred_starts.push_back(outcome);
        }
        for count in 0..LIFECYCLE_QUOTA {
            if count > 0 && now().saturating_duration_since(started) >= budget {
                break;
            }
            let Some(outcome) = self.deferred_stops.pop_front() else {
                break;
            };
            ready = true;
            self.apply_stop_outcome(outcome, cx);
        }
        for count in 0..LIFECYCLE_QUOTA {
            if count > 0 && now().saturating_duration_since(started) >= budget {
                break;
            }
            let Some(outcome) = self.deferred_starts.pop_front() else {
                break;
            };
            ready = true;
            self.apply_start_outcome(outcome, cx);
        }
        ready
    }

    /// Claim at most one poll batch. `Vec` to `VecDeque` retains the allocation
    /// and order, rather than copying an arbitrary batch into the UI queue.
    /// An empty result clears in-flight. A producer notification newer than
    /// the poll's start epoch requires another poll even when this was empty.
    pub(super) fn receive_poll_batch(&mut self) -> Option<bool> {
        if !self.poll_batch.is_empty() || !self.events.is_empty() {
            return None;
        }
        let Ok((polled_epoch, batch)) = self.poll_rx.try_recv() else {
            return None;
        };
        self.poll_in_flight = false;
        let enqueue_since_poll = self.event_wake_epoch.load(Ordering::SeqCst) != polled_epoch;
        self.poll_batch = batch.into();
        Some(enqueue_since_poll)
    }

    /// Test/attachment convenience: collect bounded lifecycle and one poll
    /// batch without projecting events. Production calls the same primitives
    /// from `drain_with_budget`.
    #[cfg(test)]
    pub(super) fn receive_workers<C: AppContext>(&mut self, cx: &mut C) -> bool {
        let ready = self.receive_lifecycle(Instant::now(), Duration::MAX, &Instant::now, cx);
        ready | self.receive_poll_batch().is_some()
    }

    pub(super) fn refuse_startup(
        &mut self,
        id: &SessionId,
        feedback: CommandFeedback,
    ) -> CommandFeedback {
        if let Some(owned) = self.sessions.get_mut(id) {
            owned.host.last_feedback = Some(feedback.clone());
        }
        feedback
    }

    /// Resolves one asynchronous start result. Stale successful starts are
    /// stopped on a worker, never attached or left running without an owner.
    pub(super) fn apply_start_outcome<C: AppContext>(&mut self, outcome: StartOutcome, cx: &mut C) {
        let id = outcome.session_id;
        let retiring =
            self.retiring_starts.get(&id).copied() == Some(RetiringStart::Pending(outcome.token));
        let matches_request = self
            .sessions
            .get(&id)
            .is_some_and(|owned| owned.host.start_token == Some(outcome.token));
        let eligible = matches_request
            && !retiring
            && self.sessions.get(&id).is_some_and(|owned| {
                owned.host.quarantined.is_none()
                    && owned.resource.read_with(cx, |resource, _| {
                        matches!(resource.close_phase(), ClosePhase::Open)
                            && !resource.workspace_switch_prepared()
                            && !resource.has_runtime()
                    })
            });
        if let Some(owned) = self.sessions.get_mut(&id)
            && matches_request
        {
            owned.host.finish_start(outcome.token);
        }

        match outcome.result {
            Ok(generation) if eligible => {
                if self.attach_started_runtime(&id, generation, cx).is_err() {
                    self.retiring_starts
                        .insert(id.clone(), RetiringStart::Stopping(generation));
                    self.stop_stale_start(id, generation);
                }
            }
            Ok(generation)
                if !retiring
                    && self.resource(&id).is_some_and(|resource| {
                        resource.read_with(cx, |resource, _| resource.runtime_generation())
                            == Some(generation)
                    }) =>
            {
                // A pre-existing running attachment may have won the race
                // with this worker. Its matching outcome is not stale work.
            }
            // A superseded request that already scheduled its deadline has been
            // retired as `Pending`; its late success is stopped off-thread.
            Ok(generation) => {
                // An attached replacement owns the identity. The stop worker
                // checks the live generation before acting and emits no ack
                // for a mismatch, so do not leave a retirement reservation
                // waiting for an acknowledgement that cannot arrive.
                let replacement_attached = self.resource(&id).is_some_and(|resource| {
                    resource.read_with(cx, |resource, _| resource.has_runtime())
                });
                if !replacement_attached && (retiring || matches_request) {
                    self.retiring_starts
                        .insert(id.clone(), RetiringStart::Stopping(generation));
                } else if replacement_attached && retiring {
                    self.retiring_starts.remove(&id);
                }
                self.stop_stale_start(id, generation);
            }
            Err(message) if matches_request => self.fail_start(&id, message, cx),
            Err(_) => {
                if retiring {
                    self.retiring_starts.remove(&id);
                }
            }
        }
    }
}
