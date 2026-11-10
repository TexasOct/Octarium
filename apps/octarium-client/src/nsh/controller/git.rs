//! Read-only presentation coordination over the already acquired Git lane.
use std::sync::{Arc, Mutex, mpsc};

use octarium_api::{WorkspaceKey, git::*};

use crate::ipc::{GitCancellation, RemoteGit, RemoteGitOperation, RemoteGitResult};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct GitScope {
    pub(crate) workspace: WorkspaceKey,
    pub(crate) request: u64,
    pub(crate) incarnation: u64,
}

#[derive(Clone)]
pub(crate) enum GitAction {
    Observe,
    Changes(GitCommitTarget),
    Diff(GitCommitTarget, GitCommitFile),
}

#[derive(Clone)]
pub(crate) struct GitIntent {
    pub(crate) scope: GitScope,
    pub(crate) generation: u64,
    pub(crate) action: GitAction,
}

#[derive(Clone, Default, PartialEq)]
pub(crate) struct GitView {
    pub(crate) scope: Option<GitScope>,
    pub(crate) generation: u64,
    pub(crate) loading: bool,
    pub(crate) error: Option<String>,
    pub(crate) snapshot: Option<Arc<GitObservation<GitSnapshot>>>,
    pub(crate) target: Option<GitCommitTarget>,
    pub(crate) changes: Option<Arc<GitCommitChanges>>,
    pub(crate) diff: Option<Arc<GitCommitDiff>>,
}

struct Job {
    scope: GitScope,
    generation: u64,
    remote: RemoteGit,
    action: GitAction,
    cancel: GitCancellation,
}
struct Completed {
    scope: GitScope,
    generation: u64,
    action: GitAction,
    result: Result<RemoteGitResult, String>,
}

/// One executor for the Connection lifetime, with one latest pending read.
/// Withdrawal only cancels interest; neither UI nor Connection joins this thread.
pub(crate) struct GitReader {
    pending: Arc<Mutex<Option<Job>>>,
    wake: mpsc::SyncSender<()>,
    results: Arc<Mutex<Option<Completed>>>,
    active: Option<GitCancellation>,
    remote: Option<RemoteGit>,
    workspace_root: Option<std::path::PathBuf>,
    pub(crate) view: GitView,
}

impl GitReader {
    pub(crate) fn start() -> std::io::Result<Self> {
        let pending = Arc::new(Mutex::new(None::<Job>));
        let worker_pending = pending.clone();
        let (wake, wakes) = mpsc::sync_channel(1);
        let results = Arc::new(Mutex::new(None));
        let worker_results = results.clone();
        std::thread::Builder::new()
            .name("octarium-git-reads".into())
            .spawn(move || {
                while wakes.recv().is_ok() {
                    let job = worker_pending
                        .lock()
                        .expect("Git pending mailbox poisoned")
                        .take();
                    let Some(job) = job else { continue };
                    if job.cancel.is_cancelled() {
                        continue;
                    }
                    let operation = match &job.action {
                        GitAction::Observe => RemoteGitOperation::Observe,
                        GitAction::Changes(target) => {
                            RemoteGitOperation::CommitChanges(target.clone())
                        }
                        GitAction::Diff(target, file) => {
                            RemoteGitOperation::CommitDiff(target.clone(), file.clone())
                        }
                    };
                    let result = job
                        .remote
                        .execute(operation, &job.cancel)
                        .map_err(|e| e.to_string());
                    if !job.cancel.is_cancelled() {
                        *worker_results.lock().expect("Git result mailbox poisoned") =
                            Some(Completed {
                                scope: job.scope,
                                generation: job.generation,
                                action: job.action,
                                result,
                            });
                    }
                }
            })?;
        Ok(Self {
            pending,
            wake,
            results,
            active: None,
            remote: None,
            workspace_root: None,
            view: GitView::default(),
        })
    }

    pub(crate) fn attach(
        &mut self,
        scope: GitScope,
        remote: RemoteGit,
        workspace_root: std::path::PathBuf,
    ) {
        self.withdraw();
        self.remote = Some(remote);
        self.workspace_root = Some(workspace_root);
        self.view.scope = Some(scope.clone());
        self.submit(GitIntent {
            scope,
            generation: 0,
            action: GitAction::Observe,
        });
    }

    pub(crate) fn withdraw(&mut self) {
        if let Some(cancel) = self.active.take() {
            cancel.cancel();
        }
        self.pending
            .lock()
            .expect("Git pending mailbox poisoned")
            .take();
        self.remote = None;
        self.workspace_root = None;
        self.view = GitView::default();
    }

