//! Pure client presentation policy shared by toolkit adapters. Execution
//! admission and receipts remain Backend-owned; these facts grant no authority.
use octarium_domain::{RuntimeState, session::DraftMode};

use crate::{commands::PromptMode, snapshots::InputCapabilities};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SessionDelivery {
    slot: DraftMode,
    mode: Option<PromptMode>,
    sendable: bool,
}
impl SessionDelivery {
    pub fn slot(self) -> DraftMode {
        self.slot
    }
    pub fn mode(self) -> Option<PromptMode> {
        self.mode
    }
    pub fn sendable(self) -> bool {
        self.sendable
    }
}

/// Resolve editor slot and implemented operation from observed capabilities.
/// Unknown capabilities never enable optional queue operations.
pub fn session_delivery(
    state: &RuntimeState,
    requested: DraftMode,
    capabilities: Option<InputCapabilities>,
    pending_follow_up: bool,
    blocked: bool,
) -> SessionDelivery {
    let active = state.blocks_archive() && !matches!(state, RuntimeState::Starting);
    let capabilities = capabilities.unwrap_or_default();
    let slot = if pending_follow_up && capabilities.queue_follow_up {
        DraftMode::FollowUp
    } else if !active {
        DraftMode::Prompt
    } else {
        match requested {
            DraftMode::FollowUp if capabilities.queue_follow_up => DraftMode::FollowUp,
            DraftMode::Steer if capabilities.queue_steering => DraftMode::Steer,
            _ if capabilities.queue_follow_up => DraftMode::FollowUp,
            _ if capabilities.queue_steering => DraftMode::Steer,
            _ => DraftMode::Prompt,
        }
    };
    let mode = if active && slot == DraftMode::Prompt {
        None
    } else {
        Some(match slot {
            DraftMode::Prompt => PromptMode::Prompt,
            DraftMode::Steer => PromptMode::Steer,
            DraftMode::FollowUp => PromptMode::FollowUp,
        })
    };
    SessionDelivery {
        slot,
        mode,
        sendable: mode.is_some() && !blocked && !matches!(state, RuntimeState::Stopping),
    }
}
