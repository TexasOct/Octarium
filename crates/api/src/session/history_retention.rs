//! Retention shared by clients and the service for saved-history readers.
//!
//! The client cache holds encoded pages; the service registry holds reader
//! handles. Their payload and cursor budgets stay local because they measure
//! different things. Session cardinality, concurrent reader count and idle
//! lifetime are the same observation policy on both sides, so they live here
//! rather than in two crates that can drift.

use std::time::Duration;

/// One retention policy for saved-history readers at the transport boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HistoryRetention {
    /// Sessions allowed to keep a reader or encoded page cache alive.
    pub sessions: usize,
    /// Concurrent page reads a client or worker may issue.
    pub concurrent_reads: usize,
    /// Idle lifetime for a cached reader or encoded page.
    pub ttl: Duration,
}

pub const HISTORY_RETENTION: HistoryRetention = HistoryRetention {
    sessions: 32,
    concurrent_reads: 4,
    ttl: Duration::from_secs(120),
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retention_policy_is_one_shared_observation_budget() {
        assert_eq!(HISTORY_RETENTION.sessions, 32);
        assert_eq!(HISTORY_RETENTION.concurrent_reads, 4);
        assert_eq!(HISTORY_RETENTION.ttl, Duration::from_secs(120));
    }
}
