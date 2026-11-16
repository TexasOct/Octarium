//! Bounded admission: the binding/source leases, quota reservation and the
//! structured refusal a caller retries or reports.
use std::{
    fmt,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
        mpsc::TrySendError,
    },
};

use super::{LIVE_BINDINGS, RETAINED_SOURCE};

/// Non-blocking admission errors. `Backpressured` means "retry later with a
/// fresh attempt"; `WorkerUnavailable` means the worker channel is gone and
/// retrying cannot succeed; nothing was admitted in either case.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SyntaxAdmissionError {
    Closed,
    BindingsExhausted { limit: usize },
    SourceBudget { retained: usize, limit: usize },
    ReceiptsExhausted { limit: usize },
    Backpressured(String),
    WorkerUnavailable(String),
}

impl fmt::Display for SyntaxAdmissionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Closed => write!(formatter, "syntax binding is closed"),
            Self::BindingsExhausted { limit } => write!(
                formatter,
                "syntax service holds {limit} live bindings; close one before opening another"
            ),
            Self::SourceBudget { retained, limit } => write!(
                formatter,
                "syntax service retains {retained} source bytes; the budget is {limit}; close a binding or submit a smaller source"
            ),
            Self::ReceiptsExhausted { limit } => write!(
                formatter,
                "syntax service has {limit} unclaimed resource receipts; claim them before another resource action"
            ),
            Self::Backpressured(error) => {
                write!(formatter, "syntax worker is busy; retry later: {error}")
            }
            Self::WorkerUnavailable(error) => {
                write!(formatter, "syntax worker is unavailable: {error}")
            }
        }
    }
}

/// One submitted source generation counted from reservation until its last
/// holder drops it.
pub(super) type SourceTicket = Arc<SourceLease>;
/// One live-binding slot, shared by the foreground binding and the worker state.
pub(super) type BindingTicket = Arc<BindingLease>;

pub(super) struct SourceLease {
    retained: Arc<AtomicUsize>,
    bytes: usize,
}

impl Drop for SourceLease {
    fn drop(&mut self) {
        self.retained.fetch_sub(self.bytes, Ordering::AcqRel);
    }
}

pub(super) struct BindingLease {
    live: Arc<AtomicUsize>,
}

impl Drop for BindingLease {
    fn drop(&mut self) {
        self.live.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Reserves `bytes` of the retained-source budget and returns the lease that
/// keeps them counted until every holder drops it.
pub(super) fn reserve_source(
    retained: &Arc<AtomicUsize>,
    bytes: usize,
) -> Result<SourceTicket, SyntaxAdmissionError> {
    let mut current = retained.load(Ordering::Acquire);
    loop {
        let next = current.saturating_add(bytes);
        if next > RETAINED_SOURCE {
            return Err(SyntaxAdmissionError::SourceBudget {
                retained: current,
                limit: RETAINED_SOURCE,
            });
        }
        match retained.compare_exchange_weak(current, next, Ordering::AcqRel, Ordering::Acquire) {
            Ok(_) => break,
            Err(actual) => current = actual,
        }
    }
    Ok(Arc::new(SourceLease {
        retained: retained.clone(),
        bytes,
    }))
}

/// Reserves one live-binding slot and returns the lease the foreground binding
/// and the worker state hold alike.
pub(super) fn reserve_binding(
    live: &Arc<AtomicUsize>,
) -> Result<BindingTicket, SyntaxAdmissionError> {
    let mut current = live.load(Ordering::Acquire);
    loop {
        if current >= LIVE_BINDINGS {
            return Err(SyntaxAdmissionError::BindingsExhausted {
                limit: LIVE_BINDINGS,
            });
        }
        match live.compare_exchange_weak(current, current + 1, Ordering::AcqRel, Ordering::Acquire)
        {
            Ok(_) => break,
            Err(actual) => current = actual,
        }
    }
    Ok(Arc::new(BindingLease { live: live.clone() }))
}

/// The refusal for a command that could not be handed to the worker.
pub(super) fn admission_error<T>(error: TrySendError<T>) -> SyntaxAdmissionError {
    match error {
        TrySendError::Full(_) => {
            SyntaxAdmissionError::Backpressured("syntax command queue is full".into())
        }
        TrySendError::Disconnected(_) => {
            SyntaxAdmissionError::WorkerUnavailable("syntax worker channel disconnected".into())
        }
    }
}
