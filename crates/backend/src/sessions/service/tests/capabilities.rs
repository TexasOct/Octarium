//! Static capabilities constrain every session-intent transport entrance.
use minipi_agent_protocol::{
    AgentCapabilities, AgentIdentity, AgentKey, AgentProfile, Capability, PromptDelivery,
    SessionIntent,
};

use super::*;
use crate::sessions::{resource::ComposerMode, runtime::host::AcceptedPrompt};

struct MinimalProfile;
impl AgentProfile for MinimalProfile {
    fn identity(&self) -> AgentIdentity {
        AgentIdentity {
            key: AgentKey::new("minimal"),
            display_name: "Minimal".into(),
            version: Default::default(),
        }
    }
    fn capabilities(&self) -> AgentCapabilities {
        AgentCapabilities::none()
    }
}
fn minimal(h: &mut Harness) {
    h.service.agent_profile = Some(Arc::new(MinimalProfile));
}

#[test]
fn unsupported_intents_never_reach_transport_or_allocate_receipts() {
    let mut h = Harness::new();
    let id = SessionId::new("minimal-intents");
    h.open(&id.0);
    h.run_start(&id);
    minimal(&mut h);
    for (intent, capability) in [
        (
            SessionIntent::SetModel {
                model: minipi_agent_protocol::ModelIdentity::new("p", "m"),
            },
            Capability::ModelSwitch,
        ),
        (
            SessionIntent::SetThinking {
                level: minipi_agent_protocol::ThinkingLevel::High,
            },
            Capability::ThinkingLevels,
        ),
        (
            SessionIntent::ReadThinkingLevels,
            Capability::ThinkingLevels,
        ),
        (
            SessionIntent::RenameSession {
                name: Some("name".into()),
            },
            Capability::SessionRename,
        ),
        (
            SessionIntent::Compact { instructions: None },
            Capability::Compaction,
        ),
        (SessionIntent::ClearQueue, Capability::QueueControl),
        (
            SessionIntent::RunBash {
                command: "echo hi".into(),
            },
            Capability::Bash,
        ),
        (
            SessionIntent::Prompt {
                text: "steer".into(),
                images: Vec::new(),
                delivery: PromptDelivery::Steer,
            },
            Capability::QueueSteering,
        ),
        (
            SessionIntent::Prompt {
                text: "follow".into(),
                images: Vec::new(),
                delivery: PromptDelivery::FollowUp,
            },
            Capability::QueueFollowUp,
        ),
    ] {
        assert_eq!(
            h.service.send_command(&id, intent),
            Err(ExecutionFeedback::Unsupported { capability })
        );
    }
    assert!(h.service.sessions[&id].host.pending.is_empty());
    assert!(
        h.service
            .test_runtime()
            .lock()
            .unwrap()
            .ordinary_commands
            .is_empty()
    );
    assert!(
        h.service
            .send_command(&id, SessionIntent::ReadSelection)
            .is_ok(),
        "universal reads remain usable"
    );
}

#[test]
fn specialized_compact_queue_replay_and_deferred_paths_enforce_capabilities() {
    let mut h = Harness::new();
    let id = SessionId::new("minimal-specialized");
    h.open(&id.0);
    h.run_start(&id);
    minimal(&mut h);
    let lease = h.service.lease(&id).unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    assert_eq!(
        h.service
            .send_inspection_command(
                &lease,
                SessionIntent::Compact { instructions: None },
                deadline
            )
            .unwrap_err()
            .code,
        minipi_api::ErrorCode::Unsupported
    );
    let owner = admitted_queue_owner(&mut h, &lease, deadline);
    assert_eq!(
        h.service
            .send_queue_phase(&lease, false, deadline)
            .unwrap_err()
            .code,
        minipi_api::ErrorCode::Unsupported
    );
    assert!(
        h.service.queue_pinned_owners.is_empty(),
        "unsupported clear cannot reserve custody"
    );
    assert_eq!(h.service.sessions[&id].host.queue_control_deadline, None);
    h.service.release_queue_owner(&lease, deadline);
    drop(owner);
    let payload = AcceptedPrompt {
        request_id: "old".into(),
        text: "keep bytes".into(),
        images: Vec::new(),
        slot: minipi_domain::session::DraftMode::FollowUp,
        queued: true,
    };
    assert_eq!(
        h.service
            .replay_queue_payload(&lease, &payload, deadline)
            .unwrap_err()
            .code,
        minipi_api::ErrorCode::Unsupported
    );
    h.service
        .defer_prompt(&id, "retained unsent".into(), true, ComposerMode::Steer);
    h.service.flush_deferred_prompt(&id);
    assert!(
        h.service.deferred_prompt(&id).is_none(),
        "hard refusal is never automatically retried"
    );
    assert!(matches!(
        h.service.sessions[&id].prompt_failure,
        Some((
            _,
            super::super::PromptFailure::Feedback(ExecutionFeedback::Unsupported {
                capability: Capability::QueueSteering
            })
        ))
    ));
    assert!(h.service.sessions[&id].host.pending.is_empty());
    assert!(
        h.service
            .test_runtime()
            .lock()
            .unwrap()
            .ordinary_commands
            .is_empty()
    );
}

