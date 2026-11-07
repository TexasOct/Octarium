use octarium_api::{
    BackendId, WorkspaceKey,
    git::{GitChange, GitMutation, GitPath},
};
use octarium_domain::workspace::WorkspaceId;
use octarium_ui_files::git::GitService as _;

use super::LocalGit;

#[test]
fn real_native_jobs_keep_scope_original_write_and_followup_observation() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let init = std::process::Command::new("git")
        .current_dir(&root)
        .args(["init", "-b", "main"])
        .output()
        .unwrap();
    assert!(init.status.success());
    std::fs::write(root.join("new"), "original\n").unwrap();
    let key = WorkspaceKey {
        backend: BackendId::parse("native-git").unwrap(),
        workspace: WorkspaceId::new(),
    };
    let service = LocalGit::new(key.clone(), root.clone());
    let first = service.prepare(None).run().observation.unwrap();
    assert_eq!(first.workspace, key);
    assert_eq!(first.repository.workspace_root, root);
    let result = service
        .prepare(Some(GitMutation::Stage {
            paths: vec![GitPath::new(b"new".to_vec()).unwrap()],
        }))
        .run();
    let receipt = result.mutation.unwrap().unwrap();
    let read = result.observation.unwrap();
    assert_eq!(receipt.service, first.service);
    assert_eq!(read.service, first.service);
    assert!(read.revision > receipt.revision);
    assert_eq!(read.value.status.paths[0].index, GitChange::Added);
    let cancelled = service.prepare(None);
    let cancel = cancelled.cancellation();
    cancel();
    assert_eq!(
        cancelled.run().observation.unwrap_err().code,
        octarium_api::ErrorCode::Cancelled
    );
    let after = service.prepare(None).run().observation.unwrap();
    assert_eq!(after.service, first.service);
    assert_eq!(std::fs::read(root.join("new")).unwrap(), b"original\n");
}
