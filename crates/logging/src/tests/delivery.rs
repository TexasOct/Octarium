use std::{
    io::{self, Write},
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};

use crate::{
    Level,
    delivery::{Delivery, SinkState, stderr_worker},
    record::Record,
};

fn record(sequence: u64, level: Level) -> Arc<Record> {
    Arc::new(Record {
        sequence,
        level,
        text: b"safe\n".to_vec(),
        json: b"{}\n".to_vec(),
        stderr: None,
    })
}

#[test]
fn blocked_writer_preserves_reserve_and_reports_known_vs_inflight_loss() {
    struct Blocked {
        entered: Option<mpsc::Sender<()>>,
        release: mpsc::Receiver<()>,
    }
    impl Write for Blocked {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if let Some(tx) = self.entered.take() {
                tx.send(()).unwrap();
                self.release.recv().unwrap();
            }
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let state = SinkState::new(true);
    let delivery = Delivery::new(vec![state.clone()]);
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    assert!(delivery.send(record(0, Level::Info)));
    let worker = delivery.clone();
    let thread = std::thread::spawn(move || {
        stderr_worker(
            worker,
            Blocked {
                entered: Some(entered_tx),
                release: release_rx,
            },
        )
    });
    entered_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    for ix in 1..=256 {
        assert!(delivery.send(record(ix, Level::Info)));
    }
    assert!(!delivery.send(record(300, Level::Info)));
    for ix in 301..365 {
        assert!(delivery.send(record(ix, Level::Error)));
    }
    assert!(!delivery.send(record(400, Level::Error)));
    assert_eq!(state.snapshot().pending(), 320);
    assert_eq!(state.snapshot().dropped_at(Level::Info), 1);
    assert_eq!(state.snapshot().dropped_at(Level::Error), 1);
    delivery.close();
    delivery.abandon();
    assert_eq!(state.snapshot().abandoned(), 320);
    assert_eq!(state.snapshot().in_flight(), 1);
    release_tx.send(()).unwrap();
    thread.join().unwrap();
    assert_eq!(state.snapshot().written(), 1);
}

#[test]
fn failed_pair_member_accounts_for_its_already_accepted_queue() {
    let text = SinkState::new(true);
    let json = SinkState::new(true);
    let delivery = Delivery::new(vec![text.clone(), json.clone()]);
    for ix in 1..=3 {
        assert!(delivery.send(record(ix, Level::Info)));
    }
    let first = delivery.receive(Duration::ZERO).unwrap();
    text.fail(&io::Error::from(io::ErrorKind::StorageFull));
    json.complete(first.sequence);
    for _ in 0..2 {
        let next = delivery.receive(Duration::ZERO).unwrap();
        json.complete(next.sequence);
    }
    assert_eq!(text.snapshot().pending(), 0);
    assert_eq!(text.snapshot().abandoned(), 2);
    assert_eq!(text.snapshot().write_indeterminate(), 1);
    assert_eq!(json.snapshot().written(), 3);
}

#[test]
fn failing_sink_never_blocks_an_independent_healthy_sink() {
    struct Failed;
    impl Write for Failed {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::ErrorKind::StorageFull.into())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    struct Memory(Arc<Mutex<Vec<u8>>>);
    impl Write for Memory {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let first = Delivery::new(vec![SinkState::new(true)]);
    let second = Delivery::new(vec![SinkState::new(true)]);
    first.send(record(1, Level::Error));
    second.send(record(1, Level::Error));
    first.close();
    second.close();
    let output = Arc::new(Mutex::new(Vec::new()));
    stderr_worker(first.clone(), Failed);
    stderr_worker(second.clone(), Memory(output.clone()));
    assert_eq!(first.states[0].snapshot().write_failed(), 1);
    assert_eq!(second.states[0].snapshot().written(), 1);
    assert_eq!(&*output.lock().unwrap(), b"safe\n");
}
