//! Filesystem alias and dock restore integration fixtures.

use crate::domain::workspace::{
    RestorePathError, WorkspaceFileId, WorkspacePanelPayload, WorkspaceTabKey,
};
use crate::files::WorkspaceService;
use crate::workspaces::dock::{
    RestoredTabDescriptor, TAB_PANEL_NAME, WorkspaceRestoreError, WorkspaceSnapshot,
    WorkspaceSnapshotAdapter, empty_dock_state, encode_panel_snapshot,
};
use crate::workspaces::registry::{OpenTabRegistry, OpenTabRegistryError, OpenTabResult};
use std::fs;
use tempfile::tempdir;

#[cfg(unix)]
#[test]
fn live_registry_and_restore_share_alias_identity() {
    use std::os::unix::fs::symlink;

    use crate::workspaces::dock::{PanelSnapshot, PanelSnapshotInfo};

    let directory = tempdir().unwrap();
    fs::create_dir(directory.path().join("actual")).unwrap();
    symlink(
        directory.path().join("actual"),
        directory.path().join("alias"),
    )
    .unwrap();
    let service = WorkspaceService::new(directory.path()).unwrap();
    let alias = WorkspaceFileId::new("alias/future.rs").unwrap();
    let actual = WorkspaceFileId::new("actual/future.rs").unwrap();
    let mut snapshot = WorkspaceSnapshot::empty(&service).unwrap();
    snapshot.dock.center.children = vec![PanelSnapshot {
        panel_name: TAB_PANEL_NAME.into(),
        children: vec![encode_panel_snapshot(&WorkspacePanelPayload::File(
            alias.clone(),
        ))],
        info: PanelSnapshotInfo::Tabs { active_index: 0 },
    }];
    snapshot.dock.center.info = PanelSnapshotInfo::Stack {
        sizes: vec![400.0],
        axis: 0,
    };
    let restored =
        WorkspaceSnapshotAdapter::validate_for_restore(&snapshot, &service, |_| true).unwrap();
    let RestoredTabDescriptor::Unavailable(descriptor) = &restored.tabs()[0] else {
        panic!("missing file should remain an unavailable tab");
    };
    let mut registry = OpenTabRegistry::new(&service);
    assert!(matches!(
        registry.open_or_focus(WorkspaceTabKey::file(alias.clone()), |_| 41),
        Ok(OpenTabResult::Opened(41))
    ));
    assert!(matches!(
        registry.open_or_focus(descriptor.tab_key.clone().unwrap(), |_| 99),
        Ok(OpenTabResult::FocusExisting(41))
    ));
    assert_eq!(
        registry
            .lookup(&WorkspaceTabKey::file(actual.clone()))
            .unwrap(),
        Some(&41)
    );

    snapshot.dock.center.children[0]
        .children
        .push(encode_panel_snapshot(&WorkspacePanelPayload::File(actual)));
    assert!(matches!(
        WorkspaceSnapshotAdapter::validate_for_restore(&snapshot, &service, |_| true),
        Err(WorkspaceRestoreError::DuplicateLogicalTab(_))
    ));
}

#[cfg(unix)]
#[test]
fn escaping_symlink_is_denied_by_registry_and_restore() {
    use std::os::unix::fs::symlink;

    use crate::workspaces::dock::{PanelSnapshot, PanelSnapshotInfo};

    let directory = tempdir().unwrap();
    let outside = tempdir().unwrap();
    symlink(outside.path(), directory.path().join("escape")).unwrap();
    let service = WorkspaceService::new(directory.path()).unwrap();
    let path = WorkspaceFileId::new("escape/missing.rs").unwrap();
    let mut registry = OpenTabRegistry::new(&service);
    assert!(matches!(
        registry.open_or_focus(WorkspaceTabKey::file(path.clone()), |_| 41),
        Err(OpenTabRegistryError::InvalidFile(RestorePathError::Denied))
    ));

    let mut snapshot = WorkspaceSnapshot::empty(&service).unwrap();
    snapshot.dock.center.children = vec![PanelSnapshot {
        panel_name: TAB_PANEL_NAME.into(),
        children: vec![encode_panel_snapshot(&WorkspacePanelPayload::File(
            path.clone(),
        ))],
        info: PanelSnapshotInfo::Tabs { active_index: 0 },
    }];
    snapshot.dock.center.info = PanelSnapshotInfo::Stack {
        sizes: vec![400.0],
        axis: 0,
    };
    assert_eq!(
        WorkspaceSnapshotAdapter::validate_for_restore(&snapshot, &service, |_| true),
        Err(WorkspaceRestoreError::PathEscapesWorkspace(path.clone()))
    );
    snapshot.dock = empty_dock_state();
    snapshot.expanded_paths.push(path.clone());
    assert_eq!(
        WorkspaceSnapshotAdapter::validate_for_restore(&snapshot, &service, |_| true),
        Err(WorkspaceRestoreError::InvalidExpandedPath(path))
    );
}
