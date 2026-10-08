//! Builds a neutral mount on the background executor before UI entity creation.
use crate::files::WorkspaceService;
use crate::workspaces::dock::WorkspaceSnapshot;
use crate::workspaces::mount::WorkspaceMount;

pub(in crate::ui) fn prepare_workspace_mount(
    service: WorkspaceService,
    snapshot: Option<&WorkspaceSnapshot>,
) -> Result<WorkspaceMount<WorkspaceService>, String> {
    WorkspaceMount::prepare(service, snapshot, |_| true).map_err(|error| error.to_string())
}
