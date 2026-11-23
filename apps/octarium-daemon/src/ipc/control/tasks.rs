//! Admission limits for IPC work submitted to the daemon's Tokio runtime.
use std::{sync::Arc, time::Duration};

use octarium_wire::error::{WireBackendError, WireErrorCode};
use tokio::{
    runtime::Handle,
    sync::{OwnedSemaphorePermit, Semaphore, oneshot},
};

use super::{command::CommandJob, ledger::ATTACH_TIMEOUT, query::QueryJob};
use crate::backend::state::{DaemonState, OperationActivity};

pub(crate) const BUSINESS_THREADS: usize = 4;
const BUSINESS_CAPACITY: usize = BUSINESS_THREADS + 128;
// Parked commands share the business budget but cannot consume its last slots.
const COMMAND_CAPACITY: usize = BUSINESS_CAPACITY - BUSINESS_THREADS;
const QUERY_THREADS: usize = 4;
const QUERY_CAPACITY: usize = 64;
const ATTACH_THREADS: usize = 2;
const ATTACH_CAPACITY: usize = 64;
const ROUTE_THREADS: usize = 2;
const STREAM_SETUP_THREADS: usize = 2;
const ORIGIN_THREADS: usize = 1;
/// Budget each blocking class separately within the daemon runtime.
pub(crate) const IPC_BLOCKING_THREADS: usize = BUSINESS_THREADS
    + QUERY_THREADS
    + ATTACH_THREADS
    + ROUTE_THREADS
    + STREAM_SETUP_THREADS
    + ORIGIN_THREADS
    + crate::ipc::streams::STREAM_STEP_THREADS;

#[derive(Clone)]
pub(crate) struct IpcTasks {
    runtime: Handle,
    business: Arc<Semaphore>,
    business_blocking: Arc<Semaphore>,
    commands: Arc<Semaphore>,
    query: Arc<Semaphore>,
    query_blocking: Arc<Semaphore>,
    attached: Arc<Semaphore>,
    attach_blocking: Arc<Semaphore>,
    route_blocking: Arc<Semaphore>,
    stream_setup_blocking: Arc<Semaphore>,
    origin_blocking: Arc<Semaphore>,
}

impl IpcTasks {
    pub(crate) fn new(runtime: Handle) -> Self {
        Self {
            runtime,
            business: Arc::new(Semaphore::new(BUSINESS_CAPACITY)),
            business_blocking: Arc::new(Semaphore::new(BUSINESS_THREADS)),
            commands: Arc::new(Semaphore::new(COMMAND_CAPACITY)),
            query: Arc::new(Semaphore::new(QUERY_CAPACITY)),
            query_blocking: Arc::new(Semaphore::new(QUERY_THREADS)),
            attached: Arc::new(Semaphore::new(ATTACH_CAPACITY)),
            attach_blocking: Arc::new(Semaphore::new(ATTACH_THREADS)),
            route_blocking: Arc::new(Semaphore::new(ROUTE_THREADS)),
            stream_setup_blocking: Arc::new(Semaphore::new(STREAM_SETUP_THREADS)),
            origin_blocking: Arc::new(Semaphore::new(ORIGIN_THREADS)),
        }
    }

    // Transitional seam for synchronous frame decoding/routing. A lane waits
    // for each turn, so it cannot enqueue unbounded work behind a slow peer.
    pub(super) async fn route<T: Send + 'static>(
        &self,
        job: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, tokio::task::JoinError> {
        run_blocking(self.route_blocking.clone(), job).await
    }

    // A legacy stream bootstrap can serialize and send a large snapshot. It
    // must not consume the permits used to decode and admit normal requests.
    pub(super) async fn stream_setup<T: Send + 'static>(
        &self,
        job: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, tokio::task::JoinError> {
        run_blocking(self.stream_setup_blocking.clone(), job).await
    }

    pub(super) async fn origin(
        &self,
        job: impl FnOnce() + Send + 'static,
    ) -> Result<(), tokio::task::JoinError> {
        run_blocking(self.origin_blocking.clone(), job).await
    }

    pub(super) fn business(
        &self,
        state: &Arc<DaemonState>,
        job: impl FnOnce() + Send + 'static,
    ) -> Result<(), WireBackendError> {
        let activity = state.track_operation()?;
        let slot = self.business_slot()?;
        let blocking = self.business_blocking.clone();
        self.runtime.spawn(async move {
            let _ = run_blocking(blocking, move || {
                let (_slot, _activity) = (slot, activity);
                job();
            })
            .await;
        });
        Ok(())
    }

    fn business_slot(&self) -> Result<OwnedSemaphorePermit, WireBackendError> {
        self.business.clone().try_acquire_owned().map_err(|_| {
            WireBackendError::new(
                WireErrorCode::QueueFull,
                "the daemon execution queue is full; retry later",
            )
        })
    }

    pub(super) fn command(&self, job: CommandJob) -> Result<(), WireBackendError> {
        let activity = job.state.track_operation()?;
        let command = self.commands.clone().try_acquire_owned().map_err(|_| {
            WireBackendError::new(
                WireErrorCode::QueueFull,
                "the daemon command queue is full; retry later",
            )
        })?;
        let activity = CommandActivity {
            _operation: activity,
            _command: command,
            _business: self.business_slot()?,
        };
        self.runtime
            .spawn(job.run(self.business_blocking.clone(), activity));
        Ok(())
    }

    pub(super) fn query(&self, job: QueryJob) -> Result<(), WireBackendError> {
        let activity = job.state().track_operation()?;
        let slot = self.query.clone().try_acquire_owned().map_err(|_| {
            WireBackendError::new(
                WireErrorCode::QueueFull,
                "the daemon query queue is full; retry later",
            )
        })?;
        let blocking = self.query_blocking.clone();
        self.runtime.spawn(job.run(blocking, slot, activity));
        Ok(())
    }

    pub(super) fn attach(
        &self,
        receiver: oneshot::Receiver<serde_json::Value>,
        reply: impl FnOnce(Option<serde_json::Value>) + Send + 'static,
    ) -> bool {
        let Ok(slot) = self.attached.clone().try_acquire_owned() else {
            return false;
        };
        let blocking = self.attach_blocking.clone();
        self.runtime.spawn(async move {
            let outcome = wait_for_attach(receiver, ATTACH_TIMEOUT).await;
            let _ = run_blocking(blocking, move || {
                let _slot = slot;
                reply(outcome);
            })
            .await;
        });
        true
    }
}

// Keep both admission permits and shutdown custody until delivery, including
// while the command future is parked without a blocking worker.
pub(super) struct CommandActivity {
    _operation: OperationActivity,
    _command: OwnedSemaphorePermit,
    _business: OwnedSemaphorePermit,
}

async fn wait_for_attach(
    receiver: oneshot::Receiver<serde_json::Value>,
    timeout: Duration,
) -> Option<serde_json::Value> {
    tokio::time::timeout(timeout, receiver).await.ok()?.ok()
}

// Acquire before submitting to Tokio: its blocking queue is unbounded, and
// one class must never occupy the threads reserved for another class.
pub(super) async fn run_blocking<T: Send + 'static>(
    slots: Arc<Semaphore>,
    job: impl FnOnce() -> T + Send + 'static,
) -> Result<T, tokio::task::JoinError> {
    let permit = slots
        .acquire_owned()
        .await
        .expect("IPC semaphore is never closed");
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        job()
    })
    .await
}

#[cfg(test)]
mod tests;
