//! Opt-in bounded poll ownership: configuration, readiness and worker turn.

use std::{num::NonZeroUsize, sync::atomic::Ordering};

use octarium_api::{BackendError, ErrorCode};

use super::{RuntimeAdapter, RuntimeService, poll::PollOutcome, producer_lock_error};

/// Private opt-in state. `unresolved` means the source may have changed since
/// the last exactly-drained bounded poll. A bounded job takes (clears) the
/// reason when it reserves ownership; readiness marked while that job is in
/// flight therefore survives its claim, which only ORs a non-drained result.
pub(super) struct BoundedPollState {
    pub(super) capacity: usize,
    pub(super) unresolved: bool,
    pub(super) failure: Option<BoundedPollFailure>,
}

/// Typed refusal for an enabled bounded poll that cannot deliver a clean batch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BoundedPollFailure {
    Unsupported,
    InvalidMultiplier { multiplier: usize, capacity: usize },
    RuntimePoisoned,
    Overproduced { reserved: usize, actual: usize },
}

impl<A: RuntimeAdapter + 'static> RuntimeService<A> {
    /// Opts this service into bounded poll ownership.
    ///
    /// Refusals leave every field, including the current mode, unchanged. A
    /// successful call configures one record ceiling and resolves on the next
    /// poll; it does not touch the runtime.
    pub fn enable_bounded_poll(&mut self, max_envelopes: NonZeroUsize) -> Result<(), BackendError> {
        if self.retiring {
            return Err(BackendError::new(
                ErrorCode::Stopping,
                "service is retiring",
            ));
        }
        if self.poll_in_flight
            || !self.poll_batch.is_empty()
            || !self.events.is_empty()
            || self.poll_maintenance.is_some()
        {
            return Err(BackendError::new(
                ErrorCode::Busy,
                "poll ownership is either in flight or retained",
            ));
        }
        if self.runtime.is_poisoned() || self.event_wake_exhausted.load(Ordering::SeqCst) {
            return Err(BackendError::new(
                ErrorCode::WorkerFailed,
                "runtime or wake accounting is failed",
            ));
        }
        let producers = self.producers.try_lock().map_err(producer_lock_error)?;
        if producers.broken {
            return Err(BackendError::new(
                ErrorCode::WorkerFailed,
                "producer accounting is broken",
            ));
        }
        if !producers.running.is_empty() || !producers.unclaimed.is_empty() {
            return Err(BackendError::new(
                ErrorCode::Busy,
                "producer accounting is not settled",
            ));
        }
        drop(producers);
        self.bounded_poll = Some(BoundedPollState {
            capacity: max_envelopes.get(),
            unresolved: true,
            failure: None,
        });
        Ok(())
    }

    /// The latest typed bounded refusal, if polling failed.
    pub fn bounded_poll_failure(&self) -> Option<&BoundedPollFailure> {
        self.bounded_poll
            .as_ref()
            .and_then(|state| state.failure.as_ref())
    }

    /// Marks the source as changed without clearing an epoch or a failure.
    pub(super) fn mark_bounded_poll_ready(&mut self) {
        if let Some(state) = self.bounded_poll.as_mut() {
            state.unresolved = true;
        }
    }

    /// Whether an enabled bounded poll has a source reason to run.
    pub(super) fn bounded_poll_ready(&self) -> bool {
        self.bounded_poll.as_ref().is_some_and(|state| {
            state.failure.is_none()
                && (state.unresolved
                    || self.event_wake_epoch.load(Ordering::SeqCst) != self.drained_event_epoch
                    || !self.queue_physical.is_empty()
                    || self
                        .sessions
                        .values()
                        .any(|session| !session.host.pending.is_empty()))
        })
    }

    /// Whether this service still owes bounded output or a maintenance turn.
    ///
    /// Kept separate from readiness: a failure holds the gate open for explicit
    /// re-enable but never authorizes another poll.
    pub(super) fn bounded_drain_gate(&self) -> bool {
        self.bounded_poll.as_ref().is_some_and(|state| {
            state.unresolved
                || state.failure.is_some()
                || self.poll_maintenance.is_some()
                || self.event_wake_epoch.load(Ordering::SeqCst) != self.drained_event_epoch
        })
    }
}

/// One worker-side bounded poll turn. The status batch is preserved exactly as
/// returned by the adapter; overproduction is classified here, never truncated.
pub(super) fn run_bounded_poll<A: RuntimeAdapter>(runtime: &mut A, capacity: usize) -> PollOutcome {
    let Some(bounded) = runtime.bounded_poll() else {
        return PollOutcome::Blocked(BoundedPollFailure::Unsupported);
    };
    let multiplier = bounded.max_envelopes_per_record();
    if multiplier == 0 || multiplier > capacity {
        return PollOutcome::Blocked(BoundedPollFailure::InvalidMultiplier {
            multiplier,
            capacity,
        });
    }
    let quota = capacity / multiplier;
    let reserved = quota * multiplier;
    let batch = bounded.poll_with_status(quota);
    let actual = batch.envelopes.len();
    if actual > reserved {
        return PollOutcome::Bounded {
            batch,
            failure: Some(BoundedPollFailure::Overproduced { reserved, actual }),
        };
    }
    PollOutcome::Bounded {
        batch,
        failure: None,
    }
}
