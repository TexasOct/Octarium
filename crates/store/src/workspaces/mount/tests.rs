use std::path::Path;

use octarium_domain::workspace::{
    IdentityError, RestorePathError, RestoredPathStatus, WorkspaceFileId,
};

use super::*;

#[derive(Clone, Debug)]
struct Resolver {
    id: WorkspaceId,
    root: PathBuf,
}

impl WorkspaceRestoreResolver for Resolver {
    fn workspace_root(&self) -> &Path {
        &self.root
    }

    fn workspace_identity(&self) -> Result<WorkspaceId, IdentityError> {
        Ok(self.id.clone())
    }

    fn canonical_file_identity(
        &self,
        path: &WorkspaceFileId,
    ) -> Result<WorkspaceFileId, RestorePathError> {
        Ok(path.clone())
    }

    fn restored_path_status(
        &self,
        _: &WorkspaceFileId,
    ) -> Result<RestoredPathStatus, RestorePathError> {
        Ok(RestoredPathStatus::Missing)
    }
}

#[test]
fn prepare_requires_matching_snapshot_and_carries_scoped_resolver() {
    let root = tempfile::tempdir().unwrap();
    let resolver = Resolver {
        id: WorkspaceId::parse("workset").unwrap(),
        root: root.path().canonicalize().unwrap(),
    };
    let mut snapshot = WorkspaceSnapshot::empty(&resolver).unwrap();
    let mount = WorkspaceMount::prepare(resolver.clone(), Some(&snapshot), |_| true).unwrap();
    assert_eq!(mount.workspace_id, resolver.id);
    assert_eq!(mount.canonical_root, resolver.root);
    assert_eq!(mount.resolver.workspace_root(), resolver.root);
    assert!(mount.tabs.is_empty());

    snapshot.workspace_id = WorkspaceId::parse("other").unwrap();
    assert!(matches!(
        WorkspaceMount::prepare(resolver, Some(&snapshot), |_| true),
        Err(WorkspaceRestoreError::WorkspaceIdentityMismatch)
    ));
}
