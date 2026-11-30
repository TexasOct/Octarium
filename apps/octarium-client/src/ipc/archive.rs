//! Typed archive requests shared by the registry and active workspace lanes.
use super::remote::RemoteClient;
use octarium_api::{ServiceId, WorkspaceKey, snapshots::RegistryVersion};
use octarium_domain::workspace::WorkspaceDefinition;
use octarium_wire::{
    catalog::WireRegistryVersion,
    ids::{WireServiceId, WireWorkspaceKey},
    registry::*,
};

impl RemoteClient {
    pub(crate) fn workspace_archives(
        &self,
    ) -> Result<(RegistryVersion, Vec<WorkspaceDefinition>), String> {
        let response: WireWorkspaceArchives = self
            .call(
                OPERATION_WORKSPACE_ARCHIVES,
                serde_json::json!({"schema": octarium_wire::WIRE_SCHEMA_VERSION}),
            )
            .map_err(|error| error.to_string())?;
        if !octarium_wire::schema_is_supported(response.schema) {
            return Err("Unsupported workspace archives response".into());
        }
        let rows = response
            .workspaces
            .iter()
            .map(|row| row.to_api())
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| error.to_string())?;
        Ok((
            RegistryVersion {
                generation: response.version.generation,
                revision: response.version.revision,
            },
            rows,
        ))
    }

    pub(crate) fn remove_project(
        &self,
        service: &ServiceId,
        project: &octarium_domain::workspace::ProjectId,
        version: RegistryVersion,
    ) -> Result<(), String> {
        let path = octarium_wire::ids::WirePath::from_path(project.as_path())
            .map_err(|error| error.to_string())?;
        let arguments = serde_json::to_value(WireRemoveProject {
            schema: octarium_wire::WIRE_SCHEMA_VERSION,
            service: WireServiceId::from(service),
            project: path,
            version: WireRegistryVersion {
                generation: version.generation,
                revision: version.revision,
            },
        })
        .map_err(|error| error.to_string())?;
        self.call(OPERATION_REMOVE_PROJECT, arguments)
            .map_err(|error| error.to_string())
    }

    pub(crate) fn set_workspace_archived(
        &self,
        service: &ServiceId,
        key: &WorkspaceKey,
        version: RegistryVersion,
        archived: bool,
    ) -> Result<(), String> {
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
        .map_err(|error| error.to_string())?;
        self.call(OPERATION_SET_WORKSPACE_ARCHIVED, arguments)
            .map_err(|error| error.to_string())
    }
}
