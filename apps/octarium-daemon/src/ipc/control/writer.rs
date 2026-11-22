//! One physical writer, with independent reserves for Pong and small receipts.
//!
//! Scheduling is at complete-frame boundaries. Subscription events, bootstrap
//! replies and all chunked transfers stay on the regular FIFO.
//!
//! Business frames are serialized once, then either encoded as one control
//! frame or split into bounded chunks. Every terminal outcome is owned by the
//! first close reason recorded here.
use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        mpsc::{self, TrySendError},
    },
    thread,
    time::{Duration, Instant},
};

use octarium_protocol::{
    ChannelId, ChunkTarget, CodecError, FrameKind, HistoryData, Limits, OperationResult, Outcome,
    RequestId, encode, encode_payload, serialize, split_borrowed,
};
use octarium_sync::PoisonExt;
use octarium_transport::{FRAME_WRITE_TIMEOUT, Transport, TransportError, send_frame};
use octarium_wire::{
    error::{WireBackendError, WireErrorCode},
    lifecycle::WireSubscriptionEvent,
};

use crate::ipc::outcome;

/// Frames queued for one client before a slow consumer is told to resync.
#[cfg(not(test))]
const WRITER_QUEUE: usize = 512;
#[cfg(test)]
pub(super) const WRITER_QUEUE: usize = 512;
/// Bytes queued for one client; a slow consumer cannot pin hundreds of large
/// result or event frames even when the slot count is still available.
#[cfg(not(test))]
const WRITER_QUEUE_BYTES: usize = 8 * 1024 * 1024;
#[cfg(test)]
pub(super) const WRITER_QUEUE_BYTES: usize = 8 * 1024 * 1024;
/// How long a terminal result may wait for room in the writer queue before the
/// daemon closes the lane instead of pinning an executor thread indefinitely.
pub(crate) const RESULT_DELIVERY_TIMEOUT: Duration = Duration::from_secs(2);

type FrameSender = mpsc::SyncSender<Vec<u8>>;
#[derive(Clone)]
pub(crate) struct Writer {
    sender: FrameSender,
    priority: Arc<PriorityFrames>,
    channel: ChannelId,
    limits: Limits,
    closed: Arc<AtomicBool>,
    shutdown: Arc<Mutex<Option<Box<dyn Transport>>>>,
    queued_bytes: Arc<AtomicUsize>,
    next_transfer: Arc<AtomicU64>,
}

/// Keep the serialized object when it needs chunking instead of serializing
/// the same full snapshot again after discovering the frame limit.
pub(crate) enum PreparedPayload {
    Frame(Vec<u8>),
    Chunked(Vec<u8>),
}

#[derive(Debug)]
enum ChunkSendError {
    Oversized,
    Delivery,
}

/// Serialize large bootstrap replies without first cloning them into a JSON
/// value. These private types preserve the public OperationResult wire shape.
#[derive(serde::Serialize)]
struct CompletedResult<T> {
    id: RequestId,
    outcome: CompletedOutcome<T>,
}

#[derive(serde::Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
enum CompletedOutcome<T> {
    Completed { body: T },
}

struct HistoryStream<'a> {
    writer: &'a Writer,
    sequence: u64,
    offset: u64,
    capacity: usize,
}

impl HistoryStream<'_> {
    fn send(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        let frame = HistoryData {
            sequence: self.sequence,
            offset: self.offset,
            bytes,
        }
        .encode(self.writer.channel, &self.writer.limits)
        .map_err(std::io::Error::other)?;
        if !self.writer.enqueue(frame, RESULT_DELIVERY_TIMEOUT) {
            self.writer.close(CloseReason::PeerStoppedReading);
            return Err(std::io::ErrorKind::BrokenPipe.into());
        }
        self.offset += bytes.len() as u64;
        Ok(())
    }
}

