use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

use octarium_protocol::{
    ChannelId, Epoch, FrameKind, HEADER_BYTES, Limits, OperationResult, Outcome, RequestId,
    deserialize, encode_payload,
};
use octarium_transport::{Transport, TransportError};

use super::{
    super::writer::{
        PongQueue, PriorityFrames, WRITER_QUEUE, WRITER_QUEUE_BYTES, Writer, writer_loop,
    },
    decoded,
};

struct GateTransport {
    seen: mpsc::Sender<Vec<u8>>,
    proceed: mpsc::Receiver<()>,
}

impl Transport for GateTransport {
    fn send(&mut self, frame: &[u8]) -> std::result::Result<(), TransportError> {
        self.seen
            .send(frame.to_vec())
            .map_err(|_| TransportError::Closed)?;
        self.proceed
            .recv_timeout(Duration::from_secs(2))
            .map_err(|_| TransportError::Timeout)?;
        Ok(())
    }
    fn receive(&mut self) -> std::result::Result<Vec<u8>, TransportError> {
        Err(TransportError::Closed)
    }
}

struct Lane {
    writer: Writer,
    seen: mpsc::Receiver<Vec<u8>>,
    proceed: mpsc::Sender<()>,
    done: mpsc::Receiver<()>,
    join: Option<thread::JoinHandle<()>>,
}

impl Lane {
    fn new() -> Self {
        let (sender, receiver) = mpsc::sync_channel(WRITER_QUEUE);
        let writer = Writer {
            sender,
            priority: Arc::new(PriorityFrames::default()),
            channel: ChannelId::CONTROL,
            limits: Limits::default(),
            closed: Arc::new(AtomicBool::new(false)),
            shutdown: Arc::new(Mutex::new(None)),
            queued_bytes: Arc::new(AtomicUsize::new(0)),
            next_transfer: Arc::new(AtomicU64::new(1)),
        };
        let (seen_send, seen) = mpsc::channel();
        let (proceed, proceed_receive) = mpsc::channel();
        let lane = Box::new(GateTransport {
            seen: seen_send,
            proceed: proceed_receive,
        });
        let (done_send, done) = mpsc::channel();
        let closed = writer.closed.clone();
        let shutdown = writer.shutdown.clone();
        let bytes = writer.queued_bytes.clone();
        let priority = writer.priority.clone();
        let join = thread::spawn(move || {
            writer_loop(lane, receiver, closed, shutdown, bytes, priority);
            let _ = done_send.send(());
        });
        Self {
            writer,
            seen,
            proceed,
            done,
            join: Some(join),
        }
    }

    fn next(&self) -> (FrameKind, Vec<u8>) {
        decoded(
            &self
                .seen
                .recv_timeout(Duration::from_secs(1))
                .expect("next physical frame"),
        )
    }
    fn release(&self) {
        self.proceed.send(()).unwrap();
    }
}

impl Drop for Lane {
    fn drop(&mut self) {
        self.writer.closed.store(true, Ordering::Release);
        let _ = self.proceed.send(());
        // Wake even an old writer blocked in receiver.recv().
        let _ = self.writer.sender.try_send(Vec::new());
        if let Some(join) = self.join.take() {
            let _ = self.done.recv_timeout(Duration::from_secs(3));
            join.join().unwrap();
        }
    }
}

fn frame(kind: FrameKind, tag: u8) -> Vec<u8> {
    encode_payload(kind, ChannelId::CONTROL, &[tag], &Limits::default()).unwrap()
}

#[test]
fn pongs_overtake_queued_business_but_do_not_reorder_or_starve_it() {
    let lane = Lane::new();
    assert!(
        lane.writer
            .enqueue(frame(FrameKind::Result, 0), Duration::ZERO)
    );
    assert_eq!(lane.next(), (FrameKind::Result, vec![0])); // in-flight, cannot preempt
    for tag in 1..=2 {
        assert!(
            lane.writer
                .enqueue(frame(FrameKind::Result, tag), Duration::ZERO)
        );
    }
    for tag in 10..=15 {
        assert!(lane.writer.enqueue_pong(frame(FrameKind::Pong, tag)));
    }
    lane.release();
    let mut observed = Vec::new();
    for _ in 0..8 {
        observed.push(lane.next());
        lane.release();
    }
    assert_eq!(
        observed[0],
        (FrameKind::Pong, vec![10]),
        "a queued response must not block Pong admission"
    );
    assert_eq!(
        observed[4],
        (FrameKind::Result, vec![1]),
        "four Pongs must yield a turn to business"
    );
    let business: Vec<_> = observed
        .iter()
        .filter(|(kind, _)| *kind == FrameKind::Result)
        .map(|(_, tag)| tag.clone())
        .collect();
    assert_eq!(business, vec![vec![1], vec![2]]);
    let pongs: Vec<_> = observed
        .iter()
        .filter(|(kind, _)| *kind == FrameKind::Pong)
        .map(|(_, tag)| tag.clone())
        .collect();
    assert_eq!(pongs, (10..=15).map(|tag| vec![tag]).collect::<Vec<_>>());
}

#[test]
fn pong_reserve_is_bounded_by_slots_and_bytes_and_releases_both() {
    let queue = PongQueue::default();
    for tag in 0..8 {
        assert!(queue.push(frame(FrameKind::Pong, tag)).is_ok());
    }
    assert!(queue.push(frame(FrameKind::Pong, 8)).is_err());
    for tag in 0..8 {
        assert_eq!(decoded(&queue.pop().unwrap()), (FrameKind::Pong, vec![tag]));
    }
    assert!(queue.pop().is_none());
    let ceiling = Limits::CEILING.max_control_frame as usize + HEADER_BYTES;
    assert!(queue.push(vec![0; ceiling + 1]).is_err());
    assert!(queue.push(vec![0; ceiling]).is_ok());
    assert!(queue.push(vec![0]).is_err());
    assert_eq!(queue.pop().unwrap().len(), ceiling);
    assert!(queue.push(frame(FrameKind::Pong, 9)).is_ok());
}

