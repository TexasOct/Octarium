//! Control connection, project registration and workspace acquisition.

pub(super) mod backend;
pub(super) mod registry;

// Registered foundation; the current product workers are not yet cut over.
#[allow(dead_code)]
pub(crate) mod controller;

#[cfg(test)]
mod tests;

use octarium_domain::workspace::ProjectId;

use crate::runtime::*;

pub(crate) type ProjectRegistration = Receiver<Result<ProjectId, String>>;

pub(super) struct AddProject {
    root: std::path::PathBuf,
    request: u64,
    service: ServiceId,
    result: SyncSender<Result<ProjectId, String>>,
}

impl Connection {
    /// Register only the project. Return its authoritative ID separately from
    /// the coalesced registry publication.
    pub(crate) fn add_project(
        &self,
        root: std::path::PathBuf,
        request: u64,
        service: ServiceId,
    ) -> Result<ProjectRegistration, String> {
        if self.stop.load(Ordering::Acquire) {
            return Err("The connection worker has stopped".into());
        }
        let (result, receipt) = mpsc::sync_channel(1);
        self.projects
            .try_send(AddProject {
                root,
                request,
                service,
                result,
            })
            .map_err(|_| "A project is already being added; try again shortly".to_owned())?;
        Ok(receipt)
    }

    pub(crate) fn reconnect(&self) -> Result<u64, String> {
        self.submit(None, Action::Connect)
    }

    pub(crate) fn select(&self, key: WorkspaceKey) -> Result<u64, String> {
        self.select_with_hints(key, Vec::new())
    }

    pub(crate) fn select_with_hints(
        &self,
        key: WorkspaceKey,
        hints: Vec<SessionKey>,
    ) -> Result<u64, String> {
        self.submit(None, |request| Action::Select(request, key, None, hints))
    }

    pub(crate) fn select_provisioned(
        &self,
        key: WorkspaceKey,
        original_request: u64,
        daemon: ServiceId,
        project: octarium_domain::workspace::ProjectId,
    ) -> Result<u64, String> {
        self.submit(Some(original_request), |request| {
            Action::Select(
                request,
                key,
                Some(ProvisionedWorkspace { daemon, project }),
                Vec::new(),
            )
        })
    }

    fn submit(
        &self,
        expected: Option<u64>,
        action: impl FnOnce(u64) -> Action,
    ) -> Result<u64, String> {
        let mut pending = self
            .actions
            .try_lock()
            .map_err(|_| "Connection worker is busy; try the selection again")?;
        let current = self.request.load(Ordering::Acquire);
        if expected.is_some_and(|expected| expected != current) {
            return Err("Workspace selection changed".into());
        }
        let next = current
            .checked_add(1)
            .ok_or("Connection request sequence exhausted")?;
        // Gate registration against the new request before the background worker
        // processes navigation. Lock order is action slot -> admission gate only.
        self.file_creates.advance(&self.request, &self.stop, next)?;
        // A single latest-intent slot coalesces rapid selections. Publish the fence
        // under the same lock, so rejection cannot roll back an already seen intent.
        *pending = Some(action(next));
        drop(pending);
        self.wake_worker();
        Ok(next)
    }
}

impl Observation {
    pub(super) fn subscribe(workspace: impl Into<Arc<RemoteWorkspace>>) -> Result<Self, Failure> {
        let workspace = workspace.into();
        let backend = workspace.backend();
        let service = backend.identity();
        let sessions =
            SessionController::observe_workspace(backend.clone(), workspace.key().clone(), None)?;
        if let Some(snapshot) = sessions.workspace_observation().snapshot {
            validate_snapshot(snapshot, &service, workspace.key())?;
        }
        Ok(Self {
            backend,
            sessions,
            service,
            published_cursor: None,
            details: Default::default(),
            pending_hints: HashSet::new(),
            git_overview: Default::default(),
            workspace,
        })
    }

    pub(super) fn snapshot(&self) -> Option<&BackendSnapshot> {
        self.sessions.workspace_observation().snapshot
    }
}

impl Worker {
    /// Nonblocking display-only refresh; never reconnect or migrate receipt custody.
    pub(super) fn refresh_server_hostname(&mut self) -> bool {
        let hostname = match self.backend.control() {
            Ok(control) => match control.server_hostname_snapshot() {
                Some(hostname) => hostname,
                None => return false,
            },
            Err(_) => None,
        };
        if self.model.server_hostname == hostname {
            return false;
        }
        self.model.server_hostname = hostname;
        true
    }