    pub(crate) fn submit(&mut self, intent: GitIntent) {
        if self.view.scope.as_ref() != Some(&intent.scope)
            || intent.generation != self.view.generation
        {
            return;
        }
        let Some(remote) = self.remote.clone() else {
            return;
        };
        let valid_target = |target: &GitCommitTarget| {
            self.view.snapshot.as_ref().is_some_and(|snapshot| {
                target.workspace == snapshot.workspace
                    && target.service == snapshot.service
                    && target.repository == snapshot.repository
                    && snapshot.value.log.contains(&target.commit)
            })
        };
        let valid = match &intent.action {
            GitAction::Observe => true,
            GitAction::Changes(target) => valid_target(target),
            GitAction::Diff(target, file) => {
                valid_target(target)
                    && self.view.target.as_ref() == Some(target)
                    && self
                        .view
                        .changes
                        .as_ref()
                        .is_some_and(|changes| changes.files.contains(file))
            }
        };
        if !valid {
            return;
        }
        let Some(generation) = self.view.generation.checked_add(1) else {
            self.view.error = Some("Git selection sequence exhausted".into());
            return;
        };
        if let Some(cancel) = self.active.take() {
            cancel.cancel();
        }
        self.view.generation = generation;
        self.view.loading = true;
        self.view.error = None;
        match &intent.action {
            GitAction::Observe => {
                self.view.target = None;
                self.view.changes = None;
                self.view.diff = None;
            }
            GitAction::Changes(target) => {
                self.view.target = Some(target.clone());
                self.view.changes = None;
                self.view.diff = None;
            }
            GitAction::Diff(_, _) => self.view.diff = None,
        }
        let cancel = GitCancellation::default();
        self.active = Some(cancel.clone());
        *self.pending.lock().expect("Git pending mailbox poisoned") = Some(Job {
            scope: intent.scope,
            generation,
            remote,
            action: intent.action,
            cancel,
        });
        let _ = self.wake.try_send(());
    }

    pub(crate) fn tick(&mut self) -> bool {
        let mut changed = false;
        let completed = self
            .results
            .lock()
            .expect("Git result mailbox poisoned")
            .take();
        if let Some(done) = completed {
            if self.view.scope.as_ref() != Some(&done.scope)
                || self.view.generation != done.generation
            {
                return false;
            }
            changed = true;
            self.view.loading = false;
            self.active = None;
            if let Err(error) = self.accept(done) {
                self.view.error = Some(error);
            }
        }
        changed
    }

    fn accept(&mut self, done: Completed) -> Result<(), String> {
        match (done.action, done.result?) {
            (
                GitAction::Observe,
                RemoteGitResult::Snapshot {
                    mutation: None,
                    observation,
                },
            ) => {
                let observation = observation.map_err(|e| e.to_string())?;
                if observation.workspace != done.scope.workspace
                    || observation.service.backend != done.scope.workspace.backend
                    || self.workspace_root.as_ref() != Some(&observation.repository.workspace_root)
                {
                    return Err("Foreign Git workspace authority refused".into());
                }
                // Authority first: revisions from another Git incarnation are incomparable.
                if let Some(previous) = &self.view.snapshot {
                    if previous.service != observation.service
                        || previous.repository != observation.repository
                    {
                        return Err(
                            "Git repository or service changed; select the workspace again".into(),
                        );
                    }
                    if observation.revision < previous.revision {
                        return Err("Stale Git observation refused".into());
                    }
                }
                self.view.snapshot = Some(Arc::new(observation));
            }
            (GitAction::Changes(target), RemoteGitResult::CommitChanges(observation)) => {
                self.validate(&target, &observation)?;
                if observation.value.commit != target.commit
                    || observation.value.base != target.commit.parents.first().cloned()
                {
                    return Err("Foreign commit comparison refused".into());
                }
                self.view.changes = Some(Arc::new(observation.value));
            }
            (GitAction::Diff(target, file), RemoteGitResult::CommitDiff(observation)) => {
                self.validate(&target, &observation)?;
                if observation.value.oid != target.commit.oid
                    || observation.value.file != file
                    || observation.value.base != target.commit.parents.first().cloned()
                {
                    return Err("Foreign commit file comparison refused".into());
                }
                self.view.diff = Some(Arc::new(observation.value));
            }
            _ => return Err("Unexpected Git read result refused".into()),
        }
        Ok(())
    }

    fn validate<T>(
        &self,
        target: &GitCommitTarget,
        observation: &GitObservation<T>,
    ) -> Result<(), String> {
        if observation.workspace != target.workspace
            || observation.service != target.service
            || observation.repository != target.repository
        {
            return Err("Foreign Git repository authority refused".into());
        }
        if self
            .view
            .snapshot
            .as_ref()
            .is_some_and(|snapshot| observation.revision < snapshot.revision)
        {
            return Err("Stale Git read refused".into());
        }
        Ok(())
    }
}
impl Drop for GitReader {
    fn drop(&mut self) {
        self.withdraw();
    }
}
