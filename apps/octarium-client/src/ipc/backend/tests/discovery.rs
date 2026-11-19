//! Discovery and observation use one real daemon connection throughout.
use octarium_protocol::ClientIdentity;
use octarium_wire::{catalog::WireWorkspaceDefinition, ids::WirePath};

use super::*;
use crate::{LocalDaemon, RemoteWorkspace};

struct Daemon(Option<LocalDaemon>);
impl Drop for Daemon {
    fn drop(&mut self) {
        if let Some(daemon) = self.0.take() {
            daemon.shutdown();
        }
    }
}

#[track_caller]
fn complete<T: Clone>(request: RequestHandle<T>) -> T {
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    loop {
        match request.try_poll() {
            Ok(octarium_api::RequestPoll::Ready(result)) => return result.unwrap(),
            Ok(octarium_api::RequestPoll::Pending) => {}
            // The receipt mutex can be held by its original completion worker.
            // Observe the SAME receipt again; never resubmit the operation or
            // retry a terminal Ready(Err(Busy)) result.
            Err(error) if error.code == octarium_api::ErrorCode::Busy => {}
            Err(error) => panic!("original receipt observation failed: {error}"),
        }
        assert!(std::time::Instant::now() < deadline, "request deadline");
        thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn unix_daemon_negotiates_stream_delta_and_sends_only_the_append() {
    use std::time::Instant;

    use octarium_api::commands::PromptMode;
    use octarium_domain::session::{message::ContentBlock, projection::StreamingBlock};
    use octarium_wire::lifecycle::{WireSubscribeResult, WireSubscriptionEventBody};

    use crate::ipc::remote::SubscriptionFrame;

    let directory = tempfile::Builder::new()
        .prefix("delta-")
        .tempdir_in("/tmp")
        .unwrap();
    let root = directory.path().join("project");
    std::fs::create_dir(&root).unwrap();
    let root = root.canonicalize().unwrap();
    let socket = directory.path().join("d.sock");
    let release = directory.path().join("append");
    let daemon = Daemon(Some(
        LocalDaemon::start_with_environment(
            std::env::var_os("OCTARIUM_TEST_DAEMON")
                .expect("use scripts/test_client_daemon.py -- <test command>"),
            &socket,
            directory.path().join("data"),
            None,
            "delta-test",
            "test",
            &[
                ("OCTARIUM_DAEMON_FIXTURE_AGENT", "1"),
                ("OCTARIUM_EXPERIMENTAL_STREAM_DELTA", "1"),
                (
                    "OCTARIUM_DAEMON_FIXTURE_STREAM_APPEND",
                    release.to_str().unwrap(),
                ),
                ("HOME", directory.path().to_str().unwrap()),
            ],
        )
        .unwrap(),
    ));
    let control = daemon.0.as_ref().unwrap().control();
    control.register_project(&root, "Delta", None).unwrap();
    control.select_project_agent(&root, "fixture").unwrap();
    let definition = control
        .register_workspace(WireWorkspaceDefinition {
            id: "delta-test".into(),
            project: WirePath::from_path(&root).unwrap(),
            name: "Delta".into(),
            sessions: vec![],
        })
        .unwrap();
    let workspace = RemoteWorkspace::open_key(
        &socket,
        definition.workspace.to_api().unwrap(),
        ClientIdentity {
            name: "delta-test".into(),
            version: "test".into(),
        },
    )
    .unwrap();
    let backend = workspace.backend();
    let CommandResult::SessionCreated(key) = complete(
        backend
            .command(Command::CreateSession {
                workspace: workspace.key().clone(),
            })
            .unwrap(),
    ) else {
        panic!("created session")
    };
    complete(
        backend
            .command(Command::OpenSession {
                session: key.clone(),
            })
            .unwrap(),
    );
    let (initial, subscription) = workspace
        .client
        .subscribe_windowed(
            &definition.workspace,
            all_subscription_resources(&definition.workspace),
        )
        .unwrap();
    let WireSubscribeResult::Snapshot { snapshot } = initial.result else {
        panic!("windowed snapshot")
    };
    let initial = snapshot.to_api().unwrap();
    let mut cursor = initial.cursor.revision;
    let mut baseline = initial
        .sessions
        .iter()
        .find(|row| row.key == key)
        .map(|row| (**row).clone());
    complete(
        backend
            .command(Command::Prompt {
                session: key.clone(),
                text: "fixture-stream-append".into(),
                mode: PromptMode::Prompt,
            })
            .unwrap(),
    );
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut released = false;
    loop {
        assert!(
            Instant::now() < deadline,
            "daemon did not send the expected append"
        );
        let Some(frame) = subscription.try_next() else {
            thread::sleep(Duration::from_millis(2));
            continue;
        };
        let SubscriptionFrame::Event(event) = frame else {
            panic!("unexpected subscription interruption")
        };
        match event.event {
            WireSubscriptionEventBody::SessionChanged { session }
                if session.key.to_api().unwrap() == key =>
            {
                baseline = Some((*session).try_into().unwrap());
            }
            WireSubscriptionEventBody::SessionUpdated { update }
                if update.key.to_api().unwrap() == key =>
            {
                assert!(update.matches_delivery(cursor, event.revision));
                if let Some(delta) = &update.stream_delta {
                    assert!(released);
                    assert_eq!(delta.ops.len(), 1);
                    assert_eq!(delta.ops[0].offset_bytes, "雪".len() * 1024);
                    assert_eq!(delta.ops[0].suffix, "🦀");
                    let json = serde_json::to_value(&update).unwrap();
                    assert!(json["conversation"]["fields"].get("streaming").is_none());
                    let merged = update.apply(baseline.as_ref().unwrap()).unwrap();
                    let block = merged
                        .conversation
                        .streaming
                        .unwrap()
                        .blocks
                        .get(&0)
                        .unwrap()
                        .to_content_block();
                    let expected = ContentBlock::Text(format!("{}🦀", "雪".repeat(1024)));
                    assert_eq!(block, expected);
                    // The acquired workspace has its own negotiated subscription.
                    // Exercise its production cache, not only the raw test observer.
                    loop {
                        let observed = backend.snapshot_subscribe(vec![], None).unwrap().snapshot;
                        if observed
                            .sessions
                            .iter()
                            .filter(|row| row.key == key)
                            .any(|row| {
                                row.conversation
                                    .streaming
                                    .as_ref()
                                    .and_then(|draft| draft.blocks.get(&0))
                                    .is_some_and(|block| block.matches_content(&expected))
                            })
                        {
                            break;
                        }
                        assert!(
                            Instant::now() < deadline,
                            "workspace cache did not apply the append"
                        );
                        thread::sleep(Duration::from_millis(2));
                    }
                    break;
                }
                baseline = Some(update.apply(baseline.as_ref().unwrap()).unwrap());
            }
            _ => {}
        }
        cursor = event.revision;
        if !released && baseline.as_ref().and_then(|row| row.conversation.streaming.as_ref())
            .and_then(|draft| draft.blocks.get(&0))
            .is_some_and(|block| matches!(block, StreamingBlock::Text(text) if text.len() == "雪".len() * 1024))
        {
            std::fs::write(&release, b"append").unwrap();
            released = true;
        }
    }
}

#[test]
fn unix_dormant_slash_discovery_keeps_workspace_observation_and_rpc_alive() {
    let directory = tempfile::Builder::new()
        .prefix("slash-")
        .tempdir_in("/tmp")
        .unwrap();
    let root = directory.path().join("project");
    std::fs::create_dir(&root).unwrap();
    let root = root.canonicalize().unwrap();
    let socket = directory.path().join("d.sock");
    let daemon = Daemon(Some(
        LocalDaemon::start_with_environment(
            std::env::var_os("OCTARIUM_TEST_DAEMON")
                .expect("use scripts/test_client_daemon.py -- <test command>"),
            &socket,
            directory.path().join("data"),
            None,
            "slash-test",
            "test",
            &[
                ("OCTARIUM_DAEMON_FIXTURE_AGENT", "1"),
                ("HOME", directory.path().to_str().unwrap()),
            ],
        )
        .unwrap(),
    ));
    let control = daemon.0.as_ref().unwrap().control();
    control.register_project(&root, "Slash", None).unwrap();
    control.select_project_agent(&root, "fixture").unwrap();
    let definition = control
        .register_workspace(WireWorkspaceDefinition {
            id: "slash-test".into(),
            project: WirePath::from_path(&root).unwrap(),
            name: "Slash".into(),
            sessions: vec![],
        })
        .unwrap();
    let workspace = RemoteWorkspace::open_key(
        &socket,
        definition.workspace.to_api().unwrap(),
        ClientIdentity {
            name: "slash-test".into(),
            version: "test".into(),
        },
    )
    .unwrap();
    let backend = workspace.backend();
    let CommandResult::SessionCreated(session) = complete(
        backend
            .command(Command::CreateSession {
                workspace: workspace.key().clone(),
            })
            .unwrap(),
    ) else {
        panic!("created session")
    };
    complete(
        backend
            .command(Command::OpenSession {
                session: session.clone(),
            })
            .unwrap(),
    );
    let observer = backend.snapshot_subscribe(vec![], None).unwrap();
    let revision = observer.snapshot.cursor.revision;
    for _ in 0..3 {
        let CommandResult::SessionCommandsDiscovered { commands, .. } = complete(
            backend
                .command(Command::DiscoverSessionCommands {
                    session: session.clone(),
                })
                .unwrap(),
        ) else {
            panic!("discovered commands")
        };
        assert!(commands.is_empty());
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        loop {
            let cached = backend.snapshot_subscribe(vec![], None).unwrap().snapshot;
            if cached
                .sessions
                .iter()
                .any(|row| row.key == session && row.commands.is_some())
            {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "catalog event was not merged"
            );
            assert!(workspace.invalidation().is_none());
            thread::sleep(Duration::from_millis(2));
        }
        assert!(
            workspace.invalidation().is_none(),
            "{:?}",
            workspace.invalidation()
        );
        workspace.resnapshot().unwrap();
        assert!(matches!(
            complete(
                backend
                    .query(Query::SessionCommands {
                        session: session.clone()
                    })
                    .unwrap()
            ),
            QueryResult::SessionCommands(_)
        ));
    }
    let snapshot = backend.snapshot_subscribe(vec![], None).unwrap().snapshot;
    assert!(snapshot.cursor.revision > revision);
    assert!(
        snapshot
            .sessions
            .iter()
            .any(|snapshot| snapshot.key == session && snapshot.commands.is_some())
    );
    assert!(workspace.invalidation().is_none());
}
