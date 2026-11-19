//! Registry reads and request-fenced project settings discovery.
use octarium_api::snapshots::ProjectAgentSettings;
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

pub(in crate::runtime) enum Queued {
    DraftSettings {
        backend: BackendId,
        service: ServiceId,
        request: u64,
        project: std::path::PathBuf,
        agent: Option<String>,
        result: DraftSettingsResult,
    },
    Refresh {
        request: u64,
        service: ServiceId,
    },
}

impl Queued {
    pub(in crate::runtime) fn dispatch(self, worker: &mut Worker) {
        match self {
            Self::DraftSettings {
                backend,
                service,
                request,
                project,
                agent,
                result,
            } => worker.read_draft_settings(backend, service, request, project, agent, result),
            Self::Refresh { request, service } => worker.refresh_registry(request, &service),
        }
    }

    pub(in crate::runtime) fn refuse(self) {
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
    pub(crate) fn refresh_draft_registry(&self, request: u64, service: ServiceId) {
        if !self.stop.load(Ordering::Acquire) && self.request.load(Ordering::Acquire) == request {
            let _ = self
                .panes
                .try_send(PaneIntent::Registry(Queued::Refresh { request, service }));
        }
    }
}

impl Worker {
    pub(in crate::runtime) fn current_registry(&self, request: u64, service: &ServiceId) -> bool {
        self.request.load(Ordering::Acquire) == request
            && self.model.matches_registry(request, service)
    }

    pub(in crate::runtime) fn refresh_registry(&mut self, request: u64, service: &ServiceId) {
        if self.current_registry(request, service)
            && let Ok(control) = self.backend.control()
            && let Ok(registry) = control.registry_snapshot_at(service)
            && self.current_registry(request, service)
        {
            self.model.registry(&service.backend, &registry);
            if self.model.status == Status::NoWorkspaces && !self.model.workspaces.is_empty() {
                self.model.status = Status::SelectWorkspace;
            }
        }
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
                .model
                .projects
                .iter()
                .any(|row| row.id.as_path() == project);
        let outcome = if current {
            (|| {
                let control = self.backend.control().map_err(str::to_owned)?;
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
