#![cfg(unix)]
use std::{
    os::unix::fs::PermissionsExt as _,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

use minipi_agent_protocol::*;
use minipi_codex::{CodexConfig, CodexHost};
use minipi_domain::{
    SessionId,
    session::{event::SessionEvent, history::SessionEntryKind},
};

fn host(mode: &str) -> (tempfile::TempDir, CodexHost, SessionId, mpsc::Receiver<()>) {
    let root = tempfile::tempdir().unwrap();
    let launcher = root.path().join("codex fixture");
    let script =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/app-server.mjs");
    std::fs::write(
        &launcher,
        format!("#!/bin/sh\nexec node '{}' '{}'\n", script.display(), mode),
    )
    .unwrap();
    std::fs::set_permissions(&launcher, std::fs::Permissions::from_mode(0o700)).unwrap();
    let mut host =
        CodexHost::new(CodexConfig::new(launcher).with_startup_timeout(Duration::from_secs(2)));
    let (tx, rx) = mpsc::channel();
    host.set_event_ready_wake(Some(Arc::new(move || {
        let _ = tx.send(());
    })));
    (root, host, SessionId::new("local-session"), rx)
}
fn wait(
    host: &mut CodexHost,
    wake: &mpsc::Receiver<()>,
    done: impl Fn(&[AgentEnvelope]) -> bool,
) -> Vec<AgentEnvelope> {
    let deadline = Instant::now() + Duration::from_secs(4);
    let mut events = vec![];
    loop {
        events.extend(host.poll());
        if done(&events) {
            return events;
        }
        assert!(Instant::now() < deadline, "event deadline: {events:?}");
        let _ = wake.recv_timeout(deadline.saturating_duration_since(Instant::now()));
    }
}
fn prompt() -> SessionIntent {
    SessionIntent::Prompt {
        text: "hello Codex".into(),
        images: vec![],
        delivery: PromptDelivery::Now,
    }
}
fn settled(events: &[AgentEnvelope]) -> bool {
    events
        .iter()
        .any(|e| matches!(e.kind, AgentEvent::Session(SessionEvent::AgentSettled)))
}

#[test]
fn public_host_correlates_receipts_streams_history_and_wakes_without_poll_timer() {
    let (root, mut host, session, wake) = host("normal");
    let generation = host
        .start(AgentLaunchRequest::new(session.clone(), root.path()))
        .unwrap();
    assert_eq!(generation, 1);
    let receipt = host.send(&session, prompt()).unwrap();
    let events = wait(&mut host, &wake, settled);
    assert!(
        events
            .iter()
            .all(|e| e.session_id == session && e.generation == generation)
    );
    assert!(events.iter().any(|event| matches!(&event.kind, AgentEvent::Response(response) if response.id.as_deref()==Some(receipt.as_str()) && response.success)));
    assert!(events.iter().any(|event| matches!(
        event.kind,
        AgentEvent::Session(SessionEvent::MessageUpdate { .. })
    )));
    let history = host
        .send(
            &session,
            SessionIntent::ReadHistory {
                anchor: HistoryAnchor::Head,
            },
        )
        .unwrap();
    let events = wait(&mut host, &wake, |events| {
        events.iter().any(|e| matches!(&e.kind, AgentEvent::Response(r) if r.id.as_deref()==Some(history.as_str())))
    });
    let batch = events
        .iter()
        .find_map(|e| match &e.kind {
            AgentEvent::Response(r) => match &r.payload {
                ResponsePayload::History(Some(batch)) => Some(batch),
                _ => None,
            },
            _ => None,
        })
        .unwrap();
    assert_eq!(batch.entries.len(), 2);
    assert!(
        matches!(&batch.entries[1].kind, SessionEntryKind::Message(m) if m.plain_text()=="Codex fixture reply")
    );
    // A second turn on the same physical thread retains both native turns,
    // even when their item IDs are identical within their separate scopes.
    host.send(&session, prompt()).unwrap();
    wait(&mut host, &wake, settled);
    let selection = host.send(&session, SessionIntent::ReadSelection).unwrap();
    let events = wait(&mut host, &wake, |events| {
        events.iter().any(|event| matches!(&event.kind, AgentEvent::Response(response) if response.id.as_deref()==Some(selection.as_str())))
    });
    assert!(events.iter().any(|event| matches!(&event.kind, AgentEvent::Response(response)
        if matches!(&response.payload, ResponsePayload::Selection(Ok(selection)) if selection.is_streaming==Some(false)))));
    assert!(host.stop(&session, Duration::from_secs(1)).is_terminal());
    assert_eq!(host.status(&session), AgentStatus::NotRunning);
    assert!(
        matches!(
            host.start(AgentLaunchRequest::new(session.clone(), root.path())),
            Err(AgentStartError::InvalidResume { .. })
        ),
        "never silently replace lost ephemeral context with a fresh thread"
    );
    let native = events
        .iter()
        .find_map(|event| match &event.kind {
            AgentEvent::Response(response) => match &response.payload {
                ResponsePayload::Selection(Ok(selection)) => {
                    selection.session_file.as_ref().map(NativeSessionRef::file)
                }
                _ => None,
            },
            _ => None,
        })
        .expect("confirmed persistent descriptor");
    assert_eq!(
        host.start(AgentLaunchRequest::new(session.clone(), root.path()).resuming(native.clone()))
            .unwrap(),
        2
    );
    host.send(&session, prompt()).unwrap();
    wait(&mut host, &wake, settled);
    let history = host
        .send(
            &session,
            SessionIntent::ReadHistory {
                anchor: HistoryAnchor::Head,
            },
        )
        .unwrap();
    let restored = wait(&mut host, &wake, |events| {
        events.iter().any(|event|matches!(&event.kind,AgentEvent::Response(response) if response.id.as_deref()==Some(history.as_str())))
    });
    assert!(restored.iter().any(|event|matches!(&event.kind,AgentEvent::Response(response) if matches!(&response.payload,ResponsePayload::History(Some(batch)) if batch.entries.len()==6))), "resume hydrates and extends the same native thread");
    host.stop(&session, Duration::from_secs(1));
    let registration = minipi_codex::registration(CodexConfig::default());
    let saved = registration
        .catalog
        .as_ref()
        .unwrap()
        .open_saved(root.path(), &session, &native)
        .unwrap();
    assert_eq!(saved.history.batch.entries.len(), 6);
    let fresh = SessionId::new("new-local-session");
    assert_eq!(
        host.start(AgentLaunchRequest::new(fresh.clone(), root.path()))
            .unwrap(),
        1
    );
    host.stop(&fresh, Duration::from_secs(1));
}

#[test]
fn interrupt_uses_exact_turn_and_does_not_claim_queue_or_approval_support() {
    let (root, mut host, session, wake) = host("active");
    host.start(AgentLaunchRequest::new(session.clone(), root.path()))
        .unwrap();
    host.send(&session, prompt()).unwrap();
    wait(&mut host, &wake, |e| {
        e.iter().any(|e| {
            matches!(
                e.kind,
                AgentEvent::Session(SessionEvent::MessageUpdate { .. })
            )
        })
    });
    let abort = host.send(&session, SessionIntent::Abort).unwrap();
    let events = wait(&mut host, &wake, |events| {
        settled(events) && events.iter().any(|e| matches!(&e.kind, AgentEvent::Response(r) if r.id.as_deref()==Some(abort.as_str())))
    });
    assert!(settled(&events));
    assert!(events.iter().any(|event| matches!(&event.kind,
        AgentEvent::Session(SessionEvent::MessageEnd { message }) if message.was_aborted() && message.plain_text()=="Codex fixture reply")), "interruption preserves actual streamed evidence");
    assert!(matches!(
        host.send(&session, SessionIntent::ClearQueue),
        Err(AgentCommandError::Unsupported {
            capability: Capability::QueueControl
        })
    ));
    assert!(host.queue_custody().is_none());
    assert!(host.subagents().is_none());
    host.stop(&session, Duration::from_secs(1));
}

#[test]
fn unexpected_approval_is_cancelled_never_accepted() {
    let (root, mut host, session, wake) = host("approval");
    host.start(AgentLaunchRequest::new(session.clone(), root.path()))
        .unwrap();
    host.send(&session, prompt()).unwrap();
    wait(&mut host, &wake, settled);
    assert_eq!(
        std::fs::read_to_string(root.path().join("approval-cancelled")).unwrap(),
        "yes"
    );
    host.stop(&session, Duration::from_secs(1));
}

#[test]
fn failed_protocol_preserves_every_accepted_receipt_before_exit() {
    let (root, mut host, session, wake) = host("malformed");
    host.start(AgentLaunchRequest::new(session.clone(), root.path()))
        .unwrap();
    let prompt = host.send(&session, prompt()).unwrap();
    let reads: Vec<_> = (0..20)
        .filter_map(|_| host.send(&session, SessionIntent::ReadSelection).ok())
        .collect();
    let events = wait(&mut host, &wake, |events| {
        events
            .iter()
            .any(|e| matches!(e.kind, AgentEvent::Exited { .. }))
    });
    for receipt in std::iter::once(prompt).chain(reads) {
        assert_eq!(events.iter().filter(|e| matches!(&e.kind, AgentEvent::Response(r) if r.id.as_deref()==Some(receipt.as_str()))).count(), 1, "one terminal outcome per accepted receipt");
    }
    assert!(!host.status(&session).is_running());
}

#[test]
fn unsafe_effective_policy_and_silent_start_are_refused_with_bounded_cleanup() {
    for mode in ["unsafe", "silent"] {
        let (root, mut host, session, _) = host(mode);
        let start = Instant::now();
        assert!(
            host.start(AgentLaunchRequest::new(session.clone(), root.path()))
                .is_err()
        );
        assert!(start.elapsed() < Duration::from_secs(3));
        assert_eq!(host.status(&session), AgentStatus::NotRunning);
    }
}

#[test]
fn unresolved_turn_abort_is_refused_and_oversized_input_is_never_admitted() {
    let (root, mut host, session, wake) = host("pending");
    host.start(AgentLaunchRequest::new(session.clone(), root.path()))
        .unwrap();
    assert!(matches!(
        host.send(
            &session,
            SessionIntent::Prompt {
                text: "x".repeat(64 * 1024 + 1),
                images: vec![],
                delivery: PromptDelivery::Now,
            }
        ),
        Err(AgentCommandError::Rejected { .. })
    ));
    let accepted = host.send(&session, prompt()).unwrap();
    let abort = host.send(&session, SessionIntent::Abort).unwrap();
    let events = wait(&mut host, &wake, |events| {
        events.iter().any(|event| {
            matches!(&event.kind,
        AgentEvent::Response(response) if response.id.as_deref()==Some(abort.as_str()))
        })
    });
    assert!(
        events
            .iter()
            .any(|event| matches!(&event.kind, AgentEvent::Response(response)
        if response.id.as_deref()==Some(abort.as_str()) && !response.success)),
        "unresolved native turn cannot claim cancellation"
    );
    assert!(host.stop(&session, Duration::from_secs(1)).is_terminal());
    let events = host.poll();
    assert!(
        events
            .iter()
            .any(|event| matches!(&event.kind, AgentEvent::Response(response)
        if response.id.as_deref()==Some(accepted.as_str()) && !response.success)),
        "stop settles pending prompt uncertainty"
    );
}

#[test]
fn completed_tail_is_drained_before_observed_exit() {
    let (root, mut host, session, wake) = host("exit");
    host.start(AgentLaunchRequest::new(session.clone(), root.path()))
        .unwrap();
    let receipt = host.send(&session, prompt()).unwrap();
    let events = wait(&mut host, &wake, |events| {
        events
            .iter()
            .any(|e| matches!(e.kind, AgentEvent::Exited { .. }))
    });
    assert!(settled(&events));
    assert!(events.iter().any(|e| matches!(&e.kind, AgentEvent::Response(r) if r.id.as_deref()==Some(receipt.as_str()) && r.success)));
    assert!(!events.iter().any(|e| matches!(&e.kind, AgentEvent::Diagnostic(AgentDiagnostic::Advisory { code, .. }) if code=="codex_transport")), "normal exit is not transport failure: {events:?}");
    assert!(matches!(
        events.last().map(|e| &e.kind),
        Some(AgentEvent::Exited { .. })
    ));
}

#[test]
fn stop_forces_only_the_owned_process_when_stdin_close_does_not_exit() {
    let (root, mut host, session, _) = host("ignore-eof");
    host.start(AgentLaunchRequest::new(session.clone(), root.path()))
        .unwrap();
    let start = Instant::now();
    let outcome = host.stop(&session, Duration::from_secs(1));
    assert!(
        matches!(outcome, AgentStopOutcome::Forced { .. }),
        "{outcome:?}"
    );
    assert!(start.elapsed() < Duration::from_secs(2));
}

#[test]
#[ignore = "explicit installed Codex initialize/thread smoke; no model turn"]
fn installed_codex_initializes_a_read_only_persistent_thread() {
    let root = tempfile::tempdir().unwrap();
    let session = SessionId::new("codex-installed-smoke");
    let mut host = CodexHost::new(CodexConfig::default());
    host.start(AgentLaunchRequest::new(session.clone(), root.path()))
        .unwrap();
    assert!(host.status(&session).is_running());
    let native = root
        .path()
        .join(".minipi/codex")
        .join(format!("{}.codex.jsonl", session.0));
    assert!(host.stop(&session, Duration::from_secs(2)).is_terminal());
    // This smoke never submits a model turn. The descriptor proves the native
    // thread is persistent; brand-new threads need not expose resumable items.
    let descriptor = std::fs::read_to_string(native).expect("persistent descriptor was published");
    let header: serde_json::Value =
        serde_json::from_str(descriptor.lines().next().unwrap()).unwrap();
    assert_eq!(header["type"], "minipi.codex.session");
    assert_eq!(header["id"], session.0);
    assert!(header["threadId"].as_str().is_some_and(|id| !id.is_empty()));
}
