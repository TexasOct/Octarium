//! Bounded admission and result correlation shared by service implementations.
use crate::{BackendError, ErrorCode, RequestId, ServiceId};
use std::{
    num::NonZeroUsize,
    sync::{Arc, Condvar, Mutex, mpsc},
    time::Duration,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Cancellation {
    CancelledBeforeExecution,
    TooLate,
    OutcomeUncertain,
    AlreadyCompleted,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RequestPhase {
    Queued,
    Executing,
    DownstreamAccepted,
    Completed,
}
#[derive(Clone, Debug)]
pub enum RetainedOutcome {
    Pending(RequestPhase),
    Command(Result<Box<crate::CommandResult>, BackendError>),
    Query(Result<Box<crate::QueryResult>, BackendError>),
    Expired,
}
#[derive(Clone, Debug)]
pub enum RequestPoll<T> {
    Pending,
    Ready(Result<T, BackendError>),
}
struct State<T> {
    phase: RequestPhase,
    result: Option<Result<T, BackendError>>,
}
struct Shared<T> {
    state: Mutex<State<T>>,
    changed: Condvar,
}

/// Drop only releases this observer. The service retains the operation and outcome.
pub struct RequestHandle<T> {
    id: RequestId,
    shared: Arc<Shared<T>>,
}
impl<T> Clone for RequestHandle<T> {
    fn clone(&self) -> Self {
        Self {
            id: self.id.clone(),
            shared: self.shared.clone(),
        }
    }
}
impl<T: Clone> RequestHandle<T> {
    pub fn id(&self) -> &RequestId {
        &self.id
    }
    pub fn try_poll(&self) -> Result<RequestPoll<T>, BackendError> {
        let state = self.shared.state.try_lock().map_err(lock_error)?;
        Ok(match &state.result {
            Some(result) => RequestPoll::Ready(result.clone()),
            None => RequestPoll::Pending,
        })
    }
    /// Bounded waiting for worker/headless callers, never GPUI callbacks.
    pub fn wait_timeout(&self, timeout: Duration) -> Result<RequestPoll<T>, BackendError> {
        let state = self.shared.state.lock().map_err(|_| failed())?;
        let (state, _) = self
            .shared
            .changed
            .wait_timeout_while(state, timeout, |s| s.result.is_none())
            .map_err(|_| failed())?;
        Ok(match &state.result {
            Some(result) => RequestPoll::Ready(result.clone()),
            None => RequestPoll::Pending,
        })
    }
}
/// The service keeps a clone for cancellation and retained outcome lookup.
pub struct Completion<T> {
    id: RequestId,
    shared: Arc<Shared<T>>,
}
impl<T> Clone for Completion<T> {
    fn clone(&self) -> Self {
        Self {
            id: self.id.clone(),
            shared: self.shared.clone(),
        }
    }
}
impl<T: Clone> Completion<T> {
    pub fn id(&self) -> &RequestId {
        &self.id
    }
    pub fn handle(&self) -> RequestHandle<T> {
        RequestHandle {
            id: self.id.clone(),
            shared: self.shared.clone(),
        }
    }
    /// Returns false after pre-execution cancellation. Call before any effects.
    pub fn begin_execution(&self) -> Result<bool, BackendError> {
        let mut state = self.shared.state.lock().map_err(|_| failed())?;
        if state.phase != RequestPhase::Queued {
            return Ok(false);
        }
        state.phase = RequestPhase::Executing;
        Ok(true)
    }
    /// Call immediately after downstream acceptance, before publishing a receipt.
    pub fn downstream_accepted(&self) -> Result<(), BackendError> {
        let mut state = self.shared.state.lock().map_err(|_| failed())?;
        if state.phase != RequestPhase::Executing {
            return Err(BackendError::new(
                ErrorCode::InvalidInput,
                "request is not executing",
            ));
        }
        state.phase = RequestPhase::DownstreamAccepted;
        Ok(())
    }
    pub fn cancel(&self) -> Result<Cancellation, BackendError> {
        let mut state = self.shared.state.try_lock().map_err(lock_error)?;
        let result = match state.phase {
            RequestPhase::Queued => {
                state.phase = RequestPhase::Completed;
                state.result = Some(Err(BackendError::new(
                    ErrorCode::Cancelled,
                    "cancelled before execution",
                )));
                Cancellation::CancelledBeforeExecution
            }
            RequestPhase::Executing => Cancellation::OutcomeUncertain,
            RequestPhase::DownstreamAccepted => Cancellation::TooLate,
            RequestPhase::Completed => Cancellation::AlreadyCompleted,
        };
        drop(state);
        self.shared.changed.notify_all();
        Ok(result)
    }
    /// Terminal outcomes cannot overwrite cancellation or a previous completion.
    pub fn complete(&self, result: Result<T, BackendError>) -> Result<bool, BackendError> {
        let mut state = self.shared.state.lock().map_err(|_| failed())?;
        if state.phase == RequestPhase::Completed {
            return Ok(false);
        }
        if state.phase == RequestPhase::Queued {
            return Err(BackendError::new(
                ErrorCode::InvalidInput,
                "execution has not begun",
            ));
        }
        state.phase = RequestPhase::Completed;
        state.result = Some(result);
        drop(state);
        self.shared.changed.notify_all();
        Ok(true)
    }
    pub fn phase(&self) -> Result<RequestPhase, BackendError> {
        Ok(self.shared.state.try_lock().map_err(lock_error)?.phase)
    }
}
pub struct AdmittedRequest<P, T> {
    pub payload: P,
    pub completion: Completion<T>,
}
/// One service lifetime's request namespace, shared across command/query queues.
/// Identity and sequence travel together, so queues cannot mix service ownership.
#[derive(Clone)]
pub struct RequestSequence {
    inner: Arc<ServiceSequence>,
}
struct ServiceSequence {
    service: ServiceId,
    next: Mutex<u64>,
}
impl RequestSequence {
    pub fn new(service: ServiceId) -> Self {
        Self {
            inner: Arc::new(ServiceSequence {
                service,
                next: Mutex::new(0),
            }),
        }
    }
}
pub struct RequestQueue<P, T> {
    sequence: RequestSequence,
    sender: mpsc::SyncSender<AdmittedRequest<P, T>>,
}
pub struct RequestReceiver<P, T>(mpsc::Receiver<AdmittedRequest<P, T>>);
impl<P, T: Clone> RequestQueue<P, T> {
    pub fn bounded(service: ServiceId, capacity: NonZeroUsize) -> (Self, RequestReceiver<P, T>) {
        Self::bounded_with_sequence(RequestSequence::new(service), capacity)
    }
    pub fn bounded_with_sequence(
        sequence: RequestSequence,
        capacity: NonZeroUsize,
    ) -> (Self, RequestReceiver<P, T>) {
        let (sender, receiver) = mpsc::sync_channel(capacity.get());
        (Self { sequence, sender }, RequestReceiver(receiver))
    }
    /// Rejected payloads have no handle or externally observable operation ID.
    pub fn submit(&self, payload: P) -> Result<RequestHandle<T>, BackendError> {
        self.admit(payload).map(|(handle, _)| handle)
    }
    /// The backend retains control before exposing the observer handle to a client.
    pub fn admit(&self, payload: P) -> Result<(RequestHandle<T>, Completion<T>), BackendError> {
        let mut next = self.sequence.inner.next.try_lock().map_err(lock_error)?;
        let sequence = next
            .checked_add(1)
            .ok_or_else(|| BackendError::new(ErrorCode::Closed, "request sequence exhausted"))?;
        let completion = Completion {
            id: RequestId {
                service: self.sequence.inner.service.clone(),
                sequence,
            },
            shared: Arc::new(Shared {
                state: Mutex::new(State {
                    phase: RequestPhase::Queued,
                    result: None,
                }),
                changed: Condvar::new(),
            }),
        };
        let handle = completion.handle();
        let retained = completion.clone();
        self.sender
            .try_send(AdmittedRequest {
                payload,
                completion,
            })
            .map_err(|e| match e {
                mpsc::TrySendError::Full(_) => {
                    BackendError::new(ErrorCode::QueueFull, "service admission queue is full")
                }
                mpsc::TrySendError::Disconnected(_) => {
                    BackendError::new(ErrorCode::Closed, "service admission queue is closed")
                }
            })?;
        *next = sequence;
        Ok((handle, retained))
    }
}
impl<P, T> RequestReceiver<P, T> {
    pub fn try_recv(&self) -> Result<AdmittedRequest<P, T>, mpsc::TryRecvError> {
        self.0.try_recv()
    }
    pub fn recv_timeout(
        &self,
        timeout: Duration,
    ) -> Result<AdmittedRequest<P, T>, mpsc::RecvTimeoutError> {
        self.0.recv_timeout(timeout)
    }
}
pub(crate) fn failed() -> BackendError {
    BackendError::new(ErrorCode::WorkerFailed, "service state lock poisoned")
}
pub(crate) fn lock_error<T>(error: std::sync::TryLockError<T>) -> BackendError {
    match error {
        std::sync::TryLockError::WouldBlock => {
            BackendError::new(ErrorCode::Busy, "service state is busy")
        }
        std::sync::TryLockError::Poisoned(_) => failed(),
    }
}
