//! Backend identity and capability advertisement.
//!
//! `octarium-api` owns these concepts but cannot serialize them (`NonZeroUsize`,
//! `Duration`), so the wire mirror lives here and each side maps explicitly.
//! Field names are the wire names; renaming one is a protocol change.
use serde::{Deserialize, Serialize};

use crate::handshake::Epoch;
/// Operation a daemon answers before any workspace is admitted.
pub const OPERATION_BACKEND_INFO: &str = "backend.info";
/// What a daemon is, for this service lifetime.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct BackendInfo {
    pub backend_id: String,
    pub epoch: Epoch,
    pub capabilities: Capabilities,
}
/// Which product areas this backend serves.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Capabilities {
    pub sessions: bool,
    pub settings: bool,
    pub extensions: bool,
    pub files: bool,
    pub file_save: bool,
    pub workspace_registry: bool,
    pub request_capacity: u32,
    pub subscription_capacity: u32,
    pub lifetime: LifetimePolicy,
}
/// Retention timings, in milliseconds so a duration survives the wire.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct LifetimePolicy {
    pub idle_grace_ms: u64,
    pub stop_timeout_ms: u64,
    pub settings_deadline_ms: u64,
    pub persistence_coalescing_ms: u64,
    pub finalization_deadline_ms: u64,
}
