use octarium_api::{
    git::*,
    identity::{BackendId, ServiceId, WorkspaceKey},
};
use octarium_domain::workspace::WorkspaceId;

use super::model;
mod context;
mod controls;
mod outcomes;
mod presentation;

fn snapshot() -> GitObservation<GitSnapshot> {
    let backend = BackendId::parse("git-ui-tests").unwrap();
    GitObservation {
        service: ServiceId {
            backend: backend.clone(),
            epoch: 1,
        },
        workspace: WorkspaceKey {
            backend,
            workspace: WorkspaceId::new(),
        },
        repository: GitRepository {
            common_directory: "/repo/.git".into(),
            git_directory: "/repo/.git".into(),
            worktree_root: "/repo".into(),
            workspace_root: "/repo".into(),
        },
        revision: 1,
        observed_at: std::time::SystemTime::now(),
        value: GitSnapshot::default(),
    }
}
fn entry(name: &[u8], index: GitChange, worktree: GitChange) -> GitPathStatus {
    GitPathStatus {
        path: GitPath::new(name.to_vec()).unwrap(),
        original_path: None,
        index,
        worktree,
        conflicted: false,
        submodule: None,
    }
}
#[test]
fn overlap_retains_two_layers_but_unique_file_count_and_parent_aggregation() {
    let mut observation = snapshot();
    observation.value.status.paths = vec![
        entry(b"src/file.rs", GitChange::Added, GitChange::Modified),
        entry(b"src/gone.rs", GitChange::Unchanged, GitChange::Deleted),
    ];
    let rows = model::rows(&observation);
    assert_eq!(rows.len(), 3);
    assert!(
        rows.iter()
            .any(|row| row.staged && row.change == GitChange::Added)
    );
    assert!(
        rows.iter()
            .any(|row| !row.staged && row.change == GitChange::Modified)
    );
    assert!(
        rows.iter()
            .find(|row| row.change == GitChange::Deleted)
            .unwrap()
            .file
            .is_none()
    );
    let decorations = model::decorations(&observation);
    assert_eq!(
        decorations
            .get(&octarium_domain::workspace::WorkspaceFileId::new("src").unwrap())
            .unwrap()
            .marker
            .as_ref(),
        "2"
    );
}
#[test]
fn filename_tones_follow_git_dimensions_and_conflicts_without_changing_markers() {
    use model::{GitTone, tone};
    assert_eq!(tone(GitChange::Added, false), Some(GitTone::Added));
    assert_eq!(tone(GitChange::Untracked, false), Some(GitTone::Added));
    for change in [
        GitChange::Modified,
        GitChange::Renamed,
        GitChange::TypeChanged,
    ] {
        assert_eq!(tone(change, false), Some(GitTone::Modified));
    }
    assert_eq!(tone(GitChange::Deleted, false), Some(GitTone::Deleted));
    assert_eq!(tone(GitChange::Added, true), Some(GitTone::Deleted));
    let mut observation = snapshot();
    observation.value.status.paths = vec![entry(b"file", GitChange::Added, GitChange::Modified)];
    let decorations = model::decorations(&observation);
    let file = octarium_domain::workspace::WorkspaceFileId::new("file").unwrap();
    assert_eq!(decorations[&file].tone, Some(GitTone::Modified));
    assert_eq!(decorations[&file].marker.as_ref(), "AM");
}

#[test]
fn directory_tones_follow_unique_descendant_majorities_at_every_depth() {
    use model::GitTone;
    use octarium_domain::workspace::WorkspaceFileId;

    let mut observation = snapshot();
    observation.value.status.paths = vec![
        entry(b"src/deep/one.rs", GitChange::Added, GitChange::Modified),
        entry(
            b"src/deep/two.rs",
            GitChange::Modified,
            GitChange::Unchanged,
        ),
        entry(
            b"src/deep/gone.rs",
            GitChange::Deleted,
            GitChange::Unchanged,
        ),
        entry(b"src/top-a.rs", GitChange::Added, GitChange::Unchanged),
        entry(b"src/top-b.rs", GitChange::Added, GitChange::Unchanged),
        entry(b"src/top-c.rs", GitChange::Unchanged, GitChange::Added),
    ];
    // Neither the two Git layers nor repeated paths count a file twice.
    observation
        .value
        .status
        .paths
        .push(observation.value.status.paths[0].clone());
    let decorations = model::decorations(&observation);
    for (path, count, tone) in [
        ("src", "6", GitTone::Added),
        ("src/deep", "3", GitTone::Modified),
    ] {
        let decoration = &decorations[&WorkspaceFileId::new(path).unwrap()];
        assert_eq!(decoration.marker.as_ref(), count);
        assert_eq!(decoration.tone, Some(tone), "{path}");
    }
    assert!(!decorations.contains_key(&WorkspaceFileId::new("clean").unwrap()));
    observation.value.status.paths.clear();
    assert!(model::decorations(&observation).is_empty());
}

