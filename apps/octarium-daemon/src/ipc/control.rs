//! Business control lane facade: origin tracking, duplicate-waiter bounds and sub-modules.
use std::sync::atomic::{AtomicU64, AtomicUsize};

pub(crate) mod ledger;
mod serve;
mod upload;
pub(crate) mod writer;

#[cfg(test)]
mod tests;

pub(crate) use serve::serve;

/// Distinguishes connections that both number their requests from one.
static NEXT_ORIGIN: AtomicU64 = AtomicU64::new(1);
/// Concurrent duplicate waiters across this daemon.
const MAX_ATTACH_WAITERS: usize = 64;
static ATTACH_WAITERS: AtomicUsize = AtomicUsize::new(0);