    pub(super) fn connect(&mut self, request: u64) -> Result<(), Failure> {
        self.tasks.cancel_where(|_| true);
        self.task_outcomes.borrow_mut().clear();
        self.pending_editor = None;
        self.pending_preferences = None;
        // Reconnection revokes preparation authority, not original request custody.
        self.close_workspaces.clear();
        self.terminals
            .lock()
            .map_err(|_| "Terminal registry unavailable")?
            .current
            .clear();
        self.withdraw_files();
        self.session.withdraw();
        self.withdraw_sessions();
        // Acquisition is not proof of native-source replacement. Keep read-only
        // message owners until a validated service/file or membership replaces them.
        self.snapshots.clear();
        self.retire_sessions();
        if self.retired_sessions.len() >= 32 {
            return Err("Original permission observers are retained; reconnect deferred until receipt custody can be transferred.".into());
        }
        self.backend.disconnect();
        self.model = Snapshot::connecting(request);
        // Replacing the connection invalidates every retained native tab.
        self.model.sessions_reset = true;
        self.publish();
        let (registry, registry_service) = self.backend.connect()?;
        self.refresh_server_hostname();
        self.model.registry(&registry_service.backend, &registry);
        self.model.registry_service = Some(registry_service);
        self.model.registry_request = Some(request);
        self.model.connected = true;
        self.model.status = if self.model.workspaces.is_empty() {
            Status::NoWorkspaces
        } else {
            Status::SelectWorkspace
        };
        crate::logging::worker_ready();
        Ok(())
    }

    pub(super) fn begin_select(
        &mut self,
        request: u64,
        key: WorkspaceKey,
        expected: Option<ProvisionedWorkspace>,
        ui_hints: Vec<SessionKey>,
    ) -> Result<(), Failure> {
        self.tasks
            .cancel_where(|group| matches!(group, tasks::TaskGroup::Select(_)));
        self.task_outcomes.borrow_mut().clear();
        self.pending_editor = None;
        self.pending_preferences = None;
        // Replace the request authority, not a healthy leased lane still
        // retained by the editor, terminal or an outstanding receipt.
        self.withdraw_files();
        self.session.withdraw();
        self.withdraw_sessions();
        // Keep source-owned readings while revoking operation authority. Only a
        // validated service/native file or authoritative removal replaces them.
        self.snapshots.clear();
        self.retire_sessions();
        if self.retired_sessions.len() >= 32 {
            return Err(
                "Original permission observers are still pending; workspace replacement deferred."
                    .into(),
            );
        }
        self.model.request = request;
        self.model.registry_request = None;
        // A newly admitted target is not bound to the outgoing observation.
        self.model.service = None;
        self.model.selected = Some(key.clone());
        self.model.sessions.clear();
        self.model.session_tabs.clear();
        self.model.error = None;
        self.model.status = Status::OpeningWorkspace;
        self.publish();
        self.workspace_lanes
            .retain(|_, lane| lane.strong_count() > 0);
        let retained = self
            .workspace_lanes
            .get(&key)
            .and_then(std::sync::Weak::upgrade);
        self.retire_close_workspace(&key);
        let control = self.backend.control()?.clone();
        let expected_daemon = control.daemon_service_id()?;
        if expected
            .as_ref()
            .is_some_and(|expected| expected.daemon != expected_daemon)
        {
            return Err("The original daemon service changed".into());
        }
        let mut hints = ui_hints;
        if let Some(store) = self.presentation.get() {
            for session_key in controller::content::ContentLayout::read(store, &key).selected_sessions() {
                if !hints.contains(&session_key) {
                    hints.push(session_key);
                }
            }
        }
        let has_editor = self
            .editors
            .lock()
            .map_err(|_| "Editor registry unavailable")?
            .contains_key(&key);
        if !has_editor {
            let pref_control = control.clone();
            let pref_dir = self.backend.client_directory().to_path_buf();
            let pref_backend = key.backend.clone();
            let pref_key = key.clone();
            let pref_outcomes = self.task_outcomes.clone();
            self.tasks.spawn(tasks::TaskGroup::Select(request), async move {
                let result = crate::preferences::fetch_remote_preference_seed_async(
                    &pref_control,
                    &pref_dir,
                    &pref_backend,
                )
                .await;
                pref_outcomes
                    .borrow_mut()
                    .push_back(TaskOutcome::PreferencesReady {
                        request,
                        workspace: pref_key,
                        result,
                    });
            });
        }
        let started = Instant::now();
        if let Some(lane) = retained
            && lane.invalidation().is_none()
            && lane.daemon_service_id()? == expected_daemon
        {
            if expected
                .as_ref()
                .is_some_and(|expected| expected.project.as_path() != lane.workspace_root())
            {
                return Err("Workspace destination project changed".into());
            }
            return self.finish_workspace_acquired(request, key, expected_daemon, hints, lane);
        }

        let acq_outcomes = self.task_outcomes.clone();
        let acq_key = key.clone();
        self.tasks.spawn(tasks::TaskGroup::Select(request), async move {
            let opened = match expected {
                Some(expected) => {
                    control
                        .open_workspace_key_at_async(
                            acq_key.clone(),
                            &expected.daemon,
                            &expected.project,
                            tasks::sleep,
                        )
                        .await
                }
                None => {
                    control
                        .open_workspace_key_async(acq_key.clone(), tasks::sleep)
                        .await
                }
            };
            let result = opened.map(Arc::new).map_err(Failure::from);
            acq_outcomes
                .borrow_mut()
                .push_back(TaskOutcome::WorkspaceAcquired {
                    request,
                    key: acq_key,
                    expected_daemon,
                    hints,
                    started,
                    result,
                });
        });
        Ok(())
    }

