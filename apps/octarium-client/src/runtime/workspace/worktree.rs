//! Read source branch facts and request daemon-owned worktree creation.
use std::path::PathBuf;

use octarium_api::{
    ServiceId, WorkspaceKey,
    git::{GitMutation, GitObservation, GitSnapshot},
};
use octarium_domain::workspace::ProjectId;

use super::registry;
use crate::{
    async_runtime,
    ipc::{ClientControl, GitCancellation, RemoteGitOperation, RemoteGitResult, RemoteWorkspace},
    runtime::{Connection, PaneIntent, Worker},
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Source {
    pub request: u64,
    pub service: ServiceId,
    pub project: ProjectId,
    pub workspace: WorkspaceKey,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Branch {
    pub name: String,
    pub oid: String,
    pub current: bool,
}

type BranchResult = Result<Vec<Branch>, String>;
pub(crate) type Receipt = std::sync::mpsc::Receiver<BranchResult>;

pub(in crate::runtime) struct Queued {
    source: Source,
    reply: std::sync::mpsc::SyncSender<BranchResult>,
}

impl Connection {
    pub(crate) fn draft_worktree(&self, source: Source) -> Result<Receipt, String> {
        let (reply, receipt) = std::sync::mpsc::sync_channel(1);
        self.panes
            .try_send(PaneIntent::Registry(registry::Queued::DraftWorktree(
                Queued { source, reply },
            )))
            .map_err(|_| "The connection is busy or unavailable".to_string())?;
        Ok(receipt)
    }
}

impl Queued {
    pub(in crate::runtime) fn dispatch(self, worker: &Worker) {
        let Self { source, reply } = self;
        let admitted = worker.current_registry(source.request, &source.service)
            && worker
                .daemons
                .workspaces_for_backend(&source.service.backend, &worker.model.workspaces)
                .iter()
                .any(|row| row.key == source.workspace && row.project_id == source.project);
        if !admitted {
            let _ = reply.try_send(Err("The source workspace changed".into()));
            return;
        }
        let control = match worker
            .daemons
            .control_for_service(&worker.backend, &source.service)
        {
            Ok(control) => control.clone(),
            Err(error) => {
                let _ = reply.try_send(Err(error.into()));
                return;
            }
        };
        let request = worker.request.clone();
        let stop = worker.stop.clone();
        async_runtime::spawn_blocking(move || {
            use std::sync::atomic::Ordering;
            let result = with_source(&control, &source, |workspace| {
                if request.load(Ordering::Acquire) != source.request || stop.load(Ordering::Acquire)
                {
                    return Err("The source workspace changed before the Git request".into());
                }
                Ok(branches(&observe(workspace)?.value))
            });
            let _ = reply.try_send(result);
        });
    }
}

fn with_source<T>(
    control: &ClientControl,
    source: &Source,
    run: impl FnOnce(&RemoteWorkspace) -> Result<T, String>,
) -> Result<T, String> {
    let workspace = async_runtime::block_on(control.open_workspace_key_at_async(
        source.workspace.clone(),
        &source.service,
        &source.project,
        tokio::time::sleep,
    ))
    .map_err(|error| error.to_string())?;
    let result = run(&workspace);
    let _ = workspace.shutdown();
    result
}

pub(super) fn create_managed(
    control: &ClientControl,
    source: &Source,
    base: String,
) -> std::result::Result<PathBuf, String> {
    with_source(control, source, |workspace| {
        let observation = observe(workspace)?;
        if observation.workspace != source.workspace
            || observation.service.backend != source.service.backend
        {
            return Err("The Git result belongs to a different workspace".into());
        }
        match workspace
            .git()
            .execute(
                RemoteGitOperation::Mutate(GitMutation::AddManagedWorktree { base }),
                &GitCancellation::default(),
            )
            .map_err(|error| error.to_string())?
        {
            RemoteGitResult::Snapshot {
                mutation: Some(Ok(receipt)),
                ..
            } if receipt.workspace == source.workspace
                && receipt.service == observation.service
                && receipt.repository == observation.repository =>
            {
                receipt
                    .created_worktree
                    .ok_or_else(|| "The daemon did not confirm the worktree path".into())
            }
            RemoteGitResult::Snapshot {
                mutation: Some(Err(error)),
                ..
            } => Err(error.to_string()),
            _ => Err("The daemon did not confirm worktree creation".into()),
        }
    })
}

fn observe(
    workspace: &RemoteWorkspace,
) -> std::result::Result<GitObservation<GitSnapshot>, String> {
    match workspace.git().execute(
        RemoteGitOperation::Observe { skip: 0, log: None },
        &GitCancellation::default(),
    ) {
        Ok(RemoteGitResult::Snapshot { observation, .. }) => observation.map_err(|e| e.to_string()),
        Ok(_) => Err("The Git service did not return a branch list".into()),
        Err(error) => Err(error.to_string()),
    }
}
fn branches(snapshot: &GitSnapshot) -> Vec<Branch> {
    snapshot
        .branches
        .iter()
        .filter_map(|branch| {
            let name = branch.reference.strip_prefix("refs/heads/")?;
            (!branch.remote && branch.symbolic_target.is_none()).then(|| Branch {
                name: name.into(),
                oid: branch.oid.clone(),
                current: branch.current,
            })
        })
        .collect()
}
