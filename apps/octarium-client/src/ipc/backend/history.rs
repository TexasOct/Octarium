//! Saved-history presentation demand and status.
//!
//! Pages and cursors are owned by `octarium_ui_sessions::controller::history`.
//! The client only carries the UI demand and the published row status.

use octarium_api::ErrorCode;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryDemand {
    Tail,
    Older,
    Newer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryLoad {
    NotLoaded,
    Ready,
    LoadingTail,
    LoadingOlder,
    LoadingNewer,
    Failed(ErrorCode),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryStatus {
    pub load: HistoryLoad,
    pub stale: bool,
    pub pages: usize,
    pub has_older: bool,
    /// Retained newer history exists below the window, or the tail was retired.
    pub has_newer: bool,
    /// Retained encoded page payload only, not decoded heap, caller-held pages or RSS.
    pub cached_bytes: usize,
    /// Content revision; changes when the paging owner installs a page or jumps.
    pub cache_revision: u64,
    /// Opening incarnation; stable across older pages.
    pub reader_revision: u64,
}
