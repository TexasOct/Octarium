//! Business control lane facade and origin tracking.
use std::sync::atomic::AtomicU64;

mod command;
pub(crate) mod ledger;
mod query;
mod serve;
mod tasks;
mod upload;
pub(crate) mod writer;

#[cfg(test)]
mod tests;

pub(crate) use serve::serve;
pub(crate) use tasks::{BUSINESS_THREADS, IPC_BLOCKING_THREADS, IpcTasks};

/// Distinguishes connections that both number their requests from one.
static NEXT_ORIGIN: AtomicU64 = AtomicU64::new(1);
