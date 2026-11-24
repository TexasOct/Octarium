//! Background archive management for the authenticated daemon registry.
use octarium_api::snapshots::RegistryVersion;
use octarium_domain::workspace::WorkspaceDefinition;
use octarium_wire::{
    catalog::WireRegistryVersion,
    ids::{WireServiceId, WireWorkspaceKey},
    registry::*,
};

use super::*;

#[derive(Clone, Default, PartialEq)]
pub(crate) struct ArchiveView {
    pub(crate) scope: Option<(u64, ServiceId)>,
    pub(crate) version: Option<RegistryVersion>,
    pub(crate) rows: Vec<WorkspaceDefinition>,
    pub(crate) error: Option<String>,
    pub(crate) deselected: Option<WorkspaceKey>,
}

pub(super) struct Action {
    request: u64,
    service: ServiceId,
    change: Option<(WorkspaceKey, RegistryVersion, bool)>,
}

impl Connection {
    pub(crate) fn install_presentation_store(
        &self,
        store: octarium_store::persistence::client_store::ClientStore,
    ) {
        let _ = self.presentation.set(store);
    }

    pub(crate) fn workspace_archive(
        &self,
        request: u64,
        service: ServiceId,
        change: Option<(WorkspaceKey, RegistryVersion, bool)>,
    ) -> Result<(), String> {
        self.panes
            .try_send(PaneIntent::WorkspaceArchive(Action {
                request,
                service,
                change,
            }))
            .map_err(|_| "Unable to queue workspace archive operation".into())
    }
}

impl Worker {
    pub(super) fn workspace_archive(&mut self, action: Action) {
        let Action {
            request,
            service,
            change,
        } = action;
        if !self.current_registry(request, &service) {
            return;
        }
        self.model.archive.scope = Some((request, service.clone()));
        self.model.archive.error = None;
        if let Some((key, version, archived)) = change
            && let Err(error) = self.change_workspace_archive(&service, &key, version, archived)
        {
            self.model.error = Some(error.clone());
            self.model.archive.error = Some(error);
        }
        // The mutation is never replayed. Re-read both lists, including when
        // opening the manager after an ambiguous result or a stale revision.
        let registry = match self.daemons.control_for_service(&self.backend, &service) {
            Ok(control) => {
                let mut result = control.registry_snapshot_at(&service);
                for _ in 0..4 {
                    if !matches!(&result, Err(crate::ipc::RemoteError::Operation(error)) if error.code == octarium_api::ErrorCode::Busy)
                        || !self.current_registry(request, &service)
                        || self.stop.load(Ordering::Acquire)
                    {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(15));
                    result = control.registry_snapshot_at(&service);
                }
                result.map_err(detail)
            }
            Err(error) => Err(error.into()),
        };
        if !self.current_registry(request, &service) || self.stop.load(Ordering::Acquire) {
            return;
        }
        match registry {
            Ok(registry) => {
                self.daemons
                    .update_registry_for(&service.backend, &registry);
                if self.model.registry_service.as_ref() == Some(&service) {
                    self.model.registry(&service.backend, &registry);
                    if self.model.selected.is_none() {
                        self.model.status = if self.model.workspaces.is_empty() {
                            Status::NoWorkspaces
                        } else {
                            Status::SelectWorkspace
                        };
                    }
                }
            }
            Err(error) if self.model.archive.error.is_none() => {
                let error = format!(
                    "Unable to refresh the workspace list; reopen Archives to retry: {error}"
                );
                self.model.error = Some(error.clone());
                self.model.archive.error = Some(error);
            }
            Err(_) => {}
        }
        match self.read_workspace_archives(&service) {
            Ok((version, rows)) => {
                self.model.archive.version = Some(version);
                self.model.archive.rows = rows;
            }
            Err(error) => {
                self.model.archive.version = None;
                self.model.archive.rows.clear();
                self.model.archive.error = Some(error);
            }
        }
    }

