use octarium_api::{
    BackendId, ServiceId, WorkspaceKey,
    terminal_agents::{TerminalAgentKind, TerminalAgentRunId},
};

use super::*;

fn snapshot() -> TerminalAgentSnapshot {
    let service = ServiceId {
        backend: BackendId::parse("backend").unwrap(),
        epoch: 1,
    };
    let workspace = WorkspaceKey {
        backend: service.backend.clone(),
        workspace: octarium_domain::workspace::WorkspaceId::new(),
    };
    TerminalAgentSnapshot::starting(
        TerminalAgentRunId::new(
            service,
            octarium_domain::workspace::WorkspaceTerminalId::new(),
            1,
        ),
        workspace,
        TerminalAgentKind::Codex,
    )
}

#[test]
fn activity_matches_session_semantics_without_masking_errors_with_coverage() {
    let mut agent = snapshot();
    assert_eq!(indicator(&agent), Some((Tone::Active, true)));
    agent.lifecycle = L::Alive;
    for (work, expected) in [
        (W::Working, Some((Tone::Active, true))),
        (W::WaitingForInput, Some((Tone::Warning, false))),
        (W::WaitingForPermission, Some((Tone::Warning, false))),
        (W::Ready, None),
        (W::Unknown, Some((Tone::Warning, false))),
    ] {
        agent.work = work;
        assert_eq!(indicator(&agent), expected);
    }
    agent.coverage = C::Partial;
    assert_eq!(indicator(&agent), Some((Tone::Muted, false)));
    agent.coverage = C::Unsupported;
    agent.lifecycle = L::StartFailed;
    assert_eq!(indicator(&agent), Some((Tone::Error, false)));
    agent.lifecycle = L::Stopping;
    assert_eq!(indicator(&agent), Some((Tone::Warning, true)));
    agent.lifecycle = L::Exited;
    assert_eq!(indicator(&agent), None);
    agent.exit_code = Some(1);
    assert_eq!(indicator(&agent), Some((Tone::Error, false)));
    agent.lifecycle = L::Alive;
    agent.work = W::Ready;
    agent.last_turn = T::Failed;
    assert_eq!(indicator(&agent), Some((Tone::Error, false)));
    agent.work = W::Working;
    assert_eq!(
        indicator(&agent),
        Some((Tone::Active, true)),
        "a new run supersedes the old failure"
    );
}

#[test]
fn tooltip_keeps_all_four_observed_axes_out_of_the_terminal_body() {
    let mut agent = snapshot();
    agent.lifecycle = L::Alive;
    agent.work = W::WaitingForPermission;
    agent.coverage = C::Partial;
    agent.last_turn = T::InProgress;
    let label = status_label(&agent);
    for text in [
        agent.kind.name().to_owned(),
        copy(MessageId::TerminalAgentWaitingForPermission, &[]),
        copy(MessageId::TerminalAgentPartial, &[]),
        copy(MessageId::TerminalAgentTurnInProgress, &[]),
    ] {
        assert!(label.contains(&text), "{label} must contain {text}");
    }
}
