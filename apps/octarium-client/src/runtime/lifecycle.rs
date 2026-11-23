//! Worker startup, mailbox composition, polling and bounded shutdown.

use octarium_sync::PoisonExt;

use crate::runtime::*;

impl Connection {
    pub(crate) fn start(
        profile: octarium_daemon_manager::LocalProfile,
        local_ready: Arc<AtomicBool>,
    ) -> std::io::Result<Self> {
        Self::start_in(profile, crate::preferences::client_directory(), local_ready)
    }

    pub(super) fn start_in(
        profile: octarium_daemon_manager::LocalProfile,
        client_directory: std::path::PathBuf,
        local_ready: Arc<AtomicBool>,
    ) -> std::io::Result<Self> {
        let file_creates = files::create::Owner::new();
        let worker_file_creates = file_creates.clone();
        let local_preferences = Arc::new(Mutex::new(None));
        let worker_preferences = local_preferences.clone();
        let presentation = Arc::new(std::sync::OnceLock::new());
        let worker_presentation = presentation.clone();
        let terminal = Arc::new(Mutex::new(None));
        let worker_terminal = terminal.clone();
        let terminals = Arc::new(Mutex::new(TerminalRegistry::default()));
        let worker_terminals = terminals.clone();
        let actions = Arc::new(Mutex::new(None));
        let pending = actions.clone();
        let latest = Arc::new(Mutex::new(Latest::default()));
        let request = Arc::new(AtomicU64::new(1));
        let stop = Arc::new(AtomicBool::new(false));
        let mailbox = latest.clone();
        let current = request.clone();
        let stopping = stop.clone();
        let (sessions, inbox) = mailbox::channel_init();
        let inbox = match crate::logging::logger() {
            Some(logger) => inbox.with_logger(logger),
            None => inbox,
        };
        let locale = Arc::new(Mutex::new(SupportedLocale::default()));
        let worker_locale = locale.clone();
        let editors = Arc::new(Mutex::new(HashMap::new()));
        let worker_editors = editors.clone();
        let (panes, pane_intents) = mpsc::sync_channel(16);
        let reading_demand = session::details::DemandSlot::default();
        let worker_reading_demand = reading_demand.clone();
        let git_demand = files::git::DemandSlot::default();
        let worker_git_demand = git_demand.clone();
        let (projects, project_roots) = mpsc::sync_channel(2);
        let (creations, creation_intents) = mpsc::sync_channel(1);
        let git = {
            let _guard = crate::async_runtime::runtime().enter();
            GitReader::start()?
        };
        // Capture storage policy once; reconnecting never recaptures it. The
        // injected factory opens each scoped store lazily on the worker.
        let draft_root = client_directory.join("session-drafts-v1");
        let draft_factory = DraftFactory::new(move |key| {
            octarium_store::persistence::SessionDraftStore::new(
                draft_root.clone(),
                octarium_store::persistence::DraftScope::new(
                    key.workspace.backend.clone(),
                    key.workspace.workspace.clone(),
                ),
            )
            .start()
        });
        let worker_notify = Arc::new(tokio::sync::Notify::new());
        let worker_task_notify = worker_notify.clone();
        let history_wake_notify = worker_notify.clone();
        let inbox = inbox.with_wake(Arc::new(move || history_wake_notify.notify_one()));
        let worker = thread::Builder::new()
            .name("octarium-nsh-client".into())
            .spawn(move || {
                let inbox = inbox.into_inbox();
                // Even explicit reconnect/project intents wait for the App to
                // apply all local settings. Teardown never opens a connection.
                while !local_ready.load(Ordering::Acquire) {
                    if stopping.load(Ordering::Acquire) {
                        return;
                    }
                    thread::sleep(Duration::from_millis(4));
                }
                if stopping.load(Ordering::Acquire) {
                    return;
                }
                Worker {
                    terminal: worker_terminal,
                    terminals: worker_terminals,
                    editors: worker_editors,
                    viewport_cache: viewport_cache::Cache::open(client_directory.clone()),
                    bookmarks: viewport_cache::Cache::open_bookmarks(client_directory.clone()),
                    viewport_handoffs: Default::default(),
                    backend: BackendOwner::new(profile, client_directory),
                    actions: pending,
                    latest: mailbox,
                    request: current,
                    stop: stopping,
                    observation: None,
                    model: Snapshot::connecting(1),
                    inbox,
                    pane_intents,
                    reading_demand: worker_reading_demand,
                    git_demand: worker_git_demand,
                    file_creates: worker_file_creates,
                    project_roots,
                    creation_intents,
                    creation: None,
                    first_prompts: Vec::new(),
                    renames: HashMap::new(),
                    session_renames: Default::default(),
                    closing_sessions: Vec::new(),
                    close_workspaces: HashMap::new(),
                    workspace_lanes: HashMap::new(),
                    session: SessionHandle::default(),
                    draft_factory: Some(draft_factory),
                    snapshots: HashMap::new(),
                    retired_sessions: Vec::new(),
                    locale: worker_locale,
                    locale_applied: SupportedLocale::default(),
                    local_preferences: worker_preferences,
                    presentation: worker_presentation,
                    files: None,
                    git,
                    files_incarnation: 0,
                    files_admission_error: None,
                    projected_rows: 0,
                    tasks: tasks::TaskRunner::new(worker_task_notify),
                    task_outcomes: Rc::default(),
                    pending_editor: None,
                    pending_preferences: None,
                }
                .run();
            })?;
        Ok(Self {
            worker_thread: Some(worker.thread().clone()),
            worker_notify,
            local_preferences,
            presentation,
            terminal,
            terminals,
            editors,
            actions,
            latest,
            request,
            stop,
            sessions: Rc::new(sessions),
            locale,
            panes,
            reading_demand,
            git_demand,
            #[cfg(test)]
            registry_refreshes: Default::default(),
            file_creates,
            projects,
            creations,
        })
    }

