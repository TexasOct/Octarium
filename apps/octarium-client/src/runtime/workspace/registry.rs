//! Registry reads and request-fenced project settings discovery.
use octarium_api::snapshots::ProjectAgentSettings;
#[cfg(test)]
use octarium_api::workspace::drafts::WorkspaceProvisioningId;
use octarium_sync::PoisonExt;

use crate::runtime::*;

/// The result retains the exact connection and discovery key it was read for;
/// a same-backend reconnect or a newer project/agent choice cannot adopt it.
#[derive(Clone)]
pub(crate) struct DraftSettingsReceipt {
    pub(crate) backend: BackendId,
    pub(crate) service: ServiceId,
    pub(crate) request: u64,
    pub(crate) project: std::path::PathBuf,
    pub(crate) agent: Option<String>,
    pub(crate) result: Result<ProjectAgentSettings, String>,
}

pub(crate) type DraftSettingsResult = Arc<Mutex<Option<DraftSettingsReceipt>>>;
pub(crate) type CreateWorkspaceResult =
    Arc<Mutex<Option<Result<(WorkspaceKey, octarium_domain::workspace::ProjectId), String>>>>;

#[cfg(test)]
#[derive(Default)]
pub(in crate::runtime) struct Refreshes(Arc<Mutex<HashSet<RefreshKey>>>);

#[cfg(test)]
#[derive(Clone, Eq, Hash, PartialEq)]
struct RefreshKey {
    request: u64,
    service: ServiceId,
    // A different settled mutation may require a newer view, even on the
    // same connection. Do not merge it into an older read already in flight.
    operation: WorkspaceProvisioningId,
}

#[cfg(test)]
pub(in crate::runtime) struct Refresh {
    active: Arc<Mutex<HashSet<RefreshKey>>>,
    key: RefreshKey,
}

#[cfg(test)]
impl Refreshes {
    fn admit(&self, key: RefreshKey) -> Option<Refresh> {
        self.0
            .lock_or_recover()
            .insert(key.clone())
            .then(|| Refresh {
                active: self.0.clone(),
                key,
            })
    }
}

#[cfg(test)]
impl Drop for Refresh {
    fn drop(&mut self) {
        self.active.lock_or_recover().remove(&self.key);
    }
}

pub(in crate::runtime) enum Queued {
    DraftWorktree(super::worktree::Queued),
    DraftSettings {
        backend: BackendId,
        service: ServiceId,
        request: u64,
        project: std::path::PathBuf,
        agent: Option<String>,
        result: DraftSettingsResult,
    },
    #[cfg(test)]
    Refresh(Refresh),
    CreateWorkspace {
        request: u64,
        service: ServiceId,
        project: octarium_domain::workspace::ProjectId,
        title: String,
        worktree_base: Option<String>,
        result: CreateWorkspaceResult,
    },
}

impl Queued {
    pub(in crate::runtime) fn dispatch(self, worker: &mut Worker) {
        match self {
            Self::DraftWorktree(job) => job.dispatch(worker),
            Self::DraftSettings {
                backend,
                service,
                request,
                project,
                agent,
                result,
            } => worker.read_draft_settings(backend, service, request, project, agent, result),
            Self::CreateWorkspace {
                request,
                service,
                project,
                title,
                worktree_base,
                result,
            } => {
                let created =
                    worker.create_workspace(request, &service, project, &title, worktree_base);
                *result.lock_or_recover() = Some(created);
            }
            #[cfg(test)]
            Self::Refresh(refresh) => {
                worker.refresh_registry(refresh.key.request, &refresh.key.service);
                // Keep admission through the read and publication. Dropping
                // also releases it on shutdown, rejection or a full mailbox.
            }
        }
    }

    pub(in crate::runtime) fn refuse(self) {
        if let Self::CreateWorkspace { result, .. } = &self {
            *result.lock_or_recover() = Some(Err(
                "The connection closed before the workspace was created".into(),
            ));
        }
        if let Self::DraftSettings {
            backend,
            service,
            request,
            project,
            agent,
            result,
        } = self
        {
            *result.lock_or_recover() = Some(DraftSettingsReceipt {
                backend,
                service,
                request,
                project,
                agent,
                result: Err("The connection closed before draft settings were read".into()),
            });
        }
    }
}

impl Connection {
    pub(crate) fn create_workspace(
        &self,
        request: u64,
        service: ServiceId,
        project: octarium_domain::workspace::ProjectId,
        title: String,
        worktree_base: Option<String>,
    ) -> Result<CreateWorkspaceResult, String> {
        let result = Arc::new(Mutex::new(None));
        self.panes
            .try_send(PaneIntent::Registry(Queued::CreateWorkspace {
                request,
                service,
                project,
                title,
                worktree_base,
                result: result.clone(),
            }))
            .map_err(|_| "Workspace creation mailbox busy or unavailable".to_string())?;
        Ok(result)
    }

    /// Session-free project/agent discovery; the worker fences the exact
    /// registry/service/project before reading backend settings.
    pub(crate) fn discover_draft_settings(
        &self,
        backend: BackendId,
        service: ServiceId,
        request: u64,
        project: std::path::PathBuf,
        agent: Option<String>,
    ) -> Result<DraftSettingsResult, String> {
        let result = Arc::new(Mutex::new(None));
        self.panes
            .try_send(PaneIntent::Registry(Queued::DraftSettings {
                backend,
                service,
                request,
                project,
                agent,
                result: result.clone(),
            }))
            .map_err(|_| "Draft settings request mailbox busy or unavailable".to_string())?;
        Ok(result)
    }