#[test]
fn extension_capability_refusal_remains_dedicated_and_precedes_expiry() {
    let mut h = Harness::new();
    let id = SessionId::new("minimal-extension");
    h.open(&id.0);
    h.run_start(&id);
    minimal(&mut h);
    let lease = h.service.lease(&id).unwrap();
    for deadline in [None, Some(Instant::now() - Duration::from_secs(1))] {
        let error = h
            .service
            .deliver_extension_response(&lease, typed_extension_reply().into(), deadline)
            .unwrap_err();
        assert_eq!(error.code, minipi_api::ErrorCode::Unsupported);
    }
    assert!(h.service.sessions[&id].host.pending.is_empty());
    assert!(
        h.service
            .test_runtime()
            .lock()
            .unwrap()
            .extension_responses
            .is_empty()
    );
    h.service.agent_profile = None;
    h.service.test_runtime().lock().unwrap().send_error = Some(RuntimeCommandError::Unsupported {
        capability: Capability::ExtensionUi,
    });
    assert_eq!(
        h.service
            .deliver_extension_response(&lease, typed_extension_reply().into(), None)
            .unwrap_err()
            .code,
        minipi_api::ErrorCode::Unsupported
    );
}

#[test]
fn every_prompt_delivery_uses_product_canonical_text_not_native_encoder_policy() {
    let mut h = Harness::new();
    let id = SessionId::new("canonical-prompt");
    h.open(&id.0);
    h.run_start(&id);
    h.service
        .send_command(
            &id,
            SessionIntent::Prompt {
                text: "  direct 🦀\n".into(),
                images: Vec::new(),
                delivery: PromptDelivery::Now,
            },
        )
        .unwrap();
    // Ordinary receipts would otherwise block the independent replay path.
    h.service
        .sessions
        .get_mut(&id)
        .unwrap()
        .host
        .pending
        .clear();
    let lease = h.service.lease(&id).unwrap();
    let payload = AcceptedPrompt {
        request_id: "source".into(),
        text: "\n replay \t".into(),
        images: Vec::new(),
        slot: minipi_domain::session::DraftMode::FollowUp,
        queued: true,
    };
    h.service
        .replay_queue_payload(&lease, &payload, Instant::now() + Duration::from_secs(30))
        .unwrap();
    h.service
        .sessions
        .get_mut(&id)
        .unwrap()
        .host
        .pending
        .clear();
    h.service
        .defer_prompt(&id, " \n deferred \t".into(), false, ComposerMode::Steer);
    h.service.flush_deferred_prompt(&id);
    let runtime = h.service.test_runtime();
    let runtime = runtime.lock().unwrap();
    assert_eq!(
        runtime.semantic_prompt_texts,
        ["direct 🦀", "replay", "deferred"]
    );
    assert_eq!(
        h.service.sessions[&id]
            .host
            .last_prompt_delivery
            .as_ref()
            .unwrap()
            .text,
        " \n deferred \t",
        "original recovery payload remains unchanged"
    );
}

#[test]
fn unprofiled_direct_host_preserves_typed_adapter_refusal_instead_of_start_failure() {
    let mut h = Harness::new();
    let id = SessionId::new("unprofiled-refusal");
    h.open(&id.0);
    h.run_start(&id);
    h.service.agent_profile = None;
    h.service.test_runtime().lock().unwrap().send_error = Some(RuntimeCommandError::Unsupported {
        capability: Capability::Bash,
    });
    assert_eq!(
        h.service.send_command(
            &id,
            SessionIntent::RunBash {
                command: "echo hi".into()
            }
        ),
        Err(ExecutionFeedback::Unsupported {
            capability: Capability::Bash
        })
    );
    assert!(h.service.sessions[&id].host.pending.is_empty());
}
