//! Observation-only session facts. No transcript, preview, draft or operation authority.
use octarium_api::snapshots::SessionSnapshot;
use serde::{Deserialize, Serialize};

use crate::{catalog::WireRuntimeState, ids::WireSessionKey};

/// Deliberately excludes free-form runtime failure details and display strings.
/// A large message, name, or failure reason cannot enlarge this observation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WireSessionMetadata {
    pub key: WireSessionKey,
    pub revision: u64,
    pub generation: Option<u64>,
    pub last_activity: u64,
    pub unread_activity: bool,
    pub runtime: WireRuntimeState,
}

impl From<&SessionSnapshot> for WireSessionMetadata {
    fn from(value: &SessionSnapshot) -> Self {
        Self {
            key: WireSessionKey::from(&value.key),
            revision: value.revision,
            generation: value.generation,
            last_activity: value.summary.last_activity,
            unread_activity: value.summary.unread_activity,
            runtime: match &value.runtime {
                octarium_domain::RuntimeState::Crashed { .. } => WireRuntimeState::Crashed {
                    reason: String::new(),
                },
                runtime => WireRuntimeState::from(runtime),
            },
        }
    }
}