impl std::io::Write for HistoryStream<'_> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let n = bytes.len().min(self.capacity);
        if n > 0 {
            self.send(&bytes[..n])?;
        }
        Ok(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CloseReason {
    PeerStoppedReading,
    SerializeResult,
    EncodeResult,
    WriterGone,
    EndOfStream,
    SubscriptionLoss,
    #[cfg(test)]
    ResyncBarrier,
    ReadTransport,
    WriteTransport,
    Protocol,
}

impl CloseReason {
    const fn label(self) -> &'static str {
        match self {
            Self::PeerStoppedReading => "peer_stopped_reading",
            Self::SerializeResult => "serialize_result",
            Self::EncodeResult => "encode_result",
            Self::WriterGone => "writer_gone",
            Self::EndOfStream => "end_of_stream",
            Self::SubscriptionLoss => "subscription_loss",
            #[cfg(test)]
            Self::ResyncBarrier => "resync_barrier",
            Self::ReadTransport => "read_transport",
            Self::WriteTransport => "write_transport",
            Self::Protocol => "protocol",
        }
    }
}
impl Writer {
    /// Start the dedicated writer thread for one control lane.
    pub(super) fn spawn(
        writer_lane: Box<dyn Transport>,
        shutdown_lane: Box<dyn Transport>,
        channel: ChannelId,
        limits: Limits,
    ) -> anyhow::Result<Self> {
        let (sender, receiver) = mpsc::sync_channel::<Vec<u8>>(WRITER_QUEUE);
        let closed = Arc::new(AtomicBool::new(false));
        let shutdown = Arc::new(Mutex::new(Some(shutdown_lane)));
        let queued_bytes = Arc::new(AtomicUsize::new(0));
        let priority = Arc::new(PriorityFrames::default());
        let writer = Self {
            sender,
            priority: priority.clone(),
            channel,
            limits,
            closed: closed.clone(),
            shutdown: shutdown.clone(),
            queued_bytes: queued_bytes.clone(),
            next_transfer: Arc::new(AtomicU64::new(1)),
        };
        thread::Builder::new()
            .name("octarium-daemon-writer".to_owned())
            .spawn(move || {
                writer_loop(
                    writer_lane,
                    receiver,
                    closed,
                    shutdown,
                    queued_bytes,
                    priority,
                );
            })
            .map_err(|error| {
                writer.close(CloseReason::WriteTransport);
                anyhow::Error::new(error).context("spawning the connection writer")
            })?;
        Ok(writer)
    }

    #[cfg(test)]
    pub(crate) fn for_test(sender: FrameSender, limits: Limits) -> Self {
        Self::for_test_with_queued_bytes(sender, limits, 0)
    }

    #[cfg(test)]
    pub(crate) fn for_test_with_queued_bytes(
        sender: FrameSender,
        limits: Limits,
        queued_bytes: usize,
    ) -> Self {
        Self {
            sender,
            priority: Arc::new(PriorityFrames::default()),
            channel: ChannelId::CONTROL,
            limits,
            closed: Arc::new(AtomicBool::new(false)),
            shutdown: Arc::new(Mutex::new(None)),
            queued_bytes: Arc::new(AtomicUsize::new(queued_bytes)),
            next_transfer: Arc::new(AtomicU64::new(1)),
        }
    }

    #[cfg(test)]
    pub(super) fn spawn_test_lane(
        lane: Box<dyn Transport>,
        limits: Limits,
        on_exit: mpsc::Sender<()>,
    ) -> (Self, thread::JoinHandle<()>) {
        let (sender, receiver) = mpsc::sync_channel(WRITER_QUEUE);
        let writer = Self::for_test(sender, limits);
        let join = writer.spawn_test_loop(lane, receiver, on_exit);
        (writer, join)
    }

    #[cfg(test)]
    pub(super) fn spawn_test_loop(
        &self,
        lane: Box<dyn Transport>,
        receiver: mpsc::Receiver<Vec<u8>>,
        on_exit: mpsc::Sender<()>,
    ) -> thread::JoinHandle<()> {
        let closed = self.closed.clone();
        let shutdown = self.shutdown.clone();
        let bytes = self.queued_bytes.clone();
        let priority = self.priority.clone();
        thread::spawn(move || {
            writer_loop(lane, receiver, closed, shutdown, bytes, priority);
            let _ = on_exit.send(());
        })
    }

    #[cfg(test)]
    pub(super) fn channel(&self) -> ChannelId {
        self.channel
    }

    #[cfg(test)]
    pub(super) fn limits(&self) -> Limits {
        self.limits
    }

    #[cfg(test)]
    pub(super) fn next_transfer(&self) -> u64 {
        self.next_transfer.load(Ordering::Relaxed)
    }

