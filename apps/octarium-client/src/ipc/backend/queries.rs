//! Bounded client-side query scheduling. Projected session snapshots must not
//! wait behind discovery, history loading or other deferred backend reads.
//! Transport work stays off the UI thread; commands retain their ordered lane.
use std::{future::Future, num::NonZeroUsize, pin::Pin, sync::Arc};

use tokio::sync::Notify;

use super::*;

pub(super) type AsyncQueryExecutor = Arc<
    dyn Fn(u64, Query) -> Pin<Box<dyn Future<Output = Result<QueryResult, BackendError>> + Send>>
        + Send
        + Sync,
>;

pub(super) struct Queries {
    deferred: RequestQueue<Query, QueryResult>,
    deferred_notify: Arc<Notify>,
    snapshots: RequestQueue<Query, QueryResult>,
    snapshots_notify: Arc<Notify>,
}

impl Queries {
    #[cfg(test)]
    pub(super) fn start(
        sequence: RequestSequence,
        capacity: NonZeroUsize,
        execute: impl Fn(u64, &Query) -> Result<QueryResult, BackendError> + Send + Sync + 'static,
    ) -> Result<Self, RemoteError> {
        let execute = Arc::new(execute);
        Self::start_async(
            sequence,
            capacity,
            Arc::new(move |seq, query| {
                let execute = execute.clone();
                Box::pin(async move {
                    crate::async_runtime::spawn_blocking(move || execute(seq, &query))
                        .await
                        .unwrap_or_else(|e| {
                            Err(BackendError::new(ErrorCode::WorkerFailed, e.to_string()))
                        })
                })
            }),
        )
    }

    pub(super) fn start_async(
        sequence: RequestSequence,
        capacity: NonZeroUsize,
        execute: AsyncQueryExecutor,
    ) -> Result<Self, RemoteError> {
        // Both lanes retain the connection's request namespace so cancellation
        // and remote result correlation still address the original operation.
        let (deferred, deferred_rx) =
            RequestQueue::bounded_with_sequence(sequence.clone(), capacity);
        let deferred_notify = Arc::new(Notify::new());
        let deferred_task_notify = deferred_notify.clone();
        let deferred_execute = execute.clone();
        crate::async_runtime::spawn(async move {
            run_async(deferred_rx, deferred_task_notify, deferred_execute).await;
        });

        let (snapshots, snapshots_rx) = RequestQueue::bounded_with_sequence(sequence, capacity);
        let snapshots_notify = Arc::new(Notify::new());
        let snapshots_task_notify = snapshots_notify.clone();
        crate::async_runtime::spawn(async move {
            run_async(snapshots_rx, snapshots_task_notify, execute).await;
        });

        Ok(Self {
            deferred,
            deferred_notify,
            snapshots,
            snapshots_notify,
        })
    }

    pub(super) fn submit(&self, query: Query) -> Result<RequestHandle<QueryResult>, BackendError> {
        match query {
            Query::Session { .. } => {
                let handle = self.snapshots.submit(query)?;
                self.snapshots_notify.notify_one();
                Ok(handle)
            }
            _ => {
                let handle = self.deferred.submit(query)?;
                self.deferred_notify.notify_one();
                Ok(handle)
            }
        }
    }
}

async fn run_async(
    receiver: RequestReceiver<Query, QueryResult>,
    notify: Arc<Notify>,
    execute: AsyncQueryExecutor,
) {
    let mut in_flight = tokio::task::JoinSet::new();
    let mut disconnected = false;
    loop {
        while !disconnected {
            match receiver.try_recv() {
                Ok(request) => {
                    if !matches!(request.completion.begin_execution(), Ok(true)) {
                        continue;
                    }
                    let sequence = request.completion.id().sequence;
                    let execute = execute.clone();
                    in_flight.spawn(async move {
                        let result = execute(sequence, request.payload).await;
                        let _ = request.completion.complete(result);
                    });
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => disconnected = true,
            }
        }
        if disconnected && in_flight.is_empty() {
            return;
        }
        if in_flight.is_empty() {
            tokio::select! {
                _ = notify.notified(), if !disconnected => {}
                _ = tokio::time::sleep(WORKER_IDLE) => {}
            }
        } else {
            tokio::select! {
                _ = notify.notified(), if !disconnected => {}
                _ = in_flight.join_next() => {}
            }
        }
    }
}

#[cfg(test)]
mod tests;
