//! Directory outcomes supplied by the desktop adapter.
use std::path::PathBuf;
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorkspaceError {
    Denied,
    Missing,
    Unreadable(String),
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorkspaceNode {
    pub name: String,
    pub relative_path: PathBuf,
    pub is_directory: bool,
    pub is_symlink: bool,
    pub size: Option<u64>,
    pub modified: Option<u64>,
}

#[derive(Clone)]
pub struct WorkspaceService {
    workspace: minipi_domain::workspace::WorkspaceId,
    list: std::sync::Arc<DirectoryList>,
}
type DirectoryList =
    dyn Fn(&std::path::Path) -> Result<Vec<WorkspaceNode>, WorkspaceError> + Send + Sync;
impl WorkspaceService {
    pub fn new(
        workspace: minipi_domain::workspace::WorkspaceId,
        list: impl Fn(&std::path::Path) -> Result<Vec<WorkspaceNode>, WorkspaceError>
        + Send
        + Sync
        + 'static,
    ) -> Self {
        Self {
            workspace,
            list: std::sync::Arc::new(list),
        }
    }
    pub fn workspace_id(
        &self,
    ) -> Result<minipi_domain::workspace::WorkspaceId, minipi_domain::workspace::IdentityError>
    {
        Ok(self.workspace.clone())
    }
    pub fn list_dir(&self, path: &std::path::Path) -> Result<Vec<WorkspaceNode>, WorkspaceError> {
        (self.list)(path)
    }
}
