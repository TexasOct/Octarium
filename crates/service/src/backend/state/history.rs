use super::*;

/// Ordered preview events held after opt-in admission rejected growth.
pub(in crate::backend) struct PendingPreviewLane {
    pub(in crate::backend) events:
        std::collections::VecDeque<(crate::runtime::RuntimeEvent, usize)>,
    pub(in crate::backend) bytes: usize,
}

/// Deferred history reads and the sessions currently refreshing or recovering
/// history from a runtime.
pub(in crate::backend) struct HistoryState {
    pub(in crate::backend) pages: crate::backend::history::pages::PageReaders,
    pub(in crate::backend) history_refresh: std::collections::HashSet<SessionId>,
    pub(in crate::backend) history_recovery: std::collections::HashSet<SessionId>,
    pub(in crate::backend) deferred_history_reads:
        HashMap<SessionId, crate::backend::history::DeferredHistoryRead>,
    /// Exact per-request source identity of accepted history commands.
    pub(in crate::backend) accepted_history_reads:
        HashMap<SessionId, HashMap<String, crate::backend::history::HistoryReadSource>>,
    /// Preview events held after opt-in admission rejected growth. Ordered per
    /// session so a later preview cannot overtake its blocked predecessor.
    pub(in crate::backend) pending_previews: HashMap<SessionId, PendingPreviewLane>,
}