    fn read_workspace_archives(
        &self,
        service: &ServiceId,
    ) -> Result<(RegistryVersion, Vec<WorkspaceDefinition>), String> {
        let control = self.daemons.control_for_service(&self.backend, service)?;
        if control.daemon_service_id().map_err(detail)? != *service {
            return Err("Daemon service changed".into());
        }
        let client = control.control_client().map_err(detail)?;
        let response: WireWorkspaceArchives = client
            .call(
                OPERATION_WORKSPACE_ARCHIVES,
                serde_json::json!({"schema": octarium_wire::WIRE_SCHEMA_VERSION}),
            )
            .map_err(detail)?;
        if !octarium_wire::schema_is_supported(response.schema) {
            return Err("Unsupported workspace archives response".into());
        }
        let rows = response
            .workspaces
            .iter()
            .map(|row| row.to_api())
            .collect::<Result<Vec<_>, _>>()
            .map_err(detail)?;
        Ok((
            RegistryVersion {
                generation: response.version.generation,
                revision: response.version.revision,
            },
            rows,
        ))
    }

    fn change_workspace_archive(
        &mut self,
        service: &ServiceId,
        key: &WorkspaceKey,
        version: RegistryVersion,
        archived: bool,
    ) -> Result<(), String> {
        let control = self.daemons.control_for_service(&self.backend, service)?;
        if control.daemon_service_id().map_err(detail)? != *service {
            return Err("Daemon service changed".into());
        }
        let arguments = serde_json::to_value(WireSetWorkspaceArchived {
            schema: octarium_wire::WIRE_SCHEMA_VERSION,
            service: WireServiceId::from(service),
            workspace: WireWorkspaceKey::from(key),
            version: WireRegistryVersion {
                generation: version.generation,
                revision: version.revision,
            },
            archived,
        })
        .map_err(detail)?;
        let archive_guard = if archived {
            let editor = self
                .editors
                .lock()
                .map_err(|_| "Editor registry unavailable")?
                .get(key)
                .cloned();
            editor.map(|editor| editor.prepare_archive()).transpose()?
        } else {
            None
        };
        let lane = archived
            .then(|| {
                self.workspace_lanes
                    .get(key)
                    .and_then(std::sync::Weak::upgrade)
                    .filter(|lane| {
                        lane.invalidation().is_none()
                            && lane
                                .daemon_service_id()
                                .as_ref()
                                .is_ok_and(|id| id == service)
                    })
            })
            .flatten();
        if let Some(workspace) = lane {
            workspace
                .archive_client()
                .call::<()>(OPERATION_SET_WORKSPACE_ARCHIVED, arguments)
                .map_err(detail)?;
        } else {
            control
                .control_client()
                .map_err(detail)?
                .call::<()>(OPERATION_SET_WORKSPACE_ARCHIVED, arguments)
                .map_err(detail)?;
        }
        if let Some(guard) = archive_guard {
            guard.commit();
        }
        if archived {
            self.workspace_lanes.remove(key);
            self.retire_close_workspace(key);
        }
        if archived && self.model.selected.as_ref() == Some(key) {
            self.withdraw_files();
            self.session.withdraw();
            self.withdraw_sessions();
            self.retire_sessions();
            self.snapshots.clear();
            if let Ok(mut terminals) = self.terminals.lock() {
                terminals.current.remove(key);
            }
            self.model.archive.deselected = Some(key.clone());
            self.model.selected = None;
            self.model.service = None;
            self.model.sessions.clear();
            self.model.session_tabs.clear();
            self.model.sessions_reset = true;
            self.model.git = Default::default();
            self.model.files = Default::default();
            self.model.status = Status::SelectWorkspace;
        }
        // The daemon has already confirmed the change. Fence outstanding layout captures
        // independently of whether this workspace happened to be selected in a window.
        if let Some(store) = self.presentation.get() {
            use octarium_store::persistence::client_store::{Patch, Selector};
            let epoch = store.read(&Selector::layout(key.clone())).value.epoch;
            let patch = if archived {
                Patch::ClearWorkspaceReferences {
                    workspace: key.clone(),
                    epoch,
                }
            } else {
                Patch::EnableWorkspaceLayout {
                    workspace: key.clone(),
                    epoch,
                }
            };
            store.submit(patch).map_err(|e| {
                format!("Registry change completed; local layout update failed: {e}")
            })?;
        }
        self.model.error = None;
        Ok(())
    }
}

fn detail(error: impl std::fmt::Display) -> String {
    error.to_string()
}