    pub(super) fn drain_task_outcomes(&mut self) -> bool {
        let mut changed = false;
        loop {
            let Some(outcome) = self.task_outcomes.borrow_mut().pop_front() else {
                break;
            };
            match outcome {
                TaskOutcome::WorkspaceAcquired {
                    request,
                    key,
                    expected_daemon,
                    hints,
                    started,
                    result,
                } => {
                    if self.model.request != request || self.request.load(Ordering::Acquire) != request {
                        continue;
                    }
                    match result.and_then(|remote| {
                        self.finish_workspace_acquired(request, key, expected_daemon, hints, remote)
                    }) {
                        Ok(()) => changed = true,
                        Err(error) => {
                            self.report_failure("select", error, started.elapsed());
                            changed = true;
                        }
                    }
                }
                TaskOutcome::PreferencesReady {
                    request,
                    workspace,
                    result,
                } => {
                    if self.model.request != request || self.request.load(Ordering::Acquire) != request {
                        continue;
                    }
                    if let Some(pending) = self.pending_editor.take() {
                        if pending.request == request && pending.scope.workspace == workspace {
                            self.attach_editor_with_seed(
                                &pending.control,
                                pending.scope,
                                pending.workspace,
                                result,
                            );
                            changed = true;
                        } else {
                            self.pending_editor = Some(pending);
                        }
                    } else {
                        self.pending_preferences = Some((request, workspace, result));
                    }
                }
            }
        }
        changed
    }

    fn attach_editor_with_seed(
        &mut self,
        control: &ClientControl,
        scope: FilesScope,
        editor_workspace: Arc<RemoteWorkspace>,
        seed_result: Result<Option<octarium_store::persistence::ClientStateV4>, String>,
    ) {
        let editor_result = seed_result.and_then(|seed| {
            let store = crate::preferences::open_remote_preferences_with_seed(
                control,
                self.backend.client_directory(),
                scope.workspace.backend.clone(),
                seed,
            )?;
            let drafts = store.file_drafts(octarium_store::persistence::DraftScope::new(
                scope.workspace.backend.clone(),
                scope.workspace.workspace.clone(),
            ));
            let editor = Editor::start(
                scope.clone(),
                editor_workspace,
                Arc::new(drafts),
                self.request.clone(),
            )?;
            self.editors
                .lock()
                .map_err(|_| "Editor registry unavailable".to_owned())?
                .insert(scope.workspace.clone(), editor);
            Ok(())
        });
        if let Err(error) = editor_result {
            self.model.error = Some(format!("Workspace editor unavailable: {error}"));
        }
        self.model.files.scope = Some(scope);
    }

