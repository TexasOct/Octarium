//! Drives the real Backend worker and adopts its observations into the UI.

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use octarium_service::LocalBackendWorker;
use octarium_sessions::service::WorkerJob;

use super::{
    CommandFeedback, DrainResult, SessionController, SessionId,
    owner::{FixtureOwner, Runtime, WorkerCell},
    runtime::FakeRuntime,
};
use crate::{pi::process::RuntimeEvent, test_host::TestHost};

pub(crate) struct TestController {
    pub(super) inner: SessionController<TestHost>,
    pub(super) jobs: Arc<Mutex<VecDeque<WorkerJob>>>,
    /// Absent when a caller-supplied Backend completes its own receipts.
    pub(super) worker: Option<Arc<Mutex<LocalBackendWorker<Runtime>>>>,
    pub(super) runtime: Option<Arc<Mutex<FakeRuntime>>>,
}

impl std::ops::Deref for TestController {
    type Target = SessionController<TestHost>;
    fn deref(&self) -> &SessionController<TestHost> {
        &self.inner
    }
}

impl std::ops::DerefMut for TestController {
    fn deref_mut(&mut self) -> &mut SessionController<TestHost> {
        &mut self.inner
    }
}

impl TestController {
    /// Binds the retained controller and exact worker/jobs without rebuilding.
    pub(super) fn with_owner(owner: &FixtureOwner) -> Self {
        Self {
            inner: SessionController::from_backend(
                TestHost::new(),
                owner.backend.handle(),
                owner.workspace.clone(),
                None,
            )
            .expect("actual typed fixture scope"),
            jobs: owner.jobs.clone(),
            worker: Some(owner.worker.clone()),
            runtime: Some(owner.runtime.clone()),
        }
    }

    /// Binds a caller-supplied Backend; no fixture worker or runtime is pumped.
    pub(super) fn with_backend(
        owner: &FixtureOwner,
        handle: octarium_api::BackendHandle,
        workspace: octarium_api::WorkspaceKey,
    ) -> Self {
        Self {
            inner: SessionController::from_backend(TestHost::new(), handle, workspace, None)
                .expect("caller-supplied backend scope"),
            jobs: owner.jobs.clone(),
            worker: None,
            runtime: None,
        }
    }

    /// Executes every queued worker job exactly once, in order.
    pub(super) fn run_jobs(&self) -> usize {
        let mut ran = 0;
        loop {
            let job = self.jobs.lock().expect("worker job queue").pop_front();
            match job {
                Some(job) => {
                    job();
                    ran += 1;
                }
                None => break,
            }
        }
        ran
    }

    pub(super) fn run_next_job(&self) -> bool {
        let job = self.jobs.lock().expect("worker job queue").pop_front();
        match job {
            Some(job) => {
                job();
                true
            }
            None => false,
        }
    }

    /// Applies one bounded Backend step with its worker jobs drained around it.
    pub(super) fn step(&mut self) -> usize {
        let ran = self.run_jobs();
        if let Some(worker) = &self.worker {
            worker.borrow_mut().pump();
        }
        ran + self.run_jobs()
    }

    pub(super) fn adopt(&mut self) -> DrainResult {
        self.inner
            .drain_with_budget(Duration::from_secs(10), Instant::now)
    }

    pub(super) fn advance(&mut self) {
        self.step();
        self.adopt();
    }

    pub(super) fn receive_workers(&mut self) -> bool {
        let ran = self.step();
        self.adopt();
        ran > 0
    }

    /// Queued jobs stay queued while the real worker advances its deadlines.
    pub(super) fn tick(&mut self) {
        if let Some(worker) = &self.worker {
            worker.borrow_mut().pump();
        }
    }

    pub(super) fn tick_startups(&mut self, _now: Instant) {
        self.tick();
        self.adopt();
    }

    pub(super) fn request_poll(&mut self) -> bool {
        self.tick();
        !self.jobs.lock().expect("worker job queue").is_empty()
    }

    /// Events enter through the same queued producer the worker reads.
    pub(super) fn route_event(&mut self, event: RuntimeEvent) {
        self.runtime
            .as_ref()
            .expect("this fixture owns a runtime producer")
            .lock()
            .expect("fake runtime")
            .enqueue_event(event);
        self.advance();
        self.advance();
        self.advance();
    }

    /// Submit only; the caller can hold the runtime while checking refusal.
    pub(super) fn ensure_runtime(&mut self, id: &SessionId) -> Result<(), CommandFeedback> {
        self.inner.ensure_session_runtime(id)
    }

    pub(super) fn stop_work(&mut self, id: &SessionId) -> Result<(), CommandFeedback> {
        let result = self.inner.stop_work(id);
        self.step();
        result
    }

    /// Adopt admission while retaining the original clear/rebuild worker jobs.
    pub(super) fn queue_action(
        &mut self,
        id: &SessionId,
        target: super::QueueTarget,
        action: super::QueueAction,
    ) -> Result<(), CommandFeedback> {
        let result = self.inner.queue_action(id, target, action);
        self.tick();
        self.adopt();
        result
    }

    pub(super) fn stop_queue_work(&mut self, id: &SessionId) -> Result<(), CommandFeedback> {
        let result = self.inner.stop_queue_work(id);
        self.step();
        result
    }

    pub(super) fn rename(&mut self, id: &SessionId, name: &str) -> Result<(), CommandFeedback> {
        self.inner.set_session_title(id, Some(name.to_owned()))
    }

    pub(super) fn flush_deferred(&mut self, _id: &SessionId) {
        self.advance();
    }

    pub(super) fn detach_typed_client(&mut self) {
        self.inner.suspend_backend_observations();
    }
}
