//! The Files feature's `GitService` over an acquired Git lane. Preparation and
//! cancellation are memory-only; `run` performs the blocking daemon calls on
//! the reader's executor. Each prepared job owns exactly one cancellation
//! token, as `RemoteGit::execute` requires.
use std::sync::Arc;

use octarium_api::{
    BackendError, ErrorCode,
    git::{
        GitCommitChanges, GitCommitDiff, GitCommitFile, GitCommitTarget, GitInitRequest,
        GitMutation, GitObservation, GitProbe,
    },
};
use octarium_ui_files::git::port::{
    GitCancel, GitCompletion, GitJob, GitProbeJob, GitReadJob, GitService,
};

use super::{GitCancellation, RemoteGit, RemoteGitOperation, RemoteGitResult};

impl GitService for RemoteGit {
    fn prepare(&self, mutation: Option<GitMutation>) -> Box<dyn GitJob> {
        Box::new(Job {
            remote: self.clone(),
            operation: mutation.map_or(
                RemoteGitOperation::Observe { skip: 0, log: None },
                RemoteGitOperation::Mutate,
            ),
            cancel: GitCancellation::default(),
        })
    }

    fn prepare_log(&self, log: usize) -> Box<dyn GitJob> {
        self.prepare_log_page(0, log)
    }

    fn prepare_log_page(&self, skip: usize, log: usize) -> Box<dyn GitJob> {
        Box::new(Job {
            remote: self.clone(),
            operation: RemoteGitOperation::Observe {
                skip,
                log: Some(log),
            },
            cancel: GitCancellation::default(),
        })
    }

    fn prepare_probe(&self) -> Result<Box<dyn GitProbeJob>, BackendError> {
        Ok(Box::new(ProbeJob {
            remote: self.clone(),
            cancel: GitCancellation::default(),
        }))
    }

    fn prepare_init(&self, request: GitInitRequest) -> Result<Box<dyn GitJob>, BackendError> {
        Ok(Box::new(Job {
            remote: self.clone(),
            operation: RemoteGitOperation::Init(request),
            cancel: GitCancellation::default(),
        }))
    }

    fn prepare_graph(
        &self,
        query: octarium_api::git::GitGraphQuery,
    ) -> Result<Box<dyn GitReadJob<octarium_api::git::GitGraphPage>>, BackendError> {
        Ok(Box::new(Job {
            remote: self.clone(),
            operation: RemoteGitOperation::Graph(query),
            cancel: GitCancellation::default(),
        }))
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
        ignore_whitespace: bool,
    ) -> Result<Box<dyn GitReadJob<GitCommitDiff>>, BackendError> {
        Ok(Box::new(Job {
            remote: self.clone(),
            operation: RemoteGitOperation::CommitDiff(target, file, ignore_whitespace),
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

/// Presence is a read: it reports absence instead of failing.
struct ProbeJob {
    remote: RemoteGit,
    cancel: GitCancellation,
}

impl GitProbeJob for ProbeJob {
    fn cancellation(&self) -> GitCancel {
        let cancel = self.cancel.clone();
        Arc::new(move || cancel.cancel())
    }
    fn run(self: Box<Self>) -> Result<GitProbe, BackendError> {
        match self
            .remote
            .execute(RemoteGitOperation::Probe, &self.cancel)?
        {
            RemoteGitResult::Probe(probe) => Ok(probe),
            _ => Err(unexpected()),
        }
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
            // Creation has no receipt: there was no repository to mutate. Its
            // first observation is the result.
            Ok(RemoteGitResult::Initialized(observation)) => GitCompletion {
                mutation: None,
                observation: Ok(observation),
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

impl GitReadJob<octarium_api::git::GitGraphPage> for Job {
    fn cancellation(&self) -> GitCancel {
        self.cancel()
    }
    fn run(
        self: Box<Self>,
    ) -> Result<GitObservation<octarium_api::git::GitGraphPage>, BackendError> {
        match self.execute()? {
            RemoteGitResult::Graph(observation) => Ok(observation),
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
