//! Blocking Git jobs on an acquired daemon lane. UI admission and cancellation
//! are memory-only; callers run `execute` on their background executor.
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

use octarium_api::{BackendError, ErrorCode, WorkspaceKey, git::*};
use octarium_sync::PoisonExt;
use octarium_wire::{
    WIRE_SCHEMA_VERSION,
    error::WireBackendError,
    git::{
        OPERATION_GIT_BEGIN, OPERATION_GIT_CANCEL, OPERATION_GIT_RUN, WireGitJob, WireGitOperation,
        WireGitResult,
    },
    ids::WireWorkspaceKey,
};

use super::{RemoteClient, backend::remote_failed};

/// The Files feature's `GitService` adapter.
mod service;

#[derive(Clone)]
pub struct RemoteGit {
    client: Arc<RemoteClient>,
    workspace: WorkspaceKey,
}
impl RemoteGit {
    pub(crate) fn new(client: Arc<RemoteClient>, workspace: WorkspaceKey) -> Self {
        Self { client, workspace }
    }
    pub fn execute(
        &self,
        operation: RemoteGitOperation,
        cancel: &GitCancellation,
    ) -> Result<RemoteGitResult, BackendError> {
        if cancel.0.used.swap(true, Ordering::AcqRel) {
            return Err(BackendError::new(
                ErrorCode::InvalidInput,
                "a Git cancellation token belongs to exactly one job",
            ));
        }
        if cancel.is_cancelled() {
            return Err(cancelled());
        }
        let operation = match operation {
            RemoteGitOperation::Observe { skip, log } => WireGitOperation::Observe {
                log: log.map(|log| log.min(u32::MAX as usize) as u32),
                skip: (skip > 0).then(|| skip.min(u32::MAX as usize) as u32),
            },
            RemoteGitOperation::Graph(query) => WireGitOperation::Graph {
                query: (&query)
                    .try_into()
                    .map_err(|e: WireBackendError| e.to_api())?,
            },
            RemoteGitOperation::Probe => WireGitOperation::Probe,
            RemoteGitOperation::Init(request) => WireGitOperation::Init {
                request: (&request)
                    .try_into()
                    .map_err(|e: WireBackendError| e.to_api())?,
            },
            RemoteGitOperation::Mutate(v) => WireGitOperation::Mutate {
                mutation: (&v).try_into().map_err(|e: WireBackendError| e.to_api())?,
            },
            RemoteGitOperation::CommitChanges(v) => WireGitOperation::CommitChanges {
                target: (&v).try_into().map_err(|e: WireBackendError| e.to_api())?,
            },
            RemoteGitOperation::CommitDiff(target, file, ignore_whitespace) => {
                WireGitOperation::CommitDiff {
                    ignore_whitespace,
                    target: (&target)
                        .try_into()
                        .map_err(|e: WireBackendError| e.to_api())?,
                    file: (&file)
                        .try_into()
                        .map_err(|e: WireBackendError| e.to_api())?,
                }
            }
        };
        let reservation: WireGitJob = self.client.call(OPERATION_GIT_BEGIN, serde_json::json!({"schema": WIRE_SCHEMA_VERSION, "workspace": WireWorkspaceKey::from(&self.workspace)})).map_err(remote_failed)?;
        if !octarium_wire::schema_is_supported(reservation.schema) {
            return Err(BackendError::new(
                ErrorCode::Unsupported,
                "Git reservation schema mismatch",
            ));
        }
        cancel.arm(self.client.clone(), reservation.job);
        let _completion = Completion(cancel);
        if matches!(
            &operation,
            WireGitOperation::CommitDiff {
                ignore_whitespace: true,
                ..
            }
        ) && !reservation.diff_whitespace
            || matches!(operation, WireGitOperation::Graph { .. }) && !reservation.graph
            || matches!(&operation, WireGitOperation::Graph { query } if query.topology)
                && !reservation.topology
            || matches!(&operation, WireGitOperation::CommitChanges { target } | WireGitOperation::CommitDiff { target, .. } if target.range_base.is_some())
                && !reservation.topology
        {
            cancel.cancel();
            return Err(BackendError::new(
                ErrorCode::Unsupported,
                "Daemon does not support the requested Git inspection option",
            ));
        }
        let result: WireGitResult = self.client.call(OPERATION_GIT_RUN, serde_json::json!({"schema": WIRE_SCHEMA_VERSION, "job": reservation.job, "operation": operation})).map_err(remote_failed)?;
        match result {
            WireGitResult::Snapshot {
                mutation,
                observation,
            } => Ok(RemoteGitResult::Snapshot {
                mutation: mutation.map(|r| {
                    r.map_err(|e| e.to_api())
                        .and_then(|v| v.try_into().map_err(|e: WireBackendError| e.to_api()))
                }),
                observation: observation
                    .map_err(|e| e.to_api())
                    .and_then(|v| v.try_into().map_err(|e: WireBackendError| e.to_api())),
            }),
            WireGitResult::Graph { observation } => Ok(RemoteGitResult::Graph(
                observation
                    .try_into()
                    .map_err(|e: WireBackendError| e.to_api())?,
            )),
            WireGitResult::Probe { probe } => Ok(RemoteGitResult::Probe(
                probe.try_into().map_err(|e: WireBackendError| e.to_api())?,
            )),
            WireGitResult::Initialized { observation } => Ok(RemoteGitResult::Initialized(
                observation
                    .try_into()
                    .map_err(|e: WireBackendError| e.to_api())?,
            )),
            WireGitResult::CommitChanges { observation } => Ok(RemoteGitResult::CommitChanges(
                observation
                    .try_into()
                    .map_err(|e: WireBackendError| e.to_api())?,
            )),
            WireGitResult::CommitDiff { observation } => Ok(RemoteGitResult::CommitDiff(
                observation
                    .try_into()
                    .map_err(|e: WireBackendError| e.to_api())?,
            )),
        }
    }
}
pub enum RemoteGitOperation {
    Observe { skip: usize, log: Option<usize> },
    Graph(octarium_api::git::GitGraphQuery),
    Probe,
    Init(GitInitRequest),
    Mutate(GitMutation),
    CommitChanges(GitCommitTarget),
    CommitDiff(GitCommitTarget, GitCommitFile, bool),
}
pub enum RemoteGitResult {
    Probe(GitProbe),
    Graph(GitObservation<octarium_api::git::GitGraphPage>),
    Initialized(GitObservation<GitSnapshot>),
    Snapshot {
        mutation: Option<Result<GitMutationReceipt, BackendError>>,
        observation: Result<GitObservation<GitSnapshot>, BackendError>,
    },
    CommitChanges(GitObservation<GitCommitChanges>),
    CommitDiff(GitObservation<GitCommitDiff>),
}
#[derive(Clone, Default)]
pub struct GitCancellation(Arc<CancelState>);
#[derive(Default)]
struct CancelState {
    cancelled: AtomicBool,
    used: AtomicBool,
    dispatched: AtomicBool,
    active: Mutex<Option<(Arc<RemoteClient>, u64)>>,
}
impl GitCancellation {
    /// May be called on the UI thread: no socket I/O and no process waiting.
    pub fn cancel(&self) {
        if self.0.cancelled.swap(true, Ordering::AcqRel) {
            return;
        }
        if let Some((client, id)) = self.0.active.lock_or_recover().clone() {
            self.dispatch_cancel_once(client, id);
        }
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.cancelled.load(Ordering::Acquire)
    }
    fn arm(&self, client: Arc<RemoteClient>, id: u64) {
        let mut active = self.0.active.lock_or_recover();
        *active = Some((client.clone(), id));
        // Holding the lock serializes publication with `cancel`; only one of
        // these paths dispatches the cancellation for this job.
        if self.is_cancelled() {
            self.dispatch_cancel_once(client, id);
        }
    }
    fn dispatch_cancel_once(&self, client: Arc<RemoteClient>, id: u64) {
        if !self.0.dispatched.swap(true, Ordering::AcqRel) {
            dispatch_cancel(client, id);
        }
    }
}
fn dispatch_cancel(client: Arc<RemoteClient>, id: u64) {
    crate::async_runtime::spawn_blocking(move || {
        let _ = client.send_without_wait(
            OPERATION_GIT_CANCEL,
            serde_json::json!({"schema": WIRE_SCHEMA_VERSION, "job": id}),
        );
    });
}
struct Completion<'a>(&'a GitCancellation);
impl Drop for Completion<'_> {
    fn drop(&mut self) {
        self.0.0.active.lock_or_recover().take();
    }
}
fn cancelled() -> BackendError {
    BackendError::new(ErrorCode::Cancelled, "Git job cancelled before admission")
}
