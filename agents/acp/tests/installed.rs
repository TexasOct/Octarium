//! Explicit real-provider control: ignored by normal/offline test runs.
use std::{
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

#[path = "support/installed_config.rs"]
mod installed_config;
use installed_config::codex_config;
use octarium_acp::{AcpStream, Event, SessionOptions, StreamEvent, protocol::schema::v1 as acp};
use octarium_domain::{
    ConversationState,
    session::{activity::ActivityState, conversation::ConversationPhase, message::ContentBlock},
};

#[test]
#[ignore = "requires installed codex-acp and configured Codex credentials; makes a real model request"]
fn installed_codex_acp_updates_the_existing_domain_stream() {
    let workspace = tempfile::tempdir().unwrap();
    let config = codex_config().env("INITIAL_AGENT_MODE", "read-only");
    let mut stream = AcpStream::connect(
        config,
        SessionOptions::new(workspace.path()),
        "installed-acp-probe".into(),
    )
    .unwrap();
    let (wake_tx, wake_rx) = mpsc::channel();
    stream.set_event_ready_wake(Some(Arc::new(move || {
        let _ = wake_tx.send(());
    })));
    stream.prompt(vec![acp::ContentBlock::Text(acp::TextContent::new("Run exactly one shell command: printf octarium_acp_probe . Do not read or change any files. After it returns, reply done."))]).unwrap();
    let mut state = ConversationState::default();
    let mut finished = false;
    let mut started = false;
    let deadline = Instant::now() + Duration::from_secs(90);
    while !finished {
        for event in stream.poll() {
            match event {
                StreamEvent::Session(event) => {
                    started = true;
                    state.apply(event);
                }
                StreamEvent::ImportedHistoryEntry(entry) => state.apply(
                    octarium_domain::session::event::SessionEvent::EntryAppended { entry: *entry },
                ),
                StreamEvent::Source(Event::PromptFinished { result: Ok(_), .. }) => finished = true,
                StreamEvent::Source(Event::PromptFinished {
                    result: Err(error), ..
                }) => panic!("ACP prompt failed: {error}"),
                StreamEvent::Refused(error) => panic!("ACP projection refused: {error}"),
                StreamEvent::Source(Event::Closed(result)) => {
                    panic!("ACP closed before completion: {result:?}")
                }
                _ => {}
            }
        }
        assert!(Instant::now() < deadline, "real ACP prompt deadline");
        if !finished {
            let _ = wake_rx.recv_timeout(Duration::from_secs(1));
        }
    }
    assert!(started);
    assert_eq!(state.phase, ConversationPhase::Settled);
    assert!(
        !state.activities.is_empty(),
        "real command must enter the domain tool stream"
    );
    assert!(state.activities.values().any(|activity| activity.state == ActivityState::Succeeded && activity.output.as_ref().is_some_and(|blocks| blocks.iter().any(|block| matches!(block, ContentBlock::Text(text) if text.contains("octarium_acp_probe"))))));
    assert!(state.activities.values().all(|activity| !matches!(
        activity.state,
        ActivityState::Queued | ActivityState::Running
    )));
    eprintln!(
        "real ACP stream settled: {} tool activities, {} canonical rows",
        state.activities.len(),
        state.timeline.len()
    );
    stream.shutdown(Duration::from_secs(5)).unwrap();
}