    /// Request a read-only registry refresh after a settled first send.
    #[cfg(test)]
    pub(crate) fn refresh_draft_registry(
        &self,
        request: u64,
        service: ServiceId,
        operation: WorkspaceProvisioningId,
    ) {
        if !self.stop.load(Ordering::Acquire)
            && self.request.load(Ordering::Acquire) == request
            && let Some(refresh) = self.registry_refreshes.admit(RefreshKey {
                request,
                service,
                operation,
            })
        {
            let _ = self
                .panes
                .try_send(PaneIntent::Registry(Queued::Refresh(refresh)));
        }
    }
}

impl Worker {
    pub(in crate::runtime) fn current_registry(&self, request: u64, service: &ServiceId) -> bool {
        self.request.load(Ordering::Acquire) == request
            && (self.model.matches_registry(request, service)
                || (self.model.connected && self.daemons.has_connected_service(service)))
    }

    pub(in crate::runtime) fn refresh_registry(&mut self, request: u64, service: &ServiceId) {
        if !self.stop.load(Ordering::Acquire)
            && self.current_registry(request, service)
            && let Ok(control) = self.daemons.control_for_service(&self.backend, service)
            && let Ok(registry) = control.registry_snapshot_at(service)
            && !self.stop.load(Ordering::Acquire)
            && self.current_registry(request, service)
            && !self.model.registry_version.as_ref().is_some_and(|current| {
                self.model.registry_service.as_ref() == Some(service)
                    && registry.version.as_ref().is_some_and(|incoming| {
                        current.generation == incoming.generation
                            && current.revision > incoming.revision
                    })
            })
        {
            self.daemons
                .update_registry_for(&service.backend, &registry);
            if self.model.registry_service.as_ref() == Some(service) {
                self.model.registry(&service.backend, &registry);
                if self.model.status == Status::NoWorkspaces && !self.model.workspaces.is_empty() {
                    self.model.status = Status::SelectWorkspace;
                }
            }
        }
    }

    fn create_workspace(
        &mut self,
        request: u64,
        service: &ServiceId,
        project: octarium_domain::workspace::ProjectId,
        title: &str,
        worktree_base: Option<String>,
    ) -> Result<(WorkspaceKey, octarium_domain::workspace::ProjectId), String> {
        use octarium_domain::workspace::{WorkspaceDefinition, WorkspaceId};

        if self.stop.load(Ordering::Acquire) || !self.current_registry(request, service) {
            return Err("The project registry changed before workspace creation".into());
        }
        let projects = self
            .daemons
            .projects_for_backend(&service.backend, &self.model.projects);
        if !projects.iter().any(|row| row.id == project) {
            return Err("The project registry changed before workspace creation".into());
        }
        let workspaces = self
            .daemons
            .workspaces_for_backend(&service.backend, &self.model.workspaces);

        let used: HashSet<_> = workspaces
            .iter()
            .filter(|row| row.project_id == project)
            .map(|row| row.title.to_lowercase())
            .collect();
        let name = (1..=used.len() + 1)
            .map(|number| {
                if number == 1 {
                    title.to_owned()
                } else {
                    format!("{title} {number}")
                }
            })
            .find(|name| !used.contains(&name.to_lowercase()))
            .expect("one more candidate than occupied names");
        let definition = WorkspaceDefinition {
            id: WorkspaceId::new(),
            project_id: project.clone(),
            checkout: None,
            name,
            session_ids: Vec::new(),
        };
        let control = self.daemons.control_for_service(&self.backend, service)?;
        let isolated = worktree_base.is_some();
        let key = match control.register_workspace_at(service, &definition, worktree_base) {
            Ok(key) => key,
            Err(error) => {
                // A missing receipt is not proof that the daemon did not commit.
                // Reconcile this exact identity on the captured lane; never replay
                // the mutation to find out whether it succeeded.
                let committed =
                    control
                        .registry_snapshot_at(service)
                        .ok()
                        .is_some_and(|registry| {
                            registry.workspaces.iter().any(|row| {
                                row.id == definition.id
                                    && row.project_id == project
                                    && row.checkout.is_some() == isolated
                            })
                        });
                if !committed {
                    return Err(error.to_string());
                }
                WorkspaceKey {
                    backend: service.backend.clone(),
                    workspace: definition.id,
                }
            }
        };
        self.refresh_registry(request, service);
        Ok((key, project))
    }

    fn read_draft_settings(
        &mut self,
        backend: BackendId,
        service: ServiceId,
        request: u64,
        project: std::path::PathBuf,
        agent: Option<String>,
        result: DraftSettingsResult,
    ) {
        let current = self.current_registry(request, &service)
            && self
                .daemons
                .projects_for_backend(&backend, &self.model.projects)
                .iter()
                .any(|row| row.id.as_path() == project);
        let outcome = if current {
            (|| {
                let control = self
                    .daemons
                    .control_for_service(&self.backend, &service)
                    .map_err(str::to_owned)?;
                control
                    .project_settings_snapshot(&project, agent.clone())
                    .map_err(|error| error.to_string())
            })()
        } else {
            Err("The selected project belongs to a stale connection".to_string())
        };
        if let Ok(mut slot) = result.lock() {
            *slot = Some(DraftSettingsReceipt {
                backend,
                service,
                request,
                project,
                agent,
                result: outcome,
            });
        }
    }
}
