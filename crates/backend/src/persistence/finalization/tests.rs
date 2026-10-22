use super::*;
use std::sync::mpsc;
use std::time::Duration;

fn held_writer(
    result: Option<Result<u64, String>>,
    deadline: Instant,
) -> (WriterRetirement, mpsc::Sender<()>) {
    let (sender, receiver) = mpsc::channel();
    let (release, held) = mpsc::channel();
    let (ready, acknowledged) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        if let Some(result) = result {
            sender.send(result).unwrap();
        }
        drop(sender);
        ready.send(()).unwrap();
        held.recv().unwrap();
    });
    acknowledged.recv_timeout(Duration::from_secs(1)).unwrap();
    (
        WriterRetirement::new(Some(worker), Some(receiver), None, deadline, 3, "test"),
        release,
    )
}

fn collect(writer: &mut WriterRetirement) -> PersistenceFinalizeOutcome {
    let deadline = Instant::now() + Duration::from_secs(1);
    loop {
        let outcome = writer.poll();
        if writer.retirement_complete() {
            return outcome.expect("terminal result after physical join");
        }
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
}

#[test]
fn both_facades_hold_success_until_original_thread_is_joined() {
    let deadline = Instant::now() + Duration::from_secs(2);
    let (client, release_client) = held_writer(Some(Ok(3)), deadline);
    let (metadata, release_metadata) = held_writer(Some(Ok(3)), deadline);
    let mut client = ClientPreferenceFinalization(client);
    let mut metadata = PersistenceFinalization(metadata);
    assert_eq!(client.poll(), None);
    assert_eq!(metadata.poll(), None);
    assert!(!client.retirement_complete());
    assert!(!metadata.retirement_complete());
    release_client.send(()).unwrap();
    assert_eq!(
        collect(&mut client.0),
        PersistenceFinalizeOutcome::Persisted { revision: 3 }
    );
    assert_eq!(metadata.poll(), None);
    release_metadata.send(()).unwrap();
    assert_eq!(
        collect(&mut metadata.0),
        PersistenceFinalizeOutcome::Persisted { revision: 3 }
    );
}

#[test]
fn acknowledged_but_held_threads_time_out_and_join_late_without_changing_verdict() {
    let deadline = Instant::now() + Duration::from_millis(20);
    let (mut client, release_client) = held_writer(Some(Ok(3)), deadline);
    let (mut metadata, release_metadata) = held_writer(Some(Ok(3)), deadline);
    while Instant::now() < deadline {
        std::thread::yield_now();
    }
    assert_eq!(client.poll(), Some(PersistenceFinalizeOutcome::TimedOut));
    assert_eq!(metadata.poll(), Some(PersistenceFinalizeOutcome::TimedOut));
    assert!(!client.retirement_complete());
    assert!(!metadata.retirement_complete());
    release_client.send(()).unwrap();
    release_metadata.send(()).unwrap();
    assert_eq!(collect(&mut client), PersistenceFinalizeOutcome::TimedOut);
    assert_eq!(collect(&mut metadata), PersistenceFinalizeOutcome::TimedOut);
}

#[test]
fn write_error_disconnect_and_revision_mismatch_remain_sticky_after_join() {
    for result in [Some(Err("write failed".into())), None, Some(Ok(2))] {
        let (mut writer, release) = held_writer(result, Instant::now() + Duration::from_secs(1));
        let terminal = writer.poll().unwrap();
        assert!(matches!(
            terminal,
            PersistenceFinalizeOutcome::Failed { .. }
        ));
        assert!(!writer.retirement_complete());
        release.send(()).unwrap();
        assert_eq!(collect(&mut writer), terminal);
        assert_eq!(writer.poll(), Some(terminal));
    }
}

#[test]
fn acknowledged_success_cannot_hide_original_thread_join_failure() {
    let (release, held) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        held.recv().unwrap();
        panic!("controlled original worker panic after acknowledgement");
    });
    let mut writer = WriterRetirement::new(
        Some(worker),
        None,
        Some(Ok(3)),
        Instant::now() + Duration::from_secs(1),
        3,
        "test",
    );
    assert_eq!(writer.poll(), None);
    release.send(()).unwrap();
    assert!(
        matches!(collect(&mut writer), PersistenceFinalizeOutcome::Failed { error }
        if error.contains("panicked"))
    );
    assert!(writer.retirement_complete());
}
