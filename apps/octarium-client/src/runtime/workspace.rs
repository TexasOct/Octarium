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
        self.submit(None, |request| Action::Select(request, key, None))
    }

    pub(crate) fn select_provisioned(
        &self,
        key: WorkspaceKey,
        original_request: u64,
        daemon: ServiceId,
        project: octarium_domain::workspace::ProjectId,
    ) -> Result<u64, String> {
        self.submit(Some(original_request), |request| {
            Action::Select(request, key, Some(ProvisionedWorkspace { daemon, project }))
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
        if let Some(worker) = &self.worker_thread {
            worker.unpark();
        }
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

    pub(super) fn select(
        &mut self,
        request: u64,
        key: WorkspaceKey,
        expected: Option<ProvisionedWorkspace>,
    ) -> Result<(), Failure> {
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
        let control = self.backend.control()?;
        let expected_daemon = control.daemon_service_id()?;
        if expected
            .as_ref()
            .is_some_and(|expected| expected.daemon != expected_daemon)
        {
            return Err("The original daemon service changed".into());
        }
        let remote = match retained {
            Some(lane)
                if lane.invalidation().is_none()
                    && lane.daemon_service_id()? == expected_daemon =>
            {
                if expected
                    .as_ref()
                    .is_some_and(|expected| expected.project.as_path() != lane.workspace_root())
                {
                    return Err("Workspace destination project changed".into());
                }
                lane
            }
            _ => Arc::new(match expected {
                Some(expected) => control.open_workspace_key_at(
                    key.clone(),
                    &expected.daemon,
                    &expected.project,
                )?,
                None => control.open_workspace_key(key.clone())?,
            }),
        };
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
        // An unavailable editor store must not tear down healthy session/tree
        // observations. Keep its diagnostic and let an explicit selection retry.
        let editor_result = (|| -> Result<(), String> {
            let existing = self
                .editors
                .lock()
                .map_err(|_| "Editor registry unavailable")?
                .get(&scope.workspace)
                .cloned();
            // File operations retain their source independently without acquiring
            // a second daemon observer for this observation.
            let editor_workspace = observation.workspace.clone();
            if let Some(editor) = existing {
                editor.attach(scope.clone(), editor_workspace)?;
            } else {
                // Reuse the detached client's actual namespace and generation.
                let store = crate::preferences::open_remote_preferences(
                    control,
                    self.backend.client_directory(),
                    scope.workspace.backend.clone(),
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
                    .map_err(|_| "Editor registry unavailable")?
                    .insert(scope.workspace.clone(), editor);
            }
            Ok(())
        })();
        if let Err(error) = editor_result {
            self.model.error = Some(format!("Workspace editor unavailable: {error}"));
        }
        self.model.files.scope = Some(scope.clone());
        let files = observation.workspace.files();
        if files.workspace() != &scope.workspace {
            return Err("Files handle belongs to another workspace".into());
        }
        // The tree starts after the existing preference writer hydrates. Never
        // publish a default ordering over a still-unavailable saved choice.
        self.files = None;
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
