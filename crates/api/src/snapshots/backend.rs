//! Whole-backend snapshot and subscription payload.
use std::sync::Arc;

use super::{registry::RegistrySnapshot, session::SessionSnapshot};
use crate::{
    events::Subscription,
    identity::{EventCursor, RuntimeLease},
};

#[derive(Clone, Debug)]
pub struct BackendSnapshot {
    pub terminal_agents: crate::terminal_agents::TerminalAgentStates,
    pub queue_recoveries: Vec<crate::commands::QueueRecoverySnapshot>,
    pub cursor: EventCursor,
    pub registry: RegistrySnapshot,
    /// Immutable versions shared by bootstrap, events and retained clients.
    pub sessions: Vec<Arc<SessionSnapshot>>,
}
#[derive(Clone, Debug)]
pub struct ReleaseProgress {
    pub pending: Vec<RuntimeLease>,
    pub released: Vec<RuntimeLease>,
    pub failures: Vec<crate::BackendError>,
}
pub struct SnapshotSubscription {
    pub snapshot: BackendSnapshot,
    pub subscription: Subscription<crate::events::BackendEvent>,
}
