//! Resources tied to one IPC control connection and their shared shutdown order.
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use octarium_protocol::{OperationResult, Outcome};
use octarium_sync::PoisonExt;

use super::{Invalidation, PendingCalls, Reply, SubscriptionFrame, SubscriptionQueue};
use crate::ipc::pty::output::OutputScopes;

#[derive(Default)]
pub(super) struct ControlLane {
    first_failure: Mutex<Option<Invalidation>>,
    pub(super) pending_calls: Mutex<PendingCalls>,
    pub(super) subscriptions: Mutex<HashMap<u64, Arc<SubscriptionQueue>>>,
    pub(super) output_scopes: OutputScopes,
}

impl ControlLane {
    pub(super) fn first_failure(&self) -> Option<Invalidation> {
        self.first_failure.lock_or_recover().clone()
    }

    /// Fence new writes without notifying anyone while the writer lock is held.
    pub(super) fn record_first_failure(&self, failure: Invalidation) -> Invalidation {
        self.first_failure
            .lock_or_recover()
            .get_or_insert(failure)
            .clone()
    }

    pub(super) fn invalidate(&self, failure: Invalidation) {
        let failure = self.record_first_failure(failure);
        // Serialize reader and writer teardown. All inboxes must be revoked and
        // pending calls settled before a PTY callback can observe the failure.
        let mut pending = self.pending_calls.lock_or_recover();
        let wakes = self.output_scopes.revoke_all_deferred(&failure.detail);
        for (id, call) in pending.drain() {
            let _ = call.sender.send(Reply::Result(OperationResult::new(
                id,
                Outcome::unknown(failure.detail.clone()),
            )));
        }
        let queues: Vec<_> = self
            .subscriptions
            .lock_or_recover()
            .drain()
            .map(|(_, queue)| queue)
            .collect();
        for queue in queues {
            queue.push(SubscriptionFrame::Closed(failure.detail.clone()));
        }
        drop(pending);
        for wake in wakes {
            wake();
        }
    }
}