    fn finish_workspace_acquired(
        &mut self,
        request: u64,
        key: WorkspaceKey,
        expected_daemon: ServiceId,
        hints: Vec<SessionKey>,
        remote: Arc<RemoteWorkspace>,
    ) -> Result<(), Failure> {
        let workspace_lane_daemon = remote.daemon_service_id()?;
        if workspace_lane_daemon != expected_daemon {
            return Err(Failure::new(
                crate::logging::FailureCause::Link(
                    crate::InvalidationReason::StaleEpoch,
                    Some(octarium_api::ErrorCode::StaleService),
                ),
                "Daemon service changed. Reconnect explicitly.",
            ));
        }
        // The acquired workspace owns a distinct service epoch. Its full
        // identity is validated against its own snapshot, not the daemon's
        // control-lane bootstrap identity.
        let mut observation = Observation::subscribe(remote)?;
        self.workspace_lanes
            .insert(key.clone(), Arc::downgrade(&observation.workspace));
        self.close_workspaces.insert(
            request,
            session::closing::CloseAuthority {
                workspace: observation.workspace.key().clone(),
                service: observation.service.clone(),
                backend: observation.workspace.backend(),
                owner: Some(observation.workspace.clone()),
            },
        );
        self.snapshots = observation
            .snapshot()
            .map(|snapshot| {
                snapshot
                    .sessions
                    .iter()
                    .map(|snapshot| (snapshot.key.clone(), snapshot.clone()))
                    .collect()
            })
            .unwrap_or_default();
        self.model.service = Some(observation.service.clone());
        self.model.sessions = observation
            .snapshot()
            .map(|snapshot| {
                snapshot
                    .sessions
                    .iter()
                    .map(|session| {
                        // The history owner projects the live snapshot and saved
                        // prefix after the baseline rows are published.
                        SessionRow::from_snapshot(session, Arc::default(), 0)
                    })
                    .collect()
            })
            .unwrap_or_default();
        self.model.session_tabs = self
            .snapshots
            .values()
            .map(|session| (session.key.clone(), NativeTab::from_snapshot(session)))
            .collect();
        // Pre-open hinted visible session detail streams immediately so they
        // run in parallel with editor, terminal and UI layout restoration.
        for hint_key in hints {
            if hint_key.workspace == key
                && self.snapshots.contains_key(&hint_key)
                && !observation.details.contains(&hint_key)
                && let Ok(stream) = observation.workspace.observe_session_detail_woken(
                    hint_key.clone(),
                    std::num::NonZeroU64::new(300).unwrap(),
                    self.tasks.waker(),
                )
            {
                observation.details.preopen_stream(hint_key.clone(), stream);
                observation.pending_hints.insert(hint_key);
            }
        }
        // A new workspace observation is a full native-scope replacement: the
        // app must observe every retained row and tab even at equal revisions.
        self.model.sessions_reset = true;
        self.model
            .sessions_dirty
            .extend(self.model.sessions.iter().map(|row| row.key.clone()));
        self.model.status = Status::Observing;
        self.files_incarnation = self
            .files_incarnation
            .checked_add(1)
            .ok_or("Files observation sequence exhausted")?;
        let scope = FilesScope {
            workspace: observation.workspace.key().clone(),
            request,
            incarnation: self.files_incarnation,
        };
        let files = observation.workspace.files();
        if files.workspace() != &scope.workspace {
            return Err("Files handle belongs to another workspace".into());
        }
        // The tree starts after the existing preference writer hydrates. Never
        // publish a default ordering over a still-unavailable saved choice.
        self.files = None;
        let existing_editor = self
            .editors
            .lock()
            .map_err(|_| "Editor registry unavailable")?
            .get(&scope.workspace)
            .cloned();
        if let Some(editor) = existing_editor {
            if let Err(error) = editor.attach(scope.clone(), observation.workspace.clone()) {
                self.model.error = Some(format!("Workspace editor unavailable: {error}"));
            }
            self.model.files.scope = Some(scope.clone());
        } else if let Some((pref_request, pref_workspace, seed_result)) =
            self.pending_preferences.take()
            && pref_request == request
            && pref_workspace == key
        {
            if let Ok(control) = self.backend.control().cloned() {
                self.attach_editor_with_seed(
                    &control,
                    scope.clone(),
                    observation.workspace.clone(),
                    seed_result,
                );
            }
        } else if let Ok(control) = self.backend.control().cloned() {
            self.pending_editor = Some(PendingEditorAttachment {
                request,
                control,
                scope: scope.clone(),
                workspace: observation.workspace.clone(),
            });
        }
        // Re-admit navigation only after acquisition validated this control
        // bootstrap against the workspace transport, never its observation epoch.
        self.model.registry_service = Some(expected_daemon.clone());
        self.model.registry_request = Some(request);
        self.git.attach(
            GitScope {
                workspace: observation.workspace.key().clone(),
                request,
                incarnation: self.files_incarnation,
            },
            Arc::new(observation.workspace.git()),
            observation.workspace.workspace_root().to_path_buf(),
        );
        self.model.git = self.git.view.clone();
        // Preparing an observation never starts a process. Finish this fallible
        // acquisition before transferring any session custody.
        let mut registry = self
            .terminals
            .lock()
            .map_err(|_| "Terminal registry unavailable")?;
        registry.prune_retired();
        for binding in registry.bindings.values_mut() {
            if binding.adoptable(&observation.workspace, &expected_daemon) {
                binding.authority_request = request;
            }
        }
        let reusable = registry
            .current
            .get(observation.workspace.key())
            .and_then(|id| registry.bindings.get(id))
            .filter(|binding| binding.reusable(&observation.workspace, &expected_daemon))
            .cloned();
        let terminal = if let Some(mut binding) = reusable {
            // Keep controller, terminal ID, opener and original lease. Only the
            // current projection's authority changes; captured closes stay exact.
            binding.authority_request = request;
            binding
        } else {
            registry.reserve_binding()?;
            TerminalBinding {
                request,
                authority_request: request,
                retired: Arc::new(AtomicBool::new(false)),
                controller: octarium_ui_terminal::controller::TerminalController::start()
                    .map_err(|error| error.to_string())?,
                scope: octarium_ui_terminal::controller::TerminalScope::new(
                    observation.workspace.key().clone(),
                    observation.workspace.workspace_root().to_path_buf(),
                    registry
                        .restore_ids
                        .remove(observation.workspace.key())
                        .unwrap_or_default(),
                ),
                opener: Arc::new(observation.workspace.pty_opener()),
                agent_intent: None,
                owner: observation.workspace.clone(),
                control_service: expected_daemon,
            }
        };
        // No view is necessarily mounted yet. Parking must gate the controller
        // itself, not depend on a native view eventually running its cleanup.
        terminal.controller.set_display_active(false);
        registry
            .current
            .insert(terminal.scope.workspace().clone(), terminal.request);
        registry.bindings.insert(terminal.request, terminal.clone());
        drop(registry);
        *self
            .terminal
            .lock()
            .map_err(|_| "Terminal registry unavailable")? = Some(terminal);
        // Only transfer originals after fallible actor acquisition has finished.
        // A failed selection must leave their exact previous owner retained.
        self.session = observation
            .sessions
            .inherit_custody(&mut self.retired_sessions, &mut self.draft_factory)?;
        // Attach only after every fallible acquisition and the atomic custody
        // move. Refusal remains queue feedback, not a failed ownership transfer.
        self.session
            .attach_recovery(&observation.backend, observation.workspace.key());
        if let Some(snapshot) = observation.snapshot() {
            self.session.discover_recoveries(&snapshot.queue_recoveries);
        }
        self.retired_sessions
            .retain(|owner| owner.has_permission_receipts() || owner.has_custody());
        self.observation = Some(observation);
        Ok(())
    }

