//! The Files feature's `GitService` over an acquired Git lane. Preparation and
//! cancellation are memory-only; `run` performs the blocking daemon calls on
//! the reader's executor. Each prepared job owns exactly one cancellation
//! token, as `RemoteGit::execute` requires.
use std::sync::Arc;

use octarium_api::{
    BackendError, ErrorCode,
    git::{
        GitCommitChanges, GitCommitDiff, GitCommitFile, GitCommitTarget, GitMutation,
        GitObservation,
    },
};
use octarium_ui_files::git::port::{GitCancel, GitCompletion, GitJob, GitReadJob, GitService};

use super::{GitCancellation, RemoteGit, RemoteGitOperation, RemoteGitResult};

impl GitService for RemoteGit {
    fn prepare(&self, mutation: Option<GitMutation>) -> Box<dyn GitJob> {
        Box::new(Job {
            remote: self.clone(),
            operation: mutation.map_or(RemoteGitOperation::Observe, RemoteGitOperation::Mutate),
            cancel: GitCancellation::default(),
        })
    }

    fn prepare_commit_files(
        &self,
        target: GitCommitTarget,
    ) -> Result<Box<dyn GitReadJob<GitCommitChanges>>, BackendError> {
        Ok(Box::new(Job {
            remote: self.clone(),
            operation: RemoteGitOperation::CommitChanges(target),
            cancel: GitCancellation::default(),
        }))
    }

    fn prepare_commit_diff(
        &self,
        target: GitCommitTarget,
        file: GitCommitFile,
    ) -> Result<Box<dyn GitReadJob<GitCommitDiff>>, BackendError> {
        Ok(Box::new(Job {
            remote: self.clone(),
            operation: RemoteGitOperation::CommitDiff(target, file),
            cancel: GitCancellation::default(),
        }))
    }
}

struct Job {
    remote: RemoteGit,
    operation: RemoteGitOperation,
    cancel: GitCancellation,
}
impl Job {
    fn cancel(&self) -> GitCancel {
        let cancel = self.cancel.clone();
        Arc::new(move || cancel.cancel())
    }
    fn execute(self) -> Result<RemoteGitResult, BackendError> {
        self.remote.execute(self.operation, &self.cancel)
    }
}

impl GitJob for Job {
    fn cancellation(&self) -> GitCancel {
        self.cancel()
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
            Ok(_) => GitCompletion {
                mutation: None,
                observation: Err(unexpected()),
            },
            Err(error) => GitCompletion {
                mutation: None,
                observation: Err(error),
            },
        }
    }
}

impl GitReadJob<GitCommitChanges> for Job {
    fn cancellation(&self) -> GitCancel {
        self.cancel()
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
        self.cancel()
    }
    fn run(self: Box<Self>) -> Result<GitObservation<GitCommitDiff>, BackendError> {
        match self.execute()? {
            RemoteGitResult::CommitDiff(observation) => Ok(observation),
            _ => Err(unexpected()),
        }
    }
}

fn unexpected() -> BackendError {
    BackendError::new(
        ErrorCode::InvalidInput,
        "Unexpected Git read result refused",
    )
}
