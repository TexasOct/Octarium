//! Exact-root local Git jobs. Construction/admission is memory-only; the UI
//! background job owns the blocking controller and process cleanup through return.
#[cfg(test)]
mod tests;
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

use minipi_api::{
    BackendError, ErrorCode, WorkspaceKey,
    git::{
        GitCommitChanges, GitCommitDiff, GitCommitFile, GitCommitTarget, GitMutation,
        GitObservation,
    },
};
use minipi_backend::git::{GitCancellation, GitController, GitOptions};
use minipi_ui_files::git::{GitCancel, GitCompletion, GitJob, GitReadJob, GitService};

pub(crate) struct LocalGit {
    workspace: WorkspaceKey,
    root: PathBuf,
    controller: Arc<Mutex<Option<GitController>>>,
}
impl LocalGit {
    pub(crate) fn new(workspace: WorkspaceKey, root: PathBuf) -> Self {
        Self {
            workspace,
            root,
            controller: Arc::new(Mutex::new(None)),
        }
    }
}
impl GitService for LocalGit {
    fn prepare_commit_files(
        &self,
        target: GitCommitTarget,
    ) -> Result<Box<dyn GitReadJob<GitCommitChanges>>, BackendError> {
        Ok(Box::new(ReadJob {
            controller: self.controller.clone(),
            target,
            file: None,
            cancel: GitCancellation::default(),
        }))
    }
    fn prepare_commit_diff(
        &self,
        target: GitCommitTarget,
        file: GitCommitFile,
    ) -> Result<Box<dyn GitReadJob<GitCommitDiff>>, BackendError> {
        Ok(Box::new(ReadJob {
            controller: self.controller.clone(),
            target,
            file: Some(file),
            cancel: GitCancellation::default(),
        }))
    }
    fn prepare(&self, mutation: Option<GitMutation>) -> Box<dyn GitJob> {
        Box::new(Job {
            workspace: self.workspace.clone(),
            root: self.root.clone(),
            controller: self.controller.clone(),
            mutation,
            cancel: GitCancellation::default(),
        })
    }
}
struct ReadJob {
    controller: Arc<Mutex<Option<GitController>>>,
    target: GitCommitTarget,
    file: Option<GitCommitFile>,
    cancel: GitCancellation,
}
impl ReadJob {
    fn with_controller<T>(
        &self,
        read: impl FnOnce(&GitController) -> Result<T, BackendError>,
    ) -> Result<T, BackendError> {
        let state = self.controller.try_lock().map_err(|_| {
            BackendError::new(ErrorCode::Busy, "Git worker is busy; retry this read")
        })?;
        read(
            state.as_ref().ok_or_else(|| {
                BackendError::new(ErrorCode::Closed, "Git controller was retired")
            })?,
        )
    }
    fn cancel_handle(&self) -> GitCancel {
        let cancel = self.cancel.clone();
        Arc::new(move || cancel.cancel())
    }
}
impl GitReadJob<GitCommitChanges> for ReadJob {
    fn cancellation(&self) -> GitCancel {
        self.cancel_handle()
    }
    fn run(self: Box<Self>) -> Result<GitObservation<GitCommitChanges>, BackendError> {
        self.with_controller(|controller| controller.commit_changes(&self.target, &self.cancel))
    }
}
impl GitReadJob<GitCommitDiff> for ReadJob {
    fn cancellation(&self) -> GitCancel {
        self.cancel_handle()
    }
    fn run(self: Box<Self>) -> Result<GitObservation<GitCommitDiff>, BackendError> {
        let file = self
            .file
            .as_ref()
            .ok_or_else(|| BackendError::new(ErrorCode::InvalidInput, "missing commit file"))?;
        self.with_controller(|controller| controller.commit_diff(&self.target, file, &self.cancel))
    }
}
struct Job {
    workspace: WorkspaceKey,
    root: PathBuf,
    controller: Arc<Mutex<Option<GitController>>>,
    mutation: Option<GitMutation>,
    cancel: GitCancellation,
}
impl GitJob for Job {
    fn cancellation(&self) -> GitCancel {
        let cancel = self.cancel.clone();
        Arc::new(move || cancel.cancel())
    }
    fn run(self: Box<Self>) -> GitCompletion {
        let result = (|| {
            let mut state = self
                .controller
                .try_lock()
                .map_err(|_| BackendError::new(ErrorCode::Busy, "Git worker is busy"))?;
            if state.is_none() {
                *state = Some(GitController::open(
                    self.workspace.clone(),
                    &self.root,
                    GitOptions::default(),
                    &self.cancel,
                )?);
            }
            let controller = state.as_ref().expect("opened controller");
            let mutation = self
                .mutation
                .map(|mutation| controller.mutate(mutation, &self.cancel));
            let observation = controller.observe(&self.cancel);
            Ok(GitCompletion {
                mutation,
                observation,
            })
        })();
        result.unwrap_or_else(|error| GitCompletion {
            mutation: None,
            observation: Err(error),
        })
    }
}
