//! One delivery decision for the editor binding, Send and controller admission.
//! Missing profile evidence never grants an optional queue operation.
use octarium_api::{commands::PromptMode, snapshots::InputCapabilities};
use octarium_domain::{RuntimeState, session::DraftMode};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Delivery {
    pub(crate) slot: DraftMode,
    /// Implemented operation; original request ownership is still Backend's.
    pub(crate) mode: Option<PromptMode>,
    pub(crate) sendable: bool,
}

pub(crate) fn resolve(
    state: &RuntimeState,
    requested: DraftMode,
    capabilities: Option<InputCapabilities>,
    pending_follow_up: bool,
    blocked: bool,
) -> Delivery {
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
    Delivery {
        slot,
        mode,
        sendable: mode.is_some() && !blocked && !matches!(state, RuntimeState::Stopping),
    }
}

pub(crate) fn input_error_message(
    error: octarium_domain::session::prompt::PromptInputError,
) -> crate::i18n::message::MessageId {
    use octarium_domain::session::prompt::PromptInputError;

    use crate::i18n::message::MessageId;
    match error {
        PromptInputError::ImagesUnsupported => MessageId::SessionImagesUnavailable,
        PromptInputError::ContentTooLarge => MessageId::SessionInputTooLarge,
        PromptInputError::DiscoveryRequired => MessageId::SessionImagesConnect,
        PromptInputError::CommandTargetInvalid => MessageId::SessionCommandTargetInvalid,
        PromptInputError::CommandTargetUnsupported => MessageId::SessionCommandTargetUnsupported,
        PromptInputError::CommandUnavailable => MessageId::SessionCommandUnavailable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_delivery_uses_only_implemented_capabilities() {
        for state in [
            RuntimeState::Dormant,
            RuntimeState::Starting,
            RuntimeState::Idle,
            RuntimeState::Running,
            RuntimeState::WaitingForInput,
            RuntimeState::Retrying,
            RuntimeState::Compacting,
            RuntimeState::Stopping,
            RuntimeState::Crashed {
                reason: "closed".into(),
            },
        ] {
            for steer in [false, true] {
                for follow_up in [false, true] {
                    for requested in [DraftMode::Steer, DraftMode::FollowUp] {
                        for blocked in [false, true] {
                            let result = resolve(
                                &state,
                                requested,
                                Some(InputCapabilities::new(steer, follow_up, false)),
                                false,
                                blocked,
                            );
                            if blocked || state == RuntimeState::Stopping {
                                assert!(!result.sendable);
                            } else if !state.blocks_archive() || state == RuntimeState::Starting {
                                assert_eq!(result.slot, DraftMode::Prompt);
                                assert_eq!(result.mode, Some(PromptMode::Prompt));
                            } else {
                                assert_eq!(result.mode.is_some(), steer || follow_up);
                                if let Some(mode) = result.mode {
                                    assert!(
                                        matches!(mode, PromptMode::Steer) && steer
                                            || matches!(mode, PromptMode::FollowUp) && follow_up
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn idle_host_owned_pending_input_remains_in_the_follow_up_lane() {
        let caps = Some(InputCapabilities::new(false, true, false));
        assert_eq!(
            resolve(&RuntimeState::Idle, DraftMode::Steer, caps, true, false).mode,
            Some(PromptMode::FollowUp)
        );
        assert_eq!(
            resolve(&RuntimeState::Idle, DraftMode::Steer, caps, false, false).mode,
            Some(PromptMode::Prompt)
        );
        assert_eq!(
            resolve(&RuntimeState::Idle, DraftMode::Steer, None, true, false).mode,
            Some(PromptMode::Prompt)
        );
        assert!(!resolve(&RuntimeState::Stopping, DraftMode::Steer, caps, true, false).sendable);
    }

    #[test]
    fn follow_up_only_agents_never_steer_and_unknown_never_queues() {
        assert_eq!(
            resolve(
                &RuntimeState::Running,
                DraftMode::Steer,
                Some(InputCapabilities::new(false, true, false)),
                false,
                false
            ),
            Delivery {
                slot: DraftMode::FollowUp,
                mode: Some(PromptMode::FollowUp),
                sendable: true
            }
        );
        assert_eq!(
            resolve(&RuntimeState::Running, DraftMode::Steer, None, false, false),
            Delivery {
                slot: DraftMode::Prompt,
                mode: None,
                sendable: false
            }
        );
    }
}
