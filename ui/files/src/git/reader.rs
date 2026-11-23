//! Read-only presentation coordination over the already acquired Git lane.
//!
//! Reads are prepared on the caller's thread through [`GitService`] (memory
//! only) and run on this reader's one executor. The client adapts its Git lane
//! to the service; this reader validates every result against the scope,
//! repository authority and revision it was asked for.
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
    mpsc,
};

use octarium_api::{BackendError, WorkspaceKey, git::*, observe::resources::GitOverview};
use octarium_sync::PoisonExt;

use super::port::{GitCancel, GitCompletion, GitJob, GitReadJob, GitService};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitScope {
    pub workspace: WorkspaceKey,
    pub request: u64,
    pub incarnation: u64,
}

#[derive(Clone)]
pub enum GitAction {
    Observe,
    Changes(GitCommitTarget),
    Diff(GitCommitTarget, GitCommitFile),
}

#[derive(Clone)]
pub struct GitIntent {
    pub scope: GitScope,
    pub generation: u64,
    pub action: GitAction,
}

#[derive(Clone, Default, PartialEq)]
pub struct GitView {
    pub scope: Option<GitScope>,
    pub generation: u64,
    pub loading: bool,
    pub error: Option<String>,
    pub overview: Option<Arc<GitOverview>>,
    pub overview_error: Option<String>,
    pub overview_pending: bool,
    pub snapshot: Option<Arc<GitObservation<GitSnapshot>>>,
    pub target: Option<GitCommitTarget>,
    pub changes: Option<Arc<GitCommitChanges>>,
    pub diff: Option<Arc<GitCommitDiff>>,
}

/// One admitted read's cancellation: the local flag the executor checks and
/// the service's own cancel, dispatched at most once.
#[derive(Clone)]
struct Cancel {
    cancelled: Arc<AtomicBool>,
    service: GitCancel,
}
impl Cancel {
    fn new(service: GitCancel) -> Self {
        Self {
            cancelled: Arc::new(AtomicBool::new(false)),
            service,
        }
    }
    /// Memory-only; the service's cancel must not wait or perform I/O.
    fn cancel(&self) {
        if !self.cancelled.swap(true, Ordering::AcqRel) {
            (self.service)();
        }
    }
    fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }
}

enum Work {
    Observe(Box<dyn GitJob>),
    Changes(Box<dyn GitReadJob<GitCommitChanges>>),
    Diff(Box<dyn GitReadJob<GitCommitDiff>>),
}
impl Work {
    fn cancellation(&self) -> GitCancel {
        match self {
            Self::Observe(job) => job.cancellation(),
            Self::Changes(job) => job.cancellation(),
            Self::Diff(job) => job.cancellation(),
        }
    }
    fn run(self) -> Outcome {
        match self {
            Self::Observe(job) => Outcome::Snapshot(job.run()),
            Self::Changes(job) => Outcome::Changes(job.run()),
            Self::Diff(job) => Outcome::Diff(job.run()),
        }
    }
}

enum Outcome {
    Snapshot(GitCompletion),
    Changes(Result<GitObservation<GitCommitChanges>, BackendError>),
    Diff(Result<GitObservation<GitCommitDiff>, BackendError>),
}

struct Job {
    scope: GitScope,
    generation: u64,
    work: Work,
    action: GitAction,
    cancel: Cancel,
}
struct Completed {
    scope: GitScope,
    generation: u64,
    action: GitAction,
    result: Outcome,
}

enum GitExecutor {
    Async {
        handle: tokio::runtime::Handle,
        running: Arc<AtomicBool>,
    },
    Thread(mpsc::SyncSender<()>),
}

/// One executor for the Connection lifetime, with one latest pending read.
/// Withdrawal only cancels interest; neither UI nor Connection joins this thread.
pub struct GitReader {
    pending: Arc<Mutex<Option<Job>>>,
    executor: GitExecutor,
    results: Arc<Mutex<Option<Completed>>>,
    active: Option<Cancel>,
    service: Option<Arc<dyn GitService>>,
    workspace_root: Option<std::path::PathBuf>,
    pub view: GitView,
}

impl GitReader {
    pub fn start() -> std::io::Result<Self> {
        let pending = Arc::new(Mutex::new(None::<Job>));
        let results = Arc::new(Mutex::new(None));
        let executor = if let Ok(handle) = tokio::runtime::Handle::try_current() {
            GitExecutor::Async {
                handle,
                running: Arc::new(AtomicBool::new(false)),
            }
        } else {
            let worker_pending = pending.clone();
            let (wake, wakes) = mpsc::sync_channel(1);
            let worker_results = results.clone();
            std::thread::Builder::new()
                .name("octarium-git-reads".into())
                .spawn(move || {
                    while wakes.recv().is_ok() {
                        run_pending_git_job(&worker_pending, &worker_results);
                    }
                })?;
            GitExecutor::Thread(wake)
        };
        Ok(Self {
            pending,
            executor,
            results,
            active: None,
            service: None,
            workspace_root: None,
            view: GitView::default(),
        })
    }

