//! Desktop injects blocking work; admission and cancellation stay memory-only.
use std::sync::Arc;

use octarium_api::{
    BackendError,
    git::{GitInitRequest, GitMutation, GitMutationReceipt, GitObservation, GitProbe, GitSnapshot},
};

pub type GitCancel = Arc<dyn Fn() + Send + Sync>;
pub type GitResult = Result<GitObservation<GitSnapshot>, BackendError>;

/// The original write outcome is independent of its follow-up observation.
pub struct GitCompletion {
    pub mutation: Option<Result<GitMutationReceipt, BackendError>>,
    pub observation: GitResult,
}

pub trait GitJob: Send + 'static {
    /// Called on the foreground before dispatch. Must not wait or perform I/O.
    fn cancellation(&self) -> GitCancel;
    /// Blocking repository/process work: host background executor only.
    fn run(self: Box<Self>) -> GitCompletion;
    /// Executed on the background executor. Injectable futures let controlled
    /// adapters await completion without blocking a deterministic UI executor.
    fn into_future(
        self: Box<Self>,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = GitCompletion> + Send>> {
        Box::pin(async move { self.run() })
    }
}

pub trait GitReadJob<T>: Send + 'static {
    fn cancellation(&self) -> GitCancel;
    fn run(self: Box<Self>) -> Result<octarium_api::git::GitObservation<T>, BackendError>;
    fn into_future(
        self: Box<Self>,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                    Output = Result<octarium_api::git::GitObservation<T>, BackendError>,
                > + Send,
        >,
    > {
        Box::pin(async move { self.run() })
    }
}

/// Repository presence facts. A root without `.git` answers successfully, so
/// this job reports absence instead of failing.
pub trait GitProbeJob: Send + 'static {
    fn cancellation(&self) -> GitCancel;
    fn run(self: Box<Self>) -> Result<GitProbe, BackendError>;
    fn into_future(
        self: Box<Self>,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<GitProbe, BackendError>> + Send>>
    {
        Box::pin(async move { self.run() })
    }
}

pub trait GitService: Send + Sync {
    /// Allocate an operation, without filesystem/process work or locking a worker.
    fn prepare(&self, mutation: Option<GitMutation>) -> Box<dyn GitJob>;
    /// An observation that reads the newest `log` commits of history.
    fn prepare_log(&self, _log: usize) -> Box<dyn GitJob> {
        self.prepare(None)
    }
    /// An observation that reads `log` commits starting `skip` commits from HEAD.
    fn prepare_log_page(&self, skip: usize, log: usize) -> Box<dyn GitJob> {
        let _ = skip;
        self.prepare_log(log)
    }
    /// Allocate a side-effect-free presence probe.
    fn prepare_probe(&self) -> Result<Box<dyn GitProbeJob>, BackendError> {
        Err(BackendError::new(
            octarium_api::ErrorCode::Unsupported,
            "Git probing is unavailable",
        ))
    }
    /// Allocate repository creation. Its completion carries the first
    /// observation instead of a mutation receipt: there was no repository to
    /// mutate.
    fn prepare_init(&self, _request: GitInitRequest) -> Result<Box<dyn GitJob>, BackendError> {
        Err(BackendError::new(
            octarium_api::ErrorCode::Unsupported,
            "Git repository creation is unavailable",
        ))
    }
    fn prepare_graph(
        &self,
        _query: octarium_api::git::GitGraphQuery,
    ) -> Result<Box<dyn GitReadJob<octarium_api::git::GitGraphPage>>, BackendError> {
        Err(BackendError::new(
            octarium_api::ErrorCode::Unsupported,
            "Git graph history is not available",
        ))
    }
    fn prepare_commit_files(
        &self,
        _target: octarium_api::git::GitCommitTarget,
    ) -> Result<Box<dyn GitReadJob<octarium_api::git::GitCommitChanges>>, BackendError> {
        Err(BackendError::new(
            octarium_api::ErrorCode::Unsupported,
            "commit inspection is unavailable",
        ))
    }
    fn prepare_commit_diff(
        &self,
        _target: octarium_api::git::GitCommitTarget,
        _file: octarium_api::git::GitCommitFile,
        _ignore_whitespace: bool,
    ) -> Result<Box<dyn GitReadJob<octarium_api::git::GitCommitDiff>>, BackendError> {
        Err(BackendError::new(
            octarium_api::ErrorCode::Unsupported,
            "commit diff is unavailable",
        ))
    }
}
