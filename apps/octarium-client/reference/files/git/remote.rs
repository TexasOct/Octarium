//! Thin UI jobs; Git processes and repository authority stay in the daemon.
use std::sync::Arc;

use octarium_api::{BackendError, ErrorCode, git::*};
use octarium_ui_files::git::{GitCancel, GitCompletion, GitJob, GitReadJob, GitService};

use crate::{RemoteGit, RemoteGitOperation, RemoteGitResult};

pub(crate) struct DaemonGit(pub RemoteGit);
struct Job {
    service: RemoteGit,
    operation: RemoteGitOperation,
    cancel: crate::GitCancellation,
}
impl Job {
    fn new(service: &RemoteGit, operation: RemoteGitOperation) -> Self {
        Self {
            service: service.clone(),
            operation,
            cancel: Default::default(),
        }
    }
    fn cancellation(&self) -> GitCancel {
        let cancel = self.cancel.clone();
        Arc::new(move || cancel.cancel())
    }
    fn execute(self) -> Result<RemoteGitResult, BackendError> {
        self.service.execute(self.operation, &self.cancel)
    }
}
fn unexpected() -> BackendError {
    BackendError::new(ErrorCode::Rejected, "Unexpected daemon Git result")
}
impl GitService for DaemonGit {
    fn prepare(&self, mutation: Option<GitMutation>) -> Box<dyn GitJob> {
        Box::new(Job::new(
            &self.0,
            mutation.map_or(RemoteGitOperation::Observe, RemoteGitOperation::Mutate),
        ))
    }
    fn prepare_commit_files(
        &self,
        target: GitCommitTarget,
    ) -> Result<Box<dyn GitReadJob<GitCommitChanges>>, BackendError> {
        Ok(Box::new(Job::new(
            &self.0,
            RemoteGitOperation::CommitChanges(target),
        )))
    }
    fn prepare_commit_diff(
        &self,
        target: GitCommitTarget,
        file: GitCommitFile,
    ) -> Result<Box<dyn GitReadJob<GitCommitDiff>>, BackendError> {
        Ok(Box::new(Job::new(
            &self.0,
            RemoteGitOperation::CommitDiff(target, file),
        )))
    }
}
impl GitJob for Job {
    fn cancellation(&self) -> GitCancel {
        Job::cancellation(self)
    }
    fn run(self: Box<Self>) -> GitCompletion {
        match self.execute() {
            Ok(RemoteGitResult::Snapshot {
                mutation,
                observation,
            }) => GitCompletion {
                mutation,
                observation,
            },
            result => GitCompletion {
                mutation: None,
                observation: Err(result.err().unwrap_or_else(unexpected)),
            },
        }
    }
}
impl GitReadJob<GitCommitChanges> for Job {
    fn cancellation(&self) -> GitCancel {
        Job::cancellation(self)
    }
    fn run(self: Box<Self>) -> Result<GitObservation<GitCommitChanges>, BackendError> {
        match self.execute()? {
            RemoteGitResult::CommitChanges(observation) => Ok(observation),
            _ => Err(unexpected()),
        }
    }
}
impl GitReadJob<GitCommitDiff> for Job {
    fn cancellation(&self) -> GitCancel {
        Job::cancellation(self)
    }
    fn run(self: Box<Self>) -> Result<GitObservation<GitCommitDiff>, BackendError> {
        match self.execute()? {
            RemoteGitResult::CommitDiff(observation) => Ok(observation),
            _ => Err(unexpected()),
        }
    }
}