    pub fn attach(
        &mut self,
        scope: GitScope,
        service: Arc<dyn GitService>,
        workspace_root: std::path::PathBuf,
    ) {
        self.withdraw();
        self.service = Some(service);
        self.workspace_root = Some(workspace_root);
        self.view.scope = Some(scope);
    }

    pub fn hide(&mut self) {
        if let Some(cancel) = self.active.take() {
            cancel.cancel();
        }
        self.pending.lock_or_recover().take();
        self.view = GitView {
            scope: self.view.scope.clone(),
            generation: self.view.generation.saturating_add(1),
            ..GitView::default()
        };
    }

    pub fn withdraw(&mut self) {
        self.hide();
        self.service = None;
        self.workspace_root = None;
        self.view = GitView::default();
    }

    pub fn submit(&mut self, intent: GitIntent) {
        if self.view.scope.as_ref() != Some(&intent.scope)
            || intent.generation != self.view.generation
        {
            return;
        }
        let Some(service) = self.service.clone() else {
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
        // Prepare before retiring the active read: a refused preparation leaves
        // the current read and view untouched.
        let work = match &intent.action {
            GitAction::Observe => Ok(Work::Observe(service.prepare(None))),
            GitAction::Changes(target) => service
                .prepare_commit_files(target.clone())
                .map(Work::Changes),
            GitAction::Diff(target, file) => service
                .prepare_commit_diff(target.clone(), file.clone())
                .map(Work::Diff),
        };
        let work = match work {
            Ok(work) => work,
            Err(error) => {
                self.view.error = Some(error.to_string());
                return;
            }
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
        let cancel = Cancel::new(work.cancellation());
        self.active = Some(cancel.clone());
        *self.pending.lock_or_recover() = Some(Job {
            scope: intent.scope,
            generation,
            work,
            action: intent.action,
            cancel,
        });
        match &self.executor {
            GitExecutor::Thread(wake) => {
                let _ = wake.try_send(());
            }
            GitExecutor::Async { handle, running } => {
                if !running.swap(true, Ordering::AcqRel) {
                    let pending = self.pending.clone();
                    let results = self.results.clone();
                    let running = running.clone();
                    let run_handle = handle.clone();
                    handle.spawn(async move {
                        loop {
                            let pending_blocking = pending.clone();
                            let results_blocking = results.clone();
                            let _ = run_handle
                                .spawn_blocking(move || {
                                    run_pending_git_job(&pending_blocking, &results_blocking);
                                })
                                .await;
                            if pending.lock_or_recover().is_some() {
                                continue;
                            }
                            running.store(false, Ordering::Release);
                            if pending.lock_or_recover().is_some()
                                && !running.swap(true, Ordering::AcqRel)
                            {
                                continue;
                            }
                            return;
                        }
                    });
                }
            }
        }
    }

    pub fn tick(&mut self) -> bool {
        let mut changed = false;
        let completed = self.results.lock_or_recover().take();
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
        match (done.action, done.result) {
            (
                GitAction::Observe,
                Outcome::Snapshot(GitCompletion {
                    mutation: None,
                    observation,
                }),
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
            (GitAction::Changes(target), Outcome::Changes(observation)) => {
                let observation = observation.map_err(|e| e.to_string())?;
                self.validate(&target, &observation)?;
                if observation.value.commit != target.commit
                    || observation.value.base != target.commit.parents.first().cloned()
                {
                    return Err("Foreign commit comparison refused".into());
                }
                self.view.changes = Some(Arc::new(observation.value));
            }
            (GitAction::Diff(target, file), Outcome::Diff(observation)) => {
                let observation = observation.map_err(|e| e.to_string())?;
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
fn run_pending_git_job(
    pending: &Mutex<Option<Job>>,
    results: &Mutex<Option<Completed>>,
) {
    let Some(job) = pending.lock_or_recover().take() else {
        return;
    };
    if job.cancel.is_cancelled() {
        return;
    }
    let result = job.work.run();
    if !job.cancel.is_cancelled() {
        *results.lock_or_recover() = Some(Completed {
            scope: job.scope,
            generation: job.generation,
            action: job.action,
            result,
        });
    }
}

impl Drop for GitReader {
    fn drop(&mut self) {
        self.withdraw();
    }
}