    #[cfg(test)]
    pub(super) fn try_send_raw(&self, frame: Vec<u8>) -> Result<(), mpsc::TrySendError<Vec<u8>>> {
        self.sender.try_send(frame)
    }

    #[cfg(test)]
    pub(super) fn wake_test_sender(&self) {
        let _ = self.sender.try_send(Vec::new());
    }

    #[cfg(test)]
    pub(super) fn run_test_loop_with_pong(
        lane: Box<dyn Transport>,
        receiver: mpsc::Receiver<Vec<u8>>,
        queued_bytes: Arc<AtomicUsize>,
        pong: Vec<u8>,
    ) -> bool {
        let priority = Arc::new(PriorityFrames::default());
        assert!(priority.pongs.push(pong).is_ok());
        let closed = Arc::new(AtomicBool::new(false));
        writer_loop(
            lane,
            receiver,
            closed.clone(),
            Arc::new(Mutex::new(None)),
            queued_bytes,
            priority,
        );
        closed.load(Ordering::Acquire)
    }

    #[cfg(test)]
    pub(super) fn queued_bytes(&self) -> usize {
        self.queued_bytes.load(Ordering::Acquire)
    }

    #[cfg(test)]
    pub(super) fn queued_bytes_handle(&self) -> Arc<AtomicUsize> {
        self.queued_bytes.clone()
    }

    #[cfg(test)]
    pub(super) fn force_close(&self) {
        self.closed.store(true, Ordering::Release);
    }

    pub(crate) fn send_result(&self, result: OperationResult) {
        self.deliver_result(result);
    }

    /// Whether the original result was queued, rather than an Oversized
    /// replacement. Subscription ownership is committed only after this succeeds.
    pub(crate) fn deliver_result(&self, result: OperationResult) -> bool {
        let id = result.id.clone();
        self.deliver_prepared_result(id, self.prepare_payload(FrameKind::Result, result))
    }

    pub(super) fn send_history_page(
        &self,
        id: &RequestId,
        page: &octarium_wire::catalog::WireQueryResult,
    ) {
        use std::io::Write as _;

        let started = Instant::now();
        let capacity = HistoryData::fragment_capacity(&self.limits, self.channel);
        if capacity == 0 {
            self.close(CloseReason::EncodeResult);
            crate::logging::history_delivery(id.sequence, false, 0, started.elapsed());
            return;
        }
        let mut stream = std::io::BufWriter::with_capacity(
            capacity,
            HistoryStream {
                writer: self,
                sequence: id.sequence,
                offset: 0,
                capacity,
            },
        );
        let sent = serde_json::to_writer(&mut stream, page).is_ok()
            && stream.flush().is_ok()
            && stream.get_mut().send(&[]).is_ok();
        // Do not retry a buffered fragment on drop after a partial transfer.
        let (stream, _) = stream.into_parts();
        if !sent {
            // A prefix could already be on the wire. Invalidate partial reads.
            self.close(CloseReason::SerializeResult);
        }
        crate::logging::history_delivery(id.sequence, sent, stream.offset, started.elapsed());
    }

    pub(super) fn send_receipt(&self, result: OperationResult) {
        let id = result.id.clone();
        let prepared = match self.prepare_payload(FrameKind::Result, result) {
            Ok(PreparedPayload::Frame(frame)) if !self.is_closed() => {
                match self.priority.receipts.push(frame) {
                    Ok(()) => return,
                    Err(frame) => Ok(PreparedPayload::Frame(frame)),
                }
            }
            prepared => prepared,
        };
        self.deliver_prepared_result(id, prepared);
    }

    /// Encode a bounded completion before entering authority locks. Guarded
    /// metadata replies must never queue a partial result or wait under a lock.
    pub(crate) fn prepare_metadata_result(
        &self,
        id: RequestId,
        body: bool,
    ) -> Result<Vec<u8>, WireBackendError> {
        match self.prepare_payload(
            FrameKind::Result,
            CompletedResult {
                id,
                outcome: CompletedOutcome::Completed { body },
            },
        ) {
            Ok(PreparedPayload::Frame(frame)) => Ok(frame),
            _ => Err(WireBackendError::new(
                WireErrorCode::Oversized,
                "metadata result does not fit a frame",
            )),
        }
    }

