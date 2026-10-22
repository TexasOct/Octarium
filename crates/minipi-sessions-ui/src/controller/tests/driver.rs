//! Drives the real Backend worker and adopts its observations into the UI.

use super::owner::{FixtureOwner, Runtime, WorkerCell};
use super::runtime::FakeRuntime;
use super::{CommandFeedback, DrainResult, SessionController, SessionId};
use crate::pi::runtime::RuntimeEvent;
use minipi_backend::backend::LocalBackendWorker;
use minipi_backend::sessions::service::WorkerJob;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub(super) struct TestController {
    pub(super) inner: SessionController,
    pub(super) jobs: Arc<Mutex<VecDeque<WorkerJob>>>,
    /// Absent when a caller-supplied Backend completes its own receipts.
    pub(super) worker: Option<Arc<Mutex<LocalBackendWorker<Runtime>>>>,
    pub(super) runtime: Option<Arc<Mutex<FakeRuntime>>>,
}

impl std::ops::Deref for TestController {
    type Target = SessionController;
    fn deref(&self) -> &SessionController {
        &self.inner
    }
}

impl std::ops::DerefMut for TestController {
    fn deref_mut(&mut self) -> &mut SessionController {
        &mut self.inner
    }
}

impl TestController {
    /// Binds the retained controller and exact worker/jobs without rebuilding.
    pub(super) fn with_owner(owner: &FixtureOwner) -> Self {
        Self {
            inner: SessionController::from_backend(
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

    pub(super) fn adopt<C: gpui_kit::AppContext>(&mut self, cx: &mut C) -> DrainResult {
        self.inner
            .drain_with_budget(Duration::from_secs(10), Instant::now, cx)
    }

    pub(super) fn advance<C: gpui_kit::AppContext>(&mut self, cx: &mut C) {
        self.step();
        self.adopt(cx);
    }

    pub(super) fn receive_workers<C: gpui_kit::AppContext>(&mut self, cx: &mut C) -> bool {
        let ran = self.step();
        self.adopt(cx);
        ran > 0
    }

    /// Queued jobs stay queued while the real worker advances its deadlines.
    pub(super) fn tick(&mut self) {
        if let Some(worker) = &self.worker {
            worker.borrow_mut().pump();
        }
    }

    pub(super) fn tick_idle<C: gpui_kit::AppContext>(
        &mut self,
        _now: Instant,
        _grace: Duration,
        cx: &mut C,
    ) {
        self.tick();
        self.adopt(cx);
    }

    pub(super) fn tick_startups<C: gpui_kit::AppContext>(&mut self, _now: Instant, cx: &mut C) {
        self.tick();
        self.adopt(cx);
    }

    pub(super) fn request_poll(&mut self) -> bool {
        self.tick();
        !self.jobs.lock().expect("worker job queue").is_empty()
    }

    /// Events enter through the same queued producer the worker reads.
    pub(super) fn route_event<C: gpui_kit::AppContext>(&mut self, event: RuntimeEvent, cx: &mut C) {
        self.runtime
            .as_ref()
            .expect("this fixture owns a runtime producer")
            .lock()
            .expect("fake runtime")
            .enqueue_event(event);
        self.advance(cx);
        self.advance(cx);
        self.advance(cx);
    }

    /// Submit only; the caller can hold the runtime while checking refusal.
    pub(super) fn ensure_runtime<C: gpui_kit::AppContext>(
        &mut self,
        id: &SessionId,
        _cx: &mut C,
    ) -> Result<(), CommandFeedback> {
        self.inner.ensure_session_runtime(id)
    }

    pub(super) fn stop_work(&mut self, id: &SessionId) -> Result<(), CommandFeedback> {
        let result = self.inner.stop_work(id);
        self.step();
        result
    }

    /// Adopt admission while retaining the original clear/rebuild worker jobs.
    pub(super) fn queue_action<C: gpui_kit::AppContext>(
        &mut self,
        id: &SessionId,
        target: super::super::QueueTarget,
        action: super::super::QueueAction,
        cx: &mut C,
    ) -> Result<(), CommandFeedback> {
        let result = self.inner.queue_action(id, target, action, cx);
        self.tick();
        self.adopt(cx);
        result
    }

    pub(super) fn stop_queue_work<C: gpui_kit::AppContext>(
        &mut self,
        id: &SessionId,
        cx: &mut C,
    ) -> Result<(), CommandFeedback> {
        let result = self.inner.stop_queue_work(id, cx);
        self.step();
        result
    }

    pub(super) fn rename<C: gpui_kit::AppContext>(
        &mut self,
        id: &SessionId,
        name: &str,
        _cx: &mut C,
    ) -> Result<(), CommandFeedback> {
        self.inner.set_session_title(id, Some(name.to_owned()))
    }

    pub(super) fn flush_deferred<C: gpui_kit::AppContext>(&mut self, _id: &SessionId, cx: &mut C) {
        self.advance(cx);
    }

    pub(super) fn load_history<C: gpui_kit::AppContext>(&mut self, _id: &SessionId, cx: &mut C) {
        self.advance(cx);
    }

    pub(super) fn detach_typed_client(&mut self) {
        self.inner.suspend_backend_observations();
    }
}
