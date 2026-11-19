//! One-shot arbitration between a bounded dispatch commitment and withdrawal.
//!
//! This gate carries no session, registry, service or native execution authority.
//! A caller must obtain those independently and retain their exact fences through
//! the callback. The trusted reserved-prompt dispatcher uses this gate around
//! one bounded send; ordinary prompt scheduling does not derive authority here.

use std::sync::{
    Arc,
    atomic::{AtomicU8, Ordering},
};

#[cfg(test)]
mod tests;

const READY: u8 = 0;
const COMMITTING: u8 = 1;
const REVOKED: u8 = 2;
const REVOCATION_BIT: u8 = REVOKED;

/// The result of withdrawing one original dispatch commitment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DispatchRevocation {
    /// No callback can enter, and no admitted callback remains in flight.
    Quiescent,
    /// Entry is permanently denied, but a callback admitted before withdrawal
    /// has not returned. This is not cancellation or physical-drain evidence.
    InFlight,
}

/// The original commitment was withdrawn before entry. Consuming a permit never
/// grants a replacement permit, including when its callback returns an error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DispatchRevoked;

impl std::fmt::Display for DispatchRevoked {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("original runtime dispatch was revoked")
    }
}

impl std::error::Error for DispatchRevoked {}

/// Retained withdrawal ownership for one original dispatch. Dropping it revokes
/// unused authority without waiting for an already admitted callback.
///
/// Neither this type nor its permit can be cloned, reset or serialized. Sharing
/// the owner through an `Arc` does not create a second commitment.
#[derive(Debug)]
pub struct RuntimeDispatchOwner(Arc<AtomicU8>);

/// A single consuming entry into the original bounded commitment callback.
/// This is arbitration, not a runtime lease or a durable dispatch winner.
#[derive(Debug)]
pub struct RuntimeDispatchPermit(Arc<AtomicU8>);

impl RuntimeDispatchOwner {
    /// Allocate an independent one-shot gate. This performs no runtime work and
    /// cannot establish any session, membership or native acceptance facts.
    pub fn pair() -> (Self, RuntimeDispatchPermit) {
        let state = Arc::new(AtomicU8::new(READY));
        (Self(state.clone()), RuntimeDispatchPermit(state))
    }

    /// Withdraw without locks, callbacks, retries or waiting for the runtime.
    ///
    /// Callback entry and withdrawal share one atomic ordering point. An entry
    /// that won first may finish; callers must retain its producer custody and
    /// must not interpret `InFlight` as a completed close/release. A later call
    /// reports `Quiescent` only after that callback has returned (or unwound).
    pub fn revoke(&self) -> DispatchRevocation {
        revoke(&self.0)
    }
}

impl RuntimeDispatchPermit {
    /// Consume this permit, invoking the callback at most once if entry wins
    /// before withdrawal. An error returned by the callback is still consumed.
    ///
    /// The callback must be synchronous, bounded and nonblocking. Acquire any
    /// runtime mutex and perform blocking registry validation *before* entry,
    /// then keep those guards through the callback. Do not acquire locks, wait
    /// for IO, re-enter the owning service or run physical stop here.
    ///
    /// Entry is the commitment linearization point, not native acceptance. Even
    /// an admitted callback may refuse delivery; no result authorizes a retry.
    pub fn commit<T>(self, callback: impl FnOnce() -> T) -> Result<T, DispatchRevoked> {
        self.0
            .compare_exchange(READY, COMMITTING, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| DispatchRevoked)?;
        let _completion = CommitGuard(&self.0);
        Ok(callback())
    }
}

fn revoke(state: &AtomicU8) -> DispatchRevocation {
    let previous = state.fetch_or(REVOCATION_BIT, Ordering::AcqRel);
    if previous & COMMITTING != 0 {
        DispatchRevocation::InFlight
    } else {
        DispatchRevocation::Quiescent
    }
}

impl Drop for RuntimeDispatchOwner {
    fn drop(&mut self) {
        revoke(&self.0);
    }
}

impl Drop for RuntimeDispatchPermit {
    fn drop(&mut self) {
        revoke(&self.0);
    }
}

struct CommitGuard<'a>(&'a AtomicU8);

impl Drop for CommitGuard<'_> {
    fn drop(&mut self) {
        // Normal return and unwind both terminate this allocation permanently.
        self.0.store(REVOKED, Ordering::Release);
    }
}