    pub(crate) fn deliver_completed<T: serde::Serialize>(&self, id: RequestId, body: T) -> bool {
        let result = CompletedResult {
            id: id.clone(),
            outcome: CompletedOutcome::Completed { body },
        };
        match self.prepare_payload(FrameKind::Result, result) {
            Err(CodecError::Encode(error)) => {
                self.send_result(OperationResult::new(
                    id,
                    Outcome::failed(octarium_protocol::ErrorBody::new(
                        "encode_failed",
                        format!("the daemon could not encode its answer: {error}"),
                    )),
                ));
                // Delivering a replacement failure does not commit ownership of
                // the subscription whose snapshot could not be serialized.
                false
            }
            prepared => self.deliver_prepared_result(id, prepared),
        }
    }

    fn deliver_prepared_result(
        &self,
        id: RequestId,
        prepared: std::result::Result<PreparedPayload, CodecError>,
    ) -> bool {
        match prepared {
            Ok(PreparedPayload::Frame(frame)) => {
                let sent = self.enqueue(frame, RESULT_DELIVERY_TIMEOUT);
                if !sent {
                    self.close(CloseReason::PeerStoppedReading);
                }
                sent
            }
            Ok(PreparedPayload::Chunked(bytes)) => {
                match self.send_chunked(ChunkTarget::Result(id.clone()), &bytes) {
                    Ok(()) => true,
                    Err(ChunkSendError::Oversized) => {
                        self.send_failed(
                            id,
                            WireBackendError::new(
                                WireErrorCode::Oversized,
                                format!(
                                    "result of {} bytes exceeds the {} byte chunk limit",
                                    bytes.len(),
                                    self.limits.max_chunked_bytes
                                ),
                            ),
                        );
                        false
                    }
                    // Delivery may have sent an arbitrary prefix. Closing
                    // discards the peer's partial assembly and preserves Unknown.
                    Err(ChunkSendError::Delivery) => false,
                }
            }
            Err(error) => {
                eprintln!("encoding result for {}: {error}", id.sequence);
                self.close(if matches!(error, CodecError::Encode(_)) {
                    CloseReason::SerializeResult
                } else {
                    CloseReason::EncodeResult
                });
                false
            }
        }
    }

    /// Serialize once and release the owned wire snapshot before allocating a
    /// complete frame or waiting for any chunk to enter the writer queue.
    pub(crate) fn prepare_payload<T: serde::Serialize>(
        &self,
        kind: FrameKind,
        payload: T,
    ) -> std::result::Result<PreparedPayload, CodecError> {
        let serialized = serialize(&payload);
        drop(payload);
        let bytes = serialized?;
        match encode_payload(kind, self.channel, &bytes, &self.limits) {
            Ok(frame) => Ok(PreparedPayload::Frame(frame)),
            Err(CodecError::FrameTooLarge { .. }) => {
                // A large snapshot can sit just over a Vec growth boundary.
                // Do not retain up to twice its JSON length for every chunk
                // and every queue wait throughout the transfer.
                Ok(PreparedPayload::Chunked(
                    bytes.into_boxed_slice().into_vec(),
                ))
            }
            Err(error) => Err(error),
        }
    }

    pub(super) fn enqueue_pong(&self, frame: Vec<u8>) -> bool {
        let deadline = Instant::now() + Duration::from_millis(20);
        let mut frame = frame;
        loop {
            if self.is_closed() {
                return false;
            }
            frame = match self.priority.pongs.push(frame) {
                Ok(()) => return true,
                Err(frame) => frame,
            };
            if Instant::now() >= deadline {
                return false;
            }
            thread::sleep(Duration::from_millis(2));
        }
    }

    /// A single nonblocking enqueue under source guards. The caller handles
    /// delivery failure after dropping those guards; no transport teardown here.
    pub(crate) fn try_enqueue_guarded(&self, frame: Vec<u8>) -> bool {
        self.try_enqueue_guarded_or_return(frame).is_ok()
    }