#[test]
fn directory_tones_count_operations_separately_with_stable_severity_ties() {
    use model::GitTone;
    use octarium_domain::workspace::WorkspaceFileId;

    let mut observation = snapshot();
    let folder = WorkspaceFileId::new("src").unwrap();
    observation.value.status.paths = vec![
        entry(b"src/one", GitChange::Modified, GitChange::Unchanged),
        entry(b"src/two", GitChange::Modified, GitChange::Unchanged),
        entry(b"src/added", GitChange::Added, GitChange::Unchanged),
        entry(b"src/copied", GitChange::Copied, GitChange::Unchanged),
        entry(b"src/untracked", GitChange::Unchanged, GitChange::Untracked),
    ];
    // Three green operations do not outvote two files with the same operation.
    for _ in 0..2 {
        assert_eq!(
            model::decorations(&observation)[&folder].tone,
            Some(GitTone::Modified)
        );
        observation.value.status.paths.reverse();
    }
    observation.value.status.paths = vec![
        entry(b"src/added", GitChange::Added, GitChange::Unchanged),
        entry(b"src/modified", GitChange::Modified, GitChange::Unchanged),
        entry(b"src/deleted", GitChange::Deleted, GitChange::Unchanged),
    ];
    for expected in [GitTone::Deleted, GitTone::Modified, GitTone::Added] {
        assert_eq!(
            model::decorations(&observation)[&folder].tone,
            Some(expected)
        );
        observation.value.status.paths.pop();
    }
}

#[test]
fn directory_conflicts_use_file_counts_and_never_escape_workspace_scope() {
    use model::GitTone;
    use octarium_domain::workspace::WorkspaceFileId;

    let mut observation = snapshot();
    observation.repository.workspace_root = "/repo/sub".into();
    let mut conflict = entry(b"sub/src/conflict", GitChange::Added, GitChange::Modified);
    conflict.conflicted = true;
    observation.value.status.paths = vec![
        conflict.clone(),
        entry(b"sub/src/one", GitChange::Added, GitChange::Unchanged),
        entry(b"sub/src/two", GitChange::Added, GitChange::Unchanged),
        entry(
            b"outside/src/deleted",
            GitChange::Deleted,
            GitChange::Unchanged,
        ),
    ];
    let folder = WorkspaceFileId::new("src").unwrap();
    let decorations = model::decorations(&observation);
    assert_eq!(decorations[&folder].marker.as_ref(), "3");
    assert_eq!(decorations[&folder].tone, Some(GitTone::Added));
    assert!(!decorations.contains_key(&WorkspaceFileId::new("outside").unwrap()));
    conflict.path = GitPath::new(b"sub/src/other-conflict".to_vec()).unwrap();
    observation.value.status.paths.push(conflict);
    assert_eq!(
        model::decorations(&observation)[&folder].tone,
        Some(GitTone::Deleted)
    );
}

#[test]
fn cross_scope_rename_and_non_utf8_paths_never_fabricate_editor_authority() {
    let mut observation = snapshot();
    observation.repository.workspace_root = "/repo/sub".into();
    let mut rename = entry(b"sub/target", GitChange::Renamed, GitChange::Unchanged);
    rename.original_path = Some(GitPath::new(b"outside".to_vec()).unwrap());
    observation.value.status.paths = vec![
        rename,
        entry(b"sub/raw-\xff", GitChange::Unchanged, GitChange::Untracked),
    ];
    let rows = model::rows(&observation);
    assert!(!rows[0].mutable || !rows[1].mutable);
    assert!(rows.iter().all(|row| row.file.is_none()));
    assert!(
        rows.iter()
            .any(|row| row.path.as_bytes() == b"sub/raw-\xff")
    );
}