#[test]
fn small_receipts_pass_queued_bulk_frames_and_yield_after_a_burst() {
    let lane = Lane::new();
    assert!(
        lane.writer
            .enqueue(frame(FrameKind::Chunk, 0), Duration::ZERO)
    );
    assert_eq!(lane.next(), (FrameKind::Chunk, vec![0]));
    for tag in 1..=2 {
        assert!(
            lane.writer
                .enqueue(frame(FrameKind::Chunk, tag), Duration::ZERO)
        );
    }
    for sequence in 10..=15 {
        lane.writer.send_receipt(OperationResult::new(
            RequestId::new("test", Epoch(1), sequence),
            Outcome::completed(serde_json::Value::Null),
        ));
    }
    lane.release();

    for expected in [10, 11, 12, 13, 1, 14, 15, 2] {
        let (kind, payload) = lane.next();
        let actual = match kind {
            FrameKind::Chunk => u64::from(payload[0]),
            FrameKind::Result => {
                deserialize::<OperationResult>(&payload)
                    .unwrap()
                    .id
                    .sequence
            }
            other => panic!("unexpected frame {other:?}"),
        };
        assert_eq!(actual, expected);
        lane.release();
    }
}

#[test]
fn large_receipts_stay_on_the_bulk_fifo() {
    let lane = Lane::new();
    assert!(
        lane.writer
            .enqueue(frame(FrameKind::Chunk, 0), Duration::ZERO)
    );
    assert_eq!(lane.next(), (FrameKind::Chunk, vec![0]));
    assert!(
        lane.writer
            .enqueue(frame(FrameKind::Chunk, 1), Duration::ZERO)
    );
    lane.writer.send_receipt(OperationResult::new(
        RequestId::new("test", Epoch(1), 2),
        Outcome::completed(serde_json::Value::String("x".repeat(32 * 1024))),
    ));
    lane.release();
    assert_eq!(lane.next(), (FrameKind::Chunk, vec![1]));
    lane.release();
    assert_eq!(lane.next().0, FrameKind::Result);
    lane.release();
}

#[test]
fn writer_failure_fences_queued_control_and_business_frames() {
    struct Failing(mpsc::Sender<()>);
    impl Transport for Failing {
        fn send(&mut self, _: &[u8]) -> std::result::Result<(), TransportError> {
            self.0.send(()).unwrap();
            Err(TransportError::Timeout)
        }
        fn receive(&mut self) -> std::result::Result<Vec<u8>, TransportError> {
            unreachable!()
        }
    }
    let (sender, receiver) = mpsc::sync_channel(2);
    let business = frame(FrameKind::Result, 1);
    let queued_bytes = Arc::new(AtomicUsize::new(business.len()));
    sender.send(business).unwrap();
    let priority = Arc::new(PriorityFrames::default());
    assert!(priority.pongs.push(frame(FrameKind::Pong, 2)).is_ok());
    let closed = Arc::new(AtomicBool::new(false));
    let (attempts, observed) = mpsc::channel();
    writer_loop(
        Box::new(Failing(attempts)),
        receiver,
        closed.clone(),
        Arc::new(Mutex::new(None)),
        queued_bytes,
        priority,
    );
    assert!(closed.load(Ordering::Acquire));
    assert_eq!(
        observed.try_iter().count(),
        1,
        "nothing may follow a partial write"
    );
    drop(sender);
}

#[test]
fn closing_an_idle_lane_stops_the_writer_while_producers_still_exist() {
    let mut lane = Lane::new();
    lane.writer.closed.store(true, Ordering::Release);
    lane.done
        .recv_timeout(Duration::from_secs(1))
        .expect("closed idle writer exits");
    lane.join.take().unwrap().join().unwrap();
}

#[test]
fn an_idle_writer_services_pong_without_waiting_for_a_business_frame() {
    let lane = Lane::new();
    // The bound is deliberately generous; it verifies an idle writer wakes,
    // not a real-time 5 ms latency guarantee under arbitrary system load.
    assert!(lane.writer.enqueue_pong(frame(FrameKind::Pong, 3)));
    assert_eq!(lane.next(), (FrameKind::Pong, vec![3]));
    lane.release();
}

#[test]
fn a_full_business_byte_budget_does_not_consume_the_pong_reserve() {
    let (sender, _receiver) = mpsc::sync_channel(1);
    let writer = Writer {
        sender,
        priority: Arc::new(PriorityFrames::default()),
        channel: ChannelId::CONTROL,
        limits: Limits::default(),
        closed: Arc::new(AtomicBool::new(false)),
        shutdown: Arc::new(Mutex::new(None)),
        queued_bytes: Arc::new(AtomicUsize::new(WRITER_QUEUE_BYTES)),
        next_transfer: Arc::new(AtomicU64::new(1)),
    };
    assert!(
        writer.enqueue_pong(frame(FrameKind::Pong, 7)),
        "Pong has an independent bounded reserve"
    );
    assert_eq!(
        writer.queued_bytes.load(Ordering::Acquire),
        WRITER_QUEUE_BYTES
    );
    assert!(!writer.is_closed());
}
