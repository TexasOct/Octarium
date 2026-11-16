use super::super::*;

macro_rules! exercise_original_handle {
    ($owner:ident, $command:ident, $outcome:ident, $already_stopping:expr, $expire:expr $(, $field:ident: $value:expr)*) => {{
        let (commands, receiver) = mpsc::channel();
        let (_, events) = mpsc::channel();
        let (ready, acknowledged) = mpsc::channel();
        let (release, held) = mpsc::channel();
        let (allow_reply, reply_allowed) = mpsc::channel();
        let worker = thread::spawn(move || {
            let $command::Shutdown(reply) = receiver.recv().unwrap() else {
                panic!("expected the original shutdown");
            };
            reply_allowed.recv().unwrap();
            reply.send(Ok(3)).unwrap();
            ready.send(()).unwrap();
            held.recv().unwrap();
            assert!(
                matches!(receiver.try_recv(), Err(mpsc::TryRecvError::Disconnected)),
                "no Drop retry or second shutdown may be submitted"
            );
        });
        let mut owner = $owner {
            $($field: $value,)*
            logger: Default::default(),
            commands: Some(commands),
            events,
            worker: Some(worker),
            next_revision: 4,
            shutdown_reply: None,
            shutdown_result: None,
        };
        if $already_stopping {
            assert!(owner.shutdown(Duration::ZERO).is_err());
        }
        let deadline = Instant::now() + Duration::from_millis(if $expire { 30 } else { 1000 });
        let mut finalization = owner.begin_finalization(deadline);
        allow_reply.send(()).unwrap();
        acknowledged.recv_timeout(Duration::from_secs(1)).unwrap();
        assert_eq!(finalization.poll(), None, "acknowledgement is not a join");
        assert!(!finalization.retirement_complete());
        let expected = if $expire {
            while Instant::now() < deadline {
                thread::yield_now();
            }
            assert_eq!(finalization.poll(), Some($outcome::TimedOut));
            assert!(!finalization.retirement_complete());
            $outcome::TimedOut
        } else {
            $outcome::Persisted { revision: 3 }
        };
        release.send(()).unwrap();
        let cleanup_deadline = Instant::now() + Duration::from_secs(1);
        loop {
            let result = finalization.poll();
            if finalization.retirement_complete() {
                assert_eq!(result, Some(expected));
                break;
            }
            assert!(Instant::now() < cleanup_deadline);
            thread::yield_now();
        }
    }};
}

#[test]
fn original_client_and_metadata_handles_are_joined_before_success() {
    exercise_original_handle!(
        ClientPreferenceCoordinator,
        ClientPreferenceCommand,
        ClientPreferenceFinalizeOutcome,
        false,
        false,
        snapshot_registry: None
    );
    exercise_original_handle!(
        PersistenceCoordinator,
        WorkerCommand,
        PersistenceFinalizeOutcome,
        false,
        false
    );
}

#[test]
fn existing_shutdown_transfers_without_resubmission_and_late_join_cannot_change_timeout() {
    exercise_original_handle!(
        ClientPreferenceCoordinator,
        ClientPreferenceCommand,
        ClientPreferenceFinalizeOutcome,
        true,
        true,
        snapshot_registry: None
    );
    exercise_original_handle!(
        PersistenceCoordinator,
        WorkerCommand,
        PersistenceFinalizeOutcome,
        true,
        true
    );
}

macro_rules! exercise_send_failure {
    ($owner:ident, $command:ident, $outcome:ident $(, $field:ident: $value:expr)*) => {{
        let (commands, receiver) = mpsc::channel::<$command>();
        let (_, events) = mpsc::channel();
        let (ready, stopped_receiving) = mpsc::channel();
        let (release, held) = mpsc::channel();
        let worker = thread::spawn(move || {
            drop(receiver);
            ready.send(()).unwrap();
            held.recv().unwrap();
        });
        stopped_receiving
            .recv_timeout(Duration::from_secs(1))
            .unwrap();
        let owner = $owner {
            $($field: $value,)*
            logger: Default::default(),
            commands: Some(commands),
            events,
            worker: Some(worker),
            next_revision: 1,
            shutdown_reply: None,
            shutdown_result: None,
        };
        let mut finalization = owner.begin_finalization(Instant::now() + Duration::from_secs(1));
        let terminal = finalization.poll().unwrap();
        assert!(matches!(terminal, $outcome::Failed { .. }));
        assert!(!finalization.retirement_complete());
        release.send(()).unwrap();
        let deadline = Instant::now() + Duration::from_secs(1);
        while !finalization.retirement_complete() {
            assert_eq!(finalization.poll(), Some(terminal.clone()));
            assert!(Instant::now() < deadline);
            thread::yield_now();
        }
    }};
}

#[test]
fn shutdown_send_failure_keeps_both_original_threads_until_actual_join() {
    exercise_send_failure!(
        ClientPreferenceCoordinator,
        ClientPreferenceCommand,
        ClientPreferenceFinalizeOutcome,
        snapshot_registry: None
    );
    exercise_send_failure!(
        PersistenceCoordinator,
        WorkerCommand,
        PersistenceFinalizeOutcome
    );
}