    /// Return an unsent frame so callers can retry off-lock and recheck custody.
    pub(crate) fn try_enqueue_guarded_or_return(&self, frame: Vec<u8>) -> Result<(), Vec<u8>> {
        if self.is_closed() {
            return Err(frame);
        }
        let length = frame.len();
        let reserved = self.queued_bytes.fetch_add(length, Ordering::AcqRel) + length;
        let result = if reserved <= WRITER_QUEUE_BYTES {
            self.sender.try_send(frame).map_err(|error| match error {
                std::sync::mpsc::TrySendError::Full(frame)
                | std::sync::mpsc::TrySendError::Disconnected(frame) => frame,
            })
        } else {
            Err(frame)
        };
        if result.is_err() {
            self.queued_bytes.fetch_sub(length, Ordering::AcqRel);
        }
        result
    }

    /// Encode and queue one frame, waiting for a bounded writer-queue slot.
    #[cfg(test)]
    pub(super) fn enqueue_for_test(&self, frame: Vec<u8>, timeout: Duration) -> bool {
        self.enqueue(frame, timeout)
    }

    fn enqueue(&self, frame: Vec<u8>, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let mut pending = frame;
        loop {
            if self.closed.load(Ordering::Acquire) {
                return false;
            }
            let length = pending.len();
            let reserved = self.queued_bytes.fetch_add(length, Ordering::AcqRel) + length;
            if reserved > WRITER_QUEUE_BYTES {
                self.queued_bytes.fetch_sub(length, Ordering::AcqRel);
                if Instant::now() < deadline {
                    thread::sleep(Duration::from_millis(2));
                    continue;
                }
                return false;
            }
            match self.sender.try_send(pending) {
                Ok(()) => return true,
                Err(TrySendError::Disconnected(_)) => {
                    self.queued_bytes.fetch_sub(length, Ordering::AcqRel);
                    self.close(CloseReason::WriterGone);
                    return false;
                }
                Err(TrySendError::Full(returned)) => {
                    self.queued_bytes.fetch_sub(length, Ordering::AcqRel);
                    if Instant::now() >= deadline {
                        return false;
                    }
                    pending = returned;
                    thread::sleep(Duration::from_millis(2));
                }
            }
        }
    }

    /// Distinguish a preflight object refusal from delivery failure. Once a
    /// transfer may have started, never reuse the lane with a partial assembly.
    fn send_chunked(
        &self,
        target: ChunkTarget,
        bytes: &[u8],
    ) -> std::result::Result<(), ChunkSendError> {
        if bytes.len() as u64 > u64::from(self.limits.max_chunked_bytes) {
            return Err(ChunkSendError::Oversized);
        }
        let transfer = self.next_transfer.fetch_add(1, Ordering::Relaxed);
        let frames = match split_borrowed(&target, transfer, bytes) {
            Ok(frames) => frames,
            Err(error) => {
                eprintln!("cannot chunk a daemon payload: {error}");
                self.close(CloseReason::EncodeResult);
                return Err(ChunkSendError::Delivery);
            }
        };
        for chunk in frames {
            let frame = match octarium_protocol::encode_chunk(&chunk, &self.limits) {
                Ok(frame) => frame,
                Err(error) => {
                    eprintln!("encoding a daemon chunk: {error}");
                    self.close(CloseReason::EncodeResult);
                    return Err(ChunkSendError::Delivery);
                }
            };
            if !self.enqueue(frame, RESULT_DELIVERY_TIMEOUT) {
                self.close(CloseReason::PeerStoppedReading);
                return Err(ChunkSendError::Delivery);
            }
        }
        Ok(())
    }