    #[cfg(test)]
    pub(crate) fn start_isolated(
        socket: std::path::PathBuf,
        client_directory: std::path::PathBuf,
    ) -> std::io::Result<Self> {
        Self::start_in(
            octarium_daemon_manager::LocalProfile::attach(socket),
            client_directory,
            Arc::new(AtomicBool::new(true)),
        )
    }

    pub(crate) fn take(&self) -> Option<Snapshot> {
        self.latest.try_lock().ok()?.take()
    }

    pub(crate) fn files_wake(&self) -> Arc<super::files::wake::FilesWake> {
        self.latest.lock_or_recover().files_wake.clone()
    }

    pub(crate) fn model_wake(&self) -> Arc<super::files::wake::FilesWake> {
        self.latest.lock_or_recover().model_wake.clone()
    }

    pub(crate) fn stop(&self) {
        self.file_creates.stop(&self.stop);
        self.sessions.close();
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Worker {
    pub(super) fn publish(&mut self) {
        self.publish_with_files_hint(false);
    }

    pub(super) fn publish_with_files_hint(&mut self, files_changed: bool) {
        if !self.stop.load(Ordering::Acquire)
            && self.request.load(Ordering::Acquire) == self.model.request
        {
            let dirty = std::mem::take(&mut self.model.sessions_dirty);
            let reset = std::mem::take(&mut self.model.sessions_reset);
            let model = self.model.clone();
            let (files_wake, model_wake) = {
                let mut latest = self.latest.lock_or_recover();
                latest.publish(model, dirty, reset);
                latest.files_pending |= files_changed;
                (
                    latest.files_pending.then(|| latest.files_wake.clone()),
                    latest.model_wake.clone(),
                )
            };
            if let Some(wake) = files_wake {
                wake.notify();
            }
            model_wake.notify();
        }
    }

    fn fail(&mut self, error: String) {
        if let Ok(mut registry) = self.terminals.lock() {
            registry.current.clear();
        }
        self.withdraw_files();
        self.session.withdraw();
        self.withdraw_sessions();
        self.model.error = Some(error);
        self.model.service = None;
        self.model.registry_service = None;
        self.model.member_activity = Default::default();
        self.model.registry_request = None;
        self.model.history.clear();
        for row in &mut self.model.sessions {
            row.withdraw();
            row.transcript = Default::default();
            row.reading_namespace = 0;
        }
        // Withdrawal changes every retained row and is a full replacement of
        // the observable session scope.
        self.model.sessions_reset = true;
        self.model.status = Status::ObservationUnavailable;
        // Expose the failure before potentially blocking workspace-release cleanup.
        self.publish();
        self.retire_sessions();
    }

    pub(super) fn report_failure(&mut self, stage: &'static str, error: Failure, elapsed: Duration) {
        // Capture the exact source before fail() withdraws and retires owners.
        let service = self
            .observation
            .as_ref()
            .map(|owner| &owner.service)
            .or(self.model.service.as_ref())
            .or(self.model.registry_service.as_ref());
        crate::logging::worker_failed(
            stage,
            error.cause,
            service,
            self.model.selected.as_ref(),
            self.model.request,
            elapsed,
        );
        self.fail(error.detail);
    }

    fn run(mut self) {
        let local = tokio::task::LocalSet::new();
        crate::async_runtime::runtime().block_on(local.run_until(async move {
            // The startup gate has already published the effective local locale.
            // Apply it before the first connect, projection or queued action.
            self.apply_locale();
            let started = Instant::now();
            if let Err(error) = self.connect(1) {
                self.report_failure("connect", error, started.elapsed());
            }
            self.publish();
            let mut stopping_at = None;
            loop {
                let stopping = self.stop.load(Ordering::Acquire);
                let files_error = self.model.files.error.clone();
                let mut changed = self.apply_edits();
                changed |= self.poll_retired_sessions();
                if stopping {
                    self.refuse_queued_panes();
                    self.withdraw_files();
                    self.session.withdraw();
                    self.withdraw_sessions();
                    if let Some(observation) = &mut self.observation {
                        changed |= observation.sessions.poll().needs_frame;
                    }
                    let deadline =
                        *stopping_at.get_or_insert_with(|| Instant::now() + Duration::from_secs(5));
                    if (self.inbox.settled()
                        && self.closing_sessions.is_empty()
                        && self.session.is_settled()
                        && self
                            .retired_sessions
                            .iter()
                            .all(|owner| owner.permission_receipts_settled())
                        && self.observation.as_ref().is_none_or(|observation| {
                            observation.sessions.permission_receipts_settled()
                        }))
                        || Instant::now() >= deadline
                    {
                        break;
                    }
                } else {
                    let action = self.actions.lock_or_recover().take();
                    if let Some(action) = action {
                        // Draft owners and original observers outlive connection
                        // replacement. A disk error must not prevent reconnecting.
                        let started = Instant::now();
                        let (stage, result) = match action {
                            Action::Connect(request) => ("connect", self.connect(request)),
                            Action::Select(request, key, expected, hints) => {
                                ("select", self.begin_select(request, key, expected, hints))
                            }
                        };
                        if let Err(error) = result {
                            self.report_failure(stage, error, started.elapsed());
                        }
                        changed = true;
                    } else {
                        let started = Instant::now();
                        match self.events() {
                            Ok(events_changed) => changed |= events_changed,
                            Err(error) => {
                                self.report_failure("events", error, started.elapsed());
                                changed = true;
                            }
                        }
                    }
                    changed |= self.drain_task_outcomes();
                    for snapshot in self.snapshots.values() {
                        if self
                            .session
                            .fence_context(snapshot, self.model.service.as_ref())
                        {
                            changed = true;
                            self.inbox.mark_dirty(snapshot.key.clone());
                        }
                    }
                    let discovery_changed = self.session.reconcile_discovery(
                        self.model.request,
                        self.model.service.as_ref(),
                        &self.snapshots,
                    );
                    if !discovery_changed.is_empty() {
                        changed = true;
                    }
                    for key in discovery_changed {
                        self.inbox.mark_dirty(key);
                    }
                    changed |= self.poll_details();
                    self.poll_git_overview();
                    changed |= self.add_projects();
                    changed |= self.create_sessions();
                    changed |= self.commands();
                }
                changed |= self.poll_creation();
                changed |= self.poll_first_prompts();
                self.poll_closes();
                changed |= self.poll_workspace_rename();
                let files_changed = self.project_files() || self.model.files.error != files_error;
                changed |= files_changed;
                changed |= self.git.tick();
                if self.model.git != self.git.view {
                    self.model.git = self.git.view.clone();
                    changed = true;
                }
                changed |= self.apply_edits();
                for snapshot in self.snapshots.values() {
                    if self.session.reconcile(
                        snapshot,
                        self.model.service.as_ref(),
                        self.inbox.pinned(&snapshot.key),
                    ) {
                        changed = true;
                        self.inbox.mark_dirty(snapshot.key.clone());
                    }
                }
                if self.inbox.poll_inspections(
                    &mut self.session,
                    self.model.request,
                    self.model.service.as_ref(),
                    &self.snapshots,
                ) {
                    changed = true;
                    self.inbox.mark_all_dirty();
                }
                if self.session.poll_discovery() {
                    changed = true;
                    self.inbox.mark_all_dirty();
                }
                changed |= self.inbox.deliver_created(&mut self.session);
                if self.session.poll_queue(
                    &self.snapshots,
                    &|key| self.inbox.pinned(key),
                    stopping,
                ) {
                    changed = true;
                    self.inbox.mark_all_dirty();
                }
                changed |= self.apply_locale();
                changed |= self.inbox.poll_history();
                changed |= self.refresh_server_hostname();
                changed |= self.backend.poll_member_activity(&mut self.model);
                if changed {
                    self.project_sessions();
                }
                // Publish paging availability from the same snapshot as the reading.
                changed |= self.project_history();
                if changed {
                    self.publish_with_files_hint(files_changed);
                }
                self.viewport_cache.flush(Instant::now());
                self.bookmarks.flush(Instant::now());
                let wait_interval = self
                    .observation
                    .as_ref()
                    .and_then(|observation| observation.details.next_deadline())
                    .map_or(POLL_INTERVAL, |deadline| {
                        POLL_INTERVAL.min(deadline.saturating_duration_since(Instant::now()))
                    });
                self.tasks.wait_tick(wait_interval).await;
            }
            // Accepted draft writes outlive their observers. Cleanup never joins on the UI.
            // Process termination is not a flush barrier; an unsaved notice is not durability.
            self.session.withdraw();
            self.withdraw_sessions();
            self.retire_sessions();
            self.backend.disconnect();
            self.viewport_cache.finish();
            self.bookmarks.finish();
        }));
    }
}
