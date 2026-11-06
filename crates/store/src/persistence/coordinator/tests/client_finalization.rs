use std::{
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use super::super::{
    ClientPreferenceCommand, ClientPreferenceCoordinator, ClientPreferenceFinalizeOutcome,
    PersistenceEvent,
};

#[test]
fn syntax_scheduling_rejects_missing_and_disconnected_workers() {
    use octarium_domain::settings::syntax::SyntaxThemePatch;
    for disconnected in [false, true] {
        let (sender, receiver) = mpsc::channel();
        drop(receiver);
        let (_, events) = mpsc::channel();
        let mut coordinator = ClientPreferenceCoordinator {
            snapshot_registry: None,
            logger: Default::default(),
            commands: disconnected.then_some(sender),
            events,
            worker: None,
            next_revision: 1,
            shutdown_reply: None,
            shutdown_result: None,
        };
        assert!(
            coordinator
                .schedule_syntax_theme(SyntaxThemePatch::Light(None))
                .is_err()
        );
        assert_eq!(coordinator.next_revision, 1);
        // No actual worker exists in this fixture.
        coordinator.commands = None;
    }
}

#[test]
fn client_finalize_times_out_without_drop_retry_or_join() {
    let (commands, receiver) = mpsc::channel();
    let (_, events) = mpsc::channel::<PersistenceEvent>();
    let (release, wait) = mpsc::channel();
    let (finished, completion) = mpsc::channel();
    let worker = thread::spawn(move || {
        let ClientPreferenceCommand::Shutdown(reply) = receiver.recv().unwrap() else {
            panic!("finalization must request shutdown");
        };
        wait.recv().unwrap();
        assert!(
            receiver.recv().is_err(),
            "Drop must not send another shutdown"
        );
        assert!(
            reply.send(Ok(7)).is_err(),
            "a late result cannot change the timeout"
        );
        finished.send(()).unwrap();
    });
    let coordinator = ClientPreferenceCoordinator {
        snapshot_registry: None,
        logger: Default::default(),
        commands: Some(commands),
        events,
        worker: Some(worker),
        next_revision: 1,
        shutdown_reply: None,
        shutdown_result: None,
    };
    let started = Instant::now();
    let outcome = coordinator.finalize(Duration::from_millis(10));
    release.send(()).unwrap();
    assert_eq!(outcome, ClientPreferenceFinalizeOutcome::TimedOut);
    assert!(started.elapsed() < Duration::from_millis(100));
    completion.recv_timeout(Duration::from_secs(1)).unwrap();
}