    pub(crate) fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }

    pub(crate) fn send_failed(&self, id: octarium_protocol::RequestId, error: WireBackendError) {
        self.send_result(OperationResult::new(id, outcome::failed(error)));
    }

    pub(crate) fn try_frame<T: serde::Serialize>(&self, kind: FrameKind, payload: &T) -> bool {
        if self.closed.load(Ordering::Acquire) {
            return false;
        }
        match encode(kind, self.channel, payload, &self.limits) {
            Ok(frame) => self.enqueue(frame, Duration::ZERO),
            Err(error) => {
                eprintln!("encoding a daemon frame: {error}");
                false
            }
        }
    }

    /// Send one incremental event, fragmenting it when it exceeds the frame
    /// limit. A false result means the event was not queued and the caller must
    /// publish a resync barrier instead of silently losing it.
    pub(crate) fn send_event(&self, event: WireSubscriptionEvent) -> bool {
        if self.closed.load(Ordering::Acquire) {
            return false;
        }
        let subscription = event.subscription;
        match self.prepare_payload(FrameKind::Event, event) {
            Ok(PreparedPayload::Frame(frame)) => self.enqueue(frame, Duration::from_millis(20)),
            Ok(PreparedPayload::Chunked(bytes)) => self
                .send_chunked(ChunkTarget::Event(subscription), &bytes)
                .is_ok(),
            Err(error) => {
                eprintln!("encoding a daemon event: {error}");
                false
            }
        }
    }

    /// Serialize off-lock, then let the observer fence each nonblocking enqueue.
    /// On failure it sends a stream-local barrier to discard any partial transfer.
    pub(crate) fn send_guarded_event(
        &self,
        event: WireSubscriptionEvent,
        mut enqueue: impl FnMut(Vec<u8>) -> Result<(), WireBackendError>,
    ) -> Result<(), WireBackendError> {
        let target = ChunkTarget::Event(event.subscription);
        let oversized = || {
            WireBackendError::new(
                WireErrorCode::Oversized,
                "subscription event exceeds negotiated limits",
            )
        };
        match self
            .prepare_payload(FrameKind::Event, event)
            .map_err(|_| oversized())?
        {
            PreparedPayload::Frame(frame) => enqueue(frame),
            PreparedPayload::Chunked(bytes) => {
                if bytes.len() as u64 > u64::from(self.limits.max_chunked_bytes) {
                    return Err(oversized());
                }
                let transfer = self.next_transfer.fetch_add(1, Ordering::Relaxed);
                for chunk in split_borrowed(&target, transfer, &bytes).map_err(|_| oversized())? {
                    enqueue(
                        octarium_protocol::encode_chunk(&chunk, &self.limits)
                            .map_err(|_| oversized())?,
                    )?;
                }
                Ok(())
            }
        }
    }

    /// Close both directions. A result that could not be delivered leaves the
    /// operation's outcome unknown to the peer; the client discovers that from
    /// the closed lane and must reconcile instead of receiving a made-up result.
    pub(crate) fn close(&self, reason: CloseReason) {
        self.close_with(reason, None);
    }

    /// Close on behalf of a caller that holds the transport error which caused
    /// the transition, so the durable log keeps the original cause.
    pub(crate) fn close_with(&self, reason: CloseReason, error: Option<&TransportError>) -> bool {
        close_lane(&self.closed, &self.shutdown, reason, error)
    }
}

const PONG_SLOTS: usize = 8;
// Accept even a negotiated ceiling-size opaque legacy probe. Normal client
// probes are 16 B; malformed/flooding peers cannot grow this queue unboundedly.
const PONG_BYTES: usize =
    Limits::CEILING.max_control_frame as usize + octarium_protocol::HEADER_BYTES;
const PONG_BURST: usize = 4;
const RECEIPT_SLOTS: usize = 16;
const RECEIPT_BYTES: usize = 256 * 1024;
const RECEIPT_FRAME_BYTES: usize = 16 * 1024;
const RECEIPT_BURST: usize = 4;
const WRITER_POLL: Duration = Duration::from_millis(5);

#[derive(Default)]
struct QueuedFrames {
    frames: VecDeque<Vec<u8>>,
    bytes: usize,
}

#[derive(Default)]
struct FrameReserve<const SLOTS: usize, const BYTES: usize, const MAX_FRAME: usize>(
    Mutex<QueuedFrames>,
);

#[cfg(test)]
#[derive(Default)]
pub(super) struct TestPongQueue(PongQueue);

#[cfg(test)]
impl TestPongQueue {
    pub(super) fn push(&self, frame: Vec<u8>) -> std::result::Result<(), Vec<u8>> {
        self.0.push(frame)
    }

    pub(super) fn pop(&self) -> Option<Vec<u8>> {
        self.0.pop()
    }
}

type PongQueue = FrameReserve<PONG_SLOTS, PONG_BYTES, PONG_BYTES>;
type ReceiptQueue = FrameReserve<RECEIPT_SLOTS, RECEIPT_BYTES, RECEIPT_FRAME_BYTES>;