    /// One chosen project root per turn: register it and publish the refreshed
    /// registry. A failure is reported once and never retried.
    pub(super) fn add_projects(&mut self) -> bool {
        let Ok(AddProject {
            root,
            request,
            service,
            result,
        }) = self.project_roots.try_recv()
        else {
            return false;
        };
        if !self.current_registry(request, &service) {
            let _ = result.try_send(Err(
                "The project registry changed before registration".into()
            ));
            return false;
        }
        let added = self
            .add_project(&root, &service)
            .map_err(|error| format!("Could not add {}: {error}", root.display()));
        let changed = added.is_ok();
        let _ = result.try_send(added);
        changed
    }

    /// Validate and register the project without provisioning a workspace.
    fn add_project(
        &mut self,
        root: &std::path::Path,
        service: &ServiceId,
    ) -> Result<ProjectId, String> {
        let control = self.backend.control()?;
        let validated = control
            .validate_project(root)
            .map_err(|error| error.to_string())?;
        let project = control
            .register_project_metadata(
                root,
                validated.display_name.clone(),
                validated.description.clone(),
            )
            .map_err(|error| error.to_string())?;
        let registry = control
            .registry_snapshot_at(service)
            .map_err(|error| error.to_string())?;
        self.model.registry(&service.backend, &registry);
        self.model.error = None;
        if self.model.status != Status::Observing {
            self.model.status = Status::ProjectAdded(project.display_name);
        }
        Ok(project.id)
    }
}

fn validate_snapshot(
    snapshot: &BackendSnapshot,
    service: &ServiceId,
    key: &WorkspaceKey,
) -> Result<(), String> {
    if &snapshot.cursor.service != service
        || service.epoch == 0
        || service.backend != key.backend
        || snapshot
            .sessions
            .iter()
            .any(|session| session.key.workspace != *key)
    {
        return Err("Daemon returned a foreign service or workspace snapshot".into());
    }
    Ok(())
}
