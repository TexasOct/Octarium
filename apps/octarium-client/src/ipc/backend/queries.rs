//! Bounded client-side query scheduling. Projected session snapshots must not
//! wait behind discovery, history loading or other deferred backend reads.
//! Transport work stays off the UI thread; commands retain their ordered lane.
use std::{num::NonZeroUsize, sync::Arc};

use super::*;

pub(super) struct Queries {
    deferred: RequestQueue<Query, QueryResult>,
    snapshots: RequestQueue<Query, QueryResult>,
}

impl Queries {
    pub(super) fn start(
        sequence: RequestSequence,
        capacity: NonZeroUsize,
        execute: impl Fn(u64, &Query) -> Result<QueryResult, BackendError> + Send + Sync + 'static,
    ) -> Result<Self, RemoteError> {
        let execute = Arc::new(execute);
        // Both lanes retain the connection's request namespace so cancellation
        // and remote result correlation still address the original operation.
        let (deferred, receiver) = RequestQueue::bounded_with_sequence(sequence.clone(), capacity);
        let deferred_execute = execute.clone();
        spawn_worker("octarium-client-query", move || {
            run(receiver, deferred_execute)
        })?;
        let (snapshots, receiver) = RequestQueue::bounded_with_sequence(sequence, capacity);
        spawn_worker("octarium-client-snapshot-query", move || {
            run(receiver, execute)
        })?;
        Ok(Self {
            deferred,
            snapshots,
        })
    }

    pub(super) fn submit(&self, query: Query) -> Result<RequestHandle<QueryResult>, BackendError> {
        match query {
            Query::Session { .. } => self.snapshots.submit(query),
            _ => self.deferred.submit(query),
        }
    }
}

fn run(
    receiver: RequestReceiver<Query, QueryResult>,
    execute: Arc<impl Fn(u64, &Query) -> Result<QueryResult, BackendError> + Send + Sync>,
) {
    loop {
        let request = match receiver.recv_timeout(WORKER_IDLE) {
            Ok(request) => request,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
        };
        if !matches!(request.completion.begin_execution(), Ok(true)) {
            continue;
        }
        let sequence = request.completion.id().sequence;
        let result = execute(sequence, &request.payload);
        let _ = request.completion.complete(result);
    }
}

#[cfg(test)]
mod tests;