#[derive(Default)]
struct PriorityFrames {
    pongs: PongQueue,
    receipts: ReceiptQueue,
}

impl<const SLOTS: usize, const BYTES: usize, const MAX_FRAME: usize>
    FrameReserve<SLOTS, BYTES, MAX_FRAME>
{
    fn push(&self, frame: Vec<u8>) -> std::result::Result<(), Vec<u8>> {
        if frame.len() > MAX_FRAME {
            return Err(frame);
        }
        let mut queue = self.0.lock_or_recover();
        if queue.frames.len() >= SLOTS || frame.len() > BYTES - queue.bytes {
            return Err(frame);
        }
        queue.bytes += frame.len();
        queue.frames.push_back(frame);
        Ok(())
    }

    fn pop(&self) -> Option<Vec<u8>> {
        let mut queue = self.0.lock_or_recover();
        let frame = queue.frames.pop_front()?;
        queue.bytes -= frame.len();
        Some(frame)
    }
}

fn writer_loop(
    mut lane: Box<dyn Transport>,
    receiver: mpsc::Receiver<Vec<u8>>,
    closed: Arc<AtomicBool>,
    shutdown: Arc<Mutex<Option<Box<dyn Transport>>>>,
    queued_bytes: Arc<AtomicUsize>,
    priority: Arc<PriorityFrames>,
) {
    use mpsc::TryRecvError;
    let mut pongs = 0;
    let mut receipts = 0;
    let mut waiting_frame = None;
    while !closed.load(Ordering::Acquire) {
        let frame = if pongs < PONG_BURST
            && let Some(frame) = priority.pongs.pop()
        {
            pongs += 1;
            frame
        } else if receipts < RECEIPT_BURST
            && let Some(frame) = priority.receipts.pop()
        {
            receipts += 1;
            frame
        } else {
            match waiting_frame.take().map_or_else(|| receiver.try_recv(), Ok) {
                Ok(frame) => {
                    queued_bytes.fetch_sub(frame.len(), Ordering::AcqRel);
                    pongs = 0;
                    receipts = 0;
                    frame
                }
                Err(TryRecvError::Disconnected) => {
                    // No producers remain; drain admitted priority frames.
                    if let Some(frame) = priority.pongs.pop().or_else(|| priority.receipts.pop()) {
                        frame
                    } else {
                        return;
                    }
                }
                Err(TryRecvError::Empty) => {
                    pongs = 0;
                    receipts = 0;
                    if let Some(frame) = priority.pongs.pop() {
                        pongs = 1;
                        frame
                    } else if let Some(frame) = priority.receipts.pop() {
                        receipts = 1;
                        frame
                    } else {
                        waiting_frame = receiver.recv_timeout(WRITER_POLL).ok();
                        // Wake up through the priority arbiter even when bulk
                        // work was what woke the writer. Keep its bytes charged.
                        continue;
                    }
                }
            }
        };
        if closed.load(Ordering::Acquire) {
            return;
        }
        if let Err(error) = send_frame(lane.as_mut(), &frame, FRAME_WRITE_TIMEOUT) {
            // First terminal transition owns the durable reason. Accepted work
            // continues; an undelivered outcome is unknown to this peer.
            close_lane(
                &closed,
                &shutdown,
                CloseReason::WriteTransport,
                Some(&error),
            );
            return;
        }
    }
}

fn close_lane(
    closed: &AtomicBool,
    shutdown: &Mutex<Option<Box<dyn Transport>>>,
    reason: CloseReason,
    error: Option<&TransportError>,
) -> bool {
    if closed.swap(true, Ordering::AcqRel) {
        return false;
    }
    if reason == CloseReason::EndOfStream {
        crate::logging::client_disconnected(crate::logging::Lane::Business, reason.label());
    } else {
        crate::logging::connection_failed(crate::logging::Lane::Business, reason.label(), error);
    }
    if let Some(mut lane) = shutdown.lock_or_recover().take() {
        let _ = lane.shutdown();
    }
    true
}

#[cfg(test)]
pub(super) fn close_lane_for_test(
    closed: &AtomicBool,
    shutdown: &Mutex<Option<Box<dyn Transport>>>,
    reason: CloseReason,
    error: Option<&TransportError>,
) -> bool {
    close_lane(closed, shutdown, reason, error)
}
