use serde::{Deserialize, Serialize};
use std::{num::NonZeroUsize, time::Duration};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Capabilities {
    pub sessions: bool,
    pub settings: bool,
    pub extensions: bool,
    pub files: bool,
    pub file_save: bool,
    pub workspace_registry: bool,
    pub request_capacity: NonZeroUsize,
    pub subscription_capacity: NonZeroUsize,
    pub lifetime: LocalLifetimePolicy,
}
/// Observation teardown has no execution effect. Product close requires preparation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LocalLifetimePolicy {
    pub idle_grace: Duration,
    pub stop_timeout: Duration,
    pub settings_deadline: Duration,
    pub persistence_coalescing: Duration,
    pub finalization_deadline: Duration,
}
impl LocalLifetimePolicy {
    /// Existing desktop policy; durations are not remote retention settings.
    pub fn desktop() -> Self {
        Self {
            idle_grace: Duration::from_secs(5),
            stop_timeout: Duration::from_millis(750),
            settings_deadline: Duration::from_secs(30),
            persistence_coalescing: Duration::from_millis(300),
            finalization_deadline: Duration::from_secs(2),
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum CloseDecision {
    StopAndClose,
    Cancel,
}
