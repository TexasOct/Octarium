use super::*;

/// Deferred history reads and the sessions currently refreshing or recovering
/// history from a runtime.
pub(in crate::backend) struct HistoryState {
    pub(in crate::backend) history_refresh: std::collections::HashSet<SessionId>,
    pub(in crate::backend) history_recovery: std::collections::HashSet<SessionId>,
    pub(in crate::backend) deferred_history_reads:
        HashMap<SessionId, crate::backend::history::DeferredHistoryRead>,
}
